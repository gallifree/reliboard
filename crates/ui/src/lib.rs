//! The keyboard itself: touches in, drawings and text edits out.
//!
//! Hosts (Android, the web demo, the screenshot example) only deal with
//! [`Shell`]. They forward touches, call [`Shell::frame`] when it asks for it,
//! and apply the edits.

mod draw;
#[cfg(not(target_arch = "wasm32"))]
pub mod gl;
mod keyboard;
mod panel;
mod theme;

pub use keyboard::{EnterIcon, Keyboard, Phase};
pub use keyboard_core as core;
pub use theme::Palette;

use egui::{Pos2, pos2, vec2};
use egui_glow::Painter;
use keyboard_core::{Dictionary, Language, Settings, Theme};

/// The French dictionary shipped with the keyboard.
pub const FRENCH: &str = include_str!("../../../assets/fr.txt");

/// Owns egui and the keyboard, and converts pixels to points.
pub struct Shell {
    context: egui::Context,
    pub keyboard: Keyboard,
    /// Pixels per density-independent pixel.
    scale: f32,
    system_dark: bool,
    accents: Option<[egui::Color32; 2]>,
}

/// Something ready to be painted.
pub struct Frame {
    primitives: Vec<egui::ClippedPrimitive>,
    textures: egui::TexturesDelta,
    background: egui::Color32,
    size: [u32; 2],
    scale: f32,
    /// When to draw again if nothing happens: `Some(0.0)` for the next frame.
    pub redraw_in: Option<f64>,
}

impl Shell {
    pub fn new(dictionary: Dictionary, settings: Settings) -> Self {
        let context = egui::Context::default();
        theme::install_fonts(&context);
        Self {
            context,
            keyboard: Keyboard::new(dictionary, settings),
            scale: 1.0,
            system_dark: false,
            accents: None,
        }
    }

    /// Loads the dictionary of the language in the settings: `text` is its file,
    /// which French does without. If it is unusable, goes back to French and
    /// returns false: this has to be called again, with what French learned.
    pub fn load(&mut self, text: &str, learned: &str) -> bool {
        let language = self.keyboard.settings().language;
        let text = if language == Language::French { FRENCH } else { text };
        let mut dictionary = Dictionary::parse(text);
        if dictionary.is_empty() {
            self.keyboard.set_installed(language, false);
            let settings = self.keyboard.settings().clone();
            self.keyboard.change_settings(Settings { language: Language::French, ..settings });
            return false;
        }
        dictionary.load_learned(learned);
        self.keyboard.set_dictionary(dictionary);
        true
    }

    /// To be called when the OpenGL context was lost, and its textures with it:
    /// everything will be uploaded again.
    pub fn forget_textures(&mut self) {
        self.context = egui::Context::default();
        theme::install_fonts(&self.context);
    }

    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale;
    }

    /// Theme of the system, with its accent colors for light and dark if any.
    pub fn set_system_theme(&mut self, dark: bool, accents: Option<[egui::Color32; 2]>) {
        self.system_dark = dark;
        self.accents = accents;
    }

    pub fn palette(&self) -> Palette {
        let dark = match self.keyboard.settings().theme {
            Theme::System => self.system_dark,
            Theme::Light => false,
            Theme::Dark => true,
        };
        let accent = self.accents.map(|[light, on_dark]| if dark { on_dark } else { light });
        Palette::new(dark, accent)
    }

    /// Height that the keyboard needs, in pixels.
    pub fn height(&self) -> u32 {
        (self.keyboard.height() * self.scale).round() as u32
    }

    /// `x` and `y` are in pixels, `now` in seconds from any origin.
    pub fn touch(&mut self, id: u64, phase: Phase, x: f32, y: f32, now: f64) {
        self.keyboard.touch(id, phase, pos2(x / self.scale, y / self.scale), now);
    }

    pub fn frame(&mut self, width: u32, height: u32, now: f64) -> Frame {
        let size = vec2(width as f32, height as f32) / self.scale;
        self.keyboard.set_width(size.x);
        self.keyboard.tick(now);

        let palette = self.palette();
        theme::apply(&self.context, &palette);

        let mut input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(Pos2::ZERO, size)),
            time: Some(now),
            events: self.keyboard.take_panel_events(),
            focused: true,
            ..Default::default()
        };
        input.viewports.entry(input.viewport_id).or_default().native_pixels_per_point =
            Some(self.scale);

        let keyboard = &mut self.keyboard;
        let output = self.context.run_ui(input, |ui| keyboard.show(ui, &palette, now));
        let egui_delay = output
            .viewport_output
            .values()
            .map(|viewport| viewport.repaint_delay.as_secs_f64())
            .fold(f64::INFINITY, f64::min);
        let redraw_in = self
            .keyboard
            .next_event_in(now)
            .into_iter()
            .chain((egui_delay < 3600.0).then_some(egui_delay))
            .reduce(f64::min);
        Frame {
            primitives: self.context.tessellate(output.shapes, output.pixels_per_point),
            textures: output.textures_delta,
            background: palette.background,
            size: [width, height],
            scale: output.pixels_per_point,
            redraw_in,
        }
    }
}

