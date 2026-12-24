/**
 * Entry point of every window: renders the popup, Settings or the Setup Wizard by the
 * Tauri window label (main, settings, setup), and starts Shift tracking for Shift+click paste.
 */
import React, { useState, useEffect } from 'react'
import ReactDOM from 'react-dom/client'
import { getCurrentWindow, getAllWindows } from '@tauri-apps/api/window'
import { WebviewWindow } from '@tauri-apps/api/webviewWindow'
import { invoke } from '@tauri-apps/api/core'
import { listen } from '@tauri-apps/api/event'
import ClipboardApp from './ClipboardApp'
import SettingsApp from './SettingsApp'
import { SetupApp } from './setup'
import type { ActiveTab } from './types/clipboard'
import { trackShift } from './utils/shiftState'
import './index.css'

trackShift()

/**
 * Main app wrapper that handles first-run check and launches setup window if needed
 */
function ClipboardAppWithSetup() {
  const [loading, setLoading] = useState(true)
  const [waitingForSetup, setWaitingForSetup] = useState(false)
  // The tab this launch was asked to open (e.g. Super+. passes --emoji). Fetched
  // before ClipboardApp mounts so its first render already has the right tab.
  const [initialTab, setInitialTab] = useState<ActiveTab | null>(null)

  useEffect(() => {
    let unlistenSetup: (() => void) | undefined

    const init = async () => {
      // Listen for setup completion event from the setup window
      // We set this up early to ensure we don't miss it
      unlistenSetup = await listen('setup_complete', async () => {
        console.log('Setup complete event received')
        setWaitingForSetup(false)
      })

      // Check if this is first run
      try {
        const isFirst = await invoke<boolean>('is_first_run')

        // Which tab this process was started for (cold start from a shortcut). The
        // backend command reads the process argv, so no event can be missed before
        // the listener is registered.
        let startupTab: ActiveTab | null = null
        try {
          startupTab = await invoke<ActiveTab | null>('get_startup_tab')
        } catch (err) {
          console.error('Failed to read startup tab:', err)
        }
        setInitialTab(startupTab)

        if (isFirst) {
          setWaitingForSetup(true)

          // In Tauri v2, if the window is in tauri.conf.json, it's already created.
          // We just need to find it and show it.
          const windows = await getAllWindows()
          const setupWin = windows.find((w) => w.label === 'setup')

          if (setupWin) {
            await setupWin.show()
            await setupWin.setFocus()
          } else {
            console.error('Setup window not found in config')
            // Attempt to create it if it somehow doesn't exist (fallback)
            const newSetupWin = new WebviewWindow('setup')
            newSetupWin.once('tauri://created', () => {
              newSetupWin.show()
              newSetupWin.setFocus()
            })
          }
        }
        setLoading(false)
      } catch (err: unknown) {
        console.error('Failed to check first run:', err)
        setLoading(false)
      }
    }

    init()

    return () => {
      if (unlistenSetup) unlistenSetup()
    }
  }, [])

  if (loading || waitingForSetup) {
    // Show nothing while checking status or waiting for setup to complete
    // This prevents the clipboard app from trying to initialize before permissions are granted
    return null
  }

  return <ClipboardApp initialTab={initialTab} />
}

/**
 * Root component that routes based on the current window's label
 */
export default function Root() {
  const [windowLabel] = useState<string>(() => getCurrentWindow().label)

  // Route to appropriate app based on window label
  if (windowLabel === 'settings') {
    return <SettingsApp />
  }

  if (windowLabel === 'setup') {
    return <SetupApp />
  }

  // Default to ClipboardAppWithSetup for 'main'
  return <ClipboardAppWithSetup />
}

ReactDOM.createRoot(document.getElementById('root') as HTMLElement).render(
  <React.StrictMode>
    <Root />
  </React.StrictMode>
)
