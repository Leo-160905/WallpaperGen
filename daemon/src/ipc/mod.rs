//! Socket-Server. Läuft in einem eigenen Thread mit tokio.
//! Er parst nur JSON und reicht Befehle an den Hauptthread weiter.
//! Hier läuft auch der D-Bus-Dienst (siehe dbus.rs).

pub mod protocol;

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::time::Duration;

use anyhow::{bail, Context, Result};
use serde_json::{json, Value};
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::signal::unix::{signal, SignalKind};
use tokio::sync::{broadcast, mpsc, oneshot};
use tracing::{info, warn};

use crate::msg::Msg;
use protocol::{Command, Event, Request, Response};

/// Vor dem Start: Läuft schon ein Daemon? Dann abbrechen. Sonst alte Socket-Datei löschen.
pub fn prepare_socket(path: &Path) -> Result<()> {
    if path.exists() {
        if std::os::unix::net::UnixStream::connect(path).is_ok() {
            bail!("Ein Daemon läuft bereits (Socket {} antwortet)", path.display());
        }
        std::fs::remove_file(path)
            .with_context(|| format!("Alte Socket-Datei {} nicht löschbar", path.display()))?;
    }
    Ok(())
}

pub async fn serve(
    path: PathBuf,
    tx: Sender<Msg>,
    events: broadcast::Sender<Event>,
) -> Result<()> {
    let listener = UnixListener::bind(&path)
        .with_context(|| format!("Socket {} konnte nicht angelegt werden", path.display()))?;
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;
    info!("IPC lauscht auf {}", path.display());

    // D-Bus-Dienst für das KWin-Script. Fehlt er, läuft der Daemon trotzdem weiter.
    let _bus = match crate::dbus::start(tx.clone()).await {
        Ok(connection) => {
            info!("D-Bus-Dienst {} aktiv", crate::dbus::BUS_NAME);
            Some(connection)
        }
        Err(e) => {
            warn!("D-Bus-Dienst nicht verfügbar, Fenster-Erkennung ist aus: {e:#}");
            None
        }
    };

    let mut sigterm = signal(SignalKind::terminate())?;

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _) = accepted?;
                let (tx, events) = (tx.clone(), events.clone());
                tokio::spawn(async move {
                    if let Err(e) = handle_client(stream, tx, events).await {
                        warn!("Client-Fehler: {e:#}");
                    }
                });
            }
            _ = tokio::signal::ctrl_c() => {
                info!("Ctrl+C empfangen");
                break;
            }
            _ = sigterm.recv() => {
                info!("SIGTERM empfangen");
                break;
            }
        }
    }
    let _ = tx.send(Msg::Quit);
    Ok(())
}

async fn handle_client(
    stream: UnixStream,
    tx: Sender<Msg>,
    events: broadcast::Sender<Event>,
) -> Result<()> {
    let (reader, mut writer) = stream.into_split();

    // Alles, was zum Client geht (Antworten UND Events), läuft durch diese Warteschlange
    let (out_tx, mut out_rx) = mpsc::unbounded_channel::<String>();
    let writer_task = tokio::spawn(async move {
        while let Some(line) = out_rx.recv().await {
            if writer.write_all(line.as_bytes()).await.is_err()
                || writer.write_all(b"\n").await.is_err()
            {
                break;
            }
        }
    });

    let mut subscribed = false;
    let mut lines = BufReader::new(reader).lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }

        let (id, parsed) = parse_request(&line);
        let response = match parsed {
            Err(message) => Response::error(id, format!("Ungültige Anfrage: {message}")),
            Ok(request) => match request.command {
                Command::SubscribeEvents => {
                    if !subscribed {
                        subscribed = true;
                        spawn_event_forwarder(events.subscribe(), out_tx.clone());
                    }
                    Response::ok(id, json!({ "subscribed": true }))
                }
                _ => forward_to_main(request, &tx).await,
            },
        };
        let _ = out_tx.send(serde_json::to_string(&response)?);
    }

    writer_task.abort();
    Ok(())
}

/// Liest zuerst nur die id, damit auch bei kaputten Befehlen die richtige id zurückkommt.
fn parse_request(line: &str) -> (u64, Result<Request, String>) {
    let value: Value = match serde_json::from_str(line) {
        Ok(v) => v,
        Err(e) => return (0, Err(e.to_string())),
    };
    let id = value.get("id").and_then(Value::as_u64).unwrap_or(0);
    (id, serde_json::from_value(value).map_err(|e| e.to_string()))
}

fn spawn_event_forwarder(
    mut rx: broadcast::Receiver<Event>,
    out: mpsc::UnboundedSender<String>,
) {
    tokio::spawn(async move {
        loop {
            match rx.recv().await {
                Ok(event) => {
                    let Ok(line) = serde_json::to_string(&event) else { continue };
                    if out.send(line).is_err() {
                        break; // Client ist weg
                    }
                }
                Err(broadcast::error::RecvError::Lagged(_)) => continue,
                Err(broadcast::error::RecvError::Closed) => break,
            }
        }
    });
}

async fn forward_to_main(request: Request, tx: &Sender<Msg>) -> Response {
    let id = request.id;
    let (reply_tx, reply_rx) = oneshot::channel();
    if tx.send(Msg::Request { request, reply: reply_tx }).is_err() {
        return Response::error(id, "Daemon wird beendet");
    }
    match tokio::time::timeout(Duration::from_secs(10), reply_rx).await {
        Ok(Ok(response)) => response,
        Ok(Err(_)) => Response::error(id, "Keine Antwort vom Daemon"),
        Err(_) => Response::error(id, "Zeitüberschreitung"),
    }
}