//! Pasting from the emoji, symbol and kaomoji pickers without closing the popup.
//!
//! A paste is a synthetic Ctrl+V, and keys go to the window that has keyboard focus. The
//! ordinary paste hides the popup so GNOME hands focus back to the app underneath. Here the
//! popup stays on screen instead: focus is moved to the saved target window, the keys are sent,
//! and focus is moved back to the popup. Both moves go through the window-calls extension,
//! which activates windows from inside GNOME Shell, so Mutter shows no "is ready" notice.
//!
//! Picks wait in a [`PickQueue`] and one worker ([`drain`]) pastes them in order. Picks that
//! arrive while a handoff is in flight are merged into the next paste (one clipboard write, one
//! Ctrl+V), so fast clicking does not start a focus round-trip per click.
//!
//! A click on the popup while focus is with the target gives focus back to the popup (that is
//! how the click reaches the emoji grid). Before Win11Clip B34 that made the target "not get
//! focus", and the caller fell back to the ordinary paste, which hides the popup: fast clicks
//! closed the picker. Now such an [`Outcome::Interrupted`] attempt sent no keys to the target, so
//! the worker waits until the clicks pause and tries again; it never falls back to closing.
//! If the keys themselves reached the popup (the click landed between the last focus check and
//! the keys), the popup reports it ([`Desk::popup_got_keys`]) and the attempt counts as
//! interrupted too, so nothing is lost and nothing is pasted twice.
//!
//! While the worker runs, [`KEEP_OPEN_PASTE_IN_PROGRESS`](crate) (passed in as `guard`) stops
//! the focus-loss handler from hiding the popup.
//!
//! The sequence only starts when it can work: a saved target that is not the popup, and the
//! popup's own window id. Otherwise ([`Outcome::NotPossible`]) the worker runs the ordinary
//! paste, which closes the popup: with no target window there is nowhere else to paste.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long to wait for a focus move to be reported.
pub const FOCUS_TIMEOUT: Duration = Duration::from_millis(400);
const POLL: Duration = Duration::from_millis(10);
/// After the target reports focus, before the keys: lets the client take the keyboard.
const BEFORE_KEYS: Duration = Duration::from_millis(60);
/// After the keys, before focus moves back: lets the target handle Ctrl+V first (and the
/// popup report keys that reached it instead).
const AFTER_KEYS: Duration = Duration::from_millis(80);
/// After the popup has focus again, before the guard drops: the focus-out event of the popup
/// is handled on the main thread and must still find the guard set.
const GUARD_GRACE: Duration = Duration::from_millis(50);
/// After an interrupted attempt, the next one waits until no pick has arrived for this long:
/// while the user keeps clicking, every handoff would be interrupted again.
pub const QUIET: Duration = Duration::from_millis(150);
/// Attempts per paste before it is given up (the text stays on the clipboard, the popup open).
/// Waiting for [`QUIET`] means a burst of clicks does not use them up.
pub const MAX_ATTEMPTS: u32 = 6;
/// How often to ask for the popup's window id before deciding it cannot be found.
const POPUP_LOOKUPS: u32 = 3;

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
    /// True when the popup received the paste keys since the last call (and clears that).
    fn popup_got_keys(&mut self) -> bool;
    /// Puts `text` on the clipboard for the next Ctrl+V.
    fn write_clipboard(&mut self, text: &str) -> Result<(), String>;
    /// The ordinary paste (hides the popup), for when the sequence cannot work at all.
    fn ordinary_paste(&mut self, shift: bool);
    /// A paste was given up: `text` is on the clipboard, the popup stays open.
    fn gave_up(&mut self, text: &str, why: &str);
}

/// How one keep-open attempt ended.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Pasted, and the popup has focus again.
    Pasted,
    /// Pasted, but the popup did not get focus back (it is still on screen; a click focuses it).
    PastedPopupUnfocused,
    /// Nothing reached the target (focus came back to the popup, or never left); try again.
    Interrupted(&'static str),
    /// The sequence cannot work here; nothing was done.
    NotPossible(&'static str),
}

/// One pick from a picker: the text and whether Shift was held (terminals).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pick {
    pub text: String,
    pub shift: bool,
}

#[derive(Default)]
struct QueueState {
    picks: VecDeque<Pick>,
    running: bool,
    last_push: Option<Instant>,
}

/// Picks waiting to be pasted, in click order, and whether a worker is draining them.
pub struct PickQueue {
    state: Mutex<Option<QueueState>>,
}

impl Default for PickQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl PickQueue {
    /// An empty queue with no worker.
    pub const fn new() -> Self {
        Self {
            state: Mutex::new(None),
        }
    }

