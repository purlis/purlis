// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's model keeps its names apart** (M1, #8151; design §7.1, C35, R-280, R-295).
//!
//! - Each type of the read model is defined once, in core's `reposmodel` or `sweep`, and the
//!   Repos view's other modules, in core, in the app and in the window, define none of them
//!   again: the window reads them from the generated bindings (D28.1).
//! - `FolderState::Finished` is not the app's `crate::finished`, the ended-task rows: no file
//!   brings both into scope under one name, whatever the case it is written in.

use std::path::{Path, PathBuf};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn files(at: &Path, ends: &[&str], into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(at) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "node_modules") {
                continue;
            }
            files(&path, ends, into);
        } else if ends.iter().any(|end| path.to_string_lossy().ends_with(end)) {
            into.push(path);
        }
    }
}

// ---------------------------------------------------------------------------------------------
// R-295.

/// A `use` tree's paths, each with the name it binds: `a::{b, c as d}` is `a::b` as `b` and
/// `a::c` as `d`; `a::{self}` is `a` as `a`; `a::*` is `a::*` as `*`.
fn bound(tree: &str) -> Vec<(String, String)> {
    let tree: String = tree.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = Vec::new();
    expand("", &tree, &mut out);
    out
}

fn expand(prefix: &str, tree: &str, out: &mut Vec<(String, String)>) {
    let tree = tree.trim();
    if let Some(open) = tree.find('{') {
        let head = tree[..open].trim().trim_end_matches("::");
        let close = tree
            .rfind('}')
            .filter(|close| *close > open)
            .unwrap_or(tree.len());
        let inner = &tree[open + 1..close];
        let prefix = join(prefix, head);
        let mut depth = 0;
        let mut start = 0;
        for (at, c) in inner.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                ',' if depth == 0 => {
                    expand(&prefix, &inner[start..at], out);
                    start = at + 1;
                }
                _ => {}
            }
        }
        expand(&prefix, &inner[start..], out);
        return;
    }
    if tree.is_empty() {
        return;
    }
    let (path, alias) = match tree.split_once(" as ") {
        Some((path, alias)) => (path.trim(), Some(alias.trim())),
        None => (tree, None),
    };
    let path = if path == "self" {
        prefix.to_owned()
    } else {
        join(prefix, path)
    };
    let name = alias
        .map(str::to_owned)
        .unwrap_or_else(|| path.rsplit("::").next().unwrap_or("").to_owned());
    out.push((path, name));
}

fn join(prefix: &str, path: &str) -> String {
    match (prefix.is_empty(), path.is_empty()) {
        (true, _) => path.to_owned(),
        (_, true) => prefix.to_owned(),
        _ => format!("{prefix}::{path}"),
    }
}

/// Each `use` statement of `source`, what follows `use` up to its `;`: a line that starts one,
/// read on until it ends.
fn uses(source: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut open: Option<String> = None;
    for line in source.lines() {
        let trimmed = line.trim_start();
        if open.is_none() {
            let rest = trimmed
                .strip_prefix("pub(crate) ")
                .or_else(|| trimmed.strip_prefix("pub(super) "))
                .or_else(|| trimmed.strip_prefix("pub "))
                .unwrap_or(trimmed);
            if let Some(tree) = rest.strip_prefix("use ") {
                open = Some(tree.to_owned());
            } else {
                continue;
            }
        } else if let Some(statement) = open.as_mut() {
            statement.push(' ');
            statement.push_str(trimmed);
        }
        if let Some(statement) = open.take_if(|s| s.contains(';')) {
            out.push(statement.split(';').next().unwrap_or("").to_owned());
        }
    }
    out
}

/// The names `source` binds to the ended-task module and to the model's finished state, lower
/// cased, where any is both.
fn both_finisheds(source: &str) -> Vec<String> {
    let mut module = Vec::new();
    let mut state = Vec::new();
    for statement in uses(source) {
        for (path, name) in bound(&statement) {
            let path = path.trim_start_matches("::");
            if matches!(
                path,
                "crate::finished" | "purlis_core::finished" | "super::finished"
            ) {
                module.push(name.to_lowercase());
            }
            if path.ends_with("FolderState::Finished") {
                state.push(name.to_lowercase());
            }
            if path.ends_with("FolderState::*") {
                state.push("finished".to_owned());
            }
        }
    }
    module.retain(|name| state.contains(name));
    module
}

