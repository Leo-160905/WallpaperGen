//! Zustand eines einzelnen Monitors.

use std::time::Instant;

use smithay_client_toolkit::{
    reexports::client::protocol::wl_output::WlOutput,
    shell::wlr_layer::LayerSurface,
};

use crate::config::WallpaperSettings;
use crate::gl::GlSurface;
use crate::ipc::protocol::PauseReason;
use crate::player::Player;

pub struct OutputSlot {
    /// Eigene ID, damit mpv-Callbacks den Monitor wiederfinden
    pub id: u32,
    pub name: String,
    pub wl_output: WlOutput,
    /// Logische Größe laut Compositor (nur zur Anzeige)
    pub logical_size: (i32, i32),
    /// Ganzzahliger Skalierungsfaktor
    pub scale: i32,

    // Reihenfolge ist wichtig (Freigabe von oben nach unten): erst Player, dann GL, dann Layer
    pub player: Option<Player>,
    pub gl: Option<GlSurface>,
    pub layer: LayerSurface,

    /// Größe der Fläche in logischen Pixeln (aus `configure`)
    pub size: (u32, u32),
    pub configured: bool,
    /// Was gerade geladen ist
    pub current: Option<WallpaperSettings>,

    // --- Render- und Pause-Zustand ---
    pub needs_render: bool,
    pub frame_pending: bool,
    pub frame_requested_at: Instant,
    /// Per Befehl pausiert
    pub user_paused: bool,
    /// Ein Fenster verdeckt den Desktop (Meldung des KWin-Scripts)
    pub covered: bool,
    /// Der Compositor bestätigt unsere Frames nicht mehr
    pub stalled: bool,
    /// Ergebnis aus covered/stalled: mpv ist gerade automatisch pausiert
    pub auto_paused: bool,
    pub auto_reason: PauseReason,
}

impl OutputSlot {
    pub fn new(
        id: u32,
        name: String,
        wl_output: WlOutput,
        layer: LayerSurface,
        scale: i32,
        logical_size: (i32, i32),
    ) -> Self {
        Self {
            id,
            name,
            wl_output,
            logical_size,
            scale,
            player: None,
            gl: None,
            layer,
            size: (0, 0),
            configured: false,
            current: None,
            needs_render: false,
            frame_pending: false,
            frame_requested_at: Instant::now(),
            user_paused: false,
            covered: false,
            stalled: false,
            auto_paused: false,
            auto_reason: PauseReason::Hidden,
        }
    }

    /// Größe in echten Pixeln (logisch mal Skalierung)
    pub fn pixel_size(&self) -> (u32, u32) {
        let s = self.scale.max(1) as u32;
        (self.size.0 * s, self.size.1 * s)
    }

    /// Überträgt den Pause-Zustand an mpv.
    pub fn sync_pause(&self) {
        if let Some(player) = &self.player {
            player.set_pause(self.user_paused || self.auto_paused);
        }
    }

    /// Gibt mpv frei. Dafür muss der OpenGL-Kontext aktuell sein.
    pub fn drop_player(&mut self) {
        if let Some(gl) = &self.gl {
            gl.make_current();
        }
        self.player = None;
    }
}

impl Drop for OutputSlot {
    fn drop(&mut self) {
        self.drop_player();
        self.gl = None;
    }
}