//! `ShowGate`: holds a second-instance show back until the frontend has painted the asked-for
//! tab (`notify_tab_applied`), with a timeout so the popup never stays hidden.

use crate::*;

/// How long a deferred window show waits for the frontend to confirm it painted the
/// requested tab. The popup must never stay hidden if the webview never answers, so
/// after this timeout the window is shown anyway (the old tab may then flash briefly,
/// which only happens if the frontend is wedged or still loading).
pub(crate) const SHOW_TAB_CONFIRM_TIMEOUT: Duration = Duration::from_millis(300);

/// Coordinates a single deferred show of the main window with the frontend.
///
/// The second-instance handler emits `switch-tab` and then has to wait: showing the
/// window immediately makes the compositor present the frame WebKit already painted
/// (the old tab), and the new tab only appears one or more frames later. So the show
/// is armed here, the event is emitted, and the window is shown by the waiting thread
/// once the frontend calls `notify_tab_applied` (or the timeout fires).
pub(crate) struct ShowGate {
    generation: u64,
    pending: Option<(u64, std::sync::mpsc::Sender<()>)>,
}

impl ShowGate {
    const fn new() -> Self {
        Self {
            generation: 0,
            pending: None,
        }
    }

    /// Arms a new deferred show and returns its generation and confirmation receiver.
    pub(crate) fn arm(&mut self) -> (u64, std::sync::mpsc::Receiver<()>) {
        self.generation += 1;
        let (tx, rx) = std::sync::mpsc::channel();
        self.pending = Some((self.generation, tx));
        (self.generation, rx)
    }

    /// The frontend says the requested tab is on screen; wake the waiting show.
    pub(crate) fn confirm(&mut self) -> bool {
        match self.pending.take() {
            Some((_generation, tx)) => tx.send(()).is_ok(),
            None => false,
        }
    }

    /// Called by the waiting thread: true when `generation` is still the newest request
    /// (and therefore owns the show), false when a newer request superseded it.
    pub(crate) fn finish(&mut self, generation: u64) -> bool {
        if self.generation == generation {
            self.pending = None;
            true
        } else {
            false
        }
    }
}

/// The one gate shared by the second-instance handler and `notify_tab_applied`.
pub(crate) static SHOW_GATE: std::sync::Mutex<ShowGate> = std::sync::Mutex::new(ShowGate::new());

#[cfg(test)]
mod show_gate_tests {
    use super::ShowGate;
    use std::time::Duration;

    /// The normal path: the frontend confirms the tab and the waiting show is released.
    #[test]
    fn confirmation_releases_the_waiting_show() {
        let mut gate = ShowGate::new();
        let (generation, receiver) = gate.arm();

        assert!(gate.confirm());
        assert!(receiver.recv_timeout(Duration::from_millis(100)).is_ok());
        assert!(gate.finish(generation));
    }

    /// If the frontend never confirms, the timeout still lets the show proceed (the
    /// popup must never be left hidden).
    #[test]
    fn timeout_still_allows_the_show() {
        let mut gate = ShowGate::new();
        let (generation, receiver) = gate.arm();

        assert!(receiver.recv_timeout(Duration::from_millis(5)).is_err());
        assert!(gate.finish(generation));
    }

    /// The requested tab can already be the active tab (e.g. Super+. pressed twice on
    /// the emoji tab). The frontend confirms from the event handler whether or not the
    /// tab changed, and the gate must release immediately instead of waiting for the
    /// timeout. The backend has no "did it change" condition, so a confirmation is
    /// always accepted.
    #[test]
    fn confirmation_releases_even_when_the_tab_did_not_change() {
        let mut gate = ShowGate::new();
        let (generation, receiver) = gate.arm();

        // The frontend always calls notify_tab_applied from its switch-tab handler.
        assert!(gate.confirm());
        assert!(receiver.recv_timeout(Duration::from_millis(100)).is_ok());
        assert!(gate.finish(generation));

        // A duplicate confirmation is a harmless no-op.
        assert!(!gate.confirm());
    }

    /// A newer tab request supersedes an older pending show; only the newest request
    /// shows the window, so two triggers cannot present two different tabs.
    #[test]
    fn a_newer_request_supersedes_the_older_show() {
        let mut gate = ShowGate::new();
        let (first, first_receiver) = gate.arm();
        let (second, second_receiver) = gate.arm();

        // The superseded show's sender was dropped, so its wait ends without confirming.
        assert!(first_receiver
            .recv_timeout(Duration::from_millis(5))
            .is_err());
        assert!(!gate.finish(first));

        // The newest request still owns (and performs) the show.
        assert!(gate.confirm());
        assert!(second_receiver
            .recv_timeout(Duration::from_millis(100))
            .is_ok());
        assert!(gate.finish(second));

        // Nothing is left pending afterwards.
        assert!(!gate.confirm());
    }
}
