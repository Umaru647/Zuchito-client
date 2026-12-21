mod analytics;
mod clusters;
mod debug;
mod home;
mod stats;
mod wardrobe;

pub mod browser;
pub mod cluster;
pub mod settings;

use crate::hooks::{settled_or_loading, use_clusters, use_game_snapshot};
use crate::i18n::{t, tf};
use crate::state::{GameState as GameSnapshot, LauncherInit};
use zuchito_core::clusters::{Cluster, DirTarget};
use zuchito_events::LaunchStage;

pub fn launch_button_state(
    game: &GameSnapshot,
    cluster_id: i64,
    syncing: bool,
    shared_dir_taken: bool,
) -> (&'static str, bool) {
    let state = match game.stage(cluster_id) {
        Some(LaunchStage::Checking) => (t("zuchito.app.launch.checking"), false),
        Some(LaunchStage::Waiting) => (t("zuchito.app.launch.waiting"), false),
        Some(LaunchStage::Downloading) => (t("zuchito.app.launch.downloading"), false),
        Some(LaunchStage::Launching) => (t("zuchito.app.launch.launching"), false),
        Some(LaunchStage::Running) => (t("zuchito.app.launch.running"), false),
        // The click's own flag held for a beat after a failure so a burst of clicks starts one game
        _ if game.is_launch_pending(cluster_id) => (t("zuchito.app.launch.launching"), false),
        _ if game.is_checking_updates(cluster_id) => (t("zuchito.app.launch.checking"), false),
        _ if game.is_syncing_shared(cluster_id) => (t("zuchito.app.launch.syncing"), false),
        // Core refuses it anyway the shared game dir holds one game at a time
        _ if shared_dir_taken => (t("zuchito.app.launch.folder_in_use"), false),
        _ => (t("zuchito.app.launch.launch"), true),
    };
    // Block launching while the startup bundle download is still running
    if syncing && state.1 {
        return (t("zuchito.app.launch.syncing"), false);
    }
    state
}

#[derive(Debug, Clone, Copy)]
pub enum FolderHolder<'a> {
    Game(&'a Cluster),
    Sync(Option<&'a Cluster>),
}

pub fn shared_dir_holder<'a>(
    game: &GameSnapshot,
    clusters: &'a [Cluster],
    cluster_id: i64,
) -> Option<FolderHolder<'a>> {
    let this = clusters.iter().find(|c| c.id == cluster_id)?;
    if this.dir_target == DirTarget::Dedicated {
        return None;
    }

    if let Some(syncing) = game.shared_sync_holding(&this.dir_target) {
        return Some(FolderHolder::Sync(
            clusters
                .iter()
                .find(|c| c.id == syncing && c.id != cluster_id),
        ));
    }
    clusters
        .iter()
        .find(|c| {
            c.id != cluster_id
                && (game.is_active(c.id) || game.is_launch_pending(c.id))
                && c.shares_dir_with(this)
        })
        .map(FolderHolder::Game)
}

/// Whether another shared cluster is starting, running or syncing in the
/// shared game dir, and the tooltip naming it. Dedicated clusters never
/// collide so any number of them may run alongside
pub fn folder_in_use(
    game: &GameSnapshot,
    clusters: &[Cluster],
    cluster_id: i64,
) -> (bool, Option<String>) {
    let Some(holder) = shared_dir_holder(game, clusters, cluster_id) else {
        return (false, None);
    };
    if !launch_button_state(game, cluster_id, false, false).1 {
        return (true, None);
    }
    let tooltip = match holder {
        FolderHolder::Game(holder) => Some(tf(
            if game.is_running(holder.id) {
                "zuchito.app.launch.folder_in_use.tooltip"
            } else {
                "zuchito.app.launch.folder_in_use.launching_tooltip"
            },
            &[&holder.name],
        )),
        FolderHolder::Sync(holder) => holder.map(|holder| {
            tf(
                "zuchito.app.launch.folder_in_use.sync_tooltip",
                &[&holder.name],
            )
        }),
    };
    (true, tooltip)
}

pub fn use_shared_dir_taken(cluster_id: i64) -> (bool, Option<String>) {
    let game = use_game_snapshot();
    let clusters = settled_or_loading(&use_clusters()).unwrap_or_default();
    folder_in_use(&game, &clusters, cluster_id)
}

pub fn launch_syncing(launcher: &LauncherInit, uses_bundles: bool) -> bool {
    launcher.fetching || (uses_bundles && launcher.syncing_bundles)
}

pub(crate) use analytics::{analytics_body, analytics_placeholder};
pub use clusters::{Clusters, ExportInstanceModal};
pub(crate) use clusters::{
    BUNDLE_CARD_H, BUNDLE_COLUMNS, CellCard, ClusterPickerButton, ClusterPickerModal,
    CreateInstanceModal, DeleteInstanceModal, bundle_blurb, cell_card, file_keys,
    package_names,
};
pub use debug::Debug;
pub use home::Home;
pub use stats::Stats;
pub use wardrobe::Wardrobe;
