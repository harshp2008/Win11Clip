import type { ThemeMode } from '../types/clipboard'
import { useSystemThemePreference } from '../utils/systemTheme'

/**
 * Whether a window should be dark, from the "Theme" setting: 'dark' and 'light' are fixed,
 * 'system' follows the desktop (useSystemThemePreference).
 */
export function useThemeMode(themeMode: ThemeMode): boolean {
  const systemPrefersDark = useSystemThemePreference()

  if (themeMode === 'dark') return true
  if (themeMode === 'light') return false
  return systemPrefersDark
}
