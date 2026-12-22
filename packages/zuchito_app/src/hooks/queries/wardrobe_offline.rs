//! Local wardrobe state for offline accounts. Everything the Poly+ and Mojang
//! wardrobe backends would store for a Microsoft account lives here instead:
//! saved skins, local capes, outfits, colors and the equipped cosmetics, kept
//! in a JSON file per account under the app config folder. Skin and cape PNGs
//! are copied into the local image folder and referenced as `local:<sha1>.png`
//! so they keep working across restarts without any network request.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use uuid::Uuid;
use zuchito_common::paths;
use zuchito_mc::{MojangCape, MojangFullPlayerProfile, MojangSkin, SkinVariant};
use zuchito_polyplus::api::{
    self, BodySlot, CosmeticGroup, CosmeticType, EmoteInfo, OutfitInfo, OutfitList,
    PlayerCosmetics, SkinInfo, SkinList, SkinModel,
};
use zuchito_polyplus::colors::SavedColors;

use super::wardrobe::{ColorEdit, edited_palette};
use crate::assets::AppAssets;
use crate::i18n::{t, tf};

pub const BUILTIN_CAPE_ID: &str = "zuchito";
const BUILTIN_CAPE_ASSET: &str = "capes/zuchito.png";
const BUILTIN_CAPE_ALIAS: &str = "Zuchito Cape";
pub const SKIN_LIMIT: u64 = 100;
pub const OUTFIT_LIMIT: u64 = 50;

fn classic_model() -> SkinModel {
    SkinModel::Classic
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActiveSkin {
    pub url: String,
    #[serde(default = "classic_model")]
    pub model: SkinModel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LocalCape {
    pub id: String,
    pub alias: String,
    pub url: String,
    pub hash: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct OfflineWardrobe {
    pub active_skin: Option<ActiveSkin>,
    pub skins: Vec<SkinInfo>,
    pub capes: Vec<LocalCape>,
    pub active_cape_id: Option<String>,
    pub outfits: Vec<OutfitInfo>,
    pub active_outfit_id: Option<i32>,
    pub equipped: HashMap<BodySlot, i32>,
    pub particle_color: Option<i32>,
    pub colors: SavedColors,
    /// Cosmetics claimed for free from the store. Kept for both offline and
    /// Microsoft accounts so free claims survive restarts and work offline.
    #[serde(default)]
    pub owned_groups: Vec<CosmeticGroup>,
    #[serde(default)]
    pub owned_emotes: Vec<EmoteInfo>,
    pub next_skin_id: i32,
    pub next_cape_id: i32,
    pub next_outfit_id: i32,
}

impl Default for OfflineWardrobe {
    fn default() -> Self {
        Self {
            active_skin: None,
            skins: Vec::new(),
            capes: Vec::new(),
            active_cape_id: None,
            outfits: Vec::new(),
            active_outfit_id: None,
            equipped: HashMap::new(),
            particle_color: None,
            colors: SavedColors::default(),
            owned_groups: Vec::new(),
            owned_emotes: Vec::new(),
            next_skin_id: 1,
            next_cape_id: 1,
            next_outfit_id: 1,
        }
    }
}

impl OfflineWardrobe {
    fn normalize(&mut self) {
        // Claimed cosmetics save asset URLs built from the loopback proxy port
        // of the run they were claimed in; rebuild them for the current one.
        for group in &mut self.owned_groups {
            for variant in &mut group.variants {
                if let Some(url) = &mut variant.url {
                    *url = api::canonical_asset_url(url);
                }
                if let Some(url) = &mut variant.cover_url {
                    *url = api::canonical_asset_url(url);
                }
            }
        }
        for emote in &mut self.owned_emotes {
            if let Some(url) = &mut emote.url {
                *url = api::canonical_asset_url(url);
            }
        }
        self.next_skin_id = self
            .next_skin_id
            .max(self.skins.iter().map(|skin| skin.id).max().unwrap_or(0) + 1)
            .max(1);
        self.next_outfit_id = self
            .next_outfit_id
            .max(self.outfits.iter().map(|outfit| outfit.id).max().unwrap_or(0) + 1)
            .max(1);
        self.next_cape_id = self.next_cape_id.max(1);
        if self
            .active_cape_id
            .as_deref()
            .is_some_and(|id| id != BUILTIN_CAPE_ID && !self.capes.iter().any(|cape| cape.id == id))
        {
            self.active_cape_id = None;
        }
        if self
            .active_outfit_id
            .is_some_and(|id| !self.outfits.iter().any(|outfit| outfit.id == id))
        {
            self.active_outfit_id = None;
        }
    }
}

fn state_file(account: Uuid) -> Result<PathBuf, String> {
    let dir = paths::config_dir().map_err(|err| err.to_string())?;
    Ok(dir.join("wardrobe").join(format!("{account}.json")))
}

fn local_dir() -> Result<PathBuf, String> {
    paths::local_icons_dir().map_err(|err| err.to_string())
}

/// Ensures the bundled Zuchito cape exists on disk and in the cape list
fn ensure_builtin(state: &mut OfflineWardrobe, dir: &Path) {
    let Some(bytes) = AppAssets::get_bytes(BUILTIN_CAPE_ASSET) else {
        return;
    };
    let Ok((hash, url)) = store_png(dir, &bytes) else {
        return;
    };
    if let Some(existing) = state
        .capes
        .iter_mut()
        .find(|cape| cape.id == BUILTIN_CAPE_ID)
    {
        existing.hash = hash;
        existing.url = url;
        existing.alias = BUILTIN_CAPE_ALIAS.to_string();
    } else {
        state.capes.insert(
            0,
            LocalCape {
                id: BUILTIN_CAPE_ID.to_string(),
                alias: BUILTIN_CAPE_ALIAS.to_string(),
                url,
                hash,
            },
        );
    }
}

pub fn load(account: Uuid) -> Result<OfflineWardrobe, String> {
    let mut state = load_from(&state_file(account)?)?;
    if let Ok(dir) = local_dir() {
        ensure_builtin(&mut state, &dir);
    }
    state.normalize();
    Ok(state)
}

pub fn load_from(path: &Path) -> Result<OfflineWardrobe, String> {
    let raw = match std::fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(OfflineWardrobe::default());
        }
        Err(err) => return Err(err.to_string()),
    };
    let mut state: OfflineWardrobe = match serde_json::from_str(&raw) {
        Ok(state) => state,
        Err(err) => {
            tracing::warn!(
                "[wardrobe] ignoring unreadable offline wardrobe {}: {err}",
                path.display()
            );
            OfflineWardrobe::default()
        }
    };
    state.normalize();
    Ok(state)
}

pub fn save(account: Uuid, state: &OfflineWardrobe) -> Result<(), String> {
    save_to(&state_file(account)?, state)
}

pub fn save_to(path: &Path, state: &OfflineWardrobe) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|err| err.to_string())?;
    }
    let json = serde_json::to_string_pretty(state).map_err(|err| err.to_string())?;
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, json).map_err(|err| err.to_string())?;
    std::fs::rename(&tmp, path).map_err(|err| err.to_string())?;
    Ok(())
}

