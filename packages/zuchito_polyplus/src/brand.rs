//! Zuchito Client branding for the PolyPlus and OneConfig mod jars.
//!
//! The PolyPlus mod ships with OneClient names, logos and icons baked into
//! its resources and Kotlin class files, and OneConfig carries visible
//! OneConfig copy in its classes, resources and nested jars.  The launcher
//! re-materializes the original Modrinth jars on every launch, so after
//! materializing content we rewrite the copies in the mods folder from a
//! cached, branded repack and record the branded hashes in the materialized
//! manifest.  Zips are rebuilt by copying untouched entries' compressed bytes
//! verbatim, so only the branded entries are decompressed and recompressed.

use std::io::{Read, Write};
use std::path::Path;

use flate2::Compression;
use flate2::read::DeflateDecoder;
use flate2::write::DeflateEncoder;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// Bump when the embedded brand assets or patch rules change so cached
/// branded jars are rebuilt.
const BRAND_REVISION: &str = "13";

const LOBBY_CHROME_CLASS: &str = "org/polyfrost/polyplus/client/gui/lobbyshell/LobbyChromeKt.class";
const MENU_CHROME_CLASS: &str = "org/polyfrost/polyplus/client/gui/lobbyshell/MenuChromeKt.class";
const MAIN_MENU_SCREEN_CLASS: &str =
    "org/polyfrost/polyplus/client/gui/PolyPlusMainMenuScreenKt.class";
const CLIENT_WATERMARK_CLASS: &str = "org/polyfrost/polyplus/client/gui/ClientWatermark.class";
const ONBOARDING_CLASS: &str =
    "org/polyfrost/polyplus/client/gui/PolyPlusOnboardingScreenKt.class";
const EVENT_TEXT_CLASS: &str =
    "org/polyfrost/polyplus/client/gui/events/EventTextKt.class";
const EVENTS_PAGE_CLASS: &str =
    "org/polyfrost/polyplus/client/gui/events/EventsPageKt.class";
const EVENTS_REPOSITORY_CLASS: &str =
    "org/polyfrost/polyplus/client/events/EventsRepository.class";
const REQUIREMENT_PROGRESS_CLASS: &str =
    "org/polyfrost/polyplus/client/network/http/responses/RequirementProgress.class";
const ACCOUNT_SWITCHER_CLASS: &str =
    "org/polyfrost/polyplus/client/gui/AccountSwitcherKt.class";
const ONECONFIG_HUD_ISLAND_CLASS: &str =
    "org/polyfrost/oneconfig/internal/ui/hud/screens/HudIslandKt.class";
const LOCAL_SKIN_OVERRIDE_CLASS: &str =
    "org/polyfrost/polyplus/client/cosmetics/LocalSkinOverride.class";
const PLAYER_SKIN_CACHE_CLASS: &str =
    "org/polyfrost/polyplus/client/cosmetics/PlayerSkinCache.class";
const REMOTE_SKIN_BRIDGE_CLASS: &str =
    "org/polyfrost/polyplus/client/cosmetics/RemoteSkinBridge.class";
const REMOTE_SKIN_BRIDGE_ENTRY_CLASS: &str =
    "org/polyfrost/polyplus/client/cosmetics/RemoteSkinBridge$Entry.class";
const POLYPLUS_DISCORD_URL: &str = "https://polyfrost.org/discord";
const ZUCHITO_DISCORD_URL: &str = "https://discord.gg/eqvGAnxyME";
const MAIN_MENU_LOGO_SVG: &str = "assets/polyplus/mainmenu/logo.svg";
const MAIN_MENU_LOGO_PNG: &str = "assets/polyplus/mainmenu/logo.png";
const FOOTER_LOGO_NAME: &str = "footer-logo";
const FOOTER_LOGO_PNG: &str = "assets/polyplus/mainmenu/footer-logo.png";
const REBRANDED_DISCORD_REQUIREMENT: &str = "Finish 1 task to open";
const REQUIREMENT_MET: &str = "Done";
const REQUIREMENT_NOT_MET: &str = "Ready";

const BRAND_ASSETS: &[(&str, &[u8])] = &[
    (
        "assets/polyplus/brand/oneclient.svg",
        include_bytes!("../assets/brand/oneclient.svg"),
    ),
    (
        "assets/polyplus/mainmenu/logo.svg",
        include_bytes!("../assets/brand/mainmenu/logo.svg"),
    ),
    (
        MAIN_MENU_LOGO_PNG,
        include_bytes!("../assets/brand/mainmenu/logo.png"),
    ),
    (
        "assets/polyplus/mainmenu/footer-logo.svg",
        include_bytes!("../assets/brand/mainmenu/footer-logo.svg"),
    ),
    (
        FOOTER_LOGO_PNG,
        include_bytes!("../assets/brand/mainmenu/footer-logo.png"),
    ),
    (
        "assets/polyplus/mainmenu/avatar.png",
        include_bytes!("../assets/brand/mainmenu/avatar.png"),
    ),
    (
        "assets/polyplus/startup/mark_64.png",
        include_bytes!("../assets/brand/startup/mark_64.png"),
    ),
    (
        "assets/polyplus/startup/mark_128.png",
        include_bytes!("../assets/brand/startup/mark_128.png"),
    ),
    (
        "assets/polyplus/startup/mark_256.png",
        include_bytes!("../assets/brand/startup/mark_256.png"),
    ),
    (
        "assets/polyplus/startup/word_54.png",
        include_bytes!("../assets/brand/startup/word_54.png"),
    ),
    (
        "assets/polyplus/startup/word_108.png",
        include_bytes!("../assets/brand/startup/word_108.png"),
    ),
    (
        "assets/polyplus/startup/word_216.png",
        include_bytes!("../assets/brand/startup/word_216.png"),
    ),
    (
        "assets/polyplus/textures/badge.png",
        include_bytes!("../assets/brand/textures/badge.png"),
    ),
    (
        "assets/polyplus/textures/badge_font.png",
        include_bytes!("../assets/brand/textures/badge_font.png"),
    ),
    (
        "assets/polyplus/textures/nameplate/badge.png",
        include_bytes!("../assets/brand/textures/nameplate/badge.png"),
    ),
    (
        "assets/polyplus/textures/nameplate/badge_outline.png",
        include_bytes!("../assets/brand/textures/nameplate/badge_outline.png"),
    ),
    ("icon.png", include_bytes!("../assets/brand/icon.png")),
    (
        REMOTE_SKIN_BRIDGE_CLASS,
        include_bytes!(
            "../assets/brand/classes/org/polyfrost/polyplus/client/cosmetics/RemoteSkinBridge.class"
        ),
    ),
    (
        REMOTE_SKIN_BRIDGE_ENTRY_CLASS,
        include_bytes!(
            "../assets/brand/classes/org/polyfrost/polyplus/client/cosmetics/RemoteSkinBridge$Entry.class"
        ),
    ),
];

const FABRIC_MOD_JSON: &str = "fabric.mod.json";
const EN_US_JSON: &str = "assets/polyplus/lang/en_us.json";

#[derive(Debug, thiserror::Error)]
pub enum BrandError {
    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
    #[error("invalid jar: {0}")]
    Zip(String),
    #[error("invalid class file {class}: {reason}")]
    Class { class: String, reason: String },
    #[error("invalid json in {file}: {reason}")]
    Json { file: String, reason: String },
    #[error("branding task failed: {0}")]
    Task(String),
}

/// Rewrite the PolyPlus jar(s) in the mods folder with Zuchito Client
/// branding and update the given materialized manifest so the next launch's
/// mod sync treats the branded jar as the materialized copy.
pub async fn brand_launch_mods(
    mods_dir: std::path::PathBuf,
    manifest_dir: Option<std::path::PathBuf>,
    manifest_name: &'static str,
) -> Result<usize, BrandError> {
    tokio::task::spawn_blocking(move || {
        brand_mods_blocking(&mods_dir, manifest_dir.as_deref(), manifest_name)
    })
    .await
    .map_err(|err| BrandError::Task(err.to_string()))?
}

fn brand_mods_blocking(
    mods_dir: &Path,
    manifest_dir: Option<&Path>,
    manifest_name: &str,
) -> Result<usize, BrandError> {
    let reader = match std::fs::read_dir(mods_dir) {
        Ok(reader) => reader,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(err) => return Err(err.into()),
    };

    let mut jars: Vec<(String, std::path::PathBuf, bool)> = Vec::new();
    for entry in reader.flatten() {
        let path = entry.path();
        let Some(name) = path.file_name().and_then(|name| name.to_str()) else {
            continue;
        };
        let lower = name.to_ascii_lowercase();
        if !lower.ends_with(".jar") || !path.is_file() {
            continue;
        }
        let is_oneconfig = lower.starts_with("oneconfig-");
        if lower.starts_with("polyplus-") || is_oneconfig {
            jars.push((name.to_owned(), path, is_oneconfig));
        }
    }
    jars.sort_by(|a, b| a.0.cmp(&b.0));

    let cache_dir = zuchito_common::paths::caches_dir()
        .ok()
        .map(|dir| dir.join("polyplus-brand"));
    if let Some(dir) = &cache_dir {
        let _ = std::fs::create_dir_all(dir);
    }

    let mut patched_count = 0usize;
    for (name, path, is_oneconfig) in jars {
        let label = if is_oneconfig { "OneConfig" } else { "PolyPlus" };
        let original = std::fs::read(&path)?;
        let original_sha = sha1_hex(&original);

        // Fast path: this exact jar is already one of our branded builds.
        let marker = cache_dir
            .as_ref()
            .map(|dir| dir.join(format!("{original_sha}-v{BRAND_REVISION}.branded")));
        if marker.as_ref().is_some_and(|marker| marker.is_file()) {
            if let Some(dir) = manifest_dir {
                record_manifest_hash(dir, manifest_name, &format!("mods/{name}"), &original_sha);
            }
            continue;
        }

        let cache_path = cache_dir
            .as_ref()
            .map(|dir| dir.join(format!("{original_sha}-v{BRAND_REVISION}.jar")));

        let patched = match cache_path.as_ref().filter(|path| path.is_file()) {
            Some(cached) => std::fs::read(cached)?,
            None => {
                let bytes = if is_oneconfig {
                    patch_oneconfig_jar(&original)
                } else {
                    patch_jar(&original)
                }
                .map_err(|err| {
                    tracing::warn!(file = %name, brand = label, error = %err, "failed to brand game mod jar");
                    err
                })?;
                if let Some(cached) = &cache_path {
                    let tmp = cached.with_extension("jar.tmp");
                    if std::fs::write(&tmp, &bytes).is_ok() {
                        if std::fs::rename(&tmp, cached).is_err() {
                            let _ = std::fs::remove_file(&tmp);
                        }
                    } else {
                        let _ = std::fs::remove_file(&tmp);
                    }
                }
                bytes
            }
        };
        drop(original);

        let patched_sha = sha1_hex(&patched);
        if patched_sha == original_sha {
            if let Some(marker) = cache_dir
                .as_ref()
                .map(|dir| dir.join(format!("{original_sha}-v{BRAND_REVISION}.branded")))
            {
                let _ = std::fs::write(marker, b"");
            }
            if let Some(dir) = manifest_dir {
                record_manifest_hash(dir, manifest_name, &format!("mods/{name}"), &patched_sha);
            }
            continue;
        }

        // Stage next to the target and rename over it.  The materialized jar
        // is a hardlink to the metadata cache, so it must never be edited in
        // place.
        let tmp_path = mods_dir.join(format!(".{name}.zuchito-brand.tmp"));
        let written = std::fs::write(&tmp_path, &patched)
            .and_then(|()| std::fs::rename(&tmp_path, &path));
        if let Err(err) = written {
            let _ = std::fs::remove_file(&tmp_path);
            tracing::warn!(file = %path.display(), brand = label, error = %err, "failed to install branded game mod jar");
            continue;
        }
        drop(patched);

        if let Some(dir) = manifest_dir {
            record_manifest_hash(dir, manifest_name, &format!("mods/{name}"), &patched_sha);
        }
        if let Some(marker) = cache_dir
            .as_ref()
            .map(|dir| dir.join(format!("{patched_sha}-v{BRAND_REVISION}.branded")))
        {
            let _ = std::fs::write(marker, b"");
        }
        patched_count += 1;
        tracing::info!(
            file = %name,
            brand = label,
            original = %original_sha,
            branded = %patched_sha,
            "applied Zuchito Client branding to game mod"
        );
    }

    Ok(patched_count)
}

fn sha1_hex(bytes: &[u8]) -> String {
    use sha1::{Digest, Sha1};
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(40);
    for byte in digest.iter() {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

#[derive(Debug, Serialize, Deserialize)]
struct ManifestFile {
    version: u32,
    cluster_id: i64,
    entries: Vec<ManifestEntry>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ManifestEntry {
    path: String,
    hash: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    stamp: Option<Value>,
}

fn record_manifest_hash(dir: &Path, manifest_name: &str, relative_path: &str, hash: &str) {
    let path = dir.join(manifest_name);
    let Ok(raw) = std::fs::read(&path) else {
        return;
    };
    let Ok(mut manifest) = serde_json::from_slice::<ManifestFile>(&raw) else {
        tracing::warn!(file = %path.display(), "materialized manifest is unreadable; not updating branded hash");
        return;
    };
    if manifest.version != 1 {
        return;
    }
    if let Some(entry) = manifest
        .entries
        .iter_mut()
        .find(|entry| entry.path == relative_path)
    {
        if entry.hash == hash {
            return;
        }
        entry.hash = hash.to_owned();
    } else {
        manifest.entries.push(ManifestEntry {
            path: relative_path.to_owned(),
            hash: hash.to_owned(),
            stamp: None,
        });
    }
    match serde_json::to_vec_pretty(&manifest) {
        Ok(body) => {
            let tmp = path.with_extension("json.tmp");
            if std::fs::write(&tmp, body)
                .and_then(|()| std::fs::rename(&tmp, &path))
                .is_err()
            {
                let _ = std::fs::remove_file(&tmp);
            }
        }
        Err(err) => tracing::warn!(error = %err, "failed to encode materialized manifest"),
    }
}

// ---------------------------------------------------------------------------
// Zip repacking
// ---------------------------------------------------------------------------

struct ZipEntry {
    local_header: [u8; 30],
    local_name: Vec<u8>,
    local_extra: Vec<u8>,
    cd_header: [u8; 46],
    cd_extra: Vec<u8>,
    cd_comment: Vec<u8>,
    name: String,
    flags: u16,
    method: u16,
    crc: u32,
    comp_size: u32,
    uncomp_size: u32,
    data_start: usize,
}

fn le16(bytes: &[u8], offset: usize) -> Result<u16, BrandError> {
    bytes
        .get(offset..offset + 2)
        .map(|b| u16::from_le_bytes([b[0], b[1]]))
        .ok_or_else(|| BrandError::Zip("truncated entry".into()))
}

fn le32(bytes: &[u8], offset: usize) -> Result<u32, BrandError> {
    bytes
        .get(offset..offset + 4)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
        .ok_or_else(|| BrandError::Zip("truncated entry".into()))
}

fn find_eocd(data: &[u8]) -> Result<usize, BrandError> {
    if data.len() < 22 {
        return Err(BrandError::Zip("file is too small to be a zip".into()));
    }
    let min = data.len().saturating_sub(22 + u16::MAX as usize);
    let mut pos = data.len() - 22;
    loop {
        if &data[pos..pos + 4] == b"PK\x05\x06" {
            let comment_len = le16(data, pos + 20)? as usize;
            if pos + 22 + comment_len == data.len() {
                return Ok(pos);
            }
        }
        if pos == min {
            break;
        }
        pos -= 1;
    }
    Err(BrandError::Zip(
        "end of central directory record not found".into(),
    ))
}

fn parse_zip(data: &[u8]) -> Result<Vec<ZipEntry>, BrandError> {
    let eocd = find_eocd(data)?;
    let total = le16(data, eocd + 10)? as usize;
    let cd_size = le32(data, eocd + 12)? as usize;
    let cd_offset = le32(data, eocd + 16)? as usize;
    if le16(data, eocd + 4)? != 0
        || le16(data, eocd + 6)? != 0
        || total == 0xffff
        || cd_size == 0xffff_ffff
        || cd_offset == 0xffff_ffff
    {
        return Err(BrandError::Zip("zip64 archives are not supported".into()));
    }
    if cd_offset.checked_add(cd_size).is_none_or(|end| end > data.len()) {
        return Err(BrandError::Zip("central directory is out of range".into()));
    }

    let mut entries = Vec::with_capacity(total);
    let mut pos = cd_offset;
    for _ in 0..total {
        if pos + 46 > data.len() || &data[pos..pos + 4] != b"PK\x01\x02" {
            return Err(BrandError::Zip("bad central directory entry".into()));
        }
        let mut cd_header = [0u8; 46];
        cd_header.copy_from_slice(&data[pos..pos + 46]);
        let flags = le16(&cd_header, 8)?;
        let method = le16(&cd_header, 10)?;
        let crc = le32(&cd_header, 16)?;
        let comp_size = le32(&cd_header, 20)?;
        let uncomp_size = le32(&cd_header, 24)?;
        let name_len = le16(&cd_header, 28)? as usize;
        let extra_len = le16(&cd_header, 30)? as usize;
        let comment_len = le16(&cd_header, 32)? as usize;
        let local_offset = le32(&cd_header, 42)? as usize;
        if comp_size == 0xffff_ffff
            || uncomp_size == 0xffff_ffff
            || local_offset == 0xffff_ffff
        {
            return Err(BrandError::Zip("zip64 entries are not supported".into()));
        }
        let name_start = pos + 46;
        let name_end = name_start + name_len;
        let extra_end = name_end + extra_len;
        let comment_end = extra_end + comment_len;
        if comment_end > data.len() {
            return Err(BrandError::Zip("central directory entry is truncated".into()));
        }
        let name_bytes = &data[name_start..name_end];
        let cd_extra = data[name_end..extra_end].to_vec();
        let cd_comment = data[extra_end..comment_end].to_vec();
        let name = String::from_utf8_lossy(name_bytes).into_owned();

        if local_offset + 30 > data.len() || &data[local_offset..local_offset + 4] != b"PK\x03\x04" {
            return Err(BrandError::Zip(format!(
                "bad local header for {name}"
            )));
        }
        let mut local_header = [0u8; 30];
        local_header.copy_from_slice(&data[local_offset..local_offset + 30]);
        let local_name_len = le16(&local_header, 26)? as usize;
        let local_extra_len = le16(&local_header, 28)? as usize;
        let local_name_start = local_offset + 30;
        let local_name_end = local_name_start + local_name_len;
        let local_extra_end = local_name_end + local_extra_len;
        if local_extra_end > data.len() {
            return Err(BrandError::Zip(format!(
                "local header for {name} is truncated"
            )));
        }
        let local_name = data[local_name_start..local_name_end].to_vec();
        let local_extra = data[local_name_end..local_extra_end].to_vec();
        let data_start = local_extra_end;
        let data_end = data_start
            .checked_add(comp_size as usize)
            .filter(|end| *end <= data.len())
            .ok_or_else(|| BrandError::Zip(format!("data for {name} is out of range")))?;
        let _ = data_end;

        entries.push(ZipEntry {
            local_header,
            local_name,
            local_extra,
            cd_header,
            cd_extra,
            cd_comment,
            name,
            flags,
            method,
            crc,
            comp_size,
            uncomp_size,
            data_start,
        });
        pos = comment_end;
    }
    Ok(entries)
}

fn decompress(method: u16, data: &[u8]) -> Result<Vec<u8>, BrandError> {
    match method {
        0 => Ok(data.to_vec()),
        8 => {
            let mut out = Vec::new();
            DeflateDecoder::new(data).read_to_end(&mut out)?;
            Ok(out)
        }
        other => Err(BrandError::Zip(format!(
            "unsupported compression method {other}"
        ))),
    }
}

fn compress(data: &[u8]) -> Result<Vec<u8>, BrandError> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::new(6));
    encoder.write_all(data)?;
    Ok(encoder.finish()?)
}

fn brand_entry_bytes(name: &str, original: &[u8]) -> Result<Option<Vec<u8>>, BrandError> {
    if let Some((_, replacement)) = BRAND_ASSETS.iter().find(|(path, _)| *path == name) {
        return Ok(Some((*replacement).to_vec()));
    }
    if name == FABRIC_MOD_JSON {
        let mut root: Value = serde_json::from_slice(original).map_err(|err| BrandError::Json {
            file: name.to_owned(),
            reason: err.to_string(),
        })?;
        let Some(description) = root
            .get("description")
            .and_then(Value::as_str)
            .map(str::to_owned)
        else {
            return Ok(None);
        };
        if !description.contains("OneClient") {
            return Ok(None);
        }
        let replaced = description.replace("OneClient", "Zuchito Client");
        if let Some(object) = root.as_object_mut() {
            object.insert("description".into(), Value::String(replaced));
        }
        let body = serde_json::to_vec(&root).map_err(|err| BrandError::Json {
            file: name.to_owned(),
            reason: err.to_string(),
        })?;
        return Ok(Some(body));
    }
    if name == EN_US_JSON {
        let mut root: Value = serde_json::from_slice(original).map_err(|err| BrandError::Json {
            file: name.to_owned(),
            reason: err.to_string(),
        })?;
        let mut changed = false;
        if let Some(object) = root.as_object_mut() {
            for value in object.values_mut() {
                if let Some(text) = value.as_str()
                    && text.contains("OneClient")
                {
                    *value = Value::String(text.replace("OneClient", "Zuchito Client"));
                    changed = true;
                }
            }
        }
        if !changed {
            return Ok(None);
        }
        let body = serde_json::to_vec(&root).map_err(|err| BrandError::Json {
            file: name.to_owned(),
            reason: err.to_string(),
        })?;
        return Ok(Some(body));
    }
    let targeted_class = matches!(
        name,
        LOBBY_CHROME_CLASS
            | MENU_CHROME_CLASS
            | MAIN_MENU_SCREEN_CLASS
            | CLIENT_WATERMARK_CLASS
            | ONBOARDING_CLASS
            | EVENT_TEXT_CLASS
            | EVENTS_PAGE_CLASS
            | EVENTS_REPOSITORY_CLASS
            | REQUIREMENT_PROGRESS_CLASS
            | ACCOUNT_SWITCHER_CLASS
            | LOCAL_SKIN_OVERRIDE_CLASS
            | PLAYER_SKIN_CACHE_CLASS
    );
    if name.ends_with(".class")
        && (targeted_class
            || contains_ignore_ascii_case(original, b"oneclient")
            || contains_exact(original, b"OneConfig"))
        && let Some(patched) = patch_class(name, original)?
    {
        return Ok(Some(patched));
    }
    Ok(None)
}

fn contains_ignore_ascii_case(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window.eq_ignore_ascii_case(needle))
}

