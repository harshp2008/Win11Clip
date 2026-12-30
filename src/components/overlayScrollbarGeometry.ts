/** Sizes of the overlay scrollbar (OverlayScrollbar.tsx), in CSS px. */

/** Width of the strip that reacts to the pointer, from the right edge: the rows' and the picker
 *  cells' inset, which they keep free. */
export const HIT_WIDTH = 16
/** Thumb width at rest, and hovered or dragged. */
export const THIN = 4
export const THICK = 8
/** Gap between the thumb and the box's right edge. 6, not 2: a press within 5 px of the edge of
 *  the popup (undecorated and resizable) starts a resize in tao, which takes the pointer, so a
 *  drag that starts there never reaches the page (Win11Clip B50). */
export const EDGE = 6
/** Gap at the top and bottom of the track. */
export const END = 2
export const MIN_THUMB = 24

export interface ThumbGeometry {
  /** From the top of the track. */
  top: number
  height: number
}

/** Where the thumb goes, or null when the content fits (no scrollbar). */
export function thumbGeometry(
  scrollTop: number,
  scrollHeight: number,
  clientHeight: number,
  track: number
): ThumbGeometry | null {
  if (scrollHeight <= clientHeight + 1 || track <= 0) return null
  const height = Math.min(track, Math.max(MIN_THUMB, (clientHeight / scrollHeight) * track))
  const range = scrollHeight - clientHeight
  const top = (Math.min(Math.max(scrollTop, 0), range) / range) * (track - height)
  return { top, height }
}

/** The scrollTop for a thumb dragged by `dy` px from where it was at `startScrollTop`. */
export function scrollTopForDrag(
  startScrollTop: number,
  dy: number,
  scrollHeight: number,
  clientHeight: number,
  track: number,
  thumbHeight: number
): number {
  const free = track - thumbHeight
  const range = scrollHeight - clientHeight
  if (free <= 0 || range <= 0) return startScrollTop
  return Math.min(range, Math.max(0, startScrollTop + (dy / free) * range))
}
