//! Alle Pfade des Daemons an einer Stelle.

use std::path::PathBuf;

use anyhow::{Context, Result};

/// ~/.wallGen
pub fn base_dir() -> Result<PathBuf> {
    let home = std::env::var("HOME").context("HOME ist nicht gesetzt")?;
    Ok(PathBuf::from(home).join(".pixora/.wallGen"))
}

/// ~/.wallGen/wallpaperd.sock
pub fn socket_path() -> Result<PathBuf> {
    Ok(base_dir()?.join("wallpaperd.sock"))
}

/// ~/.wallGen/config.toml
pub fn config_path() -> Result<PathBuf> {
    Ok(base_dir()?.join("config.toml"))
}