/// Width and height from the PNG header; `None` when the bytes aren't a PNG
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if !bytes.starts_with(b"\x89PNG") {
        return None;
    }
    image::ImageReader::new(std::io::Cursor::new(bytes))
        .with_guessed_format()
        .ok()?
        .into_dimensions()
        .ok()
}

fn store_png(dir: &Path, bytes: &[u8]) -> Result<(String, String), String> {
    let hash = polyio::sha1_bytes(bytes).to_ascii_lowercase();
    std::fs::create_dir_all(dir).map_err(|err| err.to_string())?;
    let path = dir.join(format!("{hash}.png"));
    if !path.is_file() {
        std::fs::write(&path, bytes).map_err(|err| err.to_string())?;
    }
    let url = format!("{}{}.png", paths::LOCAL_IMAGE_SCHEME, hash);
    Ok((hash, url))
}

fn clean_name(name: Option<&str>, fallback: &str) -> String {
    let trimmed = name.map(str::trim).filter(|name| !name.is_empty());
    let chosen = trimmed.unwrap_or_else(|| fallback.trim());
    let chosen: String = chosen.chars().take(64).collect();
    if chosen.trim().is_empty() {
        "Skin".to_string()
    } else {
        chosen
    }
}

fn valid_skin_size(width: u32, height: u32) -> bool {
    width >= 64
        && height >= 32
        && width % 64 == 0
        && height % 32 == 0
        && (width == height || width == height * 2)
}

fn valid_cape_size(width: u32, height: u32) -> bool {
    width >= 64 && height >= 32 && width == height * 2
}

