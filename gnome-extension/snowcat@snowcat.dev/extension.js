import Clutter from 'gi://Clutter';
import Cogl from 'gi://Cogl';
import GLib from 'gi://GLib';
import Gio from 'gi://Gio';
import Meta from 'gi://Meta';
import St from 'gi://St';

import {Extension} from 'resource:///org/gnome/shell/extensions/extension.js';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';
import * as PanelMenu from 'resource:///org/gnome/shell/ui/panelMenu.js';
import * as PopupMenu from 'resource:///org/gnome/shell/ui/popupMenu.js';

const MSG_SET_GEOMETRY = 0x01;
const MSG_SET_VISIBLE = 0x02;
const MSG_SET_RECTS = 0x03;
const MSG_FRAME = 0x04;
const MSG_FOCUS_WINDOW = 0x05;
const MSG_SET_TRACKED = 0x06;
const MSG_TRAY_SYNC = 0x07;
const MSG_TRAY_ICON = 0x08;
const MSG_FRAME_SHM = 0x09;

const EVT_WINDOWS = 0x10;
const EVT_MOUSE = 0x11;
const EVT_MENU_ACTION = 0x12;

const MIN_WINDOW_WIDTH = 320;
const MIN_WINDOW_HEIGHT = 200;

const PALETTES = [
    {id: 'orange_tabby', label: 'Orange Tabby'},
    {id: 'black', label: 'Black'},
    {id: 'white', label: 'White'},
    {id: 'tuxedo', label: 'Tuxedo'},
];

const decoder = new TextDecoder('utf-8');
const encoder = new TextEncoder();

function socketPath() {
    const runtimeDir = GLib.get_user_runtime_dir();
    if (runtimeDir && runtimeDir.length > 0)
        return GLib.build_filenamev([runtimeDir, 'snowcat.sock']);
    return `/tmp/snowcat-${GLib.get_user_name()}.sock`;
}

function shmPath() {
    const runtimeDir = GLib.get_user_runtime_dir();
    if (runtimeDir && runtimeDir.length > 0)
        return GLib.build_filenamev([runtimeDir, 'snowcat-fb.shm']);
    return `/tmp/snowcat-fb-${GLib.get_user_name()}.shm`;
}

function getCoglContext() {
    try {
        const backend = global.stage.context?.get_backend?.();
        if (backend?.get_cogl_context)
            return backend.get_cogl_context();
    } catch (_e) {
        // Fallback below
    }
    try {
        return Clutter.get_default_backend().get_cogl_context();
    } catch (_e) {
        return null;
    }
}

function isWindowMaximizedVert(win) {
    if ('maximized_vertically' in win)
        return Boolean(win.maximized_vertically);
    if (typeof win.is_maximized === 'function')
        return Boolean(win.is_maximized());
    if (typeof win.get_maximized === 'function')
        return (win.get_maximized() & Meta.MaximizeFlags.VERTICAL) !== 0;
    return false;
}

function isIgnoredWindow(win) {
    if (!win)
        return true;
    const type = win.get_window_type();
    if (type !== Meta.WindowType.NORMAL)
        return true;
    if (win.minimized || win.is_hidden?.())
        return true;
    if (win.get_transient_for())
        return true;
    if (win.is_skip_taskbar?.())
        return true;
    return false;
}

function serializeWindow(win) {
    if (isIgnoredWindow(win))
        return null;
    const rect = win.get_frame_rect();
    if (!rect || rect.width < MIN_WINDOW_WIDTH || rect.height < MIN_WINDOW_HEIGHT)
        return null;
    let monitorTop = 0;
    try {
        const monIdx = win.get_monitor();
        const monGeom = global.display.get_monitor_geometry(monIdx);
        if (monGeom)
            monitorTop = monGeom.y;
    } catch (_e) {
        monitorTop = 0;
    }
    return {
        id: win.get_id(),
        x: Math.round(rect.x),
        y: Math.round(rect.y),
        w: Math.round(rect.width),
        h: Math.round(rect.height),
        monitor_top: Math.round(monitorTop),
        maximized: isWindowMaximizedVert(win),
        fullscreen: Boolean(win.is_fullscreen()),
    };
}