fn contains_exact(haystack: &[u8], needle: &[u8]) -> bool {
    if needle.is_empty() || haystack.len() < needle.len() {
        return false;
    }
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

/// Repack a zip, copying entries that do not change with their original
/// compressed bytes.  Returns `None` when no entry was modified so an
/// already-branded archive stays byte-identical.
fn repack_jar<P, F>(
    original: &[u8],
    mut should_inspect: P,
    mut transform: F,
    extra_entries: &[(&str, &[u8])],
) -> Result<Option<Vec<u8>>, BrandError>
where
    P: FnMut(&str) -> bool,
    F: FnMut(&str, &[u8]) -> Result<Option<Vec<u8>>, BrandError>,
{
    let entries = parse_zip(original)?;
    if entries.len() >= 0xffff {
        return Err(BrandError::Zip("too many entries".into()));
    }

    let mut out = Vec::with_capacity(original.len() + 128 * 1024);
    let mut central = Vec::with_capacity(entries.len() * 80);
    let mut changed = false;

    for entry in &entries {
        let orig_data = &original
            [entry.data_start..entry.data_start + entry.comp_size as usize];
        let replacement = if entry.name.ends_with('/')
            || entry.comp_size == 0
            || !should_inspect(&entry.name)
        {
            None
        } else {
            let uncompressed = decompress(entry.method, orig_data)?;
            if uncompressed.len() as u32 != entry.uncomp_size {
                return Err(BrandError::Zip(format!(
                    "size mismatch for {}",
                    entry.name
                )));
            }
            let branded = transform(&entry.name, &uncompressed)?;
            match branded {
                Some(bytes) if bytes != uncompressed => {
                    changed = true;
                    Some(bytes)
                }
                _ => None,
            }
        };

        let local_offset =
            u32::try_from(out.len()).map_err(|_| BrandError::Zip("output is too large".into()))?;
        let new_flags = entry.flags & !0x0008;
        let (method, crc, comp_size, uncomp_size, payload): (u16, u32, u32, u32, Vec<u8>) =
            match replacement {
                Some(bytes) => {
                    let compressed = compress(&bytes)?;
                    let crc = crc32fast::hash(&bytes);
                    let comp_size = u32::try_from(compressed.len())
                        .map_err(|_| BrandError::Zip("compressed entry is too large".into()))?;
                    let uncomp_size = u32::try_from(bytes.len())
                        .map_err(|_| BrandError::Zip("entry is too large".into()))?;
                    (8, crc, comp_size, uncomp_size, compressed)
                }
                None => (
                    entry.method,
                    entry.crc,
                    entry.comp_size,
                    entry.uncomp_size,
                    Vec::new(),
                ),
            };

        let mut local_header = entry.local_header;
        local_header[6..8].copy_from_slice(&new_flags.to_le_bytes());
        local_header[8..10].copy_from_slice(&method.to_le_bytes());
        local_header[14..18].copy_from_slice(&crc.to_le_bytes());
        local_header[18..22].copy_from_slice(&comp_size.to_le_bytes());
        local_header[22..26].copy_from_slice(&uncomp_size.to_le_bytes());
        out.extend_from_slice(&local_header);
        out.extend_from_slice(&entry.local_name);
        out.extend_from_slice(&entry.local_extra);
        if payload.is_empty() {
            out.extend_from_slice(orig_data);
        } else {
            out.extend_from_slice(&payload);
        }

        let mut cd_header = entry.cd_header;
        cd_header[8..10].copy_from_slice(&new_flags.to_le_bytes());
        cd_header[10..12].copy_from_slice(&method.to_le_bytes());
        cd_header[16..20].copy_from_slice(&crc.to_le_bytes());
        cd_header[20..24].copy_from_slice(&comp_size.to_le_bytes());
        cd_header[24..28].copy_from_slice(&uncomp_size.to_le_bytes());
        cd_header[42..46].copy_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(&cd_header);
        central.extend_from_slice(&entry.local_name);
        central.extend_from_slice(&entry.cd_extra);
        central.extend_from_slice(&entry.cd_comment);
    }

    // Assets that do not exist in the original archive (for example the
    // raster main-menu logo) are appended as new entries.
    let mut total = entries.len();
    for (name, bytes) in extra_entries {
        if entries.iter().any(|entry| entry.name == *name) {
            continue;
        }
        total += 1;
        if total > u16::MAX as usize {
            return Err(BrandError::Zip("too many entries".into()));
        }
        let local_offset =
            u32::try_from(out.len()).map_err(|_| BrandError::Zip("output is too large".into()))?;
        let compressed = compress(bytes)?;
        let crc = crc32fast::hash(bytes);
        let comp_size = u32::try_from(compressed.len())
            .map_err(|_| BrandError::Zip("compressed entry is too large".into()))?;
        let uncomp_size =
            u32::try_from(bytes.len()).map_err(|_| BrandError::Zip("entry is too large".into()))?;
        let name_bytes = name.as_bytes();
        let name_len = u16::try_from(name_bytes.len())
            .map_err(|_| BrandError::Zip("entry name is too long".into()))?;

        let mut local_header = [0u8; 30];
        local_header[0..4].copy_from_slice(&0x0403_4b50u32.to_le_bytes());
        local_header[4..6].copy_from_slice(&20u16.to_le_bytes());
        local_header[8..10].copy_from_slice(&8u16.to_le_bytes());
        local_header[14..18].copy_from_slice(&crc.to_le_bytes());
        local_header[18..22].copy_from_slice(&comp_size.to_le_bytes());
        local_header[22..26].copy_from_slice(&uncomp_size.to_le_bytes());
        local_header[26..28].copy_from_slice(&name_len.to_le_bytes());
        out.extend_from_slice(&local_header);
        out.extend_from_slice(name_bytes);
        out.extend_from_slice(&compressed);

        let mut cd_header = [0u8; 46];
        cd_header[0..4].copy_from_slice(&0x0201_4b50u32.to_le_bytes());
        cd_header[4..6].copy_from_slice(&20u16.to_le_bytes());
        cd_header[6..8].copy_from_slice(&20u16.to_le_bytes());
        cd_header[10..12].copy_from_slice(&8u16.to_le_bytes());
        cd_header[16..20].copy_from_slice(&crc.to_le_bytes());
        cd_header[20..24].copy_from_slice(&comp_size.to_le_bytes());
        cd_header[24..28].copy_from_slice(&uncomp_size.to_le_bytes());
        cd_header[28..30].copy_from_slice(&name_len.to_le_bytes());
        cd_header[42..46].copy_from_slice(&local_offset.to_le_bytes());
        central.extend_from_slice(&cd_header);
        central.extend_from_slice(name_bytes);
        changed = true;
    }

    if !changed {
        return Ok(None);
    }

    let cd_offset =
        u32::try_from(out.len()).map_err(|_| BrandError::Zip("output is too large".into()))?;
    let cd_size = u32::try_from(central.len())
        .map_err(|_| BrandError::Zip("central directory is too large".into()))?;
    out.extend_from_slice(&central);

    let total = u16::try_from(total).map_err(|_| BrandError::Zip("too many entries".into()))?;
    out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&total.to_le_bytes());
    out.extend_from_slice(&cd_size.to_le_bytes());
    out.extend_from_slice(&cd_offset.to_le_bytes());
    out.extend_from_slice(&0u16.to_le_bytes());
    Ok(Some(out))
}

/// Repack a PolyPlus jar with Zuchito Client branding.
pub fn patch_jar(original: &[u8]) -> Result<Vec<u8>, BrandError> {
    let patched = repack_jar(original, |_| true, brand_entry_bytes, BRAND_ASSETS)?;
    Ok(patched.unwrap_or_else(|| original.to_vec()))
}

// ---------------------------------------------------------------------------
// OneConfig -> ZuchitoConfig patching
// ---------------------------------------------------------------------------

const ONECONFIG_UI_FONTS_CLASS: &str =
    "org/polyfrost/oneconfig/internal/ui/themes/UiFonts.class";
const ONECONFIG_MAX_JAR_DEPTH: usize = 8;

/// Repack an OneConfig jar (including its nested Fabric jars) so visible
/// OneConfig copy reads ZuchitoConfig, while mod ids, resource keys, package
/// names, class names and `OneConfig*` identifiers stay untouched.
pub fn patch_oneconfig_jar(original: &[u8]) -> Result<Vec<u8>, BrandError> {
    Ok(patch_oneconfig_jar_at(original, 0)?.unwrap_or_else(|| original.to_vec()))
}

fn patch_oneconfig_jar_at(
    original: &[u8],
    depth: usize,
) -> Result<Option<Vec<u8>>, BrandError> {
    if depth > ONECONFIG_MAX_JAR_DEPTH {
        return Ok(None);
    }
    repack_jar(
        original,
        |name| {
            name.ends_with(".class")
                || name.ends_with(".jar")
                || name == FABRIC_MOD_JSON
                || (name.starts_with("assets/oneconfig/lang/") && name.ends_with(".json"))
                || (name.starts_with("assets/oneconfig/") && name.ends_with(".lang"))
        },
        |name, bytes| {
            if name.ends_with(".jar") {
                return patch_oneconfig_jar_at(bytes, depth + 1);
            }
            if name == FABRIC_MOD_JSON {
                return patch_oneconfig_fabric_mod(name, bytes);
            }
            if name.starts_with("assets/oneconfig/lang/") && name.ends_with(".json") {
                return patch_oneconfig_lang_json(name, bytes);
            }
            if name.starts_with("assets/oneconfig/") && name.ends_with(".lang") {
                return patch_oneconfig_lang_file(bytes);
            }
            if name.ends_with(".class") {
                if name != ONECONFIG_HUD_ISLAND_CLASS && !contains_exact(bytes, b"OneConfig") {
                    return Ok(None);
                }
                return patch_oneconfig_class(name, bytes);
            }
            Ok(None)
        },
        &[],
    )
}

fn patch_oneconfig_fabric_mod(name: &str, original: &[u8]) -> Result<Option<Vec<u8>>, BrandError> {
    let mut root: Value = serde_json::from_slice(original).map_err(|err| BrandError::Json {
        file: name.to_owned(),
        reason: err.to_string(),
    })?;
    let Some(object) = root.as_object_mut() else {
        return Ok(None);
    };
    let Some(mod_name) = object.get("name").and_then(Value::as_str) else {
        return Ok(None);
    };
    let Some(replaced) = replace_standalone_oneconfig(mod_name) else {
        return Ok(None);
    };
    object.insert("name".into(), Value::String(replaced));
    let body = serde_json::to_vec(&root).map_err(|err| BrandError::Json {
        file: name.to_owned(),
        reason: err.to_string(),
    })?;
    Ok(Some(body))
}

fn patch_oneconfig_lang_json(name: &str, original: &[u8]) -> Result<Option<Vec<u8>>, BrandError> {
    let mut root: Value = serde_json::from_slice(original).map_err(|err| BrandError::Json {
        file: name.to_owned(),
        reason: err.to_string(),
    })?;
    if !replace_oneconfig_json_values(&mut root) {
        return Ok(None);
    }
    let body = serde_json::to_vec_pretty(&root).map_err(|err| BrandError::Json {
        file: name.to_owned(),
        reason: err.to_string(),
    })?;
    Ok(Some(body))
}

fn replace_oneconfig_json_values(value: &mut Value) -> bool {
    match value {
        Value::String(text) => match replace_standalone_oneconfig(text) {
            Some(replaced) => {
                *text = replaced;
                true
            }
            None => false,
        },
        Value::Array(items) => {
            let mut changed = false;
            for item in items {
                changed |= replace_oneconfig_json_values(item);
            }
            changed
        }
        Value::Object(map) => {
            let mut changed = false;
            for item in map.values_mut() {
                changed |= replace_oneconfig_json_values(item);
            }
            changed
        }
        _ => false,
    }
}

fn patch_oneconfig_lang_file(original: &[u8]) -> Result<Option<Vec<u8>>, BrandError> {
    let Ok(text) = std::str::from_utf8(original) else {
        return Ok(None);
    };
    let mut out = String::with_capacity(text.len());
    let mut changed = false;
    for line in text.split_inclusive('\n') {
        if let Some(eq) = line.find('=')
            && let Some(replaced) = replace_standalone_oneconfig(&line[eq + 1..])
        {
            out.push_str(&line[..eq + 1]);
            out.push_str(&replaced);
            changed = true;
            continue;
        }
        out.push_str(line);
    }
    Ok(changed.then(|| out.into_bytes()))
}

fn is_oneconfig_token_char(character: char) -> bool {
    character.is_ascii_alphanumeric()
        || matches!(character, '_' | '$' | '/' | '.' | '-' | '\\')
}

/// Replace the standalone word `OneConfig` while preserving compounds such as
/// `OneConfigUIScreen`, logger names like `OneConfig/ModMenu`, identifiers and
/// file paths.
fn replace_standalone_oneconfig(text: &str) -> Option<String> {
    const TOKEN: &str = "OneConfig";
    let mut out = String::with_capacity(text.len());
    let mut last = 0usize;
    let mut changed = false;
    for (index, _) in text.match_indices(TOKEN) {
        let before = text[..index].chars().next_back();
        let after = text[index + TOKEN.len()..].chars().next();
        if before.is_some_and(is_oneconfig_token_char)
            || after.is_some_and(is_oneconfig_token_char)
        {
            continue;
        }
        out.push_str(&text[last..index]);
        out.push_str("ZuchitoConfig");
        last = index + TOKEN.len();
        changed = true;
    }
    if !changed {
        return None;
    }
    out.push_str(&text[last..]);
    Some(out)
}

fn transform_oneconfig_string_literal(class_name: &str, text: &str) -> Option<String> {
    if class_name == ONECONFIG_UI_FONTS_CLASS || is_smap_or_debug(text) {
        return None;
    }
    replace_standalone_oneconfig(text)
}

fn transform_oneconfig_annotation_value(class_name: &str, text: &str) -> Option<String> {
    if class_name == ONECONFIG_UI_FONTS_CLASS || is_smap_or_debug(text) {
        return None;
    }
    // Annotation/default copy lives directly in UTF-8 constants. Requiring
    // whitespace keeps identifiers, descriptors and metadata untouched.
    if !text.chars().any(char::is_whitespace) {
        return None;
    }
    if text.starts_with("org/")
        || text.starts_with("org.")
        || text.starts_with("assets/")
        || text.starts_with("META-INF/")
    {
        return None;
    }
    replace_standalone_oneconfig(text)
}

// ---------------------------------------------------------------------------
// Class file constant-pool patcher
// ---------------------------------------------------------------------------

#[derive(Clone)]
struct CpEntry {
    tag: u8,
    raw: Vec<u8>,
    utf8: Option<String>,
}

impl CpEntry {
    fn u16_at(&self, offset: usize) -> u16 {
        u16::from_be_bytes([self.raw[offset], self.raw[offset + 1]])
    }
}

struct ParsedClass {
    minor: u16,
    major: u16,
    count: usize,
    entries: Vec<Option<CpEntry>>,
    end: usize,
}

