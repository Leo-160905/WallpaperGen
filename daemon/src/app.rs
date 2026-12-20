//! Das Herzstück: Zustand aller Monitore, Render-Steuerung, Pause-Logik
//! und die Ausführung der IPC-Befehle. Läuft ausschließlich im Hauptthread.

use std::ffi::c_void;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::{Duration, Instant};

use serde_json::{json, Value};
use smithay_client_toolkit::{
    compositor::{CompositorState, Region},
    output::OutputState,
    reexports::{
        calloop::channel::Sender,
        client::{
            protocol::{wl_output::WlOutput, wl_surface::WlSurface},
            QueueHandle,
        },
    },
    registry::RegistryState,
    shell::{
        wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerSurface},
        WaylandSurface,
    },
};
use tokio::sync::broadcast;
use tracing::{debug, info, warn};

use crate::config::{Config, ScaleMode, WallpaperSettings};
use crate::gl::{Egl, GlSurface};
use crate::ipc::protocol::{Command, Event, OutputStatus, PauseReason, Request, Response};
use crate::msg::Msg;
use crate::output::OutputSlot;
use crate::player::Player;

pub struct App {
    // Wayland-Zustand (wird von wayland.rs gebraucht)
    pub registry_state: RegistryState,
    pub output_state: OutputState,
    compositor: CompositorState,
    layer_shell: LayerShell,
    qh: QueueHandle<App>,
    wl_display: *mut c_void,

    // Ausgabe
    outputs: Vec<OutputSlot>,
    egl: Rc<Egl>,
    next_id: u32,

    // Kommunikation
    tx: Sender<Msg>,
    events: broadcast::Sender<Event>,

