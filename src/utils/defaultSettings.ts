/**
 * The settings both windows use until the backend's copy has loaded, and what Settings'
 * "Reset to defaults" writes. Keep in step with `UserSettings::default()` in
 * src-tauri/src/user_settings.rs.
 */
import type { UserSettings } from '../types/clipboard'

/** Defaults for every setting. */
export const DEFAULT_SETTINGS: UserSettings = {
  theme_mode: 'system',
  dark_background_opacity: 0.7,
  light_background_opacity: 0.7,
  enable_smart_actions: true,
  enable_ui_polish: true,
  enable_dynamic_tray_icon: true,
  max_history_size: 50,
  custom_kaomojis: [],
  ui_scale: 1,
  auto_delete_interval: 0,
  auto_delete_unit: 'hours',
  always_on_top: true,
  keep_open_after_picker_paste: true,
  start_at_login: null,
  keep_formatting_on_paste: true,
  tell_clipsync_about_pastes: true,
  clipsync_command: '',
  show_clipsync_activity: true,
  clipsync_linked: false,
}
