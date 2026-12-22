use std::cell::Cell;
use std::cmp::Ordering;
use std::time::Duration;

use anyhow::Context;
use cargo_packager_updater::Update;
use serde::Deserialize;
use zuchito_cli::update::{can_self_update, check_for_update};
use zuchito_events::{Choice, EventBus, Prompt};
use zuchito_net::RequestClient;
use uuid::Uuid;

use crate::constants::{RELEASES_API_URL, RELEASES_URL};
use crate::i18n::{t, tf};

pub const UPDATE_CHOICE_INSTALL: &str = "update.install";
const RELEASE_CHECK_TIMEOUT: Duration = Duration::from_secs(20);

/// The fields of GitHub's `releases/latest` response the launcher uses
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
pub struct LatestRelease {
    #[serde(default)]
    pub tag_name: String,
    #[serde(default)]
    pub body: Option<String>,
    #[serde(default)]
    pub html_url: Option<String>,
}

/// Self-updating is disabled in this build, so startup only looks up the
/// latest GitHub release and raises a notification when it is newer than the
/// running version. Every failure is ignored silently.
pub fn spawn_release_check(requester: RequestClient, events: EventBus) {
    tokio::spawn(async move {
        match fetch_latest_release(&requester).await {
            Ok(release) => notify_release(&events, &release),
            Err(err) => tracing::debug!("release check skipped: {err:#}"),
        }
    });
}

pub async fn fetch_latest_release(requester: &RequestClient) -> anyhow::Result<LatestRelease> {
    let url = reqwest::Url::parse(RELEASES_API_URL).context("invalid releases api url")?;
    let release = tokio::time::timeout(
        RELEASE_CHECK_TIMEOUT,
        requester.send_json::<LatestRelease>(
            reqwest::Method::GET,
            url,
            None,
            &[("Accept", "application/vnd.github+json")],
        ),
    )
    .await
    .context("release check timed out")?
    .context("release check request failed")?;
    Ok(release)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Version {
    core: Vec<u64>,
    pre: Option<String>,
}

impl Version {
    fn parse(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        let trimmed = trimmed
            .strip_prefix('v')
            .or_else(|| trimmed.strip_prefix('V'))
            .unwrap_or(trimmed);
        let trimmed = trimmed.split('+').next().unwrap_or(trimmed).trim();
        if trimmed.is_empty() {
            return None;
        }
        let (core, pre) = match trimmed.split_once('-') {
            Some((core, pre)) => (core, Some(pre)),
            None => (trimmed, None),
        };
        if pre.is_some_and(|pre| pre.is_empty()) {
            return None;
        }
        let core = core
            .split('.')
            .map(|part| {
                if part.is_empty() || !part.bytes().all(|b| b.is_ascii_digit()) {
                    return None;
                }
                part.parse::<u64>().ok()
            })
            .collect::<Option<Vec<_>>>()?;
        Some(Self {
            core,
            pre: pre.map(str::to_string),
        })
    }
}

fn compare_prerelease(left: &str, right: &str) -> Ordering {
    let mut left = left.split('.');
    let mut right = right.split('.');
    loop {
        match (left.next(), right.next()) {
            (None, None) => return Ordering::Equal,
            (None, Some(_)) => return Ordering::Less,
            (Some(_), None) => return Ordering::Greater,
            (Some(l), Some(r)) => {
                let ordering = match (l.parse::<u64>().ok(), r.parse::<u64>().ok()) {
                    (Some(l), Some(r)) => l.cmp(&r),
                    (Some(_), None) => Ordering::Less,
                    (None, Some(_)) => Ordering::Greater,
                    (None, None) => l.cmp(r),
                };
                if ordering != Ordering::Equal {
                    return ordering;
                }
            }
        }
    }
}

fn compare_versions(left: &Version, right: &Version) -> Ordering {
    let parts = left.core.len().max(right.core.len());
    for index in 0..parts {
        let l = left.core.get(index).copied().unwrap_or(0);
        let r = right.core.get(index).copied().unwrap_or(0);
        match l.cmp(&r) {
            Ordering::Equal => {}
            other => return other,
        }
    }
    match (&left.pre, &right.pre) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Greater,
        (Some(_), None) => Ordering::Less,
        (Some(l), Some(r)) => compare_prerelease(l, r),
    }
}

/// The version shown to the player: the tag with any conventional leading `v`
/// removed. `None` when the tag isn't a version number at all.
pub fn display_version(tag: &str) -> Option<String> {
    let trimmed = tag.trim();
    let version = trimmed
        .strip_prefix('v')
        .or_else(|| trimmed.strip_prefix('V'))
        .unwrap_or(trimmed);
    Version::parse(trimmed).map(|_| version.to_string())
}

