// Alle Desktop-Flaechen, die NICHT von plasmashell stammen (also unser Daemon),
// muessen unter dem Plasma-Desktop desselben Monitors bleiben.
const done = new Set();

function isPlasmaDesktop(w) {
    return w.desktopWindow && String(w.resourceClass).indexOf("plasmashell") !== -1;
}

function apply() {
    const all = workspace.stackingOrder;
    const plasma = all.filter(isPlasmaDesktop);
    const others = all.filter(w => w.desktopWindow && !isPlasmaDesktop(w));

    for (const p of plasma) {
        for (const o of others) {
            if (o.output !== p.output) continue;
            const key = o.internalId.toString() + ">" + p.internalId.toString();
            if (done.has(key)) continue;
            done.add(key);
            workspace.constrain(o, p);   // o muss unter p bleiben
            print("wallgen: " + o.resourceClass + " liegt jetzt unter " + p.resourceClass);
        }
    }
}

function watch(w) {
    apply();
    // Manche Eigenschaften (z. B. die Fensterklasse) sind erst etwas spaeter gesetzt
    if (w.windowClassChanged) w.windowClassChanged.connect(apply);
}

workspace.windowAdded.connect(watch);
for (const w of workspace.stackingOrder) watch(w);
print("wallgen: Script geladen");
