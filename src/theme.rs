use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub bg: Color32,
    pub side: Color32,
    pub bar: Color32,
    pub card: Color32,
    pub fill: Color32,
    pub sep: Color32,
    pub label: Color32,
    pub label2: Color32,
    pub label3: Color32,
    pub accent: Color32,
    pub hover: Color32,
    pub sel: Color32,
    pub seg: Color32,
}

pub const DARK: Palette = Palette {
    dark: true,
    bg: Color32::from_rgb(0x1C, 0x1C, 0x1E),
    side: Color32::from_rgb(0x16, 0x16, 0x18),
    bar: Color32::from_rgb(0x24, 0x24, 0x26),
    card: Color32::from_rgb(0x2C, 0x2C, 0x2E),
    fill: Color32::from_rgba_unmultiplied_const(120, 120, 128, 80),
    sep: Color32::from_rgba_unmultiplied_const(255, 255, 255, 28),
    label: Color32::WHITE,
    label2: Color32::from_rgba_unmultiplied_const(235, 235, 245, 153),
    label3: Color32::from_rgba_unmultiplied_const(235, 235, 245, 77),
    accent: Color32::from_rgb(0xFA, 0x23, 0x3B),
    hover: Color32::from_rgba_unmultiplied_const(255, 255, 255, 20),
    sel: Color32::from_rgba_unmultiplied_const(255, 255, 255, 34),
    seg: Color32::from_rgb(0x63, 0x63, 0x66),
};

pub const LIGHT: Palette = Palette {
    dark: false,
    bg: Color32::WHITE,
    side: Color32::from_rgb(0xF2, 0xF2, 0xF7),
    bar: Color32::from_rgb(0xF7, 0xF7, 0xF9),
    card: Color32::from_rgb(0xF2, 0xF2, 0xF7),
    fill: Color32::from_rgba_unmultiplied_const(120, 120, 128, 51),
    sep: Color32::from_rgba_unmultiplied_const(60, 60, 67, 46),
    label: Color32::BLACK,
    label2: Color32::from_rgba_unmultiplied_const(60, 60, 67, 153),
    label3: Color32::from_rgba_unmultiplied_const(60, 60, 67, 77),
    accent: Color32::from_rgb(0xFA, 0x2D, 0x48),
    hover: Color32::from_rgba_unmultiplied_const(0, 0, 0, 14),
    sel: Color32::from_rgba_unmultiplied_const(0, 0, 0, 24),
    seg: Color32::WHITE,
};

pub const SIDEW: f32 = 232.0;
pub const BARH: f32 = 84.0;

pub mod icons {
    pub const PLAY: &str = "\u{E768}";
    pub const PAUSE: &str = "\u{E769}";
    pub const NEXT: &str = "\u{E893}";
    pub const PREV: &str = "\u{E892}";
    pub const SHUFFLE: &str = "\u{E8B1}";
    pub const REP: &str = "\u{E8EE}";
    pub const REP1: &str = "\u{E8ED}";
    pub const VOL: &str = "\u{E767}";
    pub const MUTE: &str = "\u{E74F}";
    pub const NOTE: &str = "\u{E8D6}";
    pub const SEARCH: &str = "\u{E721}";
    pub const GEAR: &str = "\u{E713}";
    pub const ADD: &str = "\u{E710}";
    pub const FULL: &str = "\u{E740}";
    pub const BACK: &str = "\u{E73F}";
    pub const ALBUM: &str = "\u{E93C}";
    pub const PIC: &str = "\u{E8B9}";
}

pub fn font_family_ui() -> FontFamily {
    FontFamily::Name("UI".into())
}
pub fn font_family_semibold() -> FontFamily {
    FontFamily::Name("UI_SEMIBOLD".into())
}
pub fn font_family_bold() -> FontFamily {
    FontFamily::Name("UI_BOLD".into())
}
pub fn font_family_icons() -> FontFamily {
    FontFamily::Name("ICONS".into())
}

fn read_font(paths: &[&str]) -> Option<Vec<u8>> {
    for p in paths {
        if let Ok(b) = std::fs::read(p) {
            return Some(b);
        }
    }
    None
}

