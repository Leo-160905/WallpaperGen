#!/usr/bin/env bash
# wallGen: Einrichtung fuer KDE Plasma (Wayland)
# Aufruf: wallgen-setup.sh install|uninstall|status [--no-build] [--no-service] [--restart-plasma]
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WALLGEN_DIR="$HOME/.wallGen"
BACKUP="$WALLGEN_DIR/plasma-backup.txt"
BIN_DIR="$HOME/.local/bin"
UNIT_DIR="$HOME/.config/systemd/user"
PLUGIN_ID="org.wallgen.transparent"
SCRIPT_ID="wallgen-stacking"
MIN_PLASMA="6.5"

BUILD=1
SERVICE=1
RESTART_PLASMA=0

info() { printf '\033[32m[INFO]\033[0m %s\n' "$*"; }
warn() { printf '\033[38;5;208m[WARN]\033[0m %s\n' "$*"; }
err()  { printf '\033[31m[FEHLER]\033[0m %s\n' "$*" >&2; }
die()  { err "$*"; exit 1; }

need() { command -v "$1" >/dev/null 2>&1 || die "Benoetigtes Programm fehlt: $1"; }

# true, wenn Version $1 >= $2
version_ge() { [ "$(printf '%s\n%s\n' "$2" "$1" | sort -V | head -n1)" = "$2" ]; }

preflight() {
    [ "${XDG_SESSION_TYPE:-}" = "wayland" ] \
        || die "Keine Wayland-Sitzung erkannt (XDG_SESSION_TYPE='${XDG_SESSION_TYPE:-}')"
    for c in kpackagetool6 kwriteconfig6 kreadconfig6 busctl systemctl plasmashell; do need "$c"; done

    local v
    v="$(plasmashell --version | grep -oE '[0-9]+\.[0-9]+(\.[0-9]+)?' | head -n1)"
    version_ge "$v" "$MIN_PLASMA" \
        || die "Plasma $v gefunden, benoetigt wird mindestens $MIN_PLASMA"
    info "Plasma $v"

    busctl --user status org.kde.plasmashell >/dev/null 2>&1 \
        || die "plasmashell laeuft nicht (kein D-Bus-Dienst gefunden)"
}

# --- Plasma per D-Bus steuern -------------------------------------------

