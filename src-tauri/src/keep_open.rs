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
/// After the target reports focus, before the keys: lets the client take the keyboard (none
/// when the target still had focus from the pick before).
const BEFORE_KEYS: Duration = Duration::from_millis(15);
/// After the keys: if the target still has focus this long after them, the shell has handed
/// them to the target (the text lands about 10 ms after the keys in the GUI tests).
const KEYS_LAND: Duration = Duration::from_millis(30);
/// After the keys, when focus moved meanwhile: how long the popup has to report that the keys
/// reached it instead. Its report comes over the page's IPC: 23 to 46 ms after the keys in the
/// GUI tests at load 4; 80 ms (round 2) was not always enough (Win11Clip B48).
const AFTER_KEYS: Duration = Duration::from_millis(150);
/// After the last paste of a burst whose keys may have reached the popup (focus moved right
/// after them), how long a late "the keys reached the popup" report is still waited for
/// before focus goes back. A report that comes later than [`AFTER_KEYS`] used to lose the pick
/// (Win11Clip B48: the first of ten picks missing).
const LATE_REPORT: Duration = Duration::from_millis(200);
/// After the popup has focus again, before the guard drops: the focus-out event of the popup
/// is handled on the main thread and must still find the guard set.
const GUARD_GRACE: Duration = Duration::from_millis(50);
/// After an interrupted attempt, the next one waits until no pick has arrived for this long, so
/// the click that interrupted it (its pick comes a moment later) is pasted with it. It was
/// 150 ms (round 2): with clicks closer than that the whole burst waited for the last click
/// and then came at once (Win11Clip B46).
pub const QUIET: Duration = Duration::from_millis(40);
/// Attempts in a row, with no new pick in between, before a paste is given up (the text stays
/// on the clipboard, the popup open). A pick that arrives starts the count again, so a long
/// burst of clicks never uses them up.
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

