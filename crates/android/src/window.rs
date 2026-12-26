//! A reference to the native window behind an `android.view.Surface`.

use std::ffi::c_void;
use std::ptr::NonNull;

use jni::Env;
use jni::objects::JObject;

pub struct Window(NonNull<c_void>);

#[cfg(target_os = "android")]
#[link(name = "android")]
unsafe extern "C" {
    fn ANativeWindow_fromSurface(
        env: *mut jni::sys::JNIEnv,
        surface: jni::sys::jobject,
    ) -> *mut c_void;
    fn ANativeWindow_release(window: *mut c_void);
}

impl Window {
    #[cfg(target_os = "android")]
    pub fn from_surface(env: &Env, surface: &JObject) -> Result<Self, &'static str> {
        // SAFETY: both references are valid for the duration of the call.
        let window = unsafe { ANativeWindow_fromSurface(env.get_raw(), surface.as_raw()) };
        NonNull::new(window).map(Self).ok_or("the surface has no native window")
    }

    /// The bridge also builds on a PC, where a JVM can test all the rest.
    #[cfg(not(target_os = "android"))]
    pub fn from_surface(_: &Env, _: &JObject) -> Result<Self, &'static str> {
        Err("there are no surfaces outside of Android")
    }

    pub fn as_ptr(&self) -> *mut c_void {
        self.0.as_ptr()
    }
}

impl Drop for Window {
    fn drop(&mut self) {
        #[cfg(target_os = "android")]
        // SAFETY: `ANativeWindow_fromSurface` gave us this reference.
        unsafe {
            ANativeWindow_release(self.as_ptr());
        }
    }
}
