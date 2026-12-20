#!/usr/bin/env bash
# wallGen-Setup: richtet Daemon, Plasma-Plugin und KWin-Scripts ein.
#
#   wallgen-setup.sh install   [--no-build] [--no-service] [--no-plasma-restart]
#   wallgen-setup.sh uninstall
#   wallgen-setup.sh status
#   wallgen-setup.sh installer        Quellbaum: erzeugt dist/wallgen-installer.run
set -Eeuo pipefail

# ---------------------------------------------------------------------------
# Pfade. Quellbaum: scripts/ liegt neben daemon/ und plasma/.
# Bundle (aus dem Installer): bin/ und plasma/ liegen neben dem Script.
# ---------------------------------------------------------------------------
SELF="$(readlink -f "${BASH_SOURCE[0]}")"
SELF_DIR="$(dirname "$SELF")"
if [ -x "$SELF_DIR/bin/wallpaperd" ]; then
    MODE="bundle"
    ROOT="$SELF_DIR"
    BINARY_SRC="$ROOT/bin/wallpaperd"
else
    MODE="source"
    ROOT="$(cd "$SELF_DIR/.." && pwd)"
    BINARY_SRC="$ROOT/daemon/target/release/wallpaperd"
fi
PLASMA_SRC="$ROOT/plasma"

WALLGEN_DIR="$HOME/.pixora/.wallGen"
DATA_DIR="$HOME/.local/share/wallgen"
BIN_DIR="$HOME/.local/bin"
UNIT_DIR="$HOME/.config/systemd/user"
BACKUP="$WALLGEN_DIR/plasma-backup.txt"
LOG="$WALLGEN_DIR/setup.log"

PLUGIN_ID="org.wallgen.transparent"
KWIN_SCRIPTS=("wallgen-stacking" "wallgen-visibility")
MIN_PLASMA="6.5"

BUILD=1
SERVICE=1
PLASMA_RESTART=1

mkdir -p "$WALLGEN_DIR"

# ---------------------------------------------------------------------------
# Ausgabe
# ---------------------------------------------------------------------------
STEP=0
log()  { printf '%s %s\n' "$(date '+%F %T')" "$*" >> "$LOG" 2>/dev/null || true; }
info() { printf '\033[32m[INFO]\033[0m  %s\n' "$*"; log "INFO  $*"; }
warn() { printf '\033[38;5;208m[WARN]\033[0m  %s\n' "$*"; log "WARN  $*"; }
err()  { printf '\033[31m[FEHLER]\033[0m %s\n' "$*" >&2; log "ERROR $*"; }
die()  { err "$*"; exit 1; }
step() { STEP=$((STEP + 1)); printf '\n\033[1m[%d] %s\033[0m\n' "$STEP" "$*"; log "STEP  $*"; }

trap 'err "Abbruch in Zeile $LINENO: $BASH_COMMAND"; err "Protokoll: $LOG"' ERR

need() {
    command -v "$1" >/dev/null 2>&1 || die "Benötigtes Programm fehlt: $1 ${2:-}"
}

# true, wenn Version $1 >= $2
version_ge() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" = "$2" ]; }

# ---------------------------------------------------------------------------
# Prüfungen
# ---------------------------------------------------------------------------
preflight() {
    step "Voraussetzungen prüfen"
    [ "${XDG_SESSION_TYPE:-}" = "wayland" ] \
        || die "Keine Wayland-Sitzung (XDG_SESSION_TYPE='${XDG_SESSION_TYPE:-}'). Bitte in der Plasma-Sitzung ausführen."
    for c in kpackagetool6 kwriteconfig6 kreadconfig6 busctl systemctl plasmashell ldd; do
        need "$c"
    done

    local v
    v="$(plasmashell --version | grep -oE '[0-9]+\.[0-9]+(\.[0-9]+)?' | head -n1)"
    version_ge "$v" "$MIN_PLASMA" || die "Plasma $v gefunden, benötigt wird mindestens $MIN_PLASMA"
    info "Plasma $v, Wayland-Sitzung"

    busctl --user status org.kde.plasmashell >/dev/null 2>&1 \
        || die "plasmashell läuft nicht (D-Bus-Dienst org.kde.plasmashell fehlt)"
    busctl --user status org.kde.KWin >/dev/null 2>&1 \
        || die "KWin nicht per D-Bus erreichbar"
}

# ---------------------------------------------------------------------------
# Plasma / KWin über D-Bus steuern
# ---------------------------------------------------------------------------
plasma_js() {
    busctl --user call org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell evaluateScript s "$1"
}

