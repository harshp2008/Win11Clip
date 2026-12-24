#!/usr/bin/env python3
"""Turns a copy of the source tree into the real-session test variant (see run.py).

    variant.py SRC_COPY

Every change is an exact replacement that must match once, so a change in the real code makes
this fail loudly instead of building something unsafe. The variant:

- has its own id `io.github.harshp2008.win11clip.rstest`, name and command: the single
  instance, spawn-at's `-c` and window lookups never confuse it with the installed app;
- never writes the clipboard (text, HTML, image) and has no clipboard watcher: nothing reaches
  clipsync, the other devices, or the installed app's history;
- sends Ctrl+F24 instead of Ctrl+V: a paste that lands in the wrong window does nothing;
- does not touch autostart, Adaptive Dock or spawn-at (no update check).
"""

import sys
from pathlib import Path

ROOT = Path(sys.argv[1])
TEST_ID = "io.github.harshp2008.win11clip.rstest"


def patch(rel, old, new, count=1):
    path = ROOT / rel
    text = path.read_text()
    found = text.count(old)
    if found != count:
        sys.exit(f"variant.py: {rel}: expected {count} match(es) of {old[:60]!r}, found {found}")
    path.write_text(text.replace(old, new))


patch("src-tauri/src/app_id.rs", '        "io.github.harshp2008.win11clip"\n', f'        "{TEST_ID}"\n')
patch("src-tauri/src/app_id.rs", '        "Win11Clip"\n', '        "Win11Clip RSTEST"\n')
patch("src-tauri/src/app_id.rs", '        "win11clip"\n', '        "win11clip-rstest"\n')
patch("src-tauri/tauri.conf.json", '"identifier": "io.github.harshp2008.win11clip"',
      f'"identifier": "{TEST_ID}"')
patch("src-tauri/tauri.conf.json", '"title": "Win11Clip",', '"title": "Win11Clip RSTEST",')

# No clipboard writes.
for fn in ("fn set_text_robust(&self, text: &str) -> Result<(), String> {",
           "fn set_html_robust(&self, html: &str, plain: &str) -> Result<(), String> {",
           "fn set_image_robust(&self, base64_str: &str, width: u32, height: u32) -> Result<(), String> {"):
    patch("src-tauri/src/clipboard_manager.rs", fn,
          fn + '\n        eprintln!("[RSTEST] clipboard write skipped");\n        return Ok(());')
patch("src-tauri/src/app/watchers.rs", """    feed: Arc<Mutex<Feed>>,
) {
    std::thread::spawn(move || {""", """    feed: Arc<Mutex<Feed>>,
) {
    eprintln!("[RSTEST] clipboard watcher off");
    if true {
        return;
    }
    std::thread::spawn(move || {""")

# Ctrl+F24 instead of Ctrl+V.
patch("src-tauri/src/input_simulator.rs", "const KEY_V: u16 = 47;", "const KEY_V: u16 = 194; // RSTEST: F24")

# No autostart, Adaptive Dock or spawn-at changes.
patch("src-tauri/src/main.rs", "match autostart_manager::autostart_migrate() {",
      "match Ok::<bool, String>(false) {")
patch("src-tauri/src/main.rs", "autostart_manager::ensure_autostart(start_at_login_wanted)",
      "{ let _ = start_at_login_wanted; Ok::<(), String>(()) }")
patch("src-tauri/src/main.rs", "let _ = autostart_manager::ensure_spawn_at_autoupdate();", "")
patch("src-tauri/src/main.rs", "win11clip_lib::adaptive_dock::register_bypass_if_applicable();", "")
patch("src-tauri/src/main.rs",
      '.arg("spawn-at update --headless || ~/.local/bin/spawn-at update --headless || /usr/local/bin/spawn-at update --headless")',
      '.arg("true")')
print("variant.py: patched", ROOT)
