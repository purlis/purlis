// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No chat reaches the person's commands** (F2.1, R-319, R-522; B-3, B-4, B-7): the registry
//! enumerated, one check per route. The child webview's route is `ipc.rs`'s, beside its
//! child-webview test; the chat tool table, the hook socket's asks, the `purlis` subcommands and
//! the trash's readers are read here, from the sources.

use std::path::{Path, PathBuf};

use super::{Kind, REGISTRY, person_only};

mod scan;

use scan::{Sought, named_in};

/// The person's commands (B-4), as the ledger names them: its fifteen, and M2b's four carriers
/// (#8168), which the ledger is to add (the pull request's plane rows).
const THE_PERSON_S_COMMANDS: [&str; 19] = [
    "folder_restore",
    "folders_restore",
    "folder_recut",
    "folder_forget",
    "folder_try_again",
    "branch_delete",
    "folders_apply",
    "task_start_anyway",
    "sweep_first_answer",
    "sweep_setting_set",
    "folder_put_back",
    "set_aside_delete",
    "folder_reveal",
    "set_aside_delete_question",
    "branch_delete_question",
    "repo_folder_push",
    "repo_clone_pull",
    "repo_folder_wire_again",
    "repo_branch_merge_when_checks_pass",
];

/// **The trash's readers** (B-7; design §3.5, §7.3): A3b.1's kept-manifest reader (and
/// `Records::kept_manifest`, which reads it), A4.1's `trash::leftovers`, A4.2b's `trash::left`
/// (doctor's), the walk of a set-aside entry again (`manifest::again`), and M4's readers of what
/// Delete it… asks about: the kept walk, and a manifest no line names the digest of. A name not
/// yet in the tree is looked for all the same, so the ticket that adds it is held by this test in
/// its own pull request.
const TRASH_READERS: [Sought; 6] = [
    ("", "kept_manifest"),
    ("", "kept_walk"),
    ("", "unnamed_manifest"),
    ("trash", "leftovers"),
    ("trash", "left"),
    ("manifest", "again"),
];

/// **Where a person command's core entry or a trash reader may be named outside the person's
/// own commands**, each by its file, where it is named (the function whose body holds it, or
/// `use` for an import), and what: the entry's definition, the reader's and the `Records` that
/// carry it, and the removal path's own steps. Anything else in any crate fails: a wrapper
/// beside one of these, a function passed as a value, an import under another name, or a
/// `macro_rules!` after an allowed function, whose body has ended.
///
/// No import of one is allowed anywhere: each is reached by its path, so none is listed with
/// `use`.
const MAY_CALL: &[(&str, &str, &str)] = &[
    // The entry's definition.
    (
        "crates/purlis-core/src/sweep/restore.rs",
        "folder_restore",
        "folder_restore",
    ),
    // `folder_reveal`'s core entry's definition (A4.3, R-124).
    (
        "crates/purlis-core/src/sweep/intent.rs",
        "reveal_set_aside",
        "reveal_set_aside",
    ),
    // The definitions of M4's three core entries (#8170).
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "delete_question",
        "delete_question",
    ),
    (
        "crates/purlis-core/src/sweep/sweeper/asides.rs",
        "put_aside_back",
        "put_aside_back",
    ),
    (
        "crates/purlis-core/src/sweep/sweeper/asides.rs",
        "delete_the_aside",
        "delete_the_aside",
    ),
    // What they read of the trash: the walk the question answers from and the delete compares,
    // where none is kept yet, and the manifest both are compared with.
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "delete_question",
        "kept_walk",
    ),
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "delete",
        "kept_walk",
    ),
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "back_already",
        "kept_walk",
    ),
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "keep_where_none",
        "kept_walk",
    ),
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "keep_walks",
        "kept_walk",
    ),
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "manifest_of",
        "kept_manifest",
    ),
    (
        "crates/purlis-core/src/sweep/setaside.rs",
        "manifest_of",
        "unnamed_manifest",
    ),
    // Those two readers' definitions, and the records that carry them.
    (
        "crates/purlis-core/src/sweep/trash.rs",
        "kept_walk",
        "kept_walk",
    ),
    ("crates/purlis-core/src/sweep.rs", "kept_walk", "kept_walk"),
    (
        "crates/purlis-core/src/sweep/memory.rs",
        "kept_walk",
        "kept_walk",
    ),
    (
        "crates/purlis-core/src/sweep/intent.rs",
        "kept_walk",
        "kept_walk",
    ),
    (
        "crates/purlis-core/src/sweep/trash.rs",
        "unnamed_manifest",
        "unnamed_manifest",
    ),
    (
        "crates/purlis-core/src/sweep/trash.rs",
        "kept_manifest",
        "unnamed_manifest",
    ),
    (
        "crates/purlis-core/src/sweep.rs",
        "unnamed_manifest",
        "unnamed_manifest",
    ),
    (
        "crates/purlis-core/src/sweep/memory.rs",
        "unnamed_manifest",
        "unnamed_manifest",
    ),
    (
        "crates/purlis-core/src/sweep/intent.rs",
        "unnamed_manifest",
        "unnamed_manifest",
    ),
    // `folders_apply`'s core entry's definition (F2.2, #8164).
    (
        "crates/purlis-core/src/sweep/sweeper/applying.rs",
        "apply_the_list",
        "apply_the_list",
    ),
    // `task_start_anyway`'s entry's definition (D5, #8208).
    (
        "app/src-tauri/src/diskwait.rs",
        "start_anyway",
        "start_anyway",
    ),
    // The reader's definition, `Records::kept_manifest` (the trait, its stand-ins, and the
    // records that keep them).
    (
        "crates/purlis-core/src/sweep/trash.rs",
        "kept_manifest",
        "kept_manifest",
    ),
    (
        "crates/purlis-core/src/sweep.rs",
        "kept_manifest",
        "kept_manifest",
    ),
    (
        "crates/purlis-core/src/sweep/memory.rs",
        "kept_manifest",
        "kept_manifest",
    ),
    (
        "crates/purlis-core/src/sweep/intent.rs",
        "kept_manifest",
        "kept_manifest",
    ),
    (
        "crates/purlis-core/src/sweep/sweeper.rs",
        "kept_manifest",
        "kept_manifest",
    ),
    // The removal path's own steps (design §3.4): step 8's walk, and step 10's.
    (
        "crates/purlis-core/src/sweep/removing.rs",
        "unchanged_since_judged",
        "manifest::again",
    ),
    (
        "crates/purlis-core/src/sweep/removing/moving.rs",
        "through_the_trash",
        "manifest::again",
    ),
    (
        "crates/purlis-core/src/sweep/removing/moving.rs",
        "delete",
        "kept_manifest",
    ),
    // `purlis doctor`'s leftovers rows (R-501), which only read and size what purlis left, and
    // say "purlis cannot read this from a chat" in a chat's run.
    (
        "crates/purlis-core/src/doctor/left.rs",
        "leftovers",
        "trash::left",
    ),
];

