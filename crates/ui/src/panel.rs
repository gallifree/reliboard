//! The settings, right in the keyboard: no separate application to open.

use egui::{Align, Color32, CornerRadius, FontId, Layout, Rect, Sense, StrokeKind, Ui, vec2};
use keyboard_core::{Language, LayoutKind, Settings, Theme};

use crate::keyboard::{Keyboard, Status};
use crate::theme::Palette;

pub(crate) fn show(keyboard: &mut Keyboard, ui: &mut Ui, palette: &Palette) {
    if keyboard.dictionaries_open {
        dictionaries(keyboard, ui, palette);
        return;
    }
    let mut settings = keyboard.settings().clone();
    let mut close = false;
    let area = ui.max_rect().shrink2(vec2(14.0, 8.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        // Five rows and a title share the height, whatever it is.
        let row = (area.height() / 6.0).min(46.0);
        labelled(
            ui,
            row,
            |ui| ui.label(font("Réglages", 18.0)),
            |ui| {
                close = pill(ui, "OK", true, palette);
                if keyboard.can_download && pill(ui, "Dictionnaires", false, palette) {
                    keyboard.dictionaries_open = true;
                }
            },
        );
        choice(
            ui,
            row,
            "Disposition",
            &mut settings.layout,
            palette,
            &[(LayoutKind::Azerty, "AZERTY"), (LayoutKind::Qwerty, "QWERTY")],
        );
        choice(
            ui,
            row,
            "Thème",
            &mut settings.theme,
            palette,
            &[(Theme::System, "Auto"), (Theme::Light, "Clair"), (Theme::Dark, "Sombre")],
        );
        height(ui, row, keyboard, &mut settings, palette);
        toggle(ui, row, "Correction automatique", &mut settings.autocorrect, palette);
        toggle(ui, row, "Vibration", &mut settings.vibration, palette);
    });
    keyboard.change_settings(settings);
    if close {
        keyboard.panel_open = false;
    }
}

/// One row per language, to download its dictionary then to write with it.
fn dictionaries(keyboard: &mut Keyboard, ui: &mut Ui, palette: &Palette) {
    let mut settings = keyboard.settings().clone();
    let area = ui.max_rect().shrink2(vec2(14.0, 8.0));
    ui.scope_builder(egui::UiBuilder::new().max_rect(area), |ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 0.0);
        let row = (area.height() / 6.0).min(46.0);
        labelled(
            ui,
            row,
            |ui| ui.label(font("Dictionnaires", 18.0)),
            |ui| {
                if pill(ui, "Retour", true, palette) {
                    keyboard.dictionaries_open = false;
                }
            },
        );
        // Fingers come as a mouse, which does not scroll by dragging on its own.
        let list = egui::ScrollArea::vertical().scroll_source(egui::scroll_area::ScrollSource::ALL);
        list.show(ui, |ui| {
            for language in Language::ALL {
                labelled(
                    ui,
                    row,
                    |ui| ui.label(font(language.name(), 15.0)),
                    |ui| match keyboard.status(language) {
                        Status::Installed => {
                            let used = settings.language == language;
                            if pill(ui, if used { "Utilisé" } else { "Utiliser" }, used, palette) {
                                settings.language = language;
                            }
                        }
                        Status::Downloading => {
                            ui.label(font("Téléchargement…", 14.0).color(palette.faint));
                        }
                        status => {
                            if pill(ui, "Télécharger", false, palette) {
                                keyboard.request_download(language);
                            }
                            if status == Status::Failed {
                                ui.label(font("Échec", 14.0).color(palette.faint));
                            }
                        }
                    },
                );
            }
        });
    });
    keyboard.change_settings(settings);
}

fn font(text: &str, size: f32) -> egui::RichText {
    egui::RichText::new(text).font(FontId::proportional(size))
}

