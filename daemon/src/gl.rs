//! EGL: ein gemeinsames Display (`Egl`) und pro Monitor eine Fläche mit eigenem
//! OpenGL-Kontext (`GlSurface`), in die mpv rendert.

use std::ffi::c_void;
use std::rc::Rc;

use anyhow::{anyhow, Result};
use khronos_egl as egl;
use smithay_client_toolkit::reexports::client::{protocol::wl_surface::WlSurface, Proxy};
use tracing::warn;
use wayland_egl::WlEglSurface;

pub type EglApi = egl::DynamicInstance<egl::EGL1_4>;

// EGL-1.5-Konstanten (feste Werte aus der EGL-Spezifikation)
const CONTEXT_MAJOR_VERSION: egl::Int = 0x3098;
const CONTEXT_MINOR_VERSION: egl::Int = 0x30FB;
const CONTEXT_OPENGL_PROFILE_MASK: egl::Int = 0x30FD;
const CONTEXT_OPENGL_CORE_PROFILE_BIT: egl::Int = 0x0001;

/// Das gemeinsame EGL-Display.
pub struct Egl {
    pub api: EglApi,
    pub display: egl::Display,
    pub config: egl::Config,
}

impl Egl {
    pub fn new(wl_display: *mut c_void) -> Result<Rc<Self>> {
        let api = unsafe { EglApi::load_required() }
            .map_err(|e| anyhow!("libEGL konnte nicht geladen werden: {e:?}"))?;

        let display = unsafe { api.get_display(wl_display as egl::NativeDisplayType) }
            .ok_or_else(|| anyhow!("eglGetDisplay lieferte kein Display"))?;
        api.initialize(display)
            .map_err(|e| anyhow!("eglInitialize: {e:?}"))?;
        api.bind_api(egl::OPENGL_API)
            .map_err(|e| anyhow!("eglBindAPI: {e:?}"))?;

        let attribs = [
            egl::SURFACE_TYPE, egl::WINDOW_BIT,
            egl::RENDERABLE_TYPE, egl::OPENGL_BIT,
            egl::RED_SIZE, 8,
            egl::GREEN_SIZE, 8,
            egl::BLUE_SIZE, 8,
            egl::ALPHA_SIZE, 0,
            egl::NONE,
        ];
        let config = api
            .choose_first_config(display, &attribs)
            .map_err(|e| anyhow!("eglChooseConfig: {e:?}"))?
            .ok_or_else(|| anyhow!("Keine passende EGL-Konfiguration gefunden"))?;

        Ok(Rc::new(Self { api, display, config }))
    }
}

impl Drop for Egl {
    fn drop(&mut self) {
        let _ = self.api.terminate(self.display);
    }
}

/// EGL-Fläche + OpenGL-Kontext für genau einen Monitor.
pub struct GlSurface {
    egl: Rc<Egl>,
    window: WlEglSurface,
    surface: egl::Surface,
    context: egl::Context,
}

impl GlSurface {
    pub fn new(egl: Rc<Egl>, wl_surface: &WlSurface, width: i32, height: i32) -> Result<Self> {
        let window = WlEglSurface::new(wl_surface.id(), width, height)
            .map_err(|e| anyhow!("wl_egl_window: {e:?}"))?;

        let surface = unsafe {
            egl.api.create_window_surface(
                egl.display,
                egl.config,
                window.ptr() as egl::NativeWindowType,
                None,
            )
        }
            .map_err(|e| anyhow!("eglCreateWindowSurface: {e:?}"))?;

        // Erst OpenGL 3.3 Core versuchen, sonst Standard-Kontext
        let core_attribs = [
            CONTEXT_MAJOR_VERSION, 3,
            CONTEXT_MINOR_VERSION, 3,
            CONTEXT_OPENGL_PROFILE_MASK, CONTEXT_OPENGL_CORE_PROFILE_BIT,
            egl::NONE,
        ];
        let context = match egl.api.create_context(egl.display, egl.config, None, &core_attribs) {
            Ok(c) => c,
            Err(_) => egl
                .api
                .create_context(egl.display, egl.config, None, &[egl::NONE])
                .map_err(|e| anyhow!("eglCreateContext: {e:?}"))?,
        };

        egl.api
            .make_current(egl.display, Some(surface), Some(surface), Some(context))
            .map_err(|e| anyhow!("eglMakeCurrent: {e:?}"))?;
        // Nicht auf VSync warten: den Takt gibt der Wayland-Frame-Callback vor
        let _ = egl.api.swap_interval(egl.display, 0);

        Ok(Self { egl, window, surface, context })
    }

    /// Muss vor jedem Rendern aufgerufen werden (jeder Monitor hat einen eigenen Kontext).
    pub fn make_current(&self) {
        let e = &self.egl;
        if let Err(err) =
            e.api
                .make_current(e.display, Some(self.surface), Some(self.surface), Some(self.context))
        {
            warn!("eglMakeCurrent fehlgeschlagen: {err:?}");
        }
    }

    pub fn resize(&self, width: i32, height: i32) {
        self.window.resize(width, height, 0, 0);
    }

    /// Zeigt das gerenderte Bild an (committet die Wayland-Surface).
    pub fn swap_buffers(&self) {
        let e = &self.egl;
        if let Err(err) = e.api.swap_buffers(e.display, self.surface) {
            warn!("eglSwapBuffers fehlgeschlagen: {err:?}");
        }
    }
}

impl Drop for GlSurface {
    fn drop(&mut self) {
        let e = &self.egl;
        let _ = e.api.make_current(e.display, None, None, None);
        let _ = e.api.destroy_surface(e.display, self.surface);
        let _ = e.api.destroy_context(e.display, self.context);
    }
}