    fn with<T>(&self, f: impl FnOnce(&mut QueueState) -> T) -> T {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        f(guard.get_or_insert_with(QueueState::default))
    }

    /// Adds a pick. True when no worker is running: the caller must start one ([`drain`]).
    pub fn push(&self, pick: Pick) -> bool {
        self.with(|s| {
            s.picks.push_back(pick);
            s.last_push = Some(Instant::now());
            !std::mem::replace(&mut s.running, true)
        })
    }

    /// The leading picks that share the first one's Shift state, merged. None when the queue is
    /// empty, and then the worker counts as stopped (in the same lock, so no pick is stranded).
    fn next_batch(&self) -> Option<Pick> {
        self.with(|s| {
            let Some(first) = s.picks.pop_front() else {
                s.running = false;
                return None;
            };
            let mut batch = first;
            while s.picks.front().is_some_and(|p| p.shift == batch.shift) {
                batch.text += &s.picks.pop_front().unwrap().text;
            }
            Some(batch)
        })
    }

    /// Picks with this Shift state that arrived since the batch was taken, merged ("" if none).
    fn more(&self, shift: bool) -> String {
        self.with(|s| {
            let mut text = String::new();
            while s.picks.front().is_some_and(|p| p.shift == shift) {
                text += &s.picks.pop_front().unwrap().text;
            }
            text
        })
    }

    fn quiet_for(&self) -> Duration {
        self.with(|s| s.last_push.map_or(Duration::MAX, |t| t.elapsed()))
    }

    /// Whether a worker is draining the queue now.
    pub fn is_running(&self) -> bool {
        self.with(|s| s.running)
    }
}

/// Clears the guard however the worker ends.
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

fn find_popup(desk: &mut impl Desk) -> Option<u64> {
    for attempt in 0..POPUP_LOOKUPS {
        if let Some(id) = desk.popup() {
            return Some(id);
        }
        if attempt + 1 < POPUP_LOOKUPS {
            desk.sleep(Duration::from_millis(30));
        }
    }
    None
}

/// One attempt: focus to the target, Ctrl+V, focus back to the popup. The text must already be
/// on the clipboard. Keys are only sent while the target has focus.
pub fn paste_once(desk: &mut impl Desk, shift: bool) -> Result<Outcome, String> {
    let target = desk.target();
    if target == 0 {
        return Ok(Outcome::NotPossible("no saved target window"));
    }
    let Some(popup) = find_popup(desk) else {
        return Ok(Outcome::NotPossible("popup window not found"));
    };
    if popup == target {
        return Ok(Outcome::NotPossible("the saved target is the popup"));
    }

    if let Err(error) = desk.activate(target) {
        eprintln!("[KeepOpen] activating the target failed: {error}");
        let _ = desk.activate(popup);
        return Ok(Outcome::Interrupted("could not activate the target"));
    }
    if !wait_for_focus(desk, target) {
        // A click on the popup took focus back, or the target is slow. No keys were sent.
        if desk.focused() != Some(popup) {
            let _ = desk.activate(popup);
            wait_for_focus(desk, popup);
        }
        return Ok(Outcome::Interrupted("the target did not get focus"));
    }
    desk.sleep(BEFORE_KEYS);
    if desk.focused() != Some(target) {
        // A click on the popup during the wait. The keys must not go to the popup.
        if desk.focused() != Some(popup) {
            let _ = desk.activate(popup);
            wait_for_focus(desk, popup);
        }
        return Ok(Outcome::Interrupted("focus moved before the keys"));
    }

    desk.popup_got_keys(); // forget anything older than these keys
    desk.send_paste(shift)?;
    desk.sleep(AFTER_KEYS);
    if desk.popup_got_keys() {
        // A click moved focus to the popup just before the keys: the popup has them, not the
        // target (one window gets a key press). The popup already has focus.
        return Ok(Outcome::Interrupted("the keys reached the popup"));
    }

    if let Err(error) = desk.activate(popup) {
        eprintln!("[KeepOpen] giving focus back to the popup failed: {error}");
        return Ok(Outcome::PastedPopupUnfocused);
    }
    Ok(if wait_for_focus(desk, popup) {
        Outcome::Pasted
    } else {
        Outcome::PastedPopupUnfocused
    })
}

