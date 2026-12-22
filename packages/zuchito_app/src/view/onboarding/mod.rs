mod account;
mod bundle_picker;
mod bundles;
mod decor;
mod language;
mod location;
mod migration;
mod parallax_grid;
mod preferences;
mod selection;
mod summary;
mod terms;
#[cfg(test)]
pub(crate) mod test_support;
mod welcome;

pub(crate) use migration::matching_new_cluster_id;
pub(crate) use selection::{
    UNCREATED_CLUSTER, bundle_plan, bundle_taken, default_selection,
    is_default_bundle, is_default_file, pkg_key, set_archive_selected,
};

pub use account::OnboardingAccount;
pub use bundle_picker::OnboardingBundlePicker;
pub use bundles::OnboardingBundles;
pub use language::OnboardingLanguage;
pub use location::OnboardingLocation;
pub use migration::OnboardingMigration;
pub use preferences::OnboardingPreferences;
pub use summary::OnboardingSummary;
pub use terms::OnboardingTerms;
pub use welcome::OnboardingWelcome;

use std::borrow::Cow;
use std::sync::atomic::{AtomicUsize, Ordering};

use freya::animation::*;
use freya::prelude::*;
use freya::router::{RouterContext, use_route};

use crate::Route;
use crate::components::holiday::{self, HolidayButton};
use crate::components::{Button, Icon, IconType};
use crate::hooks::{has_migration_data, use_migration, use_onboarding_selection};
use crate::i18n::t;
use crate::theme::{colors, rounded, text_size};
use crate::ui::{border_all_color, entrance_motion_layer};

pub fn onboarding_total(has_migration: bool, picks_location: bool) -> usize {
    8 + usize::from(has_migration) + usize::from(picks_location)
}

pub fn onboarding_step_index(route: &Route, has_migration: bool, picks_location: bool) -> usize {
    let location = usize::from(picks_location);
    let shift = location + usize::from(has_migration);

    match route {
        Route::OnboardingWelcome {} => 0,
        Route::OnboardingLocation {} => 1,
        Route::OnboardingTerms {} => 1 + location,
        Route::OnboardingMigration {} => 2 + location,
        Route::OnboardingLanguage {} => 2 + shift,
        Route::OnboardingAccount {} => 3 + shift,
        Route::OnboardingBundlePicker {} => 4 + shift,
        Route::OnboardingBundles {} => 5 + shift,
        Route::OnboardingPreferences {} => 6 + shift,
        Route::OnboardingSummary {} => 7 + shift,
        _ => 0,
    }
}

static LAST_STEP: AtomicUsize = AtomicUsize::new(0);

const SLIDE_DISTANCE: f32 = 44.;

pub(crate) fn onboarding_slide(content: impl IntoElement) -> impl IntoElement {
    let route = use_route::<Route>();
    let migration_query = use_migration();
    let selection = use_onboarding_selection();
    let step = onboarding_step_index(
        &route,
        has_migration_data(&migration_query),
        *selection.picks_location.read(),
    );
    let reduce_motion = selection.reduce_motion;

    let direction = use_hook(|| {
        let prev = LAST_STEP.swap(step, Ordering::Relaxed);
        if step >= prev { 1.0_f32 } else { -1.0 }
    });

    let anim = use_animation(|conf| {
        conf.on_creation(OnCreation::Run);
        AnimNum::new(0., 1.)
            .time(320)
            .ease(Ease::Out)
            .function(Function::Cubic)
    });

    let anim_finished = *anim.has_run_yet().read() && !*anim.is_running().read();
    let motion = !*reduce_motion.read();

    use_side_effect_with_deps(&anim_finished, move |&finished| {
        if finished {
            Platform::get().current_window().request_redraw();
        }
    });

    let p = if anim_finished {
        1.0
    } else {
        anim.get().value()
    };
    let slide_x = if motion {
        direction * (1. - p) * SLIDE_DISTANCE
    } else {
        0.
    };
    let opacity = if motion && !anim_finished { p } else { 1. };

    rect()
        .width(Size::fill())
        .height(Size::flex(1.0))
        .child(entrance_motion_layer(slide_x, 0., opacity, content))
        .into_element()
}

pub(crate) fn is_holiday() -> bool {
    decor::is_holiday()
}

/// Theme-aware gradient backdrop behind the whole setup wizard.
pub(crate) fn onboarding_backdrop_gradient() -> LinearGradient {
    decor::shell_gradient(decor::is_holiday(), colors::is_light())
}

