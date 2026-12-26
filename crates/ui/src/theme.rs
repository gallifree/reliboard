//! Colors and font.

use std::sync::Arc;

use egui::{Color32, FontData, FontDefinitions, FontFamily};

#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub dark: bool,
    pub background: Color32,
    pub key: Color32,
    /// Shift, backspace and the other keys that do not write anything.
    pub special: Color32,
    pub pressed: Color32,
    pub text: Color32,
    /// Hints in the corner of the keys, suggestions that are not selected.
    pub faint: Color32,
    pub accent: Color32,
    pub on_accent: Color32,
}

impl Palette {
    pub fn new(dark: bool, accent: Option<Color32>) -> Self {
        let rgb = Color32::from_rgb;
        let accent = accent.unwrap_or(if dark { rgb(138, 180, 248) } else { rgb(26, 95, 210) });
        if dark {
            Self {
                dark,
                background: rgb(23, 25, 29),
                key: rgb(48, 52, 59),
                special: rgb(34, 37, 43),
                pressed: rgb(74, 80, 90),
                text: rgb(240, 242, 246),
                faint: rgb(158, 165, 176),
                accent,
                on_accent: rgb(16, 20, 28),
            }
        } else {
            Self {
                dark,
                background: rgb(229, 232, 238),
                key: rgb(255, 255, 255),
                special: rgb(206, 211, 221),
                pressed: rgb(186, 193, 206),
                text: rgb(24, 27, 33),
                faint: rgb(94, 101, 114),
                accent,
                on_accent: Color32::WHITE,
            }
        }
    }
}

pub fn install_fonts(context: &egui::Context) {
    let font = FontData::from_static(include_bytes!("../../../assets/Inter-Medium.ttf"));
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert("Inter".to_owned(), Arc::new(font));
    for family in [FontFamily::Proportional, FontFamily::Monospace] {
        fonts.families.insert(family, vec!["Inter".to_owned()]);
    }
    context.set_fonts(fonts);
}

/// Colors of the egui widgets, which are only used in the settings panel.
pub fn apply(context: &egui::Context, palette: &Palette) {
    let theme = if palette.dark { egui::Theme::Dark } else { egui::Theme::Light };
    context.set_theme(theme);
    let mut visuals = theme.default_visuals();
    visuals.override_text_color = Some(palette.text);
    visuals.selection.bg_fill = palette.accent;
    context.set_visuals_of(theme, visuals);
}
