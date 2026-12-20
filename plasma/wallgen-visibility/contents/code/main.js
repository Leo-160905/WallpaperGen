// Meldet pro Monitor, ob ein normales Fenster (maximiert oder Vollbild) den Desktop
// komplett verdeckt, per D-Bus an den wallGen-Daemon.
//
// Debug: journalctl -b -f _COMM=kwin_wayland | grep wallgen-visibility

const SERVICE = "org.wallgen.Daemon";
const PATH = "/org/wallgen/Daemon";
const IFACE = "org.wallgen.Daemon1";
const TOLERANCE = 2;          // Pixel Toleranz beim Vergleich der Geometrie
const RESEND_MS = 5000;       // gleichen Zustand nach dieser Zeit erneut senden (Daemon-Neustart)

const lastState = {};         // Monitorname -> { covered, at }
const watched = new Set();    // Fenster, deren Signale schon verbunden sind

// Zählt das Fenster überhaupt als "verdeckend"?
function isRelevant(w) {
    return w.normalWindow
    && !w.minimized
    && !w.hidden
    && !w.hiddenByShowDesktop;   // undefined = false, falls die Eigenschaft fehlt
}

function onDesktop(w, desktop) {
    if (w.onAllDesktops) return true;
    return w.desktops.some(d => d.id === desktop.id);
}

// Deckt das Fenster den nutzbaren Bereich des Monitors (ohne Panels) komplett ab?
function covers(w, area) {
    const g = w.frameGeometry;
    return g.x <= area.x + TOLERANCE
    && g.y <= area.y + TOLERANCE
    && g.x + g.width >= area.x + area.width - TOLERANCE
    && g.y + g.height >= area.y + area.height - TOLERANCE;
}

function isCovered(output) {
    const desktop = workspace.currentDesktopForScreen
    ? workspace.currentDesktopForScreen(output)
    : workspace.currentDesktop;
    const area = workspace.clientArea(KWin.MaximizeArea, output, desktop);
    return workspace.stackingOrder.some(w =>
    isRelevant(w)
    && w.output && w.output.name === output.name
    && onDesktop(w, desktop)
    && covers(w, area));
}

function update() {
    try {
        const now = Date.now();
        for (const output of workspace.screens) {
            const covered = isCovered(output);
            const last = lastState[output.name];
            if (last && last.covered === covered && now - last.at < RESEND_MS) continue;
            lastState[output.name] = { covered: covered, at: now };
            callDBus(SERVICE, PATH, IFACE, "SetCovered", output.name, covered);
            if (!last || last.covered !== covered) {
                print("wallgen-visibility: " + output.name + " covered=" + covered);
            }
        }
    } catch (e) {
        print("wallgen-visibility Fehler: " + e);
    }
}

const SIGNALS = [
    "fullScreenChanged", "minimizedChanged", "frameGeometryChanged", "desktopsChanged",
"outputChanged", "hiddenChanged", "maximizedChanged", "hiddenByShowDesktopChanged",
];

function watch(w) {
    const id = w.internalId.toString();
    if (watched.has(id)) return;
    watched.add(id);
    for (const name of SIGNALS) {
        if (w[name]) w[name].connect(update);
    }
}

workspace.windowAdded.connect(function (w) { watch(w); update(); });
workspace.windowRemoved.connect(function (w) {
    watched.delete(w.internalId.toString());
    update();
});
workspace.currentDesktopChanged.connect(update);
workspace.screensChanged.connect(update);
workspace.windowActivated.connect(update);

for (const w of workspace.stackingOrder) watch(w);
update();
print("wallgen-visibility: Script geladen");