fn parse_class(class_name: &str, bytes: &[u8]) -> Result<ParsedClass, BrandError> {
    let bad = |reason: &str| BrandError::Class {
        class: class_name.to_owned(),
        reason: reason.to_owned(),
    };
    if bytes.len() < 10 || &bytes[0..4] != &[0xca, 0xfe, 0xba, 0xbe] {
        return Err(bad("bad magic"));
    }
    let minor = u16::from_be_bytes([bytes[4], bytes[5]]);
    let major = u16::from_be_bytes([bytes[6], bytes[7]]);
    let count = u16::from_be_bytes([bytes[8], bytes[9]]) as usize;
    let mut entries: Vec<Option<CpEntry>> = Vec::with_capacity(count);
    entries.push(None);
    let mut pos = 10usize;
    let mut index = 1usize;
    while index < count {
        if pos >= bytes.len() {
            return Err(bad("truncated constant pool"));
        }
        let start = pos;
        let tag = bytes[pos];
        pos += 1;
        match tag {
            1 => {
                if pos + 2 > bytes.len() {
                    return Err(bad("truncated utf8 constant"));
                }
                let len = u16::from_be_bytes([bytes[pos], bytes[pos + 1]]) as usize;
                pos += 2;
                if pos + len > bytes.len() {
                    return Err(bad("truncated utf8 constant"));
                }
                let text = std::str::from_utf8(&bytes[pos..pos + len])
                    .ok()
                    .map(str::to_owned);
                pos += len;
                entries.push(Some(CpEntry {
                    tag,
                    raw: bytes[start..pos].to_vec(),
                    utf8: text,
                }));
                index += 1;
            }
            3 | 4 => {
                pos += 4;
                if pos > bytes.len() {
                    return Err(bad("truncated numeric constant"));
                }
                entries.push(Some(CpEntry {
                    tag,
                    raw: bytes[start..pos].to_vec(),
                    utf8: None,
                }));
                index += 1;
            }
            5 | 6 => {
                pos += 8;
                if pos > bytes.len() {
                    return Err(bad("truncated wide constant"));
                }
                entries.push(Some(CpEntry {
                    tag,
                    raw: bytes[start..pos].to_vec(),
                    utf8: None,
                }));
                entries.push(None);
                index += 2;
            }
            7 | 8 | 16 | 19 | 20 => {
                pos += 2;
                if pos > bytes.len() {
                    return Err(bad("truncated reference constant"));
                }
                entries.push(Some(CpEntry {
                    tag,
                    raw: bytes[start..pos].to_vec(),
                    utf8: None,
                }));
                index += 1;
            }
            9 | 10 | 11 | 12 | 17 | 18 => {
                pos += 4;
                if pos > bytes.len() {
                    return Err(bad("truncated pair constant"));
                }
                entries.push(Some(CpEntry {
                    tag,
                    raw: bytes[start..pos].to_vec(),
                    utf8: None,
                }));
                index += 1;
            }
            15 => {
                pos += 3;
                if pos > bytes.len() {
                    return Err(bad("truncated method handle"));
                }
                entries.push(Some(CpEntry {
                    tag,
                    raw: bytes[start..pos].to_vec(),
                    utf8: None,
                }));
                index += 1;
            }
            other => return Err(bad(&format!("unknown constant pool tag {other}"))),
        }
    }
    Ok(ParsedClass {
        minor,
        major,
        count,
        entries,
        end: pos,
    })
}

fn patch_class(class_name: &str, bytes: &[u8]) -> Result<Option<Vec<u8>>, BrandError> {
    let patched = patch_class_with(
        class_name,
        bytes,
        transform_annotation_value,
        transform_string_literal,
    )?;
    let mut out = match &patched {
        Some(patched) => patched.clone(),
        None => bytes.to_vec(),
    };
    let changed = match class_name {
        MAIN_MENU_SCREEN_CLASS => strip_main_logo_shadow(class_name, &mut out)?,
        CLIENT_WATERMARK_CLASS => patch_client_watermark(class_name, &mut out)?,
        ONBOARDING_CLASS => patch_onboarding_logo(class_name, &mut out)?,
        LOBBY_CHROME_CLASS => patch_lobby_footer_logo(class_name, &mut out)?,
        MENU_CHROME_CLASS => patch_wordmark_logo(class_name, &mut out)?,
        EVENTS_PAGE_CLASS => patch_events_page_requirement_row(class_name, &mut out)?,
        EVENTS_REPOSITORY_CLASS => patch_events_repository_disable_events(class_name, &mut out)?,
        REQUIREMENT_PROGRESS_CLASS => patch_requirement_get_met(class_name, &mut out)?,
        ACCOUNT_SWITCHER_CLASS => patch_account_switcher_discord_link(class_name, &mut out)?,
        LOCAL_SKIN_OVERRIDE_CLASS => patch_local_skin_override(class_name, &mut out)?,
        PLAYER_SKIN_CACHE_CLASS => {
            let skin_changed = patch_player_skin_cache_override(class_name, &mut out)?;
            let cape_changed = patch_player_skin_cache_cape(class_name, &mut out)?;
            skin_changed || cape_changed
        }
        _ => false,
    };
    if changed { Ok(Some(out)) } else { Ok(patched) }
}

fn patch_oneconfig_class(class_name: &str, bytes: &[u8]) -> Result<Option<Vec<u8>>, BrandError> {
    let patched = patch_class_with(
        class_name,
        bytes,
        transform_oneconfig_annotation_value,
        transform_oneconfig_string_literal,
    )?;
    if class_name != ONECONFIG_HUD_ISLAND_CLASS {
        return Ok(patched);
    }
    let mut out = match &patched {
        Some(patched) => patched.clone(),
        None => bytes.to_vec(),
    };
    if patch_hud_island_brand_marks(class_name, &mut out)? {
        Ok(Some(out))
    } else {
        Ok(patched)
    }
}

fn patch_class_with<A, S>(
    class_name: &str,
    bytes: &[u8],
    transform_annotation: A,
    transform_string: S,
) -> Result<Option<Vec<u8>>, BrandError>
where
    A: Fn(&str, &str) -> Option<String>,
    S: Fn(&str, &str) -> Option<String>,
{
    let parsed = parse_class(class_name, bytes)?;
    let mut entries = parsed.entries;
    let mut appended: Vec<String> = Vec::new();
    let mut changed = false;

    // Annotation/default copy is stored directly as UTF-8 constants and is
    // rewritten in place first.  Doing this before the String literal pass
    // means a display string shared between an annotation and a String
    // constant is patched once and the class stays byte-identical when the
    // patcher runs over an already branded jar.
    for index in 1..parsed.count {
        let Some(entry) = entries[index].as_ref() else {
            continue;
        };
        if entry.tag != 1 {
            continue;
        }
        let Some(text) = entry.utf8.as_deref() else {
            continue;
        };
        let Some(replaced) = transform_annotation(class_name, text) else {
            continue;
        };
        if let Some(entry) = entries[index].as_mut() {
            entry.utf8 = Some(replaced);
            changed = true;
        }
    }

    for index in 1..parsed.count {
        let Some(entry) = entries[index].as_ref() else {
            continue;
        };
        if entry.tag != 8 {
            continue;
        }
        let target = entry.u16_at(1) as usize;
        let Some(target_entry) = entries.get(target).and_then(Option::as_ref) else {
            continue;
        };
        let Some(text) = target_entry.utf8.as_deref() else {
            continue;
        };
        let Some(replaced) = transform_string(class_name, text) else {
            continue;
        };
        let new_index = match appended.iter().position(|item| item == &replaced) {
            Some(pos) => parsed.count + pos,
            None => {
                appended.push(replaced);
                parsed.count + appended.len() - 1
            }
        };
        let new_index = u16::try_from(new_index).map_err(|_| BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        })?;
        if let Some(entry) = entries[index].as_mut() {
            entry.raw[1..3].copy_from_slice(&new_index.to_be_bytes());
            changed = true;
        }
    }

    if !changed {
        return Ok(None);
    }

    let new_count = parsed.count + appended.len();
    if new_count > u16::MAX as usize {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        });
    }

    let mut out = Vec::with_capacity(bytes.len() + 256);
    out.extend_from_slice(&bytes[0..4]);
    out.extend_from_slice(&parsed.minor.to_be_bytes());
    out.extend_from_slice(&parsed.major.to_be_bytes());
    out.extend_from_slice(&(new_count as u16).to_be_bytes());
    for index in 1..parsed.count {
        let Some(entry) = entries[index].as_ref() else {
            continue;
        };
        if entry.tag == 1
            && let Some(text) = &entry.utf8
        {
            if entry.raw.len() >= 3 {
                let old_len = u16::from_be_bytes([entry.raw[1], entry.raw[2]]) as usize;
                if old_len == text.len() && entry.raw.len() == 3 + old_len && entry.raw[3..] == *text.as_bytes() {
                    out.extend_from_slice(&entry.raw);
                    continue;
                }
            }
            if text.len() > u16::MAX as usize {
                return Err(BrandError::Class {
                    class: class_name.to_owned(),
                    reason: "utf8 constant is too long".into(),
                });
            }
            out.push(1);
            out.extend_from_slice(&(text.len() as u16).to_be_bytes());
            out.extend_from_slice(text.as_bytes());
        } else {
            out.extend_from_slice(&entry.raw);
        }
    }
    for text in &appended {
        if text.len() > u16::MAX as usize {
            return Err(BrandError::Class {
                class: class_name.to_owned(),
                reason: "utf8 constant is too long".into(),
            });
        }
        out.push(1);
        out.extend_from_slice(&(text.len() as u16).to_be_bytes());
        out.extend_from_slice(text.as_bytes());
    }
    out.extend_from_slice(&bytes[parsed.end..]);
    Ok(Some(out))
}

fn append_cp_entry(
    class_name: &str,
    entries: &mut Vec<Option<CpEntry>>,
    tag: u8,
    raw: &[u8],
) -> Result<u16, BrandError> {
    if entries.len() >= u16::MAX as usize {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        });
    }
    let index = entries.len() as u16;
    let mut bytes = Vec::with_capacity(1 + raw.len());
    bytes.push(tag);
    bytes.extend_from_slice(raw);
    entries.push(Some(CpEntry {
        tag,
        raw: bytes,
        utf8: None,
    }));
    Ok(index)
}

fn append_cp_utf8(
    class_name: &str,
    entries: &mut Vec<Option<CpEntry>>,
    text: &str,
) -> Result<u16, BrandError> {
    if text.len() > u16::MAX as usize {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: "utf8 constant is too long".into(),
        });
    }
    if entries.len() >= u16::MAX as usize {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        });
    }
    let index = entries.len() as u16;
    let mut raw = Vec::with_capacity(3 + text.len());
    raw.push(1);
    raw.extend_from_slice(&(text.len() as u16).to_be_bytes());
    raw.extend_from_slice(text.as_bytes());
    entries.push(Some(CpEntry {
        tag: 1,
        raw,
        utf8: Some(text.to_owned()),
    }));
    Ok(index)
}

fn append_cp_pair(
    class_name: &str,
    entries: &mut Vec<Option<CpEntry>>,
    tag: u8,
    first: u16,
    second: u16,
) -> Result<u16, BrandError> {
    let mut raw = Vec::with_capacity(4);
    raw.extend_from_slice(&first.to_be_bytes());
    raw.extend_from_slice(&second.to_be_bytes());
    append_cp_entry(class_name, entries, tag, &raw)
}

fn cp_entry_utf8(entries: &[Option<CpEntry>], index: usize) -> Option<&str> {
    entries.get(index)?.as_ref()?.utf8.as_deref()
}

fn cp_entry_class_name(entries: &[Option<CpEntry>], index: usize) -> Option<&str> {
    let entry = entries.get(index)?.as_ref()?;
    if entry.tag != 7 {
        return None;
    }
    cp_entry_utf8(entries, entry.u16_at(1) as usize)
}

fn cp_entry_method_ref(
    entries: &[Option<CpEntry>],
    owner: &str,
    name: &str,
    desc: &str,
) -> Option<u16> {
    for (index, slot) in entries.iter().enumerate().skip(1) {
        let Some(entry) = slot.as_ref() else {
            continue;
        };
        if entry.tag != 10 {
            continue;
        }
        let class_index = entry.u16_at(1) as usize;
        let nat_index = entry.u16_at(3) as usize;
        let Some(nat) = entries.get(nat_index).and_then(Option::as_ref) else {
            continue;
        };
        if nat.tag == 12
            && cp_entry_class_name(entries, class_index) == Some(owner)
            && cp_entry_utf8(entries, nat.u16_at(1) as usize) == Some(name)
            && cp_entry_utf8(entries, nat.u16_at(3) as usize) == Some(desc)
        {
            return u16::try_from(index).ok();
        }
    }
    None
}

fn find_or_append_method_ref(
    class_name: &str,
    entries: &mut Vec<Option<CpEntry>>,
    owner: &str,
    name: &str,
    desc: &str,
) -> Result<u16, BrandError> {
    if let Some(index) = cp_entry_method_ref(entries, owner, name, desc) {
        return Ok(index);
    }
    let owner_index = append_cp_utf8(class_name, entries, owner)?;
    let class_index = append_cp_entry(
        class_name,
        entries,
        7,
        &owner_index.to_be_bytes(),
    )?;
    let name_index = append_cp_utf8(class_name, entries, name)?;
    let desc_index = append_cp_utf8(class_name, entries, desc)?;
    let nat_index = append_cp_pair(
        class_name,
        entries,
        12,
        name_index,
        desc_index,
    )?;
    append_cp_pair(class_name, entries, 10, class_index, nat_index)
}

fn rebuild_class_with_pool(
    class_name: &str,
    bytes: &[u8],
    parsed: &ParsedClass,
    entries: &[Option<CpEntry>],
) -> Result<Vec<u8>, BrandError> {
    if entries.len() > u16::MAX as usize {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        });
    }
    let mut out = Vec::with_capacity(bytes.len() + 256);
    out.extend_from_slice(&bytes[0..4]);
    out.extend_from_slice(&parsed.minor.to_be_bytes());
    out.extend_from_slice(&parsed.major.to_be_bytes());
    out.extend_from_slice(&(entries.len() as u16).to_be_bytes());
    for slot in entries.iter().skip(1) {
        if let Some(entry) = slot {
            out.extend_from_slice(&entry.raw);
        }
    }
    out.extend_from_slice(&bytes[parsed.end..]);
    Ok(out)
}

fn patch_local_skin_override(
    class_name: &str,
    bytes: &mut Vec<u8>,
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some((code_start, code_len)) = method_code_range(bytes, &parsed, "forPlayer") else {
        return Ok(false);
    };
    if code_len != 14 {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: format!("unexpected forPlayer bytecode length {code_len}"),
        });
    }
    let code = bytes[code_start..code_start + code_len].to_vec();
    // Fixed layout (straight-line, no dead code after areturn):
    //   aload_0; ldc #17; invokestatic checkNotNullParameter;
    //   aload_0; invokestatic RemoteSkinBridge.forPlayer; nop; nop; nop; areturn
    // The JVM type-checking verifier (class file 65+) requires a stack map
    // frame at the start of every basic block, including unreachable bytes
    // after an unconditional return.  Keeping the method 14 bytes long but
    // padding *before* the final areturn avoids dead code entirely, so the
    // original Code attribute (max_stack=2, max_locals=1, no StackMapTable,
    // LineNumberTable offset 6, LocalVariableTable length 14) stays valid.
    let already_fixed = code[0] == 0x2a
        && code[1] == 0x12
        && code[3] == 0xb8
        && code[6] == 0x2a
        && code[7] == 0xb8
        && code[10] == 0x00
        && code[11] == 0x00
        && code[12] == 0x00
        && code[13] == 0xb0;
    if already_fixed {
        return Ok(false);
    }
    let original = code[0] == 0x2a
        && code[1] == 0x12
        && code[3] == 0xb8
        && code[6] == 0xb2
        && code[9] == 0x2a
        && code[10] == 0xb6
        && code[13] == 0xb0;
    // Older patched jars ended with areturn; nop; nop; nop.  Those trailing
    // nops are dead code without a stack map frame, so repair them in place.
    let legacy_broken = code[0] == 0x2a
        && code[1] == 0x12
        && code[3] == 0xb8
        && code[6] == 0x2a
        && code[7] == 0xb8
        && code[10] == 0xb0
        && code[11..14].iter().all(|&byte| byte == 0);
    if !original && !legacy_broken {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: "unexpected forPlayer bytecode".into(),
        });
    }
    let mut entries = parsed.entries.clone();
    let bridge_index = find_or_append_method_ref(
        class_name,
        &mut entries,
        "org/polyfrost/polyplus/client/cosmetics/RemoteSkinBridge",
        "forPlayer",
        "(Ljava/util/UUID;)Lorg/polyfrost/polyplus/client/gui/preview/PreviewSkin;",
    )?;
    let mut rewritten = Vec::with_capacity(14);
    rewritten.extend_from_slice(&code[0..6]);
    rewritten.push(0x2a);
    rewritten.push(0xb8);
    rewritten.extend_from_slice(&bridge_index.to_be_bytes());
    rewritten.extend_from_slice(&[0x00, 0x00, 0x00]);
    rewritten.push(0xb0);
    let mut out = bytes.clone();
    out[code_start..code_start + 14].copy_from_slice(&rewritten);
    *bytes = rebuild_class_with_pool(class_name, &out, &parsed, &entries)?;
    Ok(true)
}

fn patch_player_skin_cache_override(
    class_name: &str,
    bytes: &mut Vec<u8>,
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some((code_start, code_len)) = method_code_range(bytes, &parsed, "apply") else {
        return Ok(false);
    };
    let owner = class_name.trim_end_matches(".class");
    let Some(body_ref) = cp_method_ref(
        &parsed,
        owner,
        "bodyId",
        "(Lnet/minecraft/world/entity/player/PlayerSkin;)Ljava/lang/String;",
    ) else {
        return Ok(false);
    };
    let Some(stale_ref) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/cosmetics/MojangSkinService",
        "isStaleLocalSkin",
        "(Ljava/util/UUID;Ljava/lang/String;)Z",
    ) else {
        return Ok(false);
    };
    let code = &bytes[code_start..code_start + code_len];
    let mut found = None;
    if code.len() >= 10 {
        for offset in 0..=code.len() - 10 {
            if code[offset] == 0x2b
                && code[offset + 1] == 0x2a
                && code[offset + 2] == 0x2d
                && code[offset + 3] == 0xb7
                && u16::from_be_bytes([code[offset + 4], code[offset + 5]]) as usize == body_ref
                && code[offset + 6] == 0xb8
                && u16::from_be_bytes([code[offset + 7], code[offset + 8]]) as usize == stale_ref
                && code[offset + 9] == 0x99
            {
                found = Some(offset);
                break;
            }
        }
    }
    let Some(offset) = found else {
        return Ok(false);
    };
    let mut out = bytes.clone();
    out[code_start + offset] = 0x04;
    for byte in &mut out[code_start + offset + 1..code_start + offset + 9] {
        *byte = 0x00;
    }
    *bytes = out;
    Ok(true)
}

fn patch_player_skin_cache_cape(
    class_name: &str,
    bytes: &mut Vec<u8>,
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some((code_start, code_len)) = method_code_range(bytes, &parsed, "cape") else {
        return Ok(false);
    };
    let Some(resolve_ref) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/cosmetics/capes/CapeCache",
        "resolve",
        "(Ljava/util/UUID;Ljava/lang/String;Ljava/lang/String;Lorg/polyfrost/polyplus/client/cosmetics/access/VanillaCapeLookup;)Lorg/polyfrost/polyplus/client/cosmetics/capes/CapeLook;",
    ) else {
        return Ok(false);
    };
    let code = &bytes[code_start..code_start + code_len];
    let mut found = None;
    if code.len() >= 3 {
        for offset in 0..=code.len() - 3 {
            if code[offset] == 0xb6
                && u16::from_be_bytes([code[offset + 1], code[offset + 2]]) as usize == resolve_ref
            {
                found = Some(offset);
                break;
            }
        }
    }
    let Some(offset) = found else {
        return Ok(false);
    };
    let mut entries = parsed.entries.clone();
    let bridge_index = find_or_append_method_ref(
        class_name,
        &mut entries,
        "org/polyfrost/polyplus/client/cosmetics/RemoteSkinBridge",
        "resolveCape",
        "(Lorg/polyfrost/polyplus/client/cosmetics/capes/CapeCache;Ljava/util/UUID;Ljava/lang/String;Ljava/lang/String;Lorg/polyfrost/polyplus/client/cosmetics/access/VanillaCapeLookup;)Lorg/polyfrost/polyplus/client/cosmetics/capes/CapeLook;",
    )?;
    let mut out = bytes.clone();
    out[code_start + offset] = 0xb8;
    out[code_start + offset + 1..code_start + offset + 3]
        .copy_from_slice(&bridge_index.to_be_bytes());
    if entries.len() == parsed.entries.len() {
        *bytes = out;
    } else {
        *bytes = rebuild_class_with_pool(class_name, &out, &parsed, &entries)?;
    }
    Ok(true)
}

fn cp_utf8(parsed: &ParsedClass, index: usize) -> Option<&str> {
    parsed.entries.get(index)?.as_ref()?.utf8.as_deref()
}

