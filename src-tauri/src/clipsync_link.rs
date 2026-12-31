//! Linking Win11Clip to clipsync, which is optional (Harsh, 25 Dec: "you don't actually need
//! Clip Sync Lab to run Win11 Lab. You can set it up when you want to ... and it should be an
//! easy process to link to the Clip Sync Lab that's already running").
//!
//! Settings shows what [`detect`] finds and offers one step for it:
//!
//! | Found | Offer |
//! |---|---|
//! | running (the control socket answers `status`) | Connect |
//! | installed, stopped (`clipsync-daemon.service` or the `clipsync` command, no answer) | Start and connect (with the service) |
//! | not installed | one line on what it adds; "Set up clipsync" opens its setup guide after a confirm |
//!
//! The link itself is Win11Clip's own setting (`clipsync_linked` in `user_settings.json`).
//! Linking or unlinking never starts, stops, installs or changes clipsync; only "Start and
//! connect" starts its user service, and Win11Clip never installs anything.

use crate::clipsync_feed;
use crate::clipsync_notify;
use serde::Serialize;
use serde_json::Value;
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

/// clipsync's own setup guide (its README, "Set up a new device in one step").
pub const SETUP_URL: &str =
    "https://github.com/harshp2008/clipsync-lab#set-up-a-new-device-in-one-step";
/// The user service clipsync's installer writes.
pub const SERVICE: &str = "clipsync-daemon.service";
/// How long "Start and connect" waits for clipsync to answer.
pub const START_WAIT: Duration = Duration::from_secs(10);
/// For tests: a command run (through `sh -c`) instead of `systemctl --user start`.
pub const START_COMMAND_ENV: &str = "W11C_CLIPSYNC_START_COMMAND";
/// For tests: a command given the URL instead of `xdg-open`.
pub const OPEN_COMMAND_ENV: &str = "W11C_OPEN_COMMAND";

/// What is on this computer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case", tag = "found")]
pub enum Found {
    /// The control socket answers.
    Running {
        /// This computer's name in the group (`you.name`).
        name: Option<String>,
        /// Other devices in the group, and how many of them are online.
        devices: usize,
        online: usize,
        /// The daemon has the incoming feed (image tiles); an older one still syncs and sends.
        tiles: bool,
    },
    /// Installed but not answering.
    Stopped {
        /// The user service exists, so Win11Clip can start it.
        service: bool,
    },
    /// Neither the service nor the command.
    Absent,
}

/// What Settings shows: the link, and what was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct LinkState {
    pub linked: bool,
    #[serde(flatten)]
    pub found: Found,
}

/// Where systemd looks for user units; the first one holding [`SERVICE`] wins.
fn unit_dirs(home: Option<&Path>) -> Vec<PathBuf> {
    let mut dirs = Vec::new();
    if let Some(home) = home {
        dirs.push(home.join(".config/systemd/user"));
        dirs.push(home.join(".local/share/systemd/user"));
    }
    for dir in [
        "/etc/systemd/user",
        "/usr/lib/systemd/user",
        "/usr/share/systemd/user",
    ] {
        dirs.push(PathBuf::from(dir));
    }
    dirs
}

/// The clipsync user service's unit file, if there is one.
pub fn service_file(home: Option<&Path>) -> Option<PathBuf> {
    unit_dirs(home)
        .into_iter()
        .map(|dir| dir.join(SERVICE))
        .find(|path| path.is_file())
}

/// What clipsync's `status` snapshot says, as [`Found::Running`].
fn running_from(snapshot: &Value) -> Found {
    let devices: Vec<&Value> = snapshot
        .get("devices")
        .and_then(Value::as_array)
        .map(|d| {
            d.iter()
                .filter(|d| !d.get("self").and_then(Value::as_bool).unwrap_or(false))
                .collect()
        })
        .unwrap_or_default();
    Found::Running {
        name: snapshot
            .get("you")
            .and_then(|y| y.get("name"))
            .and_then(Value::as_str)
            .map(str::to_owned),
        online: devices
            .iter()
            .filter(|d| d.get("online").and_then(Value::as_bool).unwrap_or(false))
            .count(),
        devices: devices.len(),
        tiles: snapshot
            .get("features")
            .and_then(|f| f.get("incoming"))
            .and_then(Value::as_u64)
            .is_some_and(|v| v >= 1),
    }
}

