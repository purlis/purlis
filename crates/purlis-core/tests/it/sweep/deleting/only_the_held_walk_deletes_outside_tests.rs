// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Only `HeldWalk` deletes outside tests** (the #8881 reviews): `Deleter` is sealed, so no
//! crate but purlis-core can be one, and the compiler holds that. This is the backstop inside
//! the crate: every `Sealed` it grants is `HeldWalk`'s or is built only for tests
//! (`cfg(any(test, feature = "test-support"))`), so a run that deletes in-process, as one whose
//! data home is not the child's does, keeps every guard the child has; and the child the
//! binaries start deletes through `HeldWalk`.

use std::path::Path;

/// Every `.rs` file below `dir`.
fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, out);
        } else if path.extension().is_some_and(|e| e == "rs") {
            out.push(path);
        }
    }
}

/// The `Deleter`s in `text`, each with whether it is built for tests alone.
fn deleters(text: &str) -> Vec<(String, bool)> {
    let lines: Vec<&str> = text.lines().collect();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let line = line.trim();
        let Some(rest) = line
            .strip_prefix("impl ")
            .or_else(|| line.strip_prefix("impl<'a> "))
            .or_else(|| line.strip_prefix("impl<'w> "))
        else {
            continue;
        };
        let Some((what, for_)) = rest.split_once(" for ") else {
            continue;
        };
        if !(what.trim().ends_with("Deleter") || what.trim() == "sealed::Sealed") {
            continue;
        }
        let name: String = for_
            .trim()
            .chars()
            .take_while(|c| c.is_alphanumeric() || *c == '_')
            .collect();
        let for_tests = lines[at.saturating_sub(3)..at]
            .iter()
            .any(|above| above.contains("cfg(any(test, feature = \"test-support\"))"))
            || text[..text.find(line).unwrap()].contains("#[cfg(test)]\nmod tests");
        found.push((name, for_tests));
    }
    found
}

#[test]
fn only_the_held_walk_deletes_outside_tests() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut files = Vec::new();
    sources(&src, &mut files);
    let mut seen = Vec::new();
    for file in &files {
        let name = file.file_name().unwrap().to_string_lossy();
        if name == "tests.rs" || name.ends_with("_tests.rs") {
            continue;
        }
        let text = std::fs::read_to_string(file).unwrap();
        for (deleter, for_tests) in deleters(&text) {
            seen.push(deleter.clone());
            assert!(
                deleter == "HeldWalk" || for_tests,
                "{deleter} in {} deletes outside tests: only HeldWalk may",
                file.display()
            );
        }
    }
    assert!(seen.contains(&"HeldWalk".to_owned()), "{seen:?}");
    assert!(
        seen.contains(&"ByHand".to_owned()),
        "the scan reads them: {seen:?}"
    );

    let child = std::fs::read_to_string(src.join("sweep/child.rs")).unwrap();
    let asked = &child[child.find("pub fn delete_if_asked").unwrap()..];
    assert!(
        asked.contains("HeldWalk::new()"),
        "the binaries' child deletes through HeldWalk"
    );
}