fn cp_class_name<'a>(parsed: &'a ParsedClass, index: usize) -> Option<&'a str> {
    let entry = parsed.entries.get(index)?.as_ref()?;
    if entry.tag != 7 {
        return None;
    }
    cp_utf8(parsed, entry.u16_at(1) as usize)
}

fn cp_method_ref(parsed: &ParsedClass, owner: &str, name: &str, desc: &str) -> Option<usize> {
    for (index, slot) in parsed.entries.iter().enumerate() {
        let Some(entry) = slot.as_ref() else {
            continue;
        };
        if entry.tag != 10 {
            continue;
        }
        let class_index = entry.u16_at(1) as usize;
        let nat_index = entry.u16_at(3) as usize;
        let Some(nat) = parsed.entries.get(nat_index).and_then(Option::as_ref) else {
            continue;
        };
        if nat.tag == 12
            && cp_class_name(parsed, class_index) == Some(owner)
            && cp_utf8(parsed, nat.u16_at(1) as usize) == Some(name)
            && cp_utf8(parsed, nat.u16_at(3) as usize) == Some(desc)
        {
            return Some(index);
        }
    }
    None
}

fn skip_member(bytes: &[u8], pos: usize) -> Option<usize> {
    let u16_at = |pos: usize| -> Option<u16> {
        bytes
            .get(pos..pos.checked_add(2)?)
            .map(|raw| u16::from_be_bytes([raw[0], raw[1]]))
    };
    let u32_at = |pos: usize| -> Option<u32> {
        bytes
            .get(pos..pos.checked_add(4)?)
            .map(|raw| u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
    };
    let attr_count = u16_at(pos + 6)? as usize;
    let mut attr_pos = pos + 8;
    for _ in 0..attr_count {
        let len = u32_at(attr_pos + 2)? as usize;
        attr_pos = attr_pos.checked_add(6)?.checked_add(len)?;
        if attr_pos > bytes.len() {
            return None;
        }
    }
    Some(attr_pos)
}

/// Returns the absolute `(start, len)` of a method's `Code` bytecode, if the
/// class defines that method with a `Code` attribute.
fn method_code_range(
    bytes: &[u8],
    parsed: &ParsedClass,
    method: &str,
) -> Option<(usize, usize)> {
    let u16_at = |pos: usize| -> Option<u16> {
        bytes
            .get(pos..pos.checked_add(2)?)
            .map(|raw| u16::from_be_bytes([raw[0], raw[1]]))
    };
    let u32_at = |pos: usize| -> Option<u32> {
        bytes
            .get(pos..pos.checked_add(4)?)
            .map(|raw| u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
    };
    let mut pos = parsed.end.checked_add(6)?;
    let interfaces = u16_at(pos)? as usize;
    pos = pos
        .checked_add(2)?
        .checked_add(interfaces.checked_mul(2)?)?;
    let fields = u16_at(pos)? as usize;
    pos = pos.checked_add(2)?;
    for _ in 0..fields {
        pos = skip_member(bytes, pos)?;
    }
    let methods = u16_at(pos)? as usize;
    pos = pos.checked_add(2)?;
    for _ in 0..methods {
        let name_index = u16_at(pos.checked_add(2)?)? as usize;
        let attr_count = u16_at(pos.checked_add(6)?)? as usize;
        let target = cp_utf8(parsed, name_index) == Some(method);
        let mut attr_pos = pos.checked_add(8)?;
        for _ in 0..attr_count {
            let attr_name_index = u16_at(attr_pos)? as usize;
            let attr_len = u32_at(attr_pos.checked_add(2)?)? as usize;
            let data = attr_pos.checked_add(6)?;
            if target && cp_utf8(parsed, attr_name_index) == Some("Code") {
                let code_len = u32_at(data.checked_add(4)?)? as usize;
                let code_start = data.checked_add(8)?;
                if code_start.checked_add(code_len)? > bytes.len() {
                    return None;
                }
                return Some((code_start, code_len));
            }
            attr_pos = data.checked_add(attr_len)?;
            if attr_pos > bytes.len() {
                return None;
            }
        }
        pos = attr_pos;
    }
    None
}

struct MethodCodeAttr {
    attr_len_pos: usize,
    max_stack_pos: usize,
    code_len_pos: usize,
    code_start: usize,
    code_len: usize,
    attr_len: u32,
}

/// Locate a method's `Code` attribute together with the positions needed to
/// grow the bytecode array in place.
fn method_code_attr(
    bytes: &[u8],
    parsed: &ParsedClass,
    method: &str,
    desc: &str,
) -> Option<MethodCodeAttr> {
    let u16_at = |pos: usize| -> Option<u16> {
        bytes
            .get(pos..pos.checked_add(2)?)
            .map(|raw| u16::from_be_bytes([raw[0], raw[1]]))
    };
    let u32_at = |pos: usize| -> Option<u32> {
        bytes
            .get(pos..pos.checked_add(4)?)
            .map(|raw| u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
    };
    let mut pos = parsed.end.checked_add(6)?;
    let interfaces = u16_at(pos)? as usize;
    pos = pos
        .checked_add(2)?
        .checked_add(interfaces.checked_mul(2)?)?;
    let fields = u16_at(pos)? as usize;
    pos = pos.checked_add(2)?;
    for _ in 0..fields {
        pos = skip_member(bytes, pos)?;
    }
    let methods = u16_at(pos)? as usize;
    pos = pos.checked_add(2)?;
    for _ in 0..methods {
        let name_index = u16_at(pos.checked_add(2)?)? as usize;
        let desc_index = u16_at(pos.checked_add(4)?)? as usize;
        let attr_count = u16_at(pos.checked_add(6)?)? as usize;
        let target = cp_utf8(parsed, name_index) == Some(method)
            && cp_utf8(parsed, desc_index) == Some(desc);
        let mut attr_pos = pos.checked_add(8)?;
        for _ in 0..attr_count {
            let attr_name_index = u16_at(attr_pos)? as usize;
            let attr_len_pos = attr_pos.checked_add(2)?;
            let attr_len = u32_at(attr_len_pos)? as usize;
            let data = attr_pos.checked_add(6)?;
            if target && cp_utf8(parsed, attr_name_index) == Some("Code") {
                let code_len_pos = data.checked_add(4)?;
                let code_len = u32_at(code_len_pos)? as usize;
                let code_start = data.checked_add(8)?;
                if code_start.checked_add(code_len)? > bytes.len() {
                    return None;
                }
                return Some(MethodCodeAttr {
                    attr_len_pos,
                    max_stack_pos: data,
                    code_len_pos,
                    code_start,
                    code_len,
                    attr_len: attr_len as u32,
                });
            }
            attr_pos = data.checked_add(attr_len)?;
            if attr_pos > bytes.len() {
                return None;
            }
        }
        pos = attr_pos;
    }
    None
}

fn cp_float_index(parsed: &ParsedClass, value: f32) -> Option<usize> {
    let mut found = None;
    for (index, slot) in parsed.entries.iter().enumerate() {
        let Some(entry) = slot.as_ref() else {
            continue;
        };
        if entry.tag != 4 || entry.raw.len() != 5 {
            continue;
        }
        let bits = u32::from_be_bytes([entry.raw[1], entry.raw[2], entry.raw[3], entry.raw[4]]);
        if f32::from_bits(bits) == value {
            if found.is_some() {
                return None;
            }
            found = Some(index);
        }
    }
    found
}

fn cp_raw_offset(parsed: &ParsedClass, index: usize) -> Option<usize> {
    let mut pos = 10usize;
    for current in 1..parsed.count {
        let Some(entry) = parsed.entries[current].as_ref() else {
            // Long and double constants occupy two pool slots; the second
            // slot has no bytes of its own.
            continue;
        };
        if current == index {
            return Some(pos);
        }
        pos = pos.checked_add(entry.raw.len())?;
    }
    None
}

fn replace_cp_float(bytes: &mut [u8], parsed: &ParsedClass, from: f32, to: f32) -> bool {
    let Some(index) = cp_float_index(parsed, from) else {
        return false;
    };
    let Some(offset) = cp_raw_offset(parsed, index) else {
        return false;
    };
    if offset + 5 > bytes.len() {
        return false;
    }
    bytes[offset + 1..offset + 5].copy_from_slice(&to.to_bits().to_be_bytes());
    true
}

fn cp_class_index(parsed: &ParsedClass, name: &str) -> Option<usize> {
    for (index, slot) in parsed.entries.iter().enumerate() {
        let Some(entry) = slot.as_ref() else {
            continue;
        };
        if entry.tag == 7 && cp_class_name(parsed, index) == Some(name) {
            return Some(index);
        }
    }
    None
}

fn utf8_constant(text: &str) -> Vec<u8> {
    debug_assert!(text.len() <= u16::MAX as usize);
    let mut out = vec![1];
    out.extend_from_slice(&(text.len() as u16).to_be_bytes());
    out.extend_from_slice(text.as_bytes());
    out
}

fn append_cp_entries(
    class_name: &str,
    bytes: &[u8],
    extra: &[Vec<u8>],
) -> Result<Vec<u8>, BrandError> {
    if extra.is_empty() {
        return Ok(bytes.to_vec());
    }
    let parsed = parse_class(class_name, bytes)?;
    let new_count = parsed.count + extra.len();
    if new_count > u16::MAX as usize {
        return Err(BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        });
    }
    let mut out = Vec::with_capacity(bytes.len() + extra.iter().map(Vec::len).sum::<usize>());
    out.extend_from_slice(&bytes[0..8]);
    out.extend_from_slice(&(new_count as u16).to_be_bytes());
    out.extend_from_slice(&bytes[10..parsed.end]);
    for entry in extra {
        out.extend_from_slice(entry);
    }
    out.extend_from_slice(&bytes[parsed.end..]);
    Ok(out)
}

fn append_method_ref(
    class_name: &str,
    bytes: &[u8],
    owner: &str,
    class_index: Option<usize>,
    name: &str,
    desc: &str,
) -> Result<(Vec<u8>, u16), BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let mut next = u16::try_from(parsed.count).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool is full".into(),
    })?;
    let mut alloc = || -> Result<u16, BrandError> {
        let index = next;
        next = next.checked_add(1).ok_or_else(|| BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        })?;
        Ok(index)
    };
    let mut extra: Vec<Vec<u8>> = Vec::new();
    let class_index = match class_index {
        Some(index) => u16::try_from(index).map_err(|_| BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool index is out of range".into(),
        })?,
        None => {
            let owner_utf8 = alloc()?;
            extra.push(utf8_constant(owner));
            let class_idx = alloc()?;
            let mut class = vec![7];
            class.extend_from_slice(&owner_utf8.to_be_bytes());
            extra.push(class);
            class_idx
        }
    };
    let name_index = alloc()?;
    extra.push(utf8_constant(name));
    let desc_index = alloc()?;
    extra.push(utf8_constant(desc));
    let nat_index = alloc()?;
    let mut nat = vec![12];
    nat.extend_from_slice(&name_index.to_be_bytes());
    nat.extend_from_slice(&desc_index.to_be_bytes());
    extra.push(nat);
    let method_index = alloc()?;
    let mut method = vec![10];
    method.extend_from_slice(&class_index.to_be_bytes());
    method.extend_from_slice(&nat_index.to_be_bytes());
    extra.push(method);
    let out = append_cp_entries(class_name, bytes, &extra)?;
    Ok((out, method_index))
}

/// Hide the old "Z" mark in the in-game watermark: draw the icon at the same
/// height as the wordmark (11dp) and make the coloured shadow copy zero-sized
/// so the PNG icon is not drawn twice.
fn patch_client_watermark(class_name: &str, bytes: &mut Vec<u8>) -> Result<bool, BrandError> {
    let mut changed = false;
    let parsed = parse_class(class_name, bytes)?;
    changed |= replace_cp_float(bytes, &parsed, 114.05263, 108.05263);
    changed |= replace_cp_float(bytes, &parsed, 17.0, 11.0);

    let parsed = parse_class(class_name, bytes)?;
    let Some(copy) = cp_method_ref(
        &parsed,
        "androidx/compose/ui/graphics/Color",
        "copy-wmQWz5c$default",
        "(JFFFFILjava/lang/Object;)J",
    ) else {
        return Ok(changed);
    };
    let Some((start, len)) = method_code_range(bytes, &parsed, "Content") else {
        return Ok(changed);
    };
    let copy = u16::try_from(copy).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    let pattern = [0xb8, (copy >> 8) as u8, copy as u8, 0x17, 0x05];
    let code = &bytes[start..start + len];
    let mut hits = Vec::new();
    if code.len() >= pattern.len() {
        for offset in 0..=code.len() - pattern.len() {
            if code[offset..offset + pattern.len()] == pattern {
                hits.push(offset);
            }
        }
    }
    if hits.len() == 1 {
        // fload 5 (unit) -> fconst_0; nop: the shadow copy collapses to 0x0.
        let at = start + hits[0] + 3;
        bytes[at] = 0x0b;
        bytes[at + 1] = 0x00;
        changed = true;
    }
    Ok(changed)
}

/// On the onboarding watermark page the icon was 28dp beside an 18dp wordmark;
/// use 18dp so the square app icon matches the text height.
fn patch_onboarding_logo(class_name: &str, bytes: &mut Vec<u8>) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some(wide) = cp_float_index(&parsed, 28.0) else {
        return Ok(false);
    };
    let Some(text_height) = cp_float_index(&parsed, 18.0) else {
        return Ok(false);
    };
    let Some((start, len)) = method_code_range(bytes, &parsed, "WatermarkPage") else {
        return Ok(false);
    };
    let wide = u16::try_from(wide).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    let text_height = u16::try_from(text_height).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    let pattern = [0x13, (wide >> 8) as u8, wide as u8];
    let code = &bytes[start..start + len];
    let mut hits = Vec::new();
    if code.len() >= pattern.len() {
        for offset in 0..=code.len() - pattern.len() {
            if code[offset..offset + pattern.len()] == pattern {
                hits.push(offset);
            }
        }
    }
    if hits.len() == 1 {
        let at = start + hits[0];
        bytes[at + 1..at + 3].copy_from_slice(&text_height.to_be_bytes());
        return Ok(true);
    }
    Ok(false)
}

/// The lobby footer icon is normally resolved by `LobbyIcon` (which appends
/// `.svg`); call `ThemedIcon` with the raster footer PNG path instead so the
/// app icon keeps its full colour and rounded corners.
fn patch_lobby_footer_logo(class_name: &str, bytes: &mut Vec<u8>) -> Result<bool, BrandError> {
    const DESC: &str = "(Ljava/lang/String;JFLandroidx/compose/ui/Modifier;Landroidx/compose/runtime/Composer;II)V";
    let parsed = parse_class(class_name, bytes)?;
    let Some(old_ref) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/gui/lobbyshell/LobbyKitKt",
        "LobbyIcon-BazWgJc",
        DESC,
    ) else {
        return Ok(false);
    };
    let (new_ref, out) = match cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/gui/PolyPlusShapesKt",
        "ThemedIcon-BazWgJc",
        DESC,
    ) {
        Some(index) => (index, bytes.clone()),
        None => {
            let owner = "org/polyfrost/polyplus/client/gui/PolyPlusShapesKt";
            let (out, index) = append_method_ref(
                class_name,
                bytes,
                owner,
                cp_class_index(&parsed, owner),
                "ThemedIcon-BazWgJc",
                DESC,
            )?;
            (index as usize, out)
        }
    };
    let parsed = parse_class(class_name, &out)?;
    let Some((start, len)) = method_code_range(&out, &parsed, "Footer") else {
        return Ok(false);
    };
    let old_ref = u16::try_from(old_ref).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    let new_ref = u16::try_from(new_ref).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    if len < 590 {
        return Ok(false);
    }
    let at = start + 587;
    if out[at] != 0xb8 {
        return Ok(false);
    }
    let operand = u16::from_be_bytes([out[at + 1], out[at + 2]]);
    if operand == new_ref {
        return Ok(false);
    }
    if operand != old_ref {
        return Ok(false);
    }
    let mut out = out;
    out[at + 1..at + 3].copy_from_slice(&new_ref.to_be_bytes());
    *bytes = out;
    Ok(true)
}

/// The header wordmark passed the `"logo"` key to `LobbyIcon`, which
/// appends `.svg` and tints the result.  The raster app icon used for
/// Zuchito is full colour, so point the String literal at the PNG path and
/// call `ThemedIcon` directly (matching the footer fix).
fn patch_wordmark_logo(class_name: &str, bytes: &mut Vec<u8>) -> Result<bool, BrandError> {
    const DESC: &str =
        "(Ljava/lang/String;JFLandroidx/compose/ui/Modifier;Landroidx/compose/runtime/Composer;II)V";
    let parsed = parse_class(class_name, bytes)?;
    let Some(old_ref) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/gui/lobbyshell/LobbyKitKt",
        "LobbyIcon-BazWgJc",
        DESC,
    ) else {
        return Ok(false);
    };
    let Some(logo_string) = (1..parsed.count).find(|&index| {
        let Some(entry) = parsed.entries[index].as_ref() else {
            return false;
        };
        entry.tag == 8 && cp_utf8(&parsed, entry.u16_at(1) as usize) == Some("logo")
    }) else {
        return Ok(false);
    };
    let Some((start, len)) = method_code_range(bytes, &parsed, "Wordmark") else {
        return Ok(false);
    };
    let old_ref = u16::try_from(old_ref).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    if logo_string > u8::MAX as usize || len < 1004 {
        return Ok(false);
    }
    // 977: ldc #237 ("logo"); 1001: invokestatic LobbyIcon-BazWgJc.
    if bytes[start + 977] != 0x12
        || bytes[start + 978] != logo_string as u8
        || bytes[start + 1001] != 0xb8
        || u16::from_be_bytes([bytes[start + 1002], bytes[start + 1003]]) != old_ref
    {
        return Ok(false);
    }

    let (new_ref, with_ref) = match cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/gui/PolyPlusShapesKt",
        "ThemedIcon-BazWgJc",
        DESC,
    ) {
        Some(index) => (index, bytes.clone()),
        None => {
            let owner = "org/polyfrost/polyplus/client/gui/PolyPlusShapesKt";
            let (out, index) = append_method_ref(
                class_name,
                bytes,
                owner,
                cp_class_index(&parsed, owner),
                "ThemedIcon-BazWgJc",
                DESC,
            )?;
            (index as usize, out)
        }
    };
    let parsed = parse_class(class_name, &with_ref)?;
    let png_utf8 = u16::try_from(parsed.count).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool is full".into(),
    })?;
    let mut out = append_cp_entries(
        class_name,
        &with_ref,
        &[utf8_constant(MAIN_MENU_LOGO_PNG)],
    )?;
    let parsed = parse_class(class_name, &out)?;
    let Some(string_offset) = cp_raw_offset(&parsed, logo_string) else {
        return Ok(false);
    };
    if string_offset + 3 > out.len() || out[string_offset] != 8 {
        return Ok(false);
    }
    out[string_offset + 1..string_offset + 3].copy_from_slice(&png_utf8.to_be_bytes());
    let Some((start, len)) = method_code_range(&out, &parsed, "Wordmark") else {
        return Ok(false);
    };
    let new_ref = u16::try_from(new_ref).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    if len < 1004
        || out[start + 1001] != 0xb8
        || u16::from_be_bytes([out[start + 1002], out[start + 1003]]) != old_ref
    {
        return Ok(false);
    }
    out[start + 1002..start + 1004].copy_from_slice(&new_ref.to_be_bytes());
    *bytes = out;
    Ok(true)
}

