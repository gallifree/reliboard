//! The native side of `Native.kt`. The two files must be changed together.
//!
//! Every call comes from the main thread of the application, with the handle
//! that `create` returned. Errors and panics become Java exceptions.

mod window;

use egui::Color32;
use jni::objects::{JObject, JString};
use jni::sys::{jboolean, jdouble, jfloat, jint, jlong};
use jni::{Env, EnvUnowned, errors::ThrowRuntimeExAndDefault};
use keyboard_ui::core::{Dictionary, Edit, FieldKind, Language, Page, Settings};
use keyboard_ui::gl::{Canvas, Target};
use keyboard_ui::{EnterIcon, Phase, Shell};
use window::Window;

type Result<T> = std::result::Result<T, Failure>;

/// Anything that goes wrong: Java only needs the message, for the log.
#[derive(Debug)]
struct Failure(String);

impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Failure {}

impl From<jni::errors::Error> for Failure {
    fn from(error: jni::errors::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<keyboard_ui::gl::Error> for Failure {
    fn from(error: keyboard_ui::gl::Error) -> Self {
        Self(error.to_string())
    }
}

impl From<&str> for Failure {
    fn from(message: &str) -> Self {
        Self(message.to_owned())
    }
}

struct State {
    shell: Shell,
    /// Dropped before the window it draws on.
    canvas: Option<Canvas>,
    window: Option<Window>,
}

impl State {
    fn show_on(&mut self, window: Option<Window>) -> Result<()> {
        if let Some(canvas) = &mut self.canvas {
            canvas.detach();
        }
        self.window = window;
        let Some(window) = &self.window else { return Ok(()) };
        let canvas = match &mut self.canvas {
            Some(canvas) => canvas,
            none => {
                self.shell.forget_textures();
                none.insert(Canvas::new(Target::Window)?)
            }
        };
        // SAFETY: the window is only replaced after `detach`, and declared
        // after the canvas in `State`.
        unsafe { canvas.attach_window(window.as_ptr()) }?;
        Ok(())
    }

    /// Returns how long to wait before the next frame, or -1 for no need.
    fn draw(&mut self, width: u32, height: u32, now: f64) -> Result<f64> {
        let Some(canvas) = self.canvas.as_mut().filter(|canvas| canvas.is_attached()) else {
            return Ok(-1.0);
        };
        let frame = self.shell.frame(width, height, now);
        let redraw_in = frame.redraw_in.unwrap_or(-1.0);
        if let Err(error) = canvas.draw(frame) {
            // The system may take the OpenGL context back: start over once.
            self.canvas = None;
            let window = self.window.take().ok_or(error)?;
            self.show_on(Some(window))?;
            let frame = self.shell.frame(width, height, now);
            if let Some(canvas) = &mut self.canvas {
                canvas.draw(frame)?;
            }
        }
        Ok(redraw_in)
    }
}

/// Runs `body` with the state behind `handle`.
fn with<'local, T: Default>(
    mut env: EnvUnowned<'local>,
    handle: jlong,
    body: impl FnOnce(&mut Env<'local>, &mut State) -> Result<T>,
) -> T {
    env.with_env(|env| -> Result<T> {
        // SAFETY: the handle comes from `create`, it was not given to `destroy`
        // yet, and the main thread is alone in using it.
        let state = unsafe { (handle as *mut State).as_mut() }.ok_or("the keyboard is gone")?;
        body(env, state)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

fn color(argb: jint) -> Color32 {
    let [_, r, g, b] = argb.to_be_bytes();
    Color32::from_rgb(r, g, b)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_create<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    settings: JString<'local>,
) -> jlong {
    env.with_env(|_| -> Result<jlong> {
        let settings = Settings::parse(&settings.to_string());
        let mut shell = Shell::new(Dictionary::new(), settings);
        shell.keyboard.can_download = true;
        Ok(Box::into_raw(Box::new(State { shell, canvas: None, window: None })) as jlong)
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// Code of the language in the settings.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_language<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> JString<'local> {
    with(env, handle, |env, state| {
        Ok(env.new_string(state.shell.keyboard.settings().language.code())?)
    })
}

/// See `Shell::load`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_load<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    dictionary: JString<'local>,
    learned: JString<'local>,
) -> jboolean {
    with(env, handle, |_, state| {
        Ok(state.shell.load(&dictionary.to_string(), &learned.to_string()))
    })
}

/// Code of the language to download, or null.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_download<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> JString<'local> {
    with(env, handle, |env, state| match state.shell.keyboard.take_download() {
        Some(language) => Ok(env.new_string(language.code())?),
        None => Ok(JString::default()),
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_installed<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    language: JString<'local>,
    installed: jboolean,
) {
    with(env, handle, |_, state| {
        // A file from another version may have a language unknown to this one.
        if let Some(language) = Language::from_code(&language.to_string()) {
            state.shell.keyboard.set_installed(language, installed);
        }
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_destroy<'local>(
    mut env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) {
    env.with_env(|_| -> Result<()> {
        if handle != 0 {
            // SAFETY: made by `create`, and the caller forgets it right away.
            drop(unsafe { Box::from_raw(handle as *mut State) });
        }
        Ok(())
    })
    .resolve::<ThrowRuntimeExAndDefault>()
}

/// `density` is in pixels per dp, the colors are 0xAARRGGBB or 0 for none.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_configure<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    density: jfloat,
    dark: jboolean,
    accent_on_light: jint,
    accent_on_dark: jint,
) {
    with(env, handle, |_, state| {
        state.shell.set_scale(density);
        let accents = [accent_on_light, accent_on_dark];
        let accents = accents.iter().all(|&c| c != 0).then(|| accents.map(color));
        state.shell.set_system_theme(dark, accents);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_start<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    kind: jint,
    symbols: jboolean,
    enter: jint,
    before: JString<'local>,
    learning: jboolean,
) {
    with(env, handle, |_, state| {
        let kind = match kind {
            0 => FieldKind::Text,
            1 => FieldKind::Literal,
            _ => FieldKind::Private,
        };
        let enter = match enter {
            1 => EnterIcon::Search,
            2 => EnterIcon::Send,
            3 => EnterIcon::Next,
            4 => EnterIcon::Done,
            _ => EnterIcon::NewLine,
        };
        let page = if symbols { Page::Symbols } else { Page::Letters };
        state.shell.keyboard.start(kind, page, enter, &before.to_string(), learning);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_stop<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) {
    with(env, handle, |_, state| {
        state.shell.keyboard.release_all();
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_sync<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    before: JString<'local>,
) -> jboolean {
    with(env, handle, |_, state| Ok(state.shell.keyboard.editor.sync(&before.to_string())))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_surface<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    surface: JObject<'local>,
) {
    with(env, handle, |env, state| {
        let window =
            if surface.is_null() { None } else { Some(Window::from_surface(env, &surface)?) };
        state.show_on(window)
    })
}

/// `phase` is 0 for down, 1 for move, 2 for up and 3 for cancel.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_touch<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    finger: jint,
    phase: jint,
    x: jfloat,
    y: jfloat,
    seconds: jdouble,
) {
    with(env, handle, |_, state| {
        let phase = match phase {
            0 => Phase::Down,
            1 => Phase::Move,
            2 => Phase::Up,
            _ => Phase::Cancel,
        };
        state.shell.touch(finger as u64, phase, x, y, seconds);
        Ok(())
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_frame<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
    width: jint,
    height: jint,
    seconds: jdouble,
) -> jdouble {
    with(env, handle, |_, state| state.draw(width as u32, height as u32, seconds))
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_height<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jint {
    with(env, handle, |_, state| Ok(state.shell.height() as jint))
}

/// Color behind the keys, 0xAARRGGBB, for the system bar to match.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_background<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jint {
    with(env, handle, |_, state| {
        let [r, g, b, a] = state.shell.palette().background.to_array();
        Ok(jint::from_be_bytes([a, r, g, b]))
    })
}

/// See `Edit::encode` for the format.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_edits<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> JString<'local> {
    with(env, handle, |env, state| {
        let edits = state.shell.keyboard.take_edits();
        Ok(env.new_string(Edit::encode_all(&edits))?)
    })
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_haptic<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> jboolean {
    with(env, handle, |_, state| Ok(state.shell.keyboard.take_haptic()))
}

/// Null if they have not changed since the last call.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_settings<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> JString<'local> {
    with(env, handle, |env, state| match state.shell.keyboard.take_settings() {
        Some(settings) => Ok(env.new_string(settings.serialize())?),
        None => Ok(JString::default()),
    })
}

/// Null if nothing was learned since the last call.
#[unsafe(no_mangle)]
pub extern "system" fn Java_io_github_gallifree_reliboard_Native_learned<'local>(
    env: EnvUnowned<'local>,
    _this: JObject<'local>,
    handle: jlong,
) -> JString<'local> {
    with(env, handle, |env, state| match state.shell.keyboard.editor.dictionary.take_learned() {
        Some(learned) => Ok(env.new_string(learned)?),
        None => Ok(JString::default()),
    })
}
