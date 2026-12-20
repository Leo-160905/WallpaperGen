//! Das JSON-Protokoll. Beschrieben in docs/protocol.md.

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::config::{ScaleMode, WallpaperSettings};

/// {"id": 1, "cmd": "...", ...}
#[derive(Debug, Deserialize)]
pub struct Request {
    pub id: u64,
    #[serde(flatten)]
    pub command: Command,
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
pub enum Command {
    Ping,
    GetStatus,
    ListOutputs,
    GetConfig,
    SetWallpaper {
        output: Option<String>,
        path: PathBuf,
        mode: Option<ScaleMode>,
        mute: Option<bool>,
        volume: Option<u8>,
    },
    ClearWallpaper {
        output: Option<String>,
    },
    Pause {
        output: Option<String>,
    },
    Resume {
        output: Option<String>,
    },
    /// Meldet, dass ein Fenster den Desktop verdeckt (normalerweise vom KWin-Script, auch zum Testen)
    SetCovered {
        output: Option<String>,
        covered: bool,
    },
    SetConfig {
        auto_pause: Option<bool>,
        pause_timeout_ms: Option<u64>,
        hwdec: Option<String>,
    },
    SubscribeEvents,
    Quit,
}

/// {"id": 1, "ok": true, "result": ...} oder {"id": 1, "ok": false, "error": "..."}
#[derive(Debug, Serialize)]
pub struct Response {
    pub id: u64,
    pub ok: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub result: Option<Value>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
}

impl Response {
    pub fn ok(id: u64, result: Value) -> Self {
        Self { id, ok: true, result: Some(result), error: None }
    }

    pub fn error(id: u64, message: impl Into<String>) -> Self {
        Self { id, ok: false, result: None, error: Some(message.into()) }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseReason {
    /// Ein Fenster verdeckt den Desktop (automatisch)
    Covered,
    /// Compositor liefert keine Frames mehr (automatisch, z. B. Monitor aus)
    Hidden,
    /// Per Befehl pausiert
    User,
}

/// Vom Daemon von sich aus geschickt (nach `subscribe_events`).
#[derive(Debug, Clone, Serialize)]
#[serde(tag = "event", rename_all = "snake_case")]
pub enum Event {
    OutputAdded { output: String, width: i32, height: i32 },
    OutputRemoved { output: String },
    WallpaperChanged { output: String, path: Option<PathBuf> },
    WallpaperFailed { output: String, error: String },
    Paused { output: String, reason: PauseReason },
    Resumed { output: String, reason: PauseReason },
}

/// Zustand eines Monitors, wie ihn `list_outputs` und `get_status` liefern.
#[derive(Debug, Serialize)]
pub struct OutputStatus {
    pub name: String,
    pub width: i32,
    pub height: i32,
    pub scale: i32,
    pub wallpaper: Option<WallpaperSettings>,
    pub paused_by_user: bool,
    /// Automatisch pausiert (verdeckt oder keine Frames)
    pub paused_hidden: bool,
    /// Ein Fenster verdeckt gerade den Desktop dieses Monitors
    pub covered: bool,
    /// Aktives Hardware-Decoding laut mpv ("vaapi", "nvdec", ... oder "no")
    pub hwdec: Option<String>,
}