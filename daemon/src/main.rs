mod app;
mod config;
mod gl;
mod ipc;
mod msg;
mod output;
mod paths;
mod player;
mod wayland;
mod dbus;

use std::ffi::c_void;
use std::time::Duration;

use anyhow::{anyhow, Context, Result};
use smithay_client_toolkit::{
    compositor::CompositorState,
    output::OutputState,
    reexports::{
        calloop::{
            channel::{self, Event as ChannelEvent},
            timer::{TimeoutAction, Timer},
            EventLoop,
        },
        calloop_wayland_source::WaylandSource,
        client::{globals::registry_queue_init, Connection},
    },
    registry::RegistryState,
    shell::wlr_layer::LayerShell,
};
use tokio::sync::broadcast;
use tracing::{error, info};
use tracing_subscriber::EnvFilter;

use crate::app::App;
use crate::config::Config;
use crate::gl::Egl;
use crate::ipc::protocol::Event;
use crate::msg::Msg;

fn main() -> Result<()> {
    // Log-Level steuerbar mit RUST_LOG=debug
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let base = paths::base_dir()?;
    std::fs::create_dir_all(&base)
        .with_context(|| format!("Konnte {} nicht anlegen", base.display()))?;
    let socket_path = paths::socket_path()?;
    ipc::prepare_socket(&socket_path)?;

    let config = Config::load();

    // --- Wayland und EGL --------------------------------------------------
    let conn = Connection::connect_to_env()
        .map_err(|e| anyhow!("Keine Wayland-Verbindung (läuft eine Wayland-Sitzung?): {e:?}"))?;
    let wl_display = conn.backend().display_ptr() as *mut c_void;

    let (globals, event_queue) = registry_queue_init::<App>(&conn)
        .map_err(|e| anyhow!("Wayland-Registry: {e:?}"))?;
    let qh = event_queue.handle();

    let compositor = CompositorState::bind(&globals, &qh)
        .map_err(|e| anyhow!("wl_compositor fehlt: {e:?}"))?;
    let layer_shell = LayerShell::bind(&globals, &qh)
        .map_err(|e| anyhow!("Der Compositor bietet kein wlr-layer-shell: {e:?}"))?;
    let egl = Egl::new(wl_display)?;

    // --- Hauptschleife und Kanäle ----------------------------------------
    let mut event_loop: EventLoop<App> =
        EventLoop::try_new().context("Ereignisschleife konnte nicht erstellt werden")?;
    let handle = event_loop.handle();

    let (tx, rx) = channel::channel::<Msg>();
    let (events_tx, _) = broadcast::channel::<Event>(64);

    let mut app = App::new(
        RegistryState::new(&globals),
        OutputState::new(&globals, &qh),
        compositor,
        layer_shell,
        qh,
        wl_display,
        egl,
        tx.clone(),
        events_tx.clone(),
        config,
    );

    // Wayland-Ereignisse in die Schleife einhängen
    WaylandSource::new(conn.clone(), event_queue)
        .insert(handle.clone())
        .map_err(|e| anyhow!("Wayland-Quelle: {e:?}"))?;

    // Nachrichten aus dem IPC-Thread und von mpv
    handle
        .insert_source(rx, |event, _, app| {
            if let ChannelEvent::Msg(msg) = event {
                app.handle_msg(msg);
            }
        })
        .map_err(|e| anyhow!("Kanal-Quelle: {e:?}"))?;

    // Pause-Wächter alle 250 ms
    handle
        .insert_source(Timer::from_duration(Duration::from_millis(250)), |_, _, app| {
            app.watchdog();
            TimeoutAction::ToDuration(Duration::from_millis(250))
        })
        .map_err(|e| anyhow!("Timer-Quelle: {e:?}"))?;

    // --- IPC-Server in eigenem Thread -------------------------------------
    {
        let (ipc_tx, ipc_events, path) = (tx.clone(), events_tx.clone(), socket_path.clone());
        std::thread::Builder::new().name("ipc".into()).spawn(move || {
            let runtime = match tokio::runtime::Builder::new_current_thread().enable_all().build() {
                Ok(rt) => rt,
                Err(e) => {
                    error!("tokio konnte nicht starten: {e}");
                    let _ = ipc_tx.send(Msg::Quit);
                    return;
                }
            };
            if let Err(e) = runtime.block_on(ipc::serve(path, ipc_tx.clone(), ipc_events)) {
                error!("IPC-Server beendet: {e:#}");
            }
            let _ = ipc_tx.send(Msg::Quit);
        })?;
    }

    // --- Los geht's ---------------------------------------------------------
    info!("Daemon läuft (Socket: {})", socket_path.display());
    let signal = event_loop.get_signal();
    event_loop
        .run(None::<Duration>, &mut app, |app| {
            if app.exit {
                signal.stop();
            }
        })
        .context("Hauptschleife")?;

    info!("Beende ...");
    drop(app); // gibt mpv und EGL pro Monitor frei
    let _ = std::fs::remove_file(&socket_path);
    Ok(())
}