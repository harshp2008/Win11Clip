/**
 * Settings' clipsync group: clipsync is optional, and linking to it is one step (Harsh, 25 Dec:
 * "it should be an easy process to link to the Clip Sync Lab that's already running, or set
 * up with Clip Sync Lab if you want"). The first version of the group the settings-page plan
 * (docs/plans/settings-page.md, "clipsync: an optional extra") describes; it moves there whole.
 *
 * | clipsync | Not linked | Linked |
 * |---|---|---|
 * | running | Connect | the two switches, Unlink |
 * | installed, stopped | Start and connect (its service), or Check again | Start, Unlink |
 * | not installed | one line on what it adds; Set up clipsync (asks, then opens its guide) | Unlink |
 *
 * Connect and Unlink change only Win11Clip's own setting; clipsync keeps running either way.
 */
import { useState, useEffect, useCallback, useRef } from 'react'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { clsx } from 'clsx'

import type { BooleanSettingKey, UserSettings } from '../../types/clipboard'
import { Switch } from '../Switch'
import { linkSummary, type ClipsyncLinkState } from '../../utils/clipsyncLink'

/** How often the group looks again while the window is open (clipsync can start or stop). */
const REFRESH_MS = 5000

export function ClipsyncSection({
  settings,
  isDark,
  onToggle,
  onCommandChange,
  onCommandCommit,
}: {
  settings: UserSettings
  isDark: boolean
  onToggle: (key: BooleanSettingKey) => void
  onCommandChange: (value: string) => void
  onCommandCommit: () => void
}) {
  const [state, setState] = useState<ClipsyncLinkState | null>(null)
  const [busy, setBusy] = useState(false)
  const [error, setError] = useState<string | null>(null)
  const [confirmSetup, setConfirmSetup] = useState(false)

  const sectionRef = useRef<HTMLDivElement>(null)
  const [looks, setLooks] = useState(0)
  const refresh = useCallback(() => {
    invoke<ClipsyncLinkState>('get_clipsync_link')
      .then((s) => {
        setState(s)
        setLooks((n) => n + 1)
      })
      .catch((e) => setError(String(e)))
  }, [])

  useEffect(() => {
    // For the GUI tests (only printed with W11C_SHOW_DEBUG=1): the state after each look, and
    // where each button is drawn.
    if (!state) return
    const frame = window.requestAnimationFrame(() => {
      const buttons = [...(sectionRef.current?.querySelectorAll<HTMLElement>('button') ?? [])]
        .filter((b) => b.dataset.testid?.startsWith('clipsync-'))
        .map((b) => {
          const r = b.getBoundingClientRect()
          return `${b.dataset.testid}=${Math.round(r.x + r.width / 2)},${Math.round(r.y + r.height / 2)}`
        })
      invoke('debug_log', {
        message: `clipsync link: linked=${state.linked} found=${state.found} view=${window.innerHeight} buttons=${buttons.join(' ')}`,
      }).catch(() => {})
    })
    return () => window.cancelAnimationFrame(frame)
  }, [state, looks, confirmSetup])

  useEffect(() => {
    refresh()
    // The Settings window is only hidden when closed: look again only while it is shown.
    const timer = setInterval(() => {
      getCurrentWindow()
        .isVisible()
        .then((visible) => visible && refresh())
        .catch(() => {})
    }, REFRESH_MS)
    const unlistenSettings = listen('app-settings-changed', refresh)
    const unlistenFocus = getCurrentWindow().onFocusChanged(({ payload: focused }) => {
      if (focused) refresh()
    })
    return () => {
      clearInterval(timer)
      unlistenSettings.then((u) => u())
      unlistenFocus.then((u) => u())
    }
  }, [refresh])

  const run = useCallback(
    async (what: () => Promise<unknown>) => {
      setBusy(true)
      setError(null)
      try {
        await what()
      } catch (e) {
        setError(String(e))
      } finally {
        setBusy(false)
        refresh()
      }
    },
    [refresh]
  )
  const setLink = (linked: boolean) => run(() => invoke('set_clipsync_link', { linked }))
  const startAndLink = () => run(() => invoke('start_clipsync_and_link'))
  const openGuide = () =>
    run(async () => {
      setConfirmSetup(false)
      await invoke('open_clipsync_setup')
    })

  const muted = isDark ? 'text-gray-400' : 'text-gray-500'
  const button = (primary: boolean) =>
    clsx(
      'shrink-0 rounded-lg px-3 py-1.5 text-xs font-medium transition-colors disabled:opacity-50',
      primary
        ? 'bg-win11-bg-accent text-white hover:opacity-90'
        : isDark
          ? 'bg-white/10 hover:bg-white/15 text-gray-100'
          : 'bg-gray-100 hover:bg-gray-200 text-gray-800'
    )

  const linked = state?.linked ?? false
  const actions: { label: string; primary?: boolean; onClick: () => void; testid: string }[] = []
  if (state && !linked && state.found === 'running') {
    actions.push({
      label: 'Connect',
      primary: true,
      onClick: () => setLink(true),
      testid: 'connect',
    })
  }
  if (state && state.found === 'stopped' && state.service) {
    actions.push({
      label: linked ? 'Start clipsync' : 'Start and connect',
      primary: !linked,
      onClick: startAndLink,
      testid: 'start',
    })
  }
  if (state && !linked && state.found === 'stopped' && !state.service) {
    actions.push({ label: 'Check again', onClick: () => refresh(), testid: 'check' })
  }
  if (state && !linked && state.found === 'absent') {
    actions.push({
      label: 'Set up clipsync…',
      onClick: () => setConfirmSetup(true),
      testid: 'setup',
    })
  }
  if (linked) {
    actions.push({ label: 'Unlink', onClick: () => setLink(false), testid: 'unlink' })
  }

  return (
    <div
      className={clsx('mt-4 pt-4 border-t', isDark ? 'border-white/5' : 'border-gray-100')}
      ref={sectionRef}
      data-testid="clipsync-section"
      data-link={state ? `${state.linked ? 'linked' : 'unlinked'}-${state.found}` : 'loading'}
    >
      <div className="flex items-start justify-between gap-3">
        <div className="min-w-0">
          <div className="text-sm font-medium">clipsync</div>
          <div className={clsx('text-xs mt-0.5', muted)} data-testid="clipsync-summary">
            {state ? linkSummary(state) : 'Looking for clipsync…'}
          </div>
          {state && !linked && state.found === 'stopped' && !state.service && (
            <div className={clsx('text-xs mt-0.5', muted)}>
              Start it the way you set it up, then Connect.
            </div>
          )}
        </div>
        <div className="flex shrink-0 gap-2">
          {actions.map((a) => (
            <button
              key={a.testid}
              className={button(!!a.primary)}
              onClick={a.onClick}
              disabled={busy}
              data-testid={`clipsync-${a.testid}`}
            >
              {a.label}
            </button>
          ))}
        </div>
      </div>

      {confirmSetup && (
        <div
          role="dialog"
          aria-label="Set up clipsync"
          className={clsx(
            'mt-3 rounded-lg p-3 text-xs',
            isDark ? 'bg-white/5 text-gray-200' : 'bg-gray-50 text-gray-700'
          )}
        >
          <p>
            Open clipsync's setup guide in your browser? It installs clipsync with one command and
            pairs this computer with your devices. Win11Clip itself installs nothing.
          </p>
          <div className="mt-2 flex gap-2 justify-end">
            <button
              className={button(false)}
              onClick={() => setConfirmSetup(false)}
              data-testid="clipsync-cancel"
            >
              Cancel
            </button>
            <button
              className={button(true)}
              onClick={openGuide}
              disabled={busy}
              data-testid="clipsync-open-guide"
            >
              Open the guide
            </button>
          </div>
        </div>
      )}

      {error && (
        <p
          role="alert"
          className={clsx(
            'mt-3 text-xs rounded-lg p-3',
            isDark ? 'bg-red-500/10 text-red-400' : 'bg-red-50 text-red-600'
          )}
        >
          {error}
        </p>
      )}

      {linked && (
        <>
          <div className="flex items-center justify-between mt-4">
            <div>
              <div className="text-sm font-medium">Tell clipsync not to sync pastes</div>
              <div className={clsx('text-xs mt-0.5', muted)}>
                Pasting from history stays on this computer.
              </div>
            </div>
            <Switch
              checked={settings.tell_clipsync_about_pastes}
              onChange={() => onToggle('tell_clipsync_about_pastes')}
              isDark={isDark}
            />
          </div>
          <input
            type="text"
            aria-label="Path of the clipsync command"
            placeholder="clipsync command (empty: use clipsync's socket)"
            value={settings.clipsync_command}
            disabled={!settings.tell_clipsync_about_pastes}
            onChange={(e) => onCommandChange(e.target.value)}
            onBlur={onCommandCommit}
            className={clsx(
              'mt-2 w-full rounded-lg border px-3 py-1.5 text-xs outline-none disabled:opacity-50',
              isDark
                ? 'bg-white/5 border-white/10 text-gray-200'
                : 'bg-white border-gray-200 text-gray-700'
            )}
          />
          <div className="flex items-center justify-between mt-4">
            <div>
              <div className="text-sm font-medium">Show clipsync activity</div>
              <div className={clsx('text-xs mt-0.5', muted)}>
                A tile while an image from another device arrives, the device each item came from,
                and Send to devices (hold Ctrl and click an item, or its … menu). Hidden while
                clipsync is not running.
              </div>
            </div>
            <Switch
              checked={settings.show_clipsync_activity}
              onChange={() => onToggle('show_clipsync_activity')}
              isDark={isDark}
            />
          </div>
        </>
      )}
    </div>
  )
}