# Ausgabe: eine Zeile pro Desktop, Format "ID=PLUGIN"
list_desktops() {
    plasma_js 'var r=[];var ds=desktops();for(var i=0;i<ds.length;i++){r.push(ds[i].id+"="+ds[i].wallpaperPlugin);}print(r.join(" "));' \
        | grep -oE '[0-9]+=[A-Za-z0-9_.-]+' || true
}

set_plugin_all() {
    plasma_js "var ds=desktops();for(var i=0;i<ds.length;i++){ds[i].wallpaperPlugin='$1';ds[i].reloadConfig();}" >/dev/null
}

set_plugin_for() {   # $1 = Desktop-ID, $2 = Plugin
    plasma_js "var ds=desktops();for(var i=0;i<ds.length;i++){if(ds[i].id==$1){ds[i].wallpaperPlugin='$2';ds[i].reloadConfig();}}" >/dev/null
}

kwin_reconfigure() {
    busctl --user call org.kde.KWin /KWin org.kde.KWin reconfigure >/dev/null
}

kwin_script_enable() {   # $1 = Script-ID, $2 = true|false
    kwriteconfig6 --file kwinrc --group Plugins --key "${1}Enabled" "$2"
}

# Aus- und wieder einschalten, damit die Scripts neu laden und ihren Zustand senden
reload_kwin_scripts() {
    local s
    for s in "${KWIN_SCRIPTS[@]}"; do kwin_script_enable "$s" false; done
    kwin_reconfigure
    sleep 1
    for s in "${KWIN_SCRIPTS[@]}"; do kwin_script_enable "$s" true; done
    kwin_reconfigure
}

wait_for_plasma() {
    local i
    for i in $(seq 1 60); do
        busctl --user status org.kde.plasmashell >/dev/null 2>&1 && return 0
        sleep 0.5
    done
    return 1
}

restart_plasma() {
    warn "Plasma wird neu gestartet (Panel flackert kurz) ..."
    systemctl --user restart plasma-plasmashell.service
    sleep 1
    wait_for_plasma || die "plasmashell ist nach dem Neustart nicht zurückgekehrt"
    sleep 3
    info "Plasma läuft wieder"
}

install_package() {   # $1 = Typ, $2 = Ordner
    [ -d "$2" ] || die "Paketordner fehlt: $2"
    local out
    if out="$(kpackagetool6 --type "$1" --upgrade "$2" 2>&1)"; then
        log "$out"
        return 0
    fi
    log "upgrade fehlgeschlagen (ok bei Erstinstallation): $out"
    if ! out="$(kpackagetool6 --type "$1" --install "$2" 2>&1)"; then
        err "$out"
        die "Paket $2 konnte nicht installiert werden"
    fi
    log "$out"
}

# ---------------------------------------------------------------------------
# Daemon
# ---------------------------------------------------------------------------
ensure_binary() {
    step "Daemon bereitstellen ($MODE)"
    if [ "$MODE" = "source" ] && [ "$BUILD" = 1 ]; then
        [ -f "$ROOT/daemon/Cargo.toml" ] \
            || die "Kein Quellbaum gefunden ($ROOT/daemon/Cargo.toml). Nutze den Installer (wallgen-installer.run)."
        need cargo "(Rust installieren: https://rustup.rs)"
        info "Baue Daemon (release), das dauert beim ersten Mal ein paar Minuten ..."
        cargo build --release --manifest-path "$ROOT/daemon/Cargo.toml"
    fi
    [ -x "$BINARY_SRC" ] || die "Daemon-Binary fehlt: $BINARY_SRC (ohne --no-build erneut ausführen)"

    local missing
    missing="$(ldd "$BINARY_SRC" 2>/dev/null | grep 'not found' || true)"
    if [ -n "$missing" ]; then
        err "Dem Daemon fehlen Systembibliotheken:"
        printf '%s\n' "$missing" >&2
        die "Bitte installieren (Fedora: RPM Fusion Free aktivieren, dann 'sudo dnf install mpv-libs'). Auf Bazzite siehe Dokumentation."
    fi
    info "Binary OK: $BINARY_SRC"
}

install_binary() {
    mkdir -p "$BIN_DIR"
    cp "$BINARY_SRC" "$BIN_DIR/wallpaperd.new"
    chmod 755 "$BIN_DIR/wallpaperd.new"
    mv -f "$BIN_DIR/wallpaperd.new" "$BIN_DIR/wallpaperd"   # funktioniert auch bei laufendem Daemon
    info "Daemon installiert: $BIN_DIR/wallpaperd"
}