plasma_js() {
    busctl --user call org.kde.plasmashell /PlasmaShell \
        org.kde.PlasmaShell evaluateScript s "$1"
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

install_package() {  # $1 = Typ, $2 = Ordner
    if ! kpackagetool6 --type "$1" --upgrade "$2" >/dev/null 2>&1; then
        kpackagetool6 --type "$1" --install "$2"
    fi
}

# --- Installieren ----------------------------------------------------------

build_daemon() {
    if ! command -v cargo >/dev/null 2>&1; then
        warn "cargo nicht gefunden: Daemon wird nicht gebaut (auf Bazzite ggf. in der Distrobox bauen)"
        return 0
    fi
    info "Baue Daemon (release) ..."
    cargo build --release --manifest-path "$ROOT/daemon/Cargo.toml"
    mkdir -p "$BIN_DIR"
    # Erst kopieren, dann umbenennen: funktioniert auch, wenn der Daemon gerade laeuft
    cp "$ROOT/daemon/target/release/wallpaperd" "$BIN_DIR/wallpaperd.new"
    chmod 755 "$BIN_DIR/wallpaperd.new"
    mv -f "$BIN_DIR/wallpaperd.new" "$BIN_DIR/wallpaperd"
    info "Daemon installiert nach $BIN_DIR/wallpaperd"
}

install_service() {
    [ -x "$BIN_DIR/wallpaperd" ] || { warn "Kein Daemon unter $BIN_DIR/wallpaperd, Dienst wird uebersprungen"; return 0; }
    mkdir -p "$UNIT_DIR"
    cat > "$UNIT_DIR/wallpaperd.service" <<EOF
[Unit]
Description=wallGen Live Wallpaper Daemon
After=graphical-session.target
PartOf=graphical-session.target

[Service]
ExecStart=$BIN_DIR/wallpaperd
Restart=on-failure

[Install]
WantedBy=graphical-session.target
EOF
    systemctl --user daemon-reload
    systemctl --user enable wallpaperd.service
    systemctl --user restart wallpaperd.service
    info "Dienst wallpaperd.service aktiviert und gestartet"
}

cmd_install() {
    preflight
    mkdir -p "$WALLGEN_DIR"

    info "Installiere Plasma-Plugin und KWin-Script ..."
    install_package Plasma/Wallpaper "$ROOT/plasma/wallgen-transparent"
    install_package KWin/Script "$ROOT/plasma/wallgen-stacking"

    kwriteconfig6 --file kwinrc --group Plugins --key "${SCRIPT_ID}Enabled" true
    kwin_reconfigure
    info "KWin-Script aktiviert"

    local current need_restart=0
    current="$(list_desktops)"
    [ -n "$current" ] || die "Keine Plasma-Desktops gefunden (Ausgabe von 'status' bitte pruefen)"

    # Backup der bisherigen Hintergrundtypen, aber nur einmal
    if [ ! -s "$BACKUP" ]; then
        printf '%s\n' "$current" | grep -v "=$PLUGIN_ID\$" > "$BACKUP" || true
        info "Bisherige Hintergrundtypen gesichert in $BACKUP"
    fi

    if printf '%s\n' "$current" | grep -qv "=$PLUGIN_ID\$"; then
        set_plugin_all "$PLUGIN_ID"
        need_restart=1
        info "Hintergrundtyp auf 'wallGen (transparent)' gestellt"
    else
        info "Hintergrundtyp ist bereits gesetzt"
    fi

    [ "$BUILD" = 1 ] && build_daemon
    [ "$SERVICE" = 1 ] && install_service

    if [ "$need_restart" = 1 ] || [ "$RESTART_PLASMA" = 1 ]; then
        warn "Plasma wird einmal neu gestartet (Panel flackert kurz)"
        systemctl --user restart plasma-plasmashell.service
    fi
    info "Fertig."
}

# --- Deinstallieren ----------------------------------------------------------

cmd_uninstall() {
    preflight

    systemctl --user disable --now wallpaperd.service 2>/dev/null || true
    rm -f "$UNIT_DIR/wallpaperd.service"
    systemctl --user daemon-reload

    if [ -s "$BACKUP" ]; then
        while IFS== read -r id plugin; do
            [ -n "$id" ] && [ -n "$plugin" ] && set_plugin_for "$id" "$plugin"
        done < "$BACKUP"
        info "Hintergrundtypen aus dem Backup wiederhergestellt"
    fi
    # Alles, was noch auf unserem Plugin steht, bekommt den Standard
    if list_desktops | grep -q "=$PLUGIN_ID\$"; then
        set_plugin_all "org.kde.image"
        info "Verbliebene Desktops auf org.kde.image gestellt"
    fi

    kwriteconfig6 --file kwinrc --group Plugins --key "${SCRIPT_ID}Enabled" false
    kwin_reconfigure
    kpackagetool6 --type KWin/Script --remove "$SCRIPT_ID" >/dev/null 2>&1 || true
    kpackagetool6 --type Plasma/Wallpaper --remove "$PLUGIN_ID" >/dev/null 2>&1 || true

    rm -f "$BACKUP" "$BIN_DIR/wallpaperd"

    warn "Plasma wird neu gestartet"
    systemctl --user restart plasma-plasmashell.service
    info "Deinstalliert."
}

# --- Status -------------------------------------------------------------------

cmd_status() {
    info "Plasma:      $(plasmashell --version 2>/dev/null || echo '?')"
    info "Session:     ${XDG_SESSION_TYPE:-?}"
    info "KWin-Script: $(kreadconfig6 --file kwinrc --group Plugins --key "${SCRIPT_ID}Enabled" --default false)"
    info "Daemon:      $(systemctl --user is-active wallpaperd.service 2>/dev/null || true)"
    info "Desktops (ID=Plugin):"
    list_desktops | sed 's/^/             /'
}

# --- Einstieg -------------------------------------------------------------------

usage() {
    cat <<EOF
Aufruf: $(basename "$0") <install|uninstall|status> [Optionen]

  install     Plugin, KWin-Script, Daemon und Dienst einrichten
  uninstall   Alles zuruecksetzen
  status      Aktuellen Zustand anzeigen

Optionen (nur install):
  --no-build        Daemon nicht bauen
  --no-service      systemd-Dienst nicht einrichten
  --restart-plasma  plasmashell in jedem Fall neu starten
EOF
}

cmd="${1:-help}"; shift || true
for arg in "$@"; do
    case "$arg" in
        --no-build) BUILD=0 ;;
        --no-service) SERVICE=0 ;;
        --restart-plasma) RESTART_PLASMA=1 ;;
        *) die "Unbekannte Option: $arg" ;;
    esac
done

case "$cmd" in
    install)   cmd_install ;;
    uninstall) cmd_uninstall ;;
    status)    preflight; cmd_status ;;
    *)         usage ;;
esac
