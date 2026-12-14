use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};

pub const PAPER: Color32 = Color32::from_rgb(0xE6, 0xEF, 0xE1);
pub const PAPER_DEEP: Color32 = Color32::from_rgb(0xD9, 0xE5, 0xD3);
pub const PANEL: Color32 = Color32::from_rgb(0xF2, 0xF6, 0xEF);
pub const GRID: Color32 = Color32::from_rgb(0xB7, 0xCD, 0xB0);
pub const GRID_FAINT: Color32 = Color32::from_rgb(0xD3, 0xE2, 0xCD);
pub const GRAPHITE: Color32 = Color32::from_rgb(0x2A, 0x2E, 0x29);
pub const GRAPHITE_SOFT: Color32 = Color32::from_rgb(0x5E, 0x66, 0x5C);
pub const MUTED: Color32 = Color32::from_rgb(0x7D, 0x87, 0x7A);
pub const TENSION: Color32 = Color32::from_rgb(0x24, 0x57, 0xC5);
pub const COMPRESSION: Color32 = Color32::from_rgb(0xC9, 0x3A, 0x2B);
pub const SAFETY: Color32 = Color32::from_rgb(0xF0, 0x7A, 0x1A);
pub const SAFETY_DEEP: Color32 = Color32::from_rgb(0xD5, 0x63, 0x0B);
pub const LINK: Color32 = Color32::from_rgb(0x9A, 0x45, 0x08);
pub const EARTH: Color32 = Color32::from_rgb(0xC9, 0xD3, 0xBF);
pub const CONCRETE: Color32 = Color32::from_rgb(0xB9, 0xBF, 0xB4);
pub const WATER: Color32 = Color32::from_rgb(0xBF, 0xD9, 0xD8);
pub const WATER_LINE: Color32 = Color32::from_rgb(0x6F, 0x9F, 0xA3);
pub const PASS: Color32 = Color32::from_rgb(0x2F, 0x7D, 0x4A);
pub const MARKING: Color32 = Color32::from_rgb(0xB0, 0x24, 0x7E);
pub const MARKING_HALO: Color32 = Color32::from_rgba_premultiplied(0x4F, 0x10, 0x39, 0x48);
pub const MARKING_WASH: Color32 = Color32::from_rgba_premultiplied(0x0E, 0x03, 0x0A, 0x14);
pub const MARKING_HATCH: Color32 = Color32::from_rgba_premultiplied(0x4F, 0x10, 0x39, 0x48);

pub const BOLD: &str = "semibold";
pub const MONO_BOLD: &str = "mono-semibold";

