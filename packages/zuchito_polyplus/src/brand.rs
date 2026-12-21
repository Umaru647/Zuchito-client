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
const BRAND_REVISION: &str = "7";

const LOBBY_CHROME_CLASS: &str = "org/polyfrost/polyplus/client/gui/lobbyshell/LobbyChromeKt.class";
const MAIN_MENU_SCREEN_CLASS: &str =
    "org/polyfrost/polyplus/client/gui/PolyPlusMainMenuScreenKt.class";
const POLYPLUS_DISCORD_URL: &str = "https://polyfrost.org/discord";
const ZUCHITO_DISCORD_URL: &str = "https://discord.gg/eqvGAnxyME";
const MAIN_MENU_LOGO_SVG: &str = "assets/polyplus/mainmenu/logo.svg";
const MAIN_MENU_LOGO_PNG: &str = "assets/polyplus/mainmenu/logo.png";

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
    let targeted_class = name == LOBBY_CHROME_CLASS || name == MAIN_MENU_SCREEN_CLASS;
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
                if !contains_exact(bytes, b"OneConfig") {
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
    if class_name != MAIN_MENU_SCREEN_CLASS {
        return Ok(patched);
    }
    let mut out = match &patched {
        Some(patched) => patched.clone(),
        None => bytes.to_vec(),
    };
    if strip_main_logo_shadow(class_name, &mut out)? {
        Ok(Some(out))
    } else {
        Ok(patched)
    }
}

fn patch_oneconfig_class(class_name: &str, bytes: &[u8]) -> Result<Option<Vec<u8>>, BrandError> {
    patch_class_with(
        class_name,
        bytes,
        transform_oneconfig_annotation_value,
        transform_oneconfig_string_literal,
    )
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
    if class_name == MAIN_MENU_SCREEN_CLASS && text == MAIN_MENU_LOGO_SVG {
        // Main menu logo uses a full-colour raster PNG (untinted, clipped to a
        // slightly rounded app-icon shape) beside the ZUCHITO CLIENT title.
        return Some(MAIN_MENU_LOGO_PNG.to_owned());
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
        let other = "org/polyfrost/polyplus/client/gui/PolyPlusOnboardingScreenKt.class";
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
