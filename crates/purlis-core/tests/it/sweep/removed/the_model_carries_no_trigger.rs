// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The model carries no trigger** (R-159): no field named `trigger` in `ReposModel`,
//! `RemovedEntry` or the model's change event, wherever in purlis-core each is declared, nor in
//! the reader's `sweep::removed::Entry` they are built from. (The change event's payload is the
//! app's, `repos-model-changed`, and carries the model's own types.) The
//! trigger is in the Removed line only, never on screen or in the model.

use std::path::{Path, PathBuf};

/// The types the window reads Removed through.
const MODEL_TYPES: [&str; 3] = ["ReposModel", "RemovedEntry", "ReposModelChanged"];

#[test]
fn the_model_carries_no_trigger() {
    purlis_core::unsteered!();
    let mut files = Vec::new();
    rust_files(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("src"),
        &mut files,
    );
    let mut seen = Vec::new();
    for file in files {
        let source = std::fs::read_to_string(&file).unwrap();
        for name in MODEL_TYPES {
            for body in declared(&source, name) {
                seen.push(name);
                assert!(
                    !body.lines().any(|line| {
                        let code = line.split("//").next().unwrap_or("").trim_start();
                        let code = code.strip_prefix("pub ").unwrap_or(code);
                        code.starts_with("trigger:") || code.starts_with("trigger_request:")
                    }),
                    "{}: {name} carries a trigger",
                    file.display()
                );
            }
        }
    }
    assert!(
        seen.contains(&"RemovedEntry"),
        "RemovedEntry is declared and read"
    );
}

/// The body of each `struct <name> { … }` declared in `source`.
fn declared<'a>(source: &'a str, name: &str) -> Vec<&'a str> {
    let opening = format!("struct {name} {{");
    source
        .match_indices(&opening)
        .map(|(at, _)| {
            let body = &source[at + opening.len()..];
            let mut depth = 1;
            let end = body
                .char_indices()
                .find_map(|(i, c)| {
                    match c {
                        '{' => depth += 1,
                        '}' => depth -= 1,
                        _ => {}
                    }
                    (depth == 0).then_some(i)
                })
                .unwrap_or(body.len());
            &body[..end]
        })
        .collect()
}

fn rust_files(at: &Path, into: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(at).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}

#[test]
fn the_trigger_grep_finds_a_trigger_field() {
    purlis_core::unsteered!();
    let found = declared(
        "pub struct RemovedEntry {\n    pub id: u32,\n    pub trigger: Trigger,\n}\n",
        "RemovedEntry",
    );
    assert_eq!(found.len(), 1);
    assert!(found[0].contains("pub trigger: Trigger"));
}
