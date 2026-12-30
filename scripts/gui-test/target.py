"""A window to paste into: gtk4 or gtk3 text view, or a terminal (vte). Writes its content out."""

import json
import sys
import time

kind, title, out = sys.argv[1:4]
# Every change of the text, with CLOCK_MONOTONIC in ms (the shell's clock): one JSON line each.
timeline = open(out + ".timeline", "a", buffering=1)

import gi

if kind == "gtk4":
    gi.require_version("Gtk", "4.0")
    from gi.repository import Gio, GLib, Gtk

    view = Gtk.TextView()
    window = Gtk.Window(title=title, default_width=420, default_height=300, child=view)

    def pasted(*_):
        clipboard = view.get_clipboard()
        # What a rich text editor would take: the text view itself only takes plain text.
        if clipboard.get_formats().contain_mime_type("text/html"):
            def got_html(source, result):
                stream, _mime = source.read_finish(result)
                memory = Gio.MemoryOutputStream.new_resizable()
                flags = Gio.OutputStreamSpliceFlags.CLOSE_SOURCE | Gio.OutputStreamSpliceFlags.CLOSE_TARGET

                def spliced(memory, result):
                    memory.splice_finish(result)
                    with open(out + ".html", "wb") as f:
                        f.write(memory.steal_as_bytes().get_data())

                memory.splice_async(stream, flags, GLib.PRIORITY_DEFAULT, None, spliced)

            clipboard.read_async(["text/html"], GLib.PRIORITY_DEFAULT, None, got_html)
        if clipboard.get_formats().contain_mime_type("image/png"):
            def done(source, result):
                texture = source.read_texture_finish(result)
                with open(out, "w") as f:
                    f.write(f"image {texture.get_width()}x{texture.get_height()}")
            clipboard.read_texture_async(None, done)

    view.connect("paste-clipboard", pasted)
    loop = GLib.MainLoop()
    window.connect("close-request", lambda *_: loop.quit())
    window.present()
else:
    gi.require_version("Gtk", "3.0")
    from gi.repository import Gtk

    window = Gtk.Window(title=title, default_width=420, default_height=300)
    window.connect("destroy", Gtk.main_quit)
    if kind == "vte":
        gi.require_version("Vte", "2.91")
        from gi.repository import GLib, Vte

        view = Vte.Terminal()
        view.spawn_async(
            Vte.PtyFlags.DEFAULT, None, ["/bin/sh", "-c", f"stty -echo -icanon; exec cat > '{out}'"], [],
            GLib.SpawnFlags.DEFAULT, None, None, -1, None, None,
        )

        # Like gnome-terminal: Ctrl+Shift+V pastes, Ctrl+V goes to the program.
        def key(_w, event):
            mods = event.state & Gtk.accelerator_get_default_mod_mask()
            if event.hardware_keycode == 55 and int(mods) == 5:
                view.paste_clipboard()
                return True
            return False

        view.connect("key-press-event", key)
    else:
        view = Gtk.TextView()
    window.add(view)
    window.show_all()

if kind != "vte":
    buffer = view.get_buffer()

    def changed(*_):
        text = buffer.get_text(buffer.get_start_iter(), buffer.get_end_iter(), False)
        with open(out, "w") as f:
            f.write(text)
        timeline.write(json.dumps([time.clock_gettime(time.CLOCK_MONOTONIC) * 1000, text]) + "\n")

    buffer.connect("changed", changed)

loop.run() if kind == "gtk4" else Gtk.main()
