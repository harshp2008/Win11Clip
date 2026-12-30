//! The parts of the `win11clip-bin` binary that `main.rs` wires together. Everything that does
//! not need the running Tauri app (clipboard store, focus, paste, shortcuts, settings...) lives in
//! the library instead (`src/lib.rs`).

pub(crate) mod commands;
pub(crate) mod image_protocol;
pub(crate) mod paste;
pub(crate) mod picks;
pub(crate) mod reveal;
pub(crate) mod show_gate;
pub(crate) mod watchers;
pub(crate) mod window;
