/** Clipboard content types */
export type ClipboardContentType = 'text' | 'RichText' | 'image'

/** Text content */
export interface TextContent {
  type: 'Text'
  data: string
}

/** Rich text content with HTML formatting */
export interface RichTextContent {
  type: 'RichText'
  data: {
    plain: string
    html: string
  }
}

/** Image content */
export interface ImageContent {
  type: 'Image'
  data: {
    /** Empty, except for an old item whose picture could not be moved to a file. */
    base64: string
    width: number
    height: number
    /** The picture's file name in the image store, served as `w11cimg://`. */
    file?: string
    /** A small copy for the list (at most 548 × 192); absent for small pictures. */
    thumb_file?: string
    /** The same, as base64 PNG, beside `base64`. */
    thumb?: string
    /** Any pixel not fully opaque. */
    has_alpha?: boolean
    /** The copied picture's width and height, when it was too large and was scaled down. */
    shrunk_from?: [number, number]
  }
}

/** Union of all content types */
export type ClipboardContent = TextContent | RichTextContent | ImageContent

/** A single clipboard history item */
export interface ClipboardItem {
  id: string
  content: ClipboardContent
  timestamp: string
  pinned: boolean
  preview: string
  /** The device it came from, when clipsync said so. */
  source?: ItemSource
  /** The incoming-image tile it took the place of (src/utils/tileOrder.ts). */
  slot?: TileKey
}

/** Where an incoming tile sits in the list: when it opened here (ms) and the sender's order
 *  `[wall_ms, counter, sender id]` (src-tauri/src/tile_order.rs). */
export interface TileKey {
  opened_ms: number
  order?: [number, number, string] | null
}

/** A device in clipsync's group (clipsync_feed.rs). */
export interface ItemSource {
  device_id: string
  name: string
  kind: string
  /** clipsync's identity colour, 0 to 5. */
  color?: number | null
}

/** A clip clipsync is receiving that is not in the history yet (shown as a tile). */
export interface ClipsyncPending {
  id: number
  source: ItemSource
  kind: 'image' | 'text' | 'unknown'
  mime: string | null
  /** The image's size once clipsync knows it, else about 9/16 of the size on the wire. */
  bytes: number
  state: 'arriving' | 'failed'
  /** clipsync's phase: sending, forwarding, writing, arrived, failed, timed_out (null for an
   *  older clipsync). The feed has no byte progress in version 1. */
  phase: string | null
  /** Why it failed (clipsync's reason, or clipsync_restarted, clipsync_gone, timeout). */
  reason: string | null
  key: TileKey
}

/** What clipsync's status feed shows; `available` false when clipsync is not running. */
export interface ClipsyncView {
  available: boolean
  connected: boolean
  paused: boolean
  you: string | null
  devices: {
    id: string
    name: string
    kind: string
    color: number | null
    online: boolean
    /** clipsync's send rules let this computer send to it. */
    send: boolean
  }[]
  pending: ClipsyncPending[]
}

/** How "Send to devices" ended (src-tauri/src/send_outcome.rs), in plain words. */
export interface SendOutcome {
  /** sent: clipsync sent it; later: it goes out when clipsync reconnects; failed: not sent. */
  state: 'sent' | 'later' | 'failed'
  /** One short sentence for the panel's bottom notice, such as "Sent to Pixel". */
  text: string
}

/** Active tab in the UI */
export type ActiveTab = 'clipboard' | 'emoji' | 'kaomoji' | 'symbols'

/** Theme mode */
export type ThemeMode = 'light' | 'dark' | 'system'

/** Color scheme from XDG Desktop Portal */
export type ColorScheme = 'nopreference' | 'dark' | 'light'

/** System theme information from the backend */
export interface ThemeInfo {
  color_scheme: ColorScheme
  prefers_dark: boolean
  source: string
}

/** One kaomoji, built in or the user's own. */
export interface Kaomoji {
  id: string
  text: string
  category: string
  keywords: string[]
}

/** A kaomoji the user added in Settings. */
export type CustomKaomoji = Omit<Kaomoji, 'id'>

/** The settings, as `get_user_settings` returns them (src-tauri/src/user_settings.rs). */
export interface UserSettings {
  theme_mode: ThemeMode
  dark_background_opacity: number
  light_background_opacity: number
  enable_smart_actions: boolean
  enable_ui_polish: boolean
  enable_dynamic_tray_icon: boolean
  max_history_size: number
  auto_delete_interval: number
  auto_delete_unit: 'minutes' | 'hours' | 'days' | 'weeks'
  custom_kaomojis: CustomKaomoji[]
  ui_scale: number
  /** Keep the clipboard window floating above other windows while open. */
  always_on_top: boolean
  /** Pasting from the emoji, symbol or kaomoji picker keeps the popup open (Wayland). */
  keep_open_after_picker_paste: boolean
  /** The remembered "Start at login" choice; null until the user chooses (counts as on). */
  start_at_login: boolean | null
  /** Run `clipsync ignore-next` before each paste, so pastes are not synced. */
  keep_formatting_on_paste: boolean
  tell_clipsync_about_pastes: boolean
  /** Path of the clipsync command; empty means find `clipsync` on PATH. */
  clipsync_command: string
  /** Follow clipsync's status feed: incoming-image placeholders, source device, "Send". */
  show_clipsync_activity: boolean
  /** Linked to clipsync (Settings, "Connect"); null in a file from before the link, which
   *  counts as linked when the activity is on. Only `set_clipsync_link` writes it. */
  clipsync_linked: boolean | null
}

/** Helper type for boolean settings keys */
export type BooleanSettingKey = {
  [K in keyof UserSettings]: UserSettings[K] extends boolean ? K : never
}[keyof UserSettings]

/** Rendering environment flags from the backend (NVIDIA / AppImage detection) */
export interface RenderingEnv {
  /** true when an NVIDIA GPU is detected */
  is_nvidia: boolean
  /** true when running from an AppImage */
  is_appimage: boolean
  /** true when transparency must be disabled */
  transparency_disabled: boolean
  /** Human-readable reason shown in Settings UI */
  reason: string
}