/// Soft colored light pools layered over the wizard backdrop.
pub(crate) fn onboarding_backdrop_glow() -> Element {
    decor::shell_glow(decor::is_holiday(), colors::is_light())
}

/// Snow drifting over the setup wizard while a Christmas theme is active.
pub(crate) fn onboarding_snowfall(alpha: f32) -> Element {
    if !decor::is_holiday() {
        return rect().into_element();
    }
    rect()
        .position(Position::new_absolute().top(0.).left(0.))
        .width(Size::percent(100.))
        .height(Size::percent(100.))
        .layer(Layer::Relative(1500))
        .interactive(false)
        .child(holiday::Snowfall {
            alpha,
            light: colors::is_light(),
        })
        .into_element()
}

const COMPACT_PAGE_WIDTH: f32 = 1100.;
const SHORT_PAGE_HEIGHT: f32 = 720.;
const STAGE_MAX_WIDTH: f32 = 1160.;
const STAGE_SIDE_WIDE: f32 = 32.;
const STAGE_SIDE_COMPACT: f32 = 16.;
const ART_SHARE: f32 = 0.39;
const RIGHT_PAD_WIDE: f32 = 40.;

/// Narrow windows drop the illustration column (see `onboarding_page`)
pub(crate) fn onboarding_compact() -> bool {
    Platform::get().current_window().root_size.read().width < COMPACT_PAGE_WIDTH
}

/// Narrow or short windows, where steps should tighten up to keep their choices on screen
pub(crate) fn onboarding_dense() -> bool {
    let size = *Platform::get().current_window().root_size.read();
    onboarding_needs_scroll(size.width, size.height)
}

fn onboarding_needs_scroll(width: f32, height: f32) -> bool {
    width < COMPACT_PAGE_WIDTH || height < SHORT_PAGE_HEIGHT
}

fn ornament(
    left: Option<f32>,
    right: Option<f32>,
    top: Option<f32>,
    bottom: Option<f32>,
    child: impl IntoElement,
    rotate: f32,
) -> Element {
    let mut position = Position::new_absolute();
    if let Some(top) = top {
        position = position.top(top);
    }
    if let Some(right) = right {
        position = position.right(right);
    }
    if let Some(bottom) = bottom {
        position = position.bottom(bottom);
    }
    if let Some(left) = left {
        position = position.left(left);
    }
    let mut element = rect()
        .position(position)
        .interactive(false)
        .child(child);
    if rotate != 0. {
        element = element.rotate(rotate);
    }
    element.into_element()
}

fn ring(size: f32, color: Color, width: f32) -> Element {
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .corner_radius(CornerRadius::new_all(999.))
        .border(border_all_color(width, color))
        .into_element()
}

fn dot(size: f32, color: Color) -> Element {
    rect()
        .width(Size::px(size))
        .height(Size::px(size))
        .corner_radius(CornerRadius::new_all(999.))
        .background(color)
        .into_element()
}

fn art_pane(illustration: impl IntoElement, holiday: bool, light: bool) -> Element {
    let mut pane = rect()
        .width(Size::percent(ART_SHARE * 100.))
        .height(Size::fill())
        .overflow(Overflow::Clip)
        .background(decor::art_gradient(holiday, light))
        .child(decor::art_glow(holiday, light));

    let accent = if holiday {
        if light {
            Color::from_rgb(0xe0, 0x3e, 0x4b)
        } else {
            holiday::RED
        }
    } else {
        colors::brand()
    };
    pane = pane
        .child(ornament(
            None,
            Some(-92.),
            Some(-102.),
            None,
            ring(316., accent.with_a(if light { 30 } else { 38 }), 1.5),
            0.,
        ))
        .child(ornament(
            None,
            Some(-34.),
            Some(-44.),
            None,
            ring(200., accent.with_a(if light { 22 } else { 26 }), 1.),
            0.,
        ))
        .child(ornament(
            Some(-86.),
            None,
            None,
            Some(-96.),
            ring(272., accent.with_a(if light { 26 } else { 34 }), 1.5),
            0.,
        ))
        .child(ornament(
            Some(30.),
            None,
            Some(46.),
            None,
            dot(8., accent.with_a(if light { 90 } else { 110 })),
            0.,
        ))
        .child(ornament(
            None,
            Some(38.),
            Some(120.),
            None,
            dot(6., accent.with_a(if light { 70 } else { 85 })),
            0.,
        ))
        .child(ornament(
            Some(44.),
            None,
            None,
            Some(118.),
            dot(7., accent.with_a(if light { 80 } else { 95 })),
            0.,
        ));

    pane.child(
        rect()
            .layer(Layer::Relative(2))
            .width(Size::fill())
            .height(Size::fill())
            .center()
            .child(illustration),
    )
    .into_element()
}