export default class SnowCatExtension extends Extension {
    enable() {
        this._sockPath = socketPath();
        this._shmPath = shmPath();
        this._shmFile = null;
        this._shmBytes = null;
        this._shmLen = 0;
        this._service = null;
        this._conn = null;
        this._outStream = null;
        this._readCancelled = null;
        this._readState = null;

        this._overlayActor = null;
        this._imageActor = null;
        this._imageContent = null;
        this._imageW = 0;
        this._imageH = 0;
        this._hitActors = [];
        this._hitRects = [];

        this._overlayX = 0;
        this._overlayY = 0;
        this._overlayW = 200;
        this._overlayH = 100;
        this._overlayVisible = false;

        this._trackedWinId = null;
        this._trackedWin = null;
        this._trackedActor = null;
        this._trackedOffsetX = 0;
        this._trackedOffsetY = 0;
        this._trackedSignals = [];
        this._trackedActorSignals = [];

        this._displaySignals = [];
        this._windowSignals = new Map();
        this._sendWindowsIdle = 0;

        this._dragging = false;
        this._dragCatcher = null;
        this._dragPollId = 0;
        this._stageSignals = [];

        this._indicator = null;
        this._trayIconBin = null;
        this._trayIconContent = null;
        this._trayPaletteItems = new Map();
        this._trayPauseItem = null;
        this._trayAutostartItem = null;
        this._trayConfig = {
            palette: 'orange_tabby',
            paused: false,
            autostart: true,
        };

        this._createOverlay();
        this._startServer();
    }

    disable() {
        this._disconnectClient();
        this._stopServer();
        this._destroyOverlay();
    }

    _createOverlay() {
        this._overlayActor = new St.Widget({
            name: 'snowcat-overlay',
            reactive: false,
            visible: false,
            x: 0,
            y: 0,
            width: this._overlayW,
            height: this._overlayH,
        });

        this._imageActor = new St.Widget({
            name: 'snowcat-canvas',
            reactive: false,
            x: 0,
            y: 0,
            width: this._overlayW,
            height: this._overlayH,
        });

        this._overlayActor.add_child(this._imageActor);
        Main.layoutManager.uiGroup.add_child(this._overlayActor);
    }

    _destroyOverlay() {
        this._endDrag();
        this._clearHitActors();
        this._clearTrackedSignals();
        this._clearWindowSignals();
        this._clearDisplaySignals();
        this._destroyIndicator();

        if (this._sendWindowsIdle) {
            GLib.source_remove(this._sendWindowsIdle);
            this._sendWindowsIdle = 0;
        }
        if (this._overlayActor) {
            this._overlayActor.destroy();
            this._overlayActor = null;
        }
        this._imageActor = null;
        this._imageContent = null;
        this._imageW = 0;
        this._imageH = 0;
    }

    _createIndicator() {
        if (this._indicator)
            return;

        this._indicator = new PanelMenu.Button(0.0, 'SnowCat', false);
        this._trayIconBin = new St.Widget({
            width: 18,
            height: 18,
            y_align: Clutter.ActorAlign.CENTER,
            x_align: Clutter.ActorAlign.CENTER,
            style_class: 'system-status-icon',
        });
        this._indicator.add_child(this._trayIconBin);

        // Cat Color submenu
        const paletteSub = new PopupMenu.PopupSubMenuMenuItem('Cat Color');
        this._trayPaletteItems.clear();
        for (const p of PALETTES) {
            const item = new PopupMenu.PopupMenuItem(p.label);
            item.connect('activate', () => {
                this._sendMenuAction(`set_palette:${p.id}`);
            });
            paletteSub.menu.addMenuItem(item);
            this._trayPaletteItems.set(p.id, item);
        }
        this._indicator.menu.addMenuItem(paletteSub);

        const clearItem = new PopupMenu.PopupMenuItem('Clear Snow');
        clearItem.connect('activate', () => {
            this._sendMenuAction('clear_snow');
        });
        this._indicator.menu.addMenuItem(clearItem);

        this._trayPauseItem = new PopupMenu.PopupSwitchMenuItem('Pause', false);
        this._trayPauseItem.connect('toggled', () => {
            this._sendMenuAction('toggle_pause');
        });
        this._indicator.menu.addMenuItem(this._trayPauseItem);

        this._trayAutostartItem = new PopupMenu.PopupSwitchMenuItem('Start at Login', true);
        this._trayAutostartItem.connect('toggled', () => {
            this._sendMenuAction('toggle_autostart');
        });
        this._indicator.menu.addMenuItem(this._trayAutostartItem);

        this._indicator.menu.addMenuItem(new PopupMenu.PopupSeparatorMenuItem());

        const quitItem = new PopupMenu.PopupMenuItem('Quit');
        quitItem.connect('activate', () => {
            this._sendMenuAction('quit');
        });
        this._indicator.menu.addMenuItem(quitItem);

        this._syncIndicatorMenu();
        Main.panel.addToStatusArea('snowcat', this._indicator);
    }

