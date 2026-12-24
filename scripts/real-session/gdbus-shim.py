#!/usr/bin/env python3
"""`gdbus` for the real-session test instance (see run.py).

The instance runs on a private session bus. The only thing it may reach on the real one is the
window-calls extension of the real GNOME Shell, and only these methods:

    List, GetCoordinates, GetFrameRect, Details   read-only
    Activate, Move                                only windows of the test's own processes

Everything else (other destinations, other interfaces such as the Win11Clip bridge, other
methods) fails with exit code 1 without reaching the real bus. Every call is logged to
$W11C_RS_LOG.
"""

import json
import os
import subprocess
import sys

REAL_BUS = os.environ["W11C_RS_REAL_BUS"]
LOG = os.environ.get("W11C_RS_LOG", "/dev/null")
OWN_PIDS_FILE = os.environ["W11C_RS_OWN_PIDS"]  # pids of the test's processes, one per line
WINDOWS = "/org/gnome/Shell/Extensions/Windows"
IFACE = "org.gnome.Shell.Extensions.Windows"
READ_ONLY = {"List", "GetCoordinates", "GetFrameRect", "Details"}
OWN_ONLY = {"Activate", "Move"}


def log(line):
    with open(LOG, "a") as f:
        f.write(line + "\n")


def real(args):
    env = dict(os.environ, DBUS_SESSION_BUS_ADDRESS=REAL_BUS)
    return subprocess.run(["/usr/bin/gdbus", *args], env=env, capture_output=True, text=True)


def own_pids():
    pids = set()
    try:
        for line in open(OWN_PIDS_FILE):
            if line.strip().isdigit():
                pids.add(int(line))
    except OSError:
        pass
    return pids


def window_pid(winid):
    out = real(["call", "--session", "--dest", "org.gnome.Shell", "--object-path", WINDOWS,
                "--method", f"{IFACE}.List"])
    text = out.stdout.strip()
    # ('[{...}]',)
    start, end = text.find("["), text.rfind("]")
    for w in json.loads(text[start:end + 1]) if start >= 0 else []:
        if int(w.get("id", -1)) == winid:
            return int(w.get("pid", -1))
    return None


def refuse(why, args):
    log(f"REFUSED ({why}): {' '.join(args)}")
    print(f"gdbus-shim: refused: {why}", file=sys.stderr)
    sys.exit(1)


def main():
    args = sys.argv[1:]
    if args[:1] != ["call"]:
        refuse("not a call", args)
    opts, i = {}, 1
    rest = []
    while i < len(args):
        a = args[i]
        if a in ("--dest", "--object-path", "--method", "-d", "-o", "-m"):
            opts[a.lstrip("-")[0]] = args[i + 1]
            i += 2
        elif a in ("--session", "-e"):
            i += 1
        elif a.startswith("--"):
            refuse(f"option {a}", args)
        else:
            rest.append(a)
            i += 1
    dest, path, method = opts.get("d"), opts.get("o"), opts.get("m", "")
    if dest != "org.gnome.Shell" or path != WINDOWS or not method.startswith(IFACE + "."):
        refuse("not window-calls", args)
    name = method[len(IFACE) + 1:]
    if name in OWN_ONLY:
        try:
            winid = int(rest[0].split()[-1])
        except (IndexError, ValueError):
            refuse("no window id", args)
        pid = window_pid(winid)
        if pid not in own_pids():
            refuse(f"window {winid} belongs to pid {pid}, not to the test", args)
    elif name not in READ_ONLY:
        refuse(f"method {name}", args)
    out = real(args)
    log(f"ok {name} {' '.join(rest)} -> {out.returncode}")
    sys.stdout.write(out.stdout)
    sys.stderr.write(out.stderr)
    sys.exit(out.returncode)


if __name__ == "__main__":
    main()
