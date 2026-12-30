//! What the popup says after "Send to devices", in plain words.
//!
//! clipsync answers a `send` with its own wording (`sent`, `not connected; it will be sent after
//! reconnecting`, `paused: nothing is sent (clipsync pause off)`, ...), and a failed request
//! gives Win11Clip's own (`clipsync is not running (...)`). The popup used to show that text
//! under the row as "clipsync: sent"; since the Send flow B (hold Ctrl to send, 2026-12-30) it
//! shows [`SendOutcome::text`] in the panel's bottom notice instead, and the row's own icon
//! shows [`SendOutcome::state`]. Pure: no sockets, no clipboard.

use serde::Serialize;

use crate::clipsync_feed::View;

/// How a send ended, for the row's icon (a check, a clock, a "!").
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum SendState {
    /// clipsync took it and sent it out.
    Sent,
    /// clipsync took it but is not connected to its hub: it goes out after reconnecting.
    Later,
    /// Nothing was sent.
    Failed,
}

/// The result of "Send to devices" as the popup shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SendOutcome {
    pub state: SendState,
    /// One short sentence, such as "Sent to Pixel and Tablet" or "Not sent: clipsync is paused".
    pub text: String,
}

impl SendOutcome {
    fn new(state: SendState, text: impl Into<String>) -> Self {
        Self {
            state,
            text: text.into(),
        }
    }
}

/// The other devices a send reaches now: online, allowed by clipsync's send rules, not this
/// computer. In the feed's order (by name).
pub fn reachable_devices(view: &View) -> Vec<&str> {
    view.devices
        .iter()
        .filter(|d| d.online && d.send && Some(&d.id) != view.you.as_ref())
        .map(|d| d.name.as_str())
        .collect()
}

/// "A", "A and B", "A, B and C", "A, B and 2 more".
pub fn list_names(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => (*one).to_owned(),
        [a, b] => format!("{a} and {b}"),
        [a, b, c] => format!("{a}, {b} and {c}"),
        [a, b, rest @ ..] => format!("{a}, {b} and {} more", rest.len()),
    }
}

