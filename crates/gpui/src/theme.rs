use std::borrow::Cow;

use critical_core::palette::Rgba;
use gpui::{App, Hsla, Rgba as GpuiRgba};

pub const SANS: &str = "Noto Sans TC";
pub const MONO: &str = "JetBrains Mono";

const FONTS: [&[u8]; 4] = [
    include_bytes!("../../app/assets/fonts/NotoSansTC-Regular.ttf"),
    include_bytes!("../../app/assets/fonts/NotoSansTC-SemiBold.ttf"),
    include_bytes!("../../app/assets/fonts/JetBrainsMono-Regular.ttf"),
    include_bytes!("../../app/assets/fonts/JetBrainsMono-SemiBold.ttf"),
];

pub fn install(cx: &mut App) {
    cx.text_system()
        .add_fonts(FONTS.iter().map(|f| Cow::Borrowed(*f)).collect())
        .expect("the embedded fonts load");
}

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
