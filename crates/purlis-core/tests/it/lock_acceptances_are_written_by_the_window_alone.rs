// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's acceptances of a repo's lock are written by the window's accept press alone**
//! (#9434, for G12b). `Acceptances::accept` and `withdraw` are plain `pub`, and the store locks
//! its file only within one process (`forge/lock/accepted.rs` says why that is enough), so no
//! CLI command, MCP tool or link may call either: each would be a second writer, and a way to
//! accept a way past the lock without the person's press.
//!
//! A tripwire, read from the source: a file that names `Acceptances` outside a comment and calls
//! `.accept(` or `.withdraw(` is a writer. The store's own module and its tests are its own. A
//! writer added anywhere else fails until it is named in [`WRITERS`], and a writer there may
//! never sit under a CLI, MCP or link path ([`NEVER`]). Reading (`Acceptances::gaps`) is free.

use std::path::Path;

use super::seven_unsafe_blocks::rust_files;

/// The files beside the store that may write acceptances: the window's accept press, once G12b
/// lands it. Each name is a path from the repo's root.
const WRITERS: &[&str] = &[];

/// Parts of a path no writer may hold, whatever [`WRITERS`] says: the CLI, the MCP tools, and the
/// links a page or a chat can open.
const NEVER: &[&str] = &["purlis-cli/", "mcp", "link"];

/// The store's own files, which define `accept` and `withdraw` and test them.
const THE_STORE: &[&str] = &[
    "crates/purlis-core/src/forge/lock/accepted.rs",
    "crates/purlis-core/src/forge/lock/accepted/tests.rs",
];

/// Whether `text` writes acceptances: it names `Acceptances` in code and calls `.accept(` or
/// `.withdraw(` there.
fn writes_acceptances(text: &str) -> bool {
    let code: Vec<&str> = text
        .lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .collect();
    let names = code.iter().any(|line| line.contains("Acceptances"));
    let calls = code
        .iter()
        .any(|line| line.contains(".accept(") || line.contains(".withdraw("));
    names && calls
}

#[test]
fn a_file_is_read_as_a_writer_only_where_it_names_the_store_and_calls_a_write() {
    purlis_core::unsteered!();
    assert!(writes_acceptances(
        "let store = Acceptances::at(dir);\nstore.accept(&place, id, &gaps, now)?;"
    ));
    assert!(writes_acceptances(
        "use lock::accepted::Acceptances;\nfn f(s: &Acceptances) { s.withdraw(&p).ok(); }"
    ));
    assert!(!writes_acceptances(
        "let gaps = Acceptances::at(dir).gaps(&place, id)?;"
    ));
    assert!(!writes_acceptances(
        "// Acceptances::accept is the press's\nlistener.accept()"
    ));
}

#[test]
fn no_cli_mcp_or_link_path_writes_the_persons_lock_acceptances() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("app/src-tauri"), &mut files);
    assert!(files.len() > 50, "the walk found {} files", files.len());

    let this = Path::new(file!()).file_name().expect("this file's name");
    let mut writers = Vec::new();
    for file in &files {
        if file.file_name() == Some(this) {
            continue;
        }
        let at = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        if THE_STORE.contains(&at.as_str()) {
            continue;
        }
        let text = std::fs::read_to_string(file).expect("a Rust file");
        if writes_acceptances(&text) {
            writers.push(at);
        }
    }
    writers.sort();

    let unnamed: Vec<&String> = writers
        .iter()
        .filter(|at| !WRITERS.contains(&at.as_str()))
        .collect();
    assert!(
        unnamed.is_empty(),
        "these files write the person's lock acceptances, and only the window's accept press \
         may (name it in WRITERS): {unnamed:?}"
    );
    for writer in WRITERS {
        assert!(
            !NEVER.iter().any(|part| writer.contains(part)),
            "{writer} is a CLI, MCP or link path, which never writes acceptances"
        );
    }
}