/// The worker: pastes every queued pick, in order, until the queue is empty. Start it when
/// [`PickQueue::push`] returns true; only one runs at a time.
pub fn drain(desk: &mut impl Desk, queue: &PickQueue, guard: &AtomicBool) {
    guard.store(true, Ordering::SeqCst);
    let _guard = Guard(guard);
    // After an interruption the user is probably still clicking: wait for a pause first.
    let mut interrupted = false;

    while let Some(Pick { mut text, shift }) = queue.next_batch() {
        if let Err(error) = desk.write_clipboard(&text) {
            desk.gave_up(&text, &format!("could not write the clipboard: {error}"));
            continue;
        }
        let mut attempts = 0;
        loop {
            if interrupted {
                while queue.quiet_for() < QUIET {
                    desk.sleep(POLL);
                }
                let more = queue.more(shift);
                if !more.is_empty() {
                    text += &more;
                    if let Err(error) = desk.write_clipboard(&text) {
                        desk.gave_up(&text, &format!("could not write the clipboard: {error}"));
                        break;
                    }
                }
            }
            attempts += 1;
            match paste_once(desk, shift) {
                Ok(outcome @ (Outcome::Pasted | Outcome::PastedPopupUnfocused)) => {
                    eprintln!(
                        "[KeepOpen] {outcome:?} ({} chars, attempt {attempts})",
                        text.chars().count()
                    );
                    interrupted = false;
                    break;
                }
                Ok(Outcome::NotPossible(why)) => {
                    eprintln!("[KeepOpen] NotPossible({why:?}): ordinary paste");
                    desk.ordinary_paste(shift);
                    break;
                }
                Ok(Outcome::Interrupted(why)) => {
                    eprintln!("[KeepOpen] Interrupted({why:?}), attempt {attempts}");
                    interrupted = true;
                    if attempts >= MAX_ATTEMPTS {
                        desk.gave_up(&text, why);
                        break;
                    }
                }
                Err(error) => {
                    desk.gave_up(&text, &error);
                    break;
                }
            }
        }
    }
    desk.sleep(GUARD_GRACE);
}

/// Set by the popup when it received the paste keys during a keep-open paste
/// ([`Desk::popup_got_keys`] of the real desktop reads and clears it).
pub static KEYS_REACHED_POPUP: AtomicBool = AtomicBool::new(false);

/// The window and key parts of the real desktop: window-calls for windows, the app's virtual
/// keyboard for keys. The app adds the clipboard and the ordinary paste.
pub mod system {
    use super::*;

    /// The window the paste is for (0: none saved).
    pub fn target() -> u64 {
        crate::focus_manager::wayland_get_saved_window_id()
    }
    /// The popup's own window id.
    pub fn popup() -> Option<u64> {
        crate::focus_manager::wayland_get_clipboard_window_id().ok()
    }
    /// The window that has focus now.
    pub fn focused() -> Option<u64> {
        crate::focus_manager::wayland_focused_window_id()
    }
    /// Gives a window focus.
    pub fn activate(window: u64) -> Result<(), String> {
        crate::focus_manager::wayland_activate_window_id(window)
    }
    /// Ctrl+V (Ctrl+Shift+V with `shift`).
    pub fn send_paste(shift: bool) -> Result<(), String> {
        crate::input_simulator::simulate_paste_keystroke(shift)
    }
    /// Reads and clears [`KEYS_REACHED_POPUP`].
    pub fn popup_got_keys() -> bool {
        KEYS_REACHED_POPUP.swap(false, Ordering::SeqCst)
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
        queue: Option<&'a PickQueue>,
        target: u64,
        popup: Option<u64>,
        focus: Option<u64>,
        pending: Option<(u64, u32)>,
        lag: Option<u32>,
        refuse: Vec<u64>,
        paste_fails: bool,
        /// Activations of the target after which a "click" takes focus straight back.
        steal_on: Vec<u32>,
        /// Key sends that land on the popup instead (a click just before them).
        keys_to_popup: Vec<u32>,
        /// Picks that arrive at the n-th sleep (a user still clicking).
        arrivals: Vec<(u32, Pick)>,
        target_activations: u32,
        sends: u32,
        sleeps: u32,
        got_keys: bool,
        clipboard: String,
        /// What the target received, in order.
        pasted: Vec<String>,
        ordinary: Vec<bool>,
        given_up: Vec<String>,
        log: Vec<String>,
        slept: Duration,
    }

