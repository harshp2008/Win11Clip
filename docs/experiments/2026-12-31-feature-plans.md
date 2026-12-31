# Plans for three backlog features: GIF picker, settings page, theming

Work queue item `win11clip-feature-plans`, attempt 1. Harsh asked on 24 Dec 2026 (21:01 IST)
for plans for Klipy GIF support, a settings page with things that actually do something, and
theming ("a css way to customise your own" theme, or follow GNOME, KDE or any Linux desktop),
and to put them in the backlog. Added on 25 Dec (04:57 IST): clipsync must be optional and
easy to link. **Plans only: no product code changed.**

| | |
|---|---|
| Date | 2026-12-31 |
| Time (IST) | 11:04 to 11:26 |
| Model | Claude Sonnet 5.6 (`claude-sonnet-5-6`), Claude Code 2.1.358 |
| Laptop | main laptop, hostname `harsh` |
| CPU | Intel Core Ultra 7 155H, 16 cores / 22 threads |
| RAM | 22 GiB; graphics Intel Arc (Meteor Lake) |
| OS | Ubuntu 24.04.5 LTS, kernel 7.0.0-56-generic, GNOME Shell 46.0, Wayland |
| Portal | xdg-desktop-portal 1.18.4, xdg-desktop-portal-gnome 46.2 |
| Tools | git 2.43.0, node 24.24.0, npm 11.21.3, rustc 1.98.1, Chrome 159.0.8154.112, gortex 0.64.12 |
| Repo | `harshp2008/Win11Clip`, worktree `../Win11Clip-wq-plans` (removed after the push) |
| Branch | `docs/feature-plans-2026-12`, from `cleanup/2026-12` at `d6f8fbb` (draft PR #20); base of [draft PR #28](https://github.com/harshp2008/Win11Clip/pull/28): `cleanup/2026-12` |
| Binary used | the installed `/usr/bin/win11clip-bin` (sha256 `669972a1bb2a…`, the send-ctrl build), a copy of it run inside the test sandbox |
| Load | about 5.2 with 14 `claude` processes at 11:11; 3.0 at 11:24; 44 GiB free on `/` |

## What was delivered

| Plan | Size |
|---|---|
| [../plans/gif-picker-klipy.md](../plans/gif-picker-klipy.md) | medium, 2 runs |
| [../plans/settings-page.md](../plans/settings-page.md) | large, 3 runs |
| [../plans/theming.md](../plans/theming.md) | large, 3 to 4 runs |

Plus: a backlog table and bugs B65 to B72 in [STATUS.md](STATUS.md), three rows in
[../README.md](../README.md), and two lines under "Known limits" in the top README.

## What was tried, with results

All of it ran away from the real session: a virtual X display, a headless browser, or the GUI
harness (nested GNOME Shell, private HOME and bus, no network).

**Pasting a GIF** into a page in Chrome ([gif-paste-test.sh](2026-12-31-feature-plans/gif-paste-test.sh)
on Xvfb, [gifpaste.py](2026-12-31-feature-plans/gifpaste.py) and
[both.py](2026-12-31-feature-plans/both.py) in nested GNOME 46). 5 forms on X11, 5 with
`wl-copy` and 5 with `xclip` on Wayland, 1 combined: 16 cases, the same answer wherever the
form was repeated:

| Form | Page received |
|---|---|
| `text/uri-list` | `cat.gif`, `image/gif`, 3816 bytes, `GIF89a` |
| `x-special/gnome-copied-files` | nothing |
| raw `image/gif` | nothing |
| first frame as `image/png` | `image.png`, 798 bytes |
| link as `text/plain` | the text |
| file and link together | the file only |

**Theme values** ([theme-probe.py](2026-12-31-feature-plans/theme-probe.py), one process per
theme under `xvfb-run` with a private HOME): the table is in the theming plan. Portal on this
laptop: version 2, `color-scheme` 1, `contrast` 0, no `accent-color`.

**Settings on the real app** ([settings_probe.py](2026-12-31-feature-plans/settings_probe.py);
copy it into `scripts/gui-test/` and run it with `run.sh`):

| Check | Result |
|---|---|
| Always on Top on: popup above other windows (1 start, 3 readings) | above, all 3 |
| Always on Top **off** (2 starts, 6 readings) | **above, all 6** |
| 12 items, select the history size, type `2`, `0`, `0` | saved 2, 20, 200; **2 items left after the first key** |
| UI Scale slider focused, Right arrow three times | slider moved, **saved value unchanged (1.0)** |

**Transparency** (a headless browser showing the built page with the backend stubbed): the
popup's background colour was `rgba(32,32,32,0.85)` (dark) and `rgba(243,243,243,0.85)`
(light) at slider values 0, 0.5 and 1.

**Light-mode colours:** `npm run build` output has no rule for `text-win11Light-text-tertiary`
or `-disabled`.

**Product tests: none run** (0 passed, 0 failed, 0 skipped), because no product code changed.
`npm ci` and `npm run build` in the worktree succeeded. All relative links in the changed
pages resolved; the 14 web links in the plans answered 200.

## Sources

Read on 2026-12-31:

- Klipy: [trending](https://docs.klipy.com/gifs-api/gifs-trending-api),
  [search](https://docs.klipy.com/gifs-api/gifs-search-api),
  [share](https://docs.klipy.com/gifs-api/gifs-share-trigger-api),
  [integration requirements](https://docs.klipy.com/integration-requirements),
  [attribution](https://docs.klipy.com/attribution),
  [API terms](https://klipy.com/support/api-terms) (last updated 23 June 2026),
  [developers](https://klipy.com/developers), and requests with a made-up key to see the
  error answer and the media cache headers. No account or real key was made.
- Portal: [Settings interface](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html),
  [pull request 815](https://github.com/flatpak/xdg-desktop-portal/pull/815), and the settings
  source of the [GNOME](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/src/settings.c),
  [KDE](https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/master/src/settings.cpp),
  [XApp](https://github.com/linuxmint/xdg-desktop-portal-xapp/blob/master/src/settings.c) and
  [COSMIC](https://github.com/pop-os/xdg-desktop-portal-cosmic) backends.
- [GNOME 47 release notes](https://release.gnome.org/47/).
- This repo's ARCHITECTURE, STATUS, earlier records, the removed GIF code (`1c13ee6`,
  `6cd4675`), the UX audit (PR #18), and the later branches up to `fix/small-bugs-ci`.

## Bugs found

None fixed (plans only). All are in [STATUS.md](STATUS.md) and are covered by the first build
step of the settings or theming plan.

| # | Bug | How known |
|---|---|---|
| B65 | transparency sliders only range over 85 to 100 % | seen (browser) |
| B66 | Always on Top off does nothing on GNOME Wayland | seen (app) |
| B67 | typing a history size deletes history | seen (app) |
| B68 | keyboard slider changes are not saved | seen (app) |
| B69 | two light-mode text colours are undefined | build output |
| B70 | Reset to defaults deletes kaomoji, trims history; dead setup-wizard event | code |
| B71 | an unreadable settings file is silently replaced | code |
| B72 | UI Polish only gates compact view | code |

Noted, not filed: the dark tray icon is hard to see on a dark top bar (icon file and code; not
seen live). Re-checked as still present on `fix/small-bugs-ci` and `feat/send-ctrl` by
searching their code: B65, B66, B67, B69, B70.

## Choices made

Each is a line in a plan, so undoing one means editing that line; nothing is built yet.

| Choice | Why | Undo |
|---|---|---|
| GIF: version 1 pastes the link; files only with Klipy's written yes | their terms forbid keeping copies | build the file path in step 2 |
| GIF: follow the stricter of Klipy's two caching texts | cannot tell which wins | cache thumbnails on disk |
| GIF: never send `customer_id`; no Recent tab | privacy | send a random id |
| GIF: key in its own 0600 file, not in the settings file | resets and shared files cannot lose or leak it | move it into `user_settings.json` |
| GIF: popup closes after a pick (emoji stays open) | one GIF per message is usual | pass the keep-open flag |
| Settings: remove UI Polish and Always on Top (also asked) | they do close to nothing | keep and repair |
| Settings: one opacity slider; tray icon colour/light/dark; window 640×560 with a side list | fewer, honest controls | keep two sliders, the switch, the old size |
| Settings: Undo for a shrunk limit takes two steps | Harsh's undo rule: the automatic removal is its own step | one step |
| Theming: variables only, no raw CSS (also asked) | stable and safe | inject the file as CSS |
| Theming: check the file once a second while visible | no new dependency | add the `notify` crate |
| Bug numbers start at B65 | B64 is the highest on any branch | renumber |
| Backlog is a table in STATUS.md | there is no separate backlog file | move it |
| Probe scripts are kept beside this record | the results can be repeated | delete the folder |

Harsh's mobile design rule (Material 3 Expressive, green accent) does not apply: Win11Clip is
a desktop app. The green is offered as an example theme.

## To undo this run

Close the PR, or `git revert` its commits; all of them touch only `docs/` and `README.md`.
Nothing was installed or changed on the laptop outside the worktree and throwaway sandboxes.

## NEEDS_HARSH

Nothing blocks. Before building:

1. GIF: send the letter to Klipy (in the plan) if you want GIFs pasted as files.
2. GIF: confirm users bring their own key; content filter default.
3. Settings: remove Always on Top and UI Polish; keep upgraders linked to clipsync; no
   clipsync installer; the spawn-at updater's default.
4. Theming: default colours; backgrounds too or accent only; variables only; green.

## Done / To do / Bugs

Done: reading, research, the three experiments, the settings inventory, three plans, backlog,
docs index, README, this record, draft PR #28.

To do (later runs): settings data-safety fixes first (B65, B67 to B71), then theming step 1,
then the GIF backend. Try the desktop rows of the theming table on KDE, COSMIC and Cinnamon;
try file pasting in Firefox, Telegram and on KDE.

Bugs: B65 to B72 open.