/// Looks for clipsync: its socket (`status`), else its service file or command.
pub fn detect(socket: Option<&Path>, path_var: Option<&OsStr>, home: Option<&Path>) -> Found {
    if let Some(socket) = socket {
        if let Ok((0, reply)) =
            clipsync_feed::request(socket, "status", Duration::from_millis(1500))
        {
            if let Ok(snapshot) = serde_json::from_str::<Value>(&reply) {
                return running_from(&snapshot);
            }
            // An answer that is not a snapshot: some clipsync, too old to describe itself.
            return Found::Running {
                name: None,
                devices: 0,
                online: 0,
                tiles: false,
            };
        }
    }
    let service = service_file(home).is_some();
    if service || clipsync_notify::find_command("", path_var, home).is_some() {
        Found::Stopped { service }
    } else {
        Found::Absent
    }
}

/// [`detect`] on this computer.
pub fn detect_here() -> Found {
    detect(
        clipsync_feed::socket_path().as_deref(),
        std::env::var_os("PATH").as_deref(),
        dirs::home_dir().as_deref(),
    )
}

/// Starts clipsync's user service and waits until it answers (at most [`START_WAIT`]).
/// Returns what was found then, or why it did not start.
pub fn start_and_wait() -> Result<Found, String> {
    let status = match std::env::var(START_COMMAND_ENV) {
        Ok(command) if !command.trim().is_empty() => Command::new("sh")
            .arg("-c")
            .arg(command)
            .stdin(Stdio::null())
            .status(),
        _ => Command::new("systemctl")
            .args(["--user", "start", SERVICE])
            .stdin(Stdio::null())
            .status(),
    }
    .map_err(|e| format!("could not run systemctl ({e})"))?;
    if !status.success() {
        return Err(format!("clipsync did not start (systemctl: {status})"));
    }
    let end = Instant::now() + START_WAIT;
    loop {
        let found = detect_here();
        if matches!(found, Found::Running { .. }) {
            return Ok(found);
        }
        if Instant::now() >= end {
            return Err("clipsync started but does not answer yet; try Connect in a moment".into());
        }
        std::thread::sleep(Duration::from_millis(250));
    }
}

/// Opens clipsync's setup guide in the browser (after the user confirmed it in Settings).
pub fn open_setup_guide() -> Result<(), String> {
    let opener = std::env::var(OPEN_COMMAND_ENV)
        .ok()
        .filter(|c| !c.trim().is_empty())
        .unwrap_or_else(|| "xdg-open".into());
    Command::new(&opener)
        .arg(SETUP_URL)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map(|_| ())
        .map_err(|e| format!("could not open the guide ({opener}: {e})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_snapshot_counts_the_other_devices_and_their_feed() {
        let snapshot: Value = serde_json::from_str(
            r#"{"event":"snapshot","you":{"id":"l","name":"Laptop"},"features":{"incoming":1},
                "devices":[{"id":"p","online":true},{"id":"t","online":false},
                           {"id":"l","online":true,"self":true}]}"#,
        )
        .unwrap();
        assert_eq!(
            running_from(&snapshot),
            Found::Running {
                name: Some("Laptop".into()),
                devices: 2,
                online: 1,
                tiles: true
            }
        );
        let old: Value = serde_json::from_str(r#"{"devices":[]}"#).unwrap();
        assert!(matches!(
            running_from(&old),
            Found::Running { tiles: false, .. }
        ));
    }

    #[test]
    fn the_state_is_flat_for_the_settings_page() {
        let state = LinkState {
            linked: false,
            found: Found::Stopped { service: true },
        };
        assert_eq!(
            serde_json::to_value(state).unwrap(),
            serde_json::json!({"linked": false, "found": "stopped", "service": true})
        );
    }
}
