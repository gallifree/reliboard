//! The keyboard in a web page. The page forwards touches and applies edits.
#![cfg(target_arch = "wasm32")]

use std::sync::Arc;

use egui_glow::{Painter, glow};
use keyboard_ui::core::{Dictionary, Edit, FieldKind, Page, Settings};
use keyboard_ui::{EnterIcon, FRENCH, Phase, Shell};
use wasm_bindgen::prelude::*;
use web_sys::{HtmlCanvasElement, WebGl2RenderingContext};

#[wasm_bindgen]
pub struct WebKeyboard {
    shell: Shell,
    painter: Painter,
}

#[wasm_bindgen]
impl WebKeyboard {
    #[wasm_bindgen(constructor)]
    pub fn new(canvas: &HtmlCanvasElement, settings: &str) -> Result<Self, JsError> {
        let context = canvas
            .get_context("webgl2")
            .ok()
            .flatten()
            .and_then(|context| context.dyn_into::<WebGl2RenderingContext>().ok())
            .ok_or_else(|| JsError::new("WebGL 2 is not available"))?;
        let gl = Arc::new(glow::Context::from_webgl2_context(context));
        let painter = Painter::new(gl, "", None, false)?;
        let mut shell = Shell::new(Dictionary::parse(FRENCH), Settings::parse(settings));
        shell.keyboard.start(FieldKind::Text, Page::Letters, EnterIcon::NewLine, "", true);
        Ok(Self { shell, painter })
    }

    pub fn configure(&mut self, scale: f32, dark: bool) {
        self.shell.set_scale(scale);
        self.shell.set_system_theme(dark, None);
    }

    pub fn height(&self) -> u32 {
        self.shell.height()
    }

    /// `phase` is 0 for down, 1 for move, 2 for up and 3 for cancel.
    pub fn touch(&mut self, finger: i32, phase: u8, x: f32, y: f32, seconds: f64) {
        let phase = match phase {
            0 => Phase::Down,
            1 => Phase::Move,
            2 => Phase::Up,
            _ => Phase::Cancel,
        };
        self.shell.touch(finger as u64, phase, x, y, seconds);
    }

    /// Returns how long to wait before the next frame, or -1 for no need.
    pub fn frame(&mut self, width: u32, height: u32, seconds: f64) -> f64 {
        let frame = self.shell.frame(width, height, seconds);
        let redraw_in = frame.redraw_in.unwrap_or(-1.0);
        frame.paint(&mut self.painter);
        redraw_in
    }

    /// See `Edit::encode` for the format.
    pub fn edits(&mut self) -> String {
        Edit::encode_all(&self.shell.keyboard.take_edits())
    }

    pub fn sync(&mut self, before: &str) -> bool {
        self.shell.keyboard.editor.sync(before)
    }

    pub fn haptic(&mut self) -> bool {
        self.shell.keyboard.take_haptic()
    }

    /// The settings to save, if they changed.
    pub fn settings(&mut self) -> Option<String> {
        self.shell.keyboard.take_settings().map(|settings| settings.serialize())
    }
}
