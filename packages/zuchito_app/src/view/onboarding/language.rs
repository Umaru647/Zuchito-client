use freya::prelude::*;

use crate::components::{Icon, IconType, ScrollArea};
use crate::hooks::{
    has_migration_data, use_dispatch, use_migration, use_onboarding_selection,
    use_settings_snapshot,
};
use crate::i18n::{t, tf};
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::translations;
use crate::ui::border_all_color;
use crate::view::onboarding::{
    onboarding_illustration, onboarding_nav, onboarding_page, step_heading,
};

const LIST_MAX_H: f32 = 380.;

#[derive(PartialEq)]
pub struct OnboardingLanguage;

impl Component for OnboardingLanguage {
    fn render(&self) -> impl IntoElement {
        let current = translations::normalize(use_settings_snapshot().settings.language);
        let language = use_onboarding_selection().language;
        let migration_query = use_migration();
        let back = if has_migration_data(&migration_query) {
            Route::OnboardingMigration {}
        } else {
            Route::OnboardingTerms {}
        };

        let rows: Vec<Element> = translations::choices()
            .into_iter()
            .map(|code| {
                let active = code == current;
                let (name, _) = translations::names(code.as_deref());
                let coverage = translations::coverage(code.as_deref());
                LanguageRow {
                    code,
                    name,
                    coverage,
                    active,
                    chosen: language,
                }
                .into_element()
            })
            .collect();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(18.)
            .child(step_heading(
                "Zuchito Client",
                t("zuchito.onboarding.welcome.subtitle"),
            ))
            .child(
                label()
                    .text(t("zuchito.onboarding.language.choose"))
                    .font_size(text_size(17.))
                    .font_weight(FontWeight::MEDIUM)
                    .color(colors::fg_primary()),
            )
            .child(
                ScrollArea::new()
                    .width(Size::fill())
                    .max_height(Size::px(LIST_MAX_H))
                    .show_scrollbar(true)
                    .spacing(8.)
                    .children(rows),
            )
            .into_element();

        onboarding_page(
            onboarding_illustration(IconType::OnboardingLanguage),
            content,
            onboarding_nav(Some(back), Route::OnboardingAccount {}, true),
        )
    }
}

#[derive(PartialEq)]
struct LanguageRow {
    code: Option<String>,
    name: String,
    coverage: Option<u32>,
    active: bool,
    chosen: State<String>,
}

impl Component for LanguageRow {
    fn render(&self) -> impl IntoElement {
        let dispatch = use_dispatch();
        let mut hovering = use_state(|| false);
        let hovered = *hovering.read();
        let active = self.active;
        let accent = colors::brand();

        let (background, border) = if active {
            (accent.with_a(if hovered { 38 } else { 28 }), accent)
        } else if hovered {
            (
                colors::component_bg_hover(),
                colors::component_border_hover(),
            )
        } else {
            (colors::card(), colors::component_border())
        };

        let initial = self
            .name
            .chars()
            .next()
            .map(|c| c.to_uppercase().to_string())
            .unwrap_or_default();

        let code = self.code.clone();
        let name = self.name.clone();
        let mut chosen = self.chosen;

        rect()
            .horizontal()
            .width(Size::fill())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(12.)
            .padding(Gaps::new_symmetric(12., 14.))
            .corner_radius(rounded(12.))
            .background(background)
            .border(border_all_color(if active { 1.5 } else { 1. }, border))
            .a11y_role(AccessibilityRole::Button)
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| hovering.set(true))
            .on_pointer_leave(move |_| hovering.set(false))
            .on_press(move |_| {
                dispatch.edit_settings(|settings| settings.language = code.clone());
                chosen.set(name.clone());
            })
            .child(
                rect()
                    .width(Size::px(34.))
                    .height(Size::px(34.))
                    .center()
                    .corner_radius(rounded(10.))
                    .background(if active {
                        accent.with_a(44)
                    } else {
                        colors::component_bg()
                    })
                    .child(
                        label()
                            .text(initial)
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::BOLD)
                            .color(if active {
                                accent
                            } else {
                                colors::fg_secondary()
                            }),
                    ),
            )
            .child(
                rect().width(Size::flex(1.0)).child(
                    label()
                        .text(self.name.clone())
                        .font_size(text_size(15.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary()),
                ),
            )
            .maybe_child(self.coverage.map(|percentage| {
                label()
                    .text(tf(
                        "zuchito.onboarding.language.localized",
                        &[&percentage],
                    ))
                    .font_size(text_size(12.))
                    .color(colors::fg_secondary())
                    .into_element()
            }))
            .maybe_child(active.then(|| {
                rect()
                    .width(Size::px(22.))
                    .height(Size::px(22.))
                    .center()
                    .corner_radius(rounded(999.))
                    .background(accent.with_a(40))
                    .child(Icon::new(IconType::Check).size(13.).color(accent))
                    .into_element()
            }))
            .into_element()
    }
}