/// Stores a PNG as a library skin and optionally puts it on
pub fn add_skin_png(
    state: &mut OfflineWardrobe,
    dir: &Path,
    bytes: &[u8],
    model: SkinModel,
    name: Option<&str>,
    fallback: &str,
    wear: bool,
) -> Result<SkinInfo, String> {
    let Some((width, height)) = png_dimensions(bytes) else {
        return Err(t("zuchito.wardrobe.skin.not_png").into());
    };
    if !valid_skin_size(width, height) {
        return Err(t("zuchito.wardrobe.skin.bad_size").into());
    }
    let (hash, url) = store_png(dir, bytes)?;
    let id = state.next_skin_id;
    state.next_skin_id = id.saturating_add(1);
    let info = SkinInfo {
        id,
        name: clean_name(name, fallback),
        model,
        url: url.clone(),
        hash,
        favorite: false,
        created_at: String::new(),
    };
    state.skins.push(info.clone());
    if wear {
        state.active_skin = Some(ActiveSkin { url, model });
        sync_outfit_skin(state, Some(id));
    }
    Ok(info)
}

/// Stores a 2:1 PNG as a local cape
pub fn add_cape_png(
    state: &mut OfflineWardrobe,
    dir: &Path,
    bytes: &[u8],
    alias: &str,
) -> Result<LocalCape, String> {
    let Some((width, height)) = png_dimensions(bytes) else {
        return Err(t("zuchito.wardrobe.capes.not_png").into());
    };
    if !valid_cape_size(width, height) {
        return Err(t("zuchito.wardrobe.capes.bad_size").into());
    }
    let (hash, url) = store_png(dir, bytes)?;
    if let Some(existing) = state.capes.iter().find(|cape| cape.hash == hash) {
        return Ok(existing.clone());
    }
    let id = loop {
        let id = format!("local-cape-{}", state.next_cape_id);
        state.next_cape_id = state.next_cape_id.saturating_add(1).max(1);
        if !state.capes.iter().any(|cape| cape.id == id) {
            break id;
        }
    };
    let alias = clean_name(Some(alias), "Cape");
    let cape = LocalCape {
        id,
        alias,
        url,
        hash,
    };
    state.capes.push(cape.clone());
    Ok(cape)
}

pub fn profile(
    state: &OfflineWardrobe,
    account: Uuid,
    username: &str,
) -> MojangFullPlayerProfile {
    let skins = state
        .active_skin
        .iter()
        .map(|active| MojangSkin {
            id: "local".to_string(),
            state: "ACTIVE".to_string(),
            url: active.url.clone(),
            variant: match active.model {
                SkinModel::Slim => SkinVariant::Slim,
                SkinModel::Classic => SkinVariant::Classic,
            },
        })
        .collect();
    let capes = state
        .capes
        .iter()
        .map(|cape| MojangCape {
            id: cape.id.clone(),
            state: if state.active_cape_id.as_deref() == Some(cape.id.as_str()) {
                "ACTIVE".to_string()
            } else {
                "INACTIVE".to_string()
            },
            url: cape.url.clone(),
            alias: if cape.id == BUILTIN_CAPE_ID {
                t("zuchito.wardrobe.capes.builtin").to_string()
            } else {
                cape.alias.clone()
            },
        })
        .collect();
    MojangFullPlayerProfile {
        id: account.to_string(),
        username: username.to_string(),
        skins,
        capes,
    }
}

pub fn skin_list(state: &OfflineWardrobe) -> SkinList {
    SkinList {
        skins: state.skins.clone(),
        limit: SKIN_LIMIT,
    }
}

pub fn outfit_list(state: &OfflineWardrobe) -> OutfitList {
    OutfitList {
        outfits: state.outfits.clone(),
        active_outfit_id: state.active_outfit_id,
        limit: OUTFIT_LIMIT,
    }
}

pub fn cosmetics(state: &OfflineWardrobe) -> PlayerCosmetics {
    PlayerCosmetics {
        cosmetics: state.owned_groups.clone(),
        emotes: state.owned_emotes.clone(),
        equipped: state.equipped.clone(),
        particle_color: state.particle_color,
        expiring: HashMap::new(),
    }
}

/// Adds everything stored locally as owned to a server-provided player
/// profile, so items claimed for free are available for Microsoft accounts too.
pub fn merge_owned(player: &mut PlayerCosmetics, state: &OfflineWardrobe) {
    for group in &state.owned_groups {
        let exists = player
            .cosmetics
            .iter()
            .any(|owned| owned.key() == group.key() && owned.kind == group.kind);
        if exists {
            if let Some(owned) = player
                .cosmetics
                .iter_mut()
                .find(|owned| owned.key() == group.key() && owned.kind == group.kind)
            {
                for variant in &group.variants {
                    if !owned.variants.iter().any(|entry| entry.id == variant.id) {
                        owned.variants.push(variant.clone());
                    }
                }
            }
        } else {
            player.cosmetics.push(group.clone());
        }
    }
    for emote in &state.owned_emotes {
        if !player.emotes.iter().any(|owned| owned.id == emote.id) {
            player.emotes.push(emote.clone());
        }
    }
}

