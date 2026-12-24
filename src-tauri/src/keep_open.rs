//! Pasting from the emoji, symbol and kaomoji pickers without closing the popup.
//!
//! A paste is a synthetic Ctrl+V, and keys go to the window that has keyboard focus. The
//! ordinary paste hides the popup so GNOME hands focus back to the app underneath. Here the
//! popup stays on screen instead: focus is moved to the saved target window, the keys are sent,
//! and focus is moved back to the popup. Both moves go through the window-calls extension,
//! which activates windows from inside GNOME Shell, so Mutter shows no "is ready" notice.
//!
//! While focus is away, [`KEEP_OPEN_PASTE_IN_PROGRESS`](crate) (passed in as `guard`) stops the
//! focus-loss handler from hiding the popup.
//!
//! The sequence only starts when it can work: a saved target that is not the popup, and the
//! popup's own window id. Otherwise the caller falls back to the ordinary paste. Once keys may
//! have been sent there is no fallback, so an emoji is never pasted twice.

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// How long to wait for a focus move to be reported.
pub const FOCUS_TIMEOUT: Duration = Duration::from_millis(400);
const POLL: Duration = Duration::from_millis(10);
/// After the target reports focus, before the keys: lets the client take the keyboard.
const BEFORE_KEYS: Duration = Duration::from_millis(60);
/// After the keys, before focus moves back: lets the target handle Ctrl+V first.
const AFTER_KEYS: Duration = Duration::from_millis(80);
/// After the popup has focus again, before the guard drops: the focus-out event of the popup
/// is handled on the main thread and must still find the guard set.
const GUARD_GRACE: Duration = Duration::from_millis(50);

/// What the sequence needs from the desktop. A trait so tests can run it without one.
pub trait Desk {
    /// The window the paste is for (0: none saved).
    fn target(&mut self) -> u64;
    /// The popup's own window id.
    fn popup(&mut self) -> Option<u64>;
    fn focused(&mut self) -> Option<u64>;
    fn activate(&mut self, window: u64) -> Result<(), String>;
    fn send_paste(&mut self, shift: bool) -> Result<(), String>;
    fn sleep(&mut self, duration: Duration);
}

/// How a keep-open paste ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Pasted, and the popup has focus again.
    Pasted,
    /// Pasted, but the popup did not get focus back (it is still on screen; a click focuses it).
    PastedPopupUnfocused,
    /// Nothing was done; use the ordinary paste.
    NotPossible(&'static str),
}

/// Clears the guard however the sequence ends.
struct Guard<'a>(&'a AtomicBool);

impl Drop for Guard<'_> {
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

fn wait_for_focus(desk: &mut impl Desk, window: u64) -> bool {
    let start = Instant::now();
    loop {
        if desk.focused() == Some(window) {
            return true;
        }
        if start.elapsed() >= FOCUS_TIMEOUT {
            return false;
        }
        desk.sleep(POLL);
    }
}

/// Pastes into the saved target window and gives focus back to the popup.
pub fn paste(desk: &mut impl Desk, guard: &AtomicBool, shift: bool) -> Result<Outcome, String> {
    let target = desk.target();
    if target == 0 {
        return Ok(Outcome::NotPossible("no saved target window"));
    }
    let Some(popup) = desk.popup() else {
        return Ok(Outcome::NotPossible("popup window not found"));
    };
    if popup == target {
        return Ok(Outcome::NotPossible("the saved target is the popup"));
    }

    guard.store(true, Ordering::SeqCst);
    let _guard = Guard(guard);

    if let Err(error) = desk.activate(target) {
        eprintln!("[KeepOpen] activating the target failed: {error}");
        let _ = desk.activate(popup);
        return Ok(Outcome::NotPossible("could not activate the target"));
    }
    if !wait_for_focus(desk, target) {
        // The keys must not go to the popup or to some other window.
        let _ = desk.activate(popup);
        wait_for_focus(desk, popup);
        return Ok(Outcome::NotPossible("the target did not get focus"));
    }
    desk.sleep(BEFORE_KEYS);

    desk.send_paste(shift)?;
    desk.sleep(AFTER_KEYS);

    if let Err(error) = desk.activate(popup) {
        eprintln!("[KeepOpen] giving focus back to the popup failed: {error}");
        return Ok(Outcome::PastedPopupUnfocused);
    }
    let back = wait_for_focus(desk, popup);
    desk.sleep(GUARD_GRACE);
    Ok(if back {
        Outcome::Pasted
    } else {
        Outcome::PastedPopupUnfocused
    })
}

/// The real desktop: window-calls for windows, the app's virtual keyboard for keys.
pub struct SystemDesk;

impl Desk for SystemDesk {
    fn target(&mut self) -> u64 {
        crate::focus_manager::wayland_get_saved_window_id()
    }
    fn popup(&mut self) -> Option<u64> {
        crate::focus_manager::wayland_get_clipboard_window_id().ok()
    }
    fn focused(&mut self) -> Option<u64> {
        crate::focus_manager::wayland_focused_window_id()
    }
    fn activate(&mut self, window: u64) -> Result<(), String> {
        crate::focus_manager::wayland_activate_window_id(window)
    }
    fn send_paste(&mut self, shift: bool) -> Result<(), String> {
        crate::input_simulator::simulate_paste_keystroke(shift)
    }
    fn sleep(&mut self, duration: Duration) {
        std::thread::sleep(duration);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TARGET: u64 = 11;
    const POPUP: u64 = 22;

    /// A desktop where `activate` moves focus after `lag` polls (never, if `None`).
    struct Fake<'a> {
        guard: &'a AtomicBool,
        target: u64,
        popup: Option<u64>,
        focus: Option<u64>,
        pending: Option<(u64, u32)>,
        lag: Option<u32>,
        refuse: Vec<u64>,
        paste_fails: bool,
        log: Vec<String>,
        slept: Duration,
    }

