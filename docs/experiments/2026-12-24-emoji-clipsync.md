# Emoji panel stays open, native clipsync integration, UI ideas

Work queue item `win11clip-emoji-clipsync`, attempt 2 (resume).

| | |
|---|---|
| Date | 2026-12-24 |
| Time (IST) | attempt 1 about 10:10 to 10:20 (stopped, no record); attempt 2 from 10:21 |
| Model | Claude Opus 5.5 (`claude-opus-5-5`) |
| Laptop | main laptop, hostname `harsh`, HP Laptop 15-fd1xxx |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads |
| RAM | 22 GiB (24008104 kB) |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0, Wayland |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-emoji` |
| Branch | `feat/emoji-clipsync`, from `origin/master` at `510798c` |
| Tools | rustc 1.98.1, cargo 1.98.1, node 24.24.0, npm 11.21.3, Python 3.12.3 |
| Installed app | win11clip 0.7.6 (deb), never changed by this run |

## Running status

### Done

- Attempt 1 (before the 10:07 reboot test, no notes left): a release build of the unchanged
  code (`src-tauri/target/release/win11clip-bin`, sha256 `005843bdf514566f…`) and an
  untracked nested-GNOME-Shell test harness in `scripts/gui-test/`. Kept and continued.

### To do

- [ ] Part 1: emoji panel closes after one pick
- [ ] Part 2: native clipsync integration
- [ ] Part 3: UI ideas
- [ ] Install script for the test build (not run)

### Bugs

None yet.

## Progress at 11:45 IST (attempt 2 stopped here: usage limit)

Done (committed on feat/emoji-clipsync, not pushed yet):
* Part 1 (emoji closes the window): 09214f1 GUI harness, ef49934 B24, f8d2d89 keep the picker open
  (setting `keep_open_after_picker_paste`, default on; off = old behaviour), bb36abb B28, c32934f B30.
  GUI flows on the final build: 3 runs in a row, 17/17 each (2m30s, 2m17s, 2m33s). Baseline 510798c: 9/15.
* Part 2 backend d476a6d: `clipsync_feed.rs` (subscribe stream, image placeholders with
  15 s + 2 s/MiB (max 60 s) timeout then failure kept 60 s, source device per item, `send_item_to_devices`
  = ignore-next + write + `send`). Setting `show_clipsync_activity` (default on; off = no feed at all).
* Part 2 UI f050c71: placeholder tile, "from <device>" with colour dot, Send button + Ctrl+Enter.
* Rust tests (scripts/cargo-test-sandboxed.sh --no-fail-fast): 169 passed, 1 failed (B27, known,
  machine-dependent), 1 ignored. fmt and clippy -D warnings clean; npm run lint clean.
* The test script now also sandboxes TMPDIR and XDG_RUNTIME_DIR (no test can reach a live clipsync).

To do (next run):
* scripts/clipsync-live/run.sh is written; live.py is NOT written yet. Plan: relay + two daemons
  (group id made up, never family-a) on 127.0.0.1, two Xvfb displays, Win11Clip in bwrap with --dev /dev
  (no uinput), seed CONFIG/setup.json {"setupComplete": true}; checks: text and image from the
  phone get `source`, Send to devices reaches the phone, daemon stop/start logs feed closed/connected;
  --fake-feed mode for placeholder/failure screenshots.
* Docs: fill this record, STATUS.md (B28-B30, B24/B25 fixed on branch, B29 dead setting open),
  README, docs/install-test-build.md + script, docs/design/ui-ideas-2026-12.md.
* Push, draft PR to master, tracker entry, report, .done.