/// Claims a store cosmetic locally for free. Emotes are stored separately;
/// everything else keeps the group metadata needed to preview and equip it.
pub fn claim_group(account: Uuid, group: &CosmeticGroup) -> Result<String, String> {
    let mut state = load(account)?;
    let name = if group.kind == CosmeticType::Emote {
        let first_name = group
            .variants
            .first()
            .map_or(group.name.clone(), |variant| variant.name.clone());
        for variant in &group.variants {
            let emote = EmoteInfo {
                id: variant.id,
                name: if variant.name.trim().is_empty() {
                    group.name.clone()
                } else {
                    variant.name.clone()
                },
                url: variant.url.clone(),
            };
            if let Some(existing) = state
                .owned_emotes
                .iter_mut()
                .find(|owned| owned.id == emote.id)
            {
                *existing = emote;
            } else {
                state.owned_emotes.push(emote);
            }
        }
        first_name
    } else {
        if let Some(existing) = state
            .owned_groups
            .iter_mut()
            .find(|owned| owned.key() == group.key() && owned.kind == group.kind)
        {
            for variant in &group.variants {
                if !existing.variants.iter().any(|entry| entry.id == variant.id) {
                    existing.variants.push(variant.clone());
                }
            }
        } else {
            state.owned_groups.push(group.clone());
        }
        group.name.clone()
    };
    save(account, &state).map_err(|err| tf("zuchito.wardrobe.offline.save_failed", &[&err]))?;
    Ok(tf("zuchito.wardrobe.claim.done", &[&name]))
}

fn sync_outfit_skin(state: &mut OfflineWardrobe, skin_id: Option<i32>) {
    let Some(active) = state.active_outfit_id else {
        return;
    };
    if let Some(outfit) = state.outfits.iter_mut().find(|outfit| outfit.id == active) {
        outfit.skin_id = skin_id;
        outfit.blank = false;
    }
}

fn sync_outfit_cape(state: &mut OfflineWardrobe) {
    let Some(active) = state.active_outfit_id else {
        return;
    };
    let cape = state.active_cape_id.clone();
    if let Some(outfit) = state.outfits.iter_mut().find(|outfit| outfit.id == active) {
        outfit.mojang_cape_id = cape;
    }
}

fn sync_outfit_equipped(state: &mut OfflineWardrobe) {
    let Some(active) = state.active_outfit_id else {
        return;
    };
    let equipped = state.equipped.clone();
    if let Some(outfit) = state.outfits.iter_mut().find(|outfit| outfit.id == active) {
        outfit.equipped = equipped;
    }
}

pub fn equip(state: &mut OfflineWardrobe, changes: &[(BodySlot, Option<i32>)]) {
    for (slot, id) in changes {
        match id {
            Some(id) => {
                state.equipped.insert(*slot, *id);
            }
            None => {
                state.equipped.remove(slot);
            }
        }
    }
    sync_outfit_equipped(state);
}

pub fn set_cape(state: &mut OfflineWardrobe, cape: Option<&str>) -> Result<(), String> {
    match cape {
        Some(id) => {
            if !state.capes.iter().any(|cape| cape.id == id) {
                return Err(t("zuchito.wardrobe.plus.not_found").into());
            }
            state.active_cape_id = Some(id.to_string());
        }
        None => state.active_cape_id = None,
    }
    sync_outfit_cape(state);
    Ok(())
}

pub fn wear_skin(state: &mut OfflineWardrobe, url: &str, slim: bool) -> Result<(), String> {
    let hash = api::texture_hash(url)
        .ok_or_else(|| t("zuchito.wardrobe.skin.read_failed").to_string())?;
    let model = if slim {
        SkinModel::Slim
    } else {
        SkinModel::Classic
    };
    let matched = match state
        .skins
        .iter()
        .position(|skin| skin.hash == hash && skin.model == model)
    {
        Some(index) => Some(state.skins[index].id),
        None => state
            .skins
            .iter_mut()
            .find(|skin| skin.hash == hash)
            .map(|skin| {
                skin.model = model;
                skin.id
            }),
    };
    state.active_skin = Some(ActiveSkin {
        url: url.to_string(),
        model,
    });
    sync_outfit_skin(state, matched);
    Ok(())
}