fn onboarding_frame(
    illustration: impl IntoElement,
    body: Element,
    nav: Element,
    fill: bool,
    centered: bool,
) -> Element {
    let size = *Platform::get().current_window().root_size.read();
    let compact = size.width < COMPACT_PAGE_WIDTH;
    let dense = onboarding_needs_scroll(size.width, size.height);
    let holiday = decor::is_holiday();
    let light = colors::is_light();

    let card_border = if holiday {
        if light {
            Color::from_argb(0x38, 0x1b, 0x43, 0x32)
        } else {
            holiday::glass_border()
        }
    } else {
        colors::component_border()
    };

    let stage = if compact {
        let (top, side) = if dense { (14., 18.) } else { (20., 24.) };
        let content_area = if fill {
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .padding(Gaps::new(top, side, 8., side))
                .child(body)
                .into_element()
        } else {
            ScrollView::new()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(
                    rect()
                        .vertical()
                        .width(Size::fill())
                        .padding(Gaps::new(top, side, 10., side))
                        .child(body),
                )
                .into_element()
        };
        rect()
            .vertical()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .child(content_area)
            .child(nav)
            .into_element()
    } else {
        let art = art_pane(illustration, holiday, light);
        let body_area = if fill {
            rect()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(body)
                .into_element()
        } else if dense {
            ScrollView::new()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(body)
                .into_element()
        } else if centered {
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .main_align(Alignment::Center)
                .child(body)
                .into_element()
        } else {
            rect()
                .vertical()
                .width(Size::fill())
                .height(Size::flex(1.0))
                .child(body)
                .into_element()
        };
        rect()
            .horizontal()
            .width(Size::fill())
            .height(Size::fill())
            .content(Content::Flex)
            .child(art)
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .height(Size::fill())
                    .content(Content::Flex)
                    .padding(Gaps::new(
                        if dense { 26. } else { 34. },
                        RIGHT_PAD_WIDE,
                        0.,
                        RIGHT_PAD_WIDE,
                    ))
                    .child(body_area)
                    .child(nav),
            )
            .into_element()
    };

    let shadow = if light {
        Shadow::new()
            .blur(42.)
            .spread(0.)
            .x(0.)
            .y(18.)
            .color(Color::from_argb(0x24, 0x10, 0x26, 0x1d))
    } else {
        Shadow::new()
            .blur(54.)
            .spread(0.)
            .x(0.)
            .y(22.)
            .color(Color::from_argb(0x80, 0x00, 0x00, 0x00))
    };

    rect()
        .width(Size::fill())
        .height(Size::fill())
        .center()
        .padding(Gaps::new(
            2.,
            if compact {
                STAGE_SIDE_COMPACT
            } else {
                STAGE_SIDE_WIDE
            },
            24.,
            if compact {
                STAGE_SIDE_COMPACT
            } else {
                STAGE_SIDE_WIDE
            },
        ))
        .child(
            rect()
                .width(Size::fill())
                .max_width(Size::px(STAGE_MAX_WIDTH))
                .height(Size::fill())
                .content(Content::Flex)
                .corner_radius(rounded(24.))
                .overflow(Overflow::Clip)
                .background(colors::page_elevated())
                .border(border_all_color(1., card_border))
                .shadow(shadow)
                .child(stage),
        )
        .into_element()
}

/// The standard setup step: heading and controls on the right, artwork on the left
/// in wide windows, or a single scrollable column on narrow ones.
pub(crate) fn onboarding_page(
    illustration: impl IntoElement,
    content: impl IntoElement,
    nav: impl IntoElement,
) -> Element {
    onboarding_frame(
        illustration,
        content.into_element(),
        nav.into_element(),
        false,
        false,
    )
}

/// The hero welcome step keeps its copy vertically centered beside the artwork.
pub(crate) fn onboarding_hero_page(
    illustration: impl IntoElement,
    content: impl IntoElement,
    nav: impl IntoElement,
) -> Element {
    onboarding_frame(
        illustration,
        content.into_element(),
        nav.into_element(),
        false,
        true,
    )
}

