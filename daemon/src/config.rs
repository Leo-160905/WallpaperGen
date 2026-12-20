//! Persistente Einstellungen (~/.wallGen/config.toml).
//! Die Datei ist die einzige Wahrheit: jede Änderung per IPC wird sofort gespeichert.

use std::collections::HashMap;
use std::path::PathBuf;

use anyhow::Result;
use serde::{Deserialize, Serialize};
use tracing::{error, warn};

use crate::paths;

/// Wie das Bild/Video in den Monitor eingepasst wird.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum ScaleMode {
    /// Monitor komplett füllen, Überstand wird abgeschnitten (Standard)
    #[default]
    Fill,
    /// Komplett sichtbar, ggf. schwarze Ränder
    Fit,
    /// Auf Monitorgröße verzerren
    Stretch,
}

/// Was auf einem Monitor laufen soll.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WallpaperSettings {
    pub path: PathBuf,
    #[serde(default)]
    pub mode: ScaleMode,
    #[serde(default = "default_true")]
    pub mute: bool,
    /// 0 bis 100
    #[serde(default)]
    pub volume: u8,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Automatisch pausieren, wenn der Desktop nicht sichtbar ist
    pub auto_pause: bool,
    /// So lange darf der Compositor keine Frames schicken, bevor pausiert wird
    pub pause_timeout_ms: u64,
    /// mpv-Hardware-Decoding ("auto-safe", "auto", "vaapi", "nvdec", "no", ...)
    pub hwdec: String,
    /// Gilt für alle Monitore ohne eigenen Eintrag
    #[serde(skip_serializing_if = "Option::is_none")]
    pub default: Option<WallpaperSettings>,
    /// Einträge pro Monitor, z. B. "DP-1"
    pub outputs: HashMap<String, WallpaperSettings>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            auto_pause: true,
            pause_timeout_ms: 1000,
            hwdec: "auto-safe".to_string(),
            default: None,
            outputs: HashMap::new(),
        }
    }
}

impl Config {
    /// Lädt die Config. Scheitert nie: bei Fehlern gibt es die Standardwerte.
    /// Eine kaputte Datei wird nicht überschrieben, sondern als .broken gesichert.
    pub fn load() -> Self {
        let path = match paths::config_path() {
            Ok(p) => p,
            Err(e) => {
                warn!("Config-Pfad unbekannt: {e:#}");
                return Self::default();
            }
        };
        match std::fs::read_to_string(&path) {
            Ok(text) => match toml::from_str::<Config>(&text) {
                Ok(config) => config,
                Err(e) => {
                    error!("config.toml ist ungültig ({e}), sichere sie als config.toml.broken");
                    let _ = std::fs::rename(&path, path.with_extension("toml.broken"));
                    Self::default()
                }
            },
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Self::default(),
            Err(e) => {
                warn!("config.toml nicht lesbar: {e}");
                Self::default()
            }
        }
    }

    /// Speichert atomar (erst in eine temporäre Datei, dann umbenennen).
    pub fn save(&self) -> Result<()> {
        let path = paths::config_path()?;
        let tmp = path.with_extension("toml.tmp");
        std::fs::write(&tmp, toml::to_string_pretty(self)?)?;
        std::fs::rename(&tmp, &path)?;
        Ok(())
    }

    /// Einstellung für einen Monitor: eigener Eintrag, sonst Standard.
    pub fn settings_for(&self, output: &str) -> Option<&WallpaperSettings> {
        self.outputs.get(output).or(self.default.as_ref())
    }
}