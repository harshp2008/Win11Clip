/**
 * Whether the clipboard tab is in send mode now: Ctrl held (for the cue delay) while clipsync
 * runs. See src/utils/sendMode.ts for the rules.
 */
import { useEffect, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { SendModeTracker } from '../utils/sendMode'

/** `enabled`: clipsync is running (Send to devices exists). Off, it is always false. */
export function useSendMode(enabled: boolean): boolean {
  const [held, setHeld] = useState(false)

  useEffect(() => {
    if (!enabled) return
    const tracker = new SendModeTracker(setHeld)
    const observe = (e: KeyboardEvent | PointerEvent) => tracker.observe(e)
    const reset = () => tracker.reset()
    const onVisibility = () => {
      if (document.visibilityState !== 'visible') reset()
    }
    // Capture phase: a handler that stops the event must not hide a Ctrl change.
    const types = ['keydown', 'keyup', 'pointermove', 'pointerdown', 'pointerup'] as const
    for (const type of types) window.addEventListener(type, observe, true)
    window.addEventListener('blur', reset)
    document.addEventListener('visibilitychange', onVisibility)
    // Hiding blurs the window (above). A new show starts at paste: Ctrl may still be down from Ctrl+Alt+V, but its keydown
    // went to the other window. A pointer move with Ctrl down still brings the cue back.
    const unlistenShown = listen('window-shown', reset)
    return () => {
      for (const type of types) window.removeEventListener(type, observe, true)
      window.removeEventListener('blur', reset)
      document.removeEventListener('visibilitychange', onVisibility)
      unlistenShown.then((u) => u())
      tracker.reset()
    }
  }, [enabled])

  return enabled && held
}
