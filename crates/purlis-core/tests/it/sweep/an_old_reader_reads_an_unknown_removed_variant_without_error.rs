// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch record's `removed` reads a variant it does not know** (R-098, R-494's V1
//! part): `merged_elsewhere` and the other two new variants read as themselves, and a made-up
//! later one reads without error, kept as it was written; and nothing writes the three new
//! variants yet (their writers are phase 3's B3).

use std::path::Path;

use purlis_core::dispatchrecord::{Removed, Worktree};

fn read(removed: &str) -> Worktree {
    serde_json::from_str(&format!(
        r#"{{"repo":"api","piece":"fix-a","branch":"fix-a","removed":"{removed}","kept":["ahead"]}}"#
    ))
    .expect("the record reads")
}

#[test]
fn an_old_reader_reads_an_unknown_removed_variant_without_error() {
    purlis_core::unsteered!();
    for (spelled, read_as) in [
        ("put_away", Removed::PutAway),
        ("closed_branch_kept", Removed::ClosedBranchKept),
        ("merged_elsewhere", Removed::MergedElsewhere),
        ("merged", Removed::Merged),
    ] {
        let one = read(spelled);
        assert_eq!(one.removed, Some(read_as), "{spelled}");
        assert_eq!(one.piece, "fix-a", "the rest of the record is intact");
        assert_eq!(serde_json::to_value(&one).unwrap()["removed"], spelled);
    }
    let later = read("something_later");
    assert_eq!(
        later.removed,
        Some(Removed::Unknown("something_later".to_owned()))
    );
    assert_eq!(later.branch.as_deref(), Some("fix-a"));
    assert_eq!(later.kept.len(), 1, "the rest of the record is intact");
    assert_eq!(
        serde_json::to_value(&later).unwrap()["removed"],
        "something_later",
        "the unknown is kept as it was written"
    );

    // No code path writes the new variants: each is named only where it is declared.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    rust_files(&src, &mut files);
    for file in files {
        let at = file.to_string_lossy().replace('\\', "/");
        if at.ends_with("src/dispatchrecord.rs")
            || at.contains("/tests")
            || at.ends_with("tests.rs")
        {
            continue;
        }
        let source = std::fs::read_to_string(&file).unwrap();
        for written in [
            "Removed::PutAway",
            "Removed::ClosedBranchKept",
            "Removed::MergedElsewhere",
        ] {
            for (n, line) in source.lines().enumerate() {
                let code = line.split("//").next().unwrap_or("");
                // A value is what writes one: after `=`, after a match arm's `=>`, or as the
                // `removed` field. A pattern that reads it is none of those.
                let read_only = code.find(written).is_none_or(|at| {
                    let before = &code[..at];
                    !(before.contains("=>")
                        || before.contains("removed:")
                        || before.contains("= ")
                        || before.contains("return"))
                });
                assert!(
                    read_only,
                    "{at}:{}: {written} is written before its writer (B3): {line}",
                    n + 1
                );
            }
        }
    }
}

fn rust_files(at: &Path, into: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(at).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            rust_files(&path, into);
        } else if path.extension().is_some_and(|e| e == "rs") {
            into.push(path);
        }
    }
}