/// Why an attempt stopped before its keys when the paste before turned out to be lost: the
/// popup's report that it got those keys came late (Win11Clip B48).
const LATE: &str = "the keys of the paste before reached the popup";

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

    /// Whether a pick came after `since` (a click on the popup: it also took focus back).
    fn pushed_since(&self, since: Instant) -> bool {
        self.with(|s| s.last_push.is_some_and(|t| t > since))
    }

    fn quiet_for(&self) -> Duration {
        self.with(|s| s.last_push.map_or(Duration::MAX, |t| t.elapsed()))
    }

    /// Puts a pick back at the front (a paste whose keys turned out to have reached the popup).
    fn push_front(&self, pick: Pick) {
        self.with(|s| s.picks.push_front(pick));
    }

    /// Whether picks are waiting.
    fn has_picks(&self) -> bool {
        self.with(|s| !s.picks.is_empty())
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

/// One timing line per step of a pick paste, only with `W11C_SHOW_DEBUG=1` (the GUI tests line
/// them up with the shell's clicks: same clock).
pub fn trace(event: &str) {
    if crate::show_debug::enabled() {
        eprintln!(
            "[W11C_PICK] {event} (mono={:.1} ms)",
            crate::show_debug::monotonic_ms()
        );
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

/// [`wait_for_focus`] for the target, but a pick that arrives meanwhile (a click on the popup,
/// which took focus back) ends the wait at once instead of after [`FOCUS_TIMEOUT`].
fn wait_for_target(desk: &mut impl Desk, target: u64, queue: &PickQueue, since: Instant) -> bool {
    let start = Instant::now();
    loop {
        if desk.focused() == Some(target) {
            return true;
        }
        if start.elapsed() >= FOCUS_TIMEOUT || queue.pushed_since(since) {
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
    match paste_keys(desk, shift, false, false, &PickQueue::new())? {
        (Outcome::Pasted, Some(popup), _) => Ok(give_back(desk, popup)),
        (outcome, _, _) => Ok(outcome),
    }
}

/// Focus back to the popup after a paste.
fn give_back(desk: &mut impl Desk, popup: u64) -> Outcome {
    trace("activate popup");
    if let Err(error) = desk.activate(popup) {
        eprintln!("[KeepOpen] giving focus back to the popup failed: {error}");
        return Outcome::PastedPopupUnfocused;
    }
    let back = wait_for_focus(desk, popup);
    trace("popup focused");
    if back {
        Outcome::Pasted
    } else {
        Outcome::PastedPopupUnfocused
    }
}

/// Focus to the target and Ctrl+V; focus stays with the target. `Pasted` comes with the popup's
/// id (for [`give_back`]) and whether it is unsure (focus moved right after the keys and the
/// popup has not said it got them: its report may still come). `target_kept`: the pick before
/// left the target focused, so ask first and skip the activation and its wait if it still has
/// focus. `unsure`: the paste before is unsure, so a report found just before the keys is its
/// late report (`Interrupted(LATE)`); otherwise an old report is forgotten.
fn paste_keys(
    desk: &mut impl Desk,
    shift: bool,
    target_kept: bool,
    unsure: bool,
    queue: &PickQueue,
) -> Result<(Outcome, Option<u64>, bool), String> {
    let target = desk.target();
    if target == 0 {
        return Ok((Outcome::NotPossible("no saved target window"), None, false));
    }
    let Some(popup) = find_popup(desk) else {
        return Ok((Outcome::NotPossible("popup window not found"), None, false));
    };
    if popup == target {
        return Ok((
            Outcome::NotPossible("the saved target is the popup"),
            None,
            false,
        ));
    }

    if target_kept && desk.focused() == Some(target) {
        trace("target still focused");
    } else {
        trace("activate target");
        let since = Instant::now();
        if let Err(error) = desk.activate(target) {
            eprintln!("[KeepOpen] activating the target failed: {error}");
            let _ = desk.activate(popup);
            return Ok((
                Outcome::Interrupted("could not activate the target"),
                None,
                false,
            ));
        }
        if !wait_for_target(desk, target, queue, since) {
            // A click on the popup took focus back, or the target is slow. No keys were sent.
            if desk.focused() != Some(popup) {
                let _ = desk.activate(popup);
                wait_for_focus(desk, popup);
            }
            return Ok((
                Outcome::Interrupted("the target did not get focus"),
                None,
                false,
            ));
        }
        trace("target focused");
        desk.sleep(BEFORE_KEYS);
    }
    if desk.focused() != Some(target) {
        // A click on the popup during the wait. The keys must not go to the popup.
        if desk.focused() != Some(popup) {
            let _ = desk.activate(popup);
            wait_for_focus(desk, popup);
        }
        return Ok((
            Outcome::Interrupted("focus moved before the keys"),
            None,
            false,
        ));
    }

    if desk.popup_got_keys() && unsure {
        return Ok((Outcome::Interrupted(LATE), None, false));
    }
    desk.send_paste(shift)?;
    trace("keys sent");
    desk.sleep(KEYS_LAND);
    let moved = desk.focused() != Some(target);
    if moved {
        // Focus moved (a click): the keys may have reached the popup. Wait for its report.
        desk.sleep(AFTER_KEYS.saturating_sub(KEYS_LAND));
    }
    if desk.popup_got_keys() {
        // A click moved focus to the popup just before the keys: the popup has them, not the
        // target (one window gets a key press). The popup already has focus.
        return Ok((
            Outcome::Interrupted("the keys reached the popup"),
            None,
            false,
        ));
    }
    Ok((Outcome::Pasted, Some(popup), moved))
}

/// The worker: pastes every queued pick, in order, until the queue is empty. Start it when
/// [`PickQueue::push`] returns true; only one runs at a time.
pub fn drain(desk: &mut impl Desk, queue: &PickQueue, guard: &AtomicBool) {
    guard.store(true, Ordering::SeqCst);
    let _guard = Guard(guard);
    // After an interruption the user is probably still clicking: wait for a short pause first.
    let mut interrupted = false;
    // The last paste left focus with the target, because more picks were waiting.
    let mut target_kept = false;
    // The last paste, while its keys may still turn out to have reached the popup (B48).
    let mut unsure: Option<Pick> = None;

    while let Some(Pick { mut text, shift }) = next_or_late(desk, queue, &mut unsure) {
        trace(&format!("batch of {} chars", text.chars().count()));
        if let Err(error) = desk.write_clipboard(&text) {
            desk.gave_up(&text, &format!("could not write the clipboard: {error}"));
            continue;
        }
        trace("written");
        let mut attempts = 0;
        let mut futile = 0;
        loop {
            if interrupted {
                while queue.quiet_for() < QUIET {
                    desk.sleep(POLL);
                }
                let more = queue.more(shift);
                if !more.is_empty() {
                    text += &more;
                    // The user is still clicking: not a reason to give up.
                    futile = 0;
                    if let Err(error) = desk.write_clipboard(&text) {
                        desk.gave_up(&text, &format!("could not write the clipboard: {error}"));
                        break;
                    }
                }
            }
            attempts += 1;
            futile += 1;
            match paste_keys(desk, shift, target_kept, unsure.is_some(), queue) {
                Ok((Outcome::Interrupted(LATE), _, _)) => {
                    // The paste before was lost: its keys reached the popup. It goes first.
                    let Some(lost) = unsure.take() else { continue };
                    eprintln!(
                        "[KeepOpen] the keys of the last paste reached the popup after all; \
                         pasting its {} chars again",
                        lost.text.chars().count()
                    );
                    if lost.shift != shift {
                        queue.push_front(Pick { text, shift });
                        queue.push_front(lost);
                        break;
                    }
                    text = lost.text + &text;
                    if let Err(error) = desk.write_clipboard(&text) {
                        desk.gave_up(&text, &format!("could not write the clipboard: {error}"));
                        break;
                    }
                }
                Ok((Outcome::Pasted, popup, moved)) => {
                    unsure = moved.then(|| Pick {
                        text: text.clone(),
                        shift,
                    });
                    // Focus goes back to the popup only when no pick is waiting: during a burst
                    // the next click gives the popup focus anyway, and the next paste needs
                    // the target again (Win11Clip B46).
                    let outcome = match popup {
                        Some(popup) if !queue.has_picks() && unsure.is_none() => {
                            target_kept = false;
                            give_back(desk, popup)
                        }
                        _ => {
                            target_kept = true;
                            Outcome::Pasted
                        }
                    };
                    eprintln!(
                        "[KeepOpen] {outcome:?} ({} chars, attempt {attempts})",
                        text.chars().count()
                    );
                    interrupted = false;
                    break;
                }
                Ok((Outcome::NotPossible(why), _, _)) => {
                    eprintln!("[KeepOpen] NotPossible({why:?}): ordinary paste");
                    desk.ordinary_paste(shift);
                    target_kept = false;
                    break;
                }
                Ok((Outcome::Interrupted(why), _, _)) => {
                    eprintln!("[KeepOpen] Interrupted({why:?}), attempt {attempts}");
                    interrupted = true;
                    target_kept = false;
                    if futile >= MAX_ATTEMPTS {
                        desk.gave_up(&text, why);
                        break;
                    }
                }
                Ok((other, _, _)) => {
                    eprintln!("[KeepOpen] {other:?}");
                    target_kept = false;
                    break;
                }
                Err(error) => {
                    desk.gave_up(&text, &error);
                    target_kept = false;
                    break;
                }
            }
        }
    }
    if target_kept {
        // The picks that were waiting at the last paste could not be written: focus back anyway.
        if let Some(popup) = find_popup(desk) {
            give_back(desk, popup);
        }
    }
    desk.sleep(GUARD_GRACE);
}

/// The next batch, after settling an unsure paste: a late report from the popup (its keys did
/// reach the popup) puts that paste back in front, so it is pasted again, in order. With no
/// pick waiting it waits up to [`LATE_REPORT`] for such a report (or a new pick) first; with
/// picks waiting the paste stays unsure, for [`paste_keys`] to settle.
fn next_or_late(
    desk: &mut impl Desk,
    queue: &PickQueue,
    unsure: &mut Option<Pick>,
) -> Option<Pick> {
    if let Some(pick) = unsure.take() {
        let start = Instant::now();
        loop {
            if desk.popup_got_keys() {
                eprintln!(
                    "[KeepOpen] the keys of the last paste reached the popup after all; pasting \
                     its {} chars again",
                    pick.text.chars().count()
                );
                queue.push_front(pick);
                break;
            }
            if queue.has_picks() {
                // No wait with picks waiting (it would delay every pick of a fast burst): the
                // next paste looks for the report just before its keys.
                *unsure = Some(pick);
                break;
            }
            if start.elapsed() >= LATE_REPORT {
                break;
            }
            desk.sleep(POLL);
        }
    }
    let batch = queue.next_batch();
    if batch.is_none() {
        *unsure = None;
    }
    batch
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
        /// Each click in `steal_on` also brings a pick ("1", "2", ...), as a real click does.
        pick_on_steal: bool,
        stolen: u32,
        /// A click takes focus to the popup right after the keys (they reached the target).
        steal_after_keys: bool,
        /// Key sends that land on the popup, whose report comes only after this many sleeps
        /// (later than AFTER_KEYS).
        late_keys_to_popup: Vec<u32>,
        late_report_in: Option<u32>,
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
                pick_on_steal: false,
                stolen: 0,
                steal_after_keys: false,
                late_keys_to_popup: vec![],
                late_report_in: None,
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
                        if self.pick_on_steal {
                            self.stolen += 1;
                            if let Some(queue) = self.queue {
                                queue.push(pick(&self.stolen.to_string()));
                            }
                        }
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
            if self.late_keys_to_popup.contains(&self.sends) {
                self.focus = Some(POPUP);
                self.pending = None;
                self.late_report_in = Some(3);
            } else if self.keys_to_popup.contains(&self.sends) {
                self.focus = Some(POPUP);
                self.pending = None;
                self.got_keys = true;
            } else if self.focus == Some(TARGET) {
                self.pasted.push(self.clipboard.clone());
                if self.steal_after_keys {
                    self.focus = Some(POPUP);
                    self.pending = None;
                }
            } else {
                panic!("keys sent while {:?} has focus", self.focus);
            }
            Ok(())
        }
        fn sleep(&mut self, duration: Duration) {
            self.sleeps += 1;
            self.slept += duration;
            let now = self.sleeps;
            if let Some(left) = self.late_report_in {
                if left == 0 {
                    self.got_keys = true;
                    self.late_report_in = None;
                } else {
                    self.late_report_in = Some(left - 1);
                }
            }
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
        // The target kept focus after the keys: they landed; no wait for a popup report.
        assert!(desk.slept >= BEFORE_KEYS + KEYS_LAND);
        assert!(desk.slept < BEFORE_KEYS + AFTER_KEYS);
    }

    #[test]
    fn after_the_keys_a_focus_move_waits_for_the_popup_report() {
        let guard = AtomicBool::new(false);
        let mut desk = Fake::new(&guard);
        desk.lag = Some(0);
        // A click lands right after the keys (they still reached the target).
        desk.steal_after_keys = true;
        paste_once(&mut desk, false).unwrap();
        assert!(desk.slept >= BEFORE_KEYS + AFTER_KEYS);
        assert_eq!(desk.pasted.len(), 1);
    }

    #[test]
    fn a_click_during_the_handoff_ends_the_wait_for_the_target_at_once() {
        // Round 3 trace: a click 14 ms after the activation kept the worker waiting the whole
        // FOCUS_TIMEOUT (400 ms). The pick it brings ends the wait.
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("a"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        desk.lag = None; // the target never reports focus
        desk.arrivals = vec![(1, pick("b"))];
        let started = Instant::now();
        let outcome = paste_keys(&mut desk, false, false, false, &queue)
            .unwrap()
            .0;
        assert_eq!(
            outcome,
            Outcome::Interrupted("the target did not get focus")
        );
        assert!(
            started.elapsed() < Duration::from_millis(200),
            "{:?}",
            started.elapsed()
        );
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
        desk.arrivals = vec![(2, pick("b")), (3, pick("c")), (6, pick("d"))];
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

    #[test]
    fn during_a_burst_focus_stays_with_the_target_and_goes_back_once_at_the_end() {
        // Win11Clip B46: picks waiting when a paste is done are pasted without the round trip
        // to the popup; the popup gets focus back once, when nothing waits.
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("a"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        // "b" comes while "a" is being pasted (after its keys), "c" while "b" is.
        desk.arrivals = vec![(4, pick("b")), (5, pick("c"))];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted.concat(), "abc");
        let to_popup = desk
            .log
            .iter()
            .filter(|l| l.starts_with(&format!("activate {POPUP}")))
            .count();
        assert_eq!(
            to_popup, 1,
            "focus goes back to the popup once: {:?}",
            desk.log
        );
        assert_eq!(desk.focus, Some(POPUP));
        assert!(desk.given_up.is_empty() && desk.ordinary.is_empty());
    }

    #[test]
    fn a_kept_target_is_not_activated_again() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("a"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        desk.arrivals = vec![(4, pick("b"))];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted, ["a", "b"]);
        assert_eq!(desk.target_activations, 1, "{:?}", desk.log);
    }

    #[test]
    fn a_long_burst_that_keeps_interrupting_is_never_given_up() {
        // Every handoff is interrupted by the next click for a while (more than MAX_ATTEMPTS
        // times), but each click brings a pick: nothing is given up, everything arrives in
        // order once the clicks pause.
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("0"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        // Nine clicks, each taking focus back from the target and bringing a pick.
        desk.steal_on = (1..=9).collect();
        desk.pick_on_steal = true;
        drain(&mut desk, &queue, &guard);
        assert!(desk.given_up.is_empty(), "given up: {:?}", desk.given_up);
        assert_eq!(desk.pasted.concat(), "0123456789");
        assert!(desk.ordinary.is_empty());
    }

    #[test]
    fn an_interrupted_paste_waits_only_a_short_pause() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("a"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        desk.steal_on = vec![1];
        let started = Instant::now();
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted, ["a"]);
        // The wait for a pause is real time (the queue's clock): QUIET, not round 2's 150 ms.
        assert!(
            started.elapsed() < Duration::from_millis(140),
            "{:?}",
            started.elapsed()
        );
    }

    #[test]
    fn a_late_report_from_the_popup_pastes_the_lost_pick_again() {
        // Win11Clip B48: the keys reached the popup, and its report came after the worker had
        // stopped waiting. The pick was lost; now it is pasted again, in order.
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("a"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        // The report comes 3 sleeps after the keys: after the worker's wait after them.
        desk.late_keys_to_popup = vec![1];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted, ["a"], "{:?}", desk.log);
        assert_eq!(desk.sends, 2);
        assert_eq!(desk.focus, Some(POPUP));
    }

    #[test]
    fn a_late_report_with_picks_waiting_keeps_the_order() {
        let guard = AtomicBool::new(false);
        let queue = PickQueue::new();
        queue.push(pick("a"));
        let mut desk = Fake::new(&guard);
        desk.queue = Some(&queue);
        desk.late_keys_to_popup = vec![1];
        // "b" arrives while "a"'s keys are on their way (sleep 4: after them); the report
        // for "a" comes during "b"'s handoff, before its keys.
        desk.arrivals = vec![(4, pick("b"))];
        drain(&mut desk, &queue, &guard);
        assert_eq!(desk.pasted.concat(), "ab", "{:?}", desk.log);
    }
}