    impl<'a> Fake<'a> {
        fn new(guard: &'a AtomicBool) -> Self {
            Self {
                guard,
                target: TARGET,
                popup: Some(POPUP),
                focus: Some(POPUP),
                pending: None,
                lag: Some(2),
                refuse: vec![],
                paste_fails: false,
                log: vec![],
                slept: Duration::ZERO,
            }
        }
    }

    impl Desk for Fake<'_> {
        fn target(&mut self) -> u64 {
            self.target
        }
        fn popup(&mut self) -> Option<u64> {
            self.popup
        }
        fn focused(&mut self) -> Option<u64> {
            if let Some((window, left)) = self.pending {
                if left == 0 {
                    self.focus = Some(window);
                    self.pending = None;
                } else {
                    self.pending = Some((window, left - 1));
                }
            }
            self.focus
        }
        fn activate(&mut self, window: u64) -> Result<(), String> {
            self.log.push(format!(
                "activate {window} guard={}",
                self.guard.load(Ordering::SeqCst)
            ));
            if self.refuse.contains(&window) {
                return Err("refused".into());
            }
            if let Some(lag) = self.lag {
                self.pending = Some((window, lag));
            }
            Ok(())
        }
        fn send_paste(&mut self, shift: bool) -> Result<(), String> {
            self.log
                .push(format!("paste shift={shift} focus={:?}", self.focus));
            if self.paste_fails {
                Err("uinput broke".into())
            } else {
                Ok(())
            }
        }
        fn sleep(&mut self, duration: Duration) {
            self.slept += duration;
            // Real time must pass for the focus timeout.
            std::thread::sleep(duration.min(Duration::from_millis(1)));
        }
    }

    #[test]
    fn hands_focus_to_the_target_pastes_and_takes_it_back() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        assert_eq!(paste(&mut desk, &guard, false), Ok(Outcome::Pasted));
        assert_eq!(
            desk.log,
            [
                "activate 11 guard=true",
                "paste shift=false focus=Some(11)",
                "activate 22 guard=true"
            ]
        );
        assert_eq!(desk.focus, Some(POPUP));
        assert!(!guard.load(Ordering::SeqCst), "guard cleared at the end");
    }

    #[test]
    fn shift_is_passed_on_for_terminals() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        paste(&mut desk, &guard, true).unwrap();
        assert_eq!(desk.log[1], "paste shift=true focus=Some(11)");
    }

    #[test]
    fn no_saved_target_does_nothing_so_the_caller_falls_back() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.target = 0;
        assert!(matches!(
            paste(&mut desk, &guard, false),
            Ok(Outcome::NotPossible(_))
        ));
        assert!(desk.log.is_empty());
        assert!(!guard.load(Ordering::SeqCst));
    }

    #[test]
    fn unknown_popup_or_popup_as_target_does_nothing() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.popup = None;
        assert!(matches!(
            paste(&mut desk, &guard, false),
            Ok(Outcome::NotPossible(_))
        ));
        let mut desk = Fake::new(&guard);
        desk.target = POPUP;
        assert!(matches!(
            paste(&mut desk, &guard, false),
            Ok(Outcome::NotPossible(_))
        ));
        assert!(desk.log.is_empty());
    }

    #[test]
    fn keys_are_never_sent_when_the_target_does_not_get_focus() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.lag = None; // activation is accepted but focus never moves
        let started = Instant::now();
        assert!(matches!(
            paste(&mut desk, &guard, false),
            Ok(Outcome::NotPossible(_))
        ));
        assert!(started.elapsed() >= FOCUS_TIMEOUT);
        assert!(desk.log.iter().all(|line| !line.starts_with("paste")));
        assert!(!guard.load(Ordering::SeqCst));
    }

    #[test]
    fn a_refused_activation_falls_back_without_keys() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.refuse = vec![TARGET];
        assert!(matches!(
            paste(&mut desk, &guard, false),
            Ok(Outcome::NotPossible(_))
        ));
        assert!(desk.log.iter().all(|line| !line.starts_with("paste")));
    }

    #[test]
    fn a_failed_key_write_is_an_error_not_a_fallback() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.paste_fails = true;
        assert!(paste(&mut desk, &guard, false).is_err());
        assert!(!guard.load(Ordering::SeqCst), "guard cleared on error too");
    }

    #[test]
    fn popup_that_cannot_take_focus_back_still_counts_as_pasted() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.refuse = vec![POPUP];
        assert_eq!(
            paste(&mut desk, &guard, false),
            Ok(Outcome::PastedPopupUnfocused)
        );
        assert!(!guard.load(Ordering::SeqCst));
    }

    #[test]
    fn waits_between_focus_and_keys_and_after_the_keys() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.lag = Some(0);
        paste(&mut desk, &guard, false).unwrap();
        assert!(desk.slept >= BEFORE_KEYS + AFTER_KEYS + GUARD_GRACE);
    }
}
