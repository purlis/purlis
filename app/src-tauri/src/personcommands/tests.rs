// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No chat reaches the person's commands** (F2.1, R-319, R-522; B-3, B-4, B-7): the registry
//! enumerated, one check per route. The child webview's route is `ipc.rs`'s, beside its
//! child-webview test; the chat tool table, the hook socket's asks, the `purlis` subcommands and
//! the trash's readers are read here, from the sources.

use std::path::{Path, PathBuf};

use super::{Kind, REGISTRY, person_only};

/// The person's commands (B-4), as the ledger names them.
const THE_FIFTEEN: [&str; 15] = [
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
];

/// **The trash's readers** (B-7; design §3.5, §7.3), as calls: A3b.1's kept-manifest reader,
/// A4.1's `trash::leftovers`, and M4's question walk, which walks the set-aside entry again
/// (`manifest::again`). A name not yet in the tree is looked for all the same, so the ticket
/// that adds it is held by this test in its own pull request.
const TRASH_READERS: [&str; 3] = ["kept_manifest(", "leftovers(", "manifest::again("];

/// The workspace's root, from the app's crate.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .expect("the repo")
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
            } else if name.ends_with(".rs") && !name.ends_with("tests.rs") && name != "tests.rs" {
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

/// Each place in `dirs`' sources that calls one of `calls`, outside a file of person commands.
fn calls_outside_the_person_s_commands(dirs: &[PathBuf], calls: &[String]) -> Vec<String> {
    let mut found = Vec::new();
    for dir in dirs {
        for path in sources(dir) {
            let source = std::fs::read_to_string(&path).expect("a source");
            if is_the_person_s_alone(&source) {
                continue;
            }
            for (n, line) in source.lines().enumerate() {
                if line.trim_start().starts_with("//") {
                    continue;
                }
                for call in calls {
                    if line.contains(call.as_str()) {
                        found.push(format!("{}:{}: {call}", path.display(), n + 1));
                    }
                }
            }
        }
    }
    found
}

/// Where a chat's routes are written: the app (its hook socket's answers, its chat tools'
/// handling) and the `purlis` binary (every subcommand, the chat tool server among them).
fn chat_routes() -> Vec<PathBuf> {
    let repo = repo();
    vec![
        repo.join("app/src-tauri/src"),
        repo.join("crates/purlis-cli/src"),
    ]
}

#[test]
fn no_chat_reaches_the_person_s_commands_the_list_holds_the_fifteen() {
    // R-522: the list built from the registry's flag is exactly the fifteen.
    let mut list = person_only();
    list.sort_unstable();
    let mut fifteen = THE_FIFTEEN.to_vec();
    fifteen.sort_unstable();
    assert_eq!(list, fifteen);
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
    // A Repos view command the window can invoke is in the registry, with its flag: a new act
    // the window can invoke and the registry does not name fails here.
    let listed = std::fs::read_to_string(repo().join("app/src-tauri/src/ipc_commands.rs"))
        .expect("the command list");
    let repos_modules = [
        "reposmodel::",
        "personcommands::",
        "mergewatch::",
        "reposacts::",
    ];
    let unregistered: Vec<String> = listed
        .lines()
        .map(str::trim)
        .filter(|line| repos_modules.iter().any(|module| line.starts_with(module)))
        .map(|line| {
            line.trim_end_matches(',')
                .rsplit("::")
                .next()
                .unwrap_or("")
                .to_owned()
        })
        .filter(|name| !REGISTRY.iter().any(|entry| entry.name == name))
        .collect();
    assert!(
        unregistered.is_empty(),
        "not in the registry: {unregistered:?}"
    );
}

#[test]
fn no_chat_reaches_the_person_s_commands_by_a_chat_tool_a_hook_s_ask_or_a_subcommand() {
    // R-319 (b), (c): no chat tool's handling, no answer to a hook's ask and no `purlis`
    // subcommand calls a person command's core entry; only the person's own commands do. The
    // subcommands that reach one, which must refuse under a chat's identity, are therefore none
    // on main: the deleting child joins this route once A4.1 registers its core entry here.
    let calls: Vec<String> = REGISTRY
        .iter()
        .filter(|entry| entry.person_only)
        .filter_map(|entry| entry.core)
        .map(|core| format!("{core}("))
        .collect();
    assert!(
        !calls.is_empty(),
        "the registry names a core entry to look for"
    );
    let found = calls_outside_the_person_s_commands(&chat_routes(), &calls);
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
    // R-319 (d), B-7: every call of a trash reader in the app or the binary is in a file of
    // person commands alone.
    let calls: Vec<String> = TRASH_READERS
        .iter()
        .map(|call| (*call).to_owned())
        .collect();
    let found = calls_outside_the_person_s_commands(&chat_routes(), &calls);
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