/// Whether `latest` is strictly newer than `current`, ignoring a leading `v`
pub fn is_newer_version(latest: &str, current: &str) -> bool {
    let (Some(latest), Some(current)) = (Version::parse(latest), Version::parse(current)) else {
        return false;
    };
    compare_versions(&latest, &current) == Ordering::Greater
}

pub fn release_notes(release: &LatestRelease, current: &str) -> String {
    let notes = release
        .body
        .as_deref()
        .map(|body| body.replace("\r\n", "\n").replace('\r', "\n"))
        .unwrap_or_default();
    let notes = notes.trim();
    if notes.is_empty() {
        tf("zuchito.updater.release.body", &[&current])
    } else {
        notes.to_string()
    }
}

pub fn release_link(release: &LatestRelease) -> String {
    release
        .html_url
        .as_deref()
        .map(str::trim)
        .filter(|url| url::Url::parse(url).is_ok_and(|parsed| parsed.scheme() == "https"))
        .map(str::to_string)
        .unwrap_or_else(|| RELEASES_URL.to_string())
}

/// Emits the release notification when the fetched release is newer than the
/// running app; does nothing for equal, older or unparseable tags.
pub fn notify_release(events: &EventBus, release: &LatestRelease) {
    let current = env!("CARGO_PKG_VERSION");
    let Some(version) = display_version(&release.tag_name) else {
        tracing::debug!(tag = %release.tag_name, "latest release tag is not a version");
        return;
    };
    if !is_newer_version(&version, current) {
        tracing::debug!(latest = %version, current, "no newer release");
        return;
    }
    tracing::info!(latest = %version, current, "newer release available");
    events
        .notify(tf("zuchito.updater.release.title", &[&version]))
        .body(release_notes(release, current))
        .link(release_link(release))
        .send();
}

enum UpdateAnswer {
    Install,
}

fn update_prompt(version: &str) -> Prompt<UpdateAnswer> {
    Prompt::new(
        t("zuchito.updater.available.title"),
        tf("zuchito.updater.prompt.body", &[&version]),
    )
    .option(
        Choice::primary(UPDATE_CHOICE_INSTALL, t("zuchito.updater.prompt.install")),
        UpdateAnswer::Install,
    )
    .dismiss(t("zuchito.updater.prompt.not_now"))
}

const PROGRESS_STEP: u64 = 256 * 1024;

pub fn spawn_update_check(auto_install: bool, events: EventBus) {
    tokio::spawn(async move {
        if let Err(err) = run_check(auto_install, events).await {
            tracing::warn!("update check failed: {err:#}");
        }
    });
}

/// Debug-only drives the full auto-update UX
pub fn spawn_simulated_update() {
    tokio::spawn(async move {
        if let Err(err) = run_simulated_update().await {
            tracing::warn!("simulated update failed: {err:#}");
        }
    });
}

async fn run_simulated_update() -> anyhow::Result<()> {
    const FAKE_VERSION: &str = "9999.9999.9999";
    const FAKE_TOTAL: u64 = 48 * 1024 * 1024;

    let events = crate::launcher::state()?.services.events.clone();

    if events.ask(update_prompt(FAKE_VERSION)).await?.is_none() {
        tracing::info!("user declined simulated update");
        return Ok(());
    }

    let progress_id = Uuid::new_v4();
    let label = tf("zuchito.updater.downloading", &[&FAKE_VERSION]);

    let mut downloaded = 0u64;
    events.progress(progress_id, &label, downloaded, FAKE_TOTAL);
    while downloaded < FAKE_TOTAL {
        downloaded = (downloaded + PROGRESS_STEP * 8).min(FAKE_TOTAL);
        events.progress(progress_id, &label, downloaded, FAKE_TOTAL);
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    }

    events.finish_progress(
        progress_id,
        t("zuchito.updater.finished.title"),
        tf("zuchito.updater.finished.body", &[&FAKE_VERSION]),
    );

    Ok(())
}

async fn run_check(auto_install: bool, events: EventBus) -> anyhow::Result<()> {
    // `check_update` performs a blocking HTTP request so offload it to a thread pool
    let Some(update) = tokio::task::spawn_blocking(check_for_update).await?? else {
        tracing::info!("no update available");
        return Ok(());
    };

    tracing::info!("update available: {}", update.version);

    // cargo-packager-updater can only replace an AppImage in place deb/rpm installs live
    // under a package-managed path that an install would fail on or clobber
    if !can_self_update() {
        tracing::info!("install is not self-updatable (non-AppImage Linux); notifying only");
        notify_manual_update(&events, &update.version);
        return Ok(());
    }

    if !auto_install && events.ask(update_prompt(&update.version)).await?.is_none() {
        tracing::info!("user declined update {}", update.version);
        return Ok(());
    }

    download_and_install(update, events).await
}

