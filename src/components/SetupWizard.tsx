/**
 * The first-run wizard's steps: welcome, permissions, shortcuts (and conflicts), start at
 * login, terminal pasting, done.
 */
import { invoke } from '@tauri-apps/api/core'
import { useState, useEffect } from 'react'
import { clsx } from 'clsx'
import { useAutostart } from '../hooks/useAutostart'
import { Switch } from './Switch'
import type { UserSettings } from '../types/clipboard'
import { getTertiaryBackgroundStyle } from '../utils/themeUtils'
import { useSystemThemePreference } from '../utils/systemTheme'
import {
  CheckCircle,
  AlertTriangle,
  Shield,
  Rocket,
  Keyboard,
  Settings,
  Copy,
  AlertCircle,
  Zap,
  Terminal,
} from 'lucide-react'

interface PermissionStatus {
  uinput_accessible: boolean
  uinput_path: string
  user_in_input_group: boolean
  suggestion: string
}

interface ShortcutToolsStatus {
  desktop_environment: string
  gsettings_available: boolean
  kde_tools_available: boolean
  xfce_tools_available: boolean
  can_register_automatically: boolean
  manual_instructions: string
  has_conflicts: boolean
  conflict_count: number
  can_auto_resolve_conflicts: boolean
}

interface ShortcutConflict {
  binding: string
  current_action: string
  owner: string
  resolution_command: string | null
  resolution_steps: string
}

interface ConflictDetectionResult {
  desktop_environment: string
  conflicts: ShortcutConflict[]
  can_auto_resolve: boolean
  message: string
}

interface SetupWizardProps {
  readonly onComplete: () => void
}

interface WizardButtonProps {
  id: string
  onClick: () => void
  children: React.ReactNode
  disabled?: boolean
  primary?: boolean
  hoveredButton: string | null
  setHoveredButton: (id: string | null) => void
  isDark: boolean
  tertiaryOpacity: number
}

const WizardButton = ({
  id,
  onClick,
  children,
  disabled = false,
  primary = false,
  hoveredButton,
  setHoveredButton,
  isDark,
  tertiaryOpacity,
}: WizardButtonProps) => {
  const isHovered = hoveredButton === id

  return (
    <button
      onClick={onClick}
      disabled={disabled}
      onMouseEnter={() => setHoveredButton(id)}
      onMouseLeave={() => setHoveredButton(null)}
      className={clsx(
        'px-5 py-2.5 rounded-win11 font-medium transition-all duration-150',
        'focus:outline-none focus-visible:ring-2 focus-visible:ring-win11-bg-accent',
        'disabled:opacity-50 disabled:cursor-not-allowed',
        'active:scale-[0.98]',
        primary
          ? 'text-win11-bg-accent'
          : isDark
            ? 'text-win11-text-secondary'
            : 'text-win11Light-text-secondary'
      )}
      style={
        isHovered && !disabled ? getTertiaryBackgroundStyle(isDark, tertiaryOpacity) : undefined
      }
    >
      {children}
    </button>
  )
}

