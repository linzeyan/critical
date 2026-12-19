use std::sync::Arc;

use critical_core::palette;
use egui::{Color32, FontData, FontDefinitions, FontFamily, FontId, Stroke, TextStyle};

const fn c([r, g, b, a]: palette::Rgba) -> Color32 {
    Color32::from_rgba_premultiplied(r, g, b, a)
}

pub const PAPER: Color32 = c(palette::PAPER);
pub const PAPER_DEEP: Color32 = c(palette::PAPER_DEEP);
pub const PANEL: Color32 = c(palette::PANEL);
pub const GRID: Color32 = c(palette::GRID);
pub const GRAPHITE: Color32 = c(palette::GRAPHITE);
pub const GRAPHITE_SOFT: Color32 = c(palette::GRAPHITE_SOFT);
pub const MUTED: Color32 = c(palette::MUTED);
pub const TENSION: Color32 = c(palette::TENSION);
pub const COMPRESSION: Color32 = c(palette::COMPRESSION);
pub const SAFETY: Color32 = c(palette::SAFETY);
pub const SAFETY_DEEP: Color32 = c(palette::SAFETY_DEEP);
pub const LINK: Color32 = c(palette::LINK);
pub const PASS: Color32 = c(palette::PASS);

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

#[cfg(test)]
mod tests {
    use super::*;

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
