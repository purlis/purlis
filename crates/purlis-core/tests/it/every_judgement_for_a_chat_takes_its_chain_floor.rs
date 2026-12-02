// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **One function gives a chat's chain floor, and every judgement made for a chat takes it**
//! (#7729; ADR 0125 as amended 2026-11-26): `purlis_core::reopen::chain_floor`, none once the
//! person's Accept lifted the chain. A site that read `HandedFrom::policy` itself would keep
//! a floor the press lifted, and tell the chat two things at once.
//!
//! The guard reads source, not types, so it knows a `HandedFrom` by how the code names it: a
//! `.policy` read on something called `from`, `…_from` or `.from` (however rustfmt splits the
//! line, and whatever is called on it next), or a `HandedFrom { policy, .. }` pattern. Only
//! `reopen.rs`, which holds `chain_floor`, and `Chats::accepted`, which clears the record when the
//! person presses Accept, may do either.

use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use crate::seven_unsafe_blocks::rust_files;

/// The file that holds the one reader, and writes the record to disk.
const THE_ONE_READER: &str = "crates/purlis-core/src/reopen.rs";

/// The file that holds the one writer, the person's Accept, and the line its function opens on.
const THE_PRESS: (&str, &str) = ("app/src-tauri/src/chats.rs", "pub fn accepted(&self)");

/// A `.policy` read on a dispatch record, in source with its whitespace taken out.
static READ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?:\bfrom|_from|\.from)(?:\([^()]*\))?(?:\??\.(?:as_ref|as_mut|unwrap|expect)\([^()]*\))*\??\.policy\b",
    )
    .expect("the read's regex")
});

/// A `HandedFrom` pattern that binds its `policy`, in source with its whitespace taken out: a
/// pattern ends in a bare `..`, where a struct literal's update names a value after it.
static DESTRUCTURED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"HandedFrom\{[^{}]*\bpolicy\b[^{}]*\.\.\}").expect("the pattern's regex")
});

/// The 1-based lines of `source` that apply a dispatch record's chain policy themselves, rather
/// than asking `chain_floor`. Comment lines are left out, and `skip` (0-based, as lines go) is
/// not read.
fn reads_of_the_chain_policy(source: &str, skip: std::ops::Range<usize>) -> Vec<usize> {
    let word = |c: char| c.is_alphanumeric() || c == '_';
    let (mut squeezed, mut line_of, mut spaced) = (String::new(), Vec::new(), false);
    for (number, line) in source.lines().enumerate() {
        if skip.contains(&number) || line.trim_start().starts_with("//") {
            continue;
        }
        for c in line.chars().chain(['\n']) {
            if c.is_whitespace() {
                spaced = true;
                continue;
            }
            // One space stays where it parts two words (`if from`), and none elsewhere.
            if spaced && word(c) && squeezed.chars().next_back().is_some_and(word) {
                squeezed.push(' ');
            }
            spaced = false;
            squeezed.push(c);
            line_of.resize(squeezed.len(), number + 1);
        }
    }
    let mut lines: Vec<usize> = READ
        .find_iter(&squeezed)
        .map(|found| found.end() - "policy".len())
        .chain(DESTRUCTURED.find_iter(&squeezed).map(|found| found.start()))
        .map(|at| line_of[at])
        .collect();
    lines.sort_unstable();
    lines.dedup();
    lines
}

/// The lines (0-based) of the function `opens` starts, to the line that closes it at its indent.
fn function_at(source: &str, opens: &str) -> std::ops::Range<usize> {
    let lines: Vec<&str> = source.lines().collect();
    let Some(start) = lines.iter().position(|line| line.contains(opens)) else {
        return 0..0;
    };
    let indent = lines[start].len() - lines[start].trim_start().len();
    let close = format!("{}}}", " ".repeat(indent));
    let end = lines[start..]
        .iter()
        .position(|line| *line == close)
        .map_or(lines.len(), |at| start + at + 1);
    start..end
}

fn reads(source: &str) -> bool {
    !reads_of_the_chain_policy(source, 0..0).is_empty()
}

#[test]
fn the_guard_sees_each_way_a_site_reads_the_chain_policy() {
    purlis_core::unsteered!();
    for read in [
        "    .for_chat(asking.from.as_ref().and_then(|from| from.policy.as_deref()));",
        "policy: chat.from.as_ref().and_then(|from| from.policy.clone()),",
        "held.chats().handed_from(chat).and_then(|from| from.policy)",
        "let floor = from.policy.as_ref();",
        "if from.policy.is_some() {",
        "let floor = chats.handed_from(chat)?.policy;",
        "let floor = chat.from.as_ref()?.policy.clone();",
        "if let Some(HandedFrom { policy, .. }) = chat.from {",
        "let HandedFrom { policy: floor, mode, .. } = from;",
        "        .and_then(|from| {\n            from\n                .policy\n                .as_deref()\n        })",
        "let purlis_core::reopen::HandedFrom {\n    policy,\n    ..\n} = from;",
    ] {
        assert!(
            reads(read),
            "the guard missed a read of the chain policy: {read}"
        );
    }
    for not_a_read in [
        "policy: purlis_core::reopen::chain_floor(chat.from.as_ref()).map(str::to_owned),",
        "let policy = project.policy.clone();",
        "from: Some(HandedFrom { policy: Some(floor.into()), ..base }),",
        "HandedFrom { policy: None, mode, report }",
        "// a comment that says from.policy",
        "    /// a doc line that says `from.policy`",
    ] {
        assert!(
            !reads(not_a_read),
            "the guard took this for a read: {not_a_read}"
        );
    }
}

#[test]
fn the_press_alone_is_let_read_the_chain_policy_in_its_file() {
    purlis_core::unsteered!();
    let source = "impl Chats {\n    pub fn accepted(&self) {\n        if from.policy.is_some() {\n            from.policy = None;\n        }\n    }\n\n    fn other(&self) {\n        from.policy.clone();\n    }\n}\n";
    let skip = function_at(source, THE_PRESS.1);
    assert_eq!(skip, 1..6);
    assert_eq!(reads_of_the_chain_policy(source, skip), vec![9]);
}

#[test]
fn no_site_but_chain_floor_reads_a_chats_chain_policy() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("app/src-tauri/src"), &mut files);
    assert!(files.len() > 50, "the walk found {} files", files.len());
    let this = Path::new(file!()).file_name().expect("this file's name");
    let mut found = Vec::new();
    for file in &files {
        if file.file_name() == Some(this) {
            continue;
        }
        let at = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let at = at.trim_start_matches("./");
        if at == THE_ONE_READER {
            continue;
        }
        let text = std::fs::read_to_string(file).expect("a Rust file");
        let skip = if at == THE_PRESS.0 {
            let press = function_at(&text, THE_PRESS.1);
            assert!(!press.is_empty(), "{at} no longer has `{}`", THE_PRESS.1);
            press
        } else {
            0..0
        };
        let lines: Vec<&str> = text.lines().collect();
        for number in reads_of_the_chain_policy(&text, skip) {
            found.push(format!("{at}:{number}: {}", lines[number - 1].trim()));
        }
    }
    assert!(
        found.is_empty(),
        "each of these reads a chat's chain policy itself; take `purlis_core::reopen::chain_floor` \
         (or the app's `Chats::chain_floor`) instead:\n{}",
        found.join("\n")
    );
}
