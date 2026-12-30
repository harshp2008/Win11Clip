/**
 * The image row's picture frame and how the picture sits in it (layout spec 2026-12, part 2;
 * `thumb_geometry()` in docs/design/mocks/layout_sketches.py is the same rule).
 */

/** The frame's width before the row has measured it (the row uses its real width): about
 *  what it is at the popup's 360 px, with 16 px insets, 12 px card padding and the controls'
 *  column (rem-based, at the 14 px root). The spec's 274 assumed 334 px cards and a 16 px rem. */
export const FRAME_WIDTH = 270
export const FRAME_MAX_HEIGHT = 96
export const FRAME_MIN_HEIGHT = 40
/** A picture is never shown larger than 2× its own size. */
export const MAX_UPSCALE = 2
/** Cropped to fill the frame when that crops at most 20 %. */
export const COVER_FROM = 0.8

export interface ThumbGeometry {
  frameHeight: number
  /** The picture's size as shown (for `cover`: the frame's). */
  width: number
  height: number
  /** fill: exactly the frame; cover: cropped to the frame; contain: whole, centred. */
  mode: 'fill' | 'cover' | 'contain'
  /** What shows where the picture leaves the frame free. */
  backdrop: 'blur' | 'surface' | null
  /** Shown at 2× its size: keep the pixels sharp. */
  pixelated: boolean
}

export function thumbGeometry(
  width: number,
  height: number,
  hasAlpha = false,
  frameWidth = FRAME_WIDTH
): ThumbGeometry {
  const w = Math.max(1, width)
  const h = Math.max(1, height)
  const aspect = w / h
  const frameAspect = frameWidth / FRAME_MAX_HEIGHT
  const scale = Math.min(frameWidth / w, FRAME_MAX_HEIGHT / h, MAX_UPSCALE)
  const free = hasAlpha ? 'surface' : 'blur'

  if (scale >= MAX_UPSCALE) {
    // Tiny: at most 2×, smaller than the frame, over the surface colour.
    const shownW = Math.round(w * scale)
    const shownH = Math.round(h * scale)
    return {
      frameHeight: Math.max(FRAME_MIN_HEIGHT, Math.min(FRAME_MAX_HEIGHT, shownH)),
      width: shownW,
      height: shownH,
      mode: 'contain',
      backdrop: 'surface',
      pixelated: true,
    }
  }
  if (aspect >= frameAspect) {
    // Wide: the full width; the frame takes the picture's height, at least FRAME_MIN_HEIGHT.
    const shownH = Math.round(frameWidth / aspect)
    const frameHeight = Math.max(FRAME_MIN_HEIGHT, shownH)
    return {
      frameHeight,
      width: frameWidth,
      height: shownH,
      mode: frameHeight === shownH ? 'fill' : 'contain',
      backdrop: free,
      pixelated: false,
    }
  }
  if (aspect >= COVER_FROM * frameAspect) {
    // A little taller than the frame: crop to fill it.
    return {
      frameHeight: FRAME_MAX_HEIGHT,
      width: frameWidth,
      height: FRAME_MAX_HEIGHT,
      mode: 'cover',
      backdrop: null,
      pixelated: false,
    }
  }
  // Taller (16:9, square, portrait): the whole picture.
  return {
    frameHeight: FRAME_MAX_HEIGHT,
    width: Math.round(FRAME_MAX_HEIGHT * aspect),
    height: FRAME_MAX_HEIGHT,
    mode: 'contain',
    backdrop: free,
    pixelated: false,
  }
}

/** The card's height for a frame in the spec's numbers: 8 px padding top and bottom, 4 px gap,
 *  a 16 px footer line and the 1 px borders. (At the app's 14 px root the gap and the line are
 *  3.5 and 14.7 px: frame + 36.) */
export function imageCardHeight(frameHeight: number): number {
  return frameHeight + 38
}
