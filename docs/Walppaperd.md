# wallpaperd: Benutzung und JSON-Protokoll

## Überblick

`wallpaperd` ist ein Live-Wallpaper-Daemon für KDE Plasma (Wayland). Er spielt Bilder
und Videos als Desktop-Hintergrund (mpv, Hardware-Decoding), unterstützt mehrere
Monitore und pausiert automatisch, wenn der Desktop verdeckt ist.

Gesteuert wird er über einen Unix-Socket mit JSON. Der Daemon funktioniert auch ohne
Frontend: Die Einstellungen stehen in `~/.wallGen/config.toml`.

## Starten

```bash
systemctl --user enable --now wallpaperd.service     # per setup-Script eingerichtet
journalctl --user -u wallpaperd -f                   # Logs
RUST_LOG=debug ~/.local/bin/wallpaperd               # manuell, mit Debug-Ausgabe
```

## Verbindung

| | |
|---|---|
| Socket | `~/.wallGen/wallpaperd.sock` (nur für den eigenen Benutzer) |
| Format | **Eine JSON-Nachricht pro Zeile** (Zeilenende `\n`), UTF-8 |
| Richtung | Client sendet Anfragen, der Daemon antwortet und sendet optional Events |

Mehrere Clients gleichzeitig sind möglich. Anfragen werden der Reihe nach beantwortet.
Läuft der Daemon nicht, schlägt das Verbinden mit `NoSuchFileException` oder
`ConnectException` fehl.

## Nachrichtenformat

### Anfrage

```json
{"id": 1, "cmd": "<befehl>", ...parameter}
```

- `id`: Zahl, wird in der Antwort zurückgegeben (zum Zuordnen)
- `cmd`: Befehlsname
- Optionale Parameter dürfen fehlen

### Antwort

Erfolg:
```json
{"id": 1, "ok": true, "result": ...}
```
Fehler:
```json
{"id": 1, "ok": false, "error": "Beschreibung"}
```

Bei kaputtem JSON kommt eine Fehlerantwort mit `id: 0`. Ist nur der Befehl ungültig,
kommt die echte `id` zurück.

### Event (vom Daemon, ohne Anfrage)

Nach `subscribe_events`. Events haben **kein** `id`, sondern ein Feld `event`.
Der Client unterscheidet also: `"event"` vorhanden = Event, sonst Antwort.

## Befehle

### `ping`
```json
→ {"id":1,"cmd":"ping"}
← {"id":1,"ok":true,"result":"pong"}
```

### `list_outputs`
Listet die angeschlossenen Monitore.
```json
→ {"id":2,"cmd":"list_outputs"}
← {"id":2,"ok":true,"result":{"outputs":[
    {"name":"DP-1","width":2560,"height":1440,"scale":1,
     "wallpaper":{"path":"/home/me/loop.mp4","mode":"fill","mute":true,"volume":0},
     "paused_by_user":false,"paused_hidden":false,"hwdec":"vaapi"}
  ]}}
```

| Feld                       | Bedeutung                                                                       |
| -------------------------- | ------------------------------------------------------------------------------- |
| `name`                     | Monitorname, wird in allen Befehlen als `output` verwendet                      |
| `width`, `height`, `scale` | Logische Größe und ganzzahlige Skalierung                                       |
| `wallpaper`                | Aktuell geladene Einstellung, `null` wenn keine                                 |
| `paused_by_user`           | Per `pause` angehalten                                                          |
| `paused_hidden`            | Automatisch pausiert, weil der Desktop verdeckt ist                             |
| `hwdec`                    | Aktives Hardware-Decoding laut mpv (`vaapi`, `nvdec`, ... oder `no` = Software) |

### `get_status`
Wie `list_outputs`, dazu Daemon-Informationen.
```json
→ {"id":3,"cmd":"get_status"}
← {"id":3,"ok":true,"result":{"version":"0.1.0","auto_pause":true,
    "pause_timeout_ms":1000,"hwdec":"auto-safe","outputs":[...]}}
```

### `get_config`
Gibt den Inhalt der `config.toml` als JSON zurück (siehe Abschnitt Config).

### `set_wallpaper`
Setzt Bild oder Video. Wird in der Config gespeichert und beim nächsten Start wiederhergestellt.

| Parameter | Typ                            | Pflicht | Bedeutung                                                                                                |
| --------- | ------------------------------ | ------- | -------------------------------------------------------------------------------------------------------- |
| `path`    | String                         | ja      | Pfad zu Bild oder Video (wird in einen absoluten Pfad umgewandelt)                                       |
| `output`  | String                         | nein    | Monitorname. **Fehlt er, gilt die Einstellung als Standard für alle Monitore ohne eigenen Eintrag.**     |
| `mode`    | `"fill"`, `"fit"`, `"stretch"` | nein    | `fill` = füllen und zuschneiden (Standard), `fit` = komplett sichtbar mit Rändern, `stretch` = verzerren |
| `mute`    | Bool                           | nein    | Ton aus (Standard `true`)                                                                                |
| `volume`  | 0 bis 100                      | nein    | Lautstärke (Standard 0)                                                                                  |

Nicht angegebene Werte werden vom bisherigen Eintrag (bzw. vom Standard) übernommen.
Ändern sich nur `mode`/`mute`/`volume`, wird nicht neu geladen.

