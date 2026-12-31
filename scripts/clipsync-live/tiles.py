"""--tiles: incoming-image tiles against a scripted clipsync feed (2026-12-31).

Loaded into live.py's globals (it uses its sandbox, `check`, `start_app`, `xclip_set` ...).
A fake control socket plays clipsync: a snapshot with `features.incoming`, then `incoming`
entries; when an entry "arrives", the image is put on the laptop display's clipboard first,
as clipsync does, so Win11Clip's own clipboard watch sees it. It also answers `status` (so
Settings finds a running clipsync) and `ignore-next`. The popup's debug log (`tiles: rows=`,
W11C_SHOW_DEBUG=1) gives the rows and tiles in order with their height and top; history.json
gives the order the items were stored in.

Cases (Win11Clip work queue item win11clip-incoming-tiles, part 4): one image; three at once
finishing 2, 1, 3; a big one; a failure (closed with its x); a timeout then a late arrival; two
senders; clipsync restarting mid-transfer; a click on a tile; a tile while scrolled down; then
(part 8) unlink, a tile while unlinked, relink. W11C_THEME (dark or light) sets the theme; the
popup screenshots go to out/tiles-<case>-<theme>.png.
"""

THEME = os.environ.get("W11C_THEME", "dark")
TABLET = "w11c-test-tablet"
NAMES = {TABLET: ("Test tablet", "tablet", 1), PHONE_ID: ("Test phone", "phone", 2)}


class FeedServer:
    """The fake clipsync: one snapshot per `subscribe`, then whatever `send` sends."""

    def __init__(self, path):
        self.path = path
        self.subs = []
        self.session = "tiles-s1"
        self.listed = {}
        self.requests = []
        self.lock = threading.Lock()
        self.server = socket.socket(socket.AF_UNIX)
        self.server.bind(str(path))
        self.server.listen(8)
        threading.Thread(target=self.serve, daemon=True).start()

    def snapshot(self):
        return dict(SNAPSHOT, features={"incoming": 1}, session=self.session,
                    incoming=list(self.listed.values()))

    def serve(self):
        while True:
            try:
                conn, _ = self.server.accept()
            except OSError:
                return
            threading.Thread(target=self.handle, args=(conn,), daemon=True).start()

    def handle(self, conn):
        try:
            line = conn.makefile().readline().strip()
        except OSError:
            conn.close()
            return
        self.requests.append(line)
        if line == "subscribe":
            with self.lock:
                conn.sendall((json.dumps(self.snapshot()) + "\n").encode())
                self.subs.append(conn)
            # Until Win11Clip closes its end (unlinked, or quit): then it is no subscriber.
            try:
                while conn.recv(4096):
                    pass
            except OSError:
                pass
            with self.lock:
                if conn in self.subs:
                    self.subs.remove(conn)
            return
        reply = {"status": "0 " + json.dumps(self.snapshot()), "ignore-next": "0 armed"}
        try:
            conn.sendall((reply.get(line, "0 ok") + "\n").encode())
        finally:
            conn.close()

    def send(self, event):
        if event.get("event") == "incoming":
            self.listed[event["id"]] = {k: v for k, v in event.items() if k != "event"}
        line = (json.dumps(event) + "\n").encode()
        with self.lock:
            for conn in list(self.subs):
                try:
                    conn.sendall(line)
                except OSError:
                    self.subs.remove(conn)

    def restart(self, session):
        """clipsync stops (EOF on every stream) and comes back with a new session that does not
        list what was on its way."""
        with self.lock:
            for conn in self.subs:
                try:
                    conn.shutdown(socket.SHUT_RDWR)
                    conn.close()
                except OSError:
                    pass
            self.subs.clear()
            self.session = session
            self.listed.clear()

    def close(self):
        self.restart(self.session)
        self.server.close()


def entry(ms, sender, state, counter=0, wire=3_000_000, size=None, reason=None, late=False,
          session=None):
    name, kind, color = NAMES[sender]
    e = {"event": "incoming", "v": 1, "session": session or "tiles-s1",
         "id": f"{ms}.{counter}.{sender}",
         "from": {"id": sender, "name": name, "kind": kind, "color": color},
         "order": [ms, counter], "kind": "image", "mime": "image/png", "wire_bytes": wire,
         "size": size, "state": state, "progress": None, "reason": reason, "late": late}
    if state == "arrived":
        e["written"] = True
    return e


