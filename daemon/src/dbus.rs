//! D-Bus-Dienst "org.wallgen.Daemon". Das KWin-Script ruft hier an,
//! um zu melden, ob ein Fenster den Desktop eines Monitors verdeckt.
//!
//! Test von Hand:
//!   busctl --user call org.wallgen.Daemon /org/wallgen/Daemon org.wallgen.Daemon1 SetCovered sb "DP-1" true

use std::sync::Mutex;

use anyhow::Result;
use smithay_client_toolkit::reexports::calloop::channel::Sender;
use zbus::{connection, interface, Connection};

use crate::msg::Msg;

pub const BUS_NAME: &str = "org.wallgen.Daemon";
const OBJECT_PATH: &str = "/org/wallgen/Daemon";

struct DaemonBus {
    // Mutex, weil zbus ein Objekt verlangt, das von mehreren Threads benutzt werden darf
    tx: Mutex<Sender<Msg>>,
}

#[interface(name = "org.wallgen.Daemon1")]
impl DaemonBus {
    /// `output` = Monitorname (z. B. "DP-1"), "*" oder "" = alle Monitore.
    fn set_covered(&self, output: &str, covered: bool) {
        if let Ok(tx) = self.tx.lock() {
            let _ = tx.send(Msg::Covered { output: output.to_string(), covered });
        }
    }
}

/// Startet den Dienst. Die zurückgegebene Verbindung muss am Leben bleiben.
pub async fn start(tx: Sender<Msg>) -> Result<Connection> {
    let connection = connection::Builder::session()?
        .name(BUS_NAME)?
        .serve_at(OBJECT_PATH, DaemonBus { tx: Mutex::new(tx) })?
        .build()
        .await?;
    Ok(connection)
}