```json
→ {"id":4,"cmd":"set_wallpaper","output":"DP-1","path":"/home/me/loop.mp4","mode":"fill","mute":true}
← {"id":4,"ok":true,"result":{"wallpaper":{"path":"/home/me/loop.mp4","mode":"fill","mute":true,"volume":0}}}

→ {"id":5,"cmd":"set_wallpaper","path":"/home/me/bild.jpg"}
```

Fehler: `Datei ... nicht lesbar`, `... ist keine Datei`.
Ob mpv das Format tatsächlich abspielen kann, zeigt erst das Event `wallpaper_failed`.

### `clear_wallpaper`
Entfernt den Eintrag. Der Monitor fällt auf den Standard zurück, ohne Standard wird er schwarz.
```json
→ {"id":6,"cmd":"clear_wallpaper","output":"DP-1"}
→ {"id":7,"cmd":"clear_wallpaper"}        // entfernt den Standard
```

### `pause` / `resume`
Hält Wiedergabe an bzw. setzt fort. Ohne `output` gilt es für alle Monitore.
Der Zustand wird **nicht** gespeichert. Das automatische Pausieren ist davon unabhängig.
```json
→ {"id":8,"cmd":"pause","output":"DP-1"}
← {"id":8,"ok":true,"result":{"outputs":["DP-1"]}}
→ {"id":9,"cmd":"resume"}
```
Fehler: `Unbekannter Output`.

### `set_config`
Ändert globale Einstellungen (gespeichert). Alle Parameter sind optional.

| Parameter | Typ | Bedeutung |
|---|---|---|
| `auto_pause` | Bool | Automatisch pausieren, wenn der Desktop verdeckt ist |
| `pause_timeout_ms` | Zahl (mindestens 200) | So lange ohne Frame-Bestätigung, bevor pausiert wird |
| `hwdec` | String | mpv-Hardware-Decoding: `auto-safe` (Standard), `auto`, `vaapi`, `nvdec`, `no` |

Antwort: die gesamte Config. `hwdec` wirkt sofort auf laufende Player.

### `subscribe_events`
Ab jetzt schickt der Daemon Events auf dieser Verbindung. Gilt bis zum Trennen.
```json
→ {"id":10,"cmd":"subscribe_events"}
← {"id":10,"ok":true,"result":{"subscribed":true}}
```

### `quit`
Beendet den Daemon.

## Events

```json
{"event":"output_added","output":"DP-1","width":2560,"height":1440}
{"event":"output_removed","output":"DP-1"}
{"event":"wallpaper_changed","output":"DP-1","path":"/home/me/loop.mp4"}   // path: null = entfernt
{"event":"wallpaper_failed","output":"DP-1","error":"..."}
{"event":"paused","output":"DP-1","reason":"hidden"}     // reason: "hidden" | "user"
{"event":"resumed","output":"DP-1","reason":"hidden"}
```

## Config: `~/.wallGen/config.toml`

```toml
auto_pause = true
pause_timeout_ms = 1000
hwdec = "auto-safe"

[default]
path = "/home/me/.wallGen/bild.jpg"
mode = "fill"
mute = true
volume = 0

[outputs.DP-1]
path = "/home/me/.wallGen/loop.mp4"
mode = "fit"
mute = true
volume = 0
```

Ein Monitor nimmt seinen Eintrag unter `[outputs.NAME]`, sonst `[default]`.
Ist die Datei ungültig, wird sie als `config.toml.broken` gesichert und der Daemon
startet mit den Standardwerten.

## Beispiel: Kotlin

```kotlin
import java.net.StandardProtocolFamily
import java.net.UnixDomainSocketAddress
import java.nio.channels.Channels
import java.nio.channels.SocketChannel
import java.nio.file.Path

class DaemonClient : AutoCloseable {
    private val channel = SocketChannel.open(StandardProtocolFamily.UNIX).apply {
        connect(UnixDomainSocketAddress.of(Path.of(System.getProperty("user.home"), ".wallGen", "wallpaperd.sock")))
    }
    private val reader = Channels.newReader(channel, Charsets.UTF_8).buffered()
    private val writer = Channels.newWriter(channel, Charsets.UTF_8)
    private var nextId = 1

    /** Sendet einen Befehl (ohne "id") und gibt die Antwortzeile zurück. */
    @Synchronized
    fun send(cmdJsonBody: String): String? {
        writer.write("""{"id":${nextId++},$cmdJsonBody}""" + "\n")
        writer.flush()
        return reader.readLine()
    }

    override fun close() = channel.close()
}

// DaemonClient().use { it.send(""""cmd":"set_wallpaper","path":"/home/me/loop.mp4"""") }
```

Wenn du `subscribe_events` nutzt, mischen sich Events und Antworten auf derselben Verbindung.
Nutze dann einen eigenen Lese-Thread und ordne Antworten über `id` zu (Events haben `event`).

## Fehlersuche

| Problem | Ursache / Lösung |
|---|---|
| `ConnectException` | Daemon läuft nicht: `systemctl --user status wallpaperd` |
| „Ein Daemon läuft bereits“ | Zweiter Start: erst `systemctl --user stop wallpaperd` |
| Schwarzer Hintergrund | `wallpaper_failed`-Event bzw. Log prüfen (`journalctl --user -u wallpaperd`) |
| `hwdec` ist `no` | Software-Decoding: Codec/Treiber prüfen (unter Fedora ggf. RPM-Fusion-ffmpeg) |
| Pausiert nie | Compositor schickt weiter Frames an verdeckte Flächen, `pause_timeout_ms` testen |
