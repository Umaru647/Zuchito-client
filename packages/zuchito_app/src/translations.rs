use std::collections::HashMap;
use std::sync::{LazyLock, RwLock};

use freya::prelude::State;
use tokio::sync::watch;
use zuchito_net::RequestClient;

use crate::i18n;
use crate::launcher;

const KHMER_CODE: &str = "km_KH";
const KHMER_NATIVE: &str = "ភាសាខ្មែរ";
const KHMER_ENGLISH: &str = "Khmer";

static KHMER: LazyLock<HashMap<String, String>> = LazyLock::new(|| {
    parse_translations(include_bytes!("../lang/km_KH.json")).expect("lang/km_KH.json is valid")
});
static WANTED: RwLock<Option<String>> = RwLock::new(None);
static CHANGED: LazyLock<watch::Sender<u64>> = LazyLock::new(|| watch::channel(0).0);

pub fn bind_revision(revision: State<u32>) {
    i18n::bind_revision(revision);
}

pub fn subscribe() -> watch::Receiver<u64> {
    CHANGED.subscribe()
}

pub fn available() -> Vec<String> {
    vec![KHMER_CODE.to_string()]
}

/// Maps any saved language code onto one of the launcher's supported languages.
/// English is `None`, so older files that still point at a removed community
/// locale cleanly fall back to it.
pub fn normalize(code: Option<String>) -> Option<String> {
    code.filter(|code| code.eq_ignore_ascii_case(KHMER_CODE))
        .map(|_| KHMER_CODE.to_string())
}

pub fn names(code: Option<&str>) -> (String, String) {
    let Some(code) = code else {
        return ("English".to_string(), "English (US)".to_string());
    };
    if code.eq_ignore_ascii_case(KHMER_CODE) {
        return (KHMER_NATIVE.to_string(), KHMER_ENGLISH.to_string());
    }
    (code.to_string(), String::new())
}

pub fn choices() -> Vec<Option<String>> {
    std::iter::once(None)
        .chain(available().into_iter().map(Some))
        .collect()
}

pub fn coverage(code: Option<&str>) -> Option<u32> {
    match code {
        None => Some(100),
        Some(code) if code.eq_ignore_ascii_case(KHMER_CODE) => Some(100),
        Some(_) => None,
    }
}

pub fn init(language: Option<String>) {
    select(language);
}

pub fn select(language: Option<String>) {
    let language = normalize(language);
    {
        let mut wanted = WANTED.write().unwrap_or_else(|e| e.into_inner());
        if *wanted == language {
            return;
        }
        wanted.clone_from(&language);
    }
    let table = match language.as_deref() {
        Some(KHMER_CODE) => Some(KHMER.clone()),
        _ => None,
    };
    i18n::install(table);
    notify_changed();
    sync_discord_strings();
}

/// Translations are bundled with the launcher; the network refresh that
/// fetched community files upstream is intentionally gone.
pub fn start(_client: RequestClient) {}

fn notify_changed() {
    CHANGED.send_modify(|revision| *revision = revision.wrapping_add(1));
}

pub fn sync_discord_strings() {
    let Ok(state) = launcher::state() else {
        return;
    };
    state.discord.set_strings(zuchito_core::RpcStrings {
        idle_details: i18n::t("zuchito.discord.presence.idle_details").to_owned(),
        playing_details: i18n::t("zuchito.discord.presence.playing_details").to_owned(),
        idle_state: i18n::t("zuchito.discord.presence.idle_state").to_owned(),
        website_button: i18n::t("zuchito.discord.presence.website_button").to_owned(),
    });
}