    _destroyIndicator() {
        if (this._indicator) {
            this._indicator.destroy();
            this._indicator = null;
        }
        this._trayIconBin = null;
        this._trayIconContent = null;
        this._trayPaletteItems.clear();
        this._trayPauseItem = null;
        this._trayAutostartItem = null;
    }

    _syncIndicatorMenu() {
        if (!this._indicator)
            return;
        for (const [id, item] of this._trayPaletteItems.entries()) {
            item.setOrnament(
                id === this._trayConfig.palette
                    ? PopupMenu.Ornament.DOT
                    : PopupMenu.Ornament.NONE
            );
        }
        if (this._trayPauseItem)
            this._trayPauseItem.setToggleState(Boolean(this._trayConfig.paused));
        if (this._trayAutostartItem)
            this._trayAutostartItem.setToggleState(Boolean(this._trayConfig.autostart));
    }

    _updateTrayIcon(w, h, bgraBytes) {
        if (!this._trayIconBin || w <= 0 || h <= 0)
            return;
        const coglCtx = getCoglContext();
        if (!coglCtx)
            return;
        try {
            if (!this._trayIconContent) {
                this._trayIconContent = St.ImageContent.new_with_preferred_size(w, h);
                this._trayIconBin.set_content(this._trayIconContent);
            }
            const gbytes = GLib.Bytes.new(bgraBytes);
            this._trayIconContent.set_bytes(
                coglCtx,
                gbytes,
                Cogl.PixelFormat.BGRA_8888_PRE,
                w,
                h,
                w * 4
            );
        } catch (e) {
            console.error(`SnowCat: failed to set tray icon: ${e}`);
        }
    }

    _startServer() {
        try {
            const file = Gio.File.new_for_path(this._sockPath);
            try {
                file.delete(null);
            } catch (_e) {
                // Ignore if missing
            }

            const addr = Gio.UnixSocketAddress.new(this._sockPath);
            this._service = new Gio.SocketService();
            this._service.add_address(
                addr,
                Gio.SocketType.STREAM,
                Gio.SocketProtocol.DEFAULT,
                null
            );
            this._service.connect('incoming', (_svc, conn) => {
                this._onClientConnected(conn);
                return true;
            });
            this._service.start();
        } catch (e) {
            console.error(`SnowCat: failed to start socket server at ${this._sockPath}: ${e}`);
        }
    }

    _stopServer() {
        if (this._service) {
            this._service.stop();
            this._service.close();
            this._service = null;
        }
        try {
            Gio.File.new_for_path(this._sockPath).delete(null);
        } catch (_e) {
            // Ignore
        }
    }

    _onClientConnected(conn) {
        this._disconnectClient();

        this._conn = conn;
        this._outStream = conn.get_output_stream();
        this._readCancelled = new Gio.Cancellable();

        this._createIndicator();
        this._connectDisplaySignals();
        this._watchAllWindows();
        this._scheduleSendWindows();

        const inStream = conn.get_input_stream();
        this._readNextHeader(inStream, this._readCancelled);
    }

    _disconnectClient() {
        this._endDrag();
        this._clearHitActors();
        this._clearTrackedSignals();
        this._clearWindowSignals();
        this._clearDisplaySignals();
        this._destroyIndicator();

        if (this._overlayActor)
            this._overlayActor.visible = false;
        this._overlayVisible = false;
        this._shmBytes = null;
        this._shmFile = null;
        this._shmLen = 0;

        if (this._readCancelled) {
            this._readCancelled.cancel();
            this._readCancelled = null;
        }
        this._outStream = null;
        if (this._conn) {
            try {
                this._conn.close(null);
            } catch (_e) {
                // Ignore
            }
            this._conn = null;
        }
    }