/// A setup step whose body manages its own height and scrolling (bundle grids, summary).
pub(crate) fn onboarding_fill_page(
    illustration: impl IntoElement,
    content: impl IntoElement,
    nav: impl IntoElement,
) -> Element {
    onboarding_frame(
        illustration,
        content.into_element(),
        nav.into_element(),
        true,
        false,
    )
}

pub(crate) fn onboarding_illustration(icon: IconType) -> impl IntoElement {
    let holiday = decor::is_holiday();
    let light = colors::is_light();
    let accent = if holiday {
        if light {
            Color::from_rgb(0xe0, 0x3e, 0x4b)
        } else {
            holiday::RED
        }
    } else {
        colors::brand()
    };
    let glass_top = if light {
        Color::from_argb(0xe8, 0xff, 0xff, 0xff)
    } else {
        Color::from_argb(0x38, 0xff, 0xff, 0xff)
    };
    let glass_bottom = if light {
        Color::from_argb(0x78, 0xff, 0xff, 0xff)
    } else {
        Color::from_argb(0x12, 0xff, 0xff, 0xff)
    };
    let shadow = if light {
        Shadow::new()
            .blur(34.)
            .spread(0.)
            .x(0.)
            .y(16.)
            .color(Color::from_argb(0x26, 0x10, 0x26, 0x1d))
    } else {
        Shadow::new()
            .blur(38.)
            .spread(0.)
            .x(0.)
            .y(18.)
            .color(Color::from_argb(0x59, 0x00, 0x00, 0x00))
    };

    rect()
        .width(Size::px(300.))
        .height(Size::px(300.))
        .interactive(false)
        .child(ornament(
            Some(16.),
            None,
            Some(16.),
            None,
            ring(268., accent.with_a(if light { 58 } else { 72 }), 1.4),
            0.,
        ))
        .child(ornament(
            Some(44.),
            None,
            Some(44.),
            None,
            ring(212., accent.with_a(if light { 36 } else { 44 }), 1.),
            0.,
        ))
        .child(
            rect()
                .position(Position::new_absolute().top(64.).left(64.))
                .width(Size::px(172.))
                .height(Size::px(172.))
                .center()
                .corner_radius(CornerRadius::new_all(999.))
                .background(
                    LinearGradient::new()
                        .angle(-90.)
                        .stop((glass_top, 0.))
                        .stop((glass_bottom, 100.)),
                )
                .border(border_all_color(
                    1.5,
                    accent.with_a(if light { 140 } else { 175 }),
                ))
                .shadow(shadow)
                .child(Icon::new(icon).size(86.).color(colors::fg_strong())),
        )
        .into_element()
}

pub(crate) fn onboarding_footer() -> Rect {
    let border = Border::new()
        .fill(colors::component_border())
        .width(BorderWidth {
            top: 1.,
            right: 0.,
            bottom: 0.,
            left: 0.,
        });
    rect()
        .horizontal()
        .width(Size::fill())
        .main_align(Alignment::End)
        .cross_align(Alignment::Center)
        .spacing(10.)
        .padding(Gaps::new(14., 0., 12., 0.))
        .border(border)
}

