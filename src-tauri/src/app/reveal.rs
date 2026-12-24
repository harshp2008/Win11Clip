//! The popup never shows the tab it had before it was hidden (the tab flash, GitHub issue 5).
//!
//! A hidden GTK window does not draw, and WebKit does not render a hidden page. When the popup
//! is shown again, GTK's first frame shows the web view's last picture, from before the hide:
//! the old tab. The new tab (already applied by `ShowGate` before the show) only arrives with
//! WebKit's next frame. spawn-at, which Super+V goes through, turns off GNOME's map animation
//! (that fade hid it in tests without spawn-at), so the old tab was on screen for 2 to 6 frames
//! (measured in the nested shell, `tab_first_frame`; the same on 0.7.6).
//!
//! So the window's content is made transparent when the popup is unmapped. When it is mapped
//! again, it stays transparent until the page says it has painted a frame since the map
//! (`popup_painted`, sent after two animation frames), or after [`REVEAL_FALLBACK`]. The first
//! frame anyone can see is then the asked-for tab. Only the `main` window, only on Linux.

use crate::*;

/// The longest the popup stays transparent after it is mapped, if the page never answers.
pub(crate) const REVEAL_FALLBACK: Duration = Duration::from_millis(300);

/// Which map a reveal belongs to. A fallback started by one map must not act after the window
/// was unmapped (or mapped again): the background start maps the popup for a moment and hides
/// it, and that map's fallback used to make the hidden content visible, so the first Super+V
/// after login showed the old picture (Win11Clip B41, found by the real-session test).
#[derive(Debug, Default)]
pub(crate) struct RevealState {
    generation: u64,
    mapped: bool,
}

impl RevealState {
    /// The window was mapped: returns this map's generation, for its fallback.
    pub(crate) fn on_map(&mut self) -> u64 {
        self.generation += 1;
        self.mapped = true;
        self.generation
    }

    pub(crate) fn on_unmap(&mut self) {
        self.generation += 1;
        self.mapped = false;
    }

    /// The fallback of the map `generation` may show the content: only if that map is current.
    pub(crate) fn fallback_may_show(&self, generation: u64) -> bool {
        self.mapped && self.generation == generation
    }

    /// The page's "painted" may show the content: only while the window is mapped.
    pub(crate) fn painted_may_show(&self) -> bool {
        self.mapped
    }
}

static STATE: std::sync::Mutex<RevealState> = std::sync::Mutex::new(RevealState {
    generation: 0,
    mapped: false,
});

fn state() -> std::sync::MutexGuard<'static, RevealState> {
    STATE.lock().unwrap_or_else(|e| e.into_inner())
}

#[cfg(target_os = "linux")]
fn set_content_opacity(window: &WebviewWindow, opacity: f64, why: &str) {
    use gtk::prelude::*;
    if let Ok(gtk_window) = window.gtk_window() {
        if let Some(child) = gtk_window.child() {
            if (child.opacity() - opacity).abs() > f64::EPSILON {
                child.set_opacity(opacity);
                show_debug::log("reveal", &format!("content opacity {opacity} ({why})"));
            }
        }
    }
}

/// Connects the unmap and map handlers to the popup. Call once, from `setup`.
#[cfg(target_os = "linux")]
pub(crate) fn install(window: &WebviewWindow) {
    use gtk::prelude::*;
    let Ok(gtk_window) = window.gtk_window() else {
        return;
    };
    let on_unmap = window.clone();
    gtk_window.connect_unmap(move |_| {
        state().on_unmap();
        set_content_opacity(&on_unmap, 0.0, "unmapped");
    });
    let on_map = window.clone();
    gtk_window.connect_map(move |_| {
        let generation = state().on_map();
        show_debug::log("reveal", "mapped");
        let window = on_map.clone();
        gtk::glib::timeout_add_local_once(REVEAL_FALLBACK, move || {
            if state().fallback_may_show(generation) {
                set_content_opacity(&window, 1.0, "fallback");
            }
        });
    });
}

#[cfg(not(target_os = "linux"))]
pub(crate) fn install(_window: &WebviewWindow) {}

/// The page has painted since the popup was mapped: make its content visible. A sync command,
/// so it runs on the main thread, where GTK must be called.
#[tauri::command]
pub(crate) fn popup_painted(app: AppHandle) {
    #[cfg(target_os = "linux")]
    if let Some(window) = app.get_webview_window("main") {
        let may_show = state().painted_may_show();
        show_debug::log("reveal", &format!("page painted (mapped={may_show})"));
        if may_show {
            set_content_opacity(&window, 1.0, "page painted");
        }
    }
    #[cfg(not(target_os = "linux"))]
    let _ = app;
}

#[cfg(test)]
mod tests {
    use super::RevealState;

    #[test]
    fn a_fallback_does_not_act_after_its_map_ended() {
        // The background start: mapped for a moment, hidden before its fallback is due.
        let mut s = RevealState::default();
        let start = s.on_map();
        s.on_unmap();
        assert!(
            !s.fallback_may_show(start),
            "hidden: the content must stay transparent"
        );
        // Super+V: a new map. The old fallback must not cut this map's wait short.
        let show = s.on_map();
        assert!(!s.fallback_may_show(start));
        assert!(s.fallback_may_show(show));
    }

    #[test]
    fn painted_only_counts_while_mapped() {
        let mut s = RevealState::default();
        assert!(!s.painted_may_show());
        s.on_map();
        assert!(s.painted_may_show());
        s.on_unmap();
        assert!(!s.painted_may_show());
    }
}
