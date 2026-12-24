// Test only: lets the harness run code inside its own nested GNOME Shell (pointer, keys, focus
// log, screenshots). Never install this in a real session: it executes whatever it is sent.
import Gio from 'gi://Gio';
import GLib from 'gi://GLib';
import Clutter from 'gi://Clutter';
import Shell from 'gi://Shell';
import Meta from 'gi://Meta';
import * as Main from 'resource:///org/gnome/shell/ui/main.js';

const IFACE = `<node><interface name="org.win11clip.Test">
  <method name="Eval"><arg type="s" direction="in"/><arg type="s" direction="out"/></method>
</interface></node>`;

export default class Driver {
    enable() {
        const seat = Clutter.get_default_backend().get_default_seat();
        const T = this.T = {Main, Gio, GLib, Clutter, Shell, Meta, focusLog: [], toasts: []};
        T.pointer = seat.create_virtual_device(Clutter.InputDeviceType.POINTER_DEVICE);
        T.keyboard = seat.create_virtual_device(Clutter.InputDeviceType.KEYBOARD_DEVICE);
        T.now = () => GLib.get_monotonic_time();
        T.log = () => T.focusLog;
        this._focusId = global.display.connect('notify::focus-window', () => {
            const w = global.display.focus_window;
            T.focusLog.push([T.now() / 1000, w ? `${w.get_wm_class()}|${w.get_title()}` : null]);
        });
        this._attentionId = global.display.connect('window-demands-attention', (_d, w) => {
            T.toasts.push(['demands-attention', w.get_title()]);
        });
        Main.messageTray.connect('source-added', (_t, s) => T.toasts.push(['source', s.title]));
        T.shot = path => {
            const stream = Gio.File.new_for_path(path).replace(null, false, 0, null);
            new Shell.Screenshot().screenshot(true, stream, (o, r) => {
                try { o.screenshot_finish(r); } catch (e) { logError(e); }
                stream.close(null);
                GLib.file_set_contents(`${path}.done`, '1');
            });
        };
        // The first `count` frames the compositor paints with the window titled `title` on
        // screen, as PNGs `${prefix}-0.png`, ... (what the user sees as the window appears).
        // `T.captured` counts them. Arm it while the window is hidden.
        T.captured = 0;
        T.capture = (title, count, prefix) => {
            T.captured = 0;
            T.captureTimes = [];
            const id = global.stage.connect('after-paint', () => {
                const actor = global.get_window_actors().find(a => a.meta_window.get_title() === title);
                if (!actor || !actor.visible || actor.meta_window.minimized)
                    return;
                const image = actor.get_image(null);
                if (!image)
                    return;
                image.writeToPNG(`${prefix}-${T.captured}.png`);
                T.captureTimes.push(T.now() / 1000);
                T.captured += 1;
                if (T.captured >= count)
                    global.stage.disconnect(id);
            });
        };
        // The window's current content, as one PNG.
        T.windowImage = (title, path) => {
            const actor = global.get_window_actors().find(a => a.meta_window.get_title() === title);
            const image = actor && actor.get_image(null);
            if (!image)
                return false;
            image.writeToPNG(path);
            return true;
        };
        this._dbus = Gio.DBusExportedObject.wrapJSObject(IFACE, this);
        this._dbus.export(Gio.DBus.session, '/org/win11clip/Test');
    }

    disable() {
        global.display.disconnect(this._focusId);
        global.display.disconnect(this._attentionId);
        this._dbus.unexport();
    }

    Eval(code) {
        try {
            const value = new Function('T', 'global', code)(this.T, global);
            return JSON.stringify({ok: value === undefined ? null : value});
        } catch (e) {
            return JSON.stringify({error: `${e}\n${e.stack}`});
        }
    }
}