/// The workspace's root, from the app's crate.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repo")
}

/// **Every place a chat's route could be written** (B-3): every crate of the workspace (the
/// session host, the browser engine, the terminal and the core among them) and the app.
fn chat_routes() -> Vec<PathBuf> {
    let repo = repo();
    let mut dirs = vec![repo.join("app/src-tauri/src")];
    let mut crates: Vec<PathBuf> = std::fs::read_dir(repo.join("crates"))
        .expect("the crates")
        .flatten()
        .map(|entry| entry.path().join("src"))
        .filter(|src| src.is_dir())
        .collect();
    crates.sort();
    dirs.extend(crates);
    dirs
}

/// Every Rust source under `dir`, its tests left out.
fn sources(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(at) = stack.pop() {
        for entry in std::fs::read_dir(&at).expect("a source folder").flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            if path.is_dir() {
                if name != "tests" {
                    stack.push(path);
                }
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") {
                found.push(path);
            }
        }
    }
    found.sort();
    found
}

/// The names of the `#[tauri::command]` functions of `source`.
fn commands_in(source: &str) -> Vec<String> {
    let mut names = Vec::new();
    let mut lines = source.lines();
    while let Some(line) = lines.next() {
        if !line.trim_start().starts_with("#[tauri::command") {
            continue;
        }
        for next in lines.by_ref() {
            let next = next.trim_start();
            if next.starts_with("#[") || next.starts_with("///") {
                continue;
            }
            let signature = next
                .trim_start_matches("pub(crate) ")
                .trim_start_matches("pub ")
                .trim_start_matches("async ");
            if let Some(rest) = signature.strip_prefix("fn ") {
                names.push(rest.split(['(', '<']).next().unwrap_or("").to_owned());
            }
            break;
        }
    }
    names
}

/// **Whether `source` may call a person command's core entry or a trash reader**: it holds at
/// least one command, and every command it holds is a person command. Anything else, a chat
/// tool, a hook's answer or a subcommand among them, may not.
fn is_the_person_s_alone(source: &str) -> bool {
    let commands = commands_in(source);
    let person = person_only();
    !commands.is_empty()
        && commands
            .iter()
            .all(|command| person.contains(&command.as_str()))
}

/// **Each place in `dirs`' sources that names one of `sought`**, outside a file of person
/// commands and outside [`MAY_CALL`]: `file:line: name (in …)`.
fn named_outside_the_person_s_commands(dirs: &[PathBuf], sought: &[Sought]) -> Vec<String> {
    let repo = repo();
    let mut found = Vec::new();
    for dir in dirs {
        for path in sources(dir) {
            let source = std::fs::read_to_string(&path).expect("a source");
            if is_the_person_s_alone(&source) {
                continue;
            }
            let file = path
                .strip_prefix(&repo)
                .unwrap_or(&path)
                .to_string_lossy()
                .replace('\\', "/");
            found.extend(outside_may_call(&file, &source, sought));
        }
    }
    found
}

