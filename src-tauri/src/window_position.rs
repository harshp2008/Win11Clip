//! Where the popup goes on Wayland, where the app cannot read the pointer position:
//! bottom centre of the first monitor.
//!
//! An older version saved the last position in `window_state.json` and restored it; the restore
//! had been commented out and nothing marked the position as changed any more, so that store was
//! removed (cleanup 2026-12-24). An existing `window_state.json` is left alone and unused.

use tauri::{Monitor, PhysicalPosition, PhysicalSize};

/// Position for the popup on Wayland: bottom centre of the first usable monitor.
/// `available_monitors` must not be empty.
pub fn resolve_window_position(
    available_monitors: &[Monitor],
    window_size: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    let target_monitor = available_monitors
        .iter()
        .find(|m| m.scale_factor() > 0.0)
        .unwrap_or(&available_monitors[0]);

    calculate_bottom_center(target_monitor, window_size)
}

/// Centred horizontally, 45 px above the monitor's bottom edge.
fn calculate_bottom_center(
    monitor: &Monitor,
    window_size: PhysicalSize<u32>,
) -> PhysicalPosition<i32> {
    const PADDING_BOTTOM: i32 = 45;

    let m_pos = monitor.position();
    let m_size = monitor.size();

    let x = m_pos.x + (m_size.width as i32 / 2) - (window_size.width as i32 / 2);
    let y = m_pos.y + m_size.height as i32 - window_size.height as i32 - PADDING_BOTTOM;

    PhysicalPosition::new(x, y)
}