pub fn install_fonts(ctx: &egui::Context) {
    let mut fonts = FontDefinitions::default();

    let win = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let fonts_dir = format!("{win}\\Fonts");

    let ui_paths = [
        format!("{fonts_dir}\\segoeui.ttf"),
        format!("{fonts_dir}\\SegoeUI.ttf"),
    ];
    let sb_paths = [
        format!("{fonts_dir}\\seguisb.ttf"),
        format!("{fonts_dir}\\SegUISB.ttf"),
    ];
    let b_paths = [
        format!("{fonts_dir}\\segoeuib.ttf"),
        format!("{fonts_dir}\\SegoeUIB.ttf"),
    ];
    let icon_paths = [
        format!("{fonts_dir}\\SegoeIcons.ttf"),
        format!("{fonts_dir}\\segmdl2.ttf"),
    ];

    let ui_refs: Vec<&str> = ui_paths.iter().map(|s| s.as_str()).collect();
    let sb_refs: Vec<&str> = sb_paths.iter().map(|s| s.as_str()).collect();
    let b_refs: Vec<&str> = b_paths.iter().map(|s| s.as_str()).collect();
    let icon_refs: Vec<&str> = icon_paths.iter().map(|s| s.as_str()).collect();

    if let Some(bytes) = read_font(&ui_refs) {
        fonts.font_data.insert("segoeui".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(font_family_ui(), vec!["segoeui".into()]);
        fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "segoeui".into());
    }
    if let Some(bytes) = read_font(&sb_refs) {
        fonts.font_data.insert("seguisb".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(font_family_semibold(), vec!["seguisb".into()]);
    } else {
        fonts.families.insert(font_family_semibold(), vec!["segoeui".into()]);
    }
    if let Some(bytes) = read_font(&b_refs) {
        fonts.font_data.insert("segoeuib".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(font_family_bold(), vec!["segoeuib".into()]);
    } else {
        fonts.families.insert(font_family_bold(), vec!["segoeui".into()]);
    }
    if let Some(bytes) = read_font(&icon_refs) {
        fonts.font_data.insert("icons".into(), Arc::new(FontData::from_owned(bytes)));
        fonts.families.insert(font_family_icons(), vec!["icons".into()]);
    }

    ctx.set_fonts(fonts);
}

pub fn style(ctx: &egui::Context, pal: Palette) {
    let mut style = (*ctx.style_of(if pal.dark { egui::Theme::Dark } else { egui::Theme::Light })).clone();
    style.visuals.dark_mode = pal.dark;
    style.visuals.override_text_color = Some(pal.label);
    style.visuals.panel_fill = pal.bg;
    style.visuals.window_fill = pal.card;
    style.visuals.window_stroke = egui::Stroke::new(1.0, pal.sep);
    style.visuals.extreme_bg_color = pal.fill;
    style.visuals.faint_bg_color = pal.fill;
    style.visuals.code_bg_color = pal.card;
    style.visuals.hyperlink_color = pal.accent;
    style.visuals.selection.bg_fill = pal.accent;
    style.visuals.selection.stroke = egui::Stroke::new(1.0, pal.accent);
    style.visuals.widgets.noninteractive.fg_stroke = egui::Stroke::new(1.0, pal.label);
    style.visuals.widgets.inactive.fg_stroke = egui::Stroke::new(1.0, pal.label);
    style.visuals.widgets.hovered.fg_stroke = egui::Stroke::new(1.0, pal.label);
    style.visuals.widgets.active.fg_stroke = egui::Stroke::new(1.0, pal.label);
    style.visuals.widgets.open.fg_stroke = egui::Stroke::new(1.0, pal.label);
    style.visuals.widgets.inactive.weak_bg_fill = pal.fill;
    style.visuals.widgets.inactive.bg_fill = pal.fill;
    style.visuals.widgets.hovered.weak_bg_fill = pal.hover;
    style.visuals.widgets.hovered.bg_fill = pal.hover;
    style.visuals.widgets.active.weak_bg_fill = pal.sel;
    style.visuals.widgets.active.bg_fill = pal.fill;
    style.visuals.widgets.open.weak_bg_fill = pal.card;
    style.visuals.widgets.open.bg_fill = pal.fill;
    style.visuals.widgets.noninteractive.bg_stroke = egui::Stroke::new(1.0, pal.sep);
    style.spacing.item_spacing = egui::vec2(8.0, 8.0);
    ctx.set_style_of(egui::Theme::Dark, style.clone()); ctx.set_style_of(egui::Theme::Light, style);
}
