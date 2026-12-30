# Small bugs and CI (Win11Clip B22, B24 to B27)

Work queue item `win11clip-small-bugs`, attempt 1.

| | |
|---|---|
| Date | 2026-12-31 |
| Time (IST) | 01:49 to 02:35 |
| Model | Claude Sonnet 5.6 (`claude-sonnet-5-6`) |
| Laptop | main laptop, hostname `harsh` |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB; 9.9 GiB available at the start, 10 GiB of swap in use |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0 |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-small` |
| Branch | `fix/small-bugs-ci`, made from `fix/big-images` at `da4da24` (PR #26), stacked on it |
| Pull request | #27 (draft), base `fix/big-images` |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3, gh 2.45.0 |
| Load at start | 1.96 (1 min), 13 `claude` processes |

Nothing was installed and nothing of the installed app was touched: its history, the running
app, the real clipboard and the GNOME extensions in use. Tests ran with a throwaway HOME, on a
private `Xvfb`, or in the nested headless GNOME Shell of `scripts/gui-test/`. Nothing here is a
timing or memory measurement.

## Done

- [x] B24, B25: confirmed already fixed on the base branch; a regression check for each
- [x] B26: `scripts/deploy-extension.sh` writes the copy GNOME Shell loads
- [x] B27: the Adaptive Dock test is hermetic
- [x] B22: "Keep formatting when pasting", on by default, proven headless
- [x] CI: a Test job; pull requests are checked whatever their base
- [x] B64, found here: squashed switches in Settings
- [x] README, ARCHITECTURE, GUI test page, release notes, STATUS

## To do

- [ ] Harsh: the live check of B22 below
- [ ] CI could also run the other `scripts/test-*.sh` and the GUI harness (not asked for here)

## The bugs

| Bug | State | What |
|---|---|---|
| B22 | fixed; live check open | Rich text pasted as plain text |
| B24 | already fixed (`ef49934`, PR #19) | Target window never saved on the Super+V path |
| B25 | already fixed (with B24, PR #19) | Emoji, symbol and kaomoji could not paste into terminals |
| B26 | fixed `86066be` | The deploy script copied to `/usr/share`; GNOME loads the copy under `~/.local/share` |
| B27 | fixed `ccdc7e0` | `test_is_adaptive_dock_installed` passed only with Adaptive Dock installed |
| B64 | fixed `2c9f264` (found here) | Settings switches next to a long description were squashed, the knob outside the track |

### B24 and B25

The item listed both as open. They were fixed on 24 Dec on a lower branch of the same stack, so
no code changed. What was missing was a test that would notice them coming back:

- B24: GNOME hands the focus back by itself, so no scenario failed without the saved window.
  `open_and_escape` now asks the app's log for the save (`7279087`). Not tried against a build
  with B24 put back.
- B25: only the emoji picker had a scenario (`emoji_terminal`). `ipc_args.rs` now fails if any
  of the four paste calls leaves out `shiftHeld` (`5b6bda7`).

### B26

On this laptop there is no copy under `/usr/share` at all, only the one under `~/.local/share`,
so the old `sudo cp` failed, the script had no `set -e`, and it still printed "Extension
deployed". The new test failed 7 of 16 checks against the old script and passes 16 of 16.

### B22

The cause was known (5 Dec record): the clipboard handle was dropped after each write, arboard
handed the data to the clipboard manager, and GNOME's keeps the text only. Option A, one handle
for the app's life, was already in `main.rs` since `89835a9` (30 Dec, for B31), so B22 was
probably cured by it without anyone checking. This run checked, and added the setting.

| Check | Without the handle | With it |
|---|---|---|
| `rich_text_x11` (private Xvfb, `xclip -t text/html`) | nothing | the HTML and the plain text |
| GUI `rich_paste` (nested GNOME Shell, GTK4 target reads `text/html`) | **fails**: plain text only | passes |

The build without the handle was a temporary edit of `main.rs`, undone before any commit.

A harness bug of this run's own, found and fixed before commit: the target's `.html` file
outlived its scenario, so `rich_paste_plain` failed on the file `rich_paste` had left.

### B64 and the live switch

A screenshot of the Settings window in the nested shell (taken to find the new switch) showed the
"Show clipsync activity" and "Keep the picker open" switches squashed: `Switch` could shrink in
its flex row. `shrink-0` fixes it, checked by a second screenshot; there is no automated check of
the Settings window's layout.

The GUI scenario `formatting_switch` clicks the new switch in that window and pastes without a
restart: the setting is saved off and no HTML is offered.

## Found on the way in CI

The first CI run failed in the new Test job: the other jobs use Node 20, and the frontend unit
tests import `.ts` files, which needs Node 22.18 or newer. The Test job uses Node 24 (`a266b7b`).
Lint, build and audit passed on the whole stack at the first try, although no stacked pull request
had run them before.

## Choices, and how to undo each

| Choice | Why | Undo |
|---|---|---|
| The setting decides whether HTML goes on the clipboard; the handle is held either way | Pastes and restores on a server with no clipboard manager depend on the handle (B31, B44), so switching it off would bring those back. With the setting off the target gets plain text, as before | Read the setting where `main.rs` creates `_clipboard_keeper` and keep the handle only when it is on |
| Setting name "Keep formatting when pasting", key `keep_formatting_on_paste`, default on | Says what the user sees, not how it works | Revert `9312bfc` |
| A failure to create the handle is now printed | It was silent | Revert the `map_err` line in `main.rs` |
| B26: write the user copy if there is one, else the system copy, else install a user copy; `set -e` | The order GNOME Shell loads them in | Revert `86066be` |
| B27: one `gnome-extensions list` call instead of `list --enabled` and then `list` | The second holds everything the first does | Revert `ccdc7e0` |
| CI: a separate Test job, not more steps in Lint | Runs beside the lint and has its own cargo cache; skipped for documentation-only changes | Delete the job |
| CI: pull requests run whatever their base | With the `master`/`main` filter no stacked pull request was ever checked | Put `branches: [master, main]` back under `pull_request` |
| CI: `CARGO_PROFILE_DEV_DEBUG=0`, `CARGO_INCREMENTAL=0` in the Test job | Quicker build, smaller cache | Remove the `env` block |
| CI: Node 24 in the Test job only; the others stay on 20 | The unit tests need 22.18 or newer; changing the build was not asked for | Set `node-version` back (the unit tests then fail) |
| B64: `shrink-0` on the `Switch` component | Fixes every switch at once, also in the Setup Wizard | Revert `2c9f264` |
| CI: of the shell tests only the new deploy test runs | The item asked for cargo and JavaScript tests | Add more steps |

## Tests

| Suite | Base (`da4da24`, from the big-images record) | This branch |
|---|---|---|
| `scripts/cargo-test-sandboxed.sh` | 254 passed, 1 failed (B27), 1 ignored | **261 passed, 0 failed, 1 ignored** (live clipsync) |
| `npm run test:unit` | | 34 passed |
| `scripts/test-deploy-extension.sh` | did not exist | 16 passed |
| `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `npm run lint` | | clean |
| `scripts/gui-test/run.sh flows.py` | 44 passed of 44 | **47 passed of 47** (416 s; load 2.0 to 2.2, 13 `claude` processes) |
| CI on PR #27 at `f1eb69a` | never ran on stacked PRs | 5 of 5 jobs pass; Test 2 min 48 s with a cold cargo cache, 1 min 37 s with a warm one |

## Live check for Harsh (B22)

After installing a build with this branch (`scripts/install-test-build.sh`):

1. In a browser, select a paragraph with bold words and a link, and copy it.
2. Copy something else, then press Super+V and click the first item's text.
3. Paste into LibreOffice Writer, Gmail or Google Docs: the bold and the link should be there.
4. Settings, turn "Keep formatting when pasting" off, repeat: plain text only.

## Reverting

Do not merge PR #27, or after a merge `git revert -m 1 <merge commit>`. No data format changed:
an older build ignores the new settings key.

## NEEDS_HARSH

- The B22 live check above. Nothing else waits on a decision.

## Tracker entry

Appended to `~/Documents/project-tracker.md` on the main laptop.