/// **No file imports both finisheds under one name** (R-295, C35), in the app's Rust and
/// core's: shown red by the planted imports below.
#[test]
fn no_file_imports_both_finisheds_under_one_name() {
    purlis_core::unsteered!();
    // Planted: each binds one name to both.
    for (planted, name) in [
        (
            "use crate::finished;\nuse crate::reposmodel::FolderState::Finished;\n",
            "finished",
        ),
        (
            "use crate::finished::{self, NotFinished};\nuse purlis_core::reposmodel::FolderState::*;\n",
            "finished",
        ),
        (
            "use purlis_core::{\n    finished,\n    reposmodel::{FolderState::{Finished, Gone}, Facts},\n};\n",
            "finished",
        ),
        (
            "use crate::finished as ended;\nuse crate::reposmodel::FolderState::Finished as Ended;\n",
            "ended",
        ),
    ] {
        assert_eq!(both_finisheds(planted), [name], "{planted}");
    }
    // Apart, or one of them only: allowed.
    for apart in [
        "use crate::finished::NotFinished;\nuse crate::reposmodel::FolderState;\n",
        "use crate::finished as ended;\nuse crate::reposmodel::FolderState::Finished;\n",
        "use crate::finished;\n",
    ] {
        assert!(both_finisheds(apart).is_empty(), "{apart}");
    }

    let mut sources = Vec::new();
    files(&root().join("app/src-tauri/src"), &[".rs"], &mut sources);
    files(
        &root().join("crates/purlis-core/src"),
        &[".rs"],
        &mut sources,
    );
    assert!(sources.len() > 100, "the Rust sources are found");
    let found: Vec<String> = sources
        .iter()
        .filter_map(|file| {
            let source = std::fs::read_to_string(file).ok()?;
            let both = both_finisheds(&source);
            (!both.is_empty()).then(|| format!("{}: {both:?}", file.display()))
        })
        .collect();
    assert!(
        found.is_empty(),
        "FolderState::Finished and crate::finished under one name (C35):\n{}",
        found.join("\n")
    );
}

// ---------------------------------------------------------------------------------------------
// R-280.

/// The read model's types (design §7.1), each defined once.
const MODEL_TYPES: &[&str] = &[
    "ReposModel",
    "Disk",
    "Pressure",
    "WaitingTask",
    "MergeWatchState",
    "Proposal",
    "WorkspaceRepos",
    "ReadState",
    "Totals",
    "Counts",
    "RepoFolders",
    "CloneState",
    "RepoHead",
    "Checks",
    "ForgeState",
    "FolderRow",
    "RowKind",
    "Busy",
    "FolderState",
    "RowWords",
    "WorkingKind",
    "FolderNeedsYou",
    "Reason",
    "ReasonKind",
    "Act",
    "RowOwner",
    "Commit",
    "RequestRef",
    "Size",
    "DiskNotice",
    "RemovedEntry",
    "RemovedRestore",
    "SetAsideNote",
    "ConfirmAction",
    "ConfirmList",
    "BranchFate",
    "RemovedWhy",
    "Removal",
    "Because",
    "SetAsideWhy",
    "FailWhy",
];

/// Where they are defined: core's model, its confirm list and its sweep.
const DEFINED_IN: &[&str] = &[
    "crates/purlis-core/src/reposmodel.rs",
    "crates/purlis-core/src/reposmodel/confirm.rs",
    "crates/purlis-core/src/sweep.rs",
];

/// The Repos view's modules: what reads the model, in core, the app and the window.
const THE_VIEW_S: &[&str] = &[
    "crates/purlis-core/src/reposmodel",
    "crates/purlis-core/src/sweep",
    "app/src-tauri/src/reposmodel.rs",
    "app/src-tauri/src/reposmodel",
    "app/src-tauri/src/reposevents.rs",
    "app/src-tauri/src/reposevents",
];

/// The window's Repos view files, by name.
fn the_window_s(path: &Path) -> bool {
    let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
    (name.starts_with("ReposView")
        || name.starts_with("reposView")
        || name.starts_with("reposModel"))
        && !name.contains(".stories.")
        || path.ends_with("ui/dialog/confirmWords.ts")
}

fn defines(source: &str, name: &str, words: &[&str]) -> bool {
    source.lines().any(|line| {
        let line = line.trim_start();
        let line = line
            .strip_prefix("export ")
            .or_else(|| line.strip_prefix("pub(crate) "))
            .or_else(|| line.strip_prefix("pub "))
            .unwrap_or(line);
        words.iter().any(|word| {
            line.strip_prefix(word)
                .and_then(|rest| rest.strip_prefix(' '))
                .and_then(|rest| rest.strip_prefix(name))
                .is_some_and(|rest| {
                    let rest = rest.trim_start();
                    match *word {
                        // `import { type X }` names one; `type X =` defines it.
                        "type" => rest.starts_with('=') || rest.starts_with('<'),
                        _ => {
                            !rest.starts_with(|c: char| c.is_alphanumeric() || c == '_' || c == ',')
                        }
                    }
                })
        })
    })
}

