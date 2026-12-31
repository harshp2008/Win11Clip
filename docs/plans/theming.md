# Plan: your own theme, or your desktop's

Status: **plan only, nothing built.** Written 2026-12-31. Size: **large, 3 to 4 runs.**

## The problem

Your desktop is `Yaru-sage-dark`, a soft green. Win11Clip is Windows blue on Windows grey, on
every desktop, and there is no way to change it. The only choices today are light, dark or
"system", and two transparency sliders.

Two things to add:

1. **A theme file of your own**: a few lines of CSS in a file; save it and the popup changes.
2. **"Follow my desktop"**: light or dark and the accent colour come from GNOME, KDE or
   whatever you run, and change when you change them there.

## What you see

In Settings, under Appearance:

```
  Mode        ( System )  Light   Dark
  Colours     [ Follow my desktop              v ]
                Built-in (Windows 11)
                Follow my desktop
                ---
                emerald.css
                my-theme.css            ! 2 lines ignored
  [ New theme file ]  [ Open themes folder ]

  Following: GTK theme "Yaru-sage-dark", accent #657b69
```

A theme file, `~/.config/win11clip/themes/my-theme.css`:

```css
:root {                      /* both modes, unless overridden below */
  --w11c-accent: #047857;
  --w11c-radius: 10px;
}
:root.dark {
  --w11c-accent: #34d399;
  --w11c-bg: #1b1f1c;
  --w11c-text: #eef5f0;
}
```

That is a complete theme. Anything not written is derived: surfaces and borders from the
background and text colours, the text on the accent (black or white) from the accent.

## What can be themed

| Variable | Used for |
|---|---|
| `--w11c-accent` | selected tab, buttons, focus ring, links |
| `--w11c-accent-text` | text on the accent |
| `--w11c-bg` | the popup (under the opacity setting) |
| `--w11c-surface`, `--w11c-surface-hover`, `--w11c-surface-raised` | cards, hovered card, chips and inputs |
| `--w11c-text`, `--w11c-text-secondary`, `--w11c-text-tertiary` | the three text levels |
| `--w11c-border` | lines and card edges |
| `--w11c-danger`, `--w11c-warning`, `--w11c-success` | delete, warnings, done |
| `--w11c-radius`, `--w11c-radius-large` | corners |
| `--w11c-font` | font family |

Not themeable: layout, sizes, icons, the tray icon. Opacity stays a setting.

## The file format: variables only

Only `:root { }` and `:root.dark { }` blocks holding `--w11c-*` lines are read. Values are
checked (colours as `#hex`, `rgb()`, `hsl()`; corners 0 to 24 px; font names). Everything
else, including `url()` and `@import`, is ignored.

Why not any CSS: selectors would depend on internal class names that change with every
refactor, a theme from the internet could load remote pictures (which tells someone when you
open your clipboard), and it could hide the close button. Variables cannot.

**Nothing from the file is injected into the page.** The app reads it, keeps the valid values
and sets those as variables on the page.

## When a theme is broken

| Problem | What happens |
|---|---|
| one bad value (`--w11c-bg: blu`) | that variable stays built-in; Settings shows "line 7: not a colour" |
| not CSS at all, over 64 KB, unreadable | built-in colours; the reason shows in Settings |
| chosen file deleted | built-in colours; the choice is remembered in case it comes back |
| text unreadable on its background (contrast under 3:1) | applied, with a warning in Settings |

The settings window never uses theme files, so a bad theme cannot hide the way back.

**Saving the file updates the popup.** While a window is visible the app checks the file's
time once a second, and again on every open (no new dependency).

## What each desktop actually tells an app