def rows():
    """The popup's last list of rows: (kind, id, state, phase, height, top)."""
    lines = [l for l in log_text("app").splitlines() if "tiles: rows=" in l]
    if not lines:
        return []
    text = lines[-1].split("tiles: rows=", 1)[1].split(" (mono=")[0].strip()
    out = []
    for part in filter(None, text.split(",")):
        head, _, top = part.rpartition("@")
        fields = head.split(":")
        if fields[0] == "tile":
            out.append(("tile", fields[1], fields[2], fields[3], int(fields[4]), int(top)))
        else:
            out.append(("item", fields[1], "", "", int(fields[2]), int(top)))
    return out


def tiles_shown():
    return [r for r in rows() if r[0] == "tile"]


def images():
    """The history's images, top down: (width, item)."""
    return [(i["content"]["data"]["width"], i) for i in history()
            if i["content"]["type"] == "Image" and not i.get("pinned")]


def image_widths():
    return [w for w, _ in images()]


def item_top(item_id):
    return next((r[5] for r in rows() if r[0] == "item" and r[1] == item_id), None)


def popup_shot(display, window, name):
    """A screenshot of the popup alone, for docs/img/."""
    path = screenshot(display, f"tiles-{name}-{THEME}")
    geometry = subprocess.run(["xdotool", "getwindowgeometry", "--shell", window or "0"],
                              env=base_env(DISPLAY=display), capture_output=True, text=True).stdout
    values = dict(line.split("=", 1) for line in geometry.split() if "=" in line)
    try:
        from PIL import Image  # noqa: PLC0415

        x, y, w, h = (int(values[k]) for k in ("X", "Y", "WIDTH", "HEIGHT"))
        Image.open(path).crop((x, y, x + w, y + h)).save(path)
    except (KeyError, ValueError, OSError, ImportError):
        pass
    return path


def land(ctx, ms, sender, png, counter=0, late=False, session=None):
    """clipsync writes the image to the clipboard, then says it arrived."""
    feed, display = ctx["feed"], ctx["display"]
    feed.send(entry(ms, sender, "writing", counter, size=len(png), late=late, session=session))
    xclip_set(display, png, "image/png")
    feed.send(entry(ms, sender, "arrived", counter, size=len(png), late=late, session=session))
    ctx["landed"] += 1


def landed_row(width, timeout=10):
    """Waits for the newest image of `width` to be in the history and drawn with no tile left
    for it; returns its row."""
    def row():
        item = next((i for w, i in images() if w == width), None)
        return item and item_top(item["id"]) is not None and next(
            (x for x in rows() if x[0] == "item" and x[1] == item["id"]), None)
    return wait(row, timeout)


def shot(ctx, name):
    popup_shot(ctx["display"], ctx["window"], name)


def case_one(ctx):
    base = ctx["base"]
    ctx["feed"].send(entry(base, TABLET, "sending"))
    t0 = time.monotonic()
    shown = wait(lambda: any(t[3] == "sending" for t in tiles_shown()), 3, 0.02)
    tile_after = time.monotonic() - t0
    check("one: the tile shows at once", shown and tile_after < 1.0, f"{tile_after:.2f} s")
    r = rows()
    ctx["mark"] = len(log_text("app").splitlines())  # from here on the row below stays put
    tile_row = next((x for x in r if x[0] == "tile"), None)
    # The tile is in Recent: the pinned item stays first (it was above Pinned before).
    check("one: the tile sits in Recent, under the pinned item",
          r and r[0][0] == "item" and r[0][1] == "seed-1", [x[:3] for x in r[:3]])
    below = r[r.index(tile_row) + 1] if tile_row and r.index(tile_row) + 1 < len(r) else None
    shot(ctx, "one-sending")
    ctx["feed"].send(entry(base, TABLET, "forwarding"))
    check("one: the tile shows the phase", wait(
        lambda: any(t[3] == "forwarding" for t in tiles_shown()), 3), tiles_shown())
    shot(ctx, "one-forwarding")
    time.sleep(0.6)
    land(ctx, base, TABLET, test_png(640, 360))
    new_row = landed_row(640)
    item1 = next((i for w, i in images() if w == 640), {})
    check("one: the image reaches the history", item1, image_widths())
    check("one: credited to the tablet, with its tile's key",
          (item1.get("source") or {}).get("device_id") == TABLET and item1.get("slot"),
          item1.get("slot"))
    check("one: the image took the tile's place (same top, same height)",
          tile_row and new_row and (new_row[4], new_row[5]) == (tile_row[4], tile_row[5]),
          f"tile {tile_row} item {new_row}")
    check("one: the row below did not move",
          below and item_top(below[1]) == below[5],
          f"{below} now {item_top(below[1]) if below else None}")
    check("one: the rows below never moved while it landed", not moved_since(ctx, below),
          moved_since(ctx, below))
    shot(ctx, "one-landed")