    _readExact(stream, length, cancellable, onDone) {
        const chunks = [];
        let remaining = length;

        const readChunk = () => {
            if (remaining === 0) {
                const out = new Uint8Array(length);
                let offset = 0;
                for (const c of chunks) {
                    out.set(c, offset);
                    offset += c.length;
                }
                onDone(out);
                return;
            }
            stream.read_bytes_async(remaining, GLib.PRIORITY_DEFAULT, cancellable, (s, res) => {
                try {
                    const bytes = s.read_bytes_finish(res);
                    if (!bytes || bytes.get_size() === 0) {
                        this._disconnectClient();
                        return;
                    }
                    const arr = bytes.toArray();
                    chunks.push(arr);
                    remaining -= arr.length;
                    readChunk();
                } catch (_e) {
                    if (!cancellable.is_cancelled())
                        this._disconnectClient();
                }
            });
        };

        readChunk();
    }

    _readNextHeader(stream, cancellable) {
        this._readExact(stream, 5, cancellable, header => {
            const view = new DataView(header.buffer, header.byteOffset, header.byteLength);
            const msgType = view.getUint8(0);
            const len = view.getUint32(1, true);
            if (len > 32 * 1024 * 1024) {
                this._disconnectClient();
                return;
            }
            if (len === 0) {
                this._handleMessage(msgType, new Uint8Array(0));
                this._readNextHeader(stream, cancellable);
                return;
            }
            this._readExact(stream, len, cancellable, payload => {
                this._handleMessage(msgType, payload);
                this._readNextHeader(stream, cancellable);
            });
        });
    }

    _sendMessage(msgType, payloadBytes) {
        if (!this._outStream)
            return;
        const len = payloadBytes ? payloadBytes.length : 0;
        const buf = new Uint8Array(5 + len);
        const view = new DataView(buf.buffer);
        view.setUint8(0, msgType);
        view.setUint32(1, len, true);
        if (len > 0)
            buf.set(payloadBytes, 5);
        try {
            this._outStream.write_all(buf, null);
        } catch (_e) {
            this._disconnectClient();
        }
    }

    _sendMenuAction(action) {
        this._sendMessage(EVT_MENU_ACTION, encoder.encode(action));
    }

    _sendMouse(kind, localX, localY, globalX, globalY) {
        const buf = new Uint8Array(17);
        const view = new DataView(buf.buffer);
        view.setUint8(0, kind);
        view.setInt32(1, Math.round(localX), true);
        view.setInt32(5, Math.round(localY), true);
        view.setInt32(9, Math.round(globalX), true);
        view.setInt32(13, Math.round(globalY), true);
        this._sendMessage(EVT_MOUSE, buf);
    }

