# Plan: a GIF picker, using Klipy

Status: **plan only, nothing built.** Written 2026-12-31. Size: **medium, 2 runs** (a third if
Klipy approves pasting GIFs as files).

## The problem

You are in a Discord chat and want to answer with a thumbs-up GIF. Win11Clip has emojis,
symbols and kaomoji, but no GIFs: you open a browser, search a GIF site, right-click, copy,
go back and paste. The old GIF tab used Tenor, whose API ended; it was removed
(`git show 1c13ee6` for the page, `6cd4675` for the backend).

One provider only, **Klipy**, in one new tab. No second GIPHY tab. The code keeps a small
provider interface so another service could replace Klipy later without touching the page.

## What you see

A fifth tab, shown only after GIFs are switched on in Settings. 360 px wide, like the others.

```
 first use                     normal                         problems
+-------------------------+   +-------------------------+   +-------------------------+
| [clip][sym][emo][kao]GIF|   | [clip][sym][emo][kao]GIF|   | You are offline.        |
|                         |   | [ Search KLIPY        ] |   | GIFs need the internet. |
| GIFs need your own free |   | +---------+ +---------+ |   |          [Try again]    |
| Klipy key.              |   | |  thumbs | |  happy  | |   +-------------------------+
|                         |   | |   up    | |  dance  | |   | Klipy did not accept    |
| [How to get a key]      |   | +---------+ |         | |   | your key.               |
| [ paste key here      ] |   | +---------+ +---------+ |   |        [Open Settings]  |
|                  [Save] |   | |   wow   | |   no    | |   +-------------------------+
+-------------------------+   | +---------+ +---------+ |   | Klipy's hourly limit is |
                              |      Powered by KLIPY   |   | reached (test keys: 100)|
                              +-------------------------+   | Try again later.        |
                                                            +-------------------------+
```

- Opening the tab shows **trending** GIFs. Typing searches (half a second after you stop).
- Click or Enter pastes the GIF's link and closes the popup. Shift does the same with
  Ctrl+Shift+V, for terminals.
- Arrow keys move in the grid, as in the kaomoji tab. Scrolling to the end loads the next page.

## What pasting actually does (tested)

One 3.8 KB animated GIF was put on the clipboard in different forms and pasted into a web page
in Chrome 159, which is what Discord, Slack and WhatsApp Web run on. Same result on a virtual
X11 display and in a nested GNOME Shell 46 on Wayland, with both `wl-copy` and `xclip`:

| On the clipboard | The page received |
|---|---|
| a file (`text/uri-list`) | the whole GIF as a file, still animated |
| a file as `x-special/gnome-copied-files` only | nothing |
| the bytes as `image/gif` | **nothing** |
| the first frame as `image/png` | a still picture |
| the link as text | the link, as text |
| file and link together | the file (the link is there for plain text fields) |

So there are only two real choices: **the link** or **a file**. Not tested: Firefox, Telegram
Desktop, LibreOffice, KDE, and what each chat app then does with a file or link.

| | Link | File |
|---|---|---|
| Looks in the chat | Discord, Slack and Telegram normally show the link as a playing GIF; some apps show only the link | a real attachment everywhere that takes files |
| Klipy's rules | clearly allowed | needs a copy on disk, and Klipy says "do not store ... or retain copies of KLIPY media" without written approval |
| Code | small: `paste_text` as today | download, a clipboard owner offering two types, cleanup |

**Version 1 pastes the link.** File pasting is built only after Klipy says yes in writing
(question 1 below).

## What Klipy requires (read 2026-12-31)

