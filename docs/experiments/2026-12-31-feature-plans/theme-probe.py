"""What GTK 3 and WebKitGTK report for the theme's accent, per GTK theme.

Run with a private HOME and display, one theme per process: theme-probe.py <theme name>
"""

import sys

import gi

gi.require_version("Gtk", "3.0")
gi.require_version("WebKit2", "4.1")
from gi.repository import GLib, Gtk, WebKit2

name = sys.argv[1]
settings = Gtk.Settings.get_default()
settings.set_property("gtk-theme-name", name)

context = Gtk.Window().get_style_context()
found = {}
for colour in ("accent_bg_color", "accent_color", "theme_selected_bg_color", "theme_bg_color", "theme_fg_color"):
    ok, rgba = context.lookup_color(colour)
    found[colour] = "#%02x%02x%02x" % (round(rgba.red * 255), round(rgba.green * 255), round(rgba.blue * 255)) if ok else "-"

page = """<div id=a style="color:AccentColor"></div><div id=h style="background:Highlight"></div>
<div id=c style="background:Canvas;color:CanvasText"></div><script>
const s = (id, p) => getComputedStyle(document.getElementById(id))[p]
document.title = `css AccentColor=${CSS.supports('color','AccentColor') ? s('a','color') : 'unsupported'} ` +
  `Highlight=${s('h','backgroundColor')} Canvas=${s('c','backgroundColor')} ` +
  `dark=${matchMedia('(prefers-color-scheme: dark)').matches}`
</script>"""

view = WebKit2.WebView()
window = Gtk.OffscreenWindow()
window.add(view)
window.show_all()
loop = GLib.MainLoop()


def titled(*_):
    title = view.get_title()
    if title and title.startswith("css "):
        print(f"{name:<18} gtk3: " + " ".join(f"{k}={v}" for k, v in found.items()))
        print(f"{'':<18} web:  {title[4:]}")
        loop.quit()


view.connect("notify::title", titled)
view.load_html(page, None)
GLib.timeout_add_seconds(20, loop.quit)
loop.run()
