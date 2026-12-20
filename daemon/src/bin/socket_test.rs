mod wallpaperd;

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::{UnixListener, UnixStream};
use tokio::signal::unix::{signal, SignalKind};
use tracing::{info, warn};

// ---------------------------------------------------------------
// Protokoll: Was Kotlin uns schicken darf
// ---------------------------------------------------------------

/// Eine Anfrage, z. B. {"id":1,"cmd":"ping"}
#[derive(Debug, Deserialize)]
struct Request {
    id: u64,
    #[serde(flatten)]
    command: Command,
}

/// Alle bekannten Befehle. Das Feld "cmd" im JSON wählt die Variante aus.
#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum Command {
    Ping,
    Echo { text: String },
}

/// Unsere Antwort, z. B. {"id":1,"ok":true,"result":"pong"}
#[derive(Debug, Serialize)]
struct Response {
    id: u64,
    ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    error: Option<String>,
}

impl Response {
    fn ok(id: u64, result: Value) -> Self {
        Self { id, ok: true, result: Some(result), error: None }
    }

    fn error(id: u64, message: String) -> Self {
        Self { id, ok: false, result: None, error: Some(message) }
    }
}

// ---------------------------------------------------------------
// Programmstart
// ---------------------------------------------------------------

/// Basisordner: ~/.pisora
fn base_dir() -> Result<PathBuf> {
    let home = std::env::var("HOME").context("HOME ist nicht gesetzt")?;
    Ok(PathBuf::from(home).join(".pixora/config.d"))
}

fn socket_path() -> Result<PathBuf> {
    Ok(base_dir()?.join("wallpaperd.sock"))
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt::init();

    // Ordner anlegen, falls er noch nicht existiert
    // let dir = base_dir()?;
    // std::fs::create_dir_all(&dir)
    //     .with_context(|| format!("Konnte {} nicht anlegen", dir.display()))?;

    let path = socket_path()?;

    // Falls ein früherer Start abgestürzt ist, liegt die Datei noch da.
    if path.exists() {
        std::fs::remove_file(&path)?;
    }

    let listener = UnixListener::bind(&path)
        .with_context(|| format!("Konnte Socket {} nicht anlegen", path.display()))?;

    // Nur der eigene Benutzer darf sich verbinden (rw-------)
    // std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600))?;

    info!("Daemon lauscht auf {}", path.display());

    // ... der Rest bleibt unverändert

    let mut sigterm = signal(SignalKind::terminate())?;

    loop {
        tokio::select! {
            accepted = listener.accept() => {
                let (stream, _addr) = accepted?;
                info!("Client verbunden");
                // Jeder Client bekommt seine eigene Aufgabe (Task)
                tokio::spawn(async move {
                    if let Err(e) = handle_client(stream).await {
                        warn!("Client-Fehler: {e:#}");
                    }
                    info!("Client getrennt");
                });
            }
            _ = tokio::signal::ctrl_c() => {
                info!("Ctrl+C empfangen, beende");
                break;
            }
            _ = sigterm.recv() => {
                info!("SIGTERM empfangen, beende");
                break;
            }
        }
    }

    // Aufräumen: Socket-Datei löschen
    std::fs::remove_file(&path).ok();
    Ok(())
}

// ---------------------------------------------------------------
// Pro Client: Zeilen lesen, antworten
// ---------------------------------------------------------------

async fn handle_client(stream: UnixStream) -> Result<()> {
    let (reader, mut writer) = stream.into_split();
    let mut lines = BufReader::new(reader).lines();

    while let Some(line) = lines.next_line().await? {
        if line.trim().is_empty() {
            continue;
        }

        let response = match serde_json::from_str::<Request>(&line) {
            Ok(request) => handle_request(request),
            Err(e) => Response::error(0, format!("Ungültige Anfrage: {e}")),
        };

        let mut out = serde_json::to_string(&response)?;
        out.push('\n');
        writer.write_all(out.as_bytes()).await?;
    }
    Ok(())
}

fn handle_request(request: Request) -> Response {
    match request.command {
        Command::Ping => Response::ok(request.id, json!("pong")),
        Command::Echo { text } => Response::ok(request.id, json!(text)),
    }
}