def moved_since(ctx, below):
    """The tops the row `below` had in every rows line since the case began, other than its
    first (an image landing must not move it up and back)."""
    if not below:
        return []
    tops = []
    for line in log_text("app").splitlines()[ctx["mark"]:]:
        if "tiles: rows=" in line and f"item:{below[1]}:" in line:
            part = line.split(f"item:{below[1]}:", 1)[1].split(",")[0].split(" ")[0]
            tops.append(int(part.split("@")[1]))
    return sorted({t for t in tops if t != below[5]})


def case_three(ctx):
    b = ctx["base"] + 10_000
    for n in range(3):
        ctx["feed"].send(entry(b + n, TABLET, "sending", wire=2_000_000))
    check("three: three tiles", wait(lambda: len(tiles_shown()) == 3, 3), tiles_shown())
    shot(ctx, "three-arriving")
    land(ctx, b + 1, TABLET, test_png(642, 360))
    landed_row(642)
    second = next((i for w, i in images() if w == 642), {}).get("id")
    r = [x[0] for x in rows() if x[0] == "tile" or x[1] == second]
    check("three: the second landed between the others' tiles",
          r[:3] == ["tile", "item", "tile"], rows()[:5])
    shot(ctx, "three-second-landed")
    time.sleep(0.8)
    land(ctx, b, TABLET, test_png(641, 360))
    landed_row(641)
    time.sleep(0.8)
    land(ctx, b + 2, TABLET, test_png(643, 360))
    landed_row(643)
    wait(lambda: not tiles_shown(), 5)
    check("three: the history is in the sender's order (3, 2, 1)",
          image_widths()[:3] == [643, 642, 641], image_widths())


