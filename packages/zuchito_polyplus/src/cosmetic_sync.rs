//! Shared Cosmetics & Skin Sync client.
//!
//! Zuchito Client publishes the active look (skin, cape, equipped Poly+
//! cosmetics, particle color) to a small shared sync service keyed by the
//! lowercase username, and caches every profile it sees on disk.  The local
//! Poly+ proxy serves the cached skin PNGs and feeds synthetic websocket
//! packets to the in-game mod, while the patched `RemoteSkinBridge` class
//! reads the bridge cache written here to render remote players' skins.
//!
//! The service is optional: without a configured URL everything stays local
//! and the disk cache keeps working as a fallback when the service is
//! unreachable.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Mutex as StdMutex, OnceLock, RwLock};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha1::{Digest, Sha1};
use tokio::sync::{broadcast, mpsc};
use uuid::Uuid;
use zuchito_auth::MinecraftAccount;

use crate::REQUEST_TIMEOUT;

pub const CONFIG_FILE: &str = "cosmetic_sync.json";
pub const ENV_URL: &str = "ZUCHITO_COSMETIC_SYNC_URL";
pub const BRIDGE_FILE: &str = "bridge_cache.txt";
const CACHE_SUBDIR: &str = "cosmetic-sync";
const PROFILES_FILE: &str = "profiles.json";
const OWN_FILE: &str = "own.json";
const ASSETS_SUBDIR: &str = "assets";
const REFRESH_TICK: Duration = Duration::from_secs(15);
const PERIODIC_REFRESH: Duration = Duration::from_secs(60);
const RECENT_WINDOW: Duration = Duration::from_secs(180);
const MOJANG_REFRESH: i64 = 10 * 60 * 1000;
const MAX_BATCH: usize = 100;
const MAX_IMAGE_BYTES: usize = 1024 * 1024;
const ASSET_PREFIX: &str = "/cosmetic-sync/asset/";