    _handleMessage(msgType, payload) {
        const view = new DataView(payload.buffer, payload.byteOffset, payload.byteLength);
        switch (msgType) {
        case MSG_SET_GEOMETRY: {
            if (payload.length < 16)
                return;
            const reqX = view.getInt32(0, true);
            const reqY = view.getInt32(4, true);
            this._overlayW = Math.max(1, view.getUint32(8, true));
            this._overlayH = Math.max(1, view.getUint32(12, true));
            if (this._trackedWin && !this._dragging) {
                // Keep position locked synchronously to Mutter's live frame rect
                // so stale IPC coordinates never pull the overlay backwards during drags.
                this._snapToTracked(false);
            } else {
                this._overlayX = reqX;
                this._overlayY = reqY;
                if (this._overlayActor)
                    this._overlayActor.set_position(this._overlayX, this._overlayY);
            }
            if (this._overlayActor)
                this._overlayActor.set_size(this._overlayW, this._overlayH);
            if (this._imageActor)
                this._imageActor.set_size(this._overlayW, this._overlayH);
            break;
        }
        case MSG_SET_VISIBLE: {
            if (payload.length < 1)
                return;
            const visible = view.getUint8(0) !== 0;
            this._overlayVisible = visible;
            if (this._overlayActor) {
                this._overlayActor.visible = visible;
                if (visible)
                    Main.layoutManager.uiGroup.set_child_above_sibling(this._overlayActor, null);
            }
            for (const actor of this._hitActors)
                actor.visible = visible;
            break;
        }
        case MSG_SET_RECTS: {
            if (payload.length < 4)
                return;
            const count = view.getUint32(0, true);
            const rects = [];
            let off = 4;
            for (let i = 0; i < count && off + 16 <= payload.length; i++, off += 16) {
                rects.push({
                    x: view.getInt32(off, true),
                    y: view.getInt32(off + 4, true),
                    w: view.getInt32(off + 8, true),
                    h: view.getInt32(off + 12, true),
                });
            }
            this._setHitRects(rects);
            break;
        }
        case MSG_FRAME: {
            if (payload.length < 8)
                return;
            const w = view.getUint32(0, true);
            const h = view.getUint32(4, true);
            const expected = w * h * 4;
            if (payload.length < 8 + expected)
                return;
            const pixels = payload.subarray(8, 8 + expected);
            this._presentFrame(w, h, GLib.Bytes.new(pixels));
            break;
        }
        case MSG_FRAME_SHM: {
            if (payload.length < 12)
                return;
            const w = view.getUint32(0, true);
            const h = view.getUint32(4, true);
            const byteLen = view.getUint32(8, true);
            const offset = payload.length >= 16 ? view.getUint32(12, true) : 0;
            const expected = w * h * 4;
            if (expected === 0 || byteLen < offset + expected)
                return;
            try {
                if (!this._shmFile || this._shmLen < byteLen) {
                    this._shmFile = GLib.MappedFile.new(this._shmPath, false);
                    this._shmLen = this._shmFile.get_length();
                    this._shmBytes = this._shmFile.get_bytes();
                }
                if (this._shmBytes && this._shmLen >= offset + expected) {
                    const viewBytes = GLib.Bytes.new_from_bytes(this._shmBytes, offset, expected);
                    this._presentFrame(w, h, viewBytes);
                }
            } catch (e) {
                this._shmFile = null;
                this._shmBytes = null;
                this._shmLen = 0;
                console.error(`SnowCat: failed to map SHM frame: ${e}`);
            }
            break;
        }
        case MSG_FOCUS_WINDOW: {
            if (payload.length < 8)
                return;
            const winId = Number(view.getBigUint64(0, true));
            const win = this._findWindowById(winId);
            if (win)
                win.activate(global.get_current_time());
            break;
        }
        case MSG_SET_TRACKED: {
            if (payload.length < 17)
                return;
            const hasWin = view.getUint8(0) !== 0;
            const winId = Number(view.getBigUint64(1, true));
            this._trackedOffsetX = view.getInt32(9, true);
            this._trackedOffsetY = view.getInt32(13, true);
            const nextId = hasWin ? winId : null;
            if (this._trackedWinId !== nextId) {
                this._trackedWinId = nextId;
                this._clearTrackedSignals();
                if (nextId !== null) {
                    const win = this._findWindowById(nextId);
                    if (win) {
                        this._trackedWin = win;
                        this._trackedSignals.push(
                            win.connect('position-changed', () => this._snapToTracked(true)),
                            win.connect('size-changed', () => this._snapToTracked(true))
                        );
                        const actor = win.get_compositor_private?.();
                        if (actor) {
                            this._trackedActor = actor;
                            this._trackedActorSignals.push(
                                actor.connect('notify::x', () => this._snapToTracked(false)),
                                actor.connect('notify::y', () => this._snapToTracked(false)),
                                actor.connect('notify::allocation', () => this._snapToTracked(false)),
                                actor.connect('destroy', () => {
                                    this._trackedActor = null;
                                    this._trackedActorSignals = [];
                                })
                            );
                        }
                    }
                }
            }
            this._snapToTracked(false);
            break;
        }
        case MSG_TRAY_SYNC: {
            try {
                const parsed = JSON.parse(decoder.decode(payload));
                this._trayConfig = {
                    palette: parsed.palette || 'orange_tabby',
                    paused: Boolean(parsed.paused),
                    autostart: Boolean(parsed.autostart),
                };
                this._syncIndicatorMenu();
            } catch (_e) {
                // Ignore malformed JSON
            }
            break;
        }
        case MSG_TRAY_ICON: {
            if (payload.length < 8)
                return;
            const w = view.getUint32(0, true);
            const h = view.getUint32(4, true);
            const expected = w * h * 4;
            if (payload.length < 8 + expected)
                return;
            const pixels = payload.subarray(8, 8 + expected);
            this._updateTrayIcon(w, h, pixels);
            break;
        }
        default:
            break;
        }
    }