/// A name on the left, a control on the right.
fn labelled<L, R>(
    ui: &mut Ui,
    height: f32,
    left: impl FnOnce(&mut Ui) -> L,
    right: impl FnOnce(&mut Ui) -> R,
) {
    let size = vec2(ui.available_width(), height);
    ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Center), |ui| {
        ui.set_min_height(height);
        left(ui);
        ui.with_layout(Layout::right_to_left(Align::Center), right);
    });
}

fn choice<T: Copy + PartialEq>(
    ui: &mut Ui,
    row: f32,
    name: &str,
    value: &mut T,
    palette: &Palette,
    options: &[(T, &str)],
) {
    labelled(
        ui,
        row,
        |ui| ui.label(font(name, 15.0)),
        |ui| {
            for (option, label) in options.iter().rev() {
                if pill(ui, label, *value == *option, palette) {
                    *value = *option;
                }
            }
        },
    );
}

fn pill(ui: &mut Ui, label: &str, selected: bool, palette: &Palette) -> bool {
    let color = if selected { palette.on_accent } else { palette.text };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), FontId::proportional(14.0), color);
    let height = (ui.available_height() - 6.0).min(36.0);
    let (rect, response) =
        ui.allocate_exact_size(vec2(galley.size().x + 26.0, height), Sense::click());
    let fill = if selected { palette.accent } else { palette.key };
    ui.painter().rect_filled(rect, CornerRadius::same(10), fill);
    ui.painter().galley(rect.center() - galley.size() / 2.0, galley, color);
    response.clicked()
}

fn toggle(ui: &mut Ui, row: f32, name: &str, value: &mut bool, palette: &Palette) {
    labelled(
        ui,
        row,
        |ui| ui.label(font(name, 15.0)),
        |ui| {
            // The visible switch is small: the touch area takes the whole row.
            let (area, response) = ui.allocate_exact_size(vec2(56.0, row), Sense::click());
            if response.clicked() {
                *value = !*value;
            }
            let track = Rect::from_center_size(area.center(), vec2(46.0, 26.0));
            let (fill, knob) = if *value {
                (palette.accent, palette.on_accent)
            } else {
                (palette.special, palette.faint)
            };
            ui.painter().rect_filled(track, CornerRadius::same(13), fill);
            if !*value {
                let border = egui::Stroke::new(1.0, palette.faint);
                ui.painter().rect_stroke(track, CornerRadius::same(13), border, StrokeKind::Inside);
            }
            let side = if *value { 10.0 } else { -10.0 };
            ui.painter().circle_filled(track.center() + vec2(side, 0.0), 8.5, knob);
        },
    );
}

fn height(
    ui: &mut Ui,
    row: f32,
    keyboard: &mut Keyboard,
    settings: &mut Settings,
    palette: &Palette,
) {
    labelled(
        ui,
        row,
        |ui| ui.label(font("Hauteur des touches", 15.0)),
        |ui| {
            let width = (ui.available_width() - 8.0).clamp(60.0, 190.0);
            let (area, response) =
                ui.allocate_exact_size(vec2(width, row), Sense::click_and_drag());
            let track = area.shrink2(vec2(12.0, 0.0));
            let range = Settings::KEY_HEIGHTS;
            let (low, high) = (*range.start(), *range.end());
            if let Some(pointer) = response.interact_pointer_pos() {
                let t = ((pointer.x - track.min.x) / track.width()).clamp(0.0, 1.0);
                keyboard.pending_height = Some((low + t * (high - low)).round());
            }
            let shown = keyboard.pending_height.unwrap_or(settings.key_height);
            if !response.is_pointer_button_down_on()
                && let Some(height) = keyboard.pending_height.take()
            {
                settings.key_height = height;
            }
            let y = track.center().y;
            let x = track.min.x + track.width() * (shown - low) / (high - low);
            let line = |from: f32, to: f32, color: Color32| {
                ui.painter().hline(from..=to, y, egui::Stroke::new(4.0, color));
            };
            line(track.min.x, track.max.x, palette.special);
            line(track.min.x, x, palette.accent);
            ui.painter().circle_filled(egui::pos2(x, y), 10.0, palette.accent);
        },
    );
}
