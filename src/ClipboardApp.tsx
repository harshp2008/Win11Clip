/**
 * The popup (window `main`): loads settings, applies theme, opacity and zoom, and shows the
 * tab bar with the clipboard, emoji, kaomoji or symbol tab. Listens for `switch-tab` from
 * the backend when a shortcut opens a tab while the popup runs.
 */
import { useState, useCallback, useEffect, useRef } from 'react'
import { flushSync } from 'react-dom'
import { clsx } from 'clsx'
import { getCurrentWindow } from '@tauri-apps/api/window'
import { getCurrentWebview } from '@tauri-apps/api/webview'
import { listen } from '@tauri-apps/api/event'
import { invoke } from '@tauri-apps/api/core'
import { useClipboardHistory } from './hooks/useClipboardHistory'
import { useClipsyncFeed } from './hooks/useClipsyncFeed'
import { usePickerPasteGuard } from './hooks/usePickerPasteGuard'
import { TabBar, TabBarRef } from './components/TabBar'
import { DragHandle } from './components/DragHandle'
import { EmojiPicker } from './components/pickers/EmojiPicker'
import { KaomojiPicker } from './components/pickers/KaomojiPicker'
import { SymbolPicker } from './components/pickers/SymbolPicker'
import { calculateSecondaryOpacity, calculateTertiaryOpacity } from './utils/themeUtils'
import { useThemeMode } from './hooks/useThemeMode'
import { DEFAULT_SETTINGS } from './utils/defaultSettings'
import { useRenderingEnv } from './hooks/useRenderingEnv'
import type { ActiveTab, SendOutcome, UserSettings } from './types/clipboard'
import { ClipboardTab } from './components/clipboard/ClipboardTab'
import { FOCUS_FIRST_ITEM_EVENT } from './components/clipboard/ClipboardTab'
import { OverlayScrollbar } from './components/OverlayScrollbar'
import { followsClipsyncFeed } from './utils/clipsyncLink'

/**
 * Applies background opacity CSS variables based on user settings
 * Opacity: 0.0 = fully transparent, 1.0 = fully opaque
 */
function applyBackgroundOpacity(settings: UserSettings) {
  const root = document.documentElement

  // The gradient end is slightly less opaque than start for a subtle effect
  // Using a small offset (0.03) to create a gentle gradient
  const darkStart = settings.dark_background_opacity
  const darkEnd = darkStart >= 1 ? 1 : Math.max(0, darkStart - 0.03)
  const lightStart = settings.light_background_opacity
  const lightEnd = lightStart >= 1 ? 1 : Math.max(0, lightStart - 0.05)

  root.style.setProperty('--win11-dark-bg-alpha-start', darkStart.toString())
  root.style.setProperty('--win11-dark-bg-alpha-end', darkEnd.toString())
  root.style.setProperty('--win11-light-bg-alpha-start', lightStart.toString())
  root.style.setProperty('--win11-light-bg-alpha-end', lightEnd.toString())
}

/**
 * Updates the document's dark class based on theme
 */
function applyThemeClass(isDark: boolean) {
  if (isDark) {
    document.documentElement.classList.add('dark')
  } else {
    document.documentElement.classList.remove('dark')
  }
}

/**
 * Applies the UI scale/zoom level to the webview
 */
async function applyUIScale(scale: number) {
  try {
    await getCurrentWebview().setZoom(scale)
  } catch (err) {
    console.error('Failed to apply UI scale:', err)
  }
}

/**
 * Main Clipboard App Component
 *
 * `initialTab` is what this launch asked to open (Super+. and friends on a cold
 * start). It seeds the state so the first frame is already the requested tab,
 * instead of rendering the clipboard tab and switching afterwards.
 */