/// Turns the `send_item_to_devices` result (clipsync's answer, or the error on the way) and
/// the devices clipsync's feed knows into what the popup says.
pub fn describe(result: &Result<String, String>, view: &View) -> SendOutcome {
    let message = match result {
        Ok(_) => {
            let names = reachable_devices(view);
            return if names.is_empty() {
                SendOutcome::new(SendState::Sent, "Sent. No other device is online right now")
            } else {
                SendOutcome::new(SendState::Sent, format!("Sent to {}", list_names(&names)))
            };
        }
        Err(message) => message,
    };
    let raw = message.trim();
    let lower = raw.to_lowercase();
    let lower = lower.strip_prefix("clipsync: ").unwrap_or(&lower);
    let failed = |why: &str| SendOutcome::new(SendState::Failed, format!("Not sent: {why}"));
    if lower.starts_with("not connected") {
        SendOutcome::new(
            SendState::Later,
            "Not connected: it goes out when clipsync reconnects",
        )
    } else if lower.starts_with("clipsync is not running") {
        failed("clipsync is not running")
    } else if lower.starts_with("paused") {
        failed("sending is paused in clipsync")
    } else if lower.starts_with("nothing to send") {
        failed("the item is empty")
    } else if lower.contains("too large") {
        failed("the item is too large for clipsync")
    } else if lower.starts_with("could not read the clipboard") {
        failed("the clipboard could not be read")
    } else if lower.contains("no longer in the history") {
        failed("the item is no longer in the history")
    } else if lower.starts_with("clipsync did not")
        || lower.starts_with("unexpected answer")
        || lower.contains("timed out")
        || lower.contains("temporarily unavailable")
    {
        failed("clipsync did not answer")
    } else if raw.is_empty() {
        failed("clipsync gave no reason")
    } else {
        // Anything else (a clipboard write error, a new clipsync reply): say it as it is.
        let raw = raw.strip_prefix("clipsync: ").unwrap_or(raw);
        let short: String = raw.chars().take(80).collect();
        failed(&short)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::clipsync_feed::Device;

    fn device(id: &str, name: &str, online: bool, send: bool) -> Device {
        Device {
            id: id.into(),
            name: name.into(),
            kind: "phone".into(),
            color: None,
            online,
            send,
        }
    }

    fn view(devices: Vec<Device>) -> View {
        View {
            available: true,
            connected: true,
            you: Some("me".into()),
            devices,
            ..View::default()
        }
    }

    fn ok() -> Result<String, String> {
        Ok("sent".into())
    }

    fn err(message: &str) -> Result<String, String> {
        Err(message.into())
    }

    #[test]
    fn sent_names_the_online_devices_but_not_this_computer() {
        let v = view(vec![
            device("me", "Laptop", true, true),
            device("p", "Pixel", true, true),
            device("t", "Tablet", true, true),
        ]);
        let out = describe(&ok(), &v);
        assert_eq!(out.state, SendState::Sent);
        assert_eq!(out.text, "Sent to Pixel and Tablet");
    }

    #[test]
    fn sent_skips_offline_devices_and_devices_the_rules_block() {
        let v = view(vec![
            device("p", "Pixel", true, true),
            device("t", "Tablet", false, true),
            device("w", "Work PC", true, false),
        ]);
        assert_eq!(describe(&ok(), &v).text, "Sent to Pixel");
    }

    #[test]
    fn sent_with_nobody_online_says_so() {
        let v = view(vec![
            device("me", "Laptop", true, true),
            device("t", "Tablet", false, true),
        ]);
        let out = describe(&ok(), &v);
        assert_eq!(out.state, SendState::Sent);
        assert_eq!(out.text, "Sent. No other device is online right now");
        assert_eq!(describe(&ok(), &View::default()).state, SendState::Sent);
    }

    #[test]
    fn names_are_listed_in_plain_english() {
        assert_eq!(list_names(&[]), "");
        assert_eq!(list_names(&["A"]), "A");
        assert_eq!(list_names(&["A", "B"]), "A and B");
        assert_eq!(list_names(&["A", "B", "C"]), "A, B and C");
        assert_eq!(list_names(&["A", "B", "C", "D", "E"]), "A, B and 3 more");
    }

    #[test]
    fn every_clipsync_reply_gets_plain_words() {
        // clipsync-lab daemon.py _SEND_REPLIES (a69a2ce), and Win11Clip's own errors.
        let v = view(vec![]);
        let cases = [
            (
                "not connected; it will be sent after reconnecting",
                SendState::Later,
                "Not connected: it goes out when clipsync reconnects",
            ),
            (
                "paused: nothing is sent (clipsync pause off)",
                SendState::Failed,
                "Not sent: sending is paused in clipsync",
            ),
            (
                "nothing to send (no text or image on the clipboard)",
                SendState::Failed,
                "Not sent: the item is empty",
            ),
            (
                "the clipboard item is too large to send",
                SendState::Failed,
                "Not sent: the item is too large for clipsync",
            ),
            (
                "could not read the clipboard",
                SendState::Failed,
                "Not sent: the clipboard could not be read",
            ),
            (
                "clipsync is not running",
                SendState::Failed,
                "Not sent: clipsync is not running",
            ),
            (
                "clipsync is not running (Connection refused (os error 111))",
                SendState::Failed,
                "Not sent: clipsync is not running",
            ),
            (
                "clipsync: paused: nothing is sent (clipsync pause off)",
                SendState::Failed,
                "Not sent: sending is paused in clipsync",
            ),
            (
                "that item is no longer in the history",
                SendState::Failed,
                "Not sent: the item is no longer in the history",
            ),
            (
                "clipsync did not answer (Resource temporarily unavailable (os error 11))",
                SendState::Failed,
                "Not sent: clipsync did not answer",
            ),
            (
                "unexpected answer from clipsync: hello",
                SendState::Failed,
                "Not sent: clipsync did not answer",
            ),
            ("", SendState::Failed, "Not sent: clipsync gave no reason"),
        ];
        for (reply, state, text) in cases {
            let out = describe(&err(reply), &v);
            assert_eq!(
                (out.state, out.text.as_str()),
                (state, text),
                "reply {reply:?}"
            );
        }
    }

    #[test]
    fn an_unknown_error_is_shown_short_and_without_the_clipsync_prefix() {
        let out = describe(&err("clipsync: something new happened"), &view(vec![]));
        assert_eq!(out.text, "Not sent: something new happened");
        let long = "x".repeat(300);
        assert_eq!(
            describe(&err(&long), &view(vec![])).text.len(),
            "Not sent: ".len() + 80
        );
    }

    #[test]
    fn the_outcome_serializes_as_the_popup_reads_it() {
        let out = describe(&err("paused"), &view(vec![]));
        let json = serde_json::to_value(&out).unwrap();
        assert_eq!(json["state"], "failed");
        assert_eq!(json["text"], "Not sent: sending is paused in clipsync");
    }
}
