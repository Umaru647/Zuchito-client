//! Shared visual kit for the dark Winter theme.
//!
//! Every helper here is only used while a built-in Christmas/Winter theme is
//! active; other themes keep their regular launcher styling.

use std::borrow::Cow;

use freya::animation::{AnimNum, OnCreation, OnFinish, use_animation};
use freya::engine::prelude::Paint;
use freya::prelude::*;
use skia_safe::gradient::{
    Colors as GradientColors, Gradient, Interpolation, shaders as gradient_shaders,
};
use skia_safe::{Color4f, TileMode};

use crate::{
    components::{IconTint, TooltipPlacement, tooltip::use_tooltip_anchor},
    motion::use_animations_enabled,
    theme::{self, colors},
};

pub const BG_DEEP: Color = Color::from_rgb(0x0c, 0x11, 0x10);
pub const BG: Color = Color::from_rgb(0x0f, 0x17, 0x15);
pub const BG_SOFT: Color = Color::from_rgb(0x15, 0x1f, 0x1c);
pub const RED: Color = Color::from_rgb(0xe0, 0x3e, 0x4b);
pub const GOLD: Color = Color::from_rgb(0xe6, 0xc1, 0x7a);
pub const GOLD_DARK: Color = Color::from_rgb(0xc2, 0x9d, 0x5c);
pub const MINT: Color = Color::from_rgb(0x8f, 0xb8, 0xa8);
pub const FROST: Color = Color::from_rgb(0xe8, 0xef, 0xec);
pub const WHITE: Color = Color::from_rgb(0xff, 0xff, 0xff);

const SNOWFALL_LOOP_MS: u64 = 16_000;
const SNOWFALL_COUNT: usize = 64;

fn white_alpha(alpha: u8) -> Color {
    Color::from_argb(alpha, 0xff, 0xff, 0xff)
}

/// Whether one of the built-in Christmas/Winter themes is currently active.
pub fn is_active() -> bool {
    theme::is_christmas(&colors::active_theme())
}

/// Slightly raised matte surface used by compact controls.
pub fn glass_fill() -> Color {
    Color::from_rgb(0x1b, 0x27, 0x23)
}

/// Matte card surface (#151f1c).
pub fn glass_fill_soft() -> Color {
    BG_SOFT
}

/// Crisp 1px hairline border (white at 8% on dark cards).
pub fn glass_border() -> Color {
    white_alpha(0x14)
}

/// Brighter hairline for hovered/focused surfaces.
pub fn glass_border_bright() -> Color {
    white_alpha(0x2e)
}

pub fn panel_border() -> Border {
    Border::new()
        .fill(glass_border())
        .width(1.)
        .alignment(BorderAlignment::Inner)
}

pub fn panel_shadow() -> Shadow {
    Shadow::new()
        .blur(24.)
        .spread(0.)
        .x(0.)
        .y(8.)
        .color(Color::from_argb(0x40, 0x00, 0x00, 0x00))
}

pub fn backdrop_gradient() -> LinearGradient {
    LinearGradient::new()
        .angle(0.0)
        .stop((BG_DEEP, 0.))
        .stop((BG, 60.))
        .stop((Color::from_rgb(0x11, 0x19, 0x17), 100.))
}

/// Small flat badge such as `Latest` or `Active`.
pub fn badge(
    text: impl Into<Cow<'static, str>>,
    background: Color,
    foreground: Color,
) -> Element {
    rect()
        .corner_radius(CornerRadius::new_all(999.))
        .padding(Gaps::new_symmetric(2., 8.))
        .background(background)
        .child(
            label()
                .text(text)
                .font_size(theme::text_size(10.))
                .font_weight(FontWeight::SEMI_BOLD)
                .letter_spacing(0.6)
                .color(foreground),
        )
        .into_element()
}

/// Animated falling snow for the Winter theme: soft radial-gradient flakes
/// painted in one Skia callback so the whole shower runs on a single animation
/// loop. With animations disabled it rests as a still flurry.
#[derive(PartialEq)]
pub struct Snowfall {
    pub alpha: f32,
    pub light: bool,
}