fn find_skin_mut(state: &mut OfflineWardrobe, id: i32) -> Result<&mut SkinInfo, String> {
    state
        .skins
        .iter_mut()
        .find(|skin| skin.id == id)
        .ok_or_else(|| t("zuchito.wardrobe.plus.not_found").to_string())
}

pub fn rename_skin(state: &mut OfflineWardrobe, id: i32, name: &str) -> Result<String, String> {
    let skin = find_skin_mut(state, id)?;
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        skin.name = trimmed.chars().take(64).collect();
    }
    Ok(skin.name.clone())
}

pub fn favorite_skin(state: &mut OfflineWardrobe, id: i32, favorite: bool) -> Result<(), String> {
    find_skin_mut(state, id)?.favorite = favorite;
    Ok(())
}

/// Changes the arm model of a saved skin; returns whether the worn skin changed
pub fn skin_arms(state: &mut OfflineWardrobe, id: i32, slim: bool) -> Result<bool, String> {
    let model = if slim {
        SkinModel::Slim
    } else {
        SkinModel::Classic
    };
    let url = {
        let skin = find_skin_mut(state, id)?;
        skin.model = model;
        skin.url.clone()
    };
    let worn = state
        .active_skin
        .as_ref()
        .is_some_and(|active| active.url == url);
    if worn && let Some(active) = state.active_skin.as_mut() {
        active.model = model;
    }
    Ok(worn)
}

pub fn delete_skin(state: &mut OfflineWardrobe, id: i32) -> Result<(), String> {
    let before = state.skins.len();
    state.skins.retain(|skin| skin.id != id);
    if state.skins.len() == before {
        return Err(t("zuchito.wardrobe.plus.not_found").into());
    }
    for outfit in &mut state.outfits {
        if outfit.skin_id == Some(id) {
            outfit.skin_id = None;
        }
    }
    Ok(())
}

pub fn create_outfit(state: &mut OfflineWardrobe, default_name: &str) -> OutfitInfo {
    let id = loop {
        let id = state.next_outfit_id;
        state.next_outfit_id = id.saturating_add(1).max(1);
        if !state.outfits.iter().any(|outfit| outfit.id == id) {
            break id;
        }
    };
    let skin_id = state.active_skin.as_ref().and_then(|active| {
        state
            .skins
            .iter()
            .find(|skin| skin.url == active.url && skin.model == active.model)
            .map(|skin| skin.id)
    });
    let outfit = OutfitInfo {
        id,
        name: default_name.to_string(),
        favorite: false,
        skin_id,
        mojang_cape_id: state.active_cape_id.clone(),
        particle_color: state.particle_color,
        blank: false,
        equipped: state.equipped.clone(),
        created_at: String::new(),
        updated_at: String::new(),
    };
    state.outfits.push(outfit.clone());
    state.active_outfit_id = Some(id);
    outfit
}

pub fn apply_outfit(state: &mut OfflineWardrobe, id: i32) -> Result<(), String> {
    let outfit = state
        .outfits
        .iter()
        .find(|outfit| outfit.id == id)
        .cloned()
        .ok_or_else(|| t("zuchito.wardrobe.plus.not_found").to_string())?;
    state.active_outfit_id = Some(id);
    if let Some(skin_id) = outfit.skin_id
        && let Some(skin) = state
            .skins
            .iter()
            .find(|skin| skin.id == skin_id)
            .cloned()
    {
        state.active_skin = Some(ActiveSkin {
            url: skin.url,
            model: skin.model,
        });
    }
    state.active_cape_id = outfit
        .mojang_cape_id
        .filter(|cape_id| state.capes.iter().any(|cape| &cape.id == cape_id));
    state.equipped = outfit.equipped;
    state.particle_color = outfit.particle_color;
    Ok(())
}

fn find_outfit_mut(state: &mut OfflineWardrobe, id: i32) -> Result<&mut OutfitInfo, String> {
    state
        .outfits
        .iter_mut()
        .find(|outfit| outfit.id == id)
        .ok_or_else(|| t("zuchito.wardrobe.plus.not_found").to_string())
}

pub fn rename_outfit(state: &mut OfflineWardrobe, id: i32, name: &str) -> Result<String, String> {
    let outfit = find_outfit_mut(state, id)?;
    let trimmed = name.trim();
    if !trimmed.is_empty() {
        outfit.name = trimmed.chars().take(64).collect();
    }
    Ok(outfit.name.clone())
}

