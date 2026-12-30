# Big images: memory (Win11Clip B59) and the 16 MB limit (Win11Clip B23)

Work queue item `win11clip-big-images`, attempt 1.

| | |
|---|---|
| Date | 2026-12-31 |
| Time (IST) | 00:11 to 01:50 |
| Model | Claude Sonnet 5.6 (`claude-sonnet-5-6`) |
| Laptop | main laptop, hostname `harsh` |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB; 10 GiB available at the start |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0 |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-images` |
| Branch | `fix/big-images`, made from `feat/send-ctrl` at `b2dbd5e` (PR #25), stacked on it |
| Head | the branch's last commit (see the PR) |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3, wl-clipboard 2.2.1, xclip 0.13, Python 3.12.3 |
| Load at start | 0.45 (1 min), 14 `claude` processes |

Nothing was installed. The installed `win11clip`, its `history.json`, the running app, the real
clipboard and the GNOME extensions in use were not touched: every run used a private Xvfb or the
nested headless GNOME Shell of `scripts/gui-test/`, with its own HOME, config and data folders.

## The bugs

| Bug | State | What |
|---|---|---|
| B23 | fixed | A PNG over about 16 MB never reached the clipboard, silently |
| B59 | fixed | Every picture was base64 in memory, in `history.json` and in every message to the popup; the app was killed at an 863 MB peak with 40 MB and 10 MB entries (recorded in clipsync-lab, `2026-12-18-images-and-ui.md`) |
| B60 | fixed (found here) | A picture of a few MB copied by `xclip` never entered the history, and then nothing could paste it: the app asked for text first |
| B61 | fixed (found here) | A failed paste from the popup did nothing and said nothing |
| B62 | fixed (found here) | `history.json` was rewritten in place; a damaged one loaded as empty and was overwritten by the next save |
| B63 | fixed (found here) | The short-lived second instance that Super+V starts read and parsed the whole history |
| (test) | fixed (found here) | The GUI harness's `uinput_shim.c` kept faking `ioctl` on its socket's number after the app closed it; a later socket with that number stayed in blocking mode |
| B27 | open, not new | `test_is_adaptive_dock_installed` depends on the machine |

## Causes

**B23.** arboard 3.7.0 (`platform/linux/x11.rs`, `handle_selection_request`) answers a request
with one `change_property8` holding the whole payload. The X server takes at most 16 MiB per
request, so the call fails, and arboard then skips the `SelectionNotify` too: the reader waits and
gets nothing. It reads INCR but never writes it. On GNOME arboard always writes through X11
(XWayland): Mutter has no data-control protocol. On compositors that have it, arboard streams
through a pipe and has no limit.

**B60.** `xclip -t image/png` answers a request for *any* target with its data. The watcher asked
for text first; for a picture of a few MB `xclip` answered in pieces (INCR), the text read did not
follow that, and `xclip` was left in the middle of a transfer: from then on it answered no one.
Measured on a private Xvfb: after one `get_text`, `TARGETS` returned 0 bytes and `get_image`
failed, at 1000×700 (2 MB) and 3000×2000; at 200×100 nothing broke. The same happened in the
nested GNOME Shell, where the copy never entered the history.

**The hang while fixing B60.** The first version of the format query worked on Xvfb and hung the
app in the nested shell. `strace` showed the new X socket without `O_NONBLOCK`, although x11rb
asks for it with `ioctl(FIONBIO)`: the harness's preload swallowed that `ioctl` (table above).
The app was right; the harness was not.

## What was built, and why

**Writing pictures (B23).** `clipboard_image.rs`: up to 8 MiB of PNG, or with data-control,
arboard as before. Larger ones go to `x11_image.rs`: the app's own selection owner with ICCCM
INCR in 1 MiB pieces. Options weighed: an error only (the picture still cannot be pasted);
`wl-copy` (on GNOME it needs a focused surface, so it flashes a window and takes focus from the
paste target); an own INCR owner (chosen: no focus, no extra process, testable on Xvfb). A newer
arboard that writes INCR was not found.

**Reading (B60).** `clipboard_formats.rs` asks the owner for `TARGETS` (300 ms at most) and only
offered formats are read, by the history watcher, the save-and-restore of picker pastes and the
clipsync notice. The same connection counts owner changes (XFixes), and the watcher reads a
picture once per copy; before, it took it through the X server and decoded it twice a second for
as long as it stayed on the clipboard. When the question cannot be asked (data-control, no X, no
answer), reading is as before.

**Storage (B59).** `image_store.rs`: `~/.local/share/win11clip/images/<uuid>.png` and
`.thumb.png`, `history.json` holds the names; the page loads them through `w11cimg://` URLs, so
events and command replies carry no picture. Files are written to a temporary name, synced and
renamed, mode 0600. `history.json` is written the same way.

**Migration (B59, B62).** At the first start a history with pictures inside is copied to
`history.json.before-images` (then `.1` to `.4`), the pictures are moved out; backups older than
30 days are removed, and Clear all removes them at once. A history that does not parse is renamed
`history.json.unreadable-<time>` (its picture folder too) instead of being overwritten; when the
file cannot be read at all, nothing is saved.

**Limits.** 50 entries as before. A picture over 64 MiB of PNG is scaled down (the footer says
from what size). Unpinned pictures take at most 512 MiB on disk, oldest removed first.

## Choices, and how to undo each

