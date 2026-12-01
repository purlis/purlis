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
        // The code alone, lines kept: what follows `//` on a line is dropped.
        let code: String = source
            .lines()
            .map(|line| line.split("//").next().unwrap_or(""))
            .collect::<Vec<_>>()
            .join("\n");
        for written in [
            "Removed::PutAway",
            "Removed::ClosedBranchKept",
            "Removed::MergedElsewhere",
        ] {
            for (at, _) in code.match_indices(written) {
                assert!(
                    is_a_pattern(&code, at, written.len()),
                    "{}:{}: {written} is written before its writer (B3)",
                    file.display(),
                    code[..at].matches('\n').count() + 1
                );
            }
        }
    }
}

/// Whether the variant written at `at` in `code` is read by a pattern, not written as a value:
/// a pattern reaches its arm's `=>` before any `;`, and is not itself what an `=`, an arm's
/// `=>`, a `return` or the `removed:` field produces. A value passed as an argument, assigned,
/// returned, or answered by an arm is written.
fn is_a_pattern(code: &str, at: usize, len: usize) -> bool {
    // Forward, by parentheses: a pattern reaches its arm's `=>` while still inside, or just
    // out of, the parentheses around it. A `;`, or a `,` or `}` once outside them, ends a value.
    let after = &code.as_bytes()[at + len..];
    let mut depth = 0i32;
    let mut reaches_an_arm = false;
    for (i, &c) in after.iter().enumerate() {
        match c {
            b'(' => depth += 1,
            b')' => depth -= 1,
            b'=' if after.get(i + 1) == Some(&b'>') => {
                reaches_an_arm = true;
                break;
            }
            b';' => break,
            b',' | b'}' if depth < 0 => break,
            b'}' => break,
            _ => {}
        }
    }
    let mut before = code[..at].trim_end();
    loop {
        let less = before
            .trim_end_matches(['(', '|'])
            .trim_end()
            .trim_end_matches("Some")
            .trim_end();
        if less.len() == before.len() {
            break;
        }
        before = less;
    }
    let produced = before.ends_with("=>")
        || before.ends_with('=')
        || before.ends_with("return")
        || before.ends_with("removed:");
    reaches_an_arm && !produced
}

#[test]
fn the_writer_grep_tells_a_pattern_from_a_value() {
    purlis_core::unsteered!();
    let pattern = |code: &str| is_a_pattern(code, code.find("Removed::PutAway").unwrap(), 16);
    for read in [
        "match r { Some(Removed::PutAway) => 1, _ => 2 }",
        "match r {\n    Some(\n        Removed::Merged\n        | Removed::PutAway,\n    ) => 1,\n}",
    ] {
        assert!(pattern(read), "{read}");
    }
    for write in [
        "record.removed = Some(Removed::PutAway);",
        "let r = Removed::PutAway;",
        "mark(Removed::PutAway);",
        "mark(&tree, Removed::PutAway);",
        "match t { A => Removed::PutAway, B => Removed::Merged }",
        "match t {\n    A =>\n        Removed::PutAway,\n    B => x,\n}",
        "match t { A => identity(Removed::PutAway), B => x }",
        "match t {\n    A => keep(&tree, Removed::PutAway),\n    B => x,\n}",
        "Worktree { removed: Some(Removed::PutAway), ..w };",
        "return Removed::PutAway;",
    ] {
        assert!(!pattern(write), "{write}");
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
