pub const WINDOW_APP_ID: &str = "zuchito_app";
pub const WINDOW_TITLE: &str = "Zuchito Client";

pub use zuchito_cli::update::RELEASES_URL;

/// GitHub API endpoint queried in the background on startup for the latest
/// published release
pub const RELEASES_API_URL: &str =
    "https://api.github.com/repos/Umaru647/Zuchito-client/releases/latest";

const RELEASES_PAGE_PATH: &str = "/umaru647/zuchito-client/releases/";

/// Whether a link points at this project's GitHub release pages, which are
/// opened straight in the system browser from notifications
pub fn is_release_url(url: &str) -> bool {
    let Ok(parsed) = url::Url::parse(url) else {
        return false;
    };
    if parsed.scheme() != "https" || !parsed.username().is_empty() || parsed.password().is_some() {
        return false;
    }
    parsed
        .host_str()
        .is_some_and(|host| host.eq_ignore_ascii_case("github.com"))
        && parsed
            .path()
            .to_ascii_lowercase()
            .starts_with(RELEASES_PAGE_PATH)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_page_links_are_recognised() {
        assert!(is_release_url(RELEASES_URL));
        assert!(is_release_url(
            "https://github.com/Umaru647/Zuchito-client/releases/tag/v2.16.1"
        ));
        assert!(is_release_url(
            "https://GITHUB.com/umaru647/zuchito-client/releases/latest"
        ));
    }

    #[test]
    fn other_links_are_not_mistaken_for_releases() {
        assert!(!is_release_url("https://github.com/Umaru647/other/releases/latest"));
        assert!(!is_release_url(
            "https://github.com/Umaru647/Zuchito-client/issues"
        ));
        assert!(!is_release_url(
            "http://github.com/Umaru647/Zuchito-client/releases/latest"
        ));
        assert!(!is_release_url(
            "https://evil.example/Umaru647/Zuchito-client/releases/latest"
        ));
        assert!(!is_release_url(
            "https://user@github.com/Umaru647/Zuchito-client/releases/latest"
        ));
        assert!(!is_release_url("not a url"));
    }
}