    impl<'a> Fake<'a> {
        fn new(guard: &'a AtomicBool) -> Self {
            Self {
                guard,
                queue: None,
                target: TARGET,
                popup: Some(POPUP),
                focus: Some(POPUP),
                pending: None,
                lag: Some(2),
                refuse: vec![],
                paste_fails: false,
                steal_on: vec![],
                keys_to_popup: vec![],
                arrivals: vec![],
                target_activations: 0,
                sends: 0,
                sleeps: 0,
                got_keys: false,
                clipboard: String::new(),
                pasted: vec![],
                ordinary: vec![],
                given_up: vec![],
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
                    if window == TARGET && self.steal_on.contains(&self.target_activations) {
                        // The user's click on the popup: focus goes straight back.
                        self.pending = Some((POPUP, 0));
                    }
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
            if window == TARGET {
                self.target_activations += 1;
            }
            if let Some(lag) = self.lag {
                self.pending = Some((window, lag));
            }
            Ok(())
        }
        fn send_paste(&mut self, shift: bool) -> Result<(), String> {
            self.sends += 1;
            self.log
                .push(format!("paste shift={shift} focus={:?}", self.focus));
            if self.paste_fails {
                return Err("uinput broke".into());
            }
            if self.keys_to_popup.contains(&self.sends) {
                self.focus = Some(POPUP);
                self.pending = None;
                self.got_keys = true;
            } else if self.focus == Some(TARGET) {
                self.pasted.push(self.clipboard.clone());
            } else {
                panic!("keys sent while {:?} has focus", self.focus);
            }
            Ok(())
        }
        fn sleep(&mut self, duration: Duration) {
            self.sleeps += 1;
            self.slept += duration;
            let now = self.sleeps;
            if let Some(queue) = self.queue {
                for (_, pick) in self.arrivals.iter().filter(|(at, _)| *at == now) {
                    queue.push(pick.clone());
                }
            }
            // Real time must pass for the focus timeout and the quiet wait.
            std::thread::sleep(duration.min(Duration::from_millis(1)));
        }
        fn popup_got_keys(&mut self) -> bool {
            std::mem::take(&mut self.got_keys)
        }
        fn write_clipboard(&mut self, text: &str) -> Result<(), String> {
            self.log.push(format!("clipboard {text}"));
            self.clipboard = text.to_string();
            Ok(())
        }
        fn ordinary_paste(&mut self, shift: bool) {
            self.ordinary.push(shift);
        }
        fn gave_up(&mut self, text: &str, _why: &str) {
            self.given_up.push(text.to_string());
        }
    }

    fn pick(text: &str) -> Pick {
        Pick {
            text: text.into(),
            shift: false,
        }
    }

    #[test]
    fn hands_focus_to_the_target_pastes_and_takes_it_back() {
        let guard = AtomicBool::new(true);
        let mut desk = Fake::new(&guard);
        assert_eq!(paste_once(&mut desk, false), Ok(Outcome::Pasted));
        assert_eq!(
            desk.log,
            [
                "activate 11 guard=true",
                "paste shift=false focus=Some(11)",
                "activate 22 guard=true"
            ]
        );
        assert_eq!(desk.focus, Some(POPUP));
    }

    #[test]
    fn shift_is_passed_on_for_terminals() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        paste_once(&mut desk, true).unwrap();
        assert_eq!(desk.log[1], "paste shift=true focus=Some(11)");
    }