fn parse_translations(bytes: &[u8]) -> Option<HashMap<String, String>> {
    let parsed: serde_json::Map<String, serde_json::Value> = serde_json::from_slice(bytes).ok()?;
    let source = i18n::source();
    let table: HashMap<String, String> = parsed
        .into_iter()
        .filter_map(|(key, value)| {
            let value = value.as_str()?.to_string();
            // Keep accepting the upstream `oneclient.` prefix in case a
            // bundled file is ever generated from those sources.
            let key = match key.strip_prefix("oneclient.") {
                Some(rest) => format!("zuchito.{rest}"),
                None => key,
            };
            let english = source.get(&key)?;
            (i18n::arity(english) == i18n::arity(&value)).then_some((key, value))
        })
        .collect();
    (!table.is_empty()).then_some(table)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn translations_drop_unknown_keys_and_wrong_placeholders() {
        let table = parse_translations(
            br#"{
                "oneclient.common.cancel":"Anuluj",
                "zuchito.components.package_row.copies":"kopie",
                "oneclient.not.a.key":"x",
                "oneclient.discord.presence.idle_details":"%s",
                "zuchito.actions.migration_import.body":"Skopiowano z %s."
            }"#,
        )
        .unwrap();
        assert_eq!(table.get("zuchito.common.cancel").unwrap(), "Anuluj");
        assert_eq!(
            table
                .get("zuchito.actions.migration_import.body")
                .unwrap(),
            "Skopiowano z %s."
        );
        assert!(!table.contains_key("oneclient.common.cancel"));
        assert!(!table.contains_key("zuchito.components.package_row.copies"));
        assert!(!table.contains_key("zuchito.not.a.key"));
        assert!(!table.contains_key("zuchito.discord.presence.idle_details"));
    }

    #[test]
    fn khmer_table_covers_every_english_key() {
        let source = i18n::source();
        let missing: Vec<_> = source.keys().filter(|key| !KHMER.contains_key(*key)).collect();
        assert!(missing.is_empty(), "missing Khmer keys: {missing:?}");
        let extra: Vec<_> = KHMER.keys().filter(|key| !source.contains_key(*key)).collect();
        assert!(extra.is_empty(), "unknown Khmer keys: {extra:?}");
        assert_eq!(KHMER.len(), source.len());
        assert!(
            KHMER
                .values()
                .filter(|value| value.chars().any(|c| ('\u{1780}'..='\u{17FF}').contains(&c)))
                .count()
                > source.len() / 2
        );
        for (key, value) in KHMER.iter() {
            let english = &source[key];
            assert_eq!(
                i18n::arity(english),
                i18n::arity(value),
                "placeholder count changed for {key}"
            );
            assert_eq!(
                english.matches("%%").count(),
                value.matches("%%").count(),
                "literal percent changed for {key}"
            );
            assert_eq!(
                english.matches('\n').count(),
                value.matches('\n').count(),
                "line breaks changed for {key}"
            );
            assert!(
                !value.is_empty() && !value.contains("ZXQTOK"),
                "invalid Khmer value for {key}"
            );
        }
    }

    #[test]
    fn only_english_and_khmer_are_offered() {
        assert_eq!(choices(), vec![None, Some(KHMER_CODE.to_string())]);
        assert_eq!(available(), vec![KHMER_CODE.to_string()]);
        assert_eq!(names(None), ("English".to_string(), "English (US)".to_string()));
        assert_eq!(
            names(Some(KHMER_CODE)),
            (KHMER_NATIVE.to_string(), KHMER_ENGLISH.to_string())
        );
        assert_eq!(coverage(None), Some(100));
        assert_eq!(coverage(Some(KHMER_CODE)), Some(100));
        assert_eq!(coverage(Some("fr_FR")), None);
    }

    #[test]
    fn saved_unsupported_languages_fall_back_to_english() {
        assert_eq!(normalize(None), None);
        assert_eq!(normalize(Some(KHMER_CODE.to_string())), Some(KHMER_CODE.to_string()));
        assert_eq!(normalize(Some("km_kh".to_string())), Some(KHMER_CODE.to_string()));
        assert_eq!(normalize(Some("fr_FR".to_string())), None);
        assert_eq!(normalize(Some("ru_RU".to_string())), None);
        assert_eq!(normalize(Some(String::new())), None);
    }
}
