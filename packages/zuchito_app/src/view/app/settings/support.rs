use freya::prelude::*;
use zuchito_common::constants::{DISCORD_URL, WEBSITE_URL};

use super::settings_page;
use crate::Route;
use crate::components::{Button, ButtonVariant, Icon, IconType};
use crate::hooks::use_link_confirm;
use crate::i18n::t;
use crate::layout::SearchItem;
use crate::view::app::settings::{section_header, settings_row};

#[derive(PartialEq)]
pub struct SettingsSupport;

impl Component for SettingsSupport {
    fn render(&self) -> impl IntoElement {
        let confirm = use_link_confirm();

        settings_page()
            .child(section_header(t(
                "zuchito.settings.support.section.links",
            )))
            .child(settings_row(
                IconType::Discord,
                t("zuchito.settings.support.discord.title"),
                t("zuchito.settings.support.discord.description"),
                support_button(
                    confirm,
                    IconType::Discord,
                    t("zuchito.settings.support.discord.action"),
                    DISCORD_URL,
                    ButtonVariant::Primary,
                ),
            ))
            .child(settings_row(
                IconType::Globe01,
                t("zuchito.settings.support.website.title"),
                t("zuchito.settings.support.website.description"),
                support_button(
                    confirm,
                    IconType::LinkExternal01,
                    t("zuchito.settings.support.website.action"),
                    WEBSITE_URL,
                    ButtonVariant::Secondary,
                ),
            ))
            .into_element()
    }
}

fn support_button(
    mut confirm: State<Option<String>>,
    icon: IconType,
    label: &'static str,
    url: &'static str,
    variant: ButtonVariant,
) -> Button {
    Button::new()
        .variant(variant)
        .on_press(move |_| confirm.set(Some(url.to_string())))
        .child(Icon::new(icon).size(14.))
        .text(label)
}

inventory::submit! {
    SearchItem {
        id: "support.discord",
        icon: IconType::Discord,
        title: "zuchito.settings.support.discord.title",
        description: "zuchito.settings.support.discord.description",
        keywords: &["support", "discord", "community", "help", "chat"],
        route: Route::SettingsSupport {},
    }
}

inventory::submit! {
    SearchItem {
        id: "support.website",
        icon: IconType::Globe01,
        title: "zuchito.settings.support.website.title",
        description: "zuchito.settings.support.website.description",
        keywords: &["support", "website", "site", "links", "help"],
        route: Route::SettingsSupport {},
    }
}