impl Component for Snowfall {
    fn render(&self) -> impl IntoElement {
        let alpha = self.alpha.clamp(0., 1.);
        if use_animations_enabled() {
            SnowfallAnimated {
                alpha,
                light: self.light,
            }
            .into_element()
        } else {
            snow_field(0.34, alpha, self.light)
        }
    }
}

#[derive(PartialEq)]
struct SnowfallAnimated {
    alpha: f32,
    light: bool,
}

impl Component for SnowfallAnimated {
    fn render(&self) -> impl IntoElement {
        let anim = use_animation(|conf| {
            conf.on_creation(OnCreation::Run);
            conf.on_finish(OnFinish::restart());
            AnimNum::new(0., 1.).time(SNOWFALL_LOOP_MS)
        });
        snow_field(anim.get().value(), self.alpha, self.light)
    }
}

fn snow_rand(index: u32, salt: u32) -> f32 {
    let mut x = index
        .wrapping_mul(0x9e37_79b9)
        .wrapping_add(salt.wrapping_mul(0x85eb_ca6b))
        .wrapping_add(0x1656_67b1);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x >> 8) as f32 / 16_777_215.0
}

fn smoothstep(value: f32) -> f32 {
    let t = value.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

fn snow_field(progress: f32, alpha: f32, light: bool) -> Element {
    let master = alpha.clamp(0., 1.);
    // Pure white flakes on dark winter pages; a cool slate tint keeps them
    // visible on the light variant without looking like frosty noise.
    let (r, g, b) = if light {
        (0x6c_u8, 0x8d_u8, 0xa4_u8)
    } else {
        (0xf5, 0xfa, 0xff)
    };

    let render_cb = RenderCallback::new(move |ctx: &mut FillRenderContext| {
        let RenderTarget::Background { canvas, .. } = &ctx.target else {
            return;
        };
        let (w, h) = (ctx.size.width, ctx.size.height);
        if w <= 0.0 || h <= 0.0 || master <= 0.0 {
            return;
        }

        let rf = r as f32 / 255.0;
        let gf = g as f32 / 255.0;
        let bf = b as f32 / 255.0;
        let mut paint = Paint::default();
        paint.set_anti_alias(true);

        for index in 0..SNOWFALL_COUNT as u32 {
            let i = index as f32;
            // Low-discrepancy lanes spread the 64 flakes evenly across the viewport.
            let lane = ((i * 0.618_034 + snow_rand(index, 1)) * 1.0).fract();
            let phase = snow_rand(index, 2);
            let depth = snow_rand(index, 3);
            // Radius 1px..4px; far flakes are smaller, slower and fainter.
            let radius = 1.0 + 3.0 * depth.powf(1.35);
            // Whole passes per loop keep motion continuous across the loop seam.
            let passes = if depth < 0.5 { 1.0 } else { 2.0 };
            let p = (progress * passes + phase).rem_euclid(1.0);

            let fade = smoothstep(p / 0.08) * smoothstep((1.0 - p) / 0.12);
            if fade <= 0.004 {
                continue;
            }

            // Gentle sinusoidal wind drift, scaled by depth for parallax.
            let sway = 10.0 + 26.0 * depth;
            let cycles = 0.8 + 1.4 * snow_rand(index, 4);
            let sway_phase = snow_rand(index, 5) * std::f32::consts::TAU;
            let wind = (snow_rand(index, 6) - 0.5) * 2.0 * (10.0 + 24.0 * depth);
            let margin = radius * 2.5 + 14.0;
            let base_x = margin + lane * (w - margin * 2.0);
            let y = -margin + p * (h + margin * 2.0);
            let x = base_x
                + (p * std::f32::consts::TAU * cycles + sway_phase).sin() * sway
                + (p - 0.5) * wind;

            let shimmer = 0.9
                + 0.1
                    * (p * std::f32::consts::TAU * (0.8 + snow_rand(index, 7))
                        + snow_rand(index, 8) * std::f32::consts::TAU)
                        .sin();
            // Per-flake opacity stays inside 0.25..0.75 for soft, unobtrusive snow.
            let opacity = ((0.25 + 0.5 * depth) * fade * shimmer * master).clamp(0.0, 0.75);

            let colors = [
                Color4f::new(rf, gf, bf, opacity),
                Color4f::new(rf, gf, bf, opacity * 0.72),
                Color4f::new(rf, gf, bf, opacity * 0.24),
                Color4f::new(rf, gf, bf, 0.0),
            ];
            let positions = [0.0_f32, 0.36, 0.72, 1.0];
            let gradient = Gradient::new(
                GradientColors::new(
                    &colors,
                    Some(&positions),
                    TileMode::Clamp,
                    None::<skia_safe::ColorSpace>,
                ),
                Interpolation::default(),
            );
            if let Some(shader) = gradient_shaders::radial_gradient(
                ((x, y), radius * 1.35),
                &gradient,
                None::<&skia_safe::Matrix>,
            ) {
                paint.set_shader(shader);
                canvas.draw_circle((x, y), radius * 1.35, &paint);
            }
        }
    });

    rect()
        .width(Size::fill())
        .height(Size::fill())
        .overflow(Overflow::Clip)
        .interactive(false)
        .child(
            rect()
                .width(Size::fill())
                .height(Size::fill())
                .background(render_cb),
        )
        .into_element()
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HolidayButtonKind {
    Red,
    Gold,
    Glass,
    Discord,
    #[default]
    Ghost,
}

struct HolidayPalette {
    background: Color,
    foreground: Color,
    border: Option<Color>,
    border_width: f32,
    shadow: Option<Shadow>,
}

fn button_palette(
    kind: HolidayButtonKind,
    active: bool,
    pressed: bool,
    enabled: bool,
) -> HolidayPalette {
    let light = colors::is_light();
    if !enabled {
        return if light {
            HolidayPalette {
                background: Color::from_rgb(0xff, 0xff, 0xff).with_a(0x80),
                foreground: Color::from_rgb(0x10, 0x1a, 0x17).with_a(0x80),
                border: Some(Color::from_argb(0x1f, 0x0f, 0x17, 0x15)),
                border_width: 1.,
                shadow: None,
            }
        } else {
            HolidayPalette {
                background: white_alpha(0x0f),
                foreground: FROST.with_a(0x80),
                border: Some(white_alpha(0x10)),
                border_width: 1.,
                shadow: None,
            }
        };
    }

    match kind {
        HolidayButtonKind::Red => {
            let base = if light {
                Color::from_rgb(0xe0, 0x3e, 0x4b)
            } else {
                RED
            };
            let hover = if light {
                Color::from_rgb(0xd6, 0x3d, 0x4a)
            } else {
                Color::from_rgb(0xea, 0x52, 0x60)
            };
            let press = if light {
                Color::from_rgb(0xb0, 0x2b, 0x37)
            } else {
                Color::from_rgb(0xc4, 0x35, 0x42)
            };
            HolidayPalette {
                background: if pressed {
                    press
                } else if active {
                    hover
                } else {
                    base
                },
                foreground: WHITE,
                border: Some(white_alpha(0x1f)),
                border_width: 1.,
                shadow: Some(
                    Shadow::new()
                        .blur(14.)
                        .spread(0.)
                        .x(0.)
                        .y(4.)
                        .color(Color::from_argb(0x33, 0x00, 0x00, 0x00)),
                ),
            }
        }
        HolidayButtonKind::Gold => {
            if light {
                let background = if pressed {
                    Color::from_rgb(0xf1, 0xe8, 0xd8)
                } else if active {
                    Color::from_rgb(0xfb, 0xf4, 0xe8)
                } else {
                    WHITE
                };
                HolidayPalette {
                    background,
                    foreground: Color::from_rgb(0x7a, 0x5d, 0x2a),
                    border: Some(Color::from_argb(0x59, 0xb8, 0x8f, 0x48)),
                    border_width: 1.,
                    shadow: None,
                }
            } else {
                let background = if pressed {
                    Color::from_argb(0x10, 0xe6, 0xc1, 0x7a)
                } else if active {
                    Color::from_argb(0x26, 0xe6, 0xc1, 0x7a)
                } else {
                    Color::from_argb(0x14, 0xe6, 0xc1, 0x7a)
                };
                HolidayPalette {
                    background,
                    foreground: GOLD,
                    border: Some(if active {
                        Color::from_argb(0x73, 0xe6, 0xc1, 0x7a)
                    } else {
                        Color::from_argb(0x47, 0xe6, 0xc1, 0x7a)
                    }),
                    border_width: 1.,
                    shadow: None,
                }
            }
        }
        HolidayButtonKind::Glass => {
            if light {
                let background = if pressed {
                    Color::from_rgb(0xe3, 0xea, 0xe8)
                } else if active {
                    Color::from_rgb(0xf7, 0xfa, 0xf9)
                } else {
                    WHITE
                };
                HolidayPalette {
                    background,
                    foreground: Color::from_rgb(0x10, 0x1a, 0x17),
                    border: Some(if active {
                        Color::from_argb(0x38, 0x0f, 0x17, 0x15)
                    } else {
                        Color::from_argb(0x24, 0x0f, 0x17, 0x15)
                    }),
                    border_width: 1.,
                    shadow: None,
                }
            } else {
                let background = if pressed {
                    Color::from_rgb(0x15, 0x1f, 0x1c)
                } else if active {
                    Color::from_rgb(0x22, 0x30, 0x2b)
                } else {
                    Color::from_rgb(0x1a, 0x26, 0x22)
                };
                HolidayPalette {
                    background,
                    foreground: FROST,
                    border: Some(if active {
                        glass_border_bright()
                    } else {
                        glass_border()
                    }),
                    border_width: 1.,
                    shadow: None,
                }
            }
        }
        HolidayButtonKind::Discord => {
            if light {
                let background = if pressed {
                    Color::from_rgb(0xdf, 0xe3, 0xf7)
                } else if active {
                    Color::from_rgb(0xec, 0xee, 0xfb)
                } else {
                    Color::from_rgb(0xf4, 0xf5, 0xfd)
                };
                HolidayPalette {
                    background,
                    foreground: Color::from_rgb(0x33, 0x3c, 0x9e),
                    border: Some(Color::from_argb(0x40, 0x58, 0x65, 0xf2)),
                    border_width: 1.,
                    shadow: None,
                }
            } else {
                let background = if pressed {
                    Color::from_rgb(0x18, 0x1e, 0x2f)
                } else if active {
                    Color::from_rgb(0x26, 0x2f, 0x49)
                } else {
                    Color::from_rgb(0x1e, 0x25, 0x3a)
                };
                HolidayPalette {
                    background,
                    foreground: Color::from_rgb(0xdf, 0xe3, 0xff),
                    border: Some(Color::from_argb(0x47, 0x88, 0x94, 0xff)),
                    border_width: 1.,
                    shadow: None,
                }
            }
        }
        HolidayButtonKind::Ghost => {
            if light {
                let background = if pressed {
                    Color::from_argb(0x16, 0x0f, 0x17, 0x15)
                } else if active {
                    Color::from_argb(0x0f, 0x0f, 0x17, 0x15)
                } else {
                    Color::TRANSPARENT
                };
                HolidayPalette {
                    background,
                    foreground: Color::from_rgb(0x10, 0x1a, 0x17),
                    border: Some(if active {
                        Color::from_argb(0x38, 0x0f, 0x17, 0x15)
                    } else {
                        Color::from_argb(0x1f, 0x0f, 0x17, 0x15)
                    }),
                    border_width: 1.,
                    shadow: None,
                }
            } else {
                let background = if pressed {
                    white_alpha(0x12)
                } else if active {
                    white_alpha(0x0f)
                } else {
                    Color::TRANSPARENT
                };
                HolidayPalette {
                    background,
                    foreground: FROST,
                    border: Some(if active {
                        glass_border_bright()
                    } else {
                        glass_border()
                    }),
                    border_width: 1.,
                    shadow: None,
                }
            }
        }
    }
}

#[derive(Clone, PartialEq)]
pub struct HolidayButton {
    kind: HolidayButtonKind,
    layout: LayoutData,
    style: StyleState,
    text_style: TextStyleData,
    enabled: bool,
    focusable: bool,
    a11y_id: Option<AccessibilityId>,
    alt: Option<Box<str>>,
    tooltip: Option<Box<str>>,
    tooltip_placement: TooltipPlacement,
    on_press: Option<EventHandler<Event<PressEventData>>>,
    overflow: Overflow,
    elements: Vec<Element>,
    key: DiffKey,
}

impl HolidayButton {
    pub fn new(kind: HolidayButtonKind) -> Self {
        let mut layout = LayoutData::default();
        layout.content = Content::Flex;
        layout.direction = Direction::Horizontal;
        layout.cross_alignment = Alignment::Center;
        layout.main_alignment = Alignment::Center;
        layout.spacing.0 = 8.;
        layout.padding = Gaps::new_symmetric(9., 18.);

        let mut text_style = TextStyleData::default();
        text_style.font_size = Some(theme::text_size(16.).into());
        text_style.font_weight = Some(FontWeight::SEMI_BOLD);

        let mut style = StyleState::default();
        style.corner_radius = CornerRadius::new_all(10.);

        Self {
            kind,
            layout,
            style,
            text_style,
            enabled: true,
            focusable: true,
            a11y_id: None,
            alt: None,
            tooltip: None,
            tooltip_placement: TooltipPlacement::Bottom,
            on_press: None,
            overflow: Overflow::Clip,
            elements: Vec::new(),
            key: DiffKey::None,
        }
    }

    pub fn red() -> Self {
        Self::new(HolidayButtonKind::Red)
    }

    pub fn gold() -> Self {
        Self::new(HolidayButtonKind::Gold)
    }

    pub fn glass() -> Self {
        Self::new(HolidayButtonKind::Glass)
    }

    pub fn discord() -> Self {
        Self::new(HolidayButtonKind::Discord)
    }

    pub fn ghost() -> Self {
        Self::new(HolidayButtonKind::Ghost)
    }

    /// Square icon-only button with room for an overflowing badge.
    pub fn icon(mut self) -> Self {
        self.layout.width = Size::px(36.);
        self.layout.height = Size::px(36.);
        self.layout.padding = Gaps::new_all(0.);
        self.style.corner_radius = CornerRadius::new_all(10.);
        self.overflow = Overflow::None;
        self
    }

    pub fn enabled(mut self, enabled: impl Into<bool>) -> Self {
        self.enabled = enabled.into();
        self
    }

    pub fn tooltip(mut self, tooltip: impl Into<Box<str>>) -> Self {
        let tooltip = tooltip.into();
        if self.alt.is_none() {
            self.alt = Some(tooltip.clone());
        }
        self.tooltip = Some(tooltip);
        self
    }

    pub fn on_press(
        mut self,
        on_press: impl Into<EventHandler<Event<PressEventData>>>,
    ) -> Self {
        self.on_press = Some(on_press.into());
        self
    }

    pub fn padding(mut self, padding: Gaps) -> Self {
        self.layout.padding = padding;
        self
    }

    pub fn spacing(mut self, spacing: f32) -> Self {
        self.layout.spacing.0 = spacing;
        self
    }

    pub fn width(mut self, width: Size) -> Self {
        self.layout.width = width;
        self
    }

    pub fn height(mut self, height: Size) -> Self {
        self.layout.height = height;
        self
    }

    pub fn font_size(mut self, size: f32) -> Self {
        self.text_style.font_size = Some(theme::text_size(size).into());
        self
    }

    pub fn font_weight(mut self, weight: FontWeight) -> Self {
        self.text_style.font_weight = Some(weight);
        self
    }

    pub fn corner_radius(mut self, radius: CornerRadius) -> Self {
        self.style.corner_radius = radius;
        self
    }

    pub fn text(self, text: impl Into<Cow<'static, str>>) -> Self {
        self.child(label().text(text))
    }
}

impl ChildrenExt for HolidayButton {
    fn children_mut(&mut self) -> &mut Vec<Element> {
        &mut self.elements
    }
}

impl KeyExt for HolidayButton {
    fn key_mut(&mut self) -> &mut DiffKey {
        &mut self.key
    }
}

impl LayoutExt for HolidayButton {
    fn layout_mut(&mut self) -> &mut LayoutData {
        &mut self.layout
    }
}

impl ContainerExt for HolidayButton {}

impl DecorationExt for HolidayButton {}

impl StyleExt for HolidayButton {
    fn style_mut(&mut self) -> &mut StyleState {
        &mut self.style
    }
}

impl Component for HolidayButton {
    fn render(&self) -> impl IntoElement {
        let mut hovering = use_state(|| false);
        let mut pressing = use_state(|| false);

        let default_a11y_id = use_a11y();
        let a11y_id = self.a11y_id.unwrap_or(default_a11y_id);
        let focus = use_focus(a11y_id);
        let tooltip = use_tooltip_anchor(self.tooltip.clone(), self.tooltip_placement);
        let enabled = use_reactive(&self.enabled);

        let focused = enabled() && focus().is_focused();
        let active = focused || (enabled() && hovering());
        let pressed = enabled() && pressing();

        let palette = button_palette(self.kind, active, pressed, enabled());
        let foreground = palette.foreground;

        let mut icon_tint = use_state(|| foreground);
        icon_tint.set_if_modified(foreground);
        use_hook(|| provide_context(IconTint(icon_tint)));

        let mut element = rect()
            .a11y_id(a11y_id)
            .a11y_focusable(enabled() && self.focusable)
            .a11y_role(AccessibilityRole::Button)
            .map(self.alt.clone(), |rect, alt| rect.a11y_alt(alt))
            .overflow(self.overflow)
            .layout(self.layout.clone())
            .text_style(self.text_style.clone())
            .children(self.elements.clone());

        element.style_mut().clone_from(&self.style);
        element = element.background(palette.background).color(foreground);

        let focus_color = if colors::is_light() { GOLD_DARK } else { GOLD };
        let (border, border_width) = if focused {
            (Some(focus_color), 1.5)
        } else {
            (palette.border, palette.border_width)
        };
        if let Some(border_color) = border {
            element = element.border(
                Border::new()
                    .fill(border_color)
                    .width(border_width)
                    .alignment(BorderAlignment::Inner),
            );
        }
        if let Some(shadow) = palette.shadow {
            element = element.shadow(shadow);
        }
        if !enabled() {
            element = element.opacity(0.6);
        }

        let on_press = self.on_press.clone();
        if enabled() {
            element = element
                .on_pointer_down(move |_| pressing.set(true))
                .on_global_pointer_up(move |_| pressing.set(false))
                .on_pointer_over(move |_| hovering.set(true))
                .on_pointer_out(move |_| {
                    hovering.set(false);
                    pressing.set(false);
                })
                .cursor(CursorIcon::Pointer)
                .map(on_press.clone(), |rect, handler| {
                    rect.on_press(move |event: Event<PressEventData>| handler.call(event))
                });
        } else {
            element = element.cursor(CursorIcon::NotAllowed);
        }

        tooltip.attach(element)
    }

    fn render_key(&self) -> DiffKey {
        self.key.clone().or(self.default_key())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn snow_rand_is_deterministic_and_normalized() {
        for index in 0..SNOWFALL_COUNT as u32 {
            for salt in 0..16 {
                let value = snow_rand(index, salt);
                assert!(
                    (0.0..=1.0).contains(&value),
                    "snow_rand({index}, {salt}) = {value}"
                );
                assert_eq!(value, snow_rand(index, salt));
            }
        }
    }

    #[test]
    fn snow_rand_spreads_flakes_across_the_field() {
        let values: std::collections::BTreeSet<u32> = (0..SNOWFALL_COUNT as u32)
            .flat_map(|index| (0..8).map(move |salt| snow_rand(index, salt).to_bits()))
            .collect();
        assert!(values.len() > 500);
    }

    #[test]
    fn smoothstep_clamps_and_eases() {
        assert_eq!(smoothstep(-1.0), 0.0);
        assert_eq!(smoothstep(0.0), 0.0);
        assert_eq!(smoothstep(1.0), 1.0);
        assert_eq!(smoothstep(2.0), 1.0);
        assert!((smoothstep(0.5) - 0.5).abs() < 1e-6);
        assert!(smoothstep(0.25) < 0.25);
        assert!(smoothstep(0.75) > 0.75);
    }
}
