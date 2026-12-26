//! Draws the keyboard in a few states, without a phone or even a window.
//!
//! `EGL_PLATFORM=surfaceless cargo run -p keyboard-ui --example screenshot -- <directory>`

use keyboard_ui::core::{Dictionary, FieldKind, Page, Settings, dictionary::fold};
use keyboard_ui::{
    EnterIcon, FRENCH, Phase, Shell,
    gl::{Canvas, Target},
};

const SCALE: f32 = 2.625;
const WIDTH: u32 = 1080;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let directory = std::env::args().nth(1).unwrap_or_else(|| ".".to_owned());
    std::fs::create_dir_all(&directory)?;
    let mut canvas = Canvas::new(Target::Memory)?;
    for dark in [false, true] {
        let mut shell = Shell::new(Dictionary::parse(FRENCH), Settings::default());
        shell.keyboard.can_download = true;
        shell.set_scale(SCALE);
        shell.set_system_theme(dark, None);
        shell.keyboard.start(FieldKind::Text, Page::Letters, EnterIcon::NewLine, "", true);
        let mut scene = Scene { shell, now: 0.0, directory: &directory, dark };
        scene.save(&mut canvas, "empty")?;

        for letter in "bonjiur".chars() {
            scene.tap(scene.letter(letter));
        }
        scene.save(&mut canvas, "typing")?;

        let e = scene.letter('e');
        scene.touch(Phase::Down, e);
        scene.save(&mut canvas, "pressed")?;
        scene.now += 0.4;
        scene.save(&mut canvas, "popup")?;
        scene.touch(Phase::Cancel, e);

        scene.glide("clavier");
        scene.save(&mut canvas, "glide")?;

        scene.shell.keyboard.start(FieldKind::Text, Page::Symbols, EnterIcon::Search, "", true);
        scene.save(&mut canvas, "symbols")?;
        scene.shell.keyboard.start(FieldKind::Text, Page::Letters, EnterIcon::Send, "ok ", true);
        scene.tap((20.0, 20.0));
        scene.save(&mut canvas, "settings")?;
        scene.tap((290.0, 30.0));
        scene.save(&mut canvas, "dictionaries")?;
    }
    Ok(())
}

struct Scene<'a> {
    shell: Shell,
    now: f64,
    directory: &'a str,
    dark: bool,
}

impl Scene<'_> {
    fn letter(&self, c: char) -> (f32, f32) {
        let center = self.shell.keyboard.letter_center(c);
        (center.x, center.y)
    }

    fn touch(&mut self, phase: Phase, (x, y): (f32, f32)) {
        self.now += 0.01;
        self.shell.touch(0, phase, x * SCALE, y * SCALE, self.now);
    }

    fn tap(&mut self, position: (f32, f32)) {
        self.touch(Phase::Down, position);
        self.touch(Phase::Up, position);
    }

    /// Glides over a word without lifting the finger.
    fn glide(&mut self, word: &str) {
        let keys = fold(word);
        let stops: Vec<_> = keys.iter().map(|k| self.letter((b'a' + k) as char)).collect();
        self.touch(Phase::Down, stops[0]);
        for pair in stops.windows(2) {
            for step in 1..=12 {
                let t = step as f32 / 12.0;
                let x = pair[0].0 + (pair[1].0 - pair[0].0) * t;
                let y = pair[0].1 + (pair[1].1 - pair[0].1) * t;
                self.touch(Phase::Move, (x, y));
            }
        }
    }

    fn save(&mut self, canvas: &mut Canvas, name: &str) -> Result<(), Box<dyn std::error::Error>> {
        let height = self.shell.height();
        canvas.attach_memory(WIDTH, height)?;
        // The first frame may only load the font.
        for _ in 0..2 {
            let frame = self.shell.frame(WIDTH, height, self.now);
            let pixels = canvas.capture(frame);
            let theme = if self.dark { "dark" } else { "light" };
            let file = std::fs::File::create(format!("{}/{name}-{theme}.png", self.directory))?;
            let mut encoder = png::Encoder::new(file, WIDTH, height);
            encoder.set_color(png::ColorType::Rgba);
            encoder.set_depth(png::BitDepth::Eight);
            encoder.write_header()?.write_image_data(&pixels)?;
        }
        Ok(())
    }
}
