use freya::prelude::*;

use super::settings_page;
use crate::Route;
use crate::components::{Button, Icon, IconType, Markdown, MarkdownStyle};
use crate::i18n::{t, tf};
use crate::layout::SearchItem;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::updater;

const CURRENT_VERSION: &str = env!("CARGO_PKG_VERSION");

#[derive(Clone, Debug, PartialEq, Eq)]
enum UpdateState {
    Idle,
    Checking,
    UpToDate,
    Available {
        version: String,
        notes: String,
        url: String,
    },
    Failed,
}

fn start_check(mut state: State<UpdateState>) {
    if matches!(*state.peek(), UpdateState::Checking) {
        return;
    }
    state.set(UpdateState::Checking);
    spawn_in_window(async move {
        let result = match crate::launcher::state() {
            Ok(launcher) => updater::fetch_latest_release(&launcher.services.requester).await,
            Err(err) => Err(anyhow::anyhow!(err.to_string())),
        };
        let next = match result {
            Ok(release) => match updater::display_version(&release.tag_name) {
                Some(version) if updater::is_newer_version(&version, CURRENT_VERSION) => {
                    UpdateState::Available {
                        notes: updater::release_notes(&release, CURRENT_VERSION),
                        url: updater::release_link(&release),
                        version,
                    }
                }
                Some(_) => UpdateState::UpToDate,
                None => UpdateState::Failed,
            },
            Err(err) => {
                tracing::debug!("updates page check failed: {err:#}");
                UpdateState::Failed
            }
        };
        state.set(next);
    });
}

#[derive(PartialEq)]
pub struct SettingsUpdates;

impl Component for SettingsUpdates {
    fn render(&self) -> impl IntoElement {
        let state = use_state(|| UpdateState::Idle);
        use_side_effect(move || {
            if *state.peek() == UpdateState::Idle {
                start_check(state);
            }
        });

        let current = state.read().clone();
        let checking = current == UpdateState::Checking;

        let status = match &current {
            UpdateState::Idle => t("zuchito.settings.updates.idle").to_string(),
            UpdateState::Checking => t("zuchito.settings.updates.checking").to_string(),
            UpdateState::UpToDate => t("zuchito.settings.updates.up_to_date").to_string(),
            UpdateState::Available { version, .. } => {
                tf("zuchito.settings.updates.available", &[version])
            }
            UpdateState::Failed => t("zuchito.settings.updates.failed").to_string(),
        };
        let status_color = match &current {
            UpdateState::UpToDate => colors::success(),
            UpdateState::Available { .. } => colors::brand(),
            UpdateState::Failed => colors::danger(),
            _ => colors::fg_secondary(),
        };

        let mut page = settings_page()
            .spacing(12.)
            .child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .spacing(6.)
                    .padding(Gaps::new_all(16.))
                    .corner_radius(rounded(12.))
                    .background(colors::card())
                    .border(border_all_color(1., colors::component_border()))
                    .child(
                        label()
                            .text(t("zuchito.settings.updates.current"))
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary()),
                    )
                    .child(
                        label()
                            .text(format!("v{CURRENT_VERSION}"))
                            .font_size(text_size(24.))
                            .font_weight(FontWeight::SEMI_BOLD)
                            .color(colors::fg_primary()),
                    ),
            )
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .spacing(12.)
                    .padding(Gaps::new_all(16.))
                    .corner_radius(rounded(12.))
                    .background(colors::card())
                    .border(border_all_color(1., colors::component_border()))
                    .child(
                        rect()
                            .vertical()
                            .width(Size::flex(1.0))
                            .spacing(4.)
                            .child(
                                label()
                                    .text(t("zuchito.settings.updates.section"))
                                    .font_size(text_size(16.))
                                    .font_weight(FontWeight::MEDIUM)
                                    .color(colors::fg_primary()),
                            )
                            .child(
                                label()
                                    .text(status)
                                    .font_size(text_size(13.))
                                    .color(status_color),
                            ),
                    )
                    .child(
                        Button::new()
                            .primary()
                            .enabled(!checking)
                            .on_press(move |_| start_check(state))
                            .child(Icon::new(IconType::RefreshCcw02).size(14.))
                            .text(t("zuchito.settings.updates.check")),
                    ),
            );

        if let UpdateState::Available {
            version: _,
            notes,
            url,
        } = current
        {
            let open_url = url.clone();
            let notes = notes.clone();
            page = page.child(
                rect()
                    .vertical()
                    .width(Size::fill())
                    .spacing(10.)
                    .padding(Gaps::new_all(16.))
                    .corner_radius(rounded(12.))
                    .background(colors::card())
                    .border(border_all_color(1., colors::component_border()))
                    .child(
                        label()
                            .text(t("zuchito.settings.updates.notes"))
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(colors::fg_primary()),
                    )
                    .child(
                        Markdown::new(notes)
                            .width(Size::fill())
                            .style(MarkdownStyle {
                                color: colors::fg_primary(),
                                color_link: colors::code_info(),
                                color_code: colors::fg_primary(),
                                background_code: colors::component_bg(),
                                background_blockquote: colors::component_bg(),
                                border_blockquote: colors::brand(),
                                background_divider: colors::component_border(),
                                headings: [18., 16., 14., 13., 12., 12.],
                                paragraph_size: 12.,
                                code_font_size: 11.,
                                ..MarkdownStyle::default()
                            }),
                    )
                    .child(
                        Button::new()
                            .primary()
                            .on_press(move |_| crate::platform::open_url(&open_url))
                            .child(Icon::new(IconType::LinkExternal01).size(14.))
                            .text(t("zuchito.settings.updates.download")),
                    ),
            );
        }

        page.into_element()
    }
}

inventory::submit! {
    SearchItem {
        id: "nav.updates",
        icon: IconType::RefreshCcw02,
        title: "zuchito.layout.settings.tab.updates",
        description: "zuchito.layout.search.nav.updates.description",
        keywords: &["updates", "update", "version", "release", "download"],
        route: Route::SettingsUpdates {},
    }
}