const KNOWN_SLOTS: &[&str] = &[
    "hat",
    "glasses",
    "backpack",
    "cape",
    "wings",
    "shoulder",
    "left_hand",
    "right_hand",
    "boots",
    "aura",
    "pet",
    "nameplate",
    "effect_a",
    "effect_b",
    "tail",
];

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| i64::try_from(d.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

fn sha1_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha1::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(digest.len() * 2);
    for byte in digest {
        use std::fmt::Write as _;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

fn normalize_lower(username: &str) -> String {
    username.trim().to_ascii_lowercase()
}

/// A single equipped cosmetic entry in the shared profile shape.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncedCosmetic {
    pub slot: String,
    #[serde(alias = "id", alias = "cosmeticId")]
    pub cosmetic_id: i32,
}

/// Profile exchanged through the sync service and kept in the local cache.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SyncedProfile {
    #[serde(default)]
    pub username: String,
    #[serde(default)]
    pub uuid: Option<Uuid>,
    #[serde(default)]
    pub offline_uuid: Option<Uuid>,
    #[serde(default)]
    pub skin_base64_or_url: Option<String>,
    #[serde(default)]
    pub slim: bool,
    #[serde(default)]
    pub skin_hash: Option<String>,
    /// Locally resolved SHA-1 of the cape PNG, when one is cached.
    #[serde(default)]
    pub cape_hash: Option<String>,
    #[serde(default)]
    pub cape_id_or_url: Option<String>,
    #[serde(default)]
    pub cosmetics: Vec<SyncedCosmetic>,
    #[serde(default)]
    pub particle_color: Option<i32>,
    #[serde(default)]
    pub updated_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct CacheFile {
    #[serde(default)]
    profiles: BTreeMap<String, SyncedProfile>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
struct OwnState {
    #[serde(default)]
    account_id: String,
    #[serde(default)]
    username: String,
    #[serde(default)]
    offline: bool,
    #[serde(default)]
    skin_url: Option<String>,
    #[serde(default)]
    cape_url: Option<String>,
    #[serde(default)]
    slim: bool,
    #[serde(default)]
    skin_checked_at: i64,
    #[serde(default)]
    has_particle_hint: bool,
    #[serde(default)]
    particle_hint: Option<i32>,
    /// Source the cached skin asset was last resolved from, so an unchanged
    /// Mojang URL doesn't get downloaded on every refresh tick.
    #[serde(default)]
    applied_skin_source: Option<String>,
}

impl OwnState {
    fn account_uuid(&self) -> Option<Uuid> {
        Uuid::parse_str(&self.account_id).ok()
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
struct OfflineSkin {
    #[serde(default)]
    url: String,
    #[serde(default = "default_model")]
    model: String,
}

fn default_model() -> String {
    "classic".to_string()
}

#[derive(Debug, Clone, Default, Deserialize)]
struct OfflineCape {
    #[serde(default)]
    id: String,
    #[serde(default)]
    url: String,
}

#[derive(Debug, Clone, Default, Deserialize)]
struct OfflineSnapshot {
    #[serde(default)]
    active_skin: Option<OfflineSkin>,
    #[serde(default)]
    capes: Vec<OfflineCape>,
    #[serde(default)]
    active_cape_id: Option<String>,
    #[serde(default)]
    equipped: BTreeMap<String, i32>,
    #[serde(default)]
    particle_color: Option<i32>,
}

#[derive(Debug, Clone)]
enum Command {
    Wake,
    FetchUuids(Vec<Uuid>),
}

#[derive(Default)]
struct Pending {
    uuids: HashSet<Uuid>,
}

struct SyncRuntime {
    url: Option<String>,
    cache: RwLock<BTreeMap<String, SyncedProfile>>,
    by_uuid: RwLock<HashMap<Uuid, String>>,
    own: StdMutex<Option<OwnState>>,
    updates: broadcast::Sender<Vec<SyncedProfile>>,
    commands: mpsc::UnboundedSender<Command>,
    commands_rx: StdMutex<Option<mpsc::UnboundedReceiver<Command>>>,
    pending: StdMutex<Pending>,
    watched: RwLock<HashSet<Uuid>>,
    recent: StdMutex<HashMap<Uuid, Instant>>,
    last_upload: StdMutex<Option<(String, String, Instant)>>,
}

impl SyncRuntime {
    fn new() -> Self {
        let url = configured_url();
        let (profiles, own) = load_state_from_disk();
        let mut cache = BTreeMap::new();
        let mut by_uuid = HashMap::new();
        for (key, mut profile) in profiles {
            normalize_profile(&mut profile);
            if profile.username.is_empty() {
                continue;
            }
            let key = if key.is_empty() {
                normalize_lower(&profile.username)
            } else {
                normalize_lower(&key)
            };
            for alias in profile_aliases(&profile) {
                by_uuid.insert(alias, key.clone());
            }
            cache.insert(key, profile);
        }
        let (updates, _) = broadcast::channel(64);
        let (commands, commands_rx) = mpsc::unbounded_channel();
        Self {
            url,
            cache: RwLock::new(cache),
            by_uuid: RwLock::new(by_uuid),
            own: StdMutex::new(own),
            updates,
            commands,
            commands_rx: StdMutex::new(Some(commands_rx)),
            pending: StdMutex::new(Pending::default()),
            watched: RwLock::new(HashSet::new()),
            recent: StdMutex::new(HashMap::new()),
            last_upload: StdMutex::new(None),
        }
    }

    fn persist_cache(&self) {
        let Some(dir) = cache_dir() else { return };
        let profiles = self
            .cache
            .read()
            .map(|cache| cache.clone())
            .unwrap_or_default();
        let file = CacheFile { profiles };
        if let Ok(data) = serde_json::to_vec_pretty(&file) {
            write_atomic(&dir.join(PROFILES_FILE), &data);
        }
    }

    fn write_bridge_file(&self) {
        let Some(dir) = cache_dir() else { return };
        let mut entries: BTreeMap<String, (String, bool, Option<String>)> = BTreeMap::new();
        if let Ok(cache) = self.cache.read() {
            for profile in cache.values() {
                let skin_hash = profile.skin_hash.as_deref().map(normalize_hash).flatten();
                // A cape cosmetic equipped through Poly+ renders itself; only
                // expose the synced cape image when no cosmetic cape is worn.
                let has_cosmetic_cape = profile.cosmetics.iter().any(|c| c.slot == "cape");
                let cape_hash = if has_cosmetic_cape {
                    None
                } else {
                    profile.cape_hash.as_deref().map(normalize_hash).flatten()
                };
                if skin_hash.is_none() && cape_hash.is_none() {
                    continue;
                }
                let hash = skin_hash.unwrap_or_default();
                for alias in profile_aliases(profile) {
                    entries.insert(
                        alias.to_string(),
                        (hash.clone(), profile.slim, cape_hash.clone()),
                    );
                }
            }
        }
        let mut text = String::new();
        for (uuid, (hash, slim, cape)) in entries {
            use std::fmt::Write as _;
            let _ = writeln!(
                text,
                "{uuid}|{hash}|{}|{}",
                u8::from(slim),
                cape.unwrap_or_default()
            );
        }
        write_atomic(&dir.join(BRIDGE_FILE), text.as_bytes());
    }

    fn store_profile(&self, profile: SyncedProfile) -> bool {
        let key = normalize_lower(&profile.username);
        if key.is_empty() {
            return false;
        }
        if let Some(own) = self.own.lock().ok().and_then(|own| own.clone())
            && normalize_lower(&own.username) == key
        {
            // The local look is authoritative for our own profile; the sync
            // service is only the transport to other players.
            return false;
        }
        let changed = {
            let Ok(mut cache) = self.cache.write() else {
                return false;
            };
            match cache.get(&key) {
                Some(old) if profile_content_eq(old, &profile) => false,
                _ => {
                    cache.insert(key.clone(), profile.clone());
                    true
                }
            }
        };
        if !changed {
            return false;
        }
        if let Ok(mut index) = self.by_uuid.write() {
            index.retain(|_, value| value != &key);
            for alias in profile_aliases(&profile) {
                index.insert(alias, key.clone());
            }
        }
        self.persist_cache();
        self.write_bridge_file();
        let _ = self.updates.send(vec![profile]);
        true
    }

    async fn worker_loop(self: &'static SyncRuntime, mut rx: mpsc::UnboundedReceiver<Command>) {
        let mut ticker = tokio::time::interval(REFRESH_TICK);
        ticker.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
        let mut last_periodic: Option<Instant> = None;

        loop {
            tokio::select! {
                _ = ticker.tick() => {}
                command = rx.recv() => {
                    if let Some(command) = command {
                        self.handle_command(command);
                    }
                }
            }
            while let Ok(command) = rx.try_recv() {
                self.handle_command(command);
            }

            self.refresh_own().await;

            let mut uuids = self.take_pending();
            let periodic_due = last_periodic
                .is_none_or(|at| at.elapsed() >= PERIODIC_REFRESH);
            if periodic_due {
                last_periodic = Some(Instant::now());
                uuids.extend(self.periodic_uuids());
            }
            if !uuids.is_empty() {
                self.fetch_and_apply(uuids).await;
            }
        }
    }

    fn handle_command(&self, command: Command) {
        match command {
            Command::Wake => {}
            Command::FetchUuids(uuids) => {
                if let Ok(mut pending) = self.pending.lock() {
                    pending.uuids.extend(uuids);
                }
            }
        }
    }

    fn take_pending(&self) -> Vec<Uuid> {
        let pending = self
            .pending
            .lock()
            .map(|mut pending| std::mem::take(&mut *pending))
            .unwrap_or_default();
        pending.uuids.into_iter().collect()
    }

    fn periodic_uuids(&self) -> Vec<Uuid> {
        let mut out: HashSet<Uuid> = self
            .watched
            .read()
            .map(|watched| watched.iter().copied().collect())
            .unwrap_or_default();
        if let Ok(mut recent) = self.recent.lock() {
            recent.retain(|_, at| at.elapsed() < RECENT_WINDOW);
            out.extend(recent.keys().copied());
        }
        out.into_iter().take(MAX_BATCH).collect()
    }

    async fn refresh_own(&self) {
        let Some(mut own) = self.own.lock().ok().and_then(|own| own.clone()) else {
            return;
        };
        let Some(account_id) = own.account_uuid() else {
            return;
        };
        if own.username.trim().is_empty() {
            return;
        }

        let client = crate::api::client().ok();
        if !own.offline {
            let stale = own.skin_url.is_none()
                || now_ms().saturating_sub(own.skin_checked_at) >= MOJANG_REFRESH;
            if stale {
                own.skin_checked_at = now_ms();
                if let Some(client) = client
                    && let Some((url, slim, cape)) = fetch_mojang_skin(&client, account_id).await
                {
                    own.skin_url = Some(url);
                    own.slim = slim;
                    own.cape_url = cape;
                }
            }
        }

        let key = normalize_lower(&own.username);
        let previous = self
            .cache
            .read()
            .ok()
            .and_then(|cache| cache.get(&key).cloned());
        let built = build_own_profile(&own, previous.as_ref(), client).await;

        if let Ok(mut guard) = self.own.lock() {
            if guard.as_ref().is_some_and(|current| current.account_id == own.account_id) {
                *guard = Some(own.clone());
            }
        }
        save_own(&own);

        let Some((mut profile, applied_source)) = built else {
            return;
        };
        normalize_profile(&mut profile);
        own.applied_skin_source = applied_source;
        if let Ok(mut guard) = self.own.lock() {
            if guard.as_ref().is_some_and(|current| current.account_id == own.account_id) {
                *guard = Some(own.clone());
            }
        }
        save_own(&own);

        // Refresh our entry in the local cache (used as offline fallback and
        // to keep the Java bridge cache current).
        let changed = {
            let Ok(mut cache) = self.cache.write() else {
                return;
            };
            match cache.get(&key) {
                Some(old) if profile_content_eq(old, &profile) => false,
                _ => {
                    cache.insert(key.clone(), profile.clone());
                    true
                }
            }
        };
        if changed {
            if let Ok(mut index) = self.by_uuid.write() {
                index.retain(|_, value| value != &key);
                for alias in profile_aliases(&profile) {
                    index.insert(alias, key.clone());
                }
            }
            self.persist_cache();
            self.write_bridge_file();
            let _ = self.updates.send(vec![profile.clone()]);
        }

        if let Some(base) = self.url.clone()
            && let Some(client) = client
        {
            upload_own(&client, &base, &profile, &self.last_upload).await;
        }
    }

    async fn fetch_and_apply(&self, uuids: Vec<Uuid>) {
        let Some(base) = self.url.clone() else {
            return;
        };
        let Ok(client) = crate::api::client() else {
            return;
        };

        let mut uuid_list: Vec<String> = uuids
            .into_iter()
            .map(|uuid| uuid.to_string())
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        if uuid_list.is_empty() {
            return;
        }

        let endpoint = format!("{}/v1/players", base.trim_end_matches('/'));
        loop {
            if uuid_list.is_empty() {
                break;
            }
            let mut batch_uuids = Vec::new();
            while batch_uuids.len() < MAX_BATCH && !uuid_list.is_empty() {
                batch_uuids.push(uuid_list.remove(0));
            }
            let body = serde_json::json!({
                "uuids": batch_uuids,
            });
            let response = match client
                .post(&endpoint)
                .timeout(REQUEST_TIMEOUT)
                .header("Accept", "application/json")
                .json(&body)
                .send()
                .await
            {
                Ok(response) => response,
                Err(err) => {
                    tracing::debug!(%err, "[cosmetic-sync] could not reach the sync service");
                    return;
                }
            };
            if !response.status().is_success() {
                tracing::debug!(
                    status = %response.status(),
                    "[cosmetic-sync] sync service refused a batch lookup"
                );
                return;
            }
            #[derive(Deserialize)]
            struct BatchResponse {
                #[serde(default)]
                profiles: Vec<SyncedProfile>,
            }
            let batch: BatchResponse = match response.json().await {
                Ok(batch) => batch,
                Err(err) => {
                    tracing::debug!(%err, "[cosmetic-sync] sync service returned an unreadable batch");
                    return;
                }
            };
            for mut profile in batch.profiles {
                normalize_profile(&mut profile);
                if profile.username.is_empty() {
                    continue;
                }
                let key = normalize_lower(&profile.username);
                if self
                    .own
                    .lock()
                    .ok()
                    .and_then(|own| own.clone())
                    .is_some_and(|own| normalize_lower(&own.username) == key)
                {
                    continue;
                }
                ensure_profile_skin(&client, &mut profile).await;
                ensure_profile_cape(&client, &mut profile).await;
                self.store_profile(profile);
            }
        }
    }
}

static RUNTIME: OnceLock<SyncRuntime> = OnceLock::new();

fn runtime() -> &'static SyncRuntime {
    RUNTIME.get_or_init(SyncRuntime::new)
}

/// Start the background sync worker.  Safe to call more than once.
pub fn init() {
    runtime().ensure_worker();
}

impl SyncRuntime {
    fn ensure_worker(self: &'static SyncRuntime) {
        let handle = match tokio::runtime::Handle::try_current() {
            Ok(handle) => handle,
            Err(_) => return,
        };
        let receiver = self
            .commands_rx
            .lock()
            .ok()
            .and_then(|mut slot| slot.take());
        let Some(receiver) = receiver else {
            return;
        };
        handle.spawn(async move {
            self.worker_loop(receiver).await;
        });
    }
}

// ---------------------------------------------------------------------------
// Public client API
// ---------------------------------------------------------------------------

/// The configured sync service URL, or `None` when sync is disabled.
pub fn configured_url() -> Option<String> {
    let from_env = std::env::var(ENV_URL).ok().and_then(|raw| normalize_sync_url(&raw));
    from_env
        .or_else(file_config_url)
        .or_else(|| option_env!("ZUCHITO_COSMETIC_SYNC_URL").and_then(normalize_sync_url))
}

fn file_config_url() -> Option<String> {
    let dir = zuchito_common::paths::config_dir().ok()?;
    let raw = std::fs::read_to_string(dir.join(CONFIG_FILE)).ok()?;
    parse_config(&raw)
}

fn parse_config(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('{') {
        let value: Value = serde_json::from_str(trimmed).ok()?;
        let url = value
            .get("url")
            .or_else(|| value.get("serviceUrl"))
            .or_else(|| value.get("syncUrl"))
            .and_then(Value::as_str)?;
        normalize_sync_url(url)
    } else {
        normalize_sync_url(trimmed.lines().next().unwrap_or(""))
    }
}

fn normalize_sync_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim().trim_end_matches('/');
    if trimmed.is_empty() {
        return None;
    }
    let parsed = url::Url::parse(trimmed).ok()?;
    if !matches!(parsed.scheme(), "http" | "https") {
        return None;
    }
    Some(trimmed.to_string())
}

/// Directory where sync profiles, assets and bridge caches are stored.
#[must_use]
pub fn cache_dir() -> Option<PathBuf> {
    zuchito_common::paths::caches_dir()
        .ok()
        .map(|dir| dir.join(CACHE_SUBDIR))
}

/// Path passed to the game via `-Dzuchito.cosmeticSync.cache=...`.
#[must_use]
pub fn bridge_cache_path() -> Option<PathBuf> {
    cache_dir().map(|dir| dir.join(BRIDGE_FILE))
}

/// Read a cached skin PNG for the local proxy asset endpoint.
#[must_use]
pub fn asset_bytes(hash: &str) -> Option<Vec<u8>> {
    let hash = normalize_hash(hash)?;
    let dir = cache_dir()?.join(ASSETS_SUBDIR);
    let bytes = std::fs::read(dir.join(format!("{hash}.png"))).ok()?;
    (bytes.len() <= MAX_IMAGE_BYTES).then_some(bytes)
}

/// Look up a cached profile by any of its UUID aliases.
#[must_use]
pub fn profile_for_uuid(uuid: Uuid) -> Option<SyncedProfile> {
    let runtime = runtime();
    let key = runtime.by_uuid.read().ok()?.get(&uuid).cloned()?;
    runtime.cache.read().ok()?.get(&key).cloned()
}

/// Subscribe to profile updates (new or changed remote looks).
#[must_use]
pub fn subscribe_updates() -> broadcast::Receiver<Vec<SyncedProfile>> {
    runtime().updates.subscribe()
}

/// Ask the worker to immediately refresh these players from the sync service.
pub fn request_uuids(uuids: &[Uuid]) {
    if uuids.is_empty() {
        return;
    }
    let runtime = runtime();
    if let Ok(mut recent) = runtime.recent.lock() {
        let now = Instant::now();
        for uuid in uuids {
            recent.insert(*uuid, now);
        }
    }
    let _ = runtime.commands.send(Command::FetchUuids(uuids.to_vec()));
    let _ = runtime.commands.send(Command::Wake);
}

/// Replace the set of friends/group members the launcher cares about.
pub fn set_watched_players(players: Vec<Uuid>) {
    let runtime = runtime();
    if let Ok(mut watched) = runtime.watched.write() {
        *watched = players.iter().copied().collect();
    }
    request_uuids(&players);
}

/// Called by the proxy whenever the local equipped cosmetics change.
pub fn on_equipment_changed() {
    let runtime = runtime();
    let _ = runtime.commands.send(Command::Wake);
    runtime.ensure_worker();
}

/// Publish the account's current look.  `refresh_skin` forces a fresh skin
/// lookup (Mojang profile for Microsoft accounts, local files for offline).
pub fn publish_account(account: &MinecraftAccount, refresh_skin: bool) {
    let runtime = runtime();
    runtime.update_own_account(account, refresh_skin);
    runtime.ensure_worker();
    let _ = runtime.commands.send(Command::Wake);
}

/// Record an explicit particle color choice for Microsoft accounts (offline
/// accounts keep it in the local wardrobe file instead).
pub fn set_own_particle_color(account: &MinecraftAccount, color: Option<i32>) {
    let runtime = runtime();
    runtime.update_own_account(account, false);
    if let Ok(mut guard) = runtime.own.lock()
        && let Some(own) = guard.as_mut()
    {
        own.has_particle_hint = true;
        own.particle_hint = color;
        save_own(own);
    }
    let _ = runtime.commands.send(Command::Wake);
    runtime.ensure_worker();
}

/// Launch hook: register the account's look, bridge offline equipment into
/// the local proxy and wake the worker.
pub async fn prepare_launch(account: &MinecraftAccount) {
    let runtime = runtime();
    runtime.update_own_account(account, false);
    runtime.ensure_worker();
    if account.is_offline()
        && let Some(snapshot) = offline_snapshot(account.id)
    {
        crate::proxy::set_local_equipment(snapshot.equipped).await;
    }
    let _ = runtime.commands.send(Command::Wake);
}

/// Apply in-game equipment updates from an offline account back to its local
/// wardrobe file so the launcher and the sync profile stay in step.
pub(crate) fn update_offline_equipped(account_id: Uuid, equipped: &BTreeMap<String, i32>) {
    let Some(dir) = zuchito_common::paths::config_dir().ok() else {
        return;
    };
    let path = dir.join("wardrobe").join(format!("{account_id}.json"));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(mut value) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.insert(
        "equipped".to_string(),
        serde_json::to_value(equipped).unwrap_or(Value::Null),
    );
    if let Ok(data) = serde_json::to_vec_pretty(&value) {
        write_atomic(&path, &data);
    }
}

/// Apply a particle color change from the in-game websocket back to an
/// offline account's wardrobe file.
pub(crate) fn update_offline_particle_color(account_id: Uuid, color: Option<i32>) {
    let Some(dir) = zuchito_common::paths::config_dir().ok() else {
        return;
    };
    let path = dir.join("wardrobe").join(format!("{account_id}.json"));
    let Ok(raw) = std::fs::read_to_string(&path) else {
        return;
    };
    let Ok(mut value) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(object) = value.as_object_mut() else {
        return;
    };
    object.insert(
        "particle_color".to_string(),
        match color {
            Some(color) => Value::from(color),
            None => Value::Null,
        },
    );
    if let Ok(data) = serde_json::to_vec_pretty(&value) {
        write_atomic(&path, &data);
    }
}

impl SyncRuntime {
    fn update_own_account(&self, account: &MinecraftAccount, refresh_skin: bool) {
        let account_id = account.id.to_string();
        let username = account.username.trim().to_string();
        let offline = account.is_offline();
        let Ok(mut guard) = self.own.lock() else {
            return;
        };
        let same = guard.as_ref().is_some_and(|own| {
            own.account_id == account_id
                && own.username.eq_ignore_ascii_case(&username)
                && own.offline == offline
        });
        if same {
            if let Some(own) = guard.as_mut() {
                if refresh_skin && !offline {
                    own.skin_checked_at = 0;
                }
                if offline {
                    // Offline skins and capes always come from the wardrobe file.
                    own.skin_url = None;
                    own.cape_url = None;
                }
            }
        } else {
            *guard = Some(OwnState {
                account_id,
                username,
                offline,
                skin_url: None,
                cape_url: None,
                slim: false,
                skin_checked_at: 0,
                has_particle_hint: false,
                particle_hint: None,
                applied_skin_source: None,
            });
        }
        if let Some(own) = guard.as_ref() {
            save_own(own);
        }
    }
}

// ---------------------------------------------------------------------------
// Profile building / resolving
// ---------------------------------------------------------------------------

fn is_known_slot(slot: &str) -> bool {
    KNOWN_SLOTS.contains(&slot)
}

fn normalize_profile(profile: &mut SyncedProfile) {
    profile.username = profile.username.trim().to_string();
    if profile.offline_uuid.is_none() && !profile.username.is_empty() {
        profile.offline_uuid = Some(zuchito_auth::offline_uuid(&profile.username));
    }
    if let Some(hash) = profile.skin_hash.take() {
        profile.skin_hash = normalize_hash(&hash);
    }
    if let Some(hash) = profile.cape_hash.take() {
        profile.cape_hash = normalize_hash(&hash);
    }
    if profile.updated_at <= 0 {
        profile.updated_at = now_ms();
    }
    profile.cosmetics.retain_mut(|cosmetic| {
        cosmetic.slot = cosmetic.slot.trim().to_ascii_lowercase();
        is_known_slot(&cosmetic.slot)
    });
    profile.cosmetics.sort_by(|a, b| {
        a.slot
            .cmp(&b.slot)
            .then_with(|| a.cosmetic_id.cmp(&b.cosmetic_id))
    });
    profile.cosmetics.dedup();
}

fn profile_aliases(profile: &SyncedProfile) -> Vec<Uuid> {
    let mut out: Vec<Uuid> = [profile.uuid, profile.offline_uuid]
        .into_iter()
        .flatten()
        .collect();
    if out.is_empty()
        && let Ok(uuid) = Uuid::parse_str(profile.username.trim())
    {
        out.push(uuid);
    }
    out.sort();
    out.dedup();
    out
}

fn profile_content_eq(a: &SyncedProfile, b: &SyncedProfile) -> bool {
    let mut a = a.clone();
    let mut b = b.clone();
    a.updated_at = 0;
    b.updated_at = 0;
    a == b
}

fn content_hash(profile: &SyncedProfile) -> String {
    let mut copy = profile.clone();
    copy.updated_at = 0;
    let bytes = serde_json::to_vec(&copy).unwrap_or_default();
    sha1_hex(&bytes)
}

fn valid_hash(hash: &str) -> bool {
    (32..=64).contains(&hash.len())
        && hash
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn normalize_hash(hash: &str) -> Option<String> {
    let lower = hash.trim().to_ascii_lowercase();
    valid_hash(&lower).then_some(lower)
}

fn asset_dir() -> Option<PathBuf> {
    cache_dir().map(|dir| dir.join(ASSETS_SUBDIR))
}

fn asset_path(hash: &str) -> Option<PathBuf> {
    let hash = normalize_hash(hash)?;
    Some(asset_dir()?.join(format!("{hash}.png")))
}

fn save_asset_bytes(bytes: &[u8]) -> Option<String> {
    let dir = asset_dir()?;
    std::fs::create_dir_all(&dir).ok()?;
    let hash = sha1_hex(bytes);
    let path = dir.join(format!("{hash}.png"));
    if !path.is_file() {
        write_atomic(&path, bytes);
    }
    Some(hash)
}

fn data_uri(bytes: &[u8]) -> String {
    format!(
        "data:image/png;base64,{}",
        STANDARD.encode(bytes)
    )
}

fn decode_data_uri(source: &str) -> Result<Vec<u8>, String> {
    let (_, payload) = source
        .split_once(',')
        .ok_or_else(|| "data URI has no payload".to_string())?;
    STANDARD
        .decode(payload.trim())
        .or_else(|_| URL_SAFE_NO_PAD.decode(payload.trim()))
        .map_err(|err| err.to_string())
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

/// Resolve a skin/cape source (data URI, `local:` file or http(s) URL) into
/// raw PNG bytes, storing them in the asset cache and returning the SHA-1.
async fn resolve_image_source(
    source: &str,
    client: Option<&reqwest::Client>,
) -> Result<(Vec<u8>, String), String> {
    let source = source.trim();
    if source.is_empty() {
        return Err("empty source".to_string());
    }
    let bytes = if source.starts_with("data:") {
        decode_data_uri(source)?
    } else if source.starts_with(zuchito_common::paths::LOCAL_IMAGE_SCHEME) {
        let path = zuchito_common::paths::local_image_path(source)
            .ok_or_else(|| "invalid local image reference".to_string())?;
        let bytes = std::fs::read(path).map_err(|err| err.to_string())?;
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err("local image is too large".to_string());
        }
        bytes
    } else if source.starts_with("http://") || source.starts_with("https://") {
        let client = client.ok_or_else(|| "no HTTP client available".to_string())?;
        let response = client
            .get(source)
            .timeout(Duration::from_secs(10))
            .send()
            .await
            .map_err(|err| err.to_string())?;
        if !response.status().is_success() {
            return Err(format!("HTTP {}", response.status()));
        }
        let bytes = response.bytes().await.map_err(|err| err.to_string())?;
        if bytes.len() > MAX_IMAGE_BYTES {
            return Err("remote image is too large".to_string());
        }
        bytes.to_vec()
    } else {
        return Err("unsupported image source".to_string());
    };
    if !is_png(&bytes) {
        return Err("image is not a PNG".to_string());
    }
    let hash = save_asset_bytes(&bytes).ok_or_else(|| "could not cache image".to_string())?;
    Ok((bytes, hash))
}

async fn ensure_profile_skin(client: &reqwest::Client, profile: &mut SyncedProfile) {
    if let Some(hash) = profile
        .skin_hash
        .as_deref()
        .map(normalize_hash)
        .flatten()
        && asset_path(&hash).is_some_and(|path| path.is_file())
    {
        profile.skin_hash = Some(hash);
        return;
    }
    let Some(source) = profile.skin_base64_or_url.clone() else {
        return;
    };
    if source.trim().is_empty() {
        return;
    }
    if source.starts_with("http://") || source.starts_with("https://") {
        if let Some(hash) = profile
            .skin_hash
            .as_deref()
            .map(normalize_hash)
            .flatten()
            && asset_path(&hash).is_some_and(|path| path.is_file())
        {
            profile.skin_hash = Some(hash);
            return;
        }
    }
    match resolve_image_source(&source, Some(client)).await {
        Ok((_bytes, hash)) => profile.skin_hash = Some(hash),
        Err(err) => {
            tracing::debug!(%err, username = %profile.username, "[cosmetic-sync] could not cache a remote skin");
        }
    }
}

async fn ensure_profile_cape(client: &reqwest::Client, profile: &mut SyncedProfile) {
    if let Some(hash) = profile
        .cape_hash
        .as_deref()
        .map(normalize_hash)
        .flatten()
        && asset_path(&hash).is_some_and(|path| path.is_file())
    {
        profile.cape_hash = Some(hash);
        return;
    }
    let Some(source) = profile.cape_id_or_url.clone() else {
        return;
    };
    let source = source.trim();
    if source.is_empty() {
        return;
    }
    if source.starts_with("http://")
        || source.starts_with("https://")
        || source.starts_with("data:")
    {
        match resolve_image_source(source, Some(client)).await {
            Ok((_bytes, hash)) => profile.cape_hash = Some(hash),
            Err(err) => {
                tracing::debug!(%err, username = %profile.username, "[cosmetic-sync] could not cache a remote cape");
            }
        }
    }
}

fn offline_snapshot(account_id: Uuid) -> Option<OfflineSnapshot> {
    let dir = zuchito_common::paths::config_dir().ok()?;
    let path = dir.join("wardrobe").join(format!("{account_id}.json"));
    let raw = std::fs::read_to_string(path).ok()?;
    serde_json::from_str(&raw).ok()
}

fn plus_equipment() -> BTreeMap<String, i32> {
    let Some(dir) = zuchito_common::paths::data_dir().ok() else {
        return BTreeMap::new();
    };
    let Ok(raw) = std::fs::read_to_string(dir.join("plus_equipment.json")) else {
        return BTreeMap::new();
    };
    let Ok(value) = serde_json::from_str::<Value>(&raw) else {
        return BTreeMap::new();
    };
    value
        .get("equipped")
        .and_then(Value::as_object)
        .map(|map| {
            map.iter()
                .filter_map(|(slot, id)| {
                    let slot = slot.trim().to_ascii_lowercase();
                    let id = i32::try_from(id.as_i64()?).ok()?;
                    is_known_slot(&slot).then_some((slot, id))
                })
                .collect()
        })
        .unwrap_or_default()
}

async fn build_own_profile(
    own: &OwnState,
    previous: Option<&SyncedProfile>,
    client: Option<&reqwest::Client>,
) -> Option<(SyncedProfile, Option<String>)> {
    let account_id = own.account_uuid()?;
    let username = own.username.trim().to_string();
    if username.is_empty() {
        return None;
    }

    let mut slim = own.slim;
    let mut skin_source: Option<String> = own.skin_url.clone();
    let equipped: BTreeMap<String, i32>;
    let particle: Option<i32>;
    let mut cape_source: Option<String> = None;

    if own.offline {
        if let Some(snapshot) = offline_snapshot(account_id) {
            if let Some(active) = snapshot.active_skin.as_ref()
                && !active.url.trim().is_empty()
            {
                skin_source = Some(active.url.clone());
                slim = active.model.eq_ignore_ascii_case("slim");
            } else {
                skin_source = None;
            }
            equipped = snapshot
                .equipped
                .into_iter()
                .filter_map(|(slot, id)| {
                    let slot = slot.trim().to_ascii_lowercase();
                    is_known_slot(&slot).then_some((slot, id))
                })
                .collect();
            particle = snapshot.particle_color;
            cape_source = snapshot
                .active_cape_id
                .as_ref()
                .and_then(|id| {
                    snapshot
                        .capes
                        .iter()
                        .find(|cape| &cape.id == id)
                        .map(|cape| cape.url.clone())
                })
                .filter(|url| !url.trim().is_empty());
        } else {
            equipped = BTreeMap::new();
            particle = None;
            skin_source = None;
        }
    } else {
        equipped = plus_equipment();
        particle = if own.has_particle_hint {
            own.particle_hint
        } else {
            None
        };
        cape_source = own.cape_url.clone();
    }

    let cosmetics: Vec<SyncedCosmetic> = equipped
        .iter()
        .map(|(slot, id)| SyncedCosmetic {
            slot: slot.clone(),
            cosmetic_id: *id,
        })
        .collect();

    let mut profile = SyncedProfile {
        username: username.clone(),
        uuid: Some(account_id),
        offline_uuid: Some(zuchito_auth::offline_uuid(&username)),
        skin_base64_or_url: None,
        slim,
        skin_hash: None,
        cape_hash: None,
        cape_id_or_url: None,
        cosmetics,
        particle_color: particle,
        updated_at: now_ms(),
    };

    // Reuse the cached skin when the source hasn't changed and the asset is
    // still on disk; otherwise resolve (and cache) it now.
    let applied_source = skin_source.clone();
    let reusable = previous.and_then(|prev| {
        let hash = prev.skin_hash.as_deref().map(normalize_hash)??;
        let stored_source = prev.skin_base64_or_url.as_deref()?;
        (own.applied_skin_source.as_deref() == applied_source.as_deref()
            && asset_path(&hash).is_some_and(|path| path.is_file()))
            .then(|| (prev.skin_base64_or_url.clone().unwrap_or_default(), hash))
            .or_else(|| {
                let _ = stored_source;
                None
            })
    });
    if let Some((skin_value, hash)) = reusable {
        profile.skin_base64_or_url = Some(skin_value);
        profile.skin_hash = Some(hash);
    } else if let Some(source) = skin_source.as_deref() {
        match resolve_image_source(source, client).await {
            Ok((bytes, hash)) => {
                profile.skin_base64_or_url = Some(data_uri(&bytes));
                profile.skin_hash = Some(hash);
            }
            Err(_) => {
                if source.starts_with("http://") || source.starts_with("https://") {
                    // Keep the URL as a fallback; remote clients will cache it
                    // when they can reach the host.
                    profile.skin_base64_or_url = Some(source.to_string());
                }
            }
        }
    }

    if let Some(cape) = cape_source.as_deref() {
        let cape = cape.trim();
        if !cape.is_empty() {
            if cape.starts_with("http://")
                || cape.starts_with("https://")
                || cape.starts_with("data:")
                || cape.starts_with(zuchito_common::paths::LOCAL_IMAGE_SCHEME)
            {
                match resolve_image_source(cape, client).await {
                    Ok((bytes, hash)) => {
                        profile.cape_hash = Some(hash);
                        profile.cape_id_or_url = Some(data_uri(&bytes));
                    }
                    Err(_) => {
                        if cape.starts_with("http://") || cape.starts_with("https://") {
                            profile.cape_id_or_url = Some(cape.to_string());
                        }
                    }
                }
            } else {
                profile.cape_id_or_url = Some(cape.to_string());
            }
        }
    }

    normalize_profile(&mut profile);
    Some((profile, applied_source))
}

async fn upload_own(
    client: &reqwest::Client,
    base: &str,
    profile: &SyncedProfile,
    last_upload: &StdMutex<Option<(String, String, Instant)>>,
) {
    let key = normalize_lower(&profile.username);
    if key.is_empty() {
        return;
    }
    let hash = content_hash(profile);
    if let Ok(last) = last_upload.lock()
        && last
            .as_ref()
            .is_some_and(|(last_key, last_hash, _)| last_key == &key && last_hash == &hash)
    {
        return;
    }
    let endpoint = format!(
        "{}/v1/player/{}",
        base.trim_end_matches('/'),
        key
    );
    let body = match serde_json::to_vec(profile) {
        Ok(body) => body,
        Err(_) => return,
    };
    match client
        .put(&endpoint)
        .timeout(REQUEST_TIMEOUT)
        .header("Content-Type", "application/json")
        .header("Accept", "application/json")
        .body(body)
        .send()
        .await
    {
        Ok(response) if response.status().is_success() => {
            if let Ok(mut last) = last_upload.lock() {
                *last = Some((key, hash, Instant::now()));
            }
        }
        Ok(response) => {
            tracing::debug!(
                status = %response.status(),
                username = %profile.username,
                "[cosmetic-sync] sync service rejected an upload"
            );
        }
        Err(err) => {
            tracing::debug!(%err, "[cosmetic-sync] could not upload the local look");
        }
    }
}

// ---------------------------------------------------------------------------
// Mojang skin lookup (Microsoft accounts)
// ---------------------------------------------------------------------------

#[derive(Deserialize)]
struct MojangProfile {
    #[serde(default)]
    properties: Vec<MojangProperty>,
}

#[derive(Deserialize)]
struct MojangProperty {
    name: String,
    value: String,
}

#[derive(Deserialize)]
struct TexturePayload {
    textures: TextureMap,
}

#[derive(Deserialize)]
struct TextureMap {
    #[serde(rename = "SKIN")]
    skin: Option<TextureInfo>,
    #[serde(rename = "CAPE")]
    cape: Option<TextureInfo>,
}

#[derive(Deserialize)]
struct TextureInfo {
    url: String,
    #[serde(default)]
    metadata: Option<TextureMetadata>,
}

#[derive(Deserialize)]
struct TextureMetadata {
    #[serde(default)]
    model: Option<String>,
}

async fn fetch_mojang_skin(
    client: &reqwest::Client,
    account_id: Uuid,
) -> Option<(String, bool, Option<String>)> {
    let url = format!(
        "https://sessionserver.mojang.com/session/minecraft/profile/{account_id}"
    );
    let response = client
        .get(&url)
        .timeout(Duration::from_secs(5))
        .header("Accept", "application/json")
        .send()
        .await
        .ok()?;
    if !response.status().is_success() {
        return None;
    }
    let profile: MojangProfile = response.json().await.ok()?;
    let encoded = profile
        .properties
        .iter()
        .find(|property| property.name.eq_ignore_ascii_case("textures"))?
        .value
        .clone();
    let decoded = STANDARD.decode(encoded.trim()).ok()?;
    let payload: TexturePayload = serde_json::from_slice(&decoded).ok()?;
    let skin = payload.textures.skin?;
    let slim = skin
        .metadata
        .as_ref()
        .and_then(|metadata| metadata.model.as_deref())
        .is_some_and(|model| model.eq_ignore_ascii_case("slim"));
    let cape = payload
        .textures
        .cape
        .map(|cape| cape.url)
        .filter(|url| !url.trim().is_empty());
    Some((skin.url, slim, cape))
}

// ---------------------------------------------------------------------------
// Disk persistence helpers
// ---------------------------------------------------------------------------

fn load_state_from_disk() -> (BTreeMap<String, SyncedProfile>, Option<OwnState>) {
    let Some(dir) = cache_dir() else {
        return (BTreeMap::new(), None);
    };
    let profiles = std::fs::read(dir.join(PROFILES_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<CacheFile>(&bytes).ok())
        .map(|file| file.profiles)
        .unwrap_or_default();
    let own = std::fs::read(dir.join(OWN_FILE))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<OwnState>(&bytes).ok());
    (profiles, own)
}

fn save_own(own: &OwnState) {
    let Some(dir) = cache_dir() else { return };
    if let Ok(data) = serde_json::to_vec_pretty(own) {
        write_atomic(&dir.join(OWN_FILE), &data);
    }
}

fn write_atomic(path: &std::path::Path, data: &[u8]) {
    let Some(parent) = path.parent() else { return };
    if std::fs::create_dir_all(parent).is_err() {
        return;
    }
    let tmp = path.with_extension(format!(
        "{}.tmp",
        path.extension().and_then(|ext| ext.to_str()).unwrap_or("tmp")
    ));
    if std::fs::write(&tmp, data).is_ok() && std::fs::rename(&tmp, path).is_err() {
        let _ = std::fs::remove_file(&tmp);
        let _ = std::fs::write(path, data);
    }
}

/// Serialize the profile for tests / debugging.
#[must_use]
pub fn profile_to_json(profile: &SyncedProfile) -> Value {
    serde_json::to_value(profile).unwrap_or(Value::Null)
}

/// Local asset URL the in-game helper builds for a skin hash.
#[must_use]
pub fn asset_route(hash: &str) -> Option<String> {
    normalize_hash(hash).map(|hash| format!("{ASSET_PREFIX}{hash}.png"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_accepts_json_and_plain_urls() {
        assert_eq!(
            parse_config(r#"{ "url": "https://sync.example.workers.dev/" }"#),
            Some("https://sync.example.workers.dev".to_string())
        );
        assert_eq!(
            parse_config(r#"{ "serviceUrl": "https://sync.example.workers.dev" }"#),
            Some("https://sync.example.workers.dev".to_string())
        );
        assert_eq!(
            parse_config("https://sync.example.workers.dev/\n"),
            Some("https://sync.example.workers.dev".to_string())
        );
        assert_eq!(parse_config("  "), None);
        assert_eq!(parse_config("ftp://bad"), None);
        assert_eq!(parse_config("not a url"), None);
    }

    #[test]
    fn profile_json_uses_the_shared_shape() {
        let profile = SyncedProfile {
            username: "Zuchito".into(),
            uuid: Uuid::parse_str("39f3a489-5400-328c-bfc0-87ae0861e799").ok(),
            offline_uuid: Some(Uuid::from_u128(7)),
            skin_base64_or_url: Some("data:image/png;base64,AAAA".into()),
            slim: true,
            skin_hash: Some("a".repeat(40)),
            cape_hash: Some("b".repeat(40)),
            cape_id_or_url: Some("123".into()),
            cosmetics: vec![SyncedCosmetic {
                slot: "Cape".into(),
                cosmetic_id: 42,
            }],
            particle_color: Some(0xff0000),
            updated_at: 99,
        };
        let value = profile_to_json(&profile);
        assert_eq!(value["skinBase64OrUrl"], "data:image/png;base64,AAAA");
        assert_eq!(value["capeIdOrUrl"], "123");
        assert_eq!(value["particleColor"], 0xff0000);
        assert_eq!(value["updatedAt"], 99);
        assert_eq!(value["offlineUuid"], Uuid::from_u128(7).to_string());
        assert_eq!(value["cosmetics"][0]["cosmetic_id"], 42);
    }

    #[test]
    fn profile_normalization_keeps_known_slots_and_aliases() {
        let mut profile: SyncedProfile = serde_json::from_value(serde_json::json!({
            "username": "  Zuchito ",
            "skinBase64OrUrl": null,
            "cosmetics": [
                { "slot": "CAPE", "cosmeticId": 12 },
                { "slot": "not_a_slot", "id": 3 },
                { "slot": "pet", "id": 4 }
            ],
            "particleColor": 123,
            "updatedAt": 5
        }))
        .unwrap();
        normalize_profile(&mut profile);
        assert_eq!(profile.username, "Zuchito");
        assert_eq!(profile.offline_uuid, Some(zuchito_auth::offline_uuid("Zuchito")));
        assert_eq!(profile.cosmetics.len(), 2);
        assert_eq!(profile.cosmetics[0].slot, "cape");
        assert_eq!(profile.cosmetics[0].cosmetic_id, 12);
        assert_eq!(profile.cosmetics[1].slot, "pet");
    }

    #[test]
    fn hashes_must_be_lowercase_hex_and_asset_routes_are_stable() {
        assert!(valid_hash(&"a".repeat(40)));
        assert!(!valid_hash(&"A".repeat(40)));
        assert!(!valid_hash("short"));
        assert_eq!(
            asset_route(&"b".repeat(40)),
            Some(format!("/cosmetic-sync/asset/{}.png", "b".repeat(40)))
        );
        assert_eq!(asset_route("nope"), None);
    }

    #[test]
    fn data_uris_decode_and_require_png() {
        let png = b"\x89PNG\r\n\x1a\nrest";
        let uri = data_uri(png);
        assert_eq!(decode_data_uri(&uri).unwrap(), png);
        assert!(is_png(png));
        assert!(!is_png(b"not png"));
    }

    #[test]
    fn content_equality_ignores_updated_at() {
        let a = SyncedProfile {
            username: "A".into(),
            updated_at: 1,
            ..Default::default()
        };
        let b = SyncedProfile {
            username: "A".into(),
            updated_at: 2,
            ..Default::default()
        };
        assert!(profile_content_eq(&a, &b));
        assert_eq!(content_hash(&a), content_hash(&b));
    }
}