function ClipboardApp({ initialTab }: { initialTab?: ActiveTab | null }) {
  const [activeTab, setActiveTab] = useState<ActiveTab>(initialTab ?? 'clipboard')
  const [settings, setSettings] = useState<UserSettings>(DEFAULT_SETTINGS)
  const [settingsLoaded, setSettingsLoaded] = useState(false)

  const renderingEnv = useRenderingEnv()
  const isDark = useThemeMode(settings.theme_mode)

  // When transparency is disabled (NVIDIA / AppImage) force opacity to fully opaque
  const effectiveDarkOpacity = renderingEnv.transparency_disabled
    ? 1
    : settings.dark_background_opacity
  const effectiveLightOpacity = renderingEnv.transparency_disabled
    ? 1
    : settings.light_background_opacity

  const opacity = isDark ? effectiveDarkOpacity : effectiveLightOpacity
  const secondaryOpacity = calculateSecondaryOpacity(opacity)
  const tertiaryOpacity = calculateTertiaryOpacity(opacity)

  const { history, isLoading, clearHistory, deleteItem, togglePin, pasteItem } =
    useClipboardHistory()
  // Tiles, devices and Send to devices only while linked to clipsync (Settings, "Connect").
  const clipsync = useClipsyncFeed(followsClipsyncFeed(settings))
  const pickerNotice = usePickerPasteGuard()
  // Send to devices: the result in words goes to the bottom notice, over the list, so no row
  // moves (Send flow B; the row's own "…" icon shows the progress).
  const [sendNotice, setSendNotice] = useState<SendOutcome | null>(null)
  const sendNoticeTimer = useRef<ReturnType<typeof setTimeout> | undefined>(undefined)
  const sendToDevices = useCallback(async (id: string) => {
    const outcome = await invoke<SendOutcome>('send_item_to_devices', { id }).catch(
      (err): SendOutcome => ({ state: 'failed', text: `Not sent: ${String(err).slice(0, 80)}` })
    )
    clearTimeout(sendNoticeTimer.current)
    setSendNotice(outcome)
    sendNoticeTimer.current = setTimeout(() => setSendNotice(null), SEND_NOTICE_MS)
    // For the GUI tests (only printed with W11C_SHOW_DEBUG=1).
    invoke('debug_log', { message: `send notice: ${outcome.state} ${outcome.text}` }).catch(
      () => {}
    )
    return outcome
  }, [])
  // A paste that failed says so (the popup is still open then: nothing was put on the
  // clipboard). Without this a picture too large for the clipboard did nothing (Win11Clip B23).
  const paste = useCallback(
    async (id: string, shiftHeld?: boolean) => {
      const error = await pasteItem(id, shiftHeld)
      if (!error) return
      clearTimeout(sendNoticeTimer.current)
      setSendNotice({ state: 'failed', text: `Not pasted: ${error.slice(0, 120)}` })
      sendNoticeTimer.current = setTimeout(() => setSendNotice(null), PASTE_ERROR_NOTICE_MS)
      // For the GUI tests (only printed with W11C_SHOW_DEBUG=1).
      invoke('debug_log', { message: `paste notice: ${error}` }).catch(() => {})
    },
    [pasteItem]
  )
  useEffect(() => {
    const unlisten = listen('window-shown', () => setSendNotice(null))
    return () => {
      clearTimeout(sendNoticeTimer.current)
      unlisten.then((u) => u())
    }
  }, [])
  const notice = pickerNotice
    ? { text: pickerNotice, failed: false }
    : sendNotice
      ? { text: sendNotice.text, failed: sendNotice.state === 'failed' }
      : null

  // Refs for focus management
  const tabBarRef = useRef<TabBarRef>(null)
  const contentContainerRef = useRef<HTMLDivElement>(null)
  const contentHostRef = useRef<HTMLDivElement>(null)

  // Load initial settings and set up listener for changes
  useEffect(() => {
    // Load initial settings
    invoke<UserSettings>('get_user_settings')
      .then((loadedSettings) => {
        setSettings(loadedSettings)
        applyBackgroundOpacity(loadedSettings)
        applyUIScale(loadedSettings.ui_scale)
        setSettingsLoaded(true)
      })
      .catch((err) => {
        console.error('Failed to load user settings:', err)
        applyBackgroundOpacity(DEFAULT_SETTINGS)
        applyUIScale(DEFAULT_SETTINGS.ui_scale)
        setSettingsLoaded(true)
      })

    // Listen for settings changes from the settings window
    const unlistenPromise = listen<UserSettings>('app-settings-changed', (event) => {
      const newSettings = event.payload
      setSettings(newSettings)
      applyBackgroundOpacity(newSettings)
      applyUIScale(newSettings.ui_scale)
    })

    // Listen for switch-tab events from Rust (e.g., when Super+. is pressed).
    // The backend defers showing the hidden window until notify_tab_applied arrives,
    // so the requested tab has to be committed here, from the event itself:
    //  - flushSync applies the state update synchronously. A later passive effect
    //    would not guarantee the tab was applied before the backend shows the window.
    //  - the confirmation is sent even when the requested tab is already active;
    //    waiting for an activeTab change would leave the show stuck until the timeout.
    const unlistenSwitchTab = listen<string>('switch-tab', (event) => {
      const tabName = event.payload as ActiveTab
      if (['clipboard', 'emoji', 'kaomoji', 'symbols'].includes(tabName)) {
        invoke('debug_log', { message: `switch-tab ${tabName}` }).catch(() => {})
        flushSync(() => {
          setActiveTab(tabName)
        })
        // An open popup switched to the clipboard tab by the shortcut gets no window-shown
        // event, so the list would not get keyboard focus and Enter would do nothing
        // (Win11Clip B28). ClipboardTab focuses its first item on this event.
        if (tabName === 'clipboard') {
          // After the effects of the new tab have run, so its listener exists.
          setTimeout(() => globalThis.dispatchEvent(new Event(FOCUS_FIRST_ITEM_EVENT)), 0)
        }
        invoke('notify_tab_applied').catch((err) => {
          console.error('Failed to confirm tab applied:', err)
        })
      }
    })

    return () => {
      unlistenPromise.then((unlisten) => unlisten())
      unlistenSwitchTab.then((unlisten) => unlisten())
    }
  }, [])

  // Re-apply CSS opacity variables whenever renderingEnv or settings change
  useEffect(() => {
    if (renderingEnv.transparency_disabled) {
      // Force fully opaque CSS variables
      const opaque: UserSettings = {
        ...settings,
        dark_background_opacity: 1,
        light_background_opacity: 1,
      }
      applyBackgroundOpacity(opaque)
    } else {
      applyBackgroundOpacity(settings)
    }
  }, [renderingEnv.transparency_disabled, settings])

  // Apply theme class when isDark changes
  useEffect(() => {
    applyThemeClass(isDark)
  }, [isDark])

  // Handle ESC key to close/hide window
  useEffect(() => {
    const handleKeyDown = async (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault()
        try {
          await getCurrentWindow().hide()
        } catch (err) {
          console.error('Failed to hide window:', err)
        }
      }
    }

    globalThis.addEventListener('keydown', handleKeyDown)
    return () => globalThis.removeEventListener('keydown', handleKeyDown)
  }, [])

  // Use refs to store current values for the focus handler (to avoid re-registering listener)
  const activeTabRef = useRef(activeTab)

  // Keep refs in sync
  useEffect(() => {
    activeTabRef.current = activeTab
  }, [activeTab])

  // Handle window-shown event for focus management (registered once)
  useEffect(() => {
    const focusFirstItem = () => {
      // Small delay to ensure the window is fully rendered and focused
      setTimeout(() => {
        const currentTab = activeTabRef.current

        if (currentTab !== 'clipboard') {
          // Focus the first tab button if on other tabs
          // Clipboard tab focus is handled inside ClipboardTab component
          tabBarRef.current?.focusFirstTab()
        }
      }, 100)
    }

    // Listen to window-shown event (emitted from Rust when window is toggled visible)
    const unlistenWindowShown = listen('window-shown', focusFirstItem)

    return () => {
      unlistenWindowShown.then((unlisten) => unlisten())
    }
  }, []) // Empty dependency array - listener is registered once

  // The backend keeps the popup transparent after it is shown again, until a frame of the
  // current tab has been painted (src-tauri/src/app/reveal.rs): otherwise the tab from before
  // the hide shows for a moment. Two animation frames: the first runs before WebKit paints the
  // frame, the second after it.
  useEffect(() => {
    const confirm = () => {
      if (document.visibilityState !== 'visible') return
      requestAnimationFrame(() =>
        requestAnimationFrame(() => invoke('popup_painted').catch(() => {}))
      )
    }
    document.addEventListener('visibilitychange', confirm)
    const unlistenShown = listen('window-shown', confirm)
    return () => {
      document.removeEventListener('visibilitychange', confirm)
      unlistenShown.then((unlisten) => unlisten())
    }
  }, [])

  // Handle tab change
  const handleTabChange = useCallback((tab: ActiveTab) => {
    setActiveTab(tab)
  }, [])

  const handleMouseEnter = () => {
    invoke('set_mouse_state', { inside: true }).catch(console.error)
  }

  const handleMouseLeave = () => {
    invoke('set_mouse_state', { inside: false }).catch(console.error)
  }

  // Render content based on active tab
  const renderContent = () => {
    switch (activeTab) {
      case 'clipboard':
        return (
          <ClipboardTab
            history={history}
            isLoading={isLoading}
            isDark={isDark}
            tertiaryOpacity={tertiaryOpacity}
            secondaryOpacity={secondaryOpacity}
            clearHistory={clearHistory}
            deleteItem={deleteItem}
            togglePin={togglePin}
            onPaste={paste}
            settings={settings}
            tabBarRef={tabBarRef}
            clipsync={clipsync.view}
            dismissPending={clipsync.dismiss}
            sendToDevices={sendToDevices}
          />
        )

      case 'emoji':
        return (
          <EmojiPicker
            isDark={isDark}
            opacity={secondaryOpacity}
            keepOpen={settings.keep_open_after_picker_paste}
          />
        )

      case 'kaomoji':
        return (
          <KaomojiPicker
            isDark={isDark}
            opacity={secondaryOpacity}
            customKaomojis={settings.custom_kaomojis}
            keepOpen={settings.keep_open_after_picker_paste}
          />
        )

      case 'symbols':
        return (
          <SymbolPicker
            isDark={isDark}
            opacity={secondaryOpacity}
            keepOpen={settings.keep_open_after_picker_paste}
          />
        )

      default:
        return null
    }
  }

  // The picker tabs scroll inside their own grids; only the clipboard tab scrolls here
  const pickerTab = activeTab === 'emoji' || activeTab === 'kaomoji' || activeTab === 'symbols'

  // Don't render until settings are loaded to prevent FOUC
  if (!settingsLoaded) {
    return null
  }

  return (
    <div
      className={clsx(
        'relative h-screen w-screen overflow-hidden flex flex-col select-none rounded-win11-lg border border-black/10 dark:border-white/10',
        isDark ? 'glass-effect' : 'glass-effect-light',
        isDark ? 'bg-win11-acrylic-bg' : 'bg-win11Light-acrylic-bg',
        isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
      )}
      onMouseEnter={handleMouseEnter}
      onMouseLeave={handleMouseLeave}
    >
      {/* Drag Handle */}
      <DragHandle isDark={isDark} />

      {/* Tab bar */}
      <TabBar
        ref={tabBarRef}
        activeTab={activeTab}
        onTabChange={handleTabChange}
        isDark={isDark}
        tertiaryOpacity={tertiaryOpacity}
      />

      {/* Scrollable content area: the scroll box is the first child of its host, for the
          overlay scrollbar (OverlayScrollbar.tsx) drawn in the rows' 12 px right inset. */}
      <div ref={contentHostRef} className="relative flex-1 min-h-0">
        <div
          ref={contentContainerRef}
          className={clsx(
            'h-full',
            pickerTab ? 'overflow-hidden' : 'overflow-y-auto scrollbar-overlay'
          )}
        >
          {renderContent()}
        </div>
        {!pickerTab && <OverlayScrollbar host={contentHostRef} isDark={isDark} />}
      </div>

      {notice && (
        <div
          role="status"
          data-testid="panel-notice"
          className={clsx(
            'absolute left-3 right-3 bottom-3 z-50 rounded-win11 px-3 py-2 text-xs shadow-lg',
            // A border and a lighter surface than the rows, so it reads as over the list.
            isDark
              ? 'bg-[#383838] border border-white/15 text-win11-text-primary'
              : 'bg-white border border-black/15 text-win11Light-text-primary',
            notice.failed && 'text-win11-error'
          )}
        >
          {notice.text}
        </div>
      )}
    </div>
  )
}

export default ClipboardApp

/** How long the result of a send stays in the bottom notice. */
const SEND_NOTICE_MS = 3000
/** How long a paste error stays there: it has more to read. */
const PASTE_ERROR_NOTICE_MS = 6000