    config: Config,
    pub exit: bool,
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        registry_state: RegistryState,
        output_state: OutputState,
        compositor: CompositorState,
        layer_shell: LayerShell,
        qh: QueueHandle<App>,
        wl_display: *mut c_void,
        egl: Rc<Egl>,
        tx: Sender<Msg>,
        events: broadcast::Sender<Event>,
        config: Config,
    ) -> Self {
        Self {
            registry_state,
            output_state,
            compositor,
            layer_shell,
            qh,
            wl_display,
            outputs: Vec::new(),
            egl,
            next_id: 1,
            tx,
            events,
            config,
            exit: false,
        }
    }

    fn emit(events: &broadcast::Sender<Event>, event: Event) {
        let _ = events.send(event); // Fehler = niemand hört zu, das ist ok
    }

    fn index_by_surface(&self, surface: &WlSurface) -> Option<usize> {
        self.outputs.iter().position(|o| o.layer.wl_surface() == surface)
    }

    // ================================================================
    // Nachrichten aus anderen Threads
    // ================================================================

    pub fn handle_msg(&mut self, msg: Msg) {
        match msg {
            Msg::Request { request, reply } => {
                let response = self.handle_request(request);
                let _ = reply.send(response);
            }
            Msg::MpvUpdate(id) => {
                if let Some(idx) = self.outputs.iter().position(|o| o.id == id) {
                    self.outputs[idx].needs_render = true;
                    self.try_render(idx);
                }
            }
            Msg::MpvWakeup(id) => self.mpv_events(id),
            Msg::Covered { output, covered } => {
                if self.set_covered(&output, covered) == 0 {
                    debug!("Meldung für unbekannten Monitor '{output}' ignoriert");
                }
            }
            Msg::Quit => self.exit = true,
        }
    }

    fn mpv_events(&mut self, id: u32) {
        let Some(slot) = self.outputs.iter_mut().find(|o| o.id == id) else { return };
        let Some(player) = slot.player.as_mut() else { return };
        for error in player.drain_events() {
            warn!("mpv ({}): {error}", slot.name);
            Self::emit(
                &self.events,
                Event::WallpaperFailed { output: slot.name.clone(), error },
            );
        }
    }

    // ================================================================
    // Monitore kommen und gehen
    // ================================================================

    pub fn add_output(&mut self, output: WlOutput) {
        if self.outputs.iter().any(|o| o.wl_output == output) {
            return;
        }
        let info = self.output_state.info(&output);
        let id = self.next_id;
        self.next_id += 1;

        let name = info
            .as_ref()
            .and_then(|i| i.name.clone())
            .unwrap_or_else(|| format!("output-{id}"));
        let scale = info.as_ref().map(|i| i.scale_factor).unwrap_or(1).max(1);
        let logical = info.as_ref().and_then(|i| i.logical_size).unwrap_or((0, 0));

        // Layer-Surface auf dem Background-Layer. Namespace "desktop" sorgt dafür,
        // dass KWin sie als Desktop-Hintergrund behandelt ("Desktop anzeigen" etc.).
        let surface = self.compositor.create_surface(&self.qh);
        let layer = self.layer_shell.create_layer_surface(
            &self.qh,
            surface,
            Layer::Background,
            Some("desktop"),
            Some(&output),
        );
        layer.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        layer.set_size(0, 0);
        layer.set_exclusive_zone(-1);
        layer.set_keyboard_interactivity(KeyboardInteractivity::None);
        // Leere Eingabe-Region: Mausklicks gehen an Plasma (Icons, Rechtsklick-Menü)
        match Region::new(&self.compositor) {
            Ok(region) => layer.wl_surface().set_input_region(Some(region.wl_region())),
            Err(e) => warn!("Eingabe-Region nicht erstellbar: {e:?}"),
        }
        layer.commit();

        info!("Monitor {name}: {}x{} (Skalierung {scale})", logical.0, logical.1);
        Self::emit(
            &self.events,
            Event::OutputAdded { output: name.clone(), width: logical.0, height: logical.1 },
        );
        self.outputs.push(OutputSlot::new(id, name, output, layer, scale, logical));
    }

    pub fn update_output(&mut self, output: &WlOutput) {
        let Some(info) = self.output_state.info(output) else { return };
        if let Some(slot) = self.outputs.iter_mut().find(|o| &o.wl_output == output) {
            if let Some(name) = info.name.clone() {
                slot.name = name;
            }
            if let Some(size) = info.logical_size {
                slot.logical_size = size;
            }
        }
    }

    pub fn remove_output(&mut self, output: &WlOutput) {
        if let Some(idx) = self.outputs.iter().position(|o| &o.wl_output == output) {
            self.drop_slot(idx);
        }
    }

    pub fn layer_closed(&mut self, layer: &LayerSurface) {
        if let Some(idx) = self.index_by_surface(layer.wl_surface()) {
            self.drop_slot(idx);
        }
    }

    fn drop_slot(&mut self, idx: usize) {
        let slot = self.outputs.remove(idx); // Drop räumt mpv/EGL auf
        info!("Monitor {} entfernt", slot.name);
        Self::emit(&self.events, Event::OutputRemoved { output: slot.name.clone() });
    }

    // ================================================================
    // Wayland-Ereignisse
    // ================================================================

    /// Der Compositor teilt die Größe der Fläche mit (beim Start und bei Änderungen).
    pub fn configure(&mut self, layer: &LayerSurface, size: (u32, u32)) {
        let Some(idx) = self.index_by_surface(layer.wl_surface()) else { return };
        if size.0 == 0 || size.1 == 0 {
            return;
        }

        let slot = &mut self.outputs[idx];
        slot.size = size;
        slot.configured = true;
        slot.layer.wl_surface().set_buffer_scale(slot.scale);
        let (pw, ph) = slot.pixel_size();

        match &slot.gl {
            Some(gl) => gl.resize(pw as i32, ph as i32),
            None => match GlSurface::new(self.egl.clone(), slot.layer.wl_surface(), pw as i32, ph as i32) {
                Ok(gl) => slot.gl = Some(gl),
                Err(e) => {
                    warn!("OpenGL für {} nicht verfügbar: {e:#}", slot.name);
                    return;
                }
            },
        }
        slot.needs_render = true;

        self.apply_settings(idx);
        self.try_render(idx);
    }

    /// Der Compositor hat unser letztes Bild verarbeitet.
    pub fn frame_done(&mut self, surface: &WlSurface) {
        let Some(idx) = self.index_by_surface(surface) else { return };
        let slot = &mut self.outputs[idx];
        slot.frame_pending = false;
        slot.stalled = false;
        self.refresh_auto_pause(idx);
        self.try_render(idx);
    }

    pub fn scale_changed(&mut self, surface: &WlSurface, factor: i32) {
        let Some(idx) = self.index_by_surface(surface) else { return };
        let factor = factor.max(1);
        let slot = &mut self.outputs[idx];
        if slot.scale == factor {
            return;
        }
        slot.scale = factor;
        if slot.configured {
            slot.layer.wl_surface().set_buffer_scale(factor);
            let (pw, ph) = slot.pixel_size();
            if let Some(gl) = &slot.gl {
                gl.resize(pw as i32, ph as i32);
            }
            slot.needs_render = true;
        }
        self.try_render(idx);
    }

    // ================================================================
    // Rendern
    // ================================================================

    /// Zeichnet, wenn (a) mpv ein neues Bild hat und (b) der Compositor
    /// unser letztes Bild schon verarbeitet hat.
    fn try_render(&mut self, idx: usize) {
        let qh = self.qh.clone();
        let slot = &mut self.outputs[idx];
        if !slot.configured || !slot.needs_render || slot.frame_pending {
            return;
        }
        let (Some(gl), Some(player)) = (slot.gl.as_ref(), slot.player.as_ref()) else { return };
        let (pw, ph) = slot.pixel_size();

        gl.make_current();
        if let Err(e) = player.render(pw as i32, ph as i32) {
            warn!("{}: {e:#}", slot.name);
            slot.needs_render = false; // keine Endlosschleife bei Fehlern
            return;
        }

        // Frame-Callback VOR dem Swap anfordern (der Swap committet die Surface)
        let surface = slot.layer.wl_surface();
        surface.frame(&qh, surface.clone());
        gl.swap_buffers();

        slot.needs_render = false;
        slot.frame_pending = true;
        slot.frame_requested_at = Instant::now();
    }

    // ================================================================
    // Automatisches Pausieren
    // ================================================================
    //
    // Zwei Quellen:
    //   covered: das KWin-Script meldet, dass ein Fenster den Desktop verdeckt (zuverlässig)
    //   stalled: der Compositor bestätigt unsere Frames nicht mehr (z. B. Monitor aus)

    /// Setzt "covered" für einen Monitor ("*" oder "" = alle). Gibt die Trefferzahl zurück.
    pub fn set_covered(&mut self, output: &str, covered: bool) -> usize {
        let mut matched = 0;
        for idx in 0..self.outputs.len() {
            if output.is_empty() || output == "*" || self.outputs[idx].name == output {
                self.outputs[idx].covered = covered;
                matched += 1;
                self.refresh_auto_pause(idx);
            }
        }
        matched
    }

    /// Bringt den Pause-Zustand eines Monitors in Einklang mit covered/stalled und Config.
    fn refresh_auto_pause(&mut self, idx: usize) {
        let enabled = self.config.auto_pause;
        let slot = &mut self.outputs[idx];
        let want = enabled && (slot.covered || slot.stalled);
        if want == slot.auto_paused {
            return;
        }

        slot.auto_paused = want;
        if want {
            slot.auto_reason = if slot.covered { PauseReason::Covered } else { PauseReason::Hidden };
        }
        slot.sync_pause();

        let (name, reason) = (slot.name.clone(), slot.auto_reason);
        if want {
            info!("{name}: nicht sichtbar ({reason:?}), pausiere");
            Self::emit(&self.events, Event::Paused { output: name, reason });
        } else {
            info!("{name}: wieder sichtbar, setze fort");
            Self::emit(&self.events, Event::Resumed { output: name, reason });
            self.try_render(idx);
        }
    }

    /// Timer (alle 250 ms): Kommt auf ein abgeschicktes Bild zu lange keine Bestätigung,
    /// gilt der Monitor als "stalled".
    pub fn watchdog(&mut self) {
        let timeout = Duration::from_millis(self.config.pause_timeout_ms);
        let now = Instant::now();
        for slot in self.outputs.iter_mut() {
            if slot.frame_pending
                && !slot.stalled
                && now.duration_since(slot.frame_requested_at) > timeout
            {
                slot.stalled = true;
            }
        }
        for idx in 0..self.outputs.len() {
            self.refresh_auto_pause(idx); // greift auch, wenn auto_pause umgeschaltet wurde
        }
    }

    // ================================================================
    // Wallpaper anwenden
    // ================================================================

    fn reapply_all(&mut self) {
        for idx in 0..self.outputs.len() {
            self.apply_settings(idx);
            self.try_render(idx);
        }
    }

    /// Bringt einen Monitor in den Zustand, den die Config vorgibt.
    fn apply_settings(&mut self, idx: usize) {
        let wanted = self.config.settings_for(&self.outputs[idx].name).cloned();
        let hwdec = self.config.hwdec.clone();
        let slot = &mut self.outputs[idx];

        if !slot.configured || slot.current == wanted {
            return;
        }

        let Some(settings) = wanted else {
            // Wallpaper entfernt: Anzeige leeren
            if let Some(player) = &slot.player {
                player.stop();
            }
            slot.current = None;
            slot.needs_render = true;
            Self::emit(
                &self.events,
                Event::WallpaperChanged { output: slot.name.clone(), path: None },
            );
            return;
        };

        // Player bei Bedarf anlegen
        if slot.player.is_none() {
            let Some(gl) = slot.gl.as_ref() else { return };
            gl.make_current();
            let id = slot.id;
            let (tx_update, tx_wakeup) = (self.tx.clone(), self.tx.clone());
            let created = Player::new(
                &self.egl,
                self.wl_display,
                &hwdec,
                move || {
                    let _ = tx_update.send(Msg::MpvUpdate(id));
                },
                move || {
                    let _ = tx_wakeup.send(Msg::MpvWakeup(id));
                },
            );
            match created {
                Ok(player) => slot.player = Some(player),
                Err(e) => {
                    warn!("{}: Player-Start fehlgeschlagen: {e:#}", slot.name);
                    Self::emit(
                        &self.events,
                        Event::WallpaperFailed {
                            output: slot.name.clone(),
                            error: format!("{e:#}"),
                        },
                    );
                    return;
                }
            }
        }

        let same_file = slot.current.as_ref().is_some_and(|c| c.path == settings.path);
        let Some(player) = slot.player.as_ref() else { return };
        if same_file {
            player.apply_options(&settings); // nur Skalierung/Ton geändert, nicht neu laden
        } else if let Err(e) = player.load(&settings) {
            warn!("{}: {e:#}", slot.name);
            Self::emit(
                &self.events,
                Event::WallpaperFailed { output: slot.name.clone(), error: format!("{e:#}") },
            );
            return;
        }

        info!("{}: {}", slot.name, settings.path.display());
        Self::emit(
            &self.events,
            Event::WallpaperChanged {
                output: slot.name.clone(),
                path: Some(settings.path.clone()),
            },
        );
        slot.current = Some(settings);
        slot.sync_pause();
        slot.needs_render = true;
    }

    // ================================================================
    // IPC-Befehle
    // ================================================================

    pub fn handle_request(&mut self, request: Request) -> Response {
        let id = request.id;
        let result: Result<Value, String> = match request.command {
            Command::Ping => Ok(json!("pong")),
            Command::GetStatus => Ok(json!({
                "version": env!("CARGO_PKG_VERSION"),
                "auto_pause": self.config.auto_pause,
                "pause_timeout_ms": self.config.pause_timeout_ms,
                "hwdec": self.config.hwdec,
                "outputs": self.output_status(),
            })),
            Command::ListOutputs => Ok(json!({ "outputs": self.output_status() })),
            Command::GetConfig => serde_json::to_value(&self.config).map_err(|e| e.to_string()),
            Command::SetWallpaper { output, path, mode, mute, volume } => {
                self.cmd_set_wallpaper(output, path, mode, mute, volume)
            }
            Command::ClearWallpaper { output } => self.cmd_clear_wallpaper(output),
            Command::Pause { output } => self.cmd_pause(output, true),
            Command::Resume { output } => self.cmd_pause(output, false),
            Command::SetCovered { output, covered } => self.cmd_set_covered(output, covered),
            Command::SetConfig { auto_pause, pause_timeout_ms, hwdec } => {
                self.cmd_set_config(auto_pause, pause_timeout_ms, hwdec)
            }
            // Wird normalerweise schon im IPC-Thread behandelt
            Command::SubscribeEvents => Ok(json!({ "subscribed": true })),
            Command::Quit => {
                self.exit = true;
                Ok(json!("bye"))
            }
        };
        match result {
            Ok(value) => Response::ok(id, value),
            Err(message) => Response::error(id, message),
        }
    }

    fn output_status(&self) -> Vec<OutputStatus> {
        self.outputs
            .iter()
            .map(|o| OutputStatus {
                name: o.name.clone(),
                width: o.logical_size.0,
                height: o.logical_size.1,
                scale: o.scale,
                wallpaper: o.current.clone(),
                paused_by_user: o.user_paused,
                paused_hidden: o.auto_paused,
                covered: o.covered,
                hwdec: o.player.as_ref().and_then(|p| p.hwdec_current()),
            })
            .collect()
    }

    fn save_config(&self) -> Result<(), String> {
        self.config
            .save()
            .map_err(|e| format!("Konfiguration konnte nicht gespeichert werden: {e:#}"))
    }

    fn cmd_set_wallpaper(
        &mut self,
        output: Option<String>,
        path: PathBuf,
        mode: Option<ScaleMode>,
        mute: Option<bool>,
        volume: Option<u8>,
    ) -> Result<Value, String> {
        let path = std::fs::canonicalize(&path)
            .map_err(|e| format!("Datei {} nicht lesbar: {e}", path.display()))?;
        if !path.is_file() {
            return Err(format!("{} ist keine Datei", path.display()));
        }

        // Nicht angegebene Werte vom bisherigen Eintrag (oder vom Standard) übernehmen
        let base = match &output {
            Some(name) => self.config.outputs.get(name),
            None => None,
        }
            .or(self.config.default.as_ref())
            .cloned();

        let settings = WallpaperSettings {
            path,
            mode: mode.or(base.as_ref().map(|b| b.mode)).unwrap_or_default(),
            mute: mute.or(base.as_ref().map(|b| b.mute)).unwrap_or(true),
            volume: volume.or(base.as_ref().map(|b| b.volume)).unwrap_or(0).min(100),
        };

        match output {
            Some(name) => {
                self.config.outputs.insert(name, settings.clone());
            }
            None => self.config.default = Some(settings.clone()),
        }
        self.save_config()?;
        self.reapply_all();
        Ok(json!({ "wallpaper": settings }))
    }

    fn cmd_clear_wallpaper(&mut self, output: Option<String>) -> Result<Value, String> {
        match output {
            Some(name) => {
                self.config.outputs.remove(&name);
            }
            None => self.config.default = None,
        }
        self.save_config()?;
        self.reapply_all();
        Ok(json!({}))
    }

    fn cmd_pause(&mut self, output: Option<String>, pause: bool) -> Result<Value, String> {
        let mut matched = Vec::new();
        for slot in self.outputs.iter_mut() {
            if output.as_deref().is_some_and(|n| n != slot.name) {
                continue;
            }
            if slot.user_paused != pause {
                slot.user_paused = pause;
                slot.sync_pause();
                let name = slot.name.clone();
                let event = if pause {
                    Event::Paused { output: name, reason: PauseReason::User }
                } else {
                    Event::Resumed { output: name, reason: PauseReason::User }
                };
                Self::emit(&self.events, event);
            }
            matched.push(slot.name.clone());
        }
        if matched.is_empty() && output.is_some() {
            return Err("Unbekannter Output".to_string());
        }
        Ok(json!({ "outputs": matched }))
    }

    fn cmd_set_covered(&mut self, output: Option<String>, covered: bool) -> Result<Value, String> {
        let target = output.clone().unwrap_or_else(|| "*".to_string());
        let matched = self.set_covered(&target, covered);
        if matched == 0 && output.is_some() {
            return Err("Unbekannter Output".to_string());
        }
        Ok(json!({ "outputs": matched }))
    }

    fn cmd_set_config(
        &mut self,
        auto_pause: Option<bool>,
        pause_timeout_ms: Option<u64>,
        hwdec: Option<String>,
    ) -> Result<Value, String> {
        if pause_timeout_ms.is_some_and(|ms| ms < 200) {
            return Err("pause_timeout_ms muss mindestens 200 sein".to_string());
        }
        if let Some(v) = auto_pause {
            self.config.auto_pause = v;
        }
        if let Some(ms) = pause_timeout_ms {
            self.config.pause_timeout_ms = ms;
        }
        if let Some(h) = hwdec {
            for slot in &self.outputs {
                if let Some(player) = &slot.player {
                    player.set_hwdec(&h);
                }
            }
            self.config.hwdec = h;
        }
        self.save_config()?;
        for idx in 0..self.outputs.len() {
            self.refresh_auto_pause(idx);
        }
        serde_json::to_value(&self.config).map_err(|e| e.to_string())
    }
}