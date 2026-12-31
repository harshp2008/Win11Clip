/**
 * The clipsync link as the windows read it (the backend's rules are `is_clipsync_linked` and
 * `follows_clipsync_feed` in src-tauri/src/user_settings.rs).
 */
import type { UserSettings } from '../types/clipboard'

type LinkSettings = Pick<
  UserSettings,
  'clipsync_linked' | 'show_clipsync_activity' | 'tell_clipsync_about_pastes'
>

/** Linked to clipsync. A settings file from before the link (null) counts as linked when one
 *  of the clipsync switches is on, as it worked then. */
export function isClipsyncLinked(s: LinkSettings): boolean {
  return s.clipsync_linked ?? (s.show_clipsync_activity || s.tell_clipsync_about_pastes)
}

/** Follow clipsync's feed (tiles, devices, Send to devices): linked and the activity on. */
export function followsClipsyncFeed(s: LinkSettings): boolean {
  return isClipsyncLinked(s) && s.show_clipsync_activity
}

/** What `get_clipsync_link` returns (src-tauri/src/clipsync_link.rs). */
export type ClipsyncLinkState = { linked: boolean } & (
  | { found: 'running'; name: string | null; devices: number; online: number; tiles: boolean }
  | { found: 'stopped'; service: boolean }
  | { found: 'absent' }
)

/** The one line Settings shows for a link state. */
export function linkSummary(state: ClipsyncLinkState): string {
  if (state.found === 'running') {
    if (!state.linked) return 'clipsync is running on this computer.'
    const devices =
      state.devices === 0
        ? 'No other devices yet.'
        : `${state.devices} other ${state.devices === 1 ? 'device' : 'devices'}, ${state.online} online.`
    return state.tiles
      ? `Connected. ${devices}`
      : `Connected. ${devices} Update clipsync to see images on their way.`
  }
  if (state.found === 'stopped') {
    return state.linked
      ? 'Linked, but clipsync is not running. Nothing is synced or sent.'
      : 'clipsync is installed but not running.'
  }
  return state.linked
    ? 'Linked, but clipsync is not installed here.'
    : 'clipsync syncs your clipboard with your phone and other computers. Win11Clip works without it.'
}
