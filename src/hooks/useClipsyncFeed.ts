/**
 * Keeps clipsync's status (devices, incoming images) up to date for the popup.
 */
import { useState, useEffect, useCallback } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { ClipsyncView } from '../types/clipboard'

const EMPTY: ClipsyncView = {
  available: false,
  connected: false,
  paused: false,
  you: null,
  devices: [],
  pending: [],
}

/**
 * What clipsync's status feed shows (src-tauri/src/clipsync_feed.rs): whether clipsync is
 * running, and the images it is still receiving. Off (`available: false`, no placeholders)
 * when the setting is off or clipsync is not running.
 */
export function useClipsyncFeed(enabled: boolean) {
  const [view, setView] = useState<ClipsyncView>(EMPTY)

  useEffect(() => {
    if (!enabled) return
    let active = true
    const load = () =>
      invoke<ClipsyncView>('get_clipsync_view')
        .then((v) => active && setView(v))
        .catch(() => active && setView(EMPTY))
    load()
    const unlistenFeed = listen<ClipsyncView>('clipsync-feed', (e) => setView(e.payload))
    const unlistenShown = listen('window-shown', load)
    return () => {
      active = false
      unlistenFeed.then((u) => u())
      unlistenShown.then((u) => u())
    }
  }, [enabled])

  const dismiss = useCallback((id: number) => {
    setView((v) => ({ ...v, pending: v.pending.filter((p) => p.id !== id) }))
    invoke('dismiss_clipsync_pending', { id }).catch(() => {})
  }, [])

  return { view: enabled ? view : EMPTY, dismiss }
}
