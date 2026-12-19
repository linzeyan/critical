use std::borrow::Cow;

use critical_core::palette::{self, Rgba};
use gpui::{App, Hsla, Rgba as GpuiRgba, px};
use gpui_component::Theme;

pub const SANS: &str = "Noto Sans TC";
pub const MONO: &str = "JetBrains Mono";

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../app/assets/fonts/NotoSansTC-Regular.ttf"),
    include_bytes!("../../app/assets/fonts/NotoSansTC-SemiBold.ttf"),
    include_bytes!("../../app/assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../app/assets/fonts/JetBrainsMono-SemiBold.ttf"),
];

pub fn color([r, g, b, a]: Rgba) -> Hsla {
    if a == 0 {
        return Hsla::transparent_black();
    }
    let alpha = a as f32 / 255.0;
    let channel = |v: u8| (v as f32 / 255.0 / alpha).min(1.0);
    GpuiRgba {
        r: channel(r),
        g: channel(g),
        b: channel(b),
        a: alpha,
    }
    .into()
}

pub fn install(cx: &mut App) {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect())
        .expect("the embedded fonts load");
    Theme::update(cx, |t| {
        t.font_family = SANS.into();
        t.mono_font_family = MONO.into();
        t.font_size = px(14.);
        t.radius = px(4.);
        t.radius_lg = px(10.);
        t.shadow = true;
        let c = &mut t.colors;
        c.background = color(palette::PANEL);
        c.foreground = color(palette::GRAPHITE);
        c.border = color(palette::GRID);
        c.input = color(palette::GRID);
        c.ring = color(palette::GRAPHITE_SOFT);
        c.muted = color(palette::PAPER);
        c.muted_foreground = color(palette::MUTED);
        c.accent = color(palette::PAPER_DEEP);
        c.accent_foreground = color(palette::GRAPHITE);
        c.secondary = color(palette::PAPER);
        c.secondary_hover = color(palette::PAPER_DEEP);
        c.secondary_active = color(palette::SELECTION);
        c.secondary_foreground = color(palette::GRAPHITE);
        c.button = color(palette::PAPER);
        c.button_hover = color(palette::PAPER_DEEP);
        c.button_active = color(palette::SELECTION);
        c.button_foreground = color(palette::GRAPHITE);
        c.primary = color(palette::GRAPHITE);
        c.primary_hover = color(palette::GRAPHITE_SOFT);
        c.primary_active = color(palette::GRAPHITE);
        c.primary_foreground = color(palette::WHITE);
        c.button_primary = color(palette::SAFETY);
        c.button_primary_hover = color(palette::SAFETY_DEEP);
        c.button_primary_active = color(palette::SAFETY_DEEP);
        c.button_primary_foreground = color(palette::GRAPHITE);
        c.popover = color(palette::WHITE);
        c.popover_foreground = color(palette::GRAPHITE);
        c.selection = color(palette::SELECTION);
        c.caret = color(palette::GRAPHITE);
        c.slider_bar = color(palette::GRID);
        c.slider_thumb = color(palette::GRAPHITE);
        c.list_hover = color(palette::PAPER_DEEP);
        c.list_active = color(palette::SELECTION);
        c.danger = color(palette::COMPRESSION);
        c.overlay = color(palette::black_alpha(60));
    });
}
