/**
 * Whether Shift was held for the input that is picking an item right now.
 *
 * The pickers paste from many places (clicks on cells, Enter in grids, recent rows), so the
 * state is read here instead of being passed through every handler. Shift+pick pastes into a
 * terminal (Ctrl+Shift+V), as it does for clipboard history items (Win11Clip B25).
 */
let shiftHeld = false
let installed = false

function remember(event: KeyboardEvent | MouseEvent) {
  shiftHeld = event.shiftKey
}

/** Installs the listeners once, in the capture phase so they run before any handler. */
export function trackShift(target: Window | undefined = globalThis.window) {
  if (installed || !target) return
  installed = true
  target.addEventListener('pointerdown', remember, true)
  target.addEventListener('mousedown', remember, true)
  target.addEventListener('keydown', remember, true)
  target.addEventListener('keyup', remember, true)
}

/** Whether Shift was down at the last key or mouse event (for Shift+click paste). */
export function isShiftHeld(): boolean {
  return shiftHeld
}