/// Disable PolyPlus' rotating events (including the Advent Calendar).  The
/// event pill, dock tile, 3D Advent board/winter prop, background click
/// targets and Events page are all driven by `EventsRepository.running`.
/// Its bytecode starts with `if (enabled) events.filter { ... } else emptyList()`;
/// replacing `aload_0; invokevirtual getEnabled` with `iconst_0; nop x3`
/// leaves every offset, branch and stack-map frame untouched while always
/// taking the existing `emptyList()` branch.
fn patch_events_repository_disable_events(
    class_name: &str,
    bytes: &mut [u8],
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some(get_enabled) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/events/EventsRepository",
        "getEnabled",
        "()Z",
    )
    .and_then(|index| u16::try_from(index).ok())
    else {
        return Ok(false);
    };
    let Some(layout) = method_code_attr(
        bytes,
        &parsed,
        "running",
        "(Ljava/time/Instant;)Ljava/util/List;",
    ) else {
        return Ok(false);
    };
    let code = &mut bytes[layout.code_start..layout.code_start + layout.code_len];
    if code.len() < 16 {
        return Ok(false);
    }
    let patched_prefix = [0x03, 0x00, 0x00, 0x00];
    if code[11..15] == patched_prefix && code[15] == 0x99 {
        return Ok(false);
    }
    if code[11] == 0x2a
        && code[12] == 0xb6
        && u16::from_be_bytes([code[13], code[14]]) == get_enabled
        && code[15] == 0x99
    {
        code[11..15].copy_from_slice(&patched_prefix);
        return Ok(true);
    }
    Ok(false)
}

/// Skip the "Link Discord" button in the event requirement row.  The row only
/// reaches this branch when the requirement is a linked account; replacing the
/// `getType()` call with `pop; aconst_null` makes the following
/// `if_acmpne` always jump over the button block with a balanced stack.
fn patch_events_page_requirement_row(
    class_name: &str,
    bytes: &mut Vec<u8>,
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some(get_type) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/network/http/responses/RequirementProgress",
        "getType",
        "()Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;",
    ) else {
        return Ok(false);
    };
    let Some((start, len)) = method_code_range(bytes, &parsed, "RequirementRow") else {
        return Ok(false);
    };
    let get_type = u16::try_from(get_type).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    if len < 1375 {
        return Ok(false);
    }
    let at = start + 1366;
    if bytes[at] != 0xb6
        || u16::from_be_bytes([bytes[at + 1], bytes[at + 2]]) != get_type
        || bytes[at + 3] != 0xb2
        || bytes[at + 6] != 0xa6
    {
        return Ok(false);
    }
    bytes[at..at + 3].copy_from_slice(&[0x57, 0x01, 0x00]);
    Ok(true)
}

/// Treat a linked-account requirement as met so event doors no longer depend
/// on Discord.  `Objects.equals(type, LinkedAccount) | met` is branch-free and
/// keeps the method's stack map valid.
fn patch_requirement_get_met(
    class_name: &str,
    bytes: &mut Vec<u8>,
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some(layout) = method_code_attr(bytes, &parsed, "getMet", "()Z") else {
        return Ok(false);
    };
    let original = &bytes[layout.code_start..layout.code_start + layout.code_len];
    if original.len() != 5 || original[0] != 0x2a || original[1] != 0xb4 || original[4] != 0xac {
        return Ok(false);
    }
    let met_field = u16::from_be_bytes([original[2], original[3]]);
    let Some(progress_class) = cp_class_index(
        &parsed,
        "org/polyfrost/polyplus/client/network/http/responses/RequirementProgress",
    ) else {
        return Ok(false);
    };
    let Some(type_class) = cp_class_index(
        &parsed,
        "org/polyfrost/polyplus/client/network/http/responses/RequirementType",
    ) else {
        return Ok(false);
    };
    let progress_class = u16::try_from(progress_class).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    let type_class = u16::try_from(type_class).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;

    let base = parsed.count;
    let mut extra: Vec<Vec<u8>> = Vec::new();
    let mut next = base;
    let mut push = |entry: Vec<u8>, next: &mut usize| -> Result<u16, BrandError> {
        let index = u16::try_from(*next).map_err(|_| BrandError::Class {
            class: class_name.to_owned(),
            reason: "constant pool is full".into(),
        })?;
        *next += 1;
        extra.push(entry);
        Ok(index)
    };
    let objects_utf8 = push(utf8_constant("java/util/Objects"), &mut next)?;
    let mut objects_class = vec![7];
    objects_class.extend_from_slice(&objects_utf8.to_be_bytes());
    let objects_class = push(objects_class, &mut next)?;
    let equals_utf8 = push(utf8_constant("equals"), &mut next)?;
    let equals_desc = push(
        utf8_constant("(Ljava/lang/Object;Ljava/lang/Object;)Z"),
        &mut next,
    )?;
    let mut equals_nat = vec![12];
    equals_nat.extend_from_slice(&equals_utf8.to_be_bytes());
    equals_nat.extend_from_slice(&equals_desc.to_be_bytes());
    let equals_nat = push(equals_nat, &mut next)?;
    let mut equals_ref = vec![10];
    equals_ref.extend_from_slice(&objects_class.to_be_bytes());
    equals_ref.extend_from_slice(&equals_nat.to_be_bytes());
    let equals_ref = push(equals_ref, &mut next)?;

    let linked_utf8 = push(utf8_constant("LinkedAccount"), &mut next)?;
    let type_desc = push(
        utf8_constant(
            "Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;",
        ),
        &mut next,
    )?;
    let mut linked_nat = vec![12];
    linked_nat.extend_from_slice(&linked_utf8.to_be_bytes());
    linked_nat.extend_from_slice(&type_desc.to_be_bytes());
    let linked_nat = push(linked_nat, &mut next)?;
    let mut linked_ref = vec![9];
    linked_ref.extend_from_slice(&type_class.to_be_bytes());
    linked_ref.extend_from_slice(&linked_nat.to_be_bytes());
    let linked_ref = push(linked_ref, &mut next)?;

    let get_type_utf8 = push(utf8_constant("getType"), &mut next)?;
    let get_type_desc = push(
        utf8_constant("()Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;"),
        &mut next,
    )?;
    let mut get_type_nat = vec![12];
    get_type_nat.extend_from_slice(&get_type_utf8.to_be_bytes());
    get_type_nat.extend_from_slice(&get_type_desc.to_be_bytes());
    let get_type_nat = push(get_type_nat, &mut next)?;
    let mut get_type_ref = vec![10];
    get_type_ref.extend_from_slice(&progress_class.to_be_bytes());
    get_type_ref.extend_from_slice(&get_type_nat.to_be_bytes());
    let get_type_ref = push(get_type_ref, &mut next)?;
    drop(push);

    let with_pool = append_cp_entries(class_name, bytes, &extra)?;
    let parsed = parse_class(class_name, &with_pool)?;
    let Some(layout) = method_code_attr(&with_pool, &parsed, "getMet", "()Z") else {
        return Ok(false);
    };
    if layout.code_len != 5 {
        return Ok(false);
    }
    let mut code = Vec::with_capacity(16);
    code.push(0x2a);
    code.push(0xb6);
    code.extend_from_slice(&get_type_ref.to_be_bytes());
    code.push(0xb2);
    code.extend_from_slice(&linked_ref.to_be_bytes());
    code.push(0xb8);
    code.extend_from_slice(&equals_ref.to_be_bytes());
    code.push(0x2a);
    code.push(0xb4);
    code.extend_from_slice(&met_field.to_be_bytes());
    code.push(0x80);
    code.push(0xac);

    let new_code_len = code.len();
    let delta = new_code_len - layout.code_len;
    let mut out = Vec::with_capacity(with_pool.len() + delta);
    out.extend_from_slice(&with_pool[..layout.code_start]);
    out.extend_from_slice(&code);
    out.extend_from_slice(&with_pool[layout.code_start + layout.code_len..]);
    out[layout.code_len_pos..layout.code_len_pos + 4]
        .copy_from_slice(&(new_code_len as u32).to_be_bytes());
    out[layout.attr_len_pos..layout.attr_len_pos + 4]
        .copy_from_slice(&(layout.attr_len + delta as u32).to_be_bytes());
    let max_stack = u16::from_be_bytes([
        out[layout.max_stack_pos],
        out[layout.max_stack_pos + 1],
    ])
    .max(2);
    out[layout.max_stack_pos..layout.max_stack_pos + 2]
        .copy_from_slice(&max_stack.to_be_bytes());
    *bytes = out;
    grow_full_method_local_variables(
        class_name,
        bytes,
        "getMet",
        "()Z",
        layout.code_len,
        new_code_len,
    )?;
    Ok(true)
}

/// Java 25 rejects a class whose `LocalVariableTable` entry claims a range
/// longer than the method's bytecode.  When bytecode is grown in place, extend
/// entries that covered the whole original method (start_pc 0) so the verifier
/// accepts the class.
fn grow_full_method_local_variables(
    class_name: &str,
    bytes: &mut [u8],
    method: &str,
    desc: &str,
    old_code_len: usize,
    new_code_len: usize,
) -> Result<bool, BrandError> {
    let bad = || BrandError::Class {
        class: class_name.to_owned(),
        reason: "malformed Code attribute".into(),
    };
    let parsed = parse_class(class_name, bytes)?;
    let Some(layout) = method_code_attr(bytes, &parsed, method, desc) else {
        return Ok(false);
    };
    if layout.code_len != new_code_len {
        return Ok(false);
    }
    let new_len = u16::try_from(new_code_len).map_err(|_| bad())?;
    let mut pos = layout
        .code_start
        .checked_add(layout.code_len)
        .ok_or_else(bad)?;
    let exception_count = read_u16(bytes, pos).ok_or_else(bad)? as usize;
    pos = pos
        .checked_add(2)
        .and_then(|pos| pos.checked_add(exception_count.checked_mul(8)?))
        .ok_or_else(bad)?;
    let attr_count = read_u16(bytes, pos).ok_or_else(bad)? as usize;
    pos = pos.checked_add(2).ok_or_else(bad)?;
    let mut changed = false;
    for _ in 0..attr_count {
        let name_index = read_u16(bytes, pos).ok_or_else(bad)? as usize;
        let len = read_u32(bytes, pos.checked_add(2).ok_or_else(bad)?).ok_or_else(bad)? as usize;
        let info = pos.checked_add(6).ok_or_else(bad)?;
        let end = info.checked_add(len).ok_or_else(bad)?;
        if end > bytes.len() {
            return Err(bad());
        }
        if matches!(
            cp_utf8(&parsed, name_index),
            Some("LocalVariableTable" | "LocalVariableTypeTable")
        ) {
            let entry_count = read_u16(bytes, info).ok_or_else(bad)? as usize;
            let mut entry = info.checked_add(2).ok_or_else(bad)?;
            for _ in 0..entry_count {
                if entry.checked_add(10).ok_or_else(bad)? > end {
                    break;
                }
                let start_pc = read_u16(bytes, entry).ok_or_else(bad)?;
                let length =
                    read_u16(bytes, entry.checked_add(2).ok_or_else(bad)?).ok_or_else(bad)?;
                if start_pc == 0 && length as usize == old_code_len {
                    bytes[entry + 2..entry + 4].copy_from_slice(&new_len.to_be_bytes());
                    changed = true;
                }
                entry += 10;
            }
        }
        pos = end;
    }
    Ok(changed)
}

fn read_u16(bytes: &[u8], pos: usize) -> Option<u16> {
    bytes
        .get(pos..pos.checked_add(2)?)
        .map(|raw| u16::from_be_bytes([raw[0], raw[1]]))
}

fn read_u32(bytes: &[u8], pos: usize) -> Option<u32> {
    bytes
        .get(pos..pos.checked_add(4)?)
        .map(|raw| u32::from_be_bytes([raw[0], raw[1], raw[2], raw[3]]))
}

/// Remove the Discord account-linking row from the account switcher.  Offline
/// accounts got a locked "Discord linking needs a Microsoft account" row and
/// Microsoft accounts got the link/unlink controls; both are skipped.
fn patch_account_switcher_discord_link(
    class_name: &str,
    bytes: &mut Vec<u8>,
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some(discord_row) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/gui/AccountSwitcherKt",
        "DiscordRow",
        "(Landroidx/compose/runtime/Composer;I)V",
    ) else {
        return Ok(false);
    };
    let Some(microsoft) = cp_method_ref(
        &parsed,
        "org/polyfrost/polyplus/client/launcher/OneLauncherAccounts$Account",
        "getMicrosoft",
        "()Z",
    ) else {
        return Ok(false);
    };
    let Some(layout) = method_code_attr(
        bytes,
        &parsed,
        "ConnectedRows",
        "(Lorg/polyfrost/polyplus/client/gui/AccountsPanelState;Landroidx/compose/runtime/Composer;I)V",
    ) else {
        return Ok(false);
    };
    if layout.code_len <= 600 {
        return Ok(false);
    }
    let discord_row = u16::try_from(discord_row).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    let microsoft = u16::try_from(microsoft).map_err(|_| BrandError::Class {
        class: class_name.to_owned(),
        reason: "constant pool index is out of range".into(),
    })?;
    let mut changed = false;
    let code = &mut bytes[layout.code_start..layout.code_start + layout.code_len];
    // 493: aload 5; invokevirtual Account.getMicrosoft()Z; 498: ifne 581.
    // Replace only the getter with iconst_1 + nops so ifne still pops the
    // int it expects and always jumps to 581.  Swapping ifne for goto left
    // an extra int on the stack and failed bytecode verification at runtime.
    if code[493..498] == [0x19, 0x05, 0xb6, (microsoft >> 8) as u8, microsoft as u8]
        && code[498..501] == [0x9a, 0x00, 0x53]
    {
        code[493..498].copy_from_slice(&[0x04, 0x00, 0x00, 0x00, 0x00]);
        changed = true;
    }
    // 596: aload_1; iconst_0; invokestatic DiscordRow -> pop; pop; nop.
    // (The call had a void result and consumed composer + flags.)
    if code[596] == 0x2b
        && code[597] == 0x03
        && code[598] == 0xb8
        && code[599] == (discord_row >> 8) as u8
        && code[600] == discord_row as u8
    {
        code[598..601].copy_from_slice(&[0x57, 0x57, 0x00]);
        changed = true;
    }
    Ok(changed)
}

/// OneConfig's HUD island tints its brand mark with a solid colour, which
/// would flatten the embedded PNG logo to a silhouette.  Drop the colour
/// filter on the brand mark and the launcher mark's foreground copy; the
/// blurred shadow keeps its tint.
fn patch_hud_island_brand_marks(
    class_name: &str,
    bytes: &mut [u8],
) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let mut changed = false;
    if let Some((start, len)) = method_code_range(bytes, &parsed, "BrandMark--orJrPs") {
        let at = start + 236;
        if len > 237 && bytes[at] == 0x19 && bytes[at + 1] == 0x07 {
            bytes[at] = 0x01;
            bytes[at + 1] = 0x00;
            changed = true;
        }
    }
    if let Some((start, len)) = method_code_range(bytes, &parsed, "LauncherMark") {
        let at = start + 650;
        if len > 651 && bytes[at] == 0x19 && bytes[at + 1] == 0x22 {
            bytes[at] = 0x01;
            bytes[at + 1] = 0x00;
            changed = true;
        }
    }
    Ok(changed)
}

/// `MainLogo` draws the logo twice: a copy offset 3dp down (meant as a tinted
/// drop shadow), then the main copy.  The original SVG picked up the shadow's
/// translucent colour, but the raster PNG used for the Zuchito app icon is
/// drawn in full colour with the tint ignored, which would leave a second copy
/// peeking out below the icon.  Shrink the first draw to zero size so only the
/// main icon remains.
fn strip_main_logo_shadow(class_name: &str, bytes: &mut [u8]) -> Result<bool, BrandError> {
    let parsed = parse_class(class_name, bytes)?;
    let Some((code_start, code_len)) = method_code_range(bytes, &parsed, "MainLogo") else {
        return Ok(false);
    };
    let Some(dp) = cp_method_ref(
        &parsed,
        "androidx/compose/ui/unit/Dp",
        "constructor-impl",
        "(F)F",
    ) else {
        return Ok(false);
    };
    let Some(size) = cp_method_ref(
        &parsed,
        "androidx/compose/foundation/layout/SizeKt",
        "size-3ABfNKs",
        "(Landroidx/compose/ui/Modifier;F)Landroidx/compose/ui/Modifier;",
    ) else {
        return Ok(false);
    };
    let Some(offset) = cp_method_ref(
        &parsed,
        "androidx/compose/foundation/layout/OffsetKt",
        "offset-VpY3zN4$default",
        "(Landroidx/compose/ui/Modifier;FFILjava/lang/Object;)Landroidx/compose/ui/Modifier;",
    ) else {
        return Ok(false);
    };
    let dp = dp as u16;
    let size = size as u16;
    let offset = offset as u16;
    let code_end = code_start + code_len;
    let mut p = code_start;
    while p + 34 <= code_end {
        let c = &bytes[p..p + 34];
        let local = c[3];
        let is_shadow = c[0] == 0x10
            && c[1] == 96
            && c[2] == 0x36
            && c[4] == 0x03
            && c[5] == 0x36
            && c[6] == local.wrapping_add(1)
            && c[7] == 0x15
            && c[8] == local
            && c[9] == 0x86
            && c[10] == 0xb8
            && u16::from_be_bytes([c[11], c[12]]) == dp
            && c[13] == 0xb8
            && u16::from_be_bytes([c[14], c[15]]) == size
            && c[16] == 0x0b
            && c[17] == 0x06
            && c[18] == 0x36
            && c[19] == local
            && c[20] == 0x03
            && c[21] == 0x36
            && c[22] == local.wrapping_add(1)
            && c[23] == 0x15
            && c[24] == local
            && c[25] == 0x86
            && c[26] == 0xb8
            && u16::from_be_bytes([c[27], c[28]]) == dp
            && c[29] == 0x04
            && c[30] == 0x01
            && c[31] == 0xb8
            && u16::from_be_bytes([c[32], c[33]]) == offset;
        if is_shadow {
            // bipush 96 (size 96dp) -> iconst_0; nop (size 0dp)
            bytes[p] = 0x03;
            bytes[p + 1] = 0x00;
            return Ok(true);
        }
        p += 1;
    }
    Ok(false)
}

fn is_smap_or_debug(text: &str) -> bool {
    text.contains(".kt")
        || text.starts_with("C(")
        || text.starts_with("C:")
        || text.starts_with("org.polyfrost.")
        || text.starts_with("SMAP")
        || text.starts_with('$')
        || text.contains("$lambda$")
        || text.contains("$i$a$")
        || text.contains("<anonymous>")
        || text.starts_with("access$")
}

