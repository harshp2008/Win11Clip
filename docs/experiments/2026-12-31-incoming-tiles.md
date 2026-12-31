# Incoming tiles and optional clipsync

Work queue item `win11clip-incoming-tiles`. Unattended run (Harsh away). Attempt 1 stopped at
about 18:00 IST with the popup and Settings committed and the live test half written; attempt 2
(started 19:54 IST) carried on in the same worktree and branch.

| | |
|---|---|
| Date | 2026-12-31 |
| Time (IST) | attempt 1: 17:10 to about 18:00; attempt 2: 19:54 to 21:45 |
| Model | Claude Opus 5.5 (`claude-opus-5-5`) |
| Laptop | main laptop, hostname `harsh`, HP Laptop 15-fd1xxx |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB; 7.4 GiB available at the start |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0 |
| Disk | `/` 377 GB, 47 GB free at the start |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-incoming-tiles` |
| Branch | `feat/incoming-tiles`, made from `fix/small-bugs-ci` at `2b42c18` (PR #27, the top of the stack), with `feat/incoming-signal` (PR #23) merged in (`f327f13`) |
| PR | draft [#29](https://github.com/harshp2008/Win11Clip/pull/29) on #27; head `6fe99a7` when the PR was opened (later commits: docs only) |
| clipsync | clipsync-lab `clipsync-incoming-status` (PR #15), read only, for its fake feed, test client and live check |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3, Python 3.12.3 |
| Load at start | attempt 1: 1.73 (1 min), 13 `claude` processes; attempt 2: 1.62, 11 |

Nothing installed is touched: not the installed Win11Clip, its `history.json`, the live
clipsync daemon, the real clipboard or the GNOME extensions in use. Tests run with a throwaway
HOME, on a private `Xvfb`, in the nested headless GNOME Shell of `scripts/gui-test/`, or in the
clipsync live sandbox.

## Base

The item says to branch from the newest branch of the stack, "big-images or send-ctrl,
whichever is on top". Since that was written, `fix/small-bugs-ci` (PR #27) was stacked on
`fix/big-images`, so this branch starts there (choice C1). The feed reader of PR #23
(`feat/incoming-signal`, on `fix/ux-round2`) was not in this stack; it is merged in (C2).

## Done

- [x] Worktree and branch; PR #23 merged in (conflicts: both sides adding, kept both)
- [x] Part 6, today's state (base `2b42c18`, build sha256 `de31387c…`): see "clipsync absent
      and stopped" below. Two bugs found (B73, B74; first numbered B65, B66), fixed in `e5e998c`
- [x] Backend of parts 1 to 3: a tile sits where its image will land and the image takes that
      place, in the sender's order (`db37b3b`, `tile_order.rs`); tiles carry clipsync's phase
      and the failure reason; never saved to history (test)
- [x] Backend of part 7: `clipsync_link.rs`, setting `clipsync_linked`, four commands (`9c49e33`)
- [x] Popup: tiles in place inside Recent, same height as an image row (`a3493ec`)
- [x] Settings: the clipsync group with the link flow (`6790f50`)
- [x] Attempt 2: first live run of attempt 1 read (36/41, 17:57); B75 (phase not shown) fixed
      `e597f09`; B76 (rows move up and back on landing) fixed `643735c`; the live test split
      into resumable cases with results on disk as they come (`87f3a2c`)

- [x] B78 (a scrolled list jumped to the top at every new item) fixed `ff9b75e`
- [x] `--tiles` 45/45 in dark and light (builds `dabe7b2a…` and `ca176722…`); real clipsync
      daemons (clipsync-lab PR #15 at `093fc24`): live 30/30, big image 11/11
- [x] Settings without clipsync checked live (`--optional`: 37/37 not linked, 33/33 linked),
      "Set up clipsync" asks first and opens nothing in the test (fake opener)
- [x] GUI scenarios run in any clipsync state (`--clipsync`), results on disk, `--resume`
      (`d42e125`); their ignore-next checks fixed for B74 (`2c68429`)
- [x] `scripts/test-suite.sh` (`1ed94c8`); docs, README, ARCHITECTURE, STATUS, release notes
      (`6909989`)
- [x] The full suite in every clipsync state, with reruns (see "Tests")
- [x] Screenshots light and dark into `docs/img/incoming-tiles/` (`f24a011`)

## To do

- [ ] Push, draft PR on PR #27, report, tracker, cleanup (in progress at 21:33)
- [ ] Next run: B79 (keep the sandbox of a failing `big_image_copy`), B80, and Harsh trying the build

## clipsync absent and stopped (part 6, before any change)

`scripts/clipsync-live/run.sh --binary <base build> --optional`, 17:40 IST: the app in the
sandbox for about 35 s per case with two copies, the popup, Ctrl held over a row, two pastes.

| Case | Starts, copies, pastes | clipsync log lines | `clipsync` command runs | Send cue with Ctrl |
|---|---|---|---|---|
| absent (no socket, no command) | yes | 0 | 0 | none |
| stopped, socket file left behind | yes | 2 (one per paste: `ignore-next not confirmed (NotStarted)`) | 0 | none |
| stopped cleanly, `clipsync` on PATH | yes | 2 (`Failed(Some(2))`) | **2 (one before each paste)** | none |

Package: the `.deb` and `.rpm` dependencies (`tauri.conf.json`) and `install.sh` do not name
clipsync; nothing at start checks for it. The feed's retries (1, 2, 5, 10, then every 30 s) log
nothing. The popup shows no send cue, no "Send to devices" and no footer hint without a running
clipsync (Send flow B gated it already). So the hard dependency was only the paste notice.

## Bugs

| # | State | Bug |
|---|---|---|
| B73 | fixed `e5e998c` | With clipsync stopped and its socket file left behind, every paste logged `[clipsync] ignore-next not confirmed (NotStarted); pasting anyway`. Now once until clipsync answers again |
| B74 | fixed `e5e998c` | With clipsync stopped cleanly (no socket) but installed, every paste first ran the `clipsync` command (a Python start, about 70 ms, then exit 2) and logged it. The command reaches the daemon through the same socket, so without a socket it cannot work: it is no longer run unless configured by hand |
| B75 | fixed `e597f09` | A tile that went from sending to forwarding kept saying "sending": a new phase did not count as a change of the view (found by the first live run) |
| B76 | fixed `643735c` | When an image landed, the rows below moved up by one row and back: the feed told the popup the tile was gone before the image was in the history (the live run's scroll keeper logged -137 px) |
| B78 | fixed `ff9b75e` | A new clipboard item sent a scrolled history back to the top and drew every row again: each `clipboard-changed` refetched with the loading state on, which swaps the list for a spinner. Older than this branch; found by the `--tiles` scrolled case (failed in 1 of 2 runs before the fix, passed in 6 of 6 after) |
| B79 | open, intermittent | GUI scenario `big_image_copy` (a picture over 16 MB copied with `xclip`): 2 of 9 runs timed out waiting for the picture in the history, both with clipsync absent, both early in the evening; 7 runs after passed (one with the sandbox kept). The app log of the failures was not kept. clipsync is not on that path, so the state is probably chance; compare the small-bugs record's intermittent scenarios |
| B80 | open, small | `win11clip-bin --version` opens an X11 clipboard handle (the B31 keeper in `main.rs`) before it prints the version; from a shell without a display it waits for the X11 timeout and prints "Cannot hold the clipboard open" first. `install-test-build.sh` runs `--version`. Fix: handle `--version`/`--help` before the keeper |
| (test, no number) | fixed `2c68429` | The GUI scenarios' "clipsync ignore-next called once" counted runs of the fake `clipsync` command, which B74 stopped running without a socket: 3 scenarios failed in every state but linked. Attempt 1 had not run the GUI suite after `e5e998c` |
| (no number, new code) | fixed `db37b3b` before commit | A sender missing from clipsync's roster showed its id on the tile instead of the name in the entry (`from.name`); found by the two-senders unit test |

## Choices (each with its undo)

| # | Choice | Undo |
|---|---|---|
| C1 | Base is `fix/small-bugs-ci`, the real top of the stack | rebase onto `fix/big-images` (`git rebase --onto origin/fix/big-images origin/fix/small-bugs-ci`) |
| C2 | PR #23 (`feat/incoming-signal`) merged in, so the tiles build on its feed reader | `git revert -m 1 f327f13` |
| C3 | "Older" between clips that came through tiles is the sender's `order` (copy time on the sender), between anything else this laptop's clock; an arrived item keeps its tile's key (`slot`, saved with the item) so tiles after a restart still sort against it | `tile_order.rs`; drop `slot` from `ClipboardItem` |
| C4 | An item inserted below newer ones gets a time between its neighbours' (so unpin, which sorts by time, keeps the order); its own arrival time is not kept | the clamp in `insert_item` |
| C5 | Without a socket, the `clipsync` command is not run unless one is configured in Settings (B74) | `choose_teller` |
| C6 | New settings files start **not linked**; files from before the link count as linked when "Show clipsync activity" or "Tell clipsync not to sync pastes" is on (both were on by default), so Harsh's setup keeps working after the update | `is_clipsync_linked` |
| C7 | Not linked means no contact with clipsync at all, `ignore-next` included (not only the feed and Send) | `tells_clipsync_about_pastes` |
| C8 | Without clipsync the popup shows nothing of it (no "Connect clipsync" hint): Harsh asked for less space on rows ("less space it takes on usually is better"); the link lives in Settings | add a hint in the footer |
| C9 | "Set up clipsync" opens clipsync's README after a confirm, it does not run `scripts/install.sh`: that script needs a checkout, `sudo apt` and a join code typed in a terminal | `open_setup_guide` |
| C10 | Bug numbers B73 to B76: B65 to B72 were taken the same morning on `docs/feature-plans-2026-12`. The commit messages of `e5e998c`, `ed9ff9b`, `e597f09` and `643735c` still say B65 to B68 (not rewritten, so the commit ids here stay right) | none needed |
| C11 | Test results go to disk as they come: `out/<run>-results.jsonl` (one line per check, one per finished case) and `out/<run>-summary.md`; `--resume` skips finished cases. The cases were made independent of each other for that (each checks only its own images) | `87f3a2c` |

| C12 | B78: listener refreshes of the history (`clipboard-changed`, `history-cleared`) no longer show the loading state; the first load and the error paths still do | `ff9b75e` |
| C13 | A click or Enter on a tile does nothing, and the tile is not in the keyboard order: there is nothing to paste yet, and pasting the clipboard instead would paste the wrong thing. Only its × acts | make the tile a button that waits and pastes on arrival |
| C14 | GUI scenarios: `--clipsync STATE` applies to every scenario that does not choose its own; the default stays as before (`stopped-clean`: the command on PATH, no socket); the three "no clipsync" scenarios now say `clipsync=False` | `d42e125` |
| C15 | clipsync PR #15 was used from a `git archive` copy in a throwaway folder (`/tmp/w11c-sandbox.FkGOfZ`), so no other run's clipsync worktree was touched; only `git fetch` ran in the main clipsync-lab checkout (no branch change) | none needed |
| C16 | The suite's per-step and per-case results are committed (`docs/experiments/results/2026-12-31-incoming-tiles/`), its logs are not (`.gitignore`) | delete the folder |
| C17 | Settings looks for clipsync every 5 s only while it is shown (it is hidden, not closed) | `7c56bed` |
| C18 | The PR goes on PR #27 (`fix/small-bugs-ci`), the top of the stack; it also carries PR #23 | retarget the PR |

## Tests

Build under test: `ca1767226f84070cd1336e9623f1721fb4dc4ba5da9c317c2e821617af42c623`
(`src-tauri/target/release/win11clip-bin`, from `15065f4`; no app source changed after it).
clipsync for the real-daemon steps: clipsync-lab PR #15 at `093fc24`.

**Full suite**, `scripts/test-suite.sh --lab …`, 20:32 to 21:15 IST. Load at the start 1.86
(1 min), 11 `claude` processes; up to 3.3 (15 min) during the GUI steps, with other runs'
builds and tests going. Results:
[results/2026-12-31-incoming-tiles/summary.md](results/2026-12-31-incoming-tiles/summary.md).

| Step | clipsync | Result |
|---|---|---|
| lint | | clean |
| unit (`node --test`) | | 54 passed, 0 failed, 0 skipped |
| cargo (sandboxed) | | 292 passed, 0 failed, 1 ignored |
| GUI scenarios | absent | 47/47 scenarios, 212/212 checks |
| GUI scenarios | stopped (socket file left) | 44/47, 200/203: `text_click`, `big_image_click` (popup not focused within 8 s), `big_image_copy` (B79) |
| GUI scenarios | stopped cleanly (command installed) | 46/47, 207/208: `ctrl_hold_clipsync_stopped` (popup not focused within 8 s) |
| GUI scenarios | linked (fake clipsync running) | 47/47, 212/212 |
| GUI scenarios | unlinked (running, not linked) | 47/47, 212/212 |
| live `--optional` | linked; absent, stopped, stopped cleanly | 33/33 checks |
| live `--optional` | not linked; the same three | 37/37 checks |
| live `--tiles` | scripted feed, dark | 45/45 checks |
| live `--tiles` | scripted feed, light | 45/45 checks |
| live (default) | real daemons: relay, laptop, phone | 30/30 checks |
| live `--slow` | real daemons, 5.9 MB image | 11/11 checks |

The four "popup not focused" failures: right after the suite, the same scenarios with clipsync
stopped passed 8 of 8 (`text_click` ×3, `big_image_click` ×2, `ctrl_hold_clipsync_stopped` ×3,
21:15, load 1.6); their logs show nothing clipsync does while the popup shows (one "not
running" line per app start, B73). Taken as the GUI harness's known focus intermittents under
load (STATUS, "Intermittent GUI scenarios").
Both steps again in full, 21:17 to 21:31 IST, while other runs were busy (load 20 at the start,
4 to 7 after; [results/…/rerun/](results/2026-12-31-incoming-tiles/rerun/summary.md)):
stopped cleanly 47/47 scenarios (212/212 checks); stopped 46/47 (211/212), this time
`rich_paste_plain` ("plain text arrives"), which does not involve clipsync and passed 3 of 3
alone right after. No scenario failed twice in a row, and none fails in a way tied to clipsync's
state.

**Link, unlink, relink** (part 8) is the `link` case of `--tiles`, in both themes: 11 checks
each, all passed. **Before the fixes** (attempt 1's first live run, 17:57): `--tiles` 36/41.

Earlier runs this attempt (same or earlier builds): `--tiles` 45/45 four times (dark, light),
44/45 once (B78, light, before its fix); live 30/30; `--slow` 11/11; `--optional` 37/37 and
33/33; GUI spot runs: the seven ignore-next scenarios 6/7 absent (B79) and 7/7 linked;
`big_image_copy` 1/1, 2/2, 4/4 and 6/6 absent.

**Incident, no effect:** at 21:25 I ran the build's `--version` in my own shell (no display) to
check it; it waited on the X11 clipboard timeout (B80) and exited. It does not read or write the
history: `~/.local/share/win11clip/history.json` was last written at 20:02 by the installed app,
no `images/` folder or `history.json.before-images` appeared, and the installed app (pid 11466)
kept running.

## Trying it (Duet: the gateway's terminal and its run-as-root tool)

The build is kept, with the install script, in
`~/.local/share/win11clip-test-builds/incoming-tiles-ca176722/` (12 MB; the worktree is removed).
sha256 `ca1767226f84070cd1336e9623f1721fb4dc4ba5da9c317c2e821617af42c623`.

1. As harsh (gateway terminal):
   `~/.local/share/win11clip-test-builds/incoming-tiles-ca176722/scripts/install-test-build.sh --binary ~/.local/share/win11clip-test-builds/incoming-tiles-ca176722/win11clip-bin`
   (checks, backs up the installed binary, settings and history, prints steps 2 and 3)
2. As root (the gateway's sudo tool), the `--root-step <backup folder>` line step 1 printed
   (it checks the sha256 above, then copies)
3. As harsh, the `--restart <backup folder>` line step 1 printed

Undo: `~/.local/share/win11clip-backups/latest/revert.sh`. The first start moves pictures out of
`history.json` (big-images, `fix/big-images`); the old file stays as
`history.json.before-images` for 30 days.

What to try: with clipsync-lab PR #15 running on the laptop and the phone, copy two or three
images on the phone quickly and open Win+V: tiles in the order you copied, each image landing in
place. Scroll down a little and copy another: nothing under the pointer moves. Settings →
clipsync: Unlink (no tiles, no send cue), then Connect.

## Standing rules that did not apply

- Material 3 Expressive (rule 14): no mobile app UI was changed. The tiles and the Settings group
  follow Win11Clip's own Windows 11 look, as the rest of the popup.
- Undo and redo (rule 15): nothing here has undo. Closing a failed tile only hides a notice
  (nothing is lost; the image, if it still comes, brings the tile back), and Unlink is undone by
  Connect.
- flameshot-fast (rule 16): not touched.
- Measurements (rule 11): none taken; "the tile shows at once" (under 1 s, 0.02 s seen) is a
  functional check, under the load noted in "Tests".

## Results files

Live while a run goes: `scripts/clipsync-live/out/tiles-dark-summary.md` (and `-light-`,
`optional-…`), e.g. `watch -n2 cat scripts/clipsync-live/out/tiles-dark-summary.md`. Final
copies of every run's `results.jsonl` are in
[results/2026-12-31-incoming-tiles/](results/2026-12-31-incoming-tiles/).
