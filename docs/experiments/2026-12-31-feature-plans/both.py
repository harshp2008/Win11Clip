"""Holds the X11 clipboard with several targets at once: a GIF file and its link."""
import sys
import gi
gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Gdk, GLib, Gtk

Gtk.init()
uri, link = sys.argv[1], sys.argv[2]
def provider(mime, text):
    return Gdk.ContentProvider.new_for_bytes(mime, GLib.Bytes.new(text.encode()))
union = Gdk.ContentProvider.new_union([
    provider("text/uri-list", uri + "\r\n"),
    provider("text/plain;charset=utf-8", link),
    provider("UTF8_STRING", link),
    provider("text/plain", link),
])
Gdk.Display.get_default().get_clipboard().set_content(union)
print("held", flush=True)
GLib.MainLoop().run()
