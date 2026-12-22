// SnowCat KWin Window Bridge (KDE Plasma 6 Wayland)
// Sends active and visible normal window geometry to dev.snowcat.KWinBridge over D-Bus.

const DBUS_SERVICE = "dev.snowcat.KWinBridge";
const DBUS_PATH = "/dev/snowcat/KWinBridge";
const DBUS_IFACE = "dev.snowcat.KWinBridge";

const MIN_WIDTH = 320;
const MIN_HEIGHT = 200;

const idMap = new Map();
const winById = new Map();
let nextId = 1;

function getWindowNumericId(win) {
    const key = String(win.internalId || win.windowId || "");
    if (!key) {
        return 0;
    }
    let id = idMap.get(key);
    if (!id) {
        id = nextId++;
        idMap.set(key, id);
    }
    winById.set(id, win);
    return id;
}

function isTrackable(win) {
    if (!win) return false;
    if (!win.normalWindow) return false;
    if (win.minimized || win.skipTaskbar || win.specialWindow) return false;
    if (win.transient) return false;
    return true;
}

function serializeWindow(win) {
    if (!isTrackable(win)) return null;
    const g = win.frameGeometry;
    if (!g || g.width < MIN_WIDTH || g.height < MIN_HEIGHT) return null;

    let monitorTop = 0;
    try {
        if (win.output && win.output.geometry) {
            monitorTop = Math.round(win.output.geometry.y);
        }
    } catch (_e) {
        monitorTop = 0;
    }

    let maximized = false;
    try {
        if (typeof win.maximizeMode === "number") {
            maximized = (win.maximizeMode & 1) !== 0 || win.maximizeMode === 3;
        }
    } catch (_e) {
        maximized = false;
    }

    return {
        id: getWindowNumericId(win),
        x: Math.round(g.x),
        y: Math.round(g.y),
        w: Math.round(g.width),
        h: Math.round(g.height),
        monitor_top: monitorTop,
        maximized: maximized,
        fullscreen: Boolean(win.fullScreen),
    };
}

function sendSnapshot() {
    const activeWin = workspace.activeWindow;
    const activeId = activeWin && isTrackable(activeWin) ? getWindowNumericId(activeWin) : null;

    const list = workspace.stackingOrder || workspace.windowList();
    const windows = [];
    for (let i = 0; i < list.length; i++) {
        const entry = serializeWindow(list[i]);
        if (entry) {
            windows.push(entry);
        }
    }

    const payload = JSON.stringify({ active: activeId, windows: windows });
    callDBus(DBUS_SERVICE, DBUS_PATH, DBUS_IFACE, "UpdateWindows", payload);

    callDBus(DBUS_SERVICE, DBUS_PATH, DBUS_IFACE, "PollFocusRequest", function (focusId) {
        if (focusId && focusId > 0) {
            const target = winById.get(Number(focusId));
            if (target) {
                workspace.activeWindow = target;
            }
        }
    });
}

function watchWindow(win) {
    if (!win) return;
    if (win.frameGeometryChanged) {
        win.frameGeometryChanged.connect(sendSnapshot);
    }
    if (win.fullScreenChanged) {
        win.fullScreenChanged.connect(sendSnapshot);
    }
    if (win.maximizedChanged) {
        win.maximizedChanged.connect(sendSnapshot);
    }
    if (win.minimizedChanged) {
        win.minimizedChanged.connect(sendSnapshot);
    }
    if (win.closed) {
        win.closed.connect(function () {
            const key = String(win.internalId || win.windowId || "");
            const id = idMap.get(key);
            if (id) {
                idMap.delete(key);
                winById.delete(id);
            }
            sendSnapshot();
        });
    }
}

const existing = workspace.windowList();
for (let i = 0; i < existing.length; i++) {
    watchWindow(existing[i]);
}

workspace.windowAdded.connect(function (win) {
    watchWindow(win);
    sendSnapshot();
});
workspace.windowRemoved.connect(sendSnapshot);
workspace.windowActivated.connect(sendSnapshot);

sendSnapshot();
