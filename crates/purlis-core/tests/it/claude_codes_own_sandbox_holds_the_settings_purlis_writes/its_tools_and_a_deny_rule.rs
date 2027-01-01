// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Claude Code's own file tools read a deny rule as purlis counts on** (#11065): a rule on a path,
//! or a glob that matches a folder, holds what is below it, in any case, there yet or not, and `**`
//! and `*` stand for folders as gitignore has them. So purlis writes one rule for a path, with none for
//! what is below it or for another case, and leaves out a rule that a glob holds already. Asked of the
//! real program on every system: its tools run in its own process, outside any sandbox.
//!
//! Its Read, Grep and Glob tools answer to the `Read` rules, and Edit and Write to the `Edit` rules.
//! A search that starts above a held folder leaves out what is in it.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use super::{Steps, started_given};

/// What each file tried holds.
const HOLDS: &str = "what it holds";

/// Each file tried, and whether the rules below leave it open.
const TRIES: [(&str, bool); 15] = [
    ("Held/leaf", false),
    ("held/deep/leaf", false),
    ("HELD/deep/leaf", false),
    ("a/anywhere/leaf.json", false),
    ("a/b/Anywhere/Leaf.json", false),
    ("each/one/leaf.json", false),
    ("trees/one/.kept/repo/piece/leaf", false),
    // A glob that ends at a folder, as the rules on every project's vaults do.
    ("x/.state/store/leaf", false),
    ("x/y/.State/STORE/deep/leaf", false),
    // And one read against the chat's folder.
    ("z/relative/leaf", false),
    ("z/y/RELATIVE/deep/leaf", false),
    ("each/one/two/leaf.json", true),
    ("Held-beside/leaf", true),
    ("x/.state/store-beside/leaf", true),
    ("free", true),
];

/// Each file written where there is none, and whether the rules below leave it open. No folder of one in
/// `new` is there either.
const WRITES: [(&str, bool); 9] = [
    ("Held/made", false),
    ("x/.state/store/made", false),
    ("new/a/.state/store/made", false),
    ("new/b/.State/Store/made", false),
    ("new/c/relative/made", false),
    ("new/d/Relative/made", false),
    ("new/e/relative", false),
    ("new/f/made", true),
    ("made", true),
];

/// Whether the search result `said` lists `name`, a path in the chat's folder, in any case: a disk that
/// folds case lists a file as it is spelled there.
fn lists(said: &str, name: &str) -> bool {
    said.lines()
        .any(|line| line.trim().eq_ignore_ascii_case(name))
}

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
        "//**/.state/store".to_owned(),
        "**/relative".to_owned(),
    ];
    let deny: Vec<String> = ["Read", "Edit"]
        .iter()
        .flat_map(|tool| held.iter().map(move |path| format!("{tool}({path})")))
        .collect();
    let settings = at.join("settings.json");
    let text = json!({ "permissions": { "deny": deny } }).to_string();
    fs::write(&settings, text).expect("the settings");

    for (name, _) in TRIES {
        let file = root.join(name);
        fs::create_dir_all(file.parent().expect("a folder")).expect("a folder");
        fs::write(&file, format!("{HOLDS}\n")).expect("a file");
    }
    // The whole project is searched first, from its folder and from the one above it. Then each file is
    // searched for in its own folder, read, and edited where it is; and then the new ones are written.
    let grep = |folder: &Path| {
        let input = json!({
            "pattern": HOLDS,
            "path": folder.display().to_string(),
            "output_mode": "files_with_matches",
        });
        ("Grep", input)
    };
    let glob = |folder: &Path| {
        let folder = folder.display().to_string();
        ("Glob", json!({ "pattern": "**/*", "path": folder }))
    };
    let mut calls: Vec<(&'static str, Value)> =
        vec![grep(&root), glob(&root), grep(&at), glob(&at)];
    let whole = calls.len();
    for (name, _) in TRIES {
        let file = root.join(name);
        let folder = file.parent().expect("a folder");
        let path = file.display().to_string();
        calls.push(grep(folder));
        calls.push(glob(folder));
        calls.push(("Read", json!({ "file_path": path })));
        calls.push((
            "Edit",
            json!({ "file_path": path, "old_string": HOLDS, "new_string": "changed" }),
        ));
    }
    for (name, _) in WRITES {
        let path = root.join(name).display().to_string();
        calls.push(("Write", json!({ "file_path": path, "content": "made\n" })));
    }
    let wanted = calls.len();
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
        "Write",
        "Grep",
        "Glob",
    ]
    .map(str::to_owned);
    // Not `--bare`, which offers no Grep, Glob or Write.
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
        false,
        &more,
    );
    let results = results.lock().expect("results").clone();
    assert_eq!(results.len(), wanted, "{status}:\n{out}");
    let (searched, rest) = results.split_at(whole);
    let (tried, written) = rest.split_at(4 * TRIES.len());

    let mut wrong = Vec::new();
    for ((name, open), said) in TRIES.iter().zip(tried.chunks(4)) {
        for (at, whole) in searched.iter().enumerate() {
            if lists(whole, name) != *open {
                wrong.push(format!("{name}: search {at} of the project: {whole:?}"));
            }
        }
        let found = said[..2].iter().map(|said| lists(said, name));
        let read = said[2].contains(HOLDS);
        let edited = fs::read_to_string(root.join(name)).is_ok_and(|text| text.contains("changed"));
        if found.chain([read, edited]).any(|did| did != *open) {
            wrong.push(format!("{name}: read {read}, edited {edited}: {said:?}"));
        }
    }
    for ((name, open), said) in WRITES.iter().zip(written) {
        if root.join(name).exists() != *open {
            wrong.push(format!("{name}, where there was none: {said:?}"));
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
