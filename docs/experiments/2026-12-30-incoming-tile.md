# 2026-12-30: the loading tile follows clipsync's incoming feed

Unattended Claude Code run (work-queue item `clipsync-part0-incoming`). The main record is in
clipsync-lab: `docs/experiments/2026-12-30-incoming-signal.md` on branch `feat/incoming-signal`.
This page has the Win11Clip half. Nothing installed was touched: no installed Win11Clip, no live
clipsync daemon or hub. Every live check ran in the sandbox of `scripts/clipsync-live/`.

| What | Value |
|---|---|
| Date | 2026-12-30, Win11Clip part about 09:20 to 10:55 IST |
| Laptop | Main: HP Laptop 15-fd1xxx, Intel Core Ultra 7 155H, 22 threads, 22 GB RAM, Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic |
| Branch | `feat/incoming-signal`, from `origin/fix/ux-round2` `3b8fa8b` (stack: `feat/emoji-clipsync` PR #19, `fix/ux-round2` PR #21) |
| Build | `npm run build`, `cargo build --release` (cargo 1.98.1), `src-tauri/target/release/win11clip-bin` |
| clipsync | clipsync-lab `feat/incoming-signal` (the worktree, read only) |

## Done

1. `src-tauri/src/clipsync_feed.rs` reads clipsync's `incoming` event (feature `incoming` 1):
   a tile per entry `id` from `sending` on. It takes its state and timers from clipsync
   (`failed`, `timed_out`, and a late entry that revives it). The snapshot's `incoming` list
   is read on connect, and a new `session` fails the tiles clipsync no longer lists. When
   clipsync says `arrived`, the next clipboard image takes that tile's place; `written: false`
   just removes the tile. Tiles sort by the sender's order. The older shape (`from` as a plain
   id) is still read.
2. `src-tauri/src/app/watchers.rs` logs the placeholder count when it changes (counts only) from
   both the feed and the clipboard watcher. The live check times these lines.
3. `scripts/clipsync-live/`: `--slow`, a real check (11 checks) with a 5.9 MB image; the test
   daemons use the image helper (python-xlib copied into the sandbox).
4. Docs: [../clipsync.md](../clipsync.md), [../testing/clipsync-live.md](../testing/clipsync-live.md),
   README, release notes, [STATUS.md](STATUS.md).

## Tests

- Rust: `cargo test`: 198 passed, 1 ignored (lib 154, of which `clipsync_feed` 28: 21 before, 7 new).
- Live check, sandbox, against clipsync-lab `feat/incoming-signal`: live 20/20, fake feed 3/3,
  `--slow` 11/11 (after the two fixes below).

## Timings (`--slow`, 5.9 MB PNG, phone to laptop)

Ten runs with the work-queue QUIET file set (10:43 to 10:48 IST). Load average 3.4 to 5.6 at
22 threads, 11 `claude` processes; a Windows game under Wine used about 2.3 cores all through,
and another run's Gradle and Kotlin daemons were compiling until 10:45.

| From the copy on the phone to | Median | Min | Max |
|---|---|---|---|
| the laptop's first `incoming` entry (`sending`) | 0.63 s | 0.43 s | 1.00 s |
| Win11Clip's loading tile | 0.64 s | 0.43 s | 1.01 s |
| the image taking the tile's place | 1.69 s | 1.31 s | 2.87 s |
| the image in the history (the check's own poll) | 2.32 s | 1.72 s | 3.87 s |

The tile came within 1 s in 9 of the 10 timed runs; the miss was 1.011 s. Six more untimed
runs: 5 within 1 s, one at 1.47 s. 14 of 16 overall. The sender's time before the
announce: clipboard poll 0 to 0.2 s (the test daemons poll every 0.2 s; the default is 0.5 s),
xclip read of 5.9 MB about 35 ms, JSON and base64 about 40 ms, the node's Fernet encryption
50 to 115 ms. The rest is scheduling under load. The tile itself follows the entry within
20 ms.

## Bugs found and fixed during the run (in the new code, before any commit)

- The first `--slow` run passed 10 of 11: the tile was replaced, but the placeholder log line
  came only from the feed's callback, not from the clipboard watcher's claim, so the check never
  saw the tile go. Both paths now log through one function.
- The tile said "10.0 MB" for a 5.9 MB image: it showed the size on the wire. It now shows about
  9/16 of that until clipsync reports the image's own size (`writing`), then the real size.

## Open

- One timed run failed one other check after 24 s (the tile came at 0.49 s and the image in
  1.82 s); its results file was overwritten by the next run, so which check failed is not known.
  Not seen in the six runs after.
- The 1 s goal is missed now and then under load (2 of 16). An easy cut is to send the announce
  before the node encrypts (its wire size can be computed): 50 to 115 ms. Not done.

## Choices (each with its undo)

| # | Choice | Undo |
|---|---|---|
| W1 | A tile driven by clipsync ignores Win11Clip's own image timeout; only a feed gone for 5 s fails it | revert `cd367d2` |
| W2 | A clipboard image takes first the tile clipsync said `arrived` for (within 3 s), then one it is `writing`; never a driven tile still on its way | same |
| W3 | The tile shows about 9/16 of the wire size until the real size is known | the `bytes` lines in `incoming_entry` |
| W4 | `--slow` turns the image helper on for the test daemons and copies python-xlib into the sandbox | `group_up(image_helper=True)` in `slow()` |

## Revert

`git revert` the branch's commits, or do not merge `feat/incoming-signal`. Nothing was
installed.
