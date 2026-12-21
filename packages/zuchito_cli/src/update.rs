use cargo_packager_updater::Update;

pub const RELEASES_URL: &str = "https://github.com/Umaru647/Zuchito-client/releases/latest";

/// This fork ships its own builds and has no signed update feed, so it must
/// never try to install an update over itself.
pub fn can_self_update() -> bool {
    false
}

/// Update checks are disabled in this build.
pub fn check_for_update() -> anyhow::Result<Option<Update>> {
    Ok(None)
}