/// Transform a `CONSTANT_String` literal used by a class.  Internal keys,
/// URLs, paths and debug metadata keep the old spelling so the mod keeps
/// talking to Polyfrost's backend and its own persisted data.
pub(crate) fn transform_string_literal(class_name: &str, text: &str) -> Option<String> {
    if class_name == LOBBY_CHROME_CLASS && text == POLYPLUS_DISCORD_URL {
        // Top-nav "Join our Discord" button: open the Zuchito Client Discord
        // invite in the system browser instead of Polyfrost's server.
        return Some(ZUCHITO_DISCORD_URL.to_owned());
    }
    if matches!(
        class_name,
        MAIN_MENU_SCREEN_CLASS | CLIENT_WATERMARK_CLASS | ONBOARDING_CLASS | LOBBY_CHROME_CLASS
    ) && text == MAIN_MENU_LOGO_SVG
    {
        // Logos use a full-colour raster PNG (untinted, clipped to a slightly
        // rounded app-icon shape) instead of the old OneClient "Z" mark.
        return Some(MAIN_MENU_LOGO_PNG.to_owned());
    }
    if class_name == LOBBY_CHROME_CLASS && text == FOOTER_LOGO_NAME {
        // The footer mark is drawn through ThemedIcon, which resolves the path
        // as-is (no extension is appended), so point it at the raster PNG.
        return Some(FOOTER_LOGO_PNG.to_owned());
    }
    if class_name == EVENT_TEXT_CLASS {
        // The December event door used to require linking a Discord account.
        // The link button is removed separately; show a neutral task hint and
        // mark the requirement as satisfied by the patched getMet().
        if text == "Link your \u{1} account" {
            return Some(REBRANDED_DISCORD_REQUIREMENT.to_owned());
        }
        if text == "Linked" {
            return Some(REQUIREMENT_MET.to_owned());
        }
        if text == "Not linked" {
            return Some(REQUIREMENT_NOT_MET.to_owned());
        }
    }
    if class_name == "org/polyfrost/polyplus/mixin/client/MixinClientBrandRetriever.class" {
        if text.contains("oneclient (") {
            return Some(text.replace("oneclient (", "zuchito ("));
        }
        return None;
    }
    if class_name == "org/polyfrost/polyplus/privacy/LauncherEnvironment.class" {
        // The mod compares the vanilla brand property against this value.
        return None;
    }
    if !text.contains("OneClient") && !text.contains("ONECLIENT") && !text.contains("OneConfig") {
        return None;
    }
    if text.starts_with("http://")
        || text.starts_with("https://")
        || text.starts_with("DataStorageV2/")
        || text.starts_with("assets/")
        || text.starts_with("polyplus")
        || text.starts_with("PolyPlus/")
        || text.starts_with("PolyPlus-")
        || text.starts_with("oneclient")
        || text.starts_with("ONECLIENT_")
        || text == "oneClientWindowTitle"
        || text.starts_with("isOneClient")
        || text.starts_with("brandIsOneClient")
        || text.starts_with("getOneClient")
        || text.starts_with("setOneClient")
        || text.starts_with("openOneClient")
        || text.starts_with("OneClientHeader")
        || text.starts_with("OneClientMissing")
        || text.starts_with("OneClientPauseScreen")
        || text.starts_with("OneClientSettingsPages")
        || text.starts_with("OneClientWindowTitle")
        || text.starts_with("OneClientConfigs")
        || text.starts_with("OneClientServerApi")
        || text.starts_with("OneClientConfigPage")
        || text.starts_with("OneClientPageSpec")
        || text.starts_with("polyplus$")
        || is_smap_or_debug(text)
    {
        return None;
    }
    let mut replaced = text
        .replace("ONECLIENT", "ZUCHITO CLIENT")
        .replace("OneClient", "Zuchito Client");
    if let Some(oneconfig) = replace_standalone_oneconfig(&replaced) {
        replaced = oneconfig;
    }
    (replaced != text).then_some(replaced)
}