/// [`named_in`] of one file, less what [`MAY_CALL`] allows there.
fn outside_may_call(file: &str, source: &str, sought: &[Sought]) -> Vec<String> {
    named_in(source, sought)
        .into_iter()
        .filter(|(_, name, within)| {
            !MAY_CALL
                .iter()
                .any(|(at, where_, what)| *at == file && where_ == within && what == name)
        })
        .map(|(line, name, within)| format!("{file}:{line}: {name} (in {within:?})"))
        .collect()
}

#[test]
fn no_chat_reaches_the_person_s_commands_the_list_holds_the_ledger_s() {
    // R-522: the list built from the registry's flag is exactly the ledger's.
    let mut list = person_only();
    list.sort_unstable();
    let mut ledger = THE_PERSON_S_COMMANDS.to_vec();
    ledger.sort_unstable();
    assert_eq!(list, ledger);
}

#[test]
fn no_chat_reaches_the_person_s_commands_every_act_is_the_person_s() {
    // R-319 (d): an act left off the list fails here.
    let left_off: Vec<&str> = REGISTRY
        .iter()
        .filter(|entry| entry.kind == Kind::Act && !entry.person_only)
        .map(|entry| entry.name)
        .collect();
    assert!(left_off.is_empty(), "acts no chat may reach: {left_off:?}");
    // And each name is registered once.
    let mut names: Vec<&str> = REGISTRY.iter().map(|entry| entry.name).collect();
    names.sort_unstable();
    names.dedup();
    assert_eq!(names.len(), REGISTRY.len(), "a command registered twice");
}

#[test]
fn no_chat_reaches_the_person_s_commands_every_repos_command_the_window_invokes_is_registered() {
    // A Repos view command the window can invoke, from whichever module, is in the registry
    // with its flag: one is told by its name, as design §7.3 names them.
    const REPOS_NAMES: [&str; 13] = [
        "folder_",
        "folders_",
        "branch_delete",
        "sweep_",
        "set_aside_",
        "task_start_anyway",
        "merge_watch_",
        "removed_earlier",
        "proposal_",
        // M2b's carriers (#8168).
        "repo_folder_",
        "repo_clone_",
        "repo_branch_",
        "repo_check_",
    ];
    // Commands of other views whose names start the same way.
    const NOT_THE_REPOS_VIEW: [&str; 2] = [
        // The opener's check that a folder is a project.
        "folder_is_a_project",
        // The inbox's findings set aside.
        "set_aside_inbox_findings",
    ];
    // Every command the window can invoke, as the app registers them: by the last segment of
    // its path, written with a module or not.
    let (value_free, vault_values): (&[&str], &[&str]) = app_commands!(command_names);
    let e2e_only: &[&str] = app_commands!(e2e_command_names);
    let unregistered: Vec<&str> = value_free
        .iter()
        .chain(vault_values)
        .chain(e2e_only)
        .copied()
        .filter(|name| REPOS_NAMES.iter().any(|start| name.starts_with(start)))
        .filter(|name| !NOT_THE_REPOS_VIEW.contains(name))
        .filter(|name| !REGISTRY.iter().any(|entry| entry.name == *name))
        .collect();
    assert!(
        unregistered.is_empty(),
        "not in the registry: {unregistered:?}"
    );
}

#[test]
fn no_chat_reaches_the_person_s_commands_by_a_chat_tool_a_hook_s_ask_or_a_subcommand() {
    // R-319 (b), (c): no chat tool's handling, no answer to a hook's ask, no `purlis`
    // subcommand and nothing the session host serves calls a person command's core entry, in
    // any crate; only the person's own commands and the entry's definition do. A subcommand
    // that reaches one, refused under a chat's identity, is A4.1's deleting child's (#8881).
    let entries: Vec<Sought> = REGISTRY
        .iter()
        .filter(|entry| entry.person_only)
        .filter_map(|entry| entry.core)
        .map(|core| ("", core))
        .collect();
    assert!(
        !entries.is_empty(),
        "the registry names a core entry to look for"
    );
    let found = named_outside_the_person_s_commands(&chat_routes(), &entries);
    assert!(
        found.is_empty(),
        "reached outside the person's commands:\n{}",
        found.join("\n")
    );

    // And no ask of the hook socket is named for one.
    let hookwire =
        std::fs::read_to_string(repo().join("crates/purlis-core/src/hookwire.rs")).expect("asks");
    let asks = hookwire
        .split_once("pub enum Ask {")
        .and_then(|(_, rest)| rest.split_once("\n}\n"))
        .map(|(body, _)| body)
        .expect("the hook socket's asks");
    let camel = |name: &str| -> String {
        name.split('_')
            .map(|word| {
                let mut chars = word.chars();
                chars
                    .next()
                    .map(|first| first.to_uppercase().chain(chars).collect::<String>())
                    .unwrap_or_default()
            })
            .collect()
    };
    let named: Vec<&str> = person_only()
        .into_iter()
        .filter(|name| asks.contains(&format!("    {}", camel(name))))
        .collect();
    assert!(named.is_empty(), "the hook socket asks for {named:?}");
}