export function SetupWizard({ onComplete }: SetupWizardProps) {
  const [step, setStep] = useState(0)
  const [permissions, setPermissions] = useState<PermissionStatus | null>(null)
  const [shortcutTools, setShortcutTools] = useState<ShortcutToolsStatus | null>(null)
  const [conflicts, setConflicts] = useState<ConflictDetectionResult | null>(null)
  const [fixing, setFixing] = useState(false)
  const [fixError, setFixError] = useState<string | null>(null)
  const [registeringShortcut, setRegisteringShortcut] = useState(false)
  const [shortcutRegistered, setShortcutRegistered] = useState(false)
  const [showManualInstructions, setShowManualInstructions] = useState(false)
  const [resolvingConflicts, setResolvingConflicts] = useState(false)
  const [conflictsResolved, setConflictsResolved] = useState(false)
  const [conflictError, setConflictError] = useState<string | null>(null)
  const [copied, setCopied] = useState(false)
  const [hoveredButton, setHoveredButton] = useState<string | null>(null)
  // The "Start at login" choice shown on step 3; null until the stored choice is read
  const [startAtLogin, setStartAtLogin] = useState<boolean | null>(null)
  const { loading: autostartBusy, error: autostartError, applyStartAtLogin } = useAutostart()
  const isDark = useSystemThemePreference()

  // Fixed opacity for the wizard (similar to main app default)
  const tertiaryOpacity = 0.85

  // Props every WizardButton shares, spread at each usage to avoid repeating them
  const buttonTheme = { hoveredButton, setHoveredButton, isDark, tertiaryOpacity }

  useEffect(() => {
    if (isDark) {
      document.documentElement.classList.add('dark')
    } else {
      document.documentElement.classList.remove('dark')
    }
  }, [isDark])

  // State is set from the promise callback, never synchronously, so these are safe to call from the mount effect
  const checkPermissions = () =>
    invoke<PermissionStatus>('check_permissions')
      .then(setPermissions)
      .catch((e) => console.error('Failed to check permissions:', e))

  const checkShortcutTools = () =>
    invoke<ShortcutToolsStatus>('check_shortcut_tools')
      .then(setShortcutTools)
      .catch((e) => console.error('Failed to check shortcut tools:', e))

  const checkConflicts = () =>
    invoke<ConflictDetectionResult>('detect_conflicts')
      .then(setConflicts)
      .catch((e) => console.error('Failed to check conflicts:', e))

  // Starts from the stored choice, so the wizard and Settings agree; never chosen means on
  const loadStartAtLogin = () =>
    invoke<UserSettings>('get_user_settings')
      .then((settings) => setStartAtLogin(settings.start_at_login ?? true))
      .catch((e) => {
        console.error('Failed to read the start at login choice:', e)
        setStartAtLogin(true)
      })

  useEffect(() => {
    checkPermissions()
    checkShortcutTools()
    checkConflicts()
    loadStartAtLogin()
  }, [])

  const handleResolveConflicts = async () => {
    setResolvingConflicts(true)
    setConflictError(null)
    try {
      await invoke<string[]>('resolve_conflicts')
      setConflictsResolved(true)
      // Refresh conflict status
      await checkConflicts()
      await checkShortcutTools()
    } catch (e) {
      console.error('Failed to resolve conflicts:', e)
      setConflictError(String(e))
    } finally {
      setResolvingConflicts(false)
    }
  }

  const handleFixPermissions = async () => {
    setFixing(true)
    setFixError(null)
    try {
      await invoke<string>('fix_permissions_now')
      await checkPermissions()
    } catch (e) {
      console.error('Failed to fix permissions:', e)
      setFixError(String(e))
    } finally {
      setFixing(false)
    }
  }

  const handleRegisterShortcut = async () => {
    setRegisteringShortcut(true)
    try {
      await invoke<string>('register_de_shortcut')
      setShortcutRegistered(true)
      setTimeout(() => setStep(3), 1500)
    } catch (e) {
      console.error('Failed to register shortcut:', e)
      setShowManualInstructions(true)
    } finally {
      setRegisteringShortcut(false)
    }
  }

  const handleAutostartContinue = async () => {
    const applied = await applyStartAtLogin(startAtLogin ?? true)
    // A failure keeps this step open with the error shown. Continuing again moves on, so a
    // config directory that cannot be written never traps the wizard.
    if (applied || autostartError) setStep(4)
  }

  const handleComplete = async () => {
    try {
      await invoke('mark_first_run_complete')
    } catch (e) {
      console.error('Failed to mark first run complete:', e)
    }
    try {
      await invoke('register_adaptive_dock_bypass')
    } catch (e) {
      console.error('Failed to register adaptive dock bypass:', e)
    }
    onComplete()
  }

  const copyToClipboard = (text: string) => {
    navigator.clipboard.writeText(text)
    setCopied(true)
    setTimeout(() => setCopied(false), 2000)
  }

  // Status message styles
  const statusCardClass = (type: 'success' | 'warning' | 'error') =>
    clsx(
      'p-4 rounded-win11 flex items-start gap-3 text-sm',
      type === 'success' &&
        (isDark
          ? 'bg-win11-success/15 text-win11-success border border-win11-success/20'
          : 'bg-green-50 text-green-700 border border-green-200'),
      type === 'warning' &&
        (isDark
          ? 'bg-win11-warning/15 text-win11-warning border border-win11-warning/20'
          : 'bg-amber-50 text-amber-700 border border-amber-200'),
      type === 'error' &&
        (isDark
          ? 'bg-win11-error/15 text-win11-error border border-win11-error/20'
          : 'bg-red-50 text-red-700 border border-red-200')
    )

  const infoCardClass = clsx(
    'p-3 rounded-win11',
    isDark
      ? 'bg-win11-bg-tertiary/50 border border-win11-border-subtle'
      : 'bg-win11Light-bg-tertiary/50 border border-win11Light-border'
  )

  const steps = [
    // Step 0: Welcome
    <div key="welcome" className="text-center">
      <div className="mb-6">
        <div
          className={clsx(
            'w-16 h-16 mx-auto rounded-full flex items-center justify-center',
            isDark ? 'bg-win11-bg-tertiary' : 'bg-win11Light-bg-tertiary'
          )}
        >
          <Rocket
            className={clsx(
              'w-8 h-8',
              isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
            )}
          />
        </div>
      </div>
      <h2
        className={clsx(
          'text-xl font-semibold mb-2',
          isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
        )}
      >
        Welcome to Win11Clip
      </h2>
      <p
        className={clsx(
          'text-sm mb-8',
          isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
        )}
      >
        A Windows 11-style clipboard manager for Linux.
        <br />
        Let's set up a few things to get you started.
      </p>
      <WizardButton {...buttonTheme} id="start" onClick={() => setStep(1)} primary>
        Get Started
      </WizardButton>
    </div>,

    // Step 1: Permissions
    <div key="permissions">
      <div className="text-center mb-6">
        <div
          className={clsx(
            'w-14 h-14 mx-auto rounded-full flex items-center justify-center mb-4',
            isDark ? 'bg-win11-bg-tertiary' : 'bg-win11Light-bg-tertiary'
          )}
        >
          <Shield
            className={clsx(
              'w-7 h-7',
              isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
            )}
          />
        </div>
        <h2
          className={clsx(
            'text-lg font-semibold mb-1',
            isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
          )}
        >
          Input Permissions
        </h2>
        <p
          className={clsx(
            'text-sm',
            isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
          )}
        >
          Required to simulate Ctrl+V for pasting.
        </p>
      </div>

      {permissions && (
        <div
          className={clsx(
            'mb-4',
            statusCardClass(permissions.uinput_accessible ? 'success' : 'warning')
          )}
        >
          {permissions.uinput_accessible ? (
            <CheckCircle className="w-5 h-5 flex-shrink-0 mt-0.5" />
          ) : (
            <AlertTriangle className="w-5 h-5 flex-shrink-0 mt-0.5" />
          )}
          <span>{permissions.suggestion}</span>
        </div>
      )}

      {fixError && <div className={clsx('mb-4', statusCardClass('error'))}>{fixError}</div>}

      <div className="flex gap-3 justify-center">
        {!permissions?.uinput_accessible && (
          <WizardButton {...buttonTheme} id="fix" onClick={handleFixPermissions} disabled={fixing}>
            {fixing ? 'Fixing...' : 'Fix Now'}
          </WizardButton>
        )}
        <WizardButton {...buttonTheme} id="perm-continue" onClick={() => setStep(2)} primary>
          {permissions?.uinput_accessible ? 'Continue' : 'Skip'}
        </WizardButton>
      </div>
    </div>,

    // Step 2: Shortcut Configuration
    <div key="shortcut">
      <div className="text-center mb-6">
        <div
          className={clsx(
            'w-14 h-14 mx-auto rounded-full flex items-center justify-center mb-4',
            isDark ? 'bg-win11-bg-tertiary' : 'bg-win11Light-bg-tertiary'
          )}
        >
          <Keyboard
            className={clsx(
              'w-7 h-7',
              isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
            )}
          />
        </div>
        <h2
          className={clsx(
            'text-lg font-semibold mb-1',
            isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
          )}
        >
          Keyboard Shortcut
        </h2>
        <p
          className={clsx(
            'text-sm',
            isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
          )}
        >
          Set up{' '}
          <kbd
            className={clsx(
              'px-2 py-0.5 rounded text-xs font-mono',
              isDark ? 'bg-win11-bg-tertiary' : 'bg-win11Light-bg-tertiary'
            )}
          >
            Super + V
          </kbd>{' '}
          to open clipboard.
        </p>
      </div>

      {shortcutTools && (
        <div className={clsx('mb-4', infoCardClass)}>
          <div
            className={clsx(
              'flex items-center gap-2 text-sm',
              isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
            )}
          >
            <Settings className="w-4 h-4" />
            <span>
              Detected:{' '}
              <strong
                className={isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'}
              >
                {shortcutTools.desktop_environment}
              </strong>
            </span>
          </div>
        </div>
      )}

      {/* Conflict Warning */}
      {conflicts && conflicts.conflicts.length > 0 && !conflictsResolved && (
        <div className={clsx('mb-4', statusCardClass('warning'))}>
          <AlertCircle className="w-5 h-5 flex-shrink-0 mt-0.5" />
          <div className="flex-1">
            <p className="font-medium mb-1">
              {conflicts.conflicts.length} shortcut conflict
              {conflicts.conflicts.length > 1 ? 's' : ''} detected
            </p>
            <p className="text-xs opacity-90 mb-2">
              Super+V is already used by {conflicts.conflicts[0].owner} for "
              {conflicts.conflicts[0].current_action}"
            </p>
            {conflicts.can_auto_resolve && (
              <div className="space-y-1">
                <WizardButton
                  {...buttonTheme}
                  id="resolve-conflicts"
                  onClick={handleResolveConflicts}
                  disabled={resolvingConflicts}
                >
                  <span className="flex items-center gap-2">
                    <Zap className="w-4 h-4" />
                    {resolvingConflicts ? 'Resolving...' : 'Auto-Fix Conflicts'}
                  </span>
                </WizardButton>
                <p className="text-xs opacity-60">
                  This will comment out conflicting lines in your config. A backup will be created.
                </p>
              </div>
            )}
            {!conflicts.can_auto_resolve && (
              <p className="text-xs opacity-75 mt-1">
                Manual resolution required. See instructions below.
              </p>
            )}
          </div>
        </div>
      )}

      {conflictsResolved && (
        <div className={clsx('mb-4', statusCardClass('success'))}>
          <CheckCircle className="w-5 h-5 flex-shrink-0 mt-0.5" />
          <span>Conflicts resolved! Super+V is now available.</span>
        </div>
      )}

      {conflictError && (
        <div className={clsx('mb-4', statusCardClass('error'))}>
          <AlertTriangle className="w-5 h-5 flex-shrink-0 mt-0.5" />
          <div>
            <p className="font-medium">Failed to resolve conflicts</p>
            <p className="text-xs opacity-90">{conflictError}</p>
          </div>
        </div>
      )}

      {shortcutRegistered && (
        <div className={clsx('mb-4', statusCardClass('success'))}>
          <CheckCircle className="w-5 h-5 flex-shrink-0 mt-0.5" />
          <span>Shortcut registered successfully!</span>
        </div>
      )}

      {showManualInstructions && shortcutTools && (
        <div className="mb-4 space-y-3">
          <div className={statusCardClass('warning')}>
            <div>
              <p className="font-medium mb-2">Manual Setup Required:</p>
              <p className="whitespace-pre-line opacity-90 text-xs">
                {shortcutTools.manual_instructions}
              </p>
            </div>
          </div>
          <WizardButton
            {...buttonTheme}
            id="copy-path"
            onClick={() =>
              copyToClipboard(
                'spawn-at spawn --anchor cursor -o -15 -15 -m 10 -c io.github.harshp2008.win11clip win11clip --clipboard'
              )
            }
          >
            <span className="flex items-center justify-center gap-2">
              <Copy className="w-4 h-4" />
              {copied ? 'Copied!' : 'Copy command path'}
            </span>
          </WizardButton>
        </div>
      )}

      <div className="flex flex-col gap-2 items-center">
        {shortcutTools?.can_register_automatically &&
          !shortcutRegistered &&
          !showManualInstructions && (
            <WizardButton
              {...buttonTheme}
              id="register"
              onClick={handleRegisterShortcut}
              disabled={registeringShortcut}
              primary
            >
              {registeringShortcut ? 'Registering...' : 'Register Automatically'}
            </WizardButton>
          )}

        {!shortcutTools?.can_register_automatically && !showManualInstructions && (
          <WizardButton
            {...buttonTheme}
            id="show-manual"
            onClick={() => setShowManualInstructions(true)}
          >
            Show Manual Instructions
          </WizardButton>
        )}

        <WizardButton
          {...buttonTheme}
          id="shortcut-continue"
          onClick={() => setStep(3)}
          primary={shortcutRegistered || showManualInstructions}
        >
          {shortcutRegistered || showManualInstructions ? 'Continue' : 'Skip'}
        </WizardButton>
      </div>
    </div>,

    // Step 3: Autostart
    <div key="autostart">
      <div className="text-center mb-6">
        <div
          className={clsx(
            'w-14 h-14 mx-auto rounded-full flex items-center justify-center mb-4',
            isDark ? 'bg-win11-bg-tertiary' : 'bg-win11Light-bg-tertiary'
          )}
        >
          <Rocket
            className={clsx(
              'w-7 h-7',
              isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
            )}
          />
        </div>
        <h2
          className={clsx(
            'text-lg font-semibold mb-1',
            isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
          )}
        >
          Start on login
        </h2>
        <p
          className={clsx(
            'text-sm',
            isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
          )}
        >
          Start automatically when you log in. You can change this later in Settings.
        </p>
      </div>

      <div className={clsx('mb-4 flex items-center justify-between gap-4', infoCardClass)}>
        <span
          className={clsx(
            'text-sm font-medium',
            isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
          )}
        >
          Start Win11Clip at login
        </span>
        <Switch
          checked={startAtLogin ?? true}
          onChange={setStartAtLogin}
          isDark={isDark}
          disabled={startAtLogin === null || autostartBusy}
          label="Start Win11Clip at login"
        />
      </div>

      {autostartError && (
        <div className={clsx('mb-4', statusCardClass('error'))}>
          <AlertTriangle className="w-5 h-5 flex-shrink-0 mt-0.5" />
          <div>
            <p className="font-medium">Could not change start at login</p>
            <p className="text-xs opacity-90">
              {autostartError}. Continue to skip it for now, or try again.
            </p>
          </div>
        </div>
      )}

      <div className="flex gap-3 justify-center">
        <WizardButton
          {...buttonTheme}
          id="autostart-continue"
          onClick={handleAutostartContinue}
          disabled={startAtLogin === null || autostartBusy}
          primary
        >
          Continue
        </WizardButton>
      </div>
    </div>,

    // Step 4: Terminal Pasting
    <div key="terminal">
      <div className="text-center mb-6">
        <div
          className={clsx(
            'w-14 h-14 mx-auto rounded-full flex items-center justify-center mb-4',
            isDark ? 'bg-win11-bg-tertiary' : 'bg-win11Light-bg-tertiary'
          )}
        >
          <Terminal
            className={clsx(
              'w-7 h-7',
              isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
            )}
          />
        </div>
        <h2
          className={clsx(
            'text-lg font-semibold mb-2',
            isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
          )}
        >
          Terminal Pasting
        </h2>
        <p
          className={clsx(
            'text-sm mb-4',
            isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
          )}
        >
          Terminal emulators require{' '}
          <kbd
            className={clsx(
              'px-1.5 py-0.5 rounded font-mono text-xs border',
              isDark
                ? 'bg-win11-bg-tertiary border-win11-border-subtle'
                : 'bg-win11Light-bg-tertiary border-win11Light-border'
            )}
          >
            Ctrl+Shift+V
          </kbd>{' '}
          instead of the standard shortcut. Use this simple shortcut to paste into any terminal or
          CLI:
        </p>
      </div>

      <div className="flex flex-col gap-3 mb-6 text-sm text-left px-2">
        <div
          className={clsx(
            'flex items-start gap-3 p-3 rounded-win11 border',
            isDark
              ? 'bg-win11-bg-tertiary border-win11-border-subtle'
              : 'bg-win11Light-bg-tertiary border-win11Light-border'
          )}
        >
          <Keyboard className="w-5 h-5 mt-0.5 opacity-70" />
          <div>
            <p className="font-medium mb-0.5">Shift + Click / Shift + Enter</p>
            <p className="opacity-70 text-xs leading-relaxed">
              Hold Shift while clicking any text item or pressing Enter
            </p>
          </div>
        </div>
      </div>

      <div className="flex justify-center">
        <WizardButton {...buttonTheme} id="terminal-continue" onClick={() => setStep(5)} primary>
          Got it
        </WizardButton>
      </div>
    </div>,

    // Step 5: Done
    <div key="done" className="text-center">
      <div className="mb-6">
        <div
          className={clsx(
            'w-16 h-16 mx-auto rounded-full flex items-center justify-center',
            isDark ? 'bg-win11-success/20' : 'bg-green-100'
          )}
        >
          <CheckCircle className="w-8 h-8 text-win11-success" />
        </div>
      </div>
      <h2
        className={clsx(
          'text-xl font-semibold mb-2',
          isDark ? 'text-win11-text-primary' : 'text-win11Light-text-primary'
        )}
      >
        You're all set!
      </h2>
      <p
        className={clsx(
          'text-sm mb-4',
          isDark ? 'text-win11-text-secondary' : 'text-win11Light-text-secondary'
        )}
      >
        Press the shortcut anytime to open clipboard history.
      </p>
      <div className="flex items-center justify-center gap-2 mb-6">
        <Keyboard
          className={clsx(
            'w-4 h-4',
            isDark ? 'text-win11-text-tertiary' : 'text-win11Light-text-secondary'
          )}
        />
        <kbd
          className={clsx(
            'px-3 py-1.5 rounded-win11 font-mono text-sm',
            isDark
              ? 'bg-win11-bg-tertiary text-win11-text-primary border border-win11-border-subtle'
              : 'bg-win11Light-bg-tertiary text-win11Light-text-primary border border-win11Light-border'
          )}
        >
          Super + V
        </kbd>
      </div>
      <WizardButton {...buttonTheme} id="finish" onClick={handleComplete} primary>
        Start Using
      </WizardButton>
    </div>,
  ]

  const getProgressDotClass = (i: number) => {
    if (i === step) return 'bg-win11-bg-accent w-5'
    if (i < step)
      return clsx(
        'cursor-pointer',
        isDark
          ? 'bg-win11-text-tertiary hover:bg-win11-text-secondary'
          : 'bg-win11Light-text-secondary hover:bg-win11Light-text-primary'
      )
    return isDark ? 'bg-win11-border' : 'bg-win11Light-border'
  }

  return (
    <div
      className={clsx(
        'h-full w-full flex flex-col items-center justify-center p-6',
        isDark
          ? 'bg-win11-bg-primary text-win11-text-primary'
          : 'bg-win11Light-bg-primary text-win11Light-text-primary'
      )}
    >
      <div className="w-full max-w-sm">
        {steps[step]}

        {/* Progress dots */}
        <div className="flex justify-center gap-2 mt-8">
          {steps.map((_, i) => (
            <button
              key={`dot-${i}`}
              onClick={() => i < step && setStep(i)}
              disabled={i >= step}
              aria-label={`Step ${i + 1}`}
              className={clsx(
                'h-1.5 w-1.5 rounded-full transition-all duration-200',
                getProgressDotClass(i)
              )}
            />
          ))}
        </div>
      </div>
    </div>
  )
}