/// Transform an annotation/default UTF-8 constant (OneConfig option names and
/// descriptions are stored directly in the constant pool, not as String
/// constants).  Only the configuration classes carry user-facing copy there.
fn transform_annotation_value(class_name: &str, text: &str) -> Option<String> {
    if !matches!(
        class_name,
        "org/polyfrost/polyplus/client/PolyPlusConfig.class"
            | "org/polyfrost/polyplus/client/PolyPlusLobbyConfig.class"
            | "org/polyfrost/polyplus/client/PolyPlusMainMenuConfig.class"
            | "org/polyfrost/polyplus/client/PolyPlusScreensConfig.class"
    ) {
        return None;
    }
    // Option names and descriptions are sentences; getters/setters and other
    // identifiers have no spaces and must keep their names.
    if !text.contains(' ') || is_smap_or_debug(text) {
        return None;
    }
    let mut replaced = text.replace("OneClient", "Zuchito Client");
    if let Some(oneconfig) = replace_standalone_oneconfig(&replaced) {
        replaced = oneconfig;
    }
    (replaced != text).then_some(replaced)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utf8_entry(text: &str) -> Vec<u8> {
        let mut out = vec![1];
        out.extend_from_slice(&(text.len() as u16).to_be_bytes());
        out.extend_from_slice(text.as_bytes());
        out
    }

    fn string_entry(index: u16) -> Vec<u8> {
        let mut out = vec![8];
        out.extend_from_slice(&index.to_be_bytes());
        out
    }

    fn class_file(pool: &[Vec<u8>], body: &[u8]) -> Vec<u8> {
        let mut out = vec![0xca, 0xfe, 0xba, 0xbe, 0, 0, 0, 65];
        out.extend_from_slice(&((pool.len() + 1) as u16).to_be_bytes());
        for entry in pool {
            out.extend_from_slice(entry);
        }
        out.extend_from_slice(body);
        out
    }

    #[test]
    fn string_literals_are_repointed_to_new_utf8_constants() {
        let original = class_file(
            &[utf8_entry("OneClient"), string_entry(1)],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        let class_name = "org/polyfrost/polyplus/client/gui/Test.class";
        let patched = patch_class(class_name, &original)
            .unwrap()
            .expect("class should change");
        let parsed = parse_class(class_name, &patched).unwrap();
        assert_eq!(parsed.count, 4, "one utf8 constant was appended");
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some("OneClient"),
            "original shared utf8 constant is untouched"
        );
        assert_eq!(parsed.entries[2].as_ref().unwrap().u16_at(1), 3);
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some("Zuchito Client")
        );
        assert_eq!(&patched[parsed.end..], &[0, 0x21, 0, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn annotation_copy_is_replaced_in_place_only_for_config_classes() {
        let pool = [utf8_entry("OneClient Watermark")];
        let original = class_file(&pool, &[0, 0x21, 0, 0]);

        let config = "org/polyfrost/polyplus/client/PolyPlusConfig.class";
        let patched = patch_class(config, &original).unwrap().unwrap();
        let parsed = parse_class(config, &patched).unwrap();
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some("Zuchito Client Watermark")
        );

        let other = "org/polyfrost/polyplus/client/Other.class";
        assert!(patch_class(other, &original).unwrap().is_none());

        let identifier = class_file(&[utf8_entry("getOneClientWindowTitle")], &[0, 0x21, 0, 0]);
        assert!(patch_class(config, &identifier).unwrap().is_none());

        let oneconfig = class_file(
            &[utf8_entry("Draw the watermark in your OneConfig accent color.")],
            &[0, 0x21, 0, 0],
        );
        let patched = patch_class(config, &oneconfig).unwrap().unwrap();
        let parsed = parse_class(config, &patched).unwrap();
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some("Draw the watermark in your ZuchitoConfig accent color.")
        );

        let lobby = "org/polyfrost/polyplus/client/PolyPlusLobbyConfig.class";
        let ambience = class_file(
            &[utf8_entry(
                "Silence the lobby music and OneConfig's ambience without changing your track or volume.",
            )],
            &[0, 0x21, 0, 0],
        );
        let patched = patch_class(lobby, &ambience).unwrap().unwrap();
        let parsed = parse_class(lobby, &patched).unwrap();
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some(
                "Silence the lobby music and ZuchitoConfig's ambience without changing your track or volume."
            )
        );
        assert!(patch_class(other, &ambience).unwrap().is_none());
    }

    #[test]
    fn config_display_string_shared_with_string_constant_patches_idempotently() {
        let config = "org/polyfrost/polyplus/client/PolyPlusMainMenuConfig.class";
        let original = class_file(
            &[utf8_entry("Main Menu (OneClient)"), string_entry(1)],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        let once = patch_class(config, &original).unwrap().unwrap();
        let parsed = parse_class(config, &once).unwrap();
        assert_eq!(parsed.count, 3, "no duplicate utf8 is appended");
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some("Main Menu (Zuchito Client)")
        );
        assert_eq!(parsed.entries[2].as_ref().unwrap().u16_at(1), 1);
        assert!(
            patch_class(config, &once).unwrap().is_none(),
            "second pass is a no-op"
        );
    }

    #[test]
    fn lobby_discord_button_opens_zuchito_invite_only_in_lobby_chrome() {
        let original = class_file(
            &[
                utf8_entry(POLYPLUS_DISCORD_URL),
                string_entry(1),
            ],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        let patched = patch_class(LOBBY_CHROME_CLASS, &original)
            .unwrap()
            .expect("lobby chrome should change");
        let parsed = parse_class(LOBBY_CHROME_CLASS, &patched).unwrap();
        assert_eq!(parsed.count, 4);
        assert_eq!(parsed.entries[2].as_ref().unwrap().u16_at(1), 3);
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some(ZUCHITO_DISCORD_URL)
        );
        assert!(
            patch_class(LOBBY_CHROME_CLASS, &patched).unwrap().is_none(),
            "second pass is a no-op"
        );
        for other in [
            "org/polyfrost/polyplus/PolyPlusConstants.class",
            "org/polyfrost/polyplus/mixin/MixinCrashReport.class",
        ] {
            assert!(
                patch_class(other, &original).unwrap().is_none(),
                "{other} keeps its original URL"
            );
        }
    }

    #[test]
    fn main_menu_logo_uses_picsart_png_only_in_main_menu_class() {
        let original = class_file(
            &[utf8_entry(MAIN_MENU_LOGO_SVG), string_entry(1)],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        let patched = patch_class(MAIN_MENU_SCREEN_CLASS, &original)
            .unwrap()
            .expect("main menu class should change");
        let parsed = parse_class(MAIN_MENU_SCREEN_CLASS, &patched).unwrap();
        assert_eq!(parsed.count, 4);
        assert_eq!(parsed.entries[2].as_ref().unwrap().u16_at(1), 3);
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some(MAIN_MENU_LOGO_PNG)
        );
        assert!(
            patch_class(MAIN_MENU_SCREEN_CLASS, &patched)
                .unwrap()
                .is_none(),
            "second pass is a no-op"
        );
        let other = "org/polyfrost/polyplus/client/gui/OtherScreenKt.class";
        assert!(patch_class(other, &original).unwrap().is_none());
    }

    fn cp_class(index: u16) -> Vec<u8> {
        let mut out = vec![7];
        out.extend_from_slice(&index.to_be_bytes());
        out
    }

    fn cp_nat(name: u16, desc: u16) -> Vec<u8> {
        let mut out = vec![12];
        out.extend_from_slice(&name.to_be_bytes());
        out.extend_from_slice(&desc.to_be_bytes());
        out
    }

    fn cp_methodref(class: u16, nat: u16) -> Vec<u8> {
        let mut out = vec![10];
        out.extend_from_slice(&class.to_be_bytes());
        out.extend_from_slice(&nat.to_be_bytes());
        out
    }

    #[test]
    fn main_logo_shadow_copy_is_hidden_when_logo_is_a_colour_png() {
        let pool = vec![
            utf8_entry("MainLogo"),                                    // 1
            utf8_entry("Code"),                                        // 2
            utf8_entry("()V"),                                         // 3
            utf8_entry("androidx/compose/ui/unit/Dp"),                 // 4
            cp_class(4),                                               // 5
            utf8_entry("constructor-impl"),                            // 6
            utf8_entry("(F)F"),                                        // 7
            cp_nat(6, 7),                                              // 8
            cp_methodref(5, 8),                                        // 9
            utf8_entry("androidx/compose/foundation/layout/SizeKt"),   // 10
            cp_class(10),                                              // 11
            utf8_entry("size-3ABfNKs"),                                // 12
            utf8_entry("(Landroidx/compose/ui/Modifier;F)Landroidx/compose/ui/Modifier;"), // 13
            cp_nat(12, 13),                                            // 14
            cp_methodref(11, 14),                                      // 15
            utf8_entry("androidx/compose/foundation/layout/OffsetKt"), // 16
            cp_class(16),                                              // 17
            utf8_entry("offset-VpY3zN4$default"),                      // 18
            utf8_entry("(Landroidx/compose/ui/Modifier;FFILjava/lang/Object;)Landroidx/compose/ui/Modifier;"), // 19
            cp_nat(18, 19),                                            // 20
            cp_methodref(17, 20),                                      // 21
        ];
        let dp = 9u16.to_be_bytes();
        let size = 15u16.to_be_bytes();
        let offset = 21u16.to_be_bytes();
        let local = 30u8;
        // shadow size + offset modifier, followed by the main icon's own size
        let mut code = vec![0x00, 0x01];
        code.extend_from_slice(&[
            0x10, 96, 0x36, local, 0x03, 0x36, local + 1, 0x15, local, 0x86, 0xb8, dp[0], dp[1],
            0xb8, size[0], size[1], 0x0b, 0x06, 0x36, local, 0x03, 0x36, local + 1, 0x15, local,
            0x86, 0xb8, dp[0], dp[1], 0x04, 0x01, 0xb8, offset[0], offset[1],
        ]);
        let shadow_end = code.len();
        code.extend_from_slice(&[0x10, 96, 0x36, local, 0x15, local, 0x86, 0xb8, dp[0], dp[1], 0xb8, size[0], size[1]]);
        let main_size_at = shadow_end;
        code.push(0xb1);

        let mut body = vec![0, 0x21, 0, 0, 0, 0, 0, 0, 0, 0];
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&0x000au16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&3u16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&2u16.to_be_bytes());
        let attr_len = (2 + 2 + 4 + code.len() + 2 + 2) as u32;
        body.extend_from_slice(&attr_len.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&32u16.to_be_bytes());
        body.extend_from_slice(&(code.len() as u32).to_be_bytes());
        let code_at = body.len();
        body.extend_from_slice(&code);
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        let original = class_file(&pool, &body);

        let patched = patch_class(MAIN_MENU_SCREEN_CLASS, &original)
            .unwrap()
            .expect("shadow draw should be shrunk");
        let parsed = parse_class(MAIN_MENU_SCREEN_CLASS, &patched).unwrap();
        let out = &patched[parsed.end..];
        assert_eq!(&out[code_at + 2..code_at + 4], &[0x03, 0x00]);
        assert_eq!(&out[code_at + 2 + 4..code_at + 2 + 9], &code[6..11]);
        assert_eq!(
            &out[code_at + main_size_at..code_at + main_size_at + 2],
            &[0x10, 96],
            "the main icon keeps its 96dp size"
        );
        assert!(
            patch_class(MAIN_MENU_SCREEN_CLASS, &patched)
                .unwrap()
                .is_none(),
            "second pass is a no-op"
        );
    }

    #[test]
    fn brand_entry_bytes_patches_targeted_classes_and_embeds_png_logo() {
        let class = |text: &str| {
            class_file(
                &[utf8_entry(text), string_entry(1)],
                &[0, 0x21, 0, 0, 0, 0, 0, 0],
            )
        };
        let lobby = brand_entry_bytes(LOBBY_CHROME_CLASS, &class(POLYPLUS_DISCORD_URL))
            .unwrap()
            .expect("lobby class patched without OneClient tokens");
        let parsed = parse_class(LOBBY_CHROME_CLASS, &lobby).unwrap();
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some(ZUCHITO_DISCORD_URL)
        );
        let menu = brand_entry_bytes(MAIN_MENU_SCREEN_CLASS, &class(MAIN_MENU_LOGO_SVG))
            .unwrap()
            .expect("main menu class patched without OneClient tokens");
        let parsed = parse_class(MAIN_MENU_SCREEN_CLASS, &menu).unwrap();
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some(MAIN_MENU_LOGO_PNG)
        );
        let logo = brand_entry_bytes(MAIN_MENU_LOGO_PNG, b"not-a-png")
            .unwrap()
            .expect("logo.png is embedded");
        assert_eq!(logo.as_slice(), include_bytes!("../assets/brand/mainmenu/logo.png"));
        assert_eq!(&logo[..8], b"\x89PNG\r\n\x1a\n");
        let footer = brand_entry_bytes(FOOTER_LOGO_PNG, b"not-a-png")
            .unwrap()
            .expect("footer-logo.png is embedded");
        assert_eq!(footer.as_slice(), include_bytes!("../assets/brand/mainmenu/footer-logo.png"));
        assert_eq!(&footer[..8], b"\x89PNG\r\n\x1a\n");
        let footer_ref = brand_entry_bytes(LOBBY_CHROME_CLASS, &class(FOOTER_LOGO_NAME))
            .unwrap()
            .expect("lobby footer uses the raster footer logo");
        let parsed = parse_class(LOBBY_CHROME_CLASS, &footer_ref).unwrap();
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some(FOOTER_LOGO_PNG)
        );
        let event_text = brand_entry_bytes(
            EVENT_TEXT_CLASS,
            &class("Link your \u{1} account"),
        )
        .unwrap()
        .expect("event requirement copy is rebranded");
        let parsed = parse_class(EVENT_TEXT_CLASS, &event_text).unwrap();
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some(REBRANDED_DISCORD_REQUIREMENT)
        );
        assert!(brand_entry_bytes("org/polyfrost/other/Other.class", &class(POLYPLUS_DISCORD_URL)).unwrap().is_none());
    }

    #[test]
    fn internal_keys_and_debug_strings_are_preserved() {
        let keep = [
            "https://data-v2.polyfrost.org/oneclient/bad-mods.json",
            "assets/polyplus/brand/oneclient.svg",
            "polyplus.options.oneclient",
            "oneclient:config:\u{1}",
            "oneclient-modpack",
            "oneclient settings",
            "isOneClient",
            "ONECLIENT_FOCUS",
            "PolyPlus/OneClientSettings",
            "OneClientPauseScreen.kt",
            "org.polyfrost.polyplus.client.gui.pausescreen.OneClientPauseScreen.Content (OneClientPauseScreen.kt:306)",
            "C(OneClientHeader)N(title,searchable)124@5755L341,119@5554L542:OneClientSettingsPages.kt#j03z9k",
            "OneConfigUIScreen",
            "OneConfig/Effect Catalog",
            "OneConfig-ConfigSave",
            "org/polyfrost/oneconfig/internal/OneConfig",
        ];
        for text in keep {
            assert_eq!(
                transform_string_literal("org/polyfrost/polyplus/client/Test.class", text),
                None,
                "{text} should be kept"
            );
        }
    }

    #[test]
    fn display_copy_gets_zuchito_branding() {
        let class = "org/polyfrost/polyplus/client/PolyPlusConfig.class";
        assert_eq!(
            transform_string_literal(class, "PolyPlus (OneClient)").as_deref(),
            Some("PolyPlus (Zuchito Client)")
        );
        assert_eq!(
            transform_string_literal(class, "ONECLIENT").as_deref(),
            Some("ZUCHITO CLIENT")
        );
        assert_eq!(
            transform_string_literal(
                "org/polyfrost/polyplus/client/launcher/LauncherAccountStore.class",
                "OneClient-dev"
            )
            .as_deref(),
            Some("Zuchito Client-dev")
        );
        assert_eq!(
            transform_string_literal(
                "org/polyfrost/polyplus/mixin/client/MixinClientBrandRetriever.class",
                "oneclient (\u{1})"
            )
            .as_deref(),
            Some("zuchito (\u{1})")
        );
        assert_eq!(
            transform_string_literal(
                "org/polyfrost/polyplus/privacy/LauncherEnvironment.class",
                "OneClient"
            ),
            None
        );
        assert_eq!(
            transform_string_literal(class, "Open in OneConfig").as_deref(),
            Some("Open in ZuchitoConfig")
        );
        assert_eq!(
            transform_string_literal(
                class,
                "They may still be loading, or open in OneConfig instead."
            )
            .as_deref(),
            Some("They may still be loading, or open in ZuchitoConfig instead.")
        );
        assert_eq!(
            transform_string_literal(class, "OneClient Section in OneConfig").as_deref(),
            Some("Zuchito Client Section in ZuchitoConfig")
        );
        assert_eq!(
            transform_string_literal(class, "Frosted panels, the OneConfig look").as_deref(),
            Some("Frosted panels, the ZuchitoConfig look")
        );
        assert_eq!(transform_string_literal(class, "OneConfigUIScreen"), None);
    }

    fn cp_fieldref(class: u16, nat: u16) -> Vec<u8> {
        let mut out = vec![9];
        out.extend_from_slice(&class.to_be_bytes());
        out.extend_from_slice(&nat.to_be_bytes());
        out
    }

    fn class_with_single_method(
        pool: &[Vec<u8>],
        this_class: u16,
        name_index: u16,
        desc_index: u16,
        code_name_index: u16,
        max_stack: u16,
        code: &[u8],
    ) -> Vec<u8> {
        let mut body = vec![0, 0x21];
        body.extend_from_slice(&this_class.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&name_index.to_be_bytes());
        body.extend_from_slice(&desc_index.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&code_name_index.to_be_bytes());
        let attr_len = (2 + 2 + 4 + code.len() + 2 + 2) as u32;
        body.extend_from_slice(&attr_len.to_be_bytes());
        body.extend_from_slice(&max_stack.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&(code.len() as u32).to_be_bytes());
        body.extend_from_slice(code);
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        class_file(pool, &body)
    }

    #[test]
    fn discord_link_requirement_copy_is_replaced() {
        assert_eq!(
            transform_string_literal(EVENT_TEXT_CLASS, "Link your \u{1} account").as_deref(),
            Some(REBRANDED_DISCORD_REQUIREMENT)
        );
        assert_eq!(
            transform_string_literal(EVENT_TEXT_CLASS, "Not linked").as_deref(),
            Some(REQUIREMENT_NOT_MET)
        );
        assert_eq!(
            transform_string_literal(EVENT_TEXT_CLASS, "Linked").as_deref(),
            Some(REQUIREMENT_MET)
        );
        assert_eq!(
            transform_string_literal("org/polyfrost/polyplus/client/Other.class", "Linked"),
            None
        );
    }

    #[test]
    fn linked_account_requirement_is_treated_as_met() {
        let pool = vec![
            utf8_entry("getMet"),                                              // 1
            utf8_entry("Code"),                                                // 2
            utf8_entry("()Z"),                                                 // 3
            utf8_entry("met"),                                                 // 4
            utf8_entry("Z"),                                                   // 5
            utf8_entry("org/polyfrost/polyplus/client/network/http/responses/RequirementProgress"), // 6
            cp_class(6),                                                       // 7
            utf8_entry("org/polyfrost/polyplus/client/network/http/responses/RequirementType"), // 8
            cp_class(8),                                                       // 9
            utf8_entry("Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;"), // 10
            utf8_entry("java/util/Objects"),                                   // 11
            cp_class(11),                                                      // 12
            utf8_entry("equals"),                                              // 13
            utf8_entry("(Ljava/lang/Object;Ljava/lang/Object;)Z"),             // 14
            utf8_entry("LinkedAccount"),                                       // 15
            utf8_entry("getType"),                                             // 16
            utf8_entry("()Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;"), // 17
            cp_nat(4, 5),                                                      // 18
            cp_fieldref(7, 18),                                                // 19
        ];
        let code = vec![0x2a, 0xb4, 0x00, 19, 0xac];
        let original = class_with_single_method(&pool, 7, 1, 3, 2, 1, &code);
        let patched = patch_class(REQUIREMENT_PROGRESS_CLASS, &original)
            .unwrap()
            .expect("getMet should be patched");
        let parsed = parse_class(REQUIREMENT_PROGRESS_CLASS, &patched).unwrap();
        let layout = method_code_attr(&patched, &parsed, "getMet", "()Z").unwrap();
        assert_eq!(layout.code_len, 16);
        let out = &patched[layout.code_start..layout.code_start + layout.code_len];
        assert_eq!(out[0], 0x2a);
        assert_eq!(out[1], 0xb6);
        assert_eq!(out[7], 0xb8);
        assert_eq!(out[10], 0x2a);
        assert_eq!(out[11], 0xb4);
        assert_eq!(out[14], 0x80);
        assert_eq!(out[15], 0xac);
        assert_eq!(
            patch_class(REQUIREMENT_PROGRESS_CLASS, &patched).unwrap(),
            None,
            "second pass is a no-op"
        );
    }

    fn class_with_single_method_lvt(
        pool: &[Vec<u8>],
        this_class: u16,
        name_index: u16,
        desc_index: u16,
        code_name_index: u16,
        max_stack: u16,
        code: &[u8],
        lvt_name_index: u16,
        lvt_entries: &[(u16, u16, u16, u16, u16)],
    ) -> Vec<u8> {
        let mut lvt = Vec::new();
        lvt.extend_from_slice(&(lvt_entries.len() as u16).to_be_bytes());
        for (start_pc, length, name, desc, slot) in lvt_entries {
            lvt.extend_from_slice(&start_pc.to_be_bytes());
            lvt.extend_from_slice(&length.to_be_bytes());
            lvt.extend_from_slice(&name.to_be_bytes());
            lvt.extend_from_slice(&desc.to_be_bytes());
            lvt.extend_from_slice(&slot.to_be_bytes());
        }
        let mut body = vec![0, 0x21];
        body.extend_from_slice(&this_class.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&name_index.to_be_bytes());
        body.extend_from_slice(&desc_index.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&code_name_index.to_be_bytes());
        let attr_len =
            (2 + 2 + 4 + code.len() + 2 + 2 + 2 + 4 + lvt.len()) as u32;
        body.extend_from_slice(&attr_len.to_be_bytes());
        body.extend_from_slice(&max_stack.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&(code.len() as u32).to_be_bytes());
        body.extend_from_slice(code);
        body.extend_from_slice(&0u16.to_be_bytes());
        body.extend_from_slice(&1u16.to_be_bytes());
        body.extend_from_slice(&lvt_name_index.to_be_bytes());
        body.extend_from_slice(&(lvt.len() as u32).to_be_bytes());
        body.extend_from_slice(&lvt);
        class_file(pool, &body)
    }

    #[test]
    fn event_repository_running_always_takes_empty_branch() {
        let pool = vec![
            utf8_entry("running"), // 1
            utf8_entry("(Ljava/time/Instant;)Ljava/util/List;"), // 2
            utf8_entry("Code"), // 3
            utf8_entry("org/polyfrost/polyplus/client/events/EventsRepository"), // 4
            cp_class(4), // 5
            utf8_entry("getEnabled"), // 6
            utf8_entry("()Z"), // 7
            cp_nat(6, 7), // 8
            cp_methodref(5, 8), // 9
        ];
        let mut code = vec![0u8; 121];
        code[11..16].copy_from_slice(&[0x2a, 0xb6, 0x00, 9, 0x99]);
        code[16] = 0x00;
        code[17] = 0x64;
        code[120] = 0xb0;
        let original = class_with_single_method(&pool, 5, 1, 2, 3, 2, &code);
        let patched = patch_class(EVENTS_REPOSITORY_CLASS, &original)
            .unwrap()
            .expect("running should be patched");
        let parsed = parse_class(EVENTS_REPOSITORY_CLASS, &patched).unwrap();
        let layout = method_code_attr(
            &patched,
            &parsed,
            "running",
            "(Ljava/time/Instant;)Ljava/util/List;",
        )
        .unwrap();
        assert_eq!(layout.code_len, 121);
        let out = &patched[layout.code_start..layout.code_start + layout.code_len];
        assert_eq!(&out[11..15], &[0x03, 0x00, 0x00, 0x00]);
        assert_eq!(&out[15..18], &[0x99, 0x00, 0x64]);
        assert_eq!(
            patch_class(EVENTS_REPOSITORY_CLASS, &patched).unwrap(),
            None,
            "second pass is a no-op"
        );
    }

    #[test]
    fn linked_account_requirement_updates_local_variable_table_length() {
        let pool = vec![
            utf8_entry("getMet"),                                              // 1
            utf8_entry("Code"),                                                // 2
            utf8_entry("()Z"),                                                 // 3
            utf8_entry("met"),                                                 // 4
            utf8_entry("Z"),                                                   // 5
            utf8_entry("org/polyfrost/polyplus/client/network/http/responses/RequirementProgress"), // 6
            cp_class(6),                                                       // 7
            utf8_entry("org/polyfrost/polyplus/client/network/http/responses/RequirementType"), // 8
            cp_class(8),                                                       // 9
            utf8_entry("Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;"), // 10
            utf8_entry("java/util/Objects"),                                   // 11
            cp_class(11),                                                      // 12
            utf8_entry("equals"),                                              // 13
            utf8_entry("(Ljava/lang/Object;Ljava/lang/Object;)Z"),             // 14
            utf8_entry("LinkedAccount"),                                       // 15
            utf8_entry("getType"),                                             // 16
            utf8_entry("()Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;"), // 17
            cp_nat(4, 5),                                                      // 18
            cp_fieldref(7, 18),                                                // 19
            utf8_entry("LocalVariableTable"),                                  // 20
            utf8_entry("this"),                                                // 21
            utf8_entry("Lorg/polyfrost/polyplus/client/network/http/responses/RequirementProgress;"), // 22
        ];
        let code = vec![0x2a, 0xb4, 0x00, 19, 0xac];
        let original = class_with_single_method_lvt(
            &pool,
            7,
            1,
            3,
            2,
            1,
            &code,
            20,
            &[
                (0, 5, 21, 22, 0),
                (2, 3, 21, 22, 0),
            ],
        );
        let patched = patch_class(REQUIREMENT_PROGRESS_CLASS, &original)
            .unwrap()
            .expect("getMet should be patched");
        let parsed = parse_class(REQUIREMENT_PROGRESS_CLASS, &patched).unwrap();
        let layout = method_code_attr(&patched, &parsed, "getMet", "()Z").unwrap();
        assert_eq!(layout.code_len, 16);
        let code_end = layout.code_start + layout.code_len;
        assert_eq!(
            u16::from_be_bytes([patched[code_end], patched[code_end + 1]]),
            0
        );
        let attrs_count_pos = code_end + 2;
        assert_eq!(
            u16::from_be_bytes([patched[attrs_count_pos], patched[attrs_count_pos + 1]]),
            1
        );
        let lvt_attr_pos = attrs_count_pos + 2;
        let lvt_data = lvt_attr_pos + 6;
        assert_eq!(
            u16::from_be_bytes([patched[lvt_data], patched[lvt_data + 1]]),
            2
        );
        let first_entry = lvt_data + 2;
        assert_eq!(
            u16::from_be_bytes([patched[first_entry], patched[first_entry + 1]]),
            0
        );
        assert_eq!(
            u16::from_be_bytes([patched[first_entry + 2], patched[first_entry + 3]]),
            16
        );
        let second_entry = first_entry + 10;
        assert_eq!(
            u16::from_be_bytes([patched[second_entry + 2], patched[second_entry + 3]]),
            3
        );
        assert_eq!(
            patch_class(REQUIREMENT_PROGRESS_CLASS, &patched).unwrap(),
            None,
            "second pass is a no-op"
        );
    }

    #[test]
    fn requirement_row_link_branch_is_skipped() {
        let pool = vec![
            utf8_entry("RequirementRow"),                                     // 1
            utf8_entry("Code"),                                               // 2
            utf8_entry("(Lorg/polyfrost/polyplus/client/network/http/responses/RequirementProgress;ZLkotlin/jvm/functions/Function0;Landroidx/compose/runtime/Composer;I)V"), // 3
            utf8_entry("org/polyfrost/polyplus/client/network/http/responses/RequirementProgress"), // 4
            cp_class(4),                                                      // 5
            utf8_entry("getType"),                                            // 6
            utf8_entry("()Lorg/polyfrost/polyplus/client/network/http/responses/RequirementType;"), // 7
            cp_nat(6, 7),                                                     // 8
            cp_methodref(5, 8),                                               // 9
        ];
        let mut code = vec![0u8; 1375];
        code[1366] = 0xb6;
        code[1367] = 0x00;
        code[1368] = 9;
        code[1369] = 0xb2;
        code[1372] = 0xa6;
        let original = class_with_single_method(&pool, 5, 1, 3, 2, 2, &code);
        let patched = patch_class(EVENTS_PAGE_CLASS, &original)
            .unwrap()
            .expect("link button branch should be skipped");
        let parsed = parse_class(EVENTS_PAGE_CLASS, &patched).unwrap();
        let layout = method_code_attr(
            &patched,
            &parsed,
            "RequirementRow",
            "(Lorg/polyfrost/polyplus/client/network/http/responses/RequirementProgress;ZLkotlin/jvm/functions/Function0;Landroidx/compose/runtime/Composer;I)V",
        )
        .unwrap();
        let out = &patched[layout.code_start..layout.code_start + layout.code_len];
        assert_eq!(&out[1366..1369], &[0x57, 0x01, 0x00]);
        assert_eq!(
            patch_class(EVENTS_PAGE_CLASS, &patched).unwrap(),
            None,
            "second pass is a no-op"
        );
    }

    #[test]
    fn account_switcher_discord_link_row_is_removed() {
        let pool = vec![
            utf8_entry("ConnectedRows"), // 1
            utf8_entry("(Lorg/polyfrost/polyplus/client/gui/AccountsPanelState;Landroidx/compose/runtime/Composer;I)V"), // 2
            utf8_entry("Code"), // 3
            utf8_entry("org/polyfrost/polyplus/client/gui/AccountSwitcherKt"), // 4
            cp_class(4), // 5
            utf8_entry("DiscordRow"), // 6
            utf8_entry("(Landroidx/compose/runtime/Composer;I)V"), // 7
            cp_nat(6, 7), // 8
            cp_methodref(5, 8), // 9
            utf8_entry("org/polyfrost/polyplus/client/launcher/OneLauncherAccounts$Account"), // 10
            cp_class(10), // 11
            utf8_entry("getMicrosoft"), // 12
            utf8_entry("()Z"), // 13
            cp_nat(12, 13), // 14
            cp_methodref(11, 14), // 15
        ];
        let mut code = vec![0u8; 610];
        code[493..501].copy_from_slice(&[
            0x19, 0x05, 0xb6, 0x00, 15, 0x9a, 0x00, 0x53,
        ]);
        code[596] = 0x2b;
        code[597] = 0x03;
        code[598] = 0xb8;
        code[599] = 0x00;
        code[600] = 9;
        let original = class_with_single_method(&pool, 5, 1, 2, 3, 2, &code);
        let patched = patch_class(ACCOUNT_SWITCHER_CLASS, &original)
            .unwrap()
            .expect("discord link row should be hidden");
        let parsed = parse_class(ACCOUNT_SWITCHER_CLASS, &patched).unwrap();
        let layout = method_code_attr(
            &patched,
            &parsed,
            "ConnectedRows",
            "(Lorg/polyfrost/polyplus/client/gui/AccountsPanelState;Landroidx/compose/runtime/Composer;I)V",
        )
        .unwrap();
        let out = &patched[layout.code_start..layout.code_start + layout.code_len];
        assert_eq!(&out[493..498], &[0x04, 0x00, 0x00, 0x00, 0x00]);
        assert_eq!(&out[498..501], &[0x9a, 0x00, 0x53]);
        assert_eq!(&out[598..601], &[0x57, 0x57, 0x00]);
        assert_eq!(&out[596..598], &[0x2b, 0x03]);
        assert_eq!(
            patch_class(ACCOUNT_SWITCHER_CLASS, &patched).unwrap(),
            None,
            "second pass is a no-op"
        );
    }

    #[test]
    fn header_wordmark_uses_raster_logo_via_themed_icon() {
        let desc = "(Ljava/lang/String;JFLandroidx/compose/ui/Modifier;Landroidx/compose/runtime/Composer;II)V";
        let pool = vec![
            utf8_entry("Wordmark"),                  // 1
            utf8_entry(desc),                        // 2
            utf8_entry("Code"),                      // 3
            utf8_entry("logo"),                      // 4
            string_entry(4),                         // 5
            utf8_entry("org/polyfrost/polyplus/client/gui/lobbyshell/LobbyKitKt"), // 6
            cp_class(6),                             // 7
            utf8_entry("LobbyIcon-BazWgJc"),         // 8
            utf8_entry(desc),                        // 9
            cp_nat(8, 9),                            // 10
            cp_methodref(7, 10),                     // 11
            utf8_entry("org/polyfrost/polyplus/client/gui/PolyPlusShapesKt"), // 12
            cp_class(12),                            // 13
        ];
        let mut code = vec![0u8; 1010];
        code[977] = 0x12;
        code[978] = 5;
        code[1001] = 0xb8;
        code[1002] = 0;
        code[1003] = 11;
        let original = class_with_single_method(&pool, 7, 1, 2, 3, 2, &code);
        let patched = patch_class(MENU_CHROME_CLASS, &original)
            .unwrap()
            .expect("wordmark logo should be patched");
        let parsed = parse_class(MENU_CHROME_CLASS, &patched).unwrap();
        let layout = method_code_attr(&patched, &parsed, "Wordmark", desc).unwrap();
        assert_eq!(layout.code_len, 1010);
        let out = &patched[layout.code_start..layout.code_start + layout.code_len];
        assert_eq!(&out[977..979], &[0x12, 5]);
        assert_eq!(out[1001], 0xb8);
        let new_ref = u16::from_be_bytes([out[1002], out[1003]]);
        assert_ne!(new_ref, 11);
        let entry = parsed.entries[new_ref as usize].as_ref().unwrap();
        assert_eq!(entry.tag, 10);
        let class_entry = parsed.entries[entry.u16_at(1) as usize].as_ref().unwrap();
        assert_eq!(
            cp_class_name(&parsed, entry.u16_at(1) as usize),
            Some("org/polyfrost/polyplus/client/gui/PolyPlusShapesKt")
        );
        let nat = parsed.entries[entry.u16_at(3) as usize].as_ref().unwrap();
        assert_eq!(cp_utf8(&parsed, nat.u16_at(1) as usize), Some("ThemedIcon-BazWgJc"));
        assert_eq!(cp_utf8(&parsed, nat.u16_at(3) as usize), Some(desc));
        let _ = class_entry;
        let string_entry_ref = parsed.entries[5].as_ref().unwrap();
        assert_eq!(
            cp_utf8(&parsed, string_entry_ref.u16_at(1) as usize),
            Some(MAIN_MENU_LOGO_PNG)
        );
        assert_eq!(
            patch_class(MENU_CHROME_CLASS, &patched).unwrap(),
            None,
            "second pass is a no-op"
        );
    }

    #[test]
    fn local_skin_override_patch_keeps_for_player_verifiable() {
        let class_name = "org/polyfrost/polyplus/client/cosmetics/LocalSkinOverride.class";
        let pool = vec![
            utf8_entry("org/polyfrost/polyplus/client/cosmetics/LocalSkinOverride"), // 1
            cp_class(1),                                                            // 2
            utf8_entry("forPlayer"),                                                // 3
            utf8_entry("(Ljava/util/UUID;)Lorg/polyfrost/polyplus/client/gui/preview/PreviewSkin;"), // 4
            utf8_entry("Code"),                                                     // 5
            utf8_entry("kotlin/jvm/internal/Intrinsics"),                           // 6
            cp_class(6),                                                            // 7
            utf8_entry("checkNotNullParameter"),                                    // 8
            utf8_entry("(Ljava/lang/Object;Ljava/lang/String;)V"),                  // 9
            cp_nat(8, 9),                                                           // 10
            cp_methodref(7, 10),                                                    // 11
        ];
        // Original 2.7.x Kotlin bytecode: 14 straight-line bytes, no frames.
        let original_code = [
            0x2a, 0x12, 0x11, 0xb8, 0x00, 0x0b, 0xb2, 0x00, 0x00, 0x2a, 0xb6, 0x00, 0x00, 0xb0,
        ];
        let mut bytes = class_with_single_method(&pool, 2, 3, 4, 5, 2, &original_code);
        assert!(patch_local_skin_override(class_name, &mut bytes).unwrap());
        let parsed = parse_class(class_name, &bytes).unwrap();
        let (start, len) = method_code_range(&bytes, &parsed, "forPlayer").unwrap();
        assert_eq!(len, 14);
        let code = &bytes[start..start + len];
        let bridge = cp_method_ref(
            &parsed,
            "org/polyfrost/polyplus/client/cosmetics/RemoteSkinBridge",
            "forPlayer",
            "(Ljava/util/UUID;)Lorg/polyfrost/polyplus/client/gui/preview/PreviewSkin;",
        )
        .expect("bridge method ref is present");
        assert_eq!(&code[0..6], &original_code[0..6]);
        assert_eq!(code[6], 0x2a);
        assert_eq!(code[7], 0xb8);
        assert_eq!(u16::from_be_bytes([code[8], code[9]]) as usize, bridge);
        // Padding nops must sit before the final areturn: bytes after an
        // unconditional return are dead code that the verifier rejects
        // without a StackMapTable frame.
        assert_eq!(&code[10..14], &[0x00, 0x00, 0x00, 0xb0]);
        assert!(
            !patch_local_skin_override(class_name, &mut bytes).unwrap(),
            "second pass is a no-op"
        );

        // Legacy broken layout (areturn followed by three dead nops) is repaired.
        let mut legacy = bytes.clone();
        let legacy_parsed = parse_class(class_name, &legacy).unwrap();
        let (legacy_start, _) = method_code_range(&legacy, &legacy_parsed, "forPlayer").unwrap();
        legacy[legacy_start + 10] = 0xb0;
        legacy[legacy_start + 11] = 0x00;
        legacy[legacy_start + 12] = 0x00;
        legacy[legacy_start + 13] = 0x00;
        assert!(patch_local_skin_override(class_name, &mut legacy).unwrap());
        let legacy_parsed = parse_class(class_name, &legacy).unwrap();
        let (legacy_start, legacy_len) =
            method_code_range(&legacy, &legacy_parsed, "forPlayer").unwrap();
        assert_eq!(legacy_len, 14);
        assert_eq!(
            &legacy[legacy_start + 10..legacy_start + 14],
            &[0x00, 0x00, 0x00, 0xb0]
        );
        assert!(!patch_local_skin_override(class_name, &mut legacy).unwrap());
    }

    fn build_test_zip(files: &[(&str, &[u8])]) -> Vec<u8> {
        let mut out = Vec::new();
        let mut central = Vec::new();
        for (name, data) in files {
            let offset = out.len() as u32;
            let compressed = compress(data).unwrap();
            let crc = crc32fast::hash(data);
            let name_bytes = name.as_bytes();
            let mut header = Vec::new();
            header.extend_from_slice(&0x0403_4b50u32.to_le_bytes());
            header.extend_from_slice(&20u16.to_le_bytes());
            header.extend_from_slice(&0x0800u16.to_le_bytes());
            header.extend_from_slice(&8u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            header.extend_from_slice(&crc.to_le_bytes());
            header.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            header.extend_from_slice(&(data.len() as u32).to_le_bytes());
            header.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            header.extend_from_slice(&0u16.to_le_bytes());
            out.extend_from_slice(&header);
            out.extend_from_slice(name_bytes);
            out.extend_from_slice(&compressed);

            central.extend_from_slice(&0x0201_4b50u32.to_le_bytes());
            central.extend_from_slice(&((3u16 << 8) | 20).to_le_bytes());
            central.extend_from_slice(&20u16.to_le_bytes());
            central.extend_from_slice(&0x0800u16.to_le_bytes());
            central.extend_from_slice(&8u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&crc.to_le_bytes());
            central.extend_from_slice(&(compressed.len() as u32).to_le_bytes());
            central.extend_from_slice(&(data.len() as u32).to_le_bytes());
            central.extend_from_slice(&(name_bytes.len() as u16).to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u16.to_le_bytes());
            central.extend_from_slice(&0u32.to_le_bytes());
            central.extend_from_slice(&offset.to_le_bytes());
            central.extend_from_slice(name_bytes);
        }
        let cd_offset = out.len() as u32;
        let cd_size = central.len() as u32;
        out.extend_from_slice(&central);
        out.extend_from_slice(&0x0605_4b50u32.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&(files.len() as u16).to_le_bytes());
        out.extend_from_slice(&cd_size.to_le_bytes());
        out.extend_from_slice(&cd_offset.to_le_bytes());
        out.extend_from_slice(&0u16.to_le_bytes());
        out
    }

    #[test]
    fn jar_repack_rewrites_branded_entries_and_copies_the_rest() {
        let class = class_file(
            &[
                utf8_entry("OneClient"),
                string_entry(1),
                utf8_entry("oneclient:config:\u{1}"),
                string_entry(3),
            ],
            &[0, 0x21, 0, 0],
        );
        let oneconfig_copy = class_file(
            &[
                utf8_entry("Open in OneConfig"),
                string_entry(1),
                utf8_entry("OneConfigUIScreen"),
                string_entry(3),
            ],
            &[0, 0x21, 0, 0],
        );
        let fabric = br#"{"schemaVersion":1,"id":"polyplus","description":"Various expansions for the OneClient 'modpack'"}"#;
        let lang = br#"{"polyplus.mainmenu.switchToOneClient":"OneClient Menu","polyplus.other":"stay"}"#;
        let unrelated = b"hello world".as_slice();
        let original = build_test_zip(&[
            ("assets/polyplus/brand/oneclient.svg", b"<svg>old</svg>"),
            ("assets/polyplus/mainmenu/avatar.png", b"old avatar"),
            ("assets/polyplus/textures/badge.png", b"old tab badge"),
            ("assets/polyplus/textures/badge_font.png", b"old badge font"),
            ("assets/polyplus/textures/nameplate/badge.png", b"old badge art"),
            (
                "assets/polyplus/textures/nameplate/badge_outline.png",
                b"old badge outline",
            ),
            ("fabric.mod.json", fabric),
            ("assets/polyplus/lang/en_us.json", lang),
            ("org/example/Test.class", &class),
            ("org/example/OneConfigCopy.class", &oneconfig_copy),
            ("data/keep.bin", unrelated),
        ]);

        let patched = patch_jar(&original).unwrap();
        let entries = parse_zip(&patched).unwrap();
        let missing_brand_assets = BRAND_ASSETS
            .iter()
            .filter(|(name, _)| ![
                "assets/polyplus/brand/oneclient.svg",
                "assets/polyplus/mainmenu/avatar.png",
                "assets/polyplus/textures/badge.png",
                "assets/polyplus/textures/badge_font.png",
                "assets/polyplus/textures/nameplate/badge.png",
                "assets/polyplus/textures/nameplate/badge_outline.png",
            ]
            .contains(name))
            .count();
        assert_eq!(entries.len(), 11 + missing_brand_assets);
        assert!(
            entries
                .iter()
                .any(|entry| entry.name == "assets/polyplus/mainmenu/logo.png"),
            "new brand assets are appended to the jar"
        );

        let read_entry = |name: &str| -> Vec<u8> {
            let entry = entries.iter().find(|entry| entry.name == name).unwrap();
            let data = &patched[entry.data_start..entry.data_start + entry.comp_size as usize];
            let out = decompress(entry.method, data).unwrap();
            assert_eq!(out.len() as u32, entry.uncomp_size);
            assert_eq!(crc32fast::hash(&out), entry.crc);
            assert_eq!(entry.flags & 0x0008, 0, "data descriptor bit is cleared");
            out
        };

        assert_eq!(
            read_entry("assets/polyplus/brand/oneclient.svg"),
            include_bytes!("../assets/brand/oneclient.svg")
        );
        assert_eq!(
            read_entry("assets/polyplus/mainmenu/avatar.png"),
            include_bytes!("../assets/brand/mainmenu/avatar.png")
        );
        assert_eq!(
            read_entry("assets/polyplus/mainmenu/logo.png"),
            include_bytes!("../assets/brand/mainmenu/logo.png"),
            "the raster main-menu logo is added as a new entry"
        );
        for (entry, asset) in [
            (
                "assets/polyplus/textures/badge.png",
                include_bytes!("../assets/brand/textures/badge.png").as_slice(),
            ),
            (
                "assets/polyplus/textures/badge_font.png",
                include_bytes!("../assets/brand/textures/badge_font.png").as_slice(),
            ),
            (
                "assets/polyplus/textures/nameplate/badge.png",
                include_bytes!("../assets/brand/textures/nameplate/badge.png").as_slice(),
            ),
            (
                "assets/polyplus/textures/nameplate/badge_outline.png",
                include_bytes!("../assets/brand/textures/nameplate/badge_outline.png").as_slice(),
            ),
        ] {
            assert_eq!(read_entry(entry), asset, "{entry} gets the Zuchito badge");
        }
        let fabric_out: Value = serde_json::from_slice(&read_entry("fabric.mod.json")).unwrap();
        assert_eq!(
            fabric_out["description"],
            "Various expansions for the Zuchito Client 'modpack'"
        );
        assert_eq!(
            patched,
            patch_jar(&patched).unwrap(),
            "patching a branded jar is a no-op"
        );
        let lang_out: Value = serde_json::from_slice(&read_entry("assets/polyplus/lang/en_us.json")).unwrap();
        assert_eq!(lang_out["polyplus.mainmenu.switchToOneClient"], "Zuchito Client Menu");
        assert_eq!(lang_out["polyplus.other"], "stay");
        assert_eq!(read_entry("data/keep.bin"), unrelated);

        let class_out = read_entry("org/example/Test.class");
        let parsed = parse_class("org/example/Test.class", &class_out).unwrap();
        let strings: Vec<&str> = parsed
            .entries
            .iter()
            .flatten()
            .filter(|entry| entry.tag == 8)
            .map(|entry| {
                parsed.entries[entry.u16_at(1) as usize]
                    .as_ref()
                    .unwrap()
                    .utf8
                    .as_deref()
                    .unwrap()
            })
            .collect();
        assert!(strings.contains(&"Zuchito Client"));
        assert!(strings.contains(&"oneclient:config:\u{1}"));

        let oneconfig_out = read_entry("org/example/OneConfigCopy.class");
        let parsed = parse_class("org/example/OneConfigCopy.class", &oneconfig_out).unwrap();
        let strings: Vec<&str> = parsed
            .entries
            .iter()
            .flatten()
            .filter(|entry| entry.tag == 8)
            .map(|entry| {
                parsed.entries[entry.u16_at(1) as usize]
                    .as_ref()
                    .unwrap()
                    .utf8
                    .as_deref()
                    .unwrap()
            })
            .collect();
        assert!(strings.contains(&"Open in ZuchitoConfig"));
        assert!(strings.contains(&"OneConfigUIScreen"));
    }

    #[test]
    fn oneconfig_only_replaces_standalone_display_token() {
        assert_eq!(
            replace_standalone_oneconfig("OneConfig").as_deref(),
            Some("ZuchitoConfig")
        );
        assert_eq!(
            replace_standalone_oneconfig("Welcome to OneConfig!").as_deref(),
            Some("Welcome to ZuchitoConfig!")
        );
        assert_eq!(
            replace_standalone_oneconfig("Open OneConfig's menu").as_deref(),
            Some("Open ZuchitoConfig's menu")
        );
        assert_eq!(
            replace_standalone_oneconfig("\u{1} (OneConfig)").as_deref(),
            Some("\u{1} (ZuchitoConfig)")
        );
        for keep in [
            "OneConfigUIScreen",
            "OneConfigUI",
            "OneConfigKeybind",
            "OneConfig/Effect Catalog",
            "OneConfig-ConfigSave",
            "org/polyfrost/oneconfig/internal/OneConfig",
            "oneconfig",
            "oneconfig.pause_menu.open",
        ] {
            assert_eq!(replace_standalone_oneconfig(keep), None, "{keep} should stay");
        }
    }

    #[test]
    fn oneconfig_class_patches_visible_copy_and_preserves_paths_and_identifiers() {
        let theme = "org/polyfrost/oneconfig/internal/ThemeConfig.class";
        let annotation = class_file(
            &[utf8_entry("The accent color of the OneConfig Interface")],
            &[0, 0x21, 0, 0],
        );
        let patched = patch_oneconfig_class(theme, &annotation).unwrap().unwrap();
        let parsed = parse_class(theme, &patched).unwrap();
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some("The accent color of the ZuchitoConfig Interface")
        );
        assert!(patch_oneconfig_class(theme, &patched).unwrap().is_none());

        let literal = class_file(
            &[utf8_entry("OneConfig"), string_entry(1)],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        let class_name =
            "org/polyfrost/oneconfig/api/ui/v1/keybind/internal/MinecraftKeybindBridgeImpl.class";
        let patched = patch_oneconfig_class(class_name, &literal)
            .unwrap()
            .unwrap();
        let parsed = parse_class(class_name, &patched).unwrap();
        assert_eq!(parsed.count, 4);
        assert_eq!(parsed.entries[2].as_ref().unwrap().u16_at(1), 3);
        assert_eq!(
            parsed.entries[3].as_ref().unwrap().utf8.as_deref(),
            Some("ZuchitoConfig")
        );
        assert!(patch_oneconfig_class(class_name, &patched).unwrap().is_none());

        let compound = class_file(
            &[utf8_entry("OneConfigUIScreen"), string_entry(1)],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        assert!(patch_oneconfig_class(theme, &compound).unwrap().is_none());

        let fonts_path = "org/polyfrost/oneconfig/internal/ui/themes/UiFonts.class";
        let folder = class_file(
            &[utf8_entry("OneConfig"), string_entry(1)],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        assert!(patch_oneconfig_class(fonts_path, &folder).unwrap().is_none());
    }

    #[test]
    fn oneconfig_jar_repack_patches_outer_and_nested_resources() {
        let theme_class = class_file(
            &[
                utf8_entry("Turns every animation in OneConfig on or off"),
                utf8_entry("OneConfig"),
                string_entry(2),
            ],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        let fonts_class = class_file(
            &[utf8_entry("OneConfig"), string_entry(1)],
            &[0, 0x21, 0, 0, 0, 0, 0, 0],
        );
        let nested = build_test_zip(&[
            (
                "assets/oneconfig/en_default.lang",
                b"oneconfig.pause_menu.open=OneConfig\noneconfig.keep=OneConfigUIScreen\n",
            ),
            (
                "org/polyfrost/oneconfig/internal/ThemeConfig.class",
                &theme_class,
            ),
            (
                "org/polyfrost/oneconfig/internal/ui/themes/UiFonts.class",
                &fonts_class,
            ),
        ]);
        let fabric = br#"{"schemaVersion":1,"id":"oneconfig","name":"OneConfig","icon":"oneconfig-icon.png"}"#;
        let lang = br#"{"oneconfig.pagegroup.oneconfig":"OneConfig","oneconfig.keep":"OneConfigUIScreen","oneconfig.open":"Open OneConfig"}"#;
        let original = build_test_zip(&[
            ("fabric.mod.json", fabric),
            ("assets/oneconfig/lang/en_us.json", lang),
            ("META-INF/jars/internal-1.12.1.jar", &nested),
        ]);

        let patched = patch_oneconfig_jar(&original).unwrap();
        assert_ne!(patched, original);
        let entries = parse_zip(&patched).unwrap();
        let read_entry = |archive: &[u8], entries: &[ZipEntry], name: &str| -> Vec<u8> {
            let entry = entries.iter().find(|entry| entry.name == name).unwrap();
            let data = &archive[entry.data_start..entry.data_start + entry.comp_size as usize];
            decompress(entry.method, data).unwrap()
        };

        let fabric_out: Value =
            serde_json::from_slice(&read_entry(&patched, &entries, "fabric.mod.json")).unwrap();
        assert_eq!(fabric_out["id"], "oneconfig");
        assert_eq!(fabric_out["name"], "ZuchitoConfig");
        assert_eq!(fabric_out["icon"], "oneconfig-icon.png");

        let lang_out: Value = serde_json::from_slice(&read_entry(
            &patched,
            &entries,
            "assets/oneconfig/lang/en_us.json",
        ))
        .unwrap();
        assert_eq!(lang_out["oneconfig.pagegroup.oneconfig"], "ZuchitoConfig");
        assert_eq!(lang_out["oneconfig.keep"], "OneConfigUIScreen");
        assert_eq!(lang_out["oneconfig.open"], "Open ZuchitoConfig");

        let nested_out = read_entry(&patched, &entries, "META-INF/jars/internal-1.12.1.jar");
        let nested_entries = parse_zip(&nested_out).unwrap();
        let lang_file = read_entry(
            &nested_out,
            &nested_entries,
            "assets/oneconfig/en_default.lang",
        );
        assert_eq!(
            std::str::from_utf8(&lang_file).unwrap(),
            "oneconfig.pause_menu.open=ZuchitoConfig\noneconfig.keep=OneConfigUIScreen\n"
        );
        let theme_out = read_entry(
            &nested_out,
            &nested_entries,
            "org/polyfrost/oneconfig/internal/ThemeConfig.class",
        );
        let parsed = parse_class("ThemeConfig.class", &theme_out).unwrap();
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some("Turns every animation in ZuchitoConfig on or off")
        );
        assert_eq!(
            parsed.entries[4].as_ref().unwrap().utf8.as_deref(),
            Some("ZuchitoConfig")
        );
        let fonts_out = read_entry(
            &nested_out,
            &nested_entries,
            "org/polyfrost/oneconfig/internal/ui/themes/UiFonts.class",
        );
        let parsed = parse_class("UiFonts.class", &fonts_out).unwrap();
        assert_eq!(
            parsed.entries[1].as_ref().unwrap().utf8.as_deref(),
            Some("OneConfig"),
            "the OneConfig font folder path is preserved"
        );

        assert_eq!(
            patched,
            patch_oneconfig_jar(&patched).unwrap(),
            "patching a branded OneConfig jar is a no-op"
        );
    }

    #[test]
    #[ignore = "needs ZUCHITO_ONECONFIG_JAR pointing at a real OneConfig jar and ZUCHITO_ONECONFIG_OUT for the result"]
    fn patch_real_oneconfig_jar_smoke() {
        let source = std::env::var("ZUCHITO_ONECONFIG_JAR").expect("ZUCHITO_ONECONFIG_JAR");
        let out = std::env::var("ZUCHITO_ONECONFIG_OUT").expect("ZUCHITO_ONECONFIG_OUT");
        let original = std::fs::read(&source).unwrap();
        let started = std::time::Instant::now();
        let patched = patch_oneconfig_jar(&original).unwrap();
        println!(
            "patched OneConfig {} -> {} bytes in {:?}",
            original.len(),
            patched.len(),
            started.elapsed()
        );
        std::fs::write(&out, &patched).unwrap();
    }

    #[test]
    #[ignore = "needs ZUCHITO_POLYPLUS_JAR pointing at a real PolyPlus jar and ZUCHITO_POLYPLUS_OUT for the result"]
    fn patch_real_jar_smoke() {
        let source = std::env::var("ZUCHITO_POLYPLUS_JAR").expect("ZUCHITO_POLYPLUS_JAR");
        let out = std::env::var("ZUCHITO_POLYPLUS_OUT").expect("ZUCHITO_POLYPLUS_OUT");
        let original = std::fs::read(&source).unwrap();
        let started = std::time::Instant::now();
        let patched = patch_jar(&original).unwrap();
        println!(
            "patched {} -> {} bytes in {:?}",
            original.len(),
            patched.len(),
            started.elapsed()
        );
        std::fs::write(&out, &patched).unwrap();
    }
}
