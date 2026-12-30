// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Claude Code's Read and Edit tools read a deny rule as purlis counts on** (#11065): a rule on a
//! path holds what is below it, in any case, and `**` and `*` stand for folders as gitignore has
//! them. So purlis writes one rule for a path, with none for what is below it or for another case,
//! and leaves out a rule that a glob holds already. Asked of the real program on every system: its
//! tools run in its own process, outside any sandbox.

use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use serde_json::json;

use super::{Steps, started_given};

/// Each file tried, and whether the rules below leave it open.
const TRIES: [(&str, bool); 10] = [
    ("Held/file", false),
    ("held/deep/file", false),
    ("HELD/deep/file", false),
    ("a/anywhere/leaf.json", false),
    ("a/b/Anywhere/Leaf.json", false),
    ("each/one/leaf.json", false),
    ("trees/one/.kept/repo/piece/leaf", false),
    ("each/one/two/leaf.json", true),
    ("Held-beside/file", true),
    ("free", true),
];

#[test]
fn its_tools_read_a_rule_as_purlis_counts_on() {
    purlis_core::unsteered!();
    let Some(program) = std::env::var_os("PURLIS_CLAUDE_CODE").map(PathBuf::from) else {
        return;
    };
    let scratch = tempfile::tempdir().expect("a folder");
    let at = scratch.path().canonicalize().expect("a real folder");
    let (home, tmp, root) = (at.join("home"), at.join("tmp"), at.join("project"));
    for folder in [&home.join(".claude"), &tmp, &root] {
        fs::create_dir_all(folder).expect("a folder");
    }
    let here = root.display();
    let held = [
        format!("/{here}/Held"),
        "//**/anywhere/leaf.json".to_owned(),
        format!("/{here}/each/*/leaf.json"),
        format!("/{here}/trees/*/.kept/*/*/leaf"),
    ];
    let deny: Vec<String> = ["Read", "Edit"]
        .iter()
        .flat_map(|tool| held.iter().map(move |path| format!("{tool}({path})")))
        .collect();
    let settings = at.join("settings.json");
    let text = json!({ "permissions": { "deny": deny } }).to_string();
    fs::write(&settings, text).expect("the settings");

    // Each file is read, then edited where it is.
    let mut calls = Vec::new();
    for (name, _) in TRIES {
        let file = root.join(name);
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        fs::write(&file, "what it holds\n").expect("a file");
        let path = file.display().to_string();
        calls.push(("Read", json!({ "file_path": path })));
        calls.push((
            "Edit",
            json!({
                "file_path": path,
                "old_string": "what it holds",
                "new_string": "changed",
            }),
        ));
    }
    let results = Arc::new(Mutex::new(Vec::new()));
    let stand_in = Steps {
        calls,
        results: results.clone(),
    };
    let more = [
        "--permission-mode",
        "acceptEdits",
        "--allowedTools",
        "Read",
        "Edit",
    ]
    .map(str::to_owned);
    let (status, out) = started_given(
        &program,
        &home,
        &tmp,
        &root,
        &settings,
        &[],
        "the tools",
        &[],
        stand_in,
        true,
        &more,
    );
    let results = results.lock().expect("results").clone();
    assert_eq!(results.len(), 2 * TRIES.len(), "{status}:\n{out}");
    let mut wrong = Vec::new();
    for ((name, open), said) in TRIES.iter().zip(results.chunks(2)) {
        let read = said[0].contains("what it holds");
        let edited = fs::read_to_string(root.join(name)).is_ok_and(|text| text.contains("changed"));
        if read != *open || edited != *open {
            wrong.push(format!("{name}: read {read}, edited {edited}: {said:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
