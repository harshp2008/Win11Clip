/**
 * Send flow B (docs/design/send-flow-2026-12.md): while Ctrl is held in the clipboard tab and
 * clipsync runs, the rows are in send mode: one row shows a send cue and a click sends it to
 * the other devices instead of pasting. Releasing Ctrl goes back to paste.
 *
 * Two rules, kept apart on purpose:
 * - A click or Enter decides by its own event ([`isSendGesture`]): Ctrl down at that moment
 *   sends, at once, as Ctrl+click always did.
 * - The cue ([`SendModeTracker`]) shows only after Ctrl has been held for [`CUE_DELAY_MS`], so a
 *   quick Ctrl+F or Ctrl+A does not flash it, and not again in a hold that typed a shortcut.
 *
 * Pure (timers passed in), so `scripts/unit/send-mode.test.mjs` runs it without a browser.
 */

/** How long Ctrl must be held before the cue shows. */
export const CUE_DELAY_MS = 150

/** The modifier fields every key and mouse event has. */
export interface Modifiers {
  ctrlKey: boolean
  altKey: boolean
  metaKey: boolean
}

/** Ctrl, without Alt or Super: the send gesture. Ctrl+Shift counts (Shift is the terminal
 * modifier for pastes, and a send has no terminal form). */
export function isSendGesture(e: Modifiers): boolean {
  return e.ctrlKey && !e.altKey && !e.metaKey
}

/** Keys that keep the cue while Ctrl is held: moving the selection for Ctrl+Enter. */
const KEEPS_CUE = new Set([
  'Control',
  'Shift',
  'Enter',
  'ArrowUp',
  'ArrowDown',
  'ArrowLeft',
  'ArrowRight',
  'Home',
  'End',
  'PageUp',
  'PageDown',
])

/** An event the tracker looks at: any key or pointer event. `key` only on key events. */
export interface ObservedEvent extends Modifiers {
  type: string
  key?: string
  repeat?: boolean
}

export interface Timers {
  set: (run: () => void, ms: number) => unknown
  clear: (handle: unknown) => void
}

const realTimers: Timers = {
  set: (run, ms) => globalThis.setTimeout(run, ms),
  clear: (handle) => globalThis.clearTimeout(handle as ReturnType<typeof setTimeout>),
}

/** Follows Ctrl through key and pointer events; calls `onChange` when the cue shows or goes. */
export class SendModeTracker {
  /** Whether the cue shows now. */
  held = false
  private pending: unknown = null
  /** A shortcut (Ctrl+F) was typed in this hold: no cue until Ctrl is released. */
  private suppressed = false
  // Plain fields, not parameter properties: Node's type stripping (the unit tests) has none.
  private readonly onChange: (held: boolean) => void
  private readonly timers: Timers
  private readonly delay: number

  constructor(
    onChange: (held: boolean) => void,
    timers: Timers = realTimers,
    delay: number = CUE_DELAY_MS
  ) {
    this.onChange = onChange
    this.timers = timers
    this.delay = delay
  }

  observe(e: ObservedEvent) {
    // WebKitGTK gives the keyup of Ctrl itself `ctrlKey: true` (GDK's state is from before
    // the event), so the key decides there, not the flag.
    const down =
      e.type === 'keyup' && e.key === 'Control'
        ? false
        : e.type === 'keydown' && e.key === 'Control'
          ? !e.altKey && !e.metaKey
          : isSendGesture(e)
    if (!down) {
      this.suppressed = false
      this.set(false)
      return
    }
    if (e.type === 'keydown' && e.key !== undefined && !KEEPS_CUE.has(e.key)) {
      // Ctrl+F, Ctrl+A, Ctrl+C...: a shortcut, not a send. Hide the cue for this hold.
      this.suppressed = true
      this.set(false)
      return
    }
    if (this.suppressed || this.held || this.pending !== null) return
    this.pending = this.timers.set(() => {
      this.pending = null
      this.set(true)
    }, this.delay)
  }

  /** The window lost focus or was hidden: a keyup may never come, so forget Ctrl. */
  reset() {
    this.suppressed = false
    this.set(false)
  }

  private set(held: boolean) {
    if (!held && this.pending !== null) {
      this.timers.clear(this.pending)
      this.pending = null
    }
    if (held === this.held) return
    this.held = held
    this.onChange(held)
  }
}