pub fn favorite_outfit(
    state: &mut OfflineWardrobe,
    id: i32,
    favorite: bool,
) -> Result<(), String> {
    find_outfit_mut(state, id)?.favorite = favorite;
    Ok(())
}

pub fn delete_outfit(state: &mut OfflineWardrobe, id: i32) -> Result<(), String> {
    let before = state.outfits.len();
    state.outfits.retain(|outfit| outfit.id != id);
    if state.outfits.len() == before {
        return Err(t("zuchito.wardrobe.plus.not_found").into());
    }
    if state.active_outfit_id == Some(id) {
        state.active_outfit_id = None;
    }
    Ok(())
}

pub fn particle_color(state: &mut OfflineWardrobe, color: Option<i32>) -> Result<(), String> {
    state.particle_color = color;
    if let Some(id) = state.active_outfit_id
        && let Some(outfit) = state.outfits.iter_mut().find(|outfit| outfit.id == id)
    {
        outfit.particle_color = color;
    }
    Ok(())
}

pub fn edit_colors(
    state: &mut OfflineWardrobe,
    cosmetics: &[(i32, Vec<String>)],
    aura: bool,
    edit: &ColorEdit,
) -> Result<(), String> {
    let saved = state.colors.clone();
    let equipped_aura = state.equipped.get(&BodySlot::Aura).copied();
    let current_particle = state.particle_color;
    for (id, slots) in cosmetics {
        // One hand of a pair may lack the slot
        if matches!(edit, ColorEdit::Slot(slot, _) if !slots.contains(slot)) {
            continue;
        }
        let particle = (aura && equipped_aura == Some(*id)).then_some(current_particle);
        let (palette, active) = edited_palette(&saved, *id, slots, particle, edit);
        if palette.is_empty() {
            state.colors.palettes.remove(id);
        } else {
            state.colors.palettes.insert(*id, palette);
        }
        if active {
            state.colors.active.insert(*id);
        } else {
            state.colors.active.remove(id);
        }
    }
    Ok(())
}

/// Default name for a new skin or cape picked from a file
pub fn file_stem(path: &Path) -> Option<String> {
    path.file_stem()
        .map(|stem| stem.to_string_lossy().chars().take(64).collect::<String>())
        .map(|stem| stem.trim().to_string())
        .filter(|stem| !stem.is_empty())
}

/// Default name for a skin downloaded from a URL
pub fn url_stem(url: &str) -> Option<String> {
    let path = url.split(['?', '#']).next().unwrap_or(url);
    let name = path.rsplit('/').next()?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    let stem: String = stem.trim().chars().take(64).collect();
    (!stem.is_empty()).then_some(stem)
}

pub fn skin_default_name(next_id: i32) -> String {
    tf("zuchito.wardrobe.skin.default_name", &[&next_id])
}

