/**
 * Picker pastes that keep the popup open (backend `keep_open.rs`, Win11Clip B34).
 *
 * While the backend pastes picks (`picker-paste-busy`), a click on the popup can take focus
 * back just before the paste keys are sent; the Ctrl+V then reaches the popup instead of the
 * target window. This hook swallows that Ctrl+V (it must not paste into the search box) and
 * tells the backend, which sends the keys again. It also returns the backend's notice when a
 * paste had to be given up (`picker-paste-failed`), for a few seconds.
 */
import { useEffect, useRef, useState } from 'react'
import { listen } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'

const NOTICE_MS = 4000

/** Returns the notice to show while a given-up picker paste is recent, else null. */
export function usePickerPasteGuard(): string | null {
  const busy = useRef(false)
  const [notice, setNotice] = useState<string | null>(null)

  useEffect(() => {
    let timer: ReturnType<typeof setTimeout> | undefined
    const unlistenBusy = listen<boolean>('picker-paste-busy', (event) => {
      busy.current = event.payload
    })
    const unlistenFailed = listen<string>('picker-paste-failed', () => {
      setNotice('Could not paste into the other window. It is on the clipboard.')
      clearTimeout(timer)
      timer = setTimeout(() => setNotice(null), NOTICE_MS)
    })
    const onKeyDown = (e: KeyboardEvent) => {
      if (busy.current && e.ctrlKey && e.code === 'KeyV') {
        e.preventDefault()
        e.stopPropagation()
        invoke('picker_keys_reached_popup').catch(() => {})
      }
    }
    const onPaste = (e: ClipboardEvent) => {
      if (busy.current) e.preventDefault()
    }
    globalThis.addEventListener('keydown', onKeyDown, true)
    globalThis.addEventListener('paste', onPaste, true)
    return () => {
      clearTimeout(timer)
      unlistenBusy.then((unlisten) => unlisten())
      unlistenFailed.then((unlisten) => unlisten())
      globalThis.removeEventListener('keydown', onKeyDown, true)
      globalThis.removeEventListener('paste', onPaste, true)
    }
  }, [])

  return notice
}
