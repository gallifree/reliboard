//! OpenGL ES through EGL: the same code draws on an Android surface and, for
//! the screenshots, in memory on a PC.

use std::ffi::c_void;
use std::sync::Arc;

use egui_glow::{Painter, glow};
use khronos_egl as egl;

use crate::Frame;

type Egl = egl::DynamicInstance<egl::EGL1_4>;

#[cfg(target_os = "android")]
const LIBRARY: &str = "libEGL.so";
#[cfg(not(target_os = "android"))]
const LIBRARY: &str = "libEGL.so.1";

pub struct Canvas {
    egl: Egl,
    display: egl::Display,
    config: egl::Config,
    context: egl::Context,
    surface: Option<egl::Surface>,
    painter: Option<Painter>,
}

#[derive(Debug)]
pub struct Error(String);

impl std::fmt::Display for Error {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Error {}

fn failed(what: &'static str) -> impl Fn(egl::Error) -> Error {
    move |error| Error(format!("{what}: {error}"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Window,
    Memory,
}

impl Canvas {
    pub fn new(target: Target) -> Result<Self, Error> {
        // SAFETY: loads the system EGL library, which has no unsound initializer.
        let egl = unsafe { Egl::load_required_from_filename(LIBRARY) }
            .map_err(|error| Error(format!("cannot load {LIBRARY}: {error}")))?;
        // SAFETY: EGL_DEFAULT_DISPLAY is always a valid argument.
        let display = unsafe { egl.get_display(egl::DEFAULT_DISPLAY) }
            .ok_or_else(|| Error("no EGL display".to_owned()))?;
        egl.initialize(display).map_err(failed("eglInitialize"))?;
        let surface = match target {
            Target::Window => egl::WINDOW_BIT,
            Target::Memory => egl::PBUFFER_BIT,
        };
        let attributes = [
            (egl::RED_SIZE, 8),
            (egl::GREEN_SIZE, 8),
            (egl::BLUE_SIZE, 8),
            (egl::ALPHA_SIZE, 8),
            (egl::RENDERABLE_TYPE, egl::OPENGL_ES3_BIT),
            (egl::SURFACE_TYPE, surface),
        ];
        let attributes: Vec<_> =
            attributes.into_iter().flat_map(|(k, v)| [k, v]).chain([egl::NONE]).collect();
        let config = egl
            .choose_first_config(display, &attributes)
            .map_err(failed("eglChooseConfig"))?
            .ok_or_else(|| Error("no suitable EGL configuration".to_owned()))?;
        egl.bind_api(egl::OPENGL_ES_API).map_err(failed("eglBindAPI"))?;
        let context = egl
            .create_context(display, config, None, &[egl::CONTEXT_CLIENT_VERSION, 3, egl::NONE])
            .map_err(failed("eglCreateContext"))?;
        Ok(Self { egl, display, config, context, surface: None, painter: None })
    }

    /// Draws on a window from now on.
    ///
    /// # Safety
    /// `window` must be a valid native window, for as long as it is in use:
    /// until [`Self::detach`], another attachment, or the end of `self`.
    pub unsafe fn attach_window(&mut self, window: *mut c_void) -> Result<(), Error> {
        self.detach();
        // SAFETY: guaranteed by the caller.
        let surface =
            unsafe { self.egl.create_window_surface(self.display, self.config, window, None) }
                .map_err(failed("eglCreateWindowSurface"))?;
        self.attach(surface)
    }

    /// Draws in memory from now on.
    pub fn attach_memory(&mut self, width: u32, height: u32) -> Result<(), Error> {
        self.detach();
        let size = [egl::WIDTH, width as i32, egl::HEIGHT, height as i32, egl::NONE];
        let surface = self
            .egl
            .create_pbuffer_surface(self.display, self.config, &size)
            .map_err(failed("eglCreatePbufferSurface"))?;
        self.attach(surface)
    }

    fn attach(&mut self, surface: egl::Surface) -> Result<(), Error> {
        self.surface = Some(surface);
        self.make_current()?;
        if self.painter.is_none() {
            // The context outlives the surfaces, and the textures with it: the
            // painter is only made once.
            //
            // SAFETY: the context is current, and `Canvas` keeps it alive.
            let gl = unsafe {
                glow::Context::from_loader_function(|name| {
                    self.egl
                        .get_proc_address(name)
                        .map_or(std::ptr::null(), |function| function as *const c_void)
                })
            };
            let painter = Painter::new(Arc::new(gl), "", None, false)
                .map_err(|error| Error(format!("cannot set OpenGL up: {error}")))?;
            self.painter = Some(painter);
        }
        Ok(())
    }

    fn make_current(&self) -> Result<(), Error> {
        self.egl
            .make_current(self.display, self.surface, self.surface, Some(self.context))
            .map_err(failed("eglMakeCurrent"))
    }

    pub fn detach(&mut self) {
        if let Some(surface) = self.surface.take() {
            // Nothing can be done about a failure here: the surface is gone.
            let _ = self.egl.make_current(self.display, None, None, None);
            let _ = self.egl.destroy_surface(self.display, surface);
        }
    }

    pub fn is_attached(&self) -> bool {
        self.surface.is_some()
    }

    pub fn draw(&mut self, frame: Frame) -> Result<(), Error> {
        let (Some(surface), Some(painter)) = (self.surface, &mut self.painter) else {
            return Ok(());
        };
        frame.paint(painter);
        self.egl.swap_buffers(self.display, surface).map_err(failed("eglSwapBuffers"))
    }

    /// Draws in memory and returns the pixels, row by row from the top.
    pub fn capture(&mut self, frame: Frame) -> Vec<u8> {
        let size = frame.size;
        let Some(painter) = &mut self.painter else { return Vec::new() };
        frame.paint(painter);
        painter.read_screen_rgba(size).as_raw().to_vec()
    }
}

impl Drop for Canvas {
    fn drop(&mut self) {
        if let Some(mut painter) = self.painter.take()
            && self.surface.is_some()
        {
            painter.destroy();
        }
        self.detach();
        let _ = self.egl.destroy_context(self.display, self.context);
    }
}