    _presentFrame(w, h, gbytes) {
        if (!this._imageActor || w === 0 || h === 0 || !gbytes)
            return;
        const coglCtx = getCoglContext();
        if (!coglCtx)
            return;
        try {
            if (!this._imageContent || this._imageW !== w || this._imageH !== h) {
                this._imageContent = St.ImageContent.new_with_preferred_size(w, h);
                this._imageActor.set_content(this._imageContent);
                this._imageW = w;
                this._imageH = h;
            }
            this._imageContent.set_bytes(
                coglCtx,
                gbytes,
                Cogl.PixelFormat.BGRA_8888_PRE,
                w,
                h,
                w * 4
            );
            this._imageActor.set_size(w, h);
        } catch (e) {
            console.error(`SnowCat: failed to present frame: ${e}`);
        }
    }

    _snapToTracked(notifyClient = true) {
        if (!this._trackedWin || !this._overlayActor || this._dragging)
            return;
        try {
            const rect = this._trackedWin.get_frame_rect();
            if (!rect)
                return;
            const nx = Math.round(rect.x) + this._trackedOffsetX;
            const ny = Math.round(rect.y) + this._trackedOffsetY;
            if (nx !== this._overlayX || ny !== this._overlayY) {
                this._overlayX = nx;
                this._overlayY = ny;
                this._overlayActor.set_position(nx, ny);
            }
        } catch (_e) {
            // Window may have been destroyed
        }
        if (notifyClient)
            this._scheduleSendWindows();
    }

    _clearHitActors() {
        for (const actor of this._hitActors)
            actor.destroy();
        this._hitActors = [];
        this._hitRects = [];
    }

    _setHitRects(rects) {
        if (!this._overlayActor)
            return;
        if (this._hitRects.length === rects.length) {
            let same = true;
            for (let i = 0; i < rects.length; i++) {
                const a = this._hitRects[i];
                const b = rects[i];
                if (a.x !== b.x || a.y !== b.y || a.w !== b.w || a.h !== b.h) {
                    same = false;
                    break;
                }
            }
            if (same)
                return;
        }
        this._hitRects = rects;

        while (this._hitActors.length > rects.length) {
            const actor = this._hitActors.pop();
            actor.destroy();
        }
        for (let i = 0; i < rects.length; i++) {
            const r = rects[i];
            let actor = this._hitActors[i];
            if (!actor) {
                actor = new St.Widget({
                    reactive: true,
                    track_hover: true,
                    visible: this._overlayVisible,
                });
                actor.connect('button-press-event', (_a, event) => {
                    const button = event.get_button();
                    const [gx, gy] = event.get_coords();
                    const lx = gx - this._overlayX;
                    const ly = gy - this._overlayY;
                    if (button === 1) {
                        this._sendMouse(1, lx, ly, gx, gy);
                        this._beginDrag();
                        return Clutter.EVENT_STOP;
                    } else if (button === 3) {
                        this._sendMouse(3, lx, ly, gx, gy);
                        return Clutter.EVENT_STOP;
                    }
                    return Clutter.EVENT_PROPAGATE;
                });
                actor.connect('button-release-event', (_a, event) => {
                    if (event.get_button() === 1) {
                        const [gx, gy] = event.get_coords();
                        const lx = gx - this._overlayX;
                        const ly = gy - this._overlayY;
                        this._endDrag();
                        this._sendMouse(2, lx, ly, gx, gy);
                        return Clutter.EVENT_STOP;
                    }
                    return Clutter.EVENT_PROPAGATE;
                });
                actor.connect('motion-event', (_a, event) => {
                    const [gx, gy] = event.get_coords();
                    const lx = gx - this._overlayX;
                    const ly = gy - this._overlayY;
                    this._sendMouse(0, lx, ly, gx, gy);
                    return Clutter.EVENT_PROPAGATE;
                });
                this._overlayActor.add_child(actor);
                this._hitActors.push(actor);
            }
            actor.set_position(r.x, r.y);
            actor.set_size(Math.max(1, r.w), Math.max(1, r.h));
            actor.visible = this._overlayVisible;
        }
    }