install_service() {
    mkdir -p "$UNIT_DIR"
    cat > "$UNIT_DIR/wallpaperd.service" <<EOF
[Unit]
Description=wallGen Live Wallpaper Daemon
After=graphical-session.target
PartOf=graphical-session.target
StartLimitIntervalSec=0

[Service]
ExecStart=$BIN_DIR/wallpaperd
Environment=RUST_LOG=info
Restart=on-failure
RestartSec=2

[Install]
WantedBy=graphical-session.target
EOF
    systemctl --user daemon-reload
    systemctl --user enable wallpaperd.service >/dev/null 2>&1
    systemctl --user restart wallpaperd.service
    info "Dienst wallpaperd.service aktiviert und gestartet"
}

verify() {
    step "Ergebnis prüfen"
    local i ok=0
    for i in $(seq 1 30); do
        if busctl --user status org.wallgen.Daemon >/dev/null 2>&1; then ok=1; break; fi
        sleep 0.5
    done
    if [ "$ok" = 1 ]; then
        info "Daemon läuft und ist per D-Bus erreichbar"
    else
        warn "Daemon antwortet nicht. Log ansehen: journalctl --user -u wallpaperd -n 50 --no-pager"
        return 0
    fi
    [ -S "$WALLGEN_DIR/wallpaperd.sock" ] && info "IPC-Socket vorhanden" \
        || warn "IPC-Socket fehlt: $WALLGEN_DIR/wallpaperd.sock"
}

install_self() {
    mkdir -p "$DATA_DIR" "$BIN_DIR"
    if [ "$SELF" != "$DATA_DIR/wallgen-setup.sh" ]; then
        install -m 755 "$SELF" "$DATA_DIR/wallgen-setup.sh"
    fi
    ln -sf "$DATA_DIR/wallgen-setup.sh" "$BIN_DIR/wallgen-setup"
}

# ---------------------------------------------------------------------------
# Befehle
# ---------------------------------------------------------------------------
cmd_install() {
    preflight
    ensure_binary

    step "Plasma-Plugin und KWin-Scripts installieren"
    install_package Plasma/Wallpaper "$PLASMA_SRC/wallgen-transparent"
    local s
    for s in "${KWIN_SCRIPTS[@]}"; do
        install_package KWin/Script "$PLASMA_SRC/$s"
        kwin_script_enable "$s" true
        info "KWin-Script $s aktiviert"
    done
    kwin_reconfigure

    step "Hintergrundtyp umstellen"
    local current need_restart=0
    current="$(list_desktops)"
    [ -n "$current" ] || die "Keine Plasma-Desktops gefunden. Prüfen mit: busctl --user call org.kde.plasmashell /PlasmaShell org.kde.PlasmaShell evaluateScript s 'print(desktops().length)'"

    if [ ! -s "$BACKUP" ]; then
        printf '%s\n' "$current" | grep -v "=$PLUGIN_ID\$" > "$BACKUP" || true
        info "Bisherige Hintergrundtypen gesichert: $BACKUP"
    fi
    if printf '%s\n' "$current" | grep -qv "=$PLUGIN_ID\$"; then
        set_plugin_all "$PLUGIN_ID"
        need_restart=1
        info "Hintergrundtyp auf 'wallGen (transparent)' gestellt"
    else
        info "Hintergrundtyp ist bereits gesetzt"
    fi

    if [ "$need_restart" = 1 ] && [ "$PLASMA_RESTART" = 1 ]; then
        restart_plasma
    fi

    if [ "$SERVICE" = 1 ]; then
        step "Daemon einrichten und starten"
        install_binary
        install_service
    fi

    step "KWin-Scripts neu laden"
    reload_kwin_scripts
    info "Scripts neu geladen"

    verify
    install_self
    printf '\n'
    info "Fertig. Später deinstallieren mit: wallgen-setup uninstall"
}

cmd_uninstall() {
    preflight

    step "Daemon entfernen"
    systemctl --user disable --now wallpaperd.service >/dev/null 2>&1 || true
    rm -f "$UNIT_DIR/wallpaperd.service" "$BIN_DIR/wallpaperd"
    systemctl --user daemon-reload

    step "Hintergrundtyp wiederherstellen"
    if [ -s "$BACKUP" ]; then
        local id plugin
        while IFS== read -r id plugin; do
            if [ -n "$id" ] && [ -n "$plugin" ]; then set_plugin_for "$id" "$plugin"; fi
        done < "$BACKUP"
        info "Aus dem Backup wiederhergestellt"
    fi
    if list_desktops | grep -q "=$PLUGIN_ID\$"; then
        set_plugin_all "org.kde.image"
        info "Verbliebene Desktops auf org.kde.image gestellt"
    fi

    step "KWin-Scripts und Plugin entfernen"
    local s
    for s in "${KWIN_SCRIPTS[@]}"; do
        kwin_script_enable "$s" false
        kpackagetool6 --type KWin/Script --remove "$s" >/dev/null 2>&1 || true
    done
    kwin_reconfigure
    kpackagetool6 --type Plasma/Wallpaper --remove "$PLUGIN_ID" >/dev/null 2>&1 || true

    rm -f "$BACKUP" "$BIN_DIR/wallgen-setup"
    rm -rf "$DATA_DIR"

    restart_plasma
    info "Deinstalliert. Die Konfiguration in $WALLGEN_DIR bleibt erhalten."
}

