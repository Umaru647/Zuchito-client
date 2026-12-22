use freya::animation::*;
use freya::prelude::*;

use crate::components::IconType;
use crate::hooks::use_onboarding_selection;
use crate::i18n::t;
use crate::routes::Route;
use crate::theme::{colors, rounded, text_size};
use crate::view::onboarding::{onboarding_hero_page, onboarding_illustration, onboarding_nav};

const SOFT_EDGE: f32 = 14.;
const TITLE_SHARE: f32 = 0.68;

#[derive(PartialEq)]
pub struct OnboardingWelcome;

impl Component for OnboardingWelcome {
    fn render(&self) -> impl IntoElement {
        let selection = use_onboarding_selection();
        let next = if *selection.picks_location.read() {
            Route::OnboardingLocation {}
        } else {
            Route::OnboardingTerms {}
        };

        let intro = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            AnimNum::new(0., 1.)
                .time(2400)
                .ease(Ease::InOut)
                .function(Function::Sine)
        });
        let progress = intro.get().value();
        let written = (progress / TITLE_SHARE).min(1.);
        let rest = ((progress - TITLE_SHARE) / (1. - TITLE_SHARE)).clamp(0., 1.);

        let mut chrome = selection.chrome_opacity;
        use_side_effect_with_deps(&rest, move |&rest| chrome.set_if_modified(rest));
        use_drop(move || chrome.set_if_modified(1.));

        let accent = colors::brand();

        let content = rect()
            .vertical()
            .width(Size::fill())
            .max_width(Size::px(620.))
            .spacing(16.)
            .child(
                rect()
                    .horizontal()
                    .cross_align(Alignment::Center)
                    .spacing(8.)
                    .child(
                        rect()
                            .width(Size::px(44.))
                            .height(Size::px(4.))
                            .corner_radius(rounded(999.))
                            .background(accent),
                    )
                    .child(
                        rect()
                            .width(Size::px(7.))
                            .height(Size::px(7.))
                            .corner_radius(rounded(999.))
                            .background(accent.with_a(150)),
                    ),
            )
            .child(
                label()
                    .text(t("zuchito.onboarding.welcome.title"))
                    .font_size(text_size(44.))
                    .font_weight(FontWeight::BOLD)
                    .width(Size::fill())
                    .color(title_fill(written)),
            )
            .child(
                label()
                    .text(t("zuchito.onboarding.welcome.subtitle"))
                    .font_size(text_size(17.))
                    .width(Size::fill())
                    .color(colors::fg_secondary())
                    .opacity(rest),
            )
            .into_element();

        onboarding_hero_page(
            onboarding_illustration(IconType::IconLogo),
            content,
            rect()
                .width(Size::fill())
                .opacity(rest)
                .child(onboarding_nav(None, next, true)),
        )
    }
}

fn title_fill(written: f32) -> Fill {
    if written < 1. {
        return wipe(colors::fg_primary(), written);
    }
    let (from, to) = (colors::fg_primary(), colors::brand());
    LinearGradient::new()
        .angle(0.)
        .stop((from, 0.))
        .stop((to, 100.))
        .into()
}

fn wipe(color: Color, written: f32) -> Fill {
    if written >= 1. {
        return color.into();
    }
    let edge = written * (100. + SOFT_EDGE);
    LinearGradient::new()
        .angle(-90.)
        .stop((color, (edge - SOFT_EDGE).max(0.)))
        .stop((colors::with_alpha(color, 0), edge.min(100.)))
        .into()
}
