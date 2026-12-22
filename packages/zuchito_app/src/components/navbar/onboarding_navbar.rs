use freya::prelude::*;

use crate::components::{Icon, IconType, window_controls};
use crate::theme::{self, colors, rounded, text_size};
use crate::ui::border_all_color;

#[derive(PartialEq)]
pub struct OnboardingNavbar {
    /// Zero-based current step; ignored when `total` is zero (e.g. re-consent).
    pub step: usize,
    pub total: usize,
}

impl Component for OnboardingNavbar {
    fn render(&self) -> impl IntoElement {
        let progress = if self.total > 0 {
            progress_cluster(self.step, self.total)
        } else {
            rect().into_element()
        };

        rect()
            .width(Size::fill())
            .height(Size::px(theme::NAVBAR_HEIGHT_PX))
            .child(
                rect()
                    .horizontal()
                    .width(Size::fill())
                    .height(Size::fill())
                    .content(Content::Flex)
                    .cross_align(Alignment::Center)
                    .padding(Gaps::new_symmetric(0., 28.))
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::flex(1.0))
                            .cross_align(Alignment::Center)
                            .child(logo()),
                    )
                    .child(progress)
                    .child(
                        rect()
                            .horizontal()
                            .width(Size::flex(1.0))
                            .main_align(Alignment::End)
                            .cross_align(Alignment::Center)
                            .child(window_controls()),
                    ),
            )
            .child(
                rect()
                    .window_drag()
                    .width(Size::window_percent(100.))
                    .height(Size::px(theme::NAVBAR_HEIGHT_PX))
                    .position(Position::new_absolute().top(0.).left(0.).right(0.)),
            )
    }
}

fn logo() -> impl IntoElement {
    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(16.)
        .child(
            Icon::new(IconType::IconLogo)
                .size(30.)
                .color(colors::fg_primary()),
        )
        .child(theme::wordmark(164., 34., colors::fg_primary()))
}

fn progress_cluster(step: usize, total: usize) -> Element {
    let current = (step + 1).min(total).max(1);
    let fraction = current as f32 / total as f32;

    rect()
        .horizontal()
        .cross_align(Alignment::Center)
        .spacing(10.)
        .child(
            label()
                .text(format!("{current} / {total}"))
                .font_size(text_size(12.))
                .font_weight(FontWeight::MEDIUM)
                .letter_spacing(0.4)
                .color(colors::fg_secondary()),
        )
        .child(
            rect()
                .width(Size::px(172.))
                .height(Size::px(6.))
                .corner_radius(rounded(999.))
                .overflow(Overflow::Clip)
                .background(colors::component_bg())
                .border(border_all_color(1., colors::component_border()))
                .child(
                    rect()
                        .width(Size::percent(fraction * 100.))
                        .height(Size::fill())
                        .corner_radius(rounded(999.))
                        .background(colors::brand()),
                ),
        )
        .into_element()
}
