# The whole test suite

`scripts/test-suite.sh` runs every automated check one step at a time (never two heavy ones side
by side), writes each step's result to disk the moment it is known, and can pick up where a
stopped run left off.

```bash
npm run build && (cd src-tauri && cargo build --release)
scripts/test-suite.sh                                  # about 25 minutes
scripts/test-suite.sh --lab ../clipsync-lab            # also against real clipsync daemons
scripts/test-suite.sh --resume                         # after a stop: skips what is done
scripts/test-suite.sh gui-linked live-tiles-dark       # only these steps
watch -n5 cat docs/experiments/results/$(date +%F)-suite/summary.md   # while it runs
```

`--lab` needs a clipsync checkout with the incoming feed (clipsync-lab PR #15, branch
`clipsync-incoming-status`); it is only read. To use that branch without touching a checkout:
`git -C ../clipsync-lab archive origin/clipsync-incoming-status | tar -x -C "$(mktemp -d /tmp/w11c-sandbox.XXXXXX)"`.

## Steps

| Step | What | clipsync |
|---|---|---|
| `lint` | `tsc --noEmit` and eslint | |
| `unit` | `npm run test:unit` (`scripts/unit/*.test.mjs`) | |
| `cargo` | `scripts/cargo-test-sandboxed.sh` (HOME in a throwaway folder) | these tests use their own fake sockets and paths, never the computer's clipsync |
| `gui-absent` | every scenario of [gui-tests.md](gui-tests.md) (`flows.py`) | not installed: no socket, no `clipsync` command |
| `gui-stopped` | the same | stopped, its socket file left behind |
| `gui-stopped-clean` | the same | stopped cleanly: no socket, the command installed |
| `gui-linked` | the same | a running fake clipsync, linked |
| `gui-unlinked` | the same | a running fake clipsync, not linked |
| `live-optional-linked`, `live-optional-unlinked` | [clipsync-live.md](clipsync-live.md) `--optional`: copies, pastes, Ctrl held, Settings | absent, stopped, stopped cleanly |
| `live-tiles-dark`, `live-tiles-light` | `--tiles`: every incoming-image case, then unlink and relink in Settings | a scripted clipsync feed |
| `live-real`, `live-big` (with `--lab`) | the default live check and `--slow` (a 5.9 MB image) | real clipsync daemons: relay, laptop, phone |

In the GUI steps a scenario that tests a clipsync state of its own (Send to devices, "no clipsync",
"clipsync quits") keeps it; every other scenario sees the step's state, so the whole app is
exercised with clipsync absent, stopped, linked and unlinked.

## Results

In `--results DIR` (default `docs/experiments/results/<date>-suite/`):

| File | Written |
|---|---|
| `results.jsonl` | one line per finished step: `step`, `ok`, `exit`, `counts`, `seconds` |
| `summary.md` | rewritten after each step: a table of every step, done or to do |
| `gui-<state>-results.jsonl`, `gui-<state>-summary.md` | one line per finished GUI scenario, with its checks |
| `live-*-results.jsonl`, `live-*-summary.md` | one line per check of a live step, one per finished case |
| `logs/<step>.log` | the step's output (not committed) |

`--resume` keeps these files and skips the steps in `results.jsonl`; inside the step that was
running, the GUI scenarios and live cases already written are skipped too. Failed steps count as
done (they are not run again on their own); run a step by name to repeat it.