fn notify_manual_update(events: &EventBus, version: &str) {
    events
        .notify(t("zuchito.updater.available.title"))
        .body(tf(
            "zuchito.updater.manual.body",
            &[&version, &RELEASES_URL],
        ))
        .link(RELEASES_URL)
        .send();
}

/// Debug-only shows the notify-only toast that non-self-updatable installs get
pub fn simulate_manual_update_toast() {
    match crate::launcher::state() {
        Ok(state) => notify_manual_update(&state.services.events, "9999.9999.9999"),
        Err(err) => tracing::warn!("simulated update toast failed: {err:#}"),
    }
}

async fn download_and_install(update: Update, events: EventBus) -> anyhow::Result<()> {
    let progress_id = Uuid::new_v4();
    let version = update.version.clone();
    let label = tf("zuchito.updater.downloading", &[&version]);

    events.progress(progress_id, &label, 0, 0);

    tokio::task::spawn_blocking(move || -> anyhow::Result<()> {
        let downloaded = Cell::new(0u64);
        let last_sent = Cell::new(0u64);

        let bytes = update.download_extended(
            |chunk, total| {
                let now = downloaded.get() + chunk as u64;
                downloaded.set(now);
                let total = total.unwrap_or(0);

                if now == chunk as u64
                    || (total > 0 && now >= total)
                    || now - last_sent.get() >= PROGRESS_STEP
                {
                    last_sent.set(now);
                    events.progress(progress_id, &label, now, total);
                }
            },
            || {},
        )?;

        let total = downloaded.get().max(1);
        events.progress(progress_id, &label, total, total);

        if let Err(err) = install(&update, bytes) {
            events.fail_progress(
                progress_id,
                t("zuchito.updater.failed.title"),
                tf("zuchito.updater.manual.body", &[&version, &RELEASES_URL]),
            );
            return Err(err);
        }

        // Converts the same download card into its finished state rather than adding a second
        events.finish_progress(
            progress_id,
            t("zuchito.updater.finished.title"),
            tf("zuchito.updater.finished.body", &[&version]),
        );
        Ok(())
    })
    .await??;

    tracing::info!("update installed; restart to apply");
    Ok(())
}

#[cfg(windows)]
fn install(update: &Update, bytes: Vec<u8>) -> anyhow::Result<()> {
    use cargo_packager_updater::UpdateFormat;

    if !matches!(update.format, UpdateFormat::Nsis) {
        return Ok(update.install(bytes)?);
    }

    let temp = std::env::temp_dir();
    remove_leftover_installers(&temp);

    let installer = temp.join(format!("{INSTALLER_PREFIX}{}.exe", Uuid::new_v4()));
    let started = std::fs::write(&installer, &bytes)
        .map_err(anyhow::Error::from)
        .and_then(|()| shell_execute(&installer, &command_line(&installer_args(update))));
    if let Err(err) = started {
        let _ = std::fs::remove_file(&installer);
        return Err(err.context("installer failed to start"));
    }

    zuchito_cli::ipc::send(zuchito_cli::ipc::IpcCommand::Quit);
    Ok(())
}

#[cfg(windows)]
const INSTALLER_PREFIX: &str = "zuchito-update-";

#[cfg(windows)]
fn remove_leftover_installers(dir: &std::path::Path) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name.starts_with(INSTALLER_PREFIX) && name.ends_with(".exe") {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

#[cfg(windows)]
fn installer_args(update: &Update) -> Vec<String> {
    let win_config = update.config.windows.clone().unwrap_or_default();
    win_config
        .install_mode
        .unwrap_or_default()
        .nsis_args()
        .iter()
        .map(|arg| (*arg).to_string())
        .chain(win_config.installer_args.unwrap_or_default())
        .collect()
}

#[cfg(windows)]
fn command_line(args: &[String]) -> String {
    let quote = |arg: &String| {
        if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
            return arg.clone();
        }
        let mut quoted = String::from('"');
        let mut slashes = 0;
        for c in arg.chars() {
            if c == '\\' {
                slashes += 1;
                continue;
            }
            let escapes = if c == '"' { slashes * 2 + 1 } else { slashes };
            quoted.extend(std::iter::repeat_n('\\', escapes));
            quoted.push(c);
            slashes = 0;
        }
        quoted.extend(std::iter::repeat_n('\\', slashes * 2));
        quoted.push('"');
        quoted
    };
    args.iter().map(quote).collect::<Vec<_>>().join(" ")
}