/// **Every model type is defined once** (R-280, design §7.1): in core's `reposmodel` or
/// `sweep`, once, and never again in the Repos view's other modules or hand-written in the
/// window's Repos view files.
#[test]
fn every_model_type_is_defined_once() {
    purlis_core::unsteered!();
    let rust = ["struct", "enum", "type"];
    let mut defined = Vec::new();
    for file in DEFINED_IN {
        let source = std::fs::read_to_string(root().join(file)).expect("a model file");
        defined.push((file, source));
    }
    for name in MODEL_TYPES {
        let at: Vec<&str> = defined
            .iter()
            .filter(|(_, source)| defines(source, name, &rust))
            .map(|(file, _)| **file)
            .collect();
        assert_eq!(at.len(), 1, "{name} is defined once in the model: {at:?}");
    }

    let mut view = Vec::new();
    for place in THE_VIEW_S {
        let at = root().join(place);
        if at.is_file() {
            view.push(at);
        } else {
            files(&at, &[".rs"], &mut view);
        }
    }
    view.retain(|path| !DEFINED_IN.iter().any(|file| path.ends_with(file)));
    assert!(view.len() > 10, "the view's Rust is found");
    let mut window = Vec::new();
    files(&root().join("app/src"), &[".ts", ".tsx"], &mut window);
    window.retain(|path| the_window_s(path));
    assert!(window.len() > 3, "the view's window files are found");

    let mut again = Vec::new();
    for file in &view {
        let source = std::fs::read_to_string(file).expect("a view file");
        for name in MODEL_TYPES {
            if defines(&source, name, &rust) {
                again.push(format!("{}: {name}", file.display()));
            }
        }
    }
    for file in &window {
        let source = std::fs::read_to_string(file).expect("a window file");
        for name in MODEL_TYPES {
            if defines(&source, name, &["type", "interface"]) {
                again.push(format!("{}: {name}", file.display()));
            }
        }
    }
    assert!(
        again.is_empty(),
        "a model type defined again; read it from the model (R-280):\n{}",
        again.join("\n")
    );
    // A planted copy is found.
    assert!(defines(
        "export interface RowWords {",
        "RowWords",
        &["type", "interface"]
    ));
    assert!(defines("pub(crate) struct FolderRow {", "FolderRow", &rust));
    assert!(!defines("pub struct FolderRows {", "FolderRow", &rust));
    assert!(!defines(
        "  type FolderRow,",
        "FolderRow",
        &["type", "interface"]
    ));
    assert!(defines(
        "export type FolderRow = {",
        "FolderRow",
        &["type", "interface"]
    ));
}

// ---------------------------------------------------------------------------------------------
// R-248.

/// The names in `source`'s code that say a private size: a word of an identifier, its comments
/// left out.
fn private_sizes(source: &str) -> Vec<String> {
    source
        .lines()
        .map(|line| line.split("//").next().unwrap_or(""))
        .flat_map(|code| code.split(|c: char| !(c.is_alphanumeric() || c == '_')))
        .filter(|word| {
            let plain = word.to_lowercase().replace('_', "");
            plain == "private"
                || ["privatesize", "privatebytes", "privatekb", "exclusivebytes"]
                    .iter()
                    .any(|named| plain.contains(named))
        })
        .map(str::to_owned)
        .collect()
}

/// **No private size is read anywhere** (R-248, D22.3): the model, its commands, its event and
/// the measuring hold `du`'s one figure, and none of them calls for, keeps or sends another.
#[test]
fn no_private_size_is_read_anywhere() {
    purlis_core::unsteered!();
    // Planted: a call, a field and an attribute.
    assert_eq!(
        private_sizes("let n = private_size(&path)?;"),
        ["private_size"]
    );
    assert_eq!(private_sizes("    pub private: Option<f64>,"), ["private"]);
    assert_eq!(
        private_sizes("libc::ATTR_CMNEXT_PRIVATESIZE"),
        ["ATTR_CMNEXT_PRIVATESIZE"]
    );
    assert!(private_sizes("read_private_file(path) // no private size").is_empty());

    let mut sources = Vec::new();
    for place in [
        "crates/purlis-core/src/reposmodel",
        "crates/purlis-core/src/measure",
        "crates/purlis-core/src/sweep",
        "app/src-tauri/src/reposmodel",
        "app/src-tauri/src/reposevents",
        "app/src-tauri/src/measure",
    ] {
        let file = root().join(format!("{place}.rs"));
        assert!(file.is_file(), "{place}.rs is there");
        sources.push(file);
        files(&root().join(place), &[".rs"], &mut sources);
    }
    sources.push(root().join("app/src-tauri/src/foldersapply.rs"));
    // A test may say the word to look for it.
    sources.retain(|path| !path.to_string_lossy().contains("tests"));
    let found: Vec<String> = sources
        .iter()
        .filter_map(|file| {
            let named = private_sizes(&std::fs::read_to_string(file).expect("a source"));
            (!named.is_empty()).then(|| format!("{}: {named:?}", file.display()))
        })
        .collect();
    assert!(
        found.is_empty(),
        "a private size (R-248):\n{}",
        found.join("\n")
    );
}
