/**
 * Keeps clipsync's status (devices, incoming images) up to date for the popup.
 */
import { useState, useEffect, useCallback, useRef } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import type { ClipsyncPending, ClipsyncView } from '../types/clipboard'

const EMPTY: ClipsyncView = {
  available: false,
  connected: false,
  paused: false,
  you: null,
  devices: [],
  pending: [],
}

/** How long a tile whose image just landed stays, at most, while the history catches up. */
const LANDING_MS = 2000

/**
 * What clipsync's status feed shows (src-tauri/src/clipsync_feed.rs): whether clipsync is
 * running, and the images it is still receiving. Off (`available: false`, no placeholders)
 * when the setting is off or clipsync is not running. A tile that goes while still arriving
 * (its image landed) is kept in `pending` for up to LANDING_MS: the history is fetched after
 * the feed changes, and the popup hides it once an item holds its key (tilesNotLanded), so
 * the image takes its place without the rows below moving up and back.
 */
export function useClipsyncFeed(enabled: boolean) {
  const [view, setView] = useState<ClipsyncView>(EMPTY)
  const [landing, setLanding] = useState<ClipsyncPending[]>([])
  const last = useRef<ClipsyncPending[]>([])

  useEffect(() => {
    if (!enabled) return
    let active = true
    const timers: ReturnType<typeof setTimeout>[] = []
    const show = (v: ClipsyncView) => {
      const ids = new Set(v.pending.map((p) => p.id))
      const gone = last.current.filter((p) => !ids.has(p.id) && p.state === 'arriving')
      last.current = v.pending
      setView(v)
      setLanding((l) => [...l.filter((p) => !ids.has(p.id)), ...gone])
      if (gone.length) {
        timers.push(
          setTimeout(
            () => active && setLanding((l) => l.filter((p) => !gone.includes(p))),
            LANDING_MS
          )
        )
      }
    }
    const load = () =>
      invoke<ClipsyncView>('get_clipsync_view')
        .then((v) => active && show(v))
        .catch(() => active && setView(EMPTY))
    load()
    const unlistenFeed = listen<ClipsyncView>('clipsync-feed', (e) => active && show(e.payload))
    const unlistenShown = listen('window-shown', load)
    return () => {
      active = false
      timers.forEach(clearTimeout)
      last.current = []
      setLanding([])
      unlistenFeed.then((u) => u())
      unlistenShown.then((u) => u())
    }
  }, [enabled])

  const dismiss = useCallback((id: number) => {
    setView((v) => ({ ...v, pending: v.pending.filter((p) => p.id !== id) }))
    last.current = last.current.filter((p) => p.id !== id)
    invoke('dismiss_clipsync_pending', { id }).catch(() => {})
  }, [])

  const shown = landing.length ? { ...view, pending: [...view.pending, ...landing] } : view
  return { view: enabled ? shown : EMPTY, dismiss }
}
