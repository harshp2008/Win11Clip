# Documentation

| Page | What it is for |
|---|---|
| [../README.md](../README.md) | install, shortcuts, troubleshooting, development |
| [ARCHITECTURE.md](ARCHITECTURE.md) | how the code is laid out, how Super+V and a paste work, where to change what |
| [clipsync.md](clipsync.md) | Win11Clip with clipsync (optional): linking in Settings, what shows (incoming-image tiles, devices, Send), how matching works, limits |
| [install-test-build.md](install-test-build.md) | try a build in place of the installed package, with a one-line revert |
| [release-notes/](release-notes/index.md) | what changed in each release, and what is not released yet |
| [design/ui-ideas-2026-12.md](design/ui-ideas-2026-12.md) | UI ideas with mock screenshots; what was built and what is proposed |
| [design/send-flow-2026-12.md](design/send-flow-2026-12.md) | the two proposed Send-to-devices flows with mockups, and option B (hold Ctrl to send) as built |
| [design/layout-spec-2026-12.md](design/layout-spec-2026-12.md) | the Windows 11 Win+V panel's size and the target popup size and image rows for round 3, with SVG sketches (built in round 3) |
| [testing/suite.md](testing/suite.md) | the whole test suite in one command, in every clipsync state, with results on disk as it goes and resume |
| [testing/gui-tests.md](testing/gui-tests.md) | paste-flow and layout tests in a headless nested GNOME Shell |
| [testing/real-session.md](testing/real-session.md) | a separate test instance on the real GNOME session, kept away from the installed app |
| [testing/clipsync-live.md](testing/clipsync-live.md) | clipsync integration against a throwaway clipsync group, a scripted feed (incoming tiles) or no clipsync |
| [experiments/STATUS.md](experiments/STATUS.md) | running status: done, to do, bugs (Win11Clip Bnn) |
| [experiments/](experiments/) | dated records of investigations and work runs |

Pictures live in `img/` (README and clipsync; `img/ux-round2/` and `img/round3/`: before and after of those rounds' fixes; `img/send-ctrl/`: hold Ctrl to send; `img/incoming-tiles/`: images on their way and the clipsync link, light and dark) and `design/img/` (UI ideas, Send flow, layout sketches; the SVGs are made by `design/mocks/layout_sketches.py`).