#[test]
fn no_chat_reaches_the_person_s_commands_over_a_link() {
    // R-319 (b): no link serves a person command; the UI RPC answers only what it lists.
    let served: Vec<&str> = person_only()
        .into_iter()
        .filter(|name| purlis_session_protocol::ui::SERVED_ON_A_LINK.contains(name))
        .collect();
    assert!(served.is_empty(), "a link serves {served:?}");
}

#[test]
fn no_chat_reaches_the_person_s_commands_the_trash_is_read_only_by_the_person_s_commands() {
    // R-319 (d), B-7: every call of a trash reader in any crate or the app is in a file of
    // person commands alone, or one of the removal path's own (`MAY_CALL`).
    let found = named_outside_the_person_s_commands(&chat_routes(), &TRASH_READERS);
    assert!(
        found.is_empty(),
        "the trash read outside the person's commands:\n{}",
        found.join("\n")
    );
}

#[test]
fn a_file_of_person_commands_is_told_from_any_other() {
    // The oracle's own reading, on fixtures: a file holding a command that is not the person's
    // is no place for a trash reader, and one of the person's commands alone is.
    let person = "#[tauri::command]\n#[specta::specta]\npub async fn folder_restore(x: u8) {}\n";
    let other = "#[tauri::command]\npub fn folder_why_kept() {}\n#[tauri::command]\n\
                 pub(crate) async fn folder_reveal() {}\n";
    assert_eq!(commands_in(other), ["folder_why_kept", "folder_reveal"]);
    assert!(is_the_person_s_alone(person));
    assert!(!is_the_person_s_alone(other));
    assert!(!is_the_person_s_alone("fn helper() { kept_manifest(); }"));
}

#[test]
fn a_name_is_found_however_it_is_reached() {
    // The oracle's own reading, on fixtures: called, passed as a value, imported under another
    // name, its module renamed or opened whole, or after an allowed function's body has ended.
    let found = |source: &str| -> Vec<(usize, String, String)> { named_in(source, &TRASH_READERS) };
    let at = |line: usize, name: &str, within: &str| (line, name.to_owned(), within.to_owned());
    assert_eq!(
        found("fn a() {\n    kept_manifest(x);\n}\n"),
        [at(2, "kept_manifest", "a")]
    );
    assert_eq!(
        found("fn a() {\n    let f = kept_manifest;\n    xs.map(trash::leftovers);\n}\n"),
        [at(2, "kept_manifest", "a"), at(3, "trash::leftovers", "a")]
    );
    assert_eq!(
        found("use crate::sweep::trash::kept_manifest as km;\nfn a() { km(); }\n"),
        [at(1, "kept_manifest", "use")]
    );
    assert_eq!(
        found("use crate::sweep::{\n    trash::leftovers as l,\n    manifest as m,\n};\n"),
        [
            at(1, "trash::leftovers", "use"),
            at(1, "manifest::again", "use")
        ]
    );
    assert_eq!(
        found("use super::manifest::*;\n"),
        [at(1, "manifest::again", "use")]
    );
    // An allowed function's body ends at its brace: what follows is no part of it.
    assert_eq!(
        found(
            "fn kept_manifest(&self) -> u8 {\n    1\n}\n\
             macro_rules! m { () => { kept_manifest(s) }; }\n\
             static F: fn() = || { kept_manifest(s); };\n"
        ),
        [
            at(1, "kept_manifest", "kept_manifest"),
            at(4, "kept_manifest", ""),
            at(5, "kept_manifest", "")
        ]
    );
    // A trait's declaration has no body; the next function is its own.
    assert_eq!(
        found("trait R {\n    fn kept_manifest(&self);\n    fn b(&self) { kept_manifest(); }\n}\n"),
        [
            at(2, "kept_manifest", "kept_manifest"),
            at(3, "kept_manifest", "b")
        ]
    );
    // Not code: a comment, a string, a word that only holds the name, a module's own import.
    assert_eq!(
        found(
            "// kept_manifest(\nfn a() { \"kept_manifest(\"; r#\"trash::leftovers\"#; '{'; }\n\
             fn b() { my_kept_manifest(); again(); }\nuse crate::sweep::manifest;\n"
        ),
        []
    );
}