#[cfg(windows)]
fn shell_execute(file: &std::path::Path, parameters: &str) -> anyhow::Result<()> {
    use windows::Win32::UI::Shell::{
        SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, ShellExecuteExW,
    };
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, PCWSTR, w};

    let file = HSTRING::from(file);
    let parameters = HSTRING::from(parameters);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: w!("open"),
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: PCWSTR(parameters.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }?;
    Ok(())
}

#[cfg(not(windows))]
fn install(update: &Update, bytes: Vec<u8>) -> anyhow::Result<()> {
    Ok(update.install(bytes)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use zuchito_events::{Event, Notification};

    #[test]
    fn release_tags_compare_against_the_app_version() {
        assert!(is_newer_version("v2.16.1", "2.16.0"));
        assert!(is_newer_version("2.17", "2.16.9"));
        assert!(is_newer_version("v3.0.0", "2.16.0"));
        assert!(is_newer_version("v2.16.0", "2.16.0-beta.1"));
        assert!(!is_newer_version("v2.16.0", "2.16.0"));
        assert!(!is_newer_version("v2.15.9", "2.16.0"));
        assert!(!is_newer_version("v2.16.0-beta.1", "2.16.0"));
        assert!(!is_newer_version("nightly", "2.16.0"));
        assert_eq!(display_version("v2.16.1").as_deref(), Some("2.16.1"));
        assert_eq!(display_version(" 2.16.1 ").as_deref(), Some("2.16.1"));
        assert_eq!(display_version("v"), None);
    }

    fn release(tag: &str, body: Option<&str>, html_url: Option<&str>) -> LatestRelease {
        LatestRelease {
            tag_name: tag.into(),
            body: body.map(str::to_string),
            html_url: html_url.map(str::to_string),
        }
    }

    #[test]
    fn newer_release_notifies_with_notes_and_release_link() {
        let (bus, mut rx) = EventBus::channel();
        let link = "https://github.com/Umaru647/Zuchito-client/releases/tag/v999.0.0";
        notify_release(
            &bus,
            &release("v999.0.0", Some("## What's new\r\n\r\n- Faster launches\r\n"), Some(link)),
        );
        let Event::Notification(Notification::Message(message)) = rx.try_recv().unwrap() else {
            panic!("expected a notification");
        };
        assert_eq!(
            message.title,
            tf("zuchito.updater.release.title", &[&"999.0.0"])
        );
        assert_eq!(message.body, "## What's new\n\n- Faster launches");
        assert_eq!(message.link.as_deref(), Some(link));
    }

    #[test]
    fn current_or_older_releases_do_not_notify() {
        let (bus, mut rx) = EventBus::channel();
        let current = env!("CARGO_PKG_VERSION");
        notify_release(&bus, &release(&format!("v{current}"), Some("notes"), None));
        notify_release(&bus, &release("v0.0.1", Some("notes"), None));
        notify_release(&bus, &release("nightly", Some("notes"), None));
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn release_without_notes_falls_back_to_generic_body() {
        let (bus, mut rx) = EventBus::channel();
        notify_release(&bus, &release("v999.0.0", None, None));
        let Event::Notification(Notification::Message(message)) = rx.try_recv().unwrap() else {
            panic!("expected a notification");
        };
        let current = env!("CARGO_PKG_VERSION");
        assert_eq!(
            message.body,
            tf("zuchito.updater.release.body", &[&current])
        );
        assert_eq!(message.link.as_deref(), Some(RELEASES_URL));
    }

    #[cfg(windows)]
    #[test]
    fn installer_arguments_survive_windows_command_line_parsing() {
        let args: Vec<String> = ["/P", "", "a b", r#"say "hi""#, r"C:\my dir\", r#"x\"y"#]
            .map(String::from)
            .to_vec();
        assert_eq!(
            command_line(&args),
            r#"/P "" "a b" "say \"hi\"" "C:\my dir\\" "x\\\"y""#
        );
    }

    #[cfg(windows)]
    #[test]
    fn leftover_installers_are_removed_and_other_files_kept() {
        let dir = std::env::temp_dir().join(format!("zuchito-updater-test-{}", Uuid::new_v4()));
        std::fs::create_dir(&dir).unwrap();
        let leftover = dir.join(format!("{INSTALLER_PREFIX}old.exe"));
        let unrelated = dir.join("other.exe");
        std::fs::write(&leftover, b"").unwrap();
        std::fs::write(&unrelated, b"").unwrap();

        remove_leftover_installers(&dir);

        assert!(!leftover.exists());
        assert!(unrelated.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