def case_big(ctx):
    c = ctx["base"] + 20_000
    big = noisy_png(2000)
    ctx["feed"].send(entry(c, TABLET, "sending", wire=len(big) * 16 // 9))
    wait(lambda: tiles_shown(), 3)
    big_tile = (tiles_shown() or [None])[0]
    time.sleep(2)
    ctx["feed"].send(entry(c, TABLET, "forwarding", wire=len(big) * 16 // 9))
    time.sleep(2)
    shot(ctx, "big-forwarding")
    land(ctx, c, TABLET, big)
    big_row = landed_row(2000, 30)
    check("big: the image reaches the history", 2000 in image_widths(), image_widths()[:3])
    check("big: in the tile's place", big_tile and big_row and big_row[5] == big_tile[5],
          f"{big_tile} {big_row}")


def case_failure(ctx):
    order_before = [i["id"] for i in history()]
    d = ctx["base"] + 30_000
    ctx["feed"].send(entry(d, PHONE_ID, "sending"))
    wait(lambda: tiles_shown(), 3)
    ctx["feed"].send(entry(d, PHONE_ID, "failed", reason="write_failed"))
    failed = wait(lambda: any(t[2] == "failed" for t in tiles_shown()), 3)
    check("failure: the tile says it failed", failed, tiles_shown())
    time.sleep(0.5)
    shot(ctx, "failed")
    check("failure: nothing lost or reordered", [i["id"] for i in history()] == order_before)
    ft = next((t for t in tiles_shown() if t[2] == "failed"), None)
    xy = window_xy(ctx["display"], ctx["window"])
    if ft and xy:
        xdotool(ctx["display"], "mousemove", str(xy[0] + 324), str(xy[1] + ft[5] + 16), "click", "1")
    check("failure: its x closes it", wait(lambda: not tiles_shown(), 3), tiles_shown())
    check("failure: still nothing lost or reordered",
          [i["id"] for i in history()] == order_before)


def case_timeout(ctx):
    e = ctx["base"] + 40_000
    ctx["feed"].send(entry(e, TABLET, "sending"))
    wait(lambda: tiles_shown(), 3)
    timed_tile = tiles_shown()[0] if tiles_shown() else None
    ctx["feed"].send(entry(e, TABLET, "timed_out", reason="no_frame"))
    check("timeout: the tile fails",
          wait(lambda: any(t[2] == "failed" for t in tiles_shown()), 3), tiles_shown())
    shot(ctx, "timeout")
    time.sleep(1)
    ctx["feed"].send(entry(e, TABLET, "forwarding", late=True))
    check("timeout: a late frame brings it back",
          wait(lambda: any(t[2] == "arriving" for t in tiles_shown()), 3), tiles_shown())
    land(ctx, e, TABLET, test_png(644, 360), late=True)
    late_row = landed_row(644)
    check("timeout: the late image lands in its place",
          timed_tile and late_row and late_row[5] == timed_tile[5], f"{timed_tile} {late_row}")


def case_two_senders(ctx):
    f = ctx["base"] + 50_000
    ctx["feed"].send(entry(f, TABLET, "sending"))
    ctx["feed"].send(entry(f + 5, PHONE_ID, "sending"))
    ctx["feed"].send(entry(f + 10, TABLET, "sending"))
    check("two senders: three tiles", wait(lambda: len(tiles_shown()) == 3, 3), tiles_shown())
    shot(ctx, "two-senders")
    land(ctx, f + 5, PHONE_ID, test_png(646, 360))
    landed_row(646)
    time.sleep(0.8)
    land(ctx, f + 10, TABLET, test_png(647, 360))
    landed_row(647)
    time.sleep(0.8)
    land(ctx, f, TABLET, test_png(645, 360))
    landed_row(645)
    top3 = images()[:3]
    check("two senders: in the order they copied (tablet, phone, tablet)",
          [w for w, _ in top3] == [647, 646, 645]
          and [(i.get("source") or {}).get("device_id") for _, i in top3] == [TABLET, PHONE_ID, TABLET],
          [(w, (i.get("source") or {}).get("name")) for w, i in top3])


def case_restart(ctx):
    feed = ctx["feed"]
    g = ctx["base"] + 60_000
    feed.send(entry(g, TABLET, "sending"))
    wait(lambda: tiles_shown(), 3)
    restart_tile = tiles_shown()[0] if tiles_shown() else None
    connects = log_text("app").count("[clipsync] feed connected")
    feed.restart("tiles-s2")
    check("restart: Win11Clip reconnects",
          wait(lambda: log_text("app").count("[clipsync] feed connected") > connects, 15))
    check("restart: the tile says it did not arrive (clipsync restarted)",
          wait(lambda: any(t[2] == "failed" for t in tiles_shown()), 5), tiles_shown())
    shot(ctx, "restart")
    feed.send(entry(g, TABLET, "forwarding", session="tiles-s2", late=True))
    check("restart: the same clip comes back to life",
          wait(lambda: any(t[2] == "arriving" for t in tiles_shown()), 3), tiles_shown())
    land(ctx, g, TABLET, test_png(648, 360), late=True, session="tiles-s2")
    rrow = landed_row(648)
    check("restart: it lands in its tile's place",
          restart_tile and rrow and rrow[5] == restart_tile[5], f"{restart_tile} {rrow}")


def case_click(ctx):
    h = ctx["base"] + 70_000
    ctx["feed"].send(entry(h, TABLET, "sending"))
    wait(lambda: tiles_shown(), 3)
    ct = tiles_shown()[0] if tiles_shown() else None
    pastes = log_text("app").count("[SimulatePaste]")
    xy = window_xy(ctx["display"], ctx["window"])
    if ct and xy:
        xdotool(ctx["display"], "mousemove", str(xy[0] + 150), str(xy[1] + ct[5] + 50), "click", "1")
    time.sleep(1.5)
    check("click: a click on a tile pastes nothing and keeps the popup open",
          log_text("app").count("[SimulatePaste]") == pastes and popup_window(ctx["display"]))
    check("click: the tile is still there", tiles_shown(), tiles_shown())
    land(ctx, h, TABLET, test_png(649, 360))
    landed_row(649)


def case_scrolled(ctx):
    display = ctx["display"]
    xy = window_xy(display, ctx["window"])
    if xy:
        xdotool(display, "mousemove", str(xy[0] + 150), str(xy[1] + 250))
        for _ in range(6):
            xdotool(display, "click", "5")
            time.sleep(0.1)
    time.sleep(1)  # the rows are logged 300 ms after the scroll settles
    before = rows()
    visible = next((x for x in before if x[0] == "item" and x[5] > 60), None)
    check("scrolled: the list is scrolled", visible and before[0][5] < 0, before[:2])
    kept = log_text("app").count("kept the rows in place")
    ms = ctx["base"] + 80_000
    ctx["feed"].send(entry(ms, TABLET, "sending"))
    wait(lambda: tiles_shown(), 3)
    time.sleep(0.5)
    check("scrolled: the rows on screen kept their place",
          visible and item_top(visible[1]) == visible[5]
          and log_text("app").count("kept the rows in place") > kept,
          f"{visible} now {item_top(visible[1]) if visible else None}")
    land(ctx, ms, TABLET, test_png(650, 360))
    landed_row(650)
    time.sleep(0.5)
    # A new item used to swap the list for a spinner, so it came back at the top (B78).
    check("scrolled: still in place once the image landed",
          visible and item_top(visible[1]) == visible[5],
          f"{visible} now {item_top(visible[1]) if visible else None}")
    # Back to the top for the next cases.
    if xy:
        xdotool(display, "mousemove", str(xy[0] + 150), str(xy[1] + 250))
        for _ in range(20):
            xdotool(display, "click", "4")
    time.sleep(0.5)


def case_not_saved(ctx):
    stored = json.dumps(history())
    check("no tile was saved to the history",
          '"arriving"' not in stored and '"sending"' not in stored
          and len(history()) == ctx["seeded"] + ctx["landed"],
          f"{len(history())} items, {ctx['seeded']} seeded + {ctx['landed']} landed")


SEED = ["Meeting moved to 4 pm", "Pinned: the wifi password", "git log --oneline -5",
        "https://example.org/recipe", "Shopping: milk, eggs, bread", "Call the plumber",
        "Flight AI 101 at 06:40", "Dentist on Friday, 10:30", "npm run build && cargo test",
        "Parcel tracking: 4711 0815", "Book: The Left Hand of Darkness", "Lunch at 1?"]

CASES = [("one", case_one), ("three", case_three), ("big", case_big), ("failure", case_failure),
         ("timeout", case_timeout), ("two-senders", case_two_senders),
         ("restart", case_restart), ("click", case_click), ("scrolled", case_scrolled),
         ("not-saved", case_not_saved)]


def tiles():
    seed_text = [
        {"id": f"seed-{n}", "content": {"type": "Text", "data": text},
         "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - 600 * n)),
         "pinned": n == 1, "preview": text}
        for n, text in enumerate(SEED, start=1)]
    seed_app(seed_text)
    settings = json.loads((CONFIG / "user_settings.json").read_text())
    settings.update(theme_mode=THEME, clipsync_linked=True, dark_background_opacity=1.0,
                    light_background_opacity=1.0)
    (CONFIG / "user_settings.json").write_text(json.dumps(settings))
    sock = SANDBOX / "tiles.sock"
    feed = FeedServer(sock)
    display = xvfb()
    bus = private_bus()
    start_app("app", display, bus, sock)
    check("Win11Clip follows the feed (linked)",
          wait(lambda: "[clipsync] feed connected" in log_text("app"), 30), log_text("app")[-300:])
    window = show_popup(display, bus, sock)
    check("the popup opens", window)
    time.sleep(1.5)
    ctx = {"feed": feed, "display": display, "bus": bus, "sock": sock, "window": window,
           "base": int(time.time() * 1000), "landed": 0, "seeded": len(seed_text)}
    for name, fn in CASES:
        if not popup_window(display):
            ctx["window"] = show_popup(display, bus, sock)
            time.sleep(1)
        ctx["mark"] = len(log_text("app").splitlines())
        run_case(name, fn, ctx)
    # Unlink, a tile while unlinked, relink (Settings, part 8)
    run_case("link", link_flow, ctx)
    feed.close()


def link_buttons():
    """The clipsync buttons Settings drew last: {name: (x, y)} and the view height."""
    lines = [l for l in log_text("app").splitlines() if "clipsync link: " in l and "view=" in l]
    if not lines:
        return {}, 0, ""
    text = lines[-1].split("clipsync link: ", 1)[1].split(" (mono=")[0]
    view = int(text.split("view=", 1)[1].split()[0])
    found = {}
    for part in text.split("buttons=", 1)[1].split():
        name, _, at = part.partition("=")
        x, _, y = at.partition(",")
        found[name] = (int(x), int(y))
    return found, view, text


def settings_window(display):
    r = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", "Settings"],
                       env=base_env(DISPLAY=display), capture_output=True, text=True)
    ids = r.stdout.split()
    return ids[-1] if ids else None


def click_link_button(display, name):
    """Scrolls Settings until the button is on screen, then clicks it."""
    window = wait(lambda: settings_window(display), 15)
    if not window:
        return False
    xy = window_xy(display, window)
    for _ in range(12):
        found, view, _text = link_buttons()
        if name in found and 0 < found[name][1] < view - 10:
            x, y = found[name]
            xdotool(display, "mousemove", str(xy[0] + x), str(xy[1] + y), "click", "1")
            return True
        xdotool(display, "mousemove", str(xy[0] + 200), str(xy[1] + 200))
        for _ in range(5):
            xdotool(display, "click", "5")
        time.sleep(5.5)  # Settings looks again every 5 s while shown
    return False


def link_flow(ctx):
    feed, display, bus, sock = ctx["feed"], ctx["display"], ctx["bus"], ctx["sock"]
    ms = ctx["base"] + 90_000
    start_app("settings-instance", display, bus, sock, "--settings")
    check("link: Settings finds the running clipsync, linked",
          wait(lambda: "linked=true found=running" in link_buttons()[2], 20), link_buttons()[2])
    window = wait(lambda: settings_window(display), 10)
    if window:
        screenshot(display, f"tiles-settings-linked-{THEME}")
    asks = feed.requests.count("ignore-next")
    check("link: Unlink is one click", click_link_button(display, "clipsync-unlink"))
    check("link: unlinked (Win11Clip's own setting)",
          wait(lambda: "[Settings] clipsync unlinked" in log_text("app"), 5)
          and json.loads((CONFIG / "user_settings.json").read_text()).get("clipsync_linked") is False)
    check("link: the feed is closed when unlinked",
          wait(lambda: "linked=false found=running" in link_buttons()[2], 8), link_buttons()[2])
    screenshot(display, f"tiles-settings-unlinked-{THEME}")
    feed.send(entry(ms, TABLET, "sending"))
    window = show_popup(display, bus, sock)
    time.sleep(2)
    check("link: no tile while unlinked", not tiles_shown() and len(feed.subs) == 0,
          f"tiles {tiles_shown()} subscribers {len(feed.subs)}")
    if window:
        xdotool(display, "windowfocus", "--sync", window)
        xdotool(display, "key", "Return")
    time.sleep(2)
    check("link: a paste while unlinked does not ask clipsync anything",
          feed.requests.count("ignore-next") == asks, feed.requests[-5:])
    connects = log_text("app").count("[clipsync] feed connected")
    start_app("settings-instance-2", display, bus, sock, "--settings")
    check("link: Connect is one click", click_link_button(display, "clipsync-connect"))
    check("link: relinked, and the feed is back within a few seconds",
          wait(lambda: "[Settings] clipsync linked" in log_text("app")
               and log_text("app").count("[clipsync] feed connected") > connects, 8))
    window = show_popup(display, bus, sock)
    check("link: the tile of the clip still on its way shows again",
          wait(lambda: any(t[3] == "sending" for t in tiles_shown()), 5), tiles_shown())
    land(ctx, ms, TABLET, test_png(651, 360))
    check("link: it lands", landed_row(651), image_widths()[:2])
    check("link: Win11Clip and clipsync both still run",
          next(p for n, p in procs if n == "app").poll() is None and feed.server.fileno() >= 0)
