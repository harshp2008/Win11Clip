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

## To do

- [ ] Part 6: today's state with clipsync absent and stopped
- [ ] Parts 1 to 3: placeholder tiles (order, no jumps, swap in place, failed state, restart)
- [ ] Part 7: Connect to clipsync (link, unlink, saved in Win11Clip's config)
- [ ] Parts 4 and 8: tests (one, three out of order, big, failure, timeout, two senders;
      absent, stopped, linked; link, unlink, relink), screenshots light and dark
- [ ] Docs, README, STATUS, PR

## Bugs

(none yet)

## Choices (each with its undo)

| # | Choice | Undo |
|---|---|---|
| C1 | Base is `fix/small-bugs-ci`, the real top of the stack | rebase onto `fix/big-images` (`git rebase --onto origin/fix/big-images origin/fix/small-bugs-ci`) |
| C2 | PR #23 (`feat/incoming-signal`) merged in, so the tiles build on its feed reader | `git revert -m 1 f327f13` |