pub(crate) fn onboarding_primary_button(
    label: impl Into<Cow<'static, str>>,
    width: f32,
    enabled: bool,
    icon: Option<IconType>,
    mut on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Element {
    if decor::is_holiday() {
        let mut button = HolidayButton::red()
            .width(Size::px(width))
            .height(Size::px(46.))
            .font_size(15.)
            .enabled(enabled)
            .on_press(move |event: Event<PressEventData>| on_press(event))
            .text(label);
        if let Some(icon) = icon {
            button = button.child(Icon::new(icon).size(16.));
        }
        button.into_element()
    } else {
        let mut button = Button::new()
            .primary()
            .width(Size::px(width))
            .height(Size::px(44.))
            .font_weight(FontWeight::SEMI_BOLD)
            .enabled(enabled)
            .on_press(move |event: Event<PressEventData>| on_press(event))
            .text(label);
        if let Some(icon) = icon {
            button = button.child(Icon::new(icon).size(16.));
        }
        button.into_element()
    }
}

pub(crate) fn onboarding_secondary_button(
    label: impl Into<Cow<'static, str>>,
    width: f32,
    enabled: bool,
    icon: Option<IconType>,
    mut on_press: impl FnMut(Event<PressEventData>) + 'static,
) -> Element {
    if decor::is_holiday() {
        let mut button = HolidayButton::glass()
            .width(Size::px(width))
            .height(Size::px(46.))
            .font_size(15.)
            .enabled(enabled)
            .on_press(move |event: Event<PressEventData>| on_press(event))
            .text(label);
        if let Some(icon) = icon {
            button = button.child(Icon::new(icon).size(16.));
        }
        button.into_element()
    } else {
        let mut button = Button::new()
            .secondary()
            .width(Size::px(width))
            .height(Size::px(44.))
            .font_weight(FontWeight::MEDIUM)
            .enabled(enabled)
            .on_press(move |event: Event<PressEventData>| on_press(event))
            .text(label);
        if let Some(icon) = icon {
            button = button.child(Icon::new(icon).size(16.));
        }
        button.into_element()
    }
}

pub(crate) fn onboarding_nav(
    back: Option<Route>,
    next: Route,
    next_enabled: bool,
) -> impl IntoElement {
    onboarding_nav_action(back, t("zuchito.common.next"), next_enabled, move |()| {
        let _ = RouterContext::get().replace(next.clone());
    })
}

pub(crate) fn onboarding_nav_action(
    back: Option<Route>,
    next_label: &str,
    next_enabled: bool,
    on_next: impl FnMut(()) + 'static,
) -> impl IntoElement {
    let mut on_next = on_next;

    onboarding_footer()
        .maybe_child(back.map(|route| {
            onboarding_secondary_button(
                t("zuchito.common.back"),
                116.,
                true,
                None,
                move |_| {
                    let _ = RouterContext::get().replace(route.clone());
                },
            )
        }))
        .child(onboarding_primary_button(
            next_label.to_string(),
            150.,
            next_enabled,
            Some(IconType::ArrowRight),
            move |_| on_next(()),
        ))
        .into_element()
}

pub(crate) fn choice_row(
    title: &str,
    subtitle: &str,
    active: bool,
    on_press: impl FnMut(()) + 'static,
) -> Element {
    choice_row_sized(
        title,
        subtitle,
        active,
        Size::auto(),
        colors::brand(),
        on_press,
    )
}

pub(crate) fn choice_row_sized(
    title: &str,
    subtitle: &str,
    active: bool,
    height: Size,
    fg: Color,
    mut on_press: impl FnMut(()) + 'static,
) -> Element {
    ChoiceCard {
        title: title.to_string(),
        subtitle: subtitle.to_string(),
        active,
        height,
        fg,
        on_press: (move |()| on_press(())).into(),
    }
    .into_element()
}

#[derive(PartialEq)]
struct ChoiceCard {
    title: String,
    subtitle: String,
    active: bool,
    height: Size,
    fg: Color,
    on_press: EventHandler<()>,
}

impl Component for ChoiceCard {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let hovered = *hovering.read();
        let active = self.active;
        let accent = self.fg;
        let on_press = self.on_press.clone();
        let border = if active {
            accent
        } else if hovered {
            colors::component_border_hover()
        } else {
            colors::component_border()
        };
        let fill = if active {
            accent.with_a(if hovered { 40 } else { 28 })
        } else if hovered {
            colors::ghost_overlay_hover()
        } else {
            colors::card()
        };

        rect()
            .horizontal()
            .width(Size::fill())
            .height(self.height.clone())
            .content(Content::Flex)
            .cross_align(Alignment::Center)
            .spacing(12.)
            .padding(Gaps::new_symmetric(11., 14.))
            .corner_radius(rounded(12.))
            .background(fill)
            .border(border_all_color(if active { 1.5 } else { 1. }, border))
            .a11y_role(AccessibilityRole::Button)
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| hovering.set(true))
            .on_pointer_leave(move |_| hovering.set(false))
            .on_press(move |_| on_press.call(()))
            .child(
                rect()
                    .vertical()
                    .width(Size::flex(1.0))
                    .spacing(2.)
                    .child(
                        label()
                            .text(self.title.clone())
                            .font_size(text_size(14.))
                            .font_weight(FontWeight::MEDIUM)
                            .color(colors::fg_primary()),
                    )
                    .maybe_child((!self.subtitle.is_empty()).then(|| {
                        label()
                            .text(self.subtitle.clone())
                            .font_size(text_size(12.))
                            .color(colors::fg_secondary())
                            .into_element()
                    })),
            )
            .maybe_child(active.then(|| {
                rect()
                    .width(Size::px(24.))
                    .height(Size::px(24.))
                    .center()
                    .corner_radius(CornerRadius::new_all(999.))
                    .background(accent.with_a(38))
                    .child(Icon::new(IconType::Check).size(14.).color(accent))
                    .into_element()
            }))
    }
}