    _beginDrag() {
        if (this._dragging)
            return;
        this._dragging = true;

        // Full-stage invisible reactive catcher keeps pointer motion & button-release
        // delivered even when the cursor moves outside the 48x48 cat hitbox or over
        // native Wayland windows.
        this._dragCatcher = new St.Widget({
            name: 'snowcat-drag-catcher',
            reactive: true,
            x: 0,
            y: 0,
            width: global.stage.width,
            height: global.stage.height,
        });
        this._dragCatcher.connect('motion-event', (_a, event) => {
            if (!this._dragging)
                return Clutter.EVENT_PROPAGATE;
            const [gx, gy] = event.get_coords();
            const lx = gx - this._overlayX;
            const ly = gy - this._overlayY;
            this._sendMouse(0, lx, ly, gx, gy);
            return Clutter.EVENT_STOP;
        });
        this._dragCatcher.connect('button-release-event', (_a, event) => {
            if (!this._dragging || event.get_button() !== 1)
                return Clutter.EVENT_PROPAGATE;
            const [gx, gy] = event.get_coords();
            const lx = gx - this._overlayX;
            const ly = gy - this._overlayY;
            this._endDrag();
            this._sendMouse(2, lx, ly, gx, gy);
            return Clutter.EVENT_STOP;
        });
        Main.layoutManager.uiGroup.add_child(this._dragCatcher);
        Main.layoutManager.uiGroup.set_child_above_sibling(this._dragCatcher, null);

        // Failsafe poll: track global pointer and auto-release if Button 1 is no longer held
        // (e.g. if overview/popup interrupted the release event), so the cat can never stick.
        this._dragPollId = GLib.timeout_add(GLib.PRIORITY_DEFAULT, 33, () => {
            if (!this._dragging) {
                this._dragPollId = 0;
                return GLib.SOURCE_REMOVE;
            }
            const [gx, gy, mods] = global.get_pointer();
            const lx = gx - this._overlayX;
            const ly = gy - this._overlayY;
            if ((mods & Clutter.ModifierType.BUTTON1_MASK) === 0) {
                this._dragPollId = 0;
                this._endDrag();
                this._sendMouse(2, lx, ly, gx, gy);
                return GLib.SOURCE_REMOVE;
            }
            this._sendMouse(0, lx, ly, gx, gy);
            return GLib.SOURCE_CONTINUE;
        });
    }

    _endDrag() {
        this._dragging = false;
        if (this._dragPollId) {
            GLib.source_remove(this._dragPollId);
            this._dragPollId = 0;
        }
        if (this._dragCatcher) {
            this._dragCatcher.destroy();
            this._dragCatcher = null;
        }
        for (const id of this._stageSignals)
            global.stage.disconnect(id);
        this._stageSignals = [];
    }

    _clearTrackedSignals() {
        if (this._trackedWin) {
            for (const id of this._trackedSignals) {
                try {
                    this._trackedWin.disconnect(id);
                } catch (_e) {
                    // Ignore
                }
            }
        }
        if (this._trackedActor) {
            for (const id of this._trackedActorSignals) {
                try {
                    this._trackedActor.disconnect(id);
                } catch (_e) {
                    // Ignore
                }
            }
        }
        this._trackedWin = null;
        this._trackedActor = null;
        this._trackedSignals = [];
        this._trackedActorSignals = [];
    }

    _connectDisplaySignals() {
        this._clearDisplaySignals();
        const display = global.display;
        this._displaySignals.push(
            display.connect('notify::focus-window', () => this._scheduleSendWindows()),
            display.connect('window-created', (_d, win) => {
                this._watchWindow(win);
                this._scheduleSendWindows();
            }),
            display.connect('restacked', () => this._scheduleSendWindows()),
            display.connect('in-fullscreen-changed', () => this._scheduleSendWindows())
        );
    }

