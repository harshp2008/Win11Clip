# Big images: memory (Win11Clip B59) and the 16 MB limit (Win11Clip B23)

Work queue item `win11clip-big-images`, attempt 1.

| | |
|---|---|
| Date | 2026-12-31 |
| Time (IST) | 00:11 to (running) |
| Model | Claude Sonnet 5.6 (`claude-sonnet-5-6`) |
| Laptop | main laptop, hostname `harsh` |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB; 10 GiB available at the start |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0 |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-images` |
| Branch | `fix/big-images`, made from `feat/send-ctrl` at `b2dbd5e` (PR #25), stacked on it |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3, wl-clipboard 2.2.1 |
| Load at start | 0.45 (1 min), 14 `claude` processes |

## The two bugs

- **B59**: the app was killed at an 863 MB peak with 40 MB and 10 MB image entries. Every image
  is base64 PNG in memory, in `history.json`, and in every `get_history` / `history-sync` message
  to the popup. (Recorded in clipsync-lab's `2026-12-18-images-and-ui.md`; it was not yet in
  Win11Clip's own STATUS.)
- **B23**: images over about 16 MB as PNG never reach the clipboard, silently
  ([2026-12-05-paste-diagnosis.md](2026-12-05-paste-diagnosis.md)).

## Cause of B23 (read from the source)

arboard 3.7.0 (`platform/linux/x11.rs`, `handle_selection_request`) answers a request with one
`change_property8` holding the whole payload. The X server takes at most 16 MiB per request, so
the call fails, and arboard then skips the `SelectionNotify` too: the reader waits and gets
nothing. It reads INCR but never writes it. On GNOME arboard always writes through X11
(XWayland): Mutter has no data-control protocol. On compositors that have it, arboard streams
through a pipe and has no limit.

## Design

Filled in below as built.

## Done / To do / Bugs (running)

Done:
- Read the earlier records, STATUS, the git log, the clipboard code and arboard's X11 code.
- Baseline on the untouched branch: `npm run test:unit` 34/34, `npm run lint` clean.

To do:
- [ ] Baseline `cargo test` (needs `dist/` built first) and a release binary for "before"
      measurements
- [ ] B59: images as files, lazy thumbnails, limits, safe migration
- [ ] B23: own X11 owner with INCR for large images, errors shown in the popup
- [ ] Bugs found on the way
- [ ] Full suite, Xvfb test, nested GNOME Shell tests
- [ ] Peak RSS before and after (10 and 40 MB images)
- [ ] README, ARCHITECTURE, STATUS, release notes, draft PR

Next step: build the baseline binary, then `image_store.rs`.
