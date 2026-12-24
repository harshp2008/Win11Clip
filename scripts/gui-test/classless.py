"""An X11 window with no class and no title, like UScreen's evdi_helper on Harsh's desktop.

An override-redirect window without WM_CLASS or WM_NAME: Mutter lists it (window type 15,
OVERRIDE_OTHER) and window-calls reports `"wm_class": null, "title": null` for it, which made
Win11Clip's whole window list unreadable (Win11Clip B32). Plain Xlib through ctypes, so the
window gets nothing a toolkit would add. Runs until it is terminated.
"""

import ctypes
import signal
import sys
import time

x = ctypes.CDLL("libX11.so.6")
x.XOpenDisplay.restype = ctypes.c_void_p
x.XOpenDisplay.argtypes = [ctypes.c_char_p]
x.XDefaultRootWindow.restype = ctypes.c_ulong
x.XDefaultRootWindow.argtypes = [ctypes.c_void_p]
x.XCreateWindow.restype = ctypes.c_ulong
x.XCreateWindow.argtypes = [
    ctypes.c_void_p, ctypes.c_ulong, ctypes.c_int, ctypes.c_int, ctypes.c_uint, ctypes.c_uint,
    ctypes.c_uint, ctypes.c_int, ctypes.c_uint, ctypes.c_void_p, ctypes.c_ulong, ctypes.c_void_p,
]
x.XMapWindow.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
x.XFlush.argtypes = [ctypes.c_void_p]


class SetWindowAttributes(ctypes.Structure):
    # Xlib's XSetWindowAttributes, in order.
    _fields_ = [
        ("background_pixmap", ctypes.c_ulong), ("background_pixel", ctypes.c_ulong),
        ("border_pixmap", ctypes.c_ulong), ("border_pixel", ctypes.c_ulong),
        ("bit_gravity", ctypes.c_int), ("win_gravity", ctypes.c_int),
        ("backing_store", ctypes.c_int), ("backing_planes", ctypes.c_ulong),
        ("backing_pixel", ctypes.c_ulong), ("save_under", ctypes.c_int),
        ("event_mask", ctypes.c_long), ("do_not_propagate_mask", ctypes.c_long),
        ("override_redirect", ctypes.c_int), ("colormap", ctypes.c_ulong), ("cursor", ctypes.c_ulong),
    ]


CW_OVERRIDE_REDIRECT = 1 << 9
COPY_FROM_PARENT = 0
INPUT_OUTPUT = 1

display = x.XOpenDisplay(None)
if not display:
    sys.exit("cannot open the X display")
attrs = SetWindowAttributes(override_redirect=1)
# Off in a corner, 2x2, like a helper window nobody looks at.
window = x.XCreateWindow(display, x.XDefaultRootWindow(display), 0, 0, 2, 2, 0, COPY_FROM_PARENT,
                         INPUT_OUTPUT, None, CW_OVERRIDE_REDIRECT, ctypes.byref(attrs))
x.XMapWindow(display, window)
x.XFlush(display)
print(f"classless window 0x{window:x} mapped", flush=True)
signal.signal(signal.SIGTERM, lambda *_: sys.exit(0))
while True:
    time.sleep(1)