pub fn cape_default_name(next_id: i32) -> String {
    tf("zuchito.wardrobe.capes.default_name", &[&next_id])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir() -> PathBuf {
        let dir = std::env::temp_dir().join(format!("zuchito-wardrobe-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn tiny_png(width: u32, height: u32) -> Vec<u8> {
        let image = image::RgbaImage::from_pixel(width, height, image::Rgba([20, 40, 200, 255]));
        let mut out = std::io::Cursor::new(Vec::new());
        image::DynamicImage::ImageRgba8(image)
            .write_to(&mut out, image::ImageFormat::Png)
            .unwrap();
        out.into_inner()
    }

    #[test]
    fn skin_png_is_saved_and_worn_locally() {
        let dir = temp_dir();
        let mut state = OfflineWardrobe::default();
        let steve = AppAssets::get_bytes("steve.png").unwrap().to_vec();
        let info = add_skin_png(
            &mut state,
            &dir,
            &steve,
            SkinModel::Classic,
            None,
            "First",
            true,
        )
        .unwrap();
        let hash = polyio::sha1_bytes(&steve).to_ascii_lowercase();
        assert_eq!(info.hash, hash);
        assert_eq!(info.url, format!("local:{hash}.png"));
        assert_eq!(info.name, "First");
        assert_eq!(state.skins.len(), 1);
        assert_eq!(state.active_skin.as_ref().unwrap().url, info.url);
        assert!(dir.join(format!("{hash}.png")).is_file());
        let profile = profile(&state, Uuid::nil(), "ZuchiTo");
        assert_eq!(profile.skins.len(), 1);
        assert_eq!(profile.skins[0].state, "ACTIVE");
        assert_eq!(profile.skins[0].url, info.url);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn adding_username_skin_does_not_wear_it() {
        let dir = temp_dir();
        let mut state = OfflineWardrobe::default();
        let alex = AppAssets::get_bytes("alex.png").unwrap().to_vec();
        let info = add_skin_png(
            &mut state,
            &dir,
            &alex,
            SkinModel::Slim,
            Some("Alex"),
            "fallback",
            false,
        )
        .unwrap();
        assert!(state.skins.iter().any(|skin| skin.id == info.id));
        assert!(state.active_skin.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn bad_images_are_rejected() {
        let dir = temp_dir();
        let mut state = OfflineWardrobe::default();
        let err = add_skin_png(
            &mut state,
            &dir,
            b"not a png",
            SkinModel::Classic,
            None,
            "x",
            true,
        )
        .unwrap_err();
        assert_eq!(err, t("zuchito.wardrobe.skin.not_png"));
        let small = tiny_png(10, 10);
        let err = add_skin_png(
            &mut state,
            &dir,
            &small,
            SkinModel::Classic,
            None,
            "x",
            true,
        )
        .unwrap_err();
        assert_eq!(err, t("zuchito.wardrobe.skin.bad_size"));
        let steve = AppAssets::get_bytes("steve.png").unwrap().to_vec();
        let err = add_cape_png(&mut state, &dir, &steve, "Cape").unwrap_err();
        assert_eq!(err, t("zuchito.wardrobe.capes.bad_size"));
        assert!(state.skins.is_empty() && state.capes.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn capes_outfits_and_persistence_round_trip() {
        let dir = temp_dir();
        let mut state = OfflineWardrobe::default();
        let steve = AppAssets::get_bytes("steve.png").unwrap().to_vec();
        let first = add_skin_png(
            &mut state,
            &dir,
            &steve,
            SkinModel::Classic,
            Some("One"),
            "One",
            true,
        )
        .unwrap();
        let cape_png = AppAssets::get_bytes("capes/zuchito.png").unwrap().to_vec();
        let cape = add_cape_png(&mut state, &dir, &cape_png, "Zuchito").unwrap();
        assert_eq!(state.capes.len(), 1);
        // Adding the same cape twice reuses the entry
        let again = add_cape_png(&mut state, &dir, &cape_png, "Zuchito").unwrap();
        assert_eq!(again.id, cape.id);
        assert_eq!(state.capes.len(), 1);

        set_cape(&mut state, Some(&cape.id)).unwrap();
        equip(&mut state, &[(BodySlot::Cape, Some(7))]);
        let outfit = create_outfit(&mut state, "Outfit 1");
        assert_eq!(outfit.skin_id, Some(first.id));
        assert_eq!(outfit.mojang_cape_id.as_deref(), Some(cape.id.as_str()));
        assert_eq!(outfit.equipped.get(&BodySlot::Cape), Some(&7));
        assert_eq!(state.active_outfit_id, Some(outfit.id));

        // Changing the look updates the active outfit
        set_cape(&mut state, None).unwrap();
        assert!(state.active_cape_id.is_none());
        assert!(state.outfits[0].mojang_cape_id.is_none());
        // A second outfit saved without a cape, then applying them back and forth
        let second = create_outfit(&mut state, "Outfit 2");
        assert_eq!(state.active_outfit_id, Some(second.id));
        assert!(second.mojang_cape_id.is_none());
        set_cape(&mut state, Some(&cape.id)).unwrap();
        assert_eq!(state.outfits[1].mojang_cape_id.as_deref(), Some(cape.id.as_str()));
        apply_outfit(&mut state, outfit.id).unwrap();
        assert_eq!(state.active_outfit_id, Some(outfit.id));
        assert!(state.active_cape_id.is_none());
        apply_outfit(&mut state, second.id).unwrap();
        assert_eq!(state.active_cape_id.as_deref(), Some(cape.id.as_str()));
        assert_eq!(state.active_skin.as_ref().unwrap().url, first.url);

        let profile = profile(&state, Uuid::nil(), "ZuchiTo");
        assert_eq!(profile.capes.len(), 1);
        assert_eq!(profile.capes[0].state, "ACTIVE");
        assert_eq!(profile.capes[0].url, cape.url);

        particle_color(&mut state, Some(0x00ff_00ff)).unwrap();
        assert_eq!(state.particle_color, Some(0x00ff_00ff));
        assert_eq!(state.outfits[1].particle_color, Some(0x00ff_00ff));

        let path = dir.join("wardrobe.json");
        save_to(&path, &state).unwrap();
        let loaded = load_from(&path).unwrap();
        assert_eq!(loaded, state);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn skin_library_edits_and_colors() {
        let dir = temp_dir();
        let mut state = OfflineWardrobe::default();
        let steve = AppAssets::get_bytes("steve.png").unwrap().to_vec();
        let info = add_skin_png(
            &mut state,
            &dir,
            &steve,
            SkinModel::Classic,
            Some("Mine"),
            "Mine",
            true,
        )
        .unwrap();
        assert_eq!(rename_skin(&mut state, info.id, "Renamed").unwrap(), "Renamed");
        favorite_skin(&mut state, info.id, true).unwrap();
        assert!(state.skins[0].favorite);
        assert!(skin_arms(&mut state, info.id, true).unwrap());
        assert_eq!(state.skins[0].model, SkinModel::Slim);
        assert_eq!(state.active_skin.as_ref().unwrap().model, SkinModel::Slim);
        let profile = profile(&state, Uuid::nil(), "ZuchiTo");
        assert!(matches!(profile.skins[0].variant, SkinVariant::Slim));

        wear_skin(&mut state, &info.url, false).unwrap();
        assert_eq!(state.active_skin.as_ref().unwrap().model, SkinModel::Classic);

        state
            .equipped
            .insert(BodySlot::Aura, 12);
        state.particle_color = Some(0x00112233);
        let edit = ColorEdit::Slot("felt".to_string(), -1);
        edit_colors(&mut state, &[(12, vec!["felt".to_string()])], true, &edit).unwrap();
        let palette = state.colors.palettes.get(&12).unwrap();
        assert_eq!(palette.get("felt"), Some(&0x00ff_ffff));
        assert_eq!(palette.get("aura"), Some(&0x00112233));
        assert!(state.colors.active.contains(&12));

        delete_skin(&mut state, info.id).unwrap();
        assert!(state.skins.is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn corrupt_state_falls_back_to_default() {
        let dir = temp_dir();
        let path = dir.join("bad.json");
        std::fs::write(&path, "{ not json").unwrap();
        let state = load_from(&path).unwrap();
        assert_eq!(state, OfflineWardrobe::default());
        assert_eq!(load_from(&dir.join("missing.json")).unwrap(), OfflineWardrobe::default());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn stale_proxy_asset_urls_are_rebuilt_on_load() {
        let dir = temp_dir();
        let path = dir.join("wardrobe.json");
        let stale_group = CosmeticGroup {
            id: 285,
            grouped: true,
            kind: CosmeticType::Cape,
            name: "Cat Cape".to_string(),
            allowed_slots: vec![BodySlot::Cape],
            variants: vec![
                api::CosmeticVariant {
                    id: 289,
                    name: "Cat".to_string(),
                    model: None,
                    allowed_slots: vec![BodySlot::Cape],
                    url: Some("http://127.0.0.1:1345/asset/832".to_string()),
                    cover_url: Some("http://127.0.0.1:1345/asset/833".to_string()),
                    variant_key: None,
                    hash: String::new(),
                },
                api::CosmeticVariant {
                    id: 290,
                    name: "CDN".to_string(),
                    model: None,
                    allowed_slots: vec![BodySlot::Cape],
                    url: Some("https://plus.r2.polyfrost.org/capes/x.png".to_string()),
                    cover_url: None,
                    variant_key: None,
                    hash: String::new(),
                },
            ],
        };
        let state = OfflineWardrobe {
            owned_groups: vec![stale_group],
            owned_emotes: vec![EmoteInfo {
                id: 30,
                name: "Wave".to_string(),
                url: Some("http://127.0.0.1:1345/asset/900".to_string()),
            }],
            ..Default::default()
        };
        save_to(&path, &state).unwrap();

        let loaded = load_from(&path).unwrap();
        let asset = api::asset_url(832);
        let cover = api::asset_url(833);
        let emote = api::asset_url(900);
        let variant = &loaded.owned_groups[0].variants[0];
        assert_eq!(variant.url.as_deref(), Some(asset.as_str()));
        assert_eq!(variant.cover_url.as_deref(), Some(cover.as_str()));
        assert_eq!(
            loaded.owned_groups[0].variants[1].url.as_deref(),
            Some("https://plus.r2.polyfrost.org/capes/x.png")
        );
        assert_eq!(loaded.owned_emotes[0].url.as_deref(), Some(emote.as_str()));
        // The canonical view is what the wardrobe queries consume
        let canonical = cosmetics(&loaded);
        assert_eq!(
            canonical.cosmetics[0].variants[0].url.as_deref(),
            Some(asset.as_str())
        );
        let _ = std::fs::remove_dir_all(dir);
    }
}
