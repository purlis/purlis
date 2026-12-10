// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's acceptances of a repo's lock are written by the window's accept press alone**
//! (#9434, made structural by #9449). The store's writes are private to
//! `forge/lock/accepted.rs`, and its one way out, `accepted::press`, exists only in a build with
//! purlis-core's `window-press` feature. So who may write is who may turn that feature on, and
//! this test reads it from every manifest of the workspace: the app alone, never the CLI (which
//! is also the MCP server, `purlis mcp`, and the link handler) nor any other crate. The
//! workspace's plain build leaves the app out (`default-members`), so it builds purlis-core with
//! no `press` at all, and a write from the CLI does not compile.
//!
//! Inside the app, the window's accept command is the one caller: a file of the app that calls
//! `press::` is named in [`APP_WRITERS`] (the store locks its file only within one process, so a
//! second caller would need a file lock first).

use std::path::Path;

use super::seven_unsafe_blocks::rust_files;

/// The feature of purlis-core that holds the one way to write acceptances.
const FEATURE: &str = "window-press";

/// The one manifest that may turn [`FEATURE`] on, from the repo's root.
const THE_APP: &str = "app/src-tauri/Cargo.toml";

/// The files of the app that may call `press::`: the window's accept command, once G12b lands
/// it. Each name is a path from the repo's root.
const APP_WRITERS: &[&str] = &[];

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every workspace member's manifest, by its path from the root.
fn member_manifests() -> Vec<String> {
    let text = std::fs::read_to_string(root().join("Cargo.toml")).expect("the workspace manifest");
    let manifest: toml::Table = text.parse().expect("the workspace manifest parses");
    manifest["workspace"]["members"]
        .as_array()
        .expect("the workspace lists its members")
        .iter()
        .map(|member| format!("{}/Cargo.toml", member.as_str().expect("a member path")))
        .collect()
}

/// Whether `manifest` turns purlis-core's [`FEATURE`] on, in any dependency table (plain, dev,
/// build, or a target's), or names it from a feature of its own.
fn turns_the_press_on(manifest: &toml::Table) -> bool {
    fn in_deps(deps: Option<&toml::Value>) -> bool {
        deps.and_then(toml::Value::as_table)
            .and_then(|deps| deps.get("purlis-core"))
            .and_then(|core| core.get("features"))
            .and_then(toml::Value::as_array)
            .is_some_and(|features| features.iter().any(|f| f.as_str() == Some(FEATURE)))
    }
    let tables = |table: &toml::Table| {
        ["dependencies", "dev-dependencies", "build-dependencies"]
            .iter()
            .any(|key| in_deps(table.get(*key)))
    };
    let targets = manifest
        .get("target")
        .and_then(toml::Value::as_table)
        .is_some_and(|targets| {
            targets
                .values()
                .filter_map(toml::Value::as_table)
                .any(tables)
        });
    let features = manifest
        .get("features")
        .and_then(toml::Value::as_table)
        .is_some_and(|features| {
            features
                .values()
                .filter_map(toml::Value::as_array)
                .flatten()
                .any(|f| f.as_str() == Some(&format!("purlis-core/{FEATURE}")))
        });
    tables(manifest) || targets || features
}

#[test]
fn a_manifest_turns_the_press_on_from_any_dependency_table_or_feature() {
    purlis_core::unsteered!();
    let reads = |text: &str| turns_the_press_on(&text.parse().unwrap());
    assert!(reads(
        "[dependencies]\npurlis-core = { workspace = true, features = [\"window-press\"] }"
    ));
    assert!(reads(
        "[dev-dependencies]\npurlis-core = { path = \"x\", features = [\"window-press\"] }"
    ));
    assert!(reads(
        "[target.'cfg(unix)'.dependencies]\npurlis-core = { features = [\"window-press\"] }"
    ));
    assert!(reads("[features]\nx = [\"purlis-core/window-press\"]"));
    assert!(!reads(
        "[dependencies]\npurlis-core = { workspace = true, features = [\"specta\"] }"
    ));
}

#[test]
fn only_the_app_turns_on_the_one_way_to_write_the_persons_lock_acceptances() {
    purlis_core::unsteered!();
    let root = root();
    let members = member_manifests();
    assert!(members.len() > 10, "the workspace lists {members:?}");
    assert!(members.iter().any(|m| m == THE_APP), "{members:?}");

    let mut turning = Vec::new();
    for member in &members {
        let text = std::fs::read_to_string(root.join(member)).expect("a member manifest");
        if turns_the_press_on(&text.parse().expect("a member manifest parses")) {
            turning.push(member.clone());
        }
    }
    assert_eq!(
        turning,
        [THE_APP],
        "only the window's accept press, in the app, may write the person's lock acceptances"
    );

    // The plain build, which CI's lint and tests run, leaves the app out, so no `press` is in
    // the purlis-core the CLI is built against there.
    let text = std::fs::read_to_string(root.join("Cargo.toml")).expect("the workspace manifest");
    let manifest: toml::Table = text.parse().expect("the workspace manifest parses");
    let defaults: Vec<&str> = manifest["workspace"]["default-members"]
        .as_array()
        .expect("the workspace names its default members")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert!(defaults.contains(&"crates/purlis-cli"), "{defaults:?}");
    assert!(!defaults.contains(&"app/src-tauri"), "{defaults:?}");

    // purlis-core's own default features never include it.
    let core = std::fs::read_to_string(root.join("crates/purlis-core/Cargo.toml")).unwrap();
    let core: toml::Table = core.parse().unwrap();
    let default = core["features"]["default"].as_array().unwrap();
    assert!(
        !default.iter().any(|f| f.as_str() == Some(FEATURE)),
        "{default:?}"
    );
}

/// Whether `text`, a file of the app, calls the press: it names `accepted::press` in code, or
/// calls `press::accept(` or `press::withdraw(` where `press` is a whole name.
fn calls_the_press(text: &str) -> bool {
    let calls = |line: &str| {
        ["press::accept(", "press::withdraw("].iter().any(|call| {
            line.match_indices(call).any(|(at, _)| {
                !line[..at]
                    .chars()
                    .next_back()
                    .is_some_and(|c| c.is_alphanumeric() || c == '_')
            })
        })
    };
    text.lines()
        .map(str::trim_start)
        .filter(|line| !line.starts_with("//"))
        .any(|line| line.contains("accepted::press") || calls(line))
}

#[test]
fn inside_the_app_only_the_window_accept_command_calls_the_press() {
    purlis_core::unsteered!();
    assert!(calls_the_press(
        "accepted::press::accept(&store, &place, id, &gaps, now)?;"
    ));
    assert!(calls_the_press(
        "use purlis_core::forge::lock::accepted::press;"
    ));
    assert!(calls_the_press("press::withdraw(&store, &place)?;"));
    assert!(!calls_the_press("// press::accept is the window's"));
    assert!(!calls_the_press("policypress::accept_project_policy,"));

    let root = root();
    let mut files = Vec::new();
    rust_files(&root.join("app/src-tauri"), &mut files);
    assert!(files.len() > 50, "the walk found {} files", files.len());
    let mut callers: Vec<String> = files
        .iter()
        .filter(|file| calls_the_press(&std::fs::read_to_string(file).expect("a Rust file")))
        .map(|file| {
            file.strip_prefix(&root)
                .unwrap_or(file)
                .to_string_lossy()
                .replace('\\', "/")
        })
        .collect();
    callers.sort();
    assert_eq!(
        callers, APP_WRITERS,
        "only the window's accept command calls the press (name it in APP_WRITERS)"
    );
}