From [the integration requirements](https://docs.klipy.com/integration-requirements),
[attribution](https://docs.klipy.com/attribution) and the
[API terms](https://klipy.com/support/api-terms) (dated 23 June 2026):

| Rule | How this design meets it |
|---|---|
| Calls and media go straight from the user's machine, no proxy | the app calls `api.klipy.com`; pictures load from `static*.klipy.com` |
| Do not store, mirror or keep copies of media | no media cache of our own, nothing written to disk, GIF picks never enter the history |
| Keep the URLs exactly as returned | used unchanged, for preview and paste |
| Do not reorder, filter, remove or add results | the grid shows the response order; filtering only through the `content_filter` parameter and Klipy's partner panel |
| Do not mix with another source | its own tab |
| Search box says "Search KLIPY" (required) | the placeholder |
| Visible Klipy brand | their "Powered by KLIPY" mark in the footer ([logo files](https://drive.google.com/drive/u/3/folders/1ix5_5221kgbJHPqhCxwPsqHlHexhQP2w)) |
| Say the app is independent | one line in Settings and in the docs |

One conflict: the API terms allow caching search-result thumbnails inside a user's copy of an
app; the integration requirements say not to keep copies. We follow the stricter one. The
webview's ordinary HTTP cache will still follow the media server's own header
(`cache-control: public, max-age=86400`); the letter in question 1 asks about that too.

## The API, as far as we need it

Base `https://api.klipy.com/api/v1/{app_key}/`. Docs:
[trending](https://docs.klipy.com/gifs-api/gifs-trending-api),
[search](https://docs.klipy.com/gifs-api/gifs-search-api),
[share](https://docs.klipy.com/gifs-api/gifs-share-trigger-api).

| Call | Parameters we send |
|---|---|
| `GET gifs/trending` | `page`, `per_page=24` (8 to 50), `locale`, `content_filter` |
| `GET gifs/search` | the same plus `q` |
| `POST gifs/share/{slug}` after a paste | `q` (empty for trending) |

- A result has `id`, `slug`, `title`, `tags` and `file.{hd,md,sm,xs}.{gif,webp,jpg,mp4,webm}`
  with `url`, `width`, `height`, `size`; the page has `has_next`.
- Grid previews use `sm.webp` (about 180 KB on average; `hd.gif` averages 3.9 MB). The pasted
  link is `md.gif.url`.
- A wrong key answers **404** with
  `{"result":false,"errors":{"message":["The provided API key is invalid."]}}` (tried with a
  made-up key). Read the body; do not treat 404 as "no results".
- Test keys: 100 calls an hour. Production keys: no limit, requested in the
  [partner panel](https://partner.klipy.com/) (they may ask for a screen recording).
- `customer_id` is optional on all three calls. **We never send it**, so there is no "Recent"
  tab (that call needs it).
- Ads can appear only for keys with ads switched on, and Klipy says they are delivered to
  mobile devices only. If an item with `type: "ad"` still arrives, show it in a sandboxed
  `iframe` (no same origin, no access to the app); never drop it.

## What leaves your machine

Only while the GIF tab is in use:

- to `api.klipy.com`: your key, what you type in the GIF search box, your language and country
  (`locale`), the filter level, and after a paste which GIF you chose and the search word;
- to `static*.klipy.com`: requests for the pictures shown;
- as with any web request, your IP address.

Never: your clipboard or history, any id of you or the computer. With GIFs off (the default),
nothing is sent.

## Design, fitted to the code

**Backend** (new folder `src-tauri/src/gif/`):

```rust
pub trait GifProvider {
    fn info(&self) -> ProviderInfo;   // name, placeholder, attribution, key help link, media hosts
    fn trending(&self, page: u32) -> Result<GifPage, GifError>;
    fn search(&self, query: &str, page: u32) -> Result<GifPage, GifError>;
    fn shared(&self, slug: &str, query: &str) -> Result<(), GifError>;
}
pub struct GifItem { id, slug, title, preview: Media, send: Media }
pub enum GifError { NoKey, BadKey, RateLimited, Offline, Server(u16), BadResponse }
```

- `gif/klipy.rs` implements it; `ProviderInfo` gives the page every provider-specific text, so
  a new provider is one file.
- HTTP: a small blocking client such as `ureq` in `spawn_blocking` (`reqwest` and its 43
  crates were removed by the cleanup; do not bring them back).
- **The key is in the URL path**, so errors must never carry the URL into logs.
- The key lives in its own file `~/.config/win11clip/gif_key`, mode 0600, so "Reset to
  defaults" and sharing a settings file cannot lose or leak it. The page only learns whether
  a key is set.
- `app/commands.rs`: `gif_info`, `gif_trending`, `gif_search`, `gif_paste`, `gif_set_key`;
  names in `generate_handler!`.
- `gif_paste` goes through the pickers' path (`paste_text` logic, so clipsync is told and the
  history is not touched), with "close the popup" on.

**Frontend:** `components/pickers/GifPicker.tsx` (on `PickerLayout` and `SearchBar`),
`hooks/useGifPicker.ts`, `types/gif.ts`; `'gif'` added to `ActiveTab`, `TabBar.tsx`,
`ClipboardApp.tsx`. The removed `GifPicker.tsx` is a usable start for grid and keyboard code,
not for the Tenor service.

**Settings** (`user_settings.rs`): `gif_enabled` (false), `gif_content_filter` (`"medium"`).

**Security:** `tauri.conf.json` has `"csp": null`. Showing remote pictures is the moment to set
a policy: `img-src 'self' data: https://static.klipy.com https://static1.klipy.com
https://static2.klipy.com` (plus `w11cimg:` once the big-images branch is in), no remote
scripts, no remote `connect-src`. Test that the three windows still work.

**Shortcut:** none by default. A `--gif` flag in `main.rs` lets users bind one.

## Edge cases

- No key, wrong key, limit reached (also any HTTP 429), offline, slow (5 s timeout), server
  error, unreadable JSON: each has its own short message; the other tabs keep working.
- A slow answer to an old search must not replace a newer one (number the requests).
- Searching burns the 100-an-hour test limit: 500 ms pause, at least 2 characters, one request
  at a time.
- A preview that fails to load shows its title in a grey box; the order does not change.
- Results are held in memory only while the popup is open (the API sends `no-store`).
- The clipboard watcher must not add the pasted link to the history (mark it as pasted, as
  emoji picks are).

## Test plan

- Rust, against a tiny local HTTP server with saved sample responses: parsing, order kept,
  every error mapping (the 404 bad-key body included), the key absent from every log line and
  error text, key file mode 0600, no `customer_id` sent.
- Frontend unit tests: stale answers ignored, paging, each error state.
- GUI harness (nested GNOME, no network): fake server on loopback; pick a GIF, the target
  window gets the link, popup closes, history unchanged, one `clipsync ignore-next`.
- By hand, once, with a real key: trending, search, paste into Discord and one other app, and
  the partner panel showing the calls.

## Build order

1. Backend: trait, Klipy, key file, errors, tests (run 1).
2. Tab and page, settings switch and key field, CSP, docs (run 2).
3. Only with Klipy's written yes: file pasting. Download to
   `$XDG_RUNTIME_DIR/win11clip/gif/` (memory-backed, gone at logout; deleted after 10 minutes
   and at start), offer the file and the link together (needs our own clipboard owner; the
   pattern is `x11_image.rs` on the big-images branch).

## Open questions for Harsh

**1. Should we ask Klipy for permission to paste GIFs as files?** Example: in Discord, a link
usually plays inline, but in an app that does not preview links your friend sees
`https://static.klipy.com/...gif`. A file would look like a real GIF everywhere.
**Recommended: ship links first, and send this email** (only you should send it):

> To: developers@klipy.com. Subject: Desktop clipboard app: pasting a GIF as a file, and users'
> own keys. "I build Win11Clip, an open-source clipboard manager for Linux, and plan a GIF tab
> using your API. Each user enters their own Klipy key; no server of ours is involved. (1) Is
> it fine for each user to use their own key in the same app? (2) When a user picks a GIF, may
> the app save that one file in a memory-backed temporary folder so it can be pasted as a file,
> and delete it after 10 minutes? (3) Is the webview's ordinary HTTP cache, which follows your
> Cache-Control header, acceptable?"

**2. Each user brings their own key: is that still what you want?** It keeps your name off
other people's use, but a new user has to sign up before seeing one GIF.
**Recommended: yes**, with a "How to get a key" link.

**3. Content filter default.** Example: searching "party" with `off` can show crude GIFs.
**Recommended: `medium`**, changeable in Settings.
