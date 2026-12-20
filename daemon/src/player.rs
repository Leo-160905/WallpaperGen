//! Ein mpv-Player pro Monitor (libmpv mit OpenGL-Render-API).

use std::ffi::c_void;
use std::rc::Rc;

use anyhow::{anyhow, Result};
use libmpv2::{
    render::{OpenGLInitParams, RenderContext, RenderParam, RenderParamApiType},
    Mpv,
};
use tracing::debug;

use crate::config::{ScaleMode, WallpaperSettings};
use crate::gl::Egl;

pub struct Player {
    // WICHTIG: Der Render-Kontext muss VOR mpv freigegeben werden.
    // Rust gibt Felder in der Reihenfolge der Deklaration frei, deshalb steht er oben.
    render: RenderContext,
    mpv: Mpv,
}

/// mpv fragt hier nach OpenGL-Funktionen.
fn get_proc_address(egl: &Rc<Egl>, name: &str) -> *mut c_void {
    match egl.api.get_proc_address(name) {
        Some(f) => f as *mut c_void,
        None => std::ptr::null_mut(),
    }
}

impl Player {
    /// Der OpenGL-Kontext des Monitors muss beim Aufruf aktuell sein (`GlSurface::make_current`).
    pub fn new(
        egl: &Rc<Egl>,
        wl_display: *mut c_void,
        hwdec: &str,
        on_update: impl Fn() + Send + 'static,
        on_wakeup: impl Fn() + Send + 'static,
    ) -> Result<Self> {
        let mut mpv = Mpv::with_initializer(|init| {
            init.set_property("vo", "libmpv")?;
            init.set_property("hwdec", hwdec)?;
            // Sonst blockiert render() bis zum Anzeigezeitpunkt und hält alle Monitore auf
            init.set_property("video-timing-offset", "0")?;
            init.set_property("keep-open", "yes")?;
            init.set_property("loop-file", "inf")?;
            init.set_property("image-display-duration", "inf")?;
            init.set_property("audio-display", "no")?;
            init.set_property("input-default-bindings", "no")?;
            init.set_property("input-terminal", "no")?;
            init.set_property("terminal", "yes")?;
            init.set_property("msg-level", "all=warn")?;
            Ok(())
        })
            .map_err(|e| anyhow!("mpv konnte nicht gestartet werden: {e:?}"))?;
        let _ = mpv.disable_deprecated_events();

        let mut render = RenderContext::new(
            unsafe { mpv.ctx.as_mut() },
            vec![
                RenderParam::ApiType(RenderParamApiType::OpenGl),
                RenderParam::InitParams(OpenGLInitParams {
                    get_proc_address,
                    ctx: egl.clone(),
                }),
                // Wird für VA-API-Hardware-Decoding unter Wayland gebraucht
                RenderParam::WaylandDisplay(wl_display as *const c_void),
            ],
        )
            .map_err(|e| anyhow!("mpv-Render-Kontext fehlgeschlagen: {e:?}"))?;

        render.set_update_callback(on_update);
        mpv.set_wakeup_callback(on_wakeup);

        Ok(Self { render, mpv })
    }

    /// Lädt Bild oder Video (mpv erkennt das Format selbst).
    pub fn load(&self, settings: &WallpaperSettings) -> Result<()> {
        self.apply_options(settings);
        let path = settings
            .path
            .to_str()
            .ok_or_else(|| anyhow!("Pfad ist kein gültiges UTF-8"))?;
        self.mpv
            .command("loadfile", &[path, "replace"])
            .map_err(|e| anyhow!("loadfile fehlgeschlagen: {e:?}"))
    }

    /// Skalierung und Ton setzen, ohne neu zu laden.
    pub fn apply_options(&self, s: &WallpaperSettings) {
        let (keepaspect, panscan) = match s.mode {
            ScaleMode::Fill => ("yes", "1.0"),
            ScaleMode::Fit => ("yes", "0.0"),
            ScaleMode::Stretch => ("no", "0.0"),
        };
        self.set("keepaspect", keepaspect);
        self.set("panscan", panscan);
        self.set("mute", if s.mute { "yes" } else { "no" });
        self.set("volume", &s.volume.min(100).to_string());
    }

    /// Leert die Anzeige (schwarz).
    pub fn stop(&self) {
        let _ = self.mpv.command("stop", &[]);
    }

    pub fn set_pause(&self, pause: bool) {
        self.set("pause", if pause { "yes" } else { "no" });
    }

    pub fn set_hwdec(&self, hwdec: &str) {
        self.set("hwdec", hwdec);
    }

    /// Welches Hardware-Decoding mpv gerade wirklich nutzt ("no" = Software).
    pub fn hwdec_current(&self) -> Option<String> {
        self.mpv.get_property::<String>("hwdec-current").ok()
    }

    /// Zeichnet das aktuelle Bild in den Framebuffer 0 (die EGL-Fläche).
    pub fn render(&self, width: i32, height: i32) -> Result<()> {
        self.render
            .render::<Rc<Egl>>(0, width, height, true)
            .map_err(|e| anyhow!("mpv-Render fehlgeschlagen: {e:?}"))
    }

    /// Holt alle anstehenden mpv-Ereignisse ab. Gibt Fehlermeldungen zurück.
    pub fn drain_events(&mut self) -> Vec<String> {
        let mut errors = Vec::new();
        while let Some(event) = self.mpv.wait_event(0.0) {
            match event {
                Ok(e) => debug!("mpv: {e:?}"),
                Err(e) => errors.push(format!("{e:?}")),
            }
        }
        errors
    }

    fn set(&self, name: &str, value: &str) {
        if let Err(e) = self.mpv.set_property(name, value) {
            tracing::warn!("mpv: {name}={value} nicht setzbar: {e:?}");
        }
    }
}