    #[test]
    fn no_saved_target_does_nothing_so_the_caller_falls_back() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.target = 0;
        assert!(matches!(
            paste_once(&mut desk, false),
            Ok(Outcome::NotPossible(_))
        ));
        assert!(desk.log.is_empty());
    }

    #[test]
    fn unknown_popup_or_popup_as_target_does_nothing() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.popup = None;
        assert!(matches!(
            paste_once(&mut desk, false),
            Ok(Outcome::NotPossible(_))
        ));
        let mut desk = Fake::new(&guard);
        desk.target = POPUP;
        assert!(matches!(
            paste_once(&mut desk, false),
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
            paste_once(&mut desk, false),
            Ok(Outcome::Interrupted(_))
        ));
        assert!(started.elapsed() >= FOCUS_TIMEOUT);
        assert_eq!(desk.sends, 0);
    }

    #[test]
    fn a_refused_activation_sends_no_keys() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.refuse = vec![TARGET];
        assert!(matches!(
            paste_once(&mut desk, false),
            Ok(Outcome::Interrupted(_))
        ));
        assert_eq!(desk.sends, 0);
    }

    #[test]
    fn a_failed_key_write_is_an_error() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.paste_fails = true;
        assert!(paste_once(&mut desk, false).is_err());
    }

    #[test]
    fn popup_that_cannot_take_focus_back_still_counts_as_pasted() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.refuse = vec![POPUP];
        assert_eq!(
            paste_once(&mut desk, false),
            Ok(Outcome::PastedPopupUnfocused)
        );
    }

    #[test]
    fn waits_between_focus_and_keys_and_after_the_keys() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.lag = Some(0);
        paste_once(&mut desk, false).unwrap();
        assert!(desk.slept >= BEFORE_KEYS + AFTER_KEYS);
    }

    #[test]
    fn a_click_that_takes_focus_back_before_the_keys_interrupts_without_keys() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.steal_on = vec![1];
        assert!(matches!(
            paste_once(&mut desk, false),
            Ok(Outcome::Interrupted(_))
        ));
        assert_eq!(desk.sends, 0, "no keys while the popup has focus");
    }

    #[test]
    fn keys_that_reach_the_popup_count_as_interrupted() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.keys_to_popup = vec![1];
        assert_eq!(
            paste_once(&mut desk, false),
            Ok(Outcome::Interrupted("the keys reached the popup"))
        );
        assert!(desk.pasted.is_empty());
    }

    // -- the queue and its worker (Win11Clip B34: fast clicks closed the picker) --------------

    #[test]
    fn the_first_push_starts_a_worker_and_later_ones_do_not() {
        let queue = PickQueue::new();
        assert!(queue.push(pick("a")));
        assert!(!queue.push(pick("b")));
        assert!(queue.is_running());
    }

    #[test]
    fn queued_picks_with_the_same_shift_are_merged_in_order() {
        let queue = PickQueue::new();
        queue.push(pick("1"));
        queue.push(pick("2"));
        queue.push(Pick {
            text: "T".into(),
            shift: true,
        });
        queue.push(pick("3"));
        assert_eq!(queue.next_batch(), Some(pick("12")));
        assert_eq!(queue.next_batch().unwrap().text, "T");
        assert_eq!(queue.next_batch(), Some(pick("3")));
        assert!(queue.is_running());
        assert_eq!(queue.next_batch(), None);
        assert!(!queue.is_running(), "an empty queue stops the worker");
        assert!(queue.push(pick("4")), "the next pick starts a new one");
    }

    #[test]
    fn drain_pastes_everything_and_holds_the_guard_throughout() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("😀"));
        queue.push(pick("😃"));
        let mut desk = Fake::new(&guard);
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted, ["😀😃"]);
        assert!(desk
            .log
            .iter()
            .filter(|l| l.starts_with("activate"))
            .all(|l| l.ends_with("guard=true")));
        assert!(!guard.load(Ordering::SeqCst), "guard cleared at the end");
        assert!(!queue.is_running());
    }

    #[test]
    fn picks_arriving_during_a_handoff_are_pasted_next_never_lost() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("a"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        desk.arrivals = vec![(2, pick("b")), (3, pick("c")), (10, pick("d"))];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted.concat(), "abcd");
        assert!(
            desk.ordinary.is_empty(),
            "never the ordinary (closing) paste"
        );
        assert!(desk.given_up.is_empty());
    }

    #[test]
    fn clicks_during_the_handoff_never_fall_back_to_closing() {
        // The B34 sequence: each click on the popup takes focus back from the target.
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("1"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        desk.steal_on = vec![1, 2];
        desk.arrivals = vec![(3, pick("2")), (6, pick("3"))];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted.concat(), "123");
        assert!(desk.ordinary.is_empty(), "the popup is never closed");
        assert!(desk.given_up.is_empty());
        assert_eq!(desk.focus, Some(POPUP));
    }

    #[test]
    fn keys_that_reached_the_popup_are_sent_again_once() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("x"));
        let mut desk = Fake::new(&guard);
        desk.keys_to_popup = vec![1];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted, ["x"], "exactly once in the target");
        assert_eq!(desk.sends, 2);
    }

    #[test]
    fn a_target_that_never_takes_focus_is_given_up_with_the_popup_open() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("z"));
        let mut desk = Fake::new(&guard);
        desk.refuse = vec![TARGET];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.given_up, ["z"]);
        assert!(desk.ordinary.is_empty());
        assert_eq!(desk.sends, 0);
        assert_eq!(desk.clipboard, "z", "left on the clipboard");
    }

    #[test]
    fn without_a_target_window_the_ordinary_paste_is_used() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(Pick {
            text: "k".into(),
            shift: true,
        });
        let mut desk = Fake::new(&guard);
        desk.target = 0;
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.ordinary, [true]);
        assert_eq!(desk.clipboard, "k");
    }

    #[test]
    fn a_pick_pushed_after_the_worker_stopped_starts_a_new_one() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        assert!(queue.push(pick("a")));
        let mut desk = Fake::new(&guard);
        drain(&mut desk, &queue, &guard);
        assert!(
            queue.push(pick("b")),
            "no pick may wait for a worker that has ended"
        );
    }
}