pub fn install(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::empty();
    let faces: [(&str, &'static [u8]); 4] = [
        (
            "noto",
            include_bytes!("../assets/fonts/NotoSansTC-Regular.ttf"),
        ),
        (
            "noto-semibold",
            include_bytes!("../assets/fonts/NotoSansTC-SemiBold.ttf"),
        ),
        (
            "mono",
            include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
        ),
        (
            "mono-semibold",
            include_bytes!("../assets/fonts/JetBrainsMono-SemiBold.ttf"),
        ),
    ];
    for (name, bytes) in faces {
        fonts
            .font_data
            .insert(name.to_owned(), Arc::new(FontData::from_static(bytes)));
    }
    let family = |names: &[&str]| names.iter().map(|s| s.to_string()).collect::<Vec<_>>();
    fonts
        .families
        .insert(FontFamily::Proportional, family(&["noto", "mono"]));
    fonts
        .families
        .insert(FontFamily::Monospace, family(&["mono", "noto"]));
    fonts.families.insert(
        FontFamily::Name(BOLD.into()),
        family(&["noto-semibold", "mono-semibold"]),
    );
    fonts.families.insert(
        FontFamily::Name(MONO_BOLD.into()),
        family(&["mono-semibold", "noto-semibold"]),
    );
    ctx.set_fonts(fonts);

    ctx.set_theme(egui::Theme::Light);
    ctx.all_styles_mut(|style| {
        style.text_styles = [
            (
                TextStyle::Heading,
                FontId::new(18.0, FontFamily::Name(BOLD.into())),
            ),
            (TextStyle::Body, FontId::new(14.0, FontFamily::Proportional)),
            (
                TextStyle::Button,
                FontId::new(14.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Small,
                FontId::new(12.0, FontFamily::Proportional),
            ),
            (
                TextStyle::Monospace,
                FontId::new(13.0, FontFamily::Monospace),
            ),
        ]
        .into();
        style.spacing.item_spacing = egui::vec2(8.0, 4.0);
        style.spacing.button_padding = egui::vec2(8.0, 3.0);
        style.spacing.interact_size.y = 24.0;
        style.interaction.tooltip_delay = 0.35;

        let v = &mut style.visuals;
        *v = egui::Visuals::light();
        v.panel_fill = PANEL;
        v.window_fill = PANEL;
        v.extreme_bg_color = Color32::WHITE;
        v.faint_bg_color = PAPER;
        v.override_text_color = Some(GRAPHITE);
        v.hyperlink_color = LINK;
        v.selection.bg_fill = Color32::from_rgb(0xCC, 0xDB, 0xC3);
        v.selection.stroke = Stroke::new(1.0, GRAPHITE);
        v.window_stroke = Stroke::new(1.0, GRID);
        v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, GRID);
        v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, GRAPHITE);
        v.widgets.inactive.weak_bg_fill = PAPER;
        v.widgets.inactive.bg_fill = PAPER;
        v.widgets.inactive.bg_stroke = Stroke::new(1.0, GRID);
        v.widgets.inactive.fg_stroke = Stroke::new(1.0, GRAPHITE);
        v.widgets.hovered.weak_bg_fill = PAPER_DEEP;
        v.widgets.hovered.bg_fill = PAPER_DEEP;
        v.widgets.hovered.bg_stroke = Stroke::new(1.0, GRAPHITE_SOFT);
        v.widgets.hovered.fg_stroke = Stroke::new(1.5, GRAPHITE);
        v.widgets.active.weak_bg_fill = GRID;
        v.widgets.active.bg_fill = GRID;
        v.widgets.active.bg_stroke = Stroke::new(1.0, GRAPHITE);
        v.widgets.active.fg_stroke = Stroke::new(1.5, GRAPHITE);
        v.widgets.open.weak_bg_fill = PAPER_DEEP;
        v.widgets.open.bg_stroke = Stroke::new(1.0, GRAPHITE_SOFT);
    });
}

pub fn bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(BOLD.into()))
}

pub fn mono(size: f32) -> FontId {
    FontId::new(size, FontFamily::Monospace)
}

pub fn mono_bold(size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(MONO_BOLD.into()))
}

pub fn body(size: f32) -> FontId {
    FontId::new(size, FontFamily::Proportional)
}

pub fn force_color(force: f64) -> Color32 {
    if force >= 0.0 { TENSION } else { COMPRESSION }
}

pub fn mix(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgb(l(a.r(), b.r()), l(a.g(), b.g()), l(a.b(), b.b()))
}

pub fn money(v: f64) -> String {
    let n = v.round() as i64;
    let s = n.abs().to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    format!("{}${out}", if n < 0 { "-" } else { "" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn money_groups_thousands() {
        assert_eq!(money(0.0), "$0");
        assert_eq!(money(999.4), "$999");
        assert_eq!(money(1234567.0), "$1,234,567");
        assert_eq!(money(-1000.0), "-$1,000");
    }

    fn source_chars(dir: &std::path::Path, out: &mut std::collections::BTreeSet<char>) {
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                source_chars(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                let text = std::fs::read_to_string(&path).unwrap();
                out.extend(text.chars().filter(|c| !c.is_ascii()));
            }
        }
    }

    #[test]
    fn embedded_fonts_cover_every_character_the_ui_can_show() {
        let ctx = egui::Context::default();
        install(&ctx);
        let crates = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut chars = std::collections::BTreeSet::new();
        source_chars(&crates, &mut chars);
        chars.extend((0x20u8..0x7f).map(char::from));
        for family in [
            FontFamily::Proportional,
            FontFamily::Monospace,
            FontFamily::Name(BOLD.into()),
            FontFamily::Name(MONO_BOLD.into()),
        ] {
            let missing: String = ctx.fonts_mut(|f| {
                let id = FontId::new(14.0, family.clone());
                chars.iter().filter(|&&c| !f.has_glyph(&id, c)).collect()
            });
            assert!(
                missing.is_empty(),
                "{family:?} lacks {missing:?}; run `make fonts`"
            );
        }
    }
}