| Choice | Why | Undo |
|---|---|---|
| Own INCR owner instead of `wl-copy` or only an error | no focus change, no flash | make `set_png` in `clipboard_image.rs` use arboard only |
| Own owner only above 8 MiB | small pictures keep the well-used path | `DIRECT_LIMIT` in `clipboard_image.rs` |
| Picture files served by a custom URL scheme | no base64 in messages | `app/image_protocol.rs` and `listImageSrc` in `_HistoryItemUtils.ts` |
| 64 MiB per picture, scaled down above | the item asked for a cap | `MAX_IMAGE_BYTES` in `image_store.rs` |
| 512 MiB of unpinned pictures on disk | 50 huge screenshots could fill 3 GB | `MAX_UNPINNED_BYTES` |
| Backups of the old history for 30 days | a way back without keeping pictures for good | `BACKUP_KEEP` in `clipboard_manager.rs` |
| `"base64": ""` still written | an older version loads the file instead of failing on it | the `Image` variant in `clipboard_manager.rs` |
| No sweep when `history.json` is missing | a history moved aside can be put back | the `NotFound` arm of `load` |
| Ask for `TARGETS` before every read | B60 | `may_have` calls in `watchers.rs`, `pick_restore.rs`, `clipsync_notify.rs` |
| A picture read once per copy (XFixes) | no decode twice a second | `image_read_at` in `watchers.rs` |
| Bug numbers B60 to B63 | free on every branch (B59 and B77 are taken) | renumber in STATUS and here |

## Tests

| Suite | Base (`b2dbd5e`) | This branch |
|---|---|---|
| `scripts/cargo-test-sandboxed.sh --no-fail-fast` | 228 passed, 1 failed (B27), 1 ignored | 254 passed, 1 failed (B27), 1 ignored |
| `npm run test:unit` | 34/34 | 34/34 |
| `npm run lint` | clean | clean |
| `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` | not run | clean |
| `gui-test/run.sh flows.py` | not run | 44/44 |
| `gui-test/run.sh layout.py` | not run | 10/10 |

The 26 new Rust tests: 7 in `image_store.rs`, 18 in `tests/image_history.rs` (migration of a
synthetic old file, backups, damaged and unreadable histories, limits, deletion, downgrade) and
`tests/big_images_x11.rs` on its own Xvfb (a picture over 16 MiB read byte for byte by `xclip`
and pixel for pixel by arboard, two readers at once, a reader that leaves half way, `xclip` as
owner, one change count per copy). It skips when `Xvfb` or `xclip` is missing. Three new GUI
scenarios: `big_image_click`, `big_image_copy`, `image_file_gone_says_so`.

The full `flows.py` ran three times: 43/44 (`emoji_multi`: the popup was still on the clipboard
tab when the harness clicked an emoji, at load 5.5), 43/44 (`tab_first_frame`: every captured
frame blank), then 44/44. The two that failed passed alone, 3 of 3 and 4 of 4, the second also 4
of 4 on the base build. The 44/44 run and the layout run used the build before the last change to
`load` (a missing history no longer sweeps pictures), which the Rust tests cover.

## Memory, before and after

`scripts/gui-test/run.sh [--binary PATH] memory.py 40 10`: a history in the old form with two
random pictures (PNG 40.0 MB and 10.0 MB) and five texts, in the nested GNOME Shell, so the real
app with WebKit. Peak PSS summed over the app's process tree, MB (10^6 bytes), first and second
round. 01:35 to 01:46 IST, load 1.3 to 3.3 (1 min, mostly the measurement itself), 12 `claude`
processes, nothing else heavy; the work queue was held quiet.

| Phase | Base | This branch |
|---|---|---|
| first start (this branch migrates here) | 1044 / 1038 | 517 / 503 |
| popup opened twice | 794 / 873 | 419 / 405 |
| paste the 40 MB picture | 1960 / 1603, **nothing arrives** (B23) | 426 / 412, pasted |
| another program copies a 10 MB picture | 2115 / 2116 | 475 / 461 |
| later start | 1377 / 1370 | 332 / 333 |
| popup opened twice, later | 690 / 687 | 336 / 337 |

| Other | Base | This branch |
|---|---|---|
| app process peak RSS, largest phase | 914 / 936 | 335 / 348 (the migration), 243 afterwards |
| app process peak RSS, later start | 639 / 631 | 179 / 179 |
| the second instance Super+V starts, peak RSS | 349 / 350 | 54 / 54 |
| `history.json` at the end | 155.94 MB | under 5 KB |

With an empty history the tree is about 310 to 330 MB (mostly WebKit), so after the upgrade the
two large pictures cost next to nothing until they are pasted.

The first measurements of the night were thrown away: the script wrote a text item with hour 24,
so no history loaded in either build (and it read the helper's memory wrongly). The script now
stops if the history does not load.

## Found about the laptop (for STATUS)

`/usr/bin/win11clip-bin` has the sha256 of the send-ctrl build (`669972a1…`), swapped into the
0.7.6 package on 30 Dec 13:44 (`~/.local/share/win11clip-backups/20261230-134417`). STATUS said
those fixes were not installed; corrected.

## Known limits

- Text over about 16 MB still cannot be written to the clipboard on X11 and GNOME (arboard).
- On a bare X session without a clipboard manager, a picture pasted from history leaves the
  clipboard when the app quits (as B31 for other items).
- A clipboard owner that changes its content without taking ownership again would not be re-read
  (X11 programs take ownership for each copy).
- Clear all does not remove a `history.json.unreadable-<time>` copy or its pictures.

## How to revert

Do not merge the PR, or revert the branch's commits (`git revert b2dbd5e..<last commit>`).
On a machine that ran the new build: stop Win11Clip and copy `history.json.before-images` over
`history.json` (pictures copied after the upgrade exist only as files in `images/`).

## Done / To do / Bugs (running)

Done:
- Read the earlier records, STATUS, the git log, the clipboard code and arboard's X11 code.
- B59, B23, B60, B61, B62, B63 and the harness bug, with tests.

To do: see [STATUS.md](STATUS.md).
