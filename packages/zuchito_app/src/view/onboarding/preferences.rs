use freya::prelude::*;

use crate::components::{Icon, IconType, toggle};
use crate::hooks::{use_dispatch, use_onboarding_selection, use_settings_snapshot};
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::ui::border_all_color;
use crate::view::app::settings::appearance_picker::{section, style_picker, theme_mode_picker};
use crate::view::onboarding::parallax_grid::ParallaxGrid;
use crate::view::onboarding::{
    onboarding_compact, onboarding_dense, onboarding_illustration, onboarding_nav, onboarding_page,
    step_heading,
};

/// Below this height the style previews switch to their compact form and the stack tightens
/// so Appearance still fits without scrolling in a 1200x800 window.
const COMPACT_CARDS_HEIGHT: f32 = 940.;

#[derive(PartialEq)]
pub struct OnboardingPreferences;

impl Component for OnboardingPreferences {
    fn render(&self) -> impl IntoElement {
        let settings = use_settings_snapshot().settings;
        let dispatch = use_dispatch();
        let mut reduce_motion = use_onboarding_selection().reduce_motion;

        let animations_on = use_state({
            let v = settings.animations_enabled;
            move || v
        });
        use_side_effect(move || {
            reduce_motion.set_if_modified(!*animations_on.read());
        });

        let parallax_on = use_state({
            let v = settings.dynamic_background_enabled;
            move || v
        });

        let mut first = use_state(|| true);
        let persist = dispatch.clone();
        use_side_effect(move || {
            let parallax = *parallax_on.read();
            let animations = *animations_on.read();
            if *first.peek() {
                first.set(false);
                return;
            }
            persist.edit_settings(|settings| {
                settings.dynamic_background_enabled = parallax;
                settings.animations_enabled = animations;
            });
        });

        let dense = onboarding_dense();
        let compact_cards = dense
            || Platform::get().current_window().root_size.read().height < COMPACT_CARDS_HEIGHT;
        let spacing = if dense {
            12.
        } else if compact_cards {
            16.
        } else {
            24.
        };

        let content = rect()
            .vertical()
            .width(Size::fill())
            .spacing(spacing)
            // Short windows keep just the title so Style and Theme both fit before scrolling
            .child(if dense {
                label()
                    .text(t("zuchito.onboarding.preferences.title"))
                    .font_size(text_size(28.))
                    .font_weight(FontWeight::BOLD)
                    .color(colors::fg_primary())
                    .into_element()
            } else {
                step_heading(
                    t("zuchito.onboarding.preferences.title"),
                    t("zuchito.onboarding.preferences.subtitle"),
                )
                .into_element()
            })
            .child(section(
                t("zuchito.onboarding.preferences.theme"),
                theme_mode_picker(&settings.theme, &dispatch),
            ))
            .child(section(
                t("zuchito.onboarding.preferences.style"),
                style_picker(&settings.theme, compact_cards, false),
            ))
            .child(section(
                t("zuchito.onboarding.preferences.motion"),
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .content(Content::Flex)
                    .spacing(10.)
                    .child(preference_toggle(
                        IconType::Play,
                        t("zuchito.onboarding.preferences.animations.title"),
                        t("zuchito.onboarding.preferences.animations.description"),
                        toggle(animations_on),
                    ))
                    .child(preference_toggle(
                        IconType::Eye,
                        t("zuchito.onboarding.preferences.parallax.title"),
                        t("zuchito.onboarding.preferences.parallax.description"),
                        toggle(parallax_on),
                    )),
            ));

        // Capped beside the illustration so the previews keep their proportions when maximized;
        // the narrow layout has no illustration, so there it spans the page like the nav does
        let content = if onboarding_compact() {
            content
        } else {
            content.max_width(Size::px(640.))
        }
        .into_element();

        // The dot field sits behind the illustration so the parallax toggle can be felt here
        let illustration = rect()
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .child(
                rect()
                    .position(Position::new_absolute())
                    .width(Size::fill())
                    .height(Size::fill())
                    .child(ParallaxGrid {
                        enabled: *parallax_on.read(),
                    }),
            )
            // Its own layer keeps the swatches above the dots, which otherwise paint on top
            .child(
                rect()
                    .layer(Layer::Relative(1))
                    .child(onboarding_illustration(IconType::OnboardingPreferences)),
            );

        onboarding_page(
            illustration,
            content,
            onboarding_nav(
                Some(Route::OnboardingBundles {}),
                Route::OnboardingSummary {},
                true,
            ),
        )
    }
}

fn preference_toggle(
    icon: IconType,
    title: &'static str,
    description: &'static str,
    trailing: impl IntoElement,
) -> impl IntoElement {
    rect()
        .horizontal()
        .width(Size::flex(1.0))
        .min_height(Size::px(84.))
        .content(Content::Flex)
        .cross_align(Alignment::Center)
        .spacing(12.)
        .padding(Gaps::new_symmetric(12., 14.))
        .corner_radius(rounded(14.))
        .background(colors::card())
        .border(border_all_color(1., colors::component_border()))
        .child(
            rect()
                .width(Size::px(32.))
                .height(Size::px(32.))
                .center()
                .corner_radius(rounded(9.))
                .background(colors::component_bg())
                .child(
                    Icon::new(icon)
                        .size(17.)
                        .color(colors::fg_secondary()),
                ),
        )
        .child(
            rect()
                .vertical()
                .width(Size::flex(1.0))
                .spacing(2.)
                .child(
                    label()
                        .text(title)
                        .font_size(text_size(14.))
                        .font_weight(FontWeight::MEDIUM)
                        .color(colors::fg_primary()),
                )
                .child(
                    label()
                        .text(description)
                        .font_size(text_size(12.))
                        .color(colors::fg_secondary()),
                ),
        )
        .child(trailing)
        .into_element()
}
