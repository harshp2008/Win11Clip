#!/usr/bin/env python3
"""The real-session test's own window to "paste" into: it records every key press and pointer
motion, one JSON line each, to the file given. Nothing is typed anywhere else.

    target_keys.py TITLE OUT
"""

import json
import sys
import time

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("Gdk", "3.0")
from gi.repository import Gdk, Gtk  # noqa: E402

title, out = sys.argv[1:3]
log = open(out, "a", buffering=1)


def write(**event):
    event["t"] = time.monotonic()
    log.write(json.dumps(event) + "\n")


window = Gtk.Window(title=title, default_width=420, default_height=260)
window.add_events(Gdk.EventMask.POINTER_MOTION_MASK | Gdk.EventMask.KEY_PRESS_MASK)
label = Gtk.Label(label="Win11Clip real-session test target.\nIt closes by itself.")
window.add(label)
window.connect("key-press-event", lambda _w, e: write(
    kind="key", name=Gdk.keyval_name(e.keyval), ctrl=bool(e.state & Gdk.ModifierType.CONTROL_MASK)))
window.connect("motion-notify-event", lambda _w, e: write(kind="motion", x=e.x, y=e.y))
window.connect("focus-in-event", lambda *_: write(kind="focus", focused=True))
window.connect("focus-out-event", lambda *_: write(kind="focus", focused=False))
window.connect("destroy", Gtk.main_quit)
window.show_all()
Gtk.main()