pub(crate) fn version_chip(
    text: &str,
    active: bool,
    mut on_press: impl FnMut(()) + 'static,
) -> Element {
    VersionChip {
        text: text.to_string(),
        active,
        on_press: (move |()| on_press(())).into(),
    }
    .into_element()
}

#[derive(PartialEq)]
struct VersionChip {
    text: String,
    active: bool,
    on_press: EventHandler<()>,
}

impl Component for VersionChip {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let hovered = *hovering.read();
        let on_press = self.on_press.clone();
        let (bg, border, fg) = if self.active {
            (
                colors::brand().with_a(if hovered { 52 } else { 40 }),
                colors::brand(),
                colors::fg_primary(),
            )
        } else if hovered {
            (
                colors::component_bg_hover(),
                colors::component_border_hover(),
                colors::fg_primary(),
            )
        } else {
            (
                colors::component_bg(),
                colors::component_border(),
                colors::fg_secondary(),
            )
        };

        rect()
            .horizontal()
            .height(Size::px(32.))
            .center()
            .padding(Gaps::new_symmetric(0., 14.))
            .corner_radius(rounded(999.))
            .background(bg)
            .border(border_all_color(if self.active { 1.5 } else { 1. }, border))
            .a11y_role(AccessibilityRole::Button)
            .cursor(CursorIcon::Pointer)
            .on_pointer_enter(move |_| hovering.set(true))
            .on_pointer_leave(move |_| hovering.set(false))
            .on_press(move |_| on_press.call(()))
            .maybe_child(self.active.then(|| {
                Icon::new(IconType::Check)
                    .size(12.)
                    .color(colors::brand())
                    .into_element()
            }))
            .child(
                label()
                    .text(self.text.clone())
                    .font_size(text_size(13.))
                    .font_weight(FontWeight::MEDIUM)
                    .color(fg),
            )
            .into_element()
    }
}

pub(crate) fn step_heading(title: &str, subtitle: &str) -> impl IntoElement {
    let (from, to) = (colors::brand(), colors::brand().with_a(40));

    rect()
        .vertical()
        .width(Size::fill())
        .spacing(8.)
        .child(
            rect()
                .width(Size::px(46.))
                .height(Size::px(4.))
                .corner_radius(CornerRadius::new_all(999.))
                .background(
                    LinearGradient::new()
                        .angle(0.)
                        .stop((from, 0.))
                        .stop((to, 100.)),
                ),
        )
        .child(
            label()
                .text(title.to_string())
                .font_size(text_size(34.))
                .font_weight(FontWeight::BOLD)
                .width(Size::fill())
                .color(colors::fg_primary()),
        )
        .child(
            label()
                .text(subtitle.to_string())
                .font_size(text_size(15.))
                .width(Size::fill())
                .color(colors::fg_secondary()),
        )
        .into_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn onboarding_keeps_content_scrollable_in_wide_short_windows() {
        assert!(onboarding_needs_scroll(1240., 600.));
        assert!(onboarding_needs_scroll(820., 900.));
        assert!(!onboarding_needs_scroll(1240., 900.));
    }

    fn flow(has_migration: bool, picks_location: bool) -> Vec<Route> {
        let mut routes = vec![Route::OnboardingWelcome {}];

        if picks_location {
            routes.push(Route::OnboardingLocation {});
        }

        routes.push(Route::OnboardingTerms {});

        if has_migration {
            routes.push(Route::OnboardingMigration {});
        }

        routes.extend([
            Route::OnboardingLanguage {},
            Route::OnboardingAccount {},
            Route::OnboardingBundlePicker {},
            Route::OnboardingBundles {},
            Route::OnboardingPreferences {},
            Route::OnboardingSummary {},
        ]);

        routes
    }

    #[test]
    fn every_run_numbers_its_steps_one_after_another() {
        for has_migration in [false, true] {
            for picks_location in [false, true] {
                let routes = flow(has_migration, picks_location);
                let total = onboarding_total(has_migration, picks_location);

                assert_eq!(
                    routes.len(),
                    total,
                    "the bar is drawn out of {total} but the run has {} steps \
                     (migration: {has_migration}, folder: {picks_location})",
                    routes.len()
                );

                for (position, route) in routes.iter().enumerate() {
                    assert_eq!(
                        onboarding_step_index(route, has_migration, picks_location),
                        position,
                        "{route:?} is numbered off its place in the run \
                         (migration: {has_migration}, folder: {picks_location})"
                    );
                }
            }
        }
    }
}