cmd_status() {
    preflight
    step "Status"
    info "Modus:       $MODE"
    local s
    for s in "${KWIN_SCRIPTS[@]}"; do
        info "KWin-Script: $s = $(kreadconfig6 --file kwinrc --group Plugins --key "${s}Enabled" --default false)"
    done
    info "Dienst:      $(systemctl --user is-active wallpaperd.service 2>/dev/null || true)"
    if busctl --user status org.wallgen.Daemon >/dev/null 2>&1; then
        info "D-Bus:       org.wallgen.Daemon erreichbar"
    else
        warn "D-Bus:       org.wallgen.Daemon NICHT erreichbar"
    fi
    [ -S "$WALLGEN_DIR/wallpaperd.sock" ] && info "Socket:      vorhanden" || warn "Socket:      fehlt"
    if [ -x "$BIN_DIR/wallpaperd" ]; then
        local missing
        missing="$(ldd "$BIN_DIR/wallpaperd" 2>/dev/null | grep 'not found' || true)"
        [ -z "$missing" ] && info "Bibliotheken: vollständig" || warn "Bibliotheken fehlen: $missing"
    fi
    info "Desktops (ID=Plugin):"
    list_desktops | sed 's/^/             /'
}

# Erzeugt EINE ausführbare Datei, die alles enthält (Binary, Plugins, Scripts, Setup).
cmd_installer() {
    [ "$MODE" = "source" ] || die "Der Installer kann nur im Quellbaum erzeugt werden"
    need cargo
    need tar
    step "Baue Release-Binary"
    cargo build --release --manifest-path "$ROOT/daemon/Cargo.toml"

    step "Erzeuge Installer"
    local stage dist out
    stage="$(mktemp -d)"
    dist="$ROOT/dist"
    out="$dist/wallgen-installer.run"
    mkdir -p "$stage/bin" "$dist"
    cp "$BINARY_SRC" "$stage/bin/wallpaperd"
    cp -r "$ROOT/plasma" "$stage/plasma"
    cp "$SELF" "$stage/wallgen-setup.sh"
    chmod 755 "$stage/wallgen-setup.sh" "$stage/bin/wallpaperd"
    tar -C "$stage" -czf "$stage.tar.gz" .

    {
        cat <<'STUB'
#!/usr/bin/env bash
# wallGen Installer (selbstextrahierend)
# Aufruf: ./wallgen-installer.run [install|uninstall|status]
set -euo pipefail
TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT
START="$(( $(grep -an '^__PAYLOAD__$' "$0" | head -n1 | cut -d: -f1) + 1 ))"
tail -n +"$START" "$0" | tar -xz -C "$TMP"
chmod +x "$TMP/wallgen-setup.sh" "$TMP/bin/wallpaperd"
if [ "$#" -eq 0 ]; then set -- install; fi
"$TMP/wallgen-setup.sh" "$@"
exit $?
STUB
        echo "__PAYLOAD__"
        cat "$stage.tar.gz"
    } > "$out"
    chmod 755 "$out"
    rm -rf "$stage" "$stage.tar.gz"

    info "Fertig: $out ($(du -h "$out" | cut -f1))"
    info "Ausführen mit: $out"
}

usage() {
    cat <<EOF
Aufruf: $(basename "$0") <install|uninstall|status|installer> [Optionen]

  install     Alles einrichten (Daemon, Plugin, KWin-Scripts, Dienst)
  uninstall   Alles zurücksetzen
  status      Aktuellen Zustand prüfen
  installer   (Quellbaum) einzelne Datei dist/wallgen-installer.run erzeugen

Optionen für install:
  --no-build           Daemon nicht neu bauen (Quellbaum)
  --no-service         Daemon nicht als Dienst einrichten
  --no-plasma-restart  plasmashell nicht neu starten
EOF
}

cmd="${1:-help}"
shift || true
for arg in "$@"; do
    case "$arg" in
        --no-build) BUILD=0 ;;
        --no-service) SERVICE=0 ;;
        --no-plasma-restart) PLASMA_RESTART=0 ;;
        *) die "Unbekannte Option: $arg" ;;
    esac
done

case "$cmd" in
    install)   cmd_install ;;
    uninstall) cmd_uninstall ;;
    status)    cmd_status ;;
    installer) cmd_installer ;;
    *)         usage ;;
esac