    _clearDisplaySignals() {
        const display = global.display;
        for (const id of this._displaySignals) {
            try {
                display.disconnect(id);
            } catch (_e) {
                // Ignore
            }
        }
        this._displaySignals = [];
    }

    _watchAllWindows() {
        for (const actor of global.get_window_actors()) {
            const win = actor.meta_window;
            if (win)
                this._watchWindow(win);
        }
    }

    _watchWindow(win) {
        if (!win || this._windowSignals.has(win))
            return;
        const ids = [
            win.connect('position-changed', () => this._scheduleSendWindows()),
            win.connect('size-changed', () => this._scheduleSendWindows()),
            win.connect('notify::fullscreen', () => this._scheduleSendWindows()),
            win.connect('notify::minimized', () => this._scheduleSendWindows()),
            win.connect('unmanaged', () => {
                this._unwatchWindow(win);
                if (this._trackedWin === win)
                    this._clearTrackedSignals();
                this._scheduleSendWindows();
            }),
        ];
        if ('maximized_vertically' in win) {
            ids.push(win.connect('notify::maximized-vertically', () => this._scheduleSendWindows()));
        }
        this._windowSignals.set(win, ids);
    }

    _unwatchWindow(win) {
        const ids = this._windowSignals.get(win);
        if (!ids)
            return;
        for (const id of ids) {
            try {
                win.disconnect(id);
            } catch (_e) {
                // Ignore
            }
        }
        this._windowSignals.delete(win);
    }

    _clearWindowSignals() {
        for (const [win, ids] of this._windowSignals.entries()) {
            for (const id of ids) {
                try {
                    win.disconnect(id);
                } catch (_e) {
                    // Ignore
                }
            }
        }
        this._windowSignals.clear();
    }

    _findWindowById(id) {
        for (const actor of global.get_window_actors()) {
            const win = actor.meta_window;
            if (win && win.get_id() === id)
                return win;
        }
        return null;
    }

    _scheduleSendWindows() {
        if (this._sendWindowsIdle)
            return;
        this._sendWindowsIdle = GLib.idle_add(GLib.PRIORITY_DEFAULT_IDLE, () => {
            this._sendWindowsIdle = 0;
            this._sendWindowsSnapshot();
            return GLib.SOURCE_REMOVE;
        });
    }

    _sendWindowsSnapshot() {
        if (!this._outStream)
            return;
        const focusWin = global.display.get_focus_window();
        const activeId = focusWin ? focusWin.get_id() : null;

        const allWins = global.get_window_actors()
            .map(a => a.meta_window)
            .filter(w => Boolean(w));

        let sorted = allWins;
        try {
            sorted = global.display.sort_windows_by_stacking(allWins);
        } catch (_e) {
            // Keep actor order
        }

        const windows = [];
        for (const win of sorted) {
            const info = serializeWindow(win);
            if (info)
                windows.push(info);
        }

        // Binary layout: has_active(u8), active_id(u64 LE), count(u32 LE),
        // followed by count * (id:u64, x:i32, y:i32, w:i32, h:i32, monitor_top:i32, flags:u8) = 29 bytes each
        const buf = new Uint8Array(13 + windows.length * 29);
        const view = new DataView(buf.buffer);
        view.setUint8(0, activeId !== null ? 1 : 0);
        view.setBigUint64(1, BigInt(activeId !== null ? activeId : 0), true);
        view.setUint32(9, windows.length, true);
        let off = 13;
        for (const w of windows) {
            view.setBigUint64(off, BigInt(w.id), true);
            view.setInt32(off + 8, w.x, true);
            view.setInt32(off + 12, w.y, true);
            view.setInt32(off + 16, w.w, true);
            view.setInt32(off + 20, w.h, true);
            view.setInt32(off + 24, w.monitor_top, true);
            view.setUint8(off + 28, (w.maximized ? 1 : 0) | (w.fullscreen ? 2 : 0));
            off += 29;
        }
        this._sendMessage(EVT_WINDOWS, buf);
    }
}