impl Frame {
    /// Paints on the current OpenGL framebuffer. Every frame has to be painted:
    /// a frame may carry glyphs that the next ones count on.
    pub fn paint(mut self, painter: &mut Painter) {
        painter.clear(self.size, self.background.to_normalized_gamma_f32());
        painter.paint_and_update_textures(
            self.size,
            self.scale,
            &self.primitives,
            &mut self.textures,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unusable_dictionary_falls_back_to_french() {
        let mut shell = Shell::new(Dictionary::new(), Settings::parse("language=en"));
        assert!(!shell.load("<html>Not found</html>", ""));
        assert_eq!(shell.keyboard.settings().language, Language::French);
        assert!(shell.load("", ""));
        assert!(shell.keyboard.editor.dictionary.find("bonjour").is_some());
        // The settings are saved again, without the missing language.
        assert_eq!(shell.keyboard.take_settings().unwrap().language, Language::French);

        shell.keyboard.change_settings(Settings::parse("language=en"));
        assert!(shell.load("hello\t500\n", "wibbly\t3\n"));
        let dictionary = &shell.keyboard.editor.dictionary;
        assert!(dictionary.find("hello").is_some() && dictionary.find("wibbly").is_some());
        assert!(dictionary.find("bonjour").is_none());
    }

    #[test]
    fn dragging_the_list_of_dictionaries_scrolls_and_a_tap_downloads() {
        let mut shell = Shell::new(Dictionary::new(), Settings::default());
        shell.keyboard.can_download = true;
        shell.keyboard.panel_open = true;
        shell.keyboard.dictionaries_open = true;
        let height = shell.height();
        // The first frame measures the list, the second one makes it draggable.
        for _ in 0..2 {
            shell.frame(400, height, 0.0).textures.clear();
        }
        let mut now = 0.0;
        let mut touch = |shell: &mut Shell, phase, y| {
            now += 0.05;
            shell.touch(0, phase, 330.0, y, now);
            shell.frame(400, height, now).textures.clear();
        };
        let bottom = height as f32 - 30.0;
        touch(&mut shell, Phase::Down, bottom);
        for step in 1..=5 {
            touch(&mut shell, Phase::Move, bottom - 30.0 * step as f32);
        }
        touch(&mut shell, Phase::Up, bottom - 150.0);
        assert_eq!(shell.keyboard.take_download(), None);

        for _ in 0..40 {
            touch(&mut shell, Phase::Cancel, bottom);
        }
        touch(&mut shell, Phase::Down, bottom);
        touch(&mut shell, Phase::Up, bottom);
        // The one that was there before the list moved is at most the fifth.
        let wanted = shell.keyboard.take_download().expect("a language");
        assert!(wanted as usize > 5, "{wanted:?}");
    }
}
