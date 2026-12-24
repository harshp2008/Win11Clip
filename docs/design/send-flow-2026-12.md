# Send to devices: two smoother options (proposal, not built)

Asked by Harsh on 24 Dec 2026 (ux-round2, item 5): "the Send flow feels clunky". The current
design keeps working unchanged; this page only proposes. Mockups: `docs/design/img/send-*.png`,
drawn over real screenshots of the ux-round2 build by `docs/design/mocks/send_flow.py`.

## What it is now

- Three ways to send an item to the other devices (while clipsync runs): "…" → **Send to
  devices**, **Ctrl+click** the row, or **Ctrl+Enter** on the selected row.
- clipsync's answer is shown as an extra line under the item ("Sending to devices…", then
  "clipsync: sent to 2 devices") for 2.5 s.

Why it feels clunky:

1. The mouse path is three steps (hover, "…", menu entry), and the menu covers other rows.
2. Ctrl+click is fast but invisible: nothing on screen says it exists except the menu's hint.
3. The status line makes the row taller for 2.5 s, so every row under it jumps down and back up;
   a second click aimed at the row below lands on the wrong item.
4. "clipsync: …" is clipsync's raw wording.

## How others do it

| App | Sending an item to another device |
|---|---|
| Windows 11 Win+V | With "Sync across your devices" set to manual, each item has its own sync button in the panel; with automatic sync, nothing to do. Other per-item actions are behind "See more (…)": pin, delete. ([Microsoft support](https://support.microsoft.com/help/4028529)) |
| Ditto (Windows) | Right-click an item → **Send** to another PC on the network; the receiver sees which PC sent it. ([Gigazine walkthrough](https://gigazine.net/gsc_news/en/20240414-ditto-clipboard-manager)) |
| Paste (macOS) | Everything syncs over iCloud on its own; one item can go out through the system share sheet (AirDrop, messages). ([Paste help](https://pasteapp.io/help/paste-on-mac)) |
| KDE Connect / Klipper | One "Send clipboard" action for the current clipboard, from the phone app or the applet, not per history item; Klipper can hand URLs to kdeconnect-handler by hand-made config. ([KDE bug 399350](https://bugs.kde.org/show_bug.cgi?id=399350)) |

What the smooth ones share: the action sits **on the item** (Win11's sync button) or is a mode
of the click (Ditto's menu is the clunky one, like ours now), and the feedback does **not**
change the list's layout.

## Option A: a send button in the row's controls column (recommended)

![Option A](img/send-a-button.png)

- The row's controls column (reserved on every row since ux-round2 fix 2, so this takes no new
  space) gets a **send** icon next to "…", shown on hover and on the selected row, like Win11's
  per-item sync button. One click sends.
- The icon itself is the progress: arrow → spinner → check (or a red "!"), for 1.5 s. The row's
  height never changes.
- The result in words goes to the panel's bottom toast (the one ux-round2 fix 1 added for the
  pickers): "Sent to Test phone and Test tablet" / "Not sent: no device is online".
- Ctrl+click, Ctrl+Enter and the menu entry stay as they are.

Cost: one more icon in the column (the column grows by about 28 px only on rows that have
clipsync; text ellipsizes earlier). Small: `HistoryItem` + the toast, no backend change.
Undo: drop the button.

## Option B: hold Ctrl to send (a mode, like Shift for terminals)

![Option B](img/send-b-ctrl-mode.png)

- The footer already says "Hold Shift to paste in terminal". With clipsync running it would
  also say "Ctrl: send to devices". While Ctrl is held, the footer becomes an accent bar
  "Click an item to send it to your devices", the hovered row gets an accent outline and a send
  cursor, and a click sends instead of pasting.
- The same toast as in A for the result; the row does not change height.
- Nothing is added to rows at all. It makes the existing Ctrl+click visible instead of hidden.

Cost: keyboard-and-mouse together, less obvious for a mouse-only user than A. Small: a
`ctrlHeld` state next to the existing Shift handling, the footer and the toast.

## Both options also

- Move the status out of the row into the toast (fixes the jump of point 3 on its own; could
  ship first, alone).
- Say devices by name, not "clipsync: …", once clipsync reports which devices confirmed (see
  `ui-ideas-2026-12.md` idea 2).

Not built, as asked. Harsh picks A, B, both, or neither.
