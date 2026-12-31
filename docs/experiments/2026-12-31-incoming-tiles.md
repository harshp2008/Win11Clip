# Incoming tiles and optional clipsync

Work queue item `win11clip-incoming-tiles`, attempt 1. Unattended run (Harsh away).

| | |
|---|---|
| Date | 2026-12-31 |
| Time (IST) | 17:10 to (running) |
| Model | Claude Opus 5.5 (`claude-opus-5-5`) |
| Laptop | main laptop, hostname `harsh`, HP Laptop 15-fd1xxx |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB; 7.4 GiB available at the start |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0 |
| Disk | `/` 377 GB, 47 GB free at the start |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-incoming-tiles` |
| Branch | `feat/incoming-tiles`, made from `fix/small-bugs-ci` at `2b42c18` (PR #27, the top of the stack), with `feat/incoming-signal` (PR #23) merged in (`f327f13`) |
| clipsync | clipsync-lab `clipsync-incoming-status` (PR #15), read only, for its fake feed, test client and live check |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3, Python 3.12.3 |
| Load at start | 1.73 (1 min), 13 `claude` processes |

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
      and stopped" below. Two bugs found (B65, B66), fixed in `e5e998c`
- [x] Backend of parts 1 to 3: a tile sits where its image will land and the image takes that
      place, in the sender's order (`db37b3b`, `tile_order.rs`); tiles carry clipsync's phase
      and the failure reason; never saved to history (test)
- [x] Backend of part 7: `clipsync_link.rs`, setting `clipsync_linked`, four commands (`9c49e33`)

## To do

- [ ] Popup: tiles in place (inside Recent, not above Pinned), same height as an image row in
      every state, phase and sender, failed state, no jumps while scrolled
- [ ] Settings: the clipsync group with the link flow
- [ ] Parts 4 and 8: tests (one, three out of order, big, failure, timeout, two senders;
      absent, stopped, linked; link, unlink, relink), screenshots light and dark
- [ ] Docs, README, STATUS, PR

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
| B65 | fixed `e5e998c` | With clipsync stopped and its socket file left behind, every paste logged `[clipsync] ignore-next not confirmed (NotStarted); pasting anyway`. Now once until clipsync answers again |
| B66 | fixed `e5e998c` | With clipsync stopped cleanly (no socket) but installed, every paste first ran the `clipsync` command (a Python start, about 70 ms, then exit 2) and logged it. The command reaches the daemon through the same socket, so without a socket it cannot work: it is no longer run unless configured by hand |
| (no number, new code) | fixed `db37b3b` before commit | A sender missing from clipsync's roster showed its id on the tile instead of the name in the entry (`from.name`); found by the two-senders unit test |

## Choices (each with its undo)

| # | Choice | Undo |
|---|---|---|
| C1 | Base is `fix/small-bugs-ci`, the real top of the stack | rebase onto `fix/big-images` (`git rebase --onto origin/fix/big-images origin/fix/small-bugs-ci`) |
| C2 | PR #23 (`feat/incoming-signal`) merged in, so the tiles build on its feed reader | `git revert -m 1 f327f13` |
| C3 | "Older" between clips that came through tiles is the sender's `order` (copy time on the sender), between anything else this laptop's clock; an arrived item keeps its tile's key (`slot`, saved with the item) so tiles after a restart still sort against it | `tile_order.rs`; drop `slot` from `ClipboardItem` |
| C4 | An item inserted below newer ones gets a time between its neighbours' (so unpin, which sorts by time, keeps the order); its own arrival time is not kept | the clamp in `insert_item` |
| C5 | Without a socket, the `clipsync` command is not run unless one is configured in Settings (B66) | `choose_teller` |
| C6 | New settings files start **not linked**; files from before the link count as linked when "Show clipsync activity" or "Tell clipsync not to sync pastes" is on (both were on by default), so Harsh's setup keeps working after the update | `is_clipsync_linked` |
| C7 | Not linked means no contact with clipsync at all, `ignore-next` included (not only the feed and Send) | `tells_clipsync_about_pastes` |
| C8 | Without clipsync the popup shows nothing of it (no "Connect clipsync" hint): Harsh asked for less space on rows ("less space it takes on usually is better"); the link lives in Settings | add a hint in the footer |
| C9 | "Set up clipsync" opens clipsync's README after a confirm, it does not run `scripts/install.sh`: that script needs a checkout, `sudo apt` and a join code typed in a terminal | `open_setup_guide` |
