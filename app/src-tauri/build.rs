// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Tauri's build step, handed the app's commands so the IPC is an allow-list (ADR 0052).

use std::fs;
use std::path::PathBuf;

// The one list of commands (`src/ipc_commands.rs`), the same file the crate registers them from.
include!("src/ipc_commands.rs");

fn main() {
    println!("cargo:rerun-if-changed=src/ipc_commands.rs");
    let (value_free, vault_values) = app_commands!(command_names);
    // What only a scenario test asks (`e2e_only`), allowed in the `e2e` build alone, as
    // value-free: in every other build no permission names it, so no capability can grant it.
    let value_free: &'static [&'static str] = if std::env::var_os("CARGO_FEATURE_E2E").is_some() {
        Box::leak(
            [value_free, app_commands!(e2e_command_names)]
                .concat()
                .into_boxed_slice(),
        )
    } else {
        value_free
    };
    let every: &'static [&'static str] =
        Box::leak([value_free, vault_values].concat().into_boxed_slice());

    // The two sets the capabilities grant, written from the list rather than beside it, so a
    // command cannot be listed and left ungranted, or granted and never listed.
    let sets = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"))
        .join("app-permissions");
    fs::create_dir_all(&sets).expect("a directory for the app's permission sets");
    fs::write(
        sets.join("sets.toml"),
        [
            set(
                "value-free",
                "Every app command that hands the window no secret's value.",
                value_free,
            ),
            set(
                "vault-values",
                "A vault's reveal and copy, which put a secret's value where the window can reach \
                 it, and a vault's sign-in set-up, which takes a credential from the window and \
                 uses it (ADR 0052, amended 2026-10-09). Granted to charter's own windows only.",
                vault_values,
            ),
        ]
        .concat(),
    )
    .expect("the app's permission sets are written");
    let pattern: &'static str = Box::leak(format!("{}/*.toml", sets.display()).into_boxed_str());

    // The config `tauri build --config` merges in (TAURI_CONFIG, the e2e build's capability
    // among it), as a file `src/lib.rs` includes, so rustc's dep-info names it and a compile
    // cache keys on it (#7737). tauri-build reruns this script when the variable changes.
    let out = PathBuf::from(std::env::var("OUT_DIR").expect("cargo sets OUT_DIR"));
    fs::write(
        out.join("tauri-config.json"),
        std::env::var("TAURI_CONFIG").unwrap_or_default(),
    )
    .expect("the merged config is written");

    tauri_build::try_build(
        tauri_build::Attributes::new().app_manifest(
            tauri_build::AppManifest::new()
                .commands(every)
                .permissions_path_pattern(pattern),
        ),
    )
    .expect("tauri-build");
}

/// A permission set granting `allow-<command>` for each command, in Tauri's TOML.
fn set(identifier: &str, description: &str, commands: &[&str]) -> String {
    let permissions: Vec<String> = commands
        .iter()
        .map(|command| format!("\"allow-{}\"", command.replace('_', "-")))
        .collect();
    format!(
        "[[set]]\nidentifier = \"{identifier}\"\ndescription = \"{description}\"\npermissions = [{}]\n\n",
        permissions.join(", ")
    )
}
