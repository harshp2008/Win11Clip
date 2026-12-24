# Emoji still closes on the real desktop, Send button out of the row, B29 setting removed

Work queue item `win11clip-remove-bg-typing`, attempt 1. Follows
[2026-12-24-emoji-clipsync.md](2026-12-24-emoji-clipsync.md) after Harsh tried its build on his
own session (24 Dec 17:16 to 17:22 IST).

| | |
|---|---|
| Date | 2026-12-24 |
| Time (IST) | 17:42 to (running) |
| Model | Claude Opus 5.5 (`claude-opus-5-5`) |
| Laptop | main laptop, hostname `harsh` |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads (`lscpu`) |
| RAM | 22 GiB (MemTotal 24008104 kB) |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0, Wayland |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-emoji` |
| Branch | `feat/emoji-clipsync` (draft PR #19, never merged), base `b351048` |
| Tools | rustc and cargo 1.98.1, node 24.24.0, npm 11.21.3 |
| Load at start | load average 16.5 (other runs busy), 19 `claude` processes |

## What Harsh reported

1. "remove the option as it does nothing" (the "Close on Background Typing" setting, B29).
2. "this send buttton takes space and i don't like that" (the paper-plane button squeezes the
   item text on hover).
3. "clicking on emoji still closes the window".

## Part 1: emoji still closes (diagnosis, before any build)

Read only: his running Win11Clip (pid 1529071, `/usr/bin/win11clip-bin`, sha256 `a6124c8a…`,
the same file as this worktree's release build, started 17:18:01), the journal, the
window-calls extension, his settings file. Nothing of his was changed or restarted.

| Check | Found |
|---|---|
| Session | Wayland (`XDG_SESSION_TYPE=wayland` in the process environment) |
| App output | stdout and stderr are `/dev/null` (started with `setsid -f`), so its `[KeepOpen]` lines are lost |
| Journal | every paste (`clipsync ignore-next armed`) is followed 2 to 3 s later by a new show (`[ClipboardBridge] ... Elevating and pinning` four times): the popup closed and was opened again |
| Settings | no `keep_open_after_picker_paste` key; serde default is `true` (tested); `close_on_typing_when_unfocused` is read nowhere (grep), so it is not involved |
| `window-calls` `List` on his desktop (read-only call) | 4 windows; one of them, pid 9100 (`/home/harsh/.local/bin/evdi_helper`, UScreen's virtual display, running since 10:07), has **`"wm_class": null, "title": null`** (an override-redirect X window) |
| Win11Clip's parser (`focus_manager.rs`, `WcWindow`) | `wm_class: String` and `title: String` with `#[serde(default)]`: serde fills a *missing* field, not a `null` one, so the whole list fails to parse |

**Root cause.** On his desktop every window-calls `List` call fails to parse, because UScreen's
`evdi_helper` window reports `null` for its class and title and Win11Clip expects strings. With
no window list, the keep-open paste cannot find the popup or the saved target, returns "not
possible", and falls back to the ordinary paste, which hides the popup.

Why the nested shell passed: it has no window without a class. The same failure also breaks,
while UScreen runs: saving the target window (B24's fix), the B30 click-away check, `MakeAbove`
through window-calls and the focus steal on show. Ordinary pastes still work because hiding the
popup returns focus to the window underneath anyway.

## Running status

### Done

- [x] Part 1 diagnosis (above)

### To do

- [ ] Part 1 fix, unit test, nested-shell scenario with a class-less window
- [ ] Part 2 Send button out of the row, overflow menu, Ctrl+click, keyboard
- [ ] Part 3 remove "Close on Background Typing"
- [ ] Part 4 `SingleMainWindow=true` in the repo's desktop files
- [ ] Part 5 install script through the gateway
- [ ] Part 6 full checks; part 7 release build; part 8 docs, PR

### Bugs

| # | State | Bug |
|---|---|---|
| Win11Clip B32 | found | window-calls `List` with a `null` class or title (UScreen's `evdi_helper`) fails to parse: keep-open falls back to paste-and-close |
