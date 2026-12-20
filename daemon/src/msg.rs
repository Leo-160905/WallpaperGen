//! Nachrichten, die in den Hauptthread geschickt werden.
//! Der Hauptthread (Wayland + OpenGL + mpv) ist der einzige, der Zustand ändert.

use tokio::sync::oneshot;

use crate::ipc::protocol::{Request, Response};

pub enum Msg {
    /// Ein Befehl vom Frontend. Die Antwort geht über `reply` zurück.
    Request {
        request: Request,
        reply: oneshot::Sender<Response>,
    },
    /// mpv hat ein neues Bild (Output-ID)
    MpvUpdate(u32),
    /// mpv hat Ereignisse in der Warteschlange (Output-ID)
    MpvWakeup(u32),
    /// Ein Fenster verdeckt (oder gibt frei) den Desktop eines Monitors ("*" = alle)
    Covered { output: String, covered: bool },
    /// Daemon beenden
    Quit,
}