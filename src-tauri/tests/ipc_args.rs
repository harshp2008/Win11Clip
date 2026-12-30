//! Fails when the frontend passes a command an argument name Rust does not read.
//!
//! Tauri expects camelCase keys (`shiftHeld` for `shift_held`). A wrong key for an `Option`
//! parameter raises no error: the value silently arrives as `None`. That is how Shift+Click
//! "paste in terminal" sent a plain Ctrl+V for months.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// Splits on commas that are not nested inside brackets of any kind.
fn split_top_level(text: &str) -> Vec<String> {
    let mut parts = vec![String::new()];
    let mut depth = 0i32;
    for c in text.chars() {
        match c {
            '(' | '[' | '{' | '<' => depth += 1,
            ')' | ']' | '}' | '>' => depth -= 1,
            ',' if depth == 0 => {
                parts.push(String::new());
                continue;
            }
            _ => {}
        }
        parts.last_mut().unwrap().push(c);
    }
    parts.retain(|p| !p.trim().is_empty());
    parts
}

/// The text up to the bracket that closes one already opened before `text` starts.
fn until_closing(text: &str, open: char, close: char) -> &str {
    let mut depth = 1;
    for (i, c) in text.char_indices() {
        if c == open {
            depth += 1;
        } else if c == close {
            depth -= 1;
            if depth == 0 {
                return &text[..i];
            }
        }
    }
    panic!("unbalanced {open}{close}");
}

fn camel_case(name: &str) -> String {
    let mut out = String::new();
    let mut upper = false;
    for c in name.trim_start_matches('_').chars() {
        if c == '_' {
            upper = true;
        } else if upper {
            out.extend(c.to_uppercase());
            upper = false;
        } else {
            out.push(c);
        }
    }
    out
}

/// Command name to the keys the frontend may send, read from `#[tauri::command]` functions.
fn rust_commands() -> BTreeMap<String, BTreeSet<String>> {
    let mut files = Vec::new();
    source_files(&repo_root().join("src-tauri/src"), &["rs"], &mut files);

    let mut commands = BTreeMap::new();
    for file in files {
        let source = fs::read_to_string(&file).unwrap();
        for chunk in source.split("\n#[tauri::command").skip(1) {
            let after_fn = &chunk[chunk.find("fn ").expect("command without fn") + 3..];
            let paren = after_fn.find('(').expect("command without parameters");
            let name = after_fn[..paren].split('<').next().unwrap().trim();
            let keys = split_top_level(until_closing(&after_fn[paren + 1..], '(', ')'))
                .iter()
                .filter_map(|param| {
                    // Line comments may sit between parameters.
                    let param: String = param
                        .lines()
                        .map(|line| line.split("//").next().unwrap_or(""))
                        .collect::<Vec<_>>()
                        .join("\n");
                    let (name, kind) = param.split_once(':')?;
                    // Injected by Tauri, never sent by the frontend.
                    let injected = kind.contains("AppHandle") || kind.contains("State<");
                    (!injected).then(|| camel_case(name.trim().trim_start_matches("mut ")))
                })
                .collect();
            commands.insert(name.to_string(), keys);
        }
    }
    commands
}

fn source_files(dir: &Path, extensions: &[&str], out: &mut Vec<PathBuf>) {
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            source_files(&path, extensions, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| extensions.contains(&e))
        {
            out.push(path);
        }
    }
}

/// `(command, keys)` for every `invoke('command', { ... })` in one source file.
fn invocations(source: &str) -> Vec<(String, Vec<String>)> {
    let mut found = Vec::new();
    for (start, _) in source.match_indices("invoke") {
        let mut rest = &source[start + "invoke".len()..];
        if let Some(generic) = rest.strip_prefix('<') {
            rest = &generic[until_closing(generic, '<', '>').len() + 1..];
        }
        let Some(rest) = rest.strip_prefix('(') else {
            continue;
        };
        let Some(rest) = rest.trim_start().strip_prefix('\'') else {
            continue;
        };
        let Some((command, tail)) = rest.split_once('\'') else {
            continue;
        };
        let keys = match tail
            .trim_start()
            .strip_prefix(',')
            .and_then(|t| t.trim_start().strip_prefix('{'))
        {
            Some(object) => split_top_level(until_closing(object, '{', '}'))
                .iter()
                .map(|entry| entry.split(':').next().unwrap().trim().to_string())
                .collect(),
            None => Vec::new(),
        };
        found.push((command.to_string(), keys));
    }
    found
}

/// `paste_item` and `paste_text` take `shiftHeld` as an `Option`, so a call that leaves it out
/// pastes with Ctrl+V, which a terminal does not take: emoji, symbols and kaomojis could not be
/// pasted into one (Win11Clip B25).
#[test]
fn every_paste_call_says_whether_shift_is_held() {
    let mut files = Vec::new();
    source_files(&repo_root().join("src"), &["ts", "tsx"], &mut files);

    let mut calls = BTreeSet::new();
    let mut wrong = Vec::new();
    for file in files {
        for (command, keys) in invocations(&fs::read_to_string(&file).unwrap()) {
            if command != "paste_item" && command != "paste_text" {
                continue;
            }
            let file = file.file_name().unwrap().to_string_lossy().into_owned();
            if !keys.iter().any(|key| key == "shiftHeld") {
                wrong.push(format!("{file}: {command} without shiftHeld"));
            }
            calls.insert(file);
        }
    }

    // History, emoji, symbols and kaomojis.
    assert_eq!(calls.len(), 4, "paste calls found in {calls:?}");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn frontend_argument_names_match_the_rust_commands() {
    let commands = rust_commands();
    let mut files = Vec::new();
    source_files(&repo_root().join("src"), &["ts", "tsx"], &mut files);

    let mut checked = 0;
    let mut wrong = Vec::new();
    for file in files {
        for (command, keys) in invocations(&fs::read_to_string(&file).unwrap()) {
            let Some(accepted) = commands.get(&command) else {
                wrong.push(format!("{}: unknown command {command}", file.display()));
                continue;
            };
            for key in keys {
                checked += 1;
                if !accepted.contains(&key) {
                    wrong.push(format!(
                        "{}: {command} does not read '{key}' (it reads {accepted:?})",
                        file.display()
                    ));
                }
            }
        }
    }

    assert!(checked > 5, "the scan found almost nothing: {checked} keys");
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