The common door is the settings portal (`org.freedesktop.portal.Settings`,
namespace `org.freedesktop.appearance`):
[`color-scheme` (0 none, 1 dark, 2 light), `accent-color` (three numbers 0 to 1), `contrast`](https://flatpak.github.io/xdg-desktop-portal/docs/doc-org.freedesktop.portal.Settings.html),
with a `SettingChanged` signal. What each backend serves (read from its source):

| Desktop | Light or dark | Accent | Other colours | Source |
|---|---|---|---|---|
| GNOME 47 and newer | portal | portal (9 named colours) | none | [xdg-desktop-portal-gnome](https://gitlab.gnome.org/GNOME/xdg-desktop-portal-gnome/-/blob/main/src/settings.c), [GNOME 47](https://release.gnome.org/47/) |
| GNOME 46 and older (Ubuntu 24.04) | portal | **none from the portal**; the GTK theme (Yaru variants) | the GTK theme | checked on this laptop |
| KDE Plasma | portal | portal | the whole palette, as `org.kde.kdeglobals.*` through the same portal | [xdg-desktop-portal-kde](https://invent.kde.org/plasma/xdg-desktop-portal-kde/-/blob/master/src/settings.cpp) |
| Cinnamon, MATE, Xfce | portal | portal (from the GTK theme) | the GTK theme | [xdg-desktop-portal-xapp](https://github.com/linuxmint/xdg-desktop-portal-xapp/blob/master/src/settings.c) |
| COSMIC | portal (we also read its file) | portal | none | [xdg-desktop-portal-cosmic](https://github.com/pop-os/xdg-desktop-portal-cosmic) |
| Sway, Hyprland, i3, bare X11 | portal if one runs, else GTK settings | usually only the GTK theme | the GTK theme | not tested |

Only GNOME 46 could be checked here. Every other row is from documentation or source code and
must be tried on that desktop before we claim it.

**GTK as the second door** (tried with Win11Clip's own toolkit, GTK 3 and WebKitGTK 4.1):

| GTK theme | `theme_selected_bg_color` |
|---|---|
| Adwaita / Adwaita-dark | `#3584e4` / `#15539e` |
| Yaru / Yaru-red / Yaru-sage-dark | `#e95420` / `#da3450` / `#657b69` |
| HighContrast | `#1b6acb` |

- `accent_color` was not defined in any of these.
- A theme that cannot be found silently reads as Adwaita.
- CSS `AccentColor` and `Highlight` in WebKitGTK are fixed blues for every theme, so the page
  cannot do this alone; the Rust side has to read GTK.
- Colours you set only for GTK 4 apps (`~/.config/gtk-4.0`) are invisible to a GTK 3 app like
  Win11Clip. A theme file covers that case.

**Order for the accent:** theme file, then portal `accent-color`, then GTK `accent_color`, then
GTK `theme_selected_bg_color`, then built-in `#0078d4`. Watch both: the portal's signal and
GTK's `notify::gtk-theme-name`.

An accent can be too dark to read as text (sage `#657b69` on `#202020` is about 3.6:1), so the
app derives a lighter or darker shade for text and links until it reaches 4.5:1.

## Design, fitted to the code

**The colours today** (counted on `cleanup/2026-12`, 25 files): 293 uses of the app's own
`win11` / `win11Light` classes, 137 of Tailwind's stock colours (`gray-400`, `blue-500`, ...),
81 of `white` or `black`, 39 colour values typed by hand. Only the first group follows a
change in `tailwind.config.js`.

**Step 1, variables** (no visible change):

- `tailwind.config.js`: both palettes point at the same variables
  (`win11.bg-primary` and `win11Light.bg-primary` become `var(--w11c-bg)`); `index.css` gives
  the variables their dark and light values under `:root.dark` and `:root`. The `dark` class is
  already set on the page, so the `isDark ? ... : ...` choices can stay and be tidied later.
- Replace the stock, white/black and hand-typed colours; `utils/themeUtils.ts` uses
  `color-mix` instead of fixed `rgb()`; `.glass-effect` builds on `--w11c-bg`.
- This is also where the transparency bug goes (the solid background class under the
  gradient; see the [settings plan](settings-page.md)).
- Add the two missing light colours: `text-tertiary` and `text-disabled` are used in light
  mode but not defined, so they produce no CSS at all.
- Proof of "no change": screenshots of every tab, light and dark, before and after.

**Step 2, theme files:** `src-tauri/src/theme_files.rs` (find, read, check, return
`{light: {..}, dark: {..}, warnings: [..]}`); commands `list_themes`, `get_theme`,
`new_theme_file`; `hooks/useTheme.ts` sets the variables; settings `theme_source`
(`"builtin"`, `"desktop"`, `"file:<name>"`). `theme_mode` keeps its meaning.

**Step 3, follow the desktop:** `theme_manager.rs` reads `accent-color` and `contrast` too
(and moves from the deprecated `Read` to `ReadOne`, falling back for old portals); a small GTK
reader on the main thread; one event, `system-theme-changed`, carries scheme and accent.

**Step 4, desktop extras:** KDE background and text colours from `kdeglobals` through the
portal (Plasma writes several times per change: wait 300 ms); GTK `theme_bg_color` and
`theme_fg_color` elsewhere.

**Examples**, shipped in the repo's `themes/` folder and offered by "New theme file":
`default.css` (every variable, commented: the template), `emerald.css` (UScreen Pro's green,
`#047857` light, `#34d399` dark), `high-contrast.css`.

## Edge cases

- Portal missing or slow: GTK, then built-in; never wait for it to show the popup.
- `accent-color` out of range means "no accent", as the specification says.
- High contrast (`contrast = 1`): borders and secondary text get stronger.
- Theme file saved while half written by an editor: keep the last good values until the next
  check.
- A theme file that is a link to somewhere else: follow it, same size limit.
- Desktop switches light to dark while the popup is open.
- NVIDIA / AppImage without transparency: `--w11c-bg` solid.

## Test plan

- Rust: the reader against good, half-bad, huge and hostile files (`url()`, `@import`,
  unclosed blocks); desktop values from a fake portal on a private bus (accent in and out of
  range, change signal); the fallback chain.
- Screenshot comparison for step 1 (stubbed backend, both modes, every tab).
- GUI harness (nested GNOME): change `gtk-theme` and `color-scheme`, read the popup's colour
  from a screenshot; save a theme file and see it apply.
- By hand: a real KDE Plasma session (a virtual machine) before the KDE row is claimed.

## Build order

Variables, then theme files, then follow-desktop, then KDE and GTK extras. Each step is useful
alone, and each needs the one before it: without step 1 a theme would colour only half of the
window.

## Open questions for Harsh

1. **Which colours should a new install start with?** Example: on your laptop "Follow my
   desktop" gives sage green, "Built-in" gives blue. **Recommended: Built-in** stays the
   default (nothing changes on update); "Follow my desktop" is one click.
2. **Should "Follow my desktop" copy backgrounds too, or only light/dark and accent?** On a
   Nord theme, "only accent" gives a blue-grey accent on Windows grey. **Recommended: accent
   first (step 3); backgrounds as an extra switch in step 4.**
3. **Variables only, or any CSS?** With variables you cannot, say, hide the tab bar or change
   spacing. **Recommended: variables only**; add more variables when you miss one.
4. **Should your UScreen green be Win11Clip's own accent in place of blue?** Your green rule is
   for mobile apps, and this is a desktop app that copies Windows 11. **Recommended: no; ship
   it as `emerald.css`.**
