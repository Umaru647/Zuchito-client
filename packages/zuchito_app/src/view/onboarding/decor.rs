//! Ambient light and color helpers shared by the setup wizard.
//!
//! Glows are painted with Skia inside a single callback so the wizard gets soft
//! multi-stop lighting without extra layers or assets, and the same helpers work
//! for the holiday and regular themes.

use freya::engine::prelude::{Paint, SkColor};
use freya::prelude::*;

use crate::theme::{self, colors};

pub(crate) fn is_holiday() -> bool {
    theme::is_christmas(&colors::active_theme())
}

pub(crate) fn mix(a: Color, b: Color, t: f32) -> Color {
    let t = t.clamp(0., 1.);
    let blend = |x: u8, y: u8| (f32::from(x) + (f32::from(y) - f32::from(x)) * t).round() as u8;
    Color::from_rgb(
        blend(a.r(), b.r()),
        blend(a.g(), b.g()),
        blend(a.b(), b.b()),
    )
}

type Spot = (f32, f32, f32, Color, f32);

fn glow_callback(spots: Vec<Spot>) -> RenderCallback {
    RenderCallback::new(move |ctx: &mut FillRenderContext| {
        let RenderTarget::Background { canvas, .. } = &ctx.target else {
            return;
        };
        let (w, h) = (ctx.size.width, ctx.size.height);
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let scale = w.min(h);
        let mut paint = Paint::default();
        paint.set_anti_alias(true);

        const LAYERS: usize = 32;
        for &(fx, fy, reach, color, peak) in &spots {
            let cx = fx * w;
            let cy = fy * h;
            let radius = reach * scale;
            if radius <= 0.0 || peak <= 0.0 {
                continue;
            }
            // Sum of t^2 across the layers is LAYERS/3, so this base accumulates
            // to roughly the peak alpha at the centre with a cubic falloff to the rim.
            let base = peak.clamp(0., 0.95) * 3.0 / LAYERS as f32;
            for layer in (1..=LAYERS).rev() {
                let t = layer as f32 / LAYERS as f32;
                let alpha = (base * t * t * 255.0).round();
                if alpha < 0.5 {
                    continue;
                }
                paint.set_color(SkColor::from(color.with_a(alpha as u8)));
                canvas.draw_circle((cx, cy), radius * t, &paint);
            }
        }
    })
}

pub(crate) fn shell_gradient(holiday: bool, light: bool) -> LinearGradient {
    let page = colors::page();
    let elevated = colors::page_elevated();
    let brand = colors::brand();
    let (start, mid, end) = if holiday {
        if light {
            (
                Color::from_rgb(0xf4, 0xf7, 0xf6),
                Color::from_rgb(0xfb, 0xfc, 0xfc),
                Color::from_rgb(0xec, 0xf1, 0xef),
            )
        } else {
            (
                Color::from_rgb(0x0c, 0x11, 0x10),
                Color::from_rgb(0x0f, 0x16, 0x14),
                Color::from_rgb(0x11, 0x19, 0x17),
            )
        }
    } else if light {
        (page, mix(elevated, brand, 0.05), mix(page, brand, 0.04))
    } else {
        (page, mix(elevated, brand, 0.1), mix(page, brand, 0.05))
    };
    LinearGradient::new()
        .angle(135.)
        .stop((start, 0.))
        .stop((mid, 50.))
        .stop((end, 100.))
}

pub(crate) fn shell_glow(holiday: bool, light: bool) -> Element {
    let brand = colors::brand();
    let spots: Vec<Spot> = if holiday {
        if light {
            vec![
                (0.86, 0.10, 0.62, Color::from_rgb(0xe0, 0x3e, 0x4b), 0.07),
                (0.08, 0.90, 0.66, Color::from_rgb(0xb8, 0x8a, 0x45), 0.05),
            ]
        } else {
            vec![
                (0.86, 0.10, 0.62, Color::from_rgb(0xe0, 0x3e, 0x4b), 0.1),
                (0.08, 0.90, 0.66, Color::from_rgb(0xe6, 0xc1, 0x7a), 0.05),
            ]
        }
    } else if light {
        vec![
            (0.85, 0.12, 0.62, brand, 0.2),
            (0.1, 0.9, 0.66, brand, 0.14),
        ]
    } else {
        vec![
            (0.85, 0.12, 0.62, brand, 0.26),
            (0.1, 0.9, 0.66, brand, 0.16),
        ]
    };
    rect()
        .position(Position::new_absolute().top(0.).left(0.))
        .width(Size::percent(100.))
        .height(Size::percent(100.))
        .interactive(false)
        .background(glow_callback(spots))
        .into_element()
}

pub(crate) fn art_gradient(holiday: bool, light: bool) -> LinearGradient {
    let page = colors::page();
    let elevated = colors::page_elevated();
    let brand = colors::brand();
    let (start, mid, end) = if holiday {
        if light {
            (
                Color::from_rgb(0xf7, 0xf9, 0xf8),
                Color::from_rgb(0xee, 0xf3, 0xf1),
                Color::from_rgb(0xe7, 0xee, 0xeb),
            )
        } else {
            (
                Color::from_rgb(0x15, 0x1f, 0x1c),
                Color::from_rgb(0x10, 0x18, 0x16),
                Color::from_rgb(0x17, 0x23, 0x1f),
            )
        }
    } else if light {
        (mix(elevated, brand, 0.14), elevated, mix(page, brand, 0.07))
    } else {
        (mix(elevated, brand, 0.34), elevated, mix(page, brand, 0.14))
    };
    LinearGradient::new()
        .angle(155.)
        .stop((start, 0.))
        .stop((mid, 52.))
        .stop((end, 100.))
}

pub(crate) fn art_glow(holiday: bool, light: bool) -> Element {
    let brand = colors::brand();
    let spots: Vec<Spot> = if holiday {
        if light {
            vec![
                (0.8, 0.16, 0.74, Color::from_rgb(0xe0, 0x3e, 0x4b), 0.08),
                (0.15, 0.86, 0.72, Color::from_rgb(0xb8, 0x8a, 0x45), 0.06),
            ]
        } else {
            vec![
                (0.8, 0.16, 0.74, Color::from_rgb(0xe0, 0x3e, 0x4b), 0.14),
                (0.15, 0.86, 0.72, Color::from_rgb(0xe6, 0xc1, 0x7a), 0.08),
            ]
        }
    } else if light {
        vec![
            (0.8, 0.16, 0.78, brand, 0.22),
            (0.15, 0.86, 0.72, brand, 0.14),
        ]
    } else {
        vec![
            (0.8, 0.16, 0.78, brand, 0.32),
            (0.15, 0.86, 0.72, brand, 0.2),
        ]
    };
    rect()
        .position(Position::new_absolute().top(0.).left(0.))
        .width(Size::percent(100.))
        .height(Size::percent(100.))
        .interactive(false)
        .background(glow_callback(spots))
        .into_element()
}
