// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's acceptances of a repo's lock are written by the window's accept press alone**
//! (#9434, made structural by #9449). The store's writes are private to
//! `forge/lock/accepted.rs`, and its one way out, `accepted::press`, exists only in a build with
//! purlis-core's `window-press` feature. Two checks hold that:
//!
//! 1. **Who turns the feature on** is read from every manifest of the workspace: the app alone, never the CLI
//!    (which is also the MCP server, `purlis mcp`, and the link handler) nor any other crate,
//!    by any spelling Cargo takes (the workspace's own dependency line, a renamed dependency, a
//!    feature of another crate, or a feature of purlis-core that implies it). A build of the CLI
//!    alone (`cargo build -p purlis-cli`, the workspace's default members) then has no `press`.
//! 2. **Who names `press`** is read from every Rust source of the workspace outside the app. The feature is not
//!    enough alone: a build of several packages in one cargo run unifies their features, so the
//!    release desktop build, which builds the app and the CLI together, and `cargo clippy
//!    --workspace`, which takes in the app, compile the CLI against a purlis-core that has
//!    `press`. So no source but the app's may name it: a reference to `accepted::press`, a call
//!    of `press::accept` or `press::withdraw`, a glob import of `accepted`, or, in a file that
//!    names `accepted`, a `press` path or a `use` of `press`, however it is grouped, renamed
//!    (an alias of `accepted` is followed), split over lines or put behind a `#[cfg(...)]`.
//!
//! **This scan is a tripwire for an honest mistake, not a wall.** It reads each `.rs` file's
//! tokens, with comments and strings taken out, so it does not see a macro that builds the
//! path, an `include!` or `#[path]` of a file that is not `.rs`, or source a build script
//! generates. Those are left to review. The walls are elsewhere: the acceptance folder is denied
//! to every chat's sandbox, and any new writer is source code that arrives through a reviewed
//! pull request. Two more pins keep that review short: no workspace member depends on the app,
//! and the store's public items are listed here, so a new public way to write is a diff to read.
//!
//! **What it reads is the workspace's own trees, `crates/` and `app/src-tauri/`** (with the root
//! `Cargo.toml`), each of which runs the Rust suite whenever it changes, so the scan needs no
//! whole-tree guard in CI. `operator/` and `tools/` are left to review: a change there alone runs
//! no Rust suite, and neither links purlis-core (the operator is a workspace of its own that links
//! only the cluster doctor, and the probes under `tools/` link none of purlis).
//!
//! Inside the app, the window's accept command is the one caller: a file of the app that names
//! `press` is listed in [`APP_WRITERS`] (the store locks its file only within one process, so a
//! second caller would need a file lock first).

use std::path::{Path, PathBuf};

use super::seven_unsafe_blocks::rust_files;

/// The feature of purlis-core that holds the one way to write acceptances.
const FEATURE: &str = "window-press";

/// The package whose feature it is.
const CORE: &str = "purlis-core";

/// The one manifest that may turn [`FEATURE`] on, from the repo's root.
const THE_APP: &str = "app/src-tauri/Cargo.toml";

/// The store's own file, which defines `press`.
const THE_STORE: &str = "crates/purlis-core/src/forge/lock/accepted.rs";

/// The files of the app that may name `press`: the window's accept command (G12b). Each name is
/// a path from the repo's root.
const APP_WRITERS: &[&str] = &["app/src-tauri/src/lockpress.rs"];

/// The window's accept and withdraw commands, and Withdraw all (#9507), which call the press.
const PRESS_COMMANDS: &[&str] = &[
    "lock_gap_accept",
    "lock_gap_withdraw",
    "lock_acceptances_withdraw_all",
];

/// Where the app names [`PRESS_COMMANDS`]: their own file, and the window's command handler list.
const NAMING_THE_COMMANDS: &[&str] = &[
    "app/src-tauri/src/ipc_commands.rs",
    "app/src-tauri/src/lockpress.rs",
];

/// The folders of the repo whose Rust sources are read for a reference to `press`: the
/// workspace's crates, the app aside. `operator/` and `tools/` are left to review (see the top).
const SCANNED: &[&str] = &["crates"];

/// The folders of the repo whose manifests are read, beside the root's: the workspace's own.
const MANIFEST_TREES: &[&str] = &["crates", "app/src-tauri"];

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn from_root(file: &Path, root: &Path) -> String {
    file.strip_prefix(root)
        .unwrap_or(file)
        .to_string_lossy()
        .replace('\\', "/")
}

fn parsed(file: &Path) -> toml::Table {
    let text = std::fs::read_to_string(file).unwrap_or_else(|e| panic!("{file:?}: {e}"));
    text.parse()
        .unwrap_or_else(|e| panic!("{file:?} does not parse: {e}"))
}

/// Every `Cargo.toml` under `dir`, third-party sources (`vendor`) and build output left out.
fn manifests(dir: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if ["target", "node_modules", "vendor"].contains(&name.as_ref()) || name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            manifests(&path, into);
        } else if name == "Cargo.toml" {
            into.push(path);
        }
    }
}

/// The names a dependency table gives purlis-core: its own, or a key renamed with
/// `package = "purlis-core"`.
fn names_of_core(deps: Option<&toml::Value>) -> Vec<(String, &toml::Value)> {
    deps.and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .filter(|(key, spec)| {
            *key == CORE || spec.get("package").and_then(toml::Value::as_str) == Some(CORE)
        })
        .map(|(key, spec)| (key.clone(), spec))
        .collect()
}

fn asks_for_the_feature(spec: &toml::Value) -> bool {
    spec.get("features")
        .and_then(toml::Value::as_array)
        .is_some_and(|features| features.iter().any(|f| f.as_str() == Some(FEATURE)))
}

/// Every dependency table of `manifest`: plain, dev and build, each a target's too, and the
/// workspace's own (`[workspace.dependencies]`).
fn dependency_tables(manifest: &toml::Table) -> Vec<Option<&toml::Value>> {
    const TABLES: [&str; 3] = ["dependencies", "dev-dependencies", "build-dependencies"];
    let mut tables: Vec<Option<&toml::Value>> =
        TABLES.iter().map(|key| manifest.get(*key)).collect();
    if let Some(targets) = manifest.get("target").and_then(toml::Value::as_table) {
        for target in targets.values() {
            tables.extend(TABLES.iter().map(|key| target.get(*key)));
        }
    }
    tables.push(
        manifest
            .get("workspace")
            .and_then(|w| w.get("dependencies")),
    );
    tables
}

/// Whether any dependency table of `manifest` names `package`, under its own name or a renamed
/// key.
fn depends_on(manifest: &toml::Table, package: &str) -> bool {
    dependency_tables(manifest)
        .into_iter()
        .filter_map(|deps| deps.and_then(toml::Value::as_table))
        .flatten()
        .any(|(key, spec)| {
            key == package || spec.get("package").and_then(toml::Value::as_str) == Some(package)
        })
}

/// **Whether `manifest` turns purlis-core's [`FEATURE`] on**: from a dependency on it, under its
/// own name or a renamed key, in any dependency table (plain, dev, build, or a target's) or the
/// workspace's own (`[workspace.dependencies]`, which every `workspace = true` line inherits),
/// or from a feature of its own that names it through any of those names (`core/window-press`
/// or `core?/window-press`).
fn turns_the_press_on(manifest: &toml::Table) -> bool {
    let names: Vec<(String, &toml::Value)> = dependency_tables(manifest)
        .into_iter()
        .flat_map(names_of_core)
        .collect();
    if names.iter().any(|(_, spec)| asks_for_the_feature(spec)) {
        return true;
    }
    // A feature names purlis-core by its own name even where no table here does (Cargo then
    // refuses the manifest, which is no reason to pass it here).
    let mut names: Vec<String> = names.into_iter().map(|(name, _)| name).collect();
    names.push(CORE.to_owned());
    manifest
        .get("features")
        .and_then(toml::Value::as_table)
        .is_some_and(|features| {
            features
                .values()
                .filter_map(toml::Value::as_array)
                .flatten()
                .filter_map(toml::Value::as_str)
                .any(|f| {
                    names.iter().any(|name| {
                        f == format!("{name}/{FEATURE}") || f == format!("{name}?/{FEATURE}")
                    })
                })
        })
}

/// The features of purlis-core's own manifest, other than [`FEATURE`], that name it: each would
/// turn it on for whoever asks for that feature.
fn core_features_that_imply_it(core: &toml::Table) -> Vec<String> {
    core.get("features")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .filter(|(name, _)| *name != FEATURE)
        .filter(|(_, list)| {
            list.as_array()
                .into_iter()
                .flatten()
                .any(|f| f.as_str() == Some(FEATURE))
        })
        .map(|(name, _)| name.clone())
        .collect()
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
    assert!(reads(
        "[dependencies]\npurlis-core = { workspace = true }\n[features]\nx = [\"purlis-core?/window-press\"]"
    ));
    // Renamed.
    assert!(reads(
        "[dependencies]\ncore = { package = \"purlis-core\", path = \"x\", features = [\"window-press\"] }"
    ));
    assert!(reads(
        "[dependencies]\ncore = { package = \"purlis-core\", path = \"x\" }\n[features]\nx = [\"core/window-press\"]"
    ));
    // The workspace's own line, which every `workspace = true` inherits.
    assert!(reads(
        "[workspace.dependencies]\npurlis-core = { path = \"x\", features = [\"window-press\"] }"
    ));
    assert!(reads(
        "[workspace.dependencies]\ncore = { package = \"purlis-core\", path = \"x\", features = [\"window-press\"] }"
    ));

    assert!(!reads(
        "[dependencies]\npurlis-core = { workspace = true, features = [\"specta\"] }"
    ));
    assert!(!reads(
        "[dependencies]\nother = { path = \"x\", features = [\"window-press\"] }\n[features]\ny = [\"other/window-press\"]"
    ));

    let core = |text: &str| core_features_that_imply_it(&text.parse().unwrap());
    assert_eq!(
        core("[features]\ndefault = [\"window-press\"]\nwindow-press = []"),
        ["default"]
    );
    assert_eq!(
        core("[features]\napp = [\"specta\", \"window-press\"]\nwindow-press = []"),
        ["app"]
    );
    assert!(core("[features]\ndefault = [\"specta\"]\nwindow-press = []").is_empty());
}

#[test]
fn only_the_app_turns_on_the_one_way_to_write_the_persons_lock_acceptances() {
    purlis_core::unsteered!();
    let root = root();
    let mut files = vec![root.join("Cargo.toml")];
    for dir in MANIFEST_TREES {
        manifests(&root.join(dir), &mut files);
    }
    let read: Vec<String> = files.iter().map(|f| from_root(f, &root)).collect();
    assert!(read.len() > 20, "the walk found {read:?}");
    for must in ["Cargo.toml", THE_APP, "crates/purlis-cli/Cargo.toml"] {
        assert!(read.iter().any(|m| m == must), "{must} is not in {read:?}");
    }

    let mut turning: Vec<String> = files
        .iter()
        .filter(|file| turns_the_press_on(&parsed(file)))
        .map(|file| from_root(file, &root))
        .collect();
    turning.sort();
    assert_eq!(
        turning,
        [THE_APP],
        "only the window's accept press, in the app, may write the person's lock acceptances"
    );

    // No feature of purlis-core implies it, `default` among them, so no crate turns it on by
    // asking for another.
    let core = parsed(&root.join("crates/purlis-core/Cargo.toml"));
    assert!(
        core["features"].get(FEATURE).is_some(),
        "the feature is declared, so this pins a real one"
    );
    assert_eq!(
        core_features_that_imply_it(&core),
        Vec::<String>::new(),
        "a feature of purlis-core that implies {FEATURE} turns it on for whoever asks for it"
    );

    // The CLI's own build, the workspace's default members, leaves the app out.
    let workspace = parsed(&root.join("Cargo.toml"));
    let defaults: Vec<&str> = workspace["workspace"]["default-members"]
        .as_array()
        .expect("the workspace names its default members")
        .iter()
        .filter_map(toml::Value::as_str)
        .collect();
    assert!(defaults.contains(&"crates/purlis-cli"), "{defaults:?}");
    assert!(!defaults.contains(&"app/src-tauri"), "{defaults:?}");
}

#[test]
fn no_crate_depends_on_the_app_so_none_reaches_its_accept_command() {
    purlis_core::unsteered!();
    let reads = |text: &str| depends_on(&text.parse().unwrap(), "purlis-app");
    assert!(reads("[dependencies]\npurlis-app = { path = \"x\" }"));
    assert!(reads(
        "[target.'cfg(unix)'.dev-dependencies]\napp = { package = \"purlis-app\", path = \"x\" }"
    ));
    assert!(reads(
        "[workspace.dependencies]\npurlis-app = { path = \"x\" }"
    ));
    assert!(!reads("[dependencies]\npurlis-core = { path = \"x\" }"));

    let root = root();
    let mut files = vec![root.join("Cargo.toml")];
    for dir in MANIFEST_TREES {
        manifests(&root.join(dir), &mut files);
    }
    let app = parsed(&root.join(THE_APP));
    assert_eq!(
        app["package"]["name"].as_str(),
        Some("purlis-app"),
        "the app's package name is the one pinned here"
    );
    let mut depending: Vec<String> = files
        .iter()
        .filter(|file| depends_on(&parsed(file), "purlis-app"))
        .map(|file| from_root(file, &root))
        .collect();
    depending.sort();
    assert_eq!(
        depending,
        Vec::<String>::new(),
        "a crate that depends on the app could call its accept command"
    );
}

/// **The public items of `text`, a Rust source**, each as `<kind> <name>` (`fn accept`,
/// `struct Acceptances`, `mod press`), in order. A `pub(...)` item is not public; a public
/// field is not an item.
fn public_items(text: &str) -> Vec<String> {
    const KINDS: [&str; 10] = [
        "fn", "struct", "enum", "union", "mod", "type", "const", "static", "trait", "use",
    ];
    let tokens = tokens(text);
    let at = |i: usize| tokens.get(i).map(String::as_str);
    let mut items = Vec::new();
    for i in (0..tokens.len()).filter(|&i| at(i) == Some("pub") && at(i + 1) != Some("(")) {
        // Past `async`, `unsafe`, `extern` and a `const` that is a `const fn`.
        let mut j = i + 1;
        while matches!(at(j), Some("async" | "unsafe" | "extern"))
            || (at(j) == Some("const") && at(j + 1) == Some("fn"))
        {
            j += 1;
        }
        let Some(kind) = at(j).filter(|kind| KINDS.contains(kind)) else {
            continue;
        };
        let name = if kind == "use" {
            tokens[j + 1..]
                .iter()
                .take_while(|t| *t != ";")
                .map(String::as_str)
                .collect::<String>()
        } else {
            at(j + 1).unwrap_or_default().to_owned()
        };
        items.push(format!("{kind} {name}"));
    }
    items
}

#[test]
fn the_stores_public_items_are_these_so_a_new_way_to_write_is_a_reviewed_diff() {
    purlis_core::unsteered!();
    assert_eq!(
        public_items(
            "pub struct A { pub f: u8 }\npub(crate) fn g() {}\npub const fn h() {}\n\
             pub const C: u8 = 1;\npub use x::{y, z};\n// pub fn hidden() {}\nimpl A { pub async fn i() {} }"
        ),
        ["struct A", "fn h", "const C", "use x::{y,z}", "fn i"]
    );

    let root = root();
    let text = std::fs::read_to_string(root.join(THE_STORE)).expect("the store's source");
    assert_eq!(
        public_items(&text),
        [
            "const DIR",
            "fn root",
            "struct Accepted",
            "struct Acceptances",
            "fn at",
            "fn seed",
            "fn read",
            "fn gaps",
            "fn named_as_now",
            "mod press",
            "fn accept",
            "fn withdraw_gap",
            "fn withdraw_all",
        ],
        "a new public item of the store is a way out of it: read it for a write, then list it"
    );
    // `seed` writes, for tests of other crates alone.
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let seed = lines
        .iter()
        .position(|line| line.starts_with("pub fn seed("))
        .expect("the store has its seed");
    assert_eq!(
        lines[seed - 1],
        "#[cfg(feature = \"test-support\")]",
        "the store's seed is built only with purlis-core's test-support feature"
    );
}

/// **`text` with its comments and its string and character literals taken out**, as tokens: each
/// identifier (a raw one without its `r#`), each `::`, and each other punctuation character.
fn tokens(text: &str) -> Vec<String> {
    let chars: Vec<char> = text.chars().collect();
    let mut out = Vec::new();
    let mut i = 0;
    let is_ident = |c: char| c.is_alphanumeric() || c == '_';
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c.is_whitespace() {
            i += 1;
        } else if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    i += 1;
                }
            }
        } else if let Some(end) = raw_string_end(&chars, i) {
            i = end;
        } else if c == '"' || ((c == 'b' || c == 'c') && next == Some('"')) {
            i += if c == '"' { 1 } else { 2 };
            while i < chars.len() && chars[i] != '"' {
                i += if chars[i] == '\\' { 2 } else { 1 };
            }
            i += 1;
        } else if c == '\'' || (c == 'b' && next == Some('\'')) {
            // A character literal (`'x'`, `'\n'`, `b'x'`), else a lifetime or a label.
            let start = if c == 'b' { i + 1 } else { i };
            let body = start + 1;
            let close = if chars.get(body) == Some(&'\\') {
                (body + 2..chars.len().min(body + 12)).find(|&j| chars[j] == '\'')
            } else {
                (chars.get(body + 1) == Some(&'\'')).then_some(body + 1)
            };
            match close {
                Some(close) => i = close + 1,
                None => i = body,
            }
        } else if c == 'r' && next == Some('#') && chars.get(i + 2).is_some_and(|c| is_ident(*c)) {
            i += 2;
        } else if is_ident(c) {
            let start = i;
            while i < chars.len() && is_ident(chars[i]) {
                i += 1;
            }
            out.push(chars[start..i].iter().collect());
        } else if c == ':' && next == Some(':') {
            out.push("::".to_owned());
            i += 2;
        } else {
            out.push(c.to_string());
            i += 1;
        }
    }
    out
}

/// Where a raw string literal starting at `i` (`r"…"`, `r#"…"#`, `br#"…"#`) ends, if one does.
fn raw_string_end(chars: &[char], i: usize) -> Option<usize> {
    let mut j = i;
    if matches!(chars.get(j), Some('b' | 'c')) {
        j += 1;
    }
    if chars.get(j) != Some(&'r') {
        return None;
    }
    if i > 0
        && chars
            .get(i - 1)
            .is_some_and(|c| c.is_alphanumeric() || *c == '_')
    {
        return None;
    }
    j += 1;
    let mut hashes = 0;
    while chars.get(j) == Some(&'#') {
        hashes += 1;
        j += 1;
    }
    if chars.get(j) != Some(&'"') {
        return None;
    }
    j += 1;
    while j < chars.len() {
        if chars[j] == '"' && (1..=hashes).all(|k| chars.get(j + k) == Some(&'#')) {
            return Some(j + 1 + hashes);
        }
        j += 1;
    }
    Some(chars.len())
}

/// The indices of the tokens at the top of the `{ … }` group that opens at `open`.
fn top_of_group(tokens: &[String], open: usize) -> Vec<usize> {
    let mut depth = 0;
    let mut top = Vec::new();
    for (j, token) in tokens.iter().enumerate().skip(open) {
        match token.as_str() {
            "{" => depth += 1,
            "}" => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ if depth == 1 => top.push(j),
            _ => {}
        }
    }
    top
}

/// **Whether `text`, a Rust source, names the press**: a path `accepted::press`, a call of
/// `press::accept` or `press::withdraw`, a glob import of `accepted` (which brings `press` in),
/// or, in a file that names `accepted` in a path or a `use`, `press` followed by `::` or brought
/// in by a `use` (in a group, under an alias, over several lines, or behind a `#[cfg(...)]`).
/// An alias of `accepted` is followed like `accepted`: `accepted as <name>`, and `self as <name>`
/// in a group under it. Another module's `press` (a held act's), in a file that does not name
/// `accepted`, is not this one.
fn names_the_press(text: &str) -> bool {
    let tokens = tokens(text);
    let at = |i: usize| tokens.get(i).map(String::as_str);
    let group_under = |i: usize| -> Vec<usize> {
        if at(i + 1) == Some("::") && at(i + 2) == Some("{") {
            top_of_group(&tokens, i + 2)
        } else {
            Vec::new()
        }
    };
    // `accepted` and each name an alias gives it, until no new one appears.
    let mut store = vec!["accepted".to_owned()];
    loop {
        let is_store = |token: Option<&str>| token.is_some_and(|t| store.iter().any(|s| s == t));
        let mut found: Vec<&str> = Vec::new();
        for i in (0..tokens.len()).filter(|&i| is_store(at(i))) {
            if at(i + 1) == Some("as")
                && let Some(alias) = at(i + 2)
            {
                found.push(alias);
            }
            for j in group_under(i) {
                if at(j) == Some("self")
                    && at(j + 1) == Some("as")
                    && let Some(alias) = at(j + 2)
                {
                    found.push(alias);
                }
            }
        }
        found.retain(|alias| !store.iter().any(|s| s == alias));
        if found.is_empty() {
            break;
        }
        store.extend(found.into_iter().map(str::to_owned));
    }
    let is_store = |token: Option<&str>| token.is_some_and(|t| store.iter().any(|s| s == t));

    let mut uses: Vec<Vec<&str>> = Vec::new();
    let mut item: Option<Vec<&str>> = None;
    for token in &tokens {
        match (token.as_str(), &mut item) {
            ("use", None) => item = Some(Vec::new()),
            (";", Some(_)) => uses.extend(item.take()),
            (word, Some(words)) => words.push(word),
            _ => {}
        }
    }

    let paths = (0..tokens.len()).any(|i| {
        at(i + 1) == Some("::")
            && ((is_store(at(i)) && at(i + 2) == Some("press"))
                || (at(i) == Some("press") && matches!(at(i + 2), Some("accept" | "withdraw"))))
    });
    let glob = (0..tokens.len()).filter(|&i| is_store(at(i))).any(|i| {
        (at(i + 1) == Some("::") && at(i + 2) == Some("*"))
            || group_under(i).into_iter().any(|j| at(j) == Some("*"))
    });
    let names_the_store = (0..tokens.len()).any(|i| {
        is_store(at(i)) && (at(i + 1) == Some("::") || i.checked_sub(1).and_then(at) == Some("::"))
    }) || uses.iter().flatten().any(|word| is_store(Some(word)));
    let press_beside_the_store = names_the_store
        && ((0..tokens.len()).any(|i| at(i) == Some("press") && at(i + 1) == Some("::"))
            || uses.iter().flatten().any(|word| *word == "press"));
    paths || glob || press_beside_the_store
}

#[test]
fn the_scan_sees_the_press_named_any_way_a_token_shows_and_not_in_a_comment_or_a_string() {
    purlis_core::unsteered!();
    for named in [
        "accepted::press::accept(&store, &place, id, &gaps, now)?;",
        "use purlis_core::forge::lock::accepted::press;",
        "press::withdraw(&store, &place)?;",
        "p :: press :: accept(&s, &p, 1, &[], now)",
        "use purlis_core::forge::lock::accepted::{\n    Acceptances,\n    press,\n};",
        "use purlis_core::forge::lock::{\n    accepted::{self, press as p},\n    read,\n};",
        "use purlis_core::forge::lock::accepted::{press as pressed};",
        "#[cfg(feature = \"x\")]\nuse purlis_core::forge::lock::accepted::press;",
        "use purlis_core::forge::lock::accepted as a;\nfn f() { a::press::accept(); }",
        "use purlis_core::forge::lock::accepted as a;\nuse a::press as q;",
        "use purlis_core::forge::lock::{accepted as store};\nfn f() { store::press::withdraw(); }",
        "fn f() { purlis_core::forge::lock::accepted\n    ::press\n    ::accept(); }",
        "use purlis_core::forge::lock::r#accepted::r#press;",
        // A glob import of the store, an alias by `self`, and `press` in a file naming the store.
        "use purlis_core::forge::lock::accepted::*;\nuse press::*;\nfn f() { accept(&s, &p, 1, &[], now); }",
        "use purlis_core::forge::lock::accepted::*;\nuse press as p;\nfn f() { p::accept(&s); }",
        "use purlis_core::forge::lock::accepted::{self as a};\nuse a::press::{accept as go};\nfn f() { go(&s, &p, 1, &[], now); }",
        "use purlis_core::forge::lock::accepted::*;",
        "use purlis_core::forge::lock::{accepted::{Acceptances, *}, read};",
        "use purlis_core::forge::lock::{accepted::{self as a, Acceptances}};\nuse a as b;\nuse b::press as q;",
        "type S = purlis_core::forge::lock::accepted::Acceptances;\nuse super::press::*;",
        "fn f(s: &purlis_core::forge::lock::accepted::Acceptances) {}\nuse x::{press};",
    ] {
        assert!(names_the_press(named), "{named:?}");
    }
    for not_named in [
        "// press::accept is the window's",
        "use crate::support::held_acts::{Fake, press, repo};\nfn f() { press(&held); }",
        "use crate::enforcement::{digest_of, press, press_with_new_key};",
        "/* accepted::press::withdraw( */",
        "/* a /* nested */ accepted::press */",
        "let s = \"accepted::press::accept(\";",
        "let s = r#\"use a::press;\"#;",
        "let c = '\"'; let s = \"press::accept\";",
        "policypress::accept_project_policy,",
        "use purlis_core::forge::lock::accepted::{Acceptances, named_as_now};",
        "fn press() {} fn f() { press(); accepted(); }",
        "fn f<'a>(x: &'a str) -> &'a str { x } // press::accept",
        // `accepted` that is no path: a held act's `press` is not the store's.
        "let accepted = 1;\nfn f() { press::other(); }",
        "use crate::support::held_acts::{Fake, press};\nfn f(accepted: bool) { press(&held); }",
    ] {
        assert!(!names_the_press(not_named), "{not_named:?}");
    }
}

#[test]
fn no_source_outside_the_app_names_the_press() {
    purlis_core::unsteered!();
    let root = root();
    let mut files = Vec::new();
    for dir in SCANNED {
        rust_files(&root.join(dir), &mut files);
    }
    let files: Vec<PathBuf> = files
        .into_iter()
        .filter(|file| !file.components().any(|part| part.as_os_str() == "vendor"))
        .collect();
    assert!(files.len() > 500, "the walk found {} files", files.len());
    let names: Vec<String> = files.iter().map(|f| from_root(f, &root)).collect();
    assert!(
        names.iter().any(|n| n == THE_STORE),
        "the walk missed the store"
    );
    assert!(
        names
            .iter()
            .any(|n| n.starts_with("crates/purlis-cli/src/")),
        "the walk missed the CLI"
    );

    let mut naming: Vec<String> = files
        .iter()
        .zip(names)
        .filter(|(_, name)| name != THE_STORE)
        .filter(|(file, _)| names_the_press(&std::fs::read_to_string(file).expect("a Rust file")))
        .map(|(_, name)| name)
        .collect();
    naming.sort();
    assert_eq!(
        naming,
        Vec::<String>::new(),
        "only the window's accept press, in the app, may name the press: a build of the app \
         beside these unifies the feature, so they would compile"
    );
}

#[test]
fn inside_the_app_only_the_window_accept_command_names_the_press() {
    purlis_core::unsteered!();
    let root = root();
    let mut files = Vec::new();
    rust_files(&root.join("app/src-tauri"), &mut files);
    assert!(files.len() > 50, "the walk found {} files", files.len());
    let mut callers: Vec<String> = files
        .iter()
        .filter(|file| names_the_press(&std::fs::read_to_string(file).expect("a Rust file")))
        .map(|file| from_root(file, &root))
        .collect();
    callers.sort();
    assert_eq!(
        callers, APP_WRITERS,
        "only the window's accept command names the press (name it in APP_WRITERS)"
    );
}

/// **The window's accept command is named only in its own file and the command handler list**
/// (G12b): no other part of the app (a link, a chat's hook, the forge route) calls the function
/// that calls the press. A string (its answer class, its window-only entry) is no call, and the
/// scan's tokens leave strings out.
#[test]
fn the_accept_command_is_named_only_in_its_file_and_the_command_handler_list() {
    purlis_core::unsteered!();
    let root = root();
    let mut files = Vec::new();
    rust_files(&root.join("app/src-tauri"), &mut files);
    for dir in SCANNED {
        rust_files(&root.join(dir), &mut files);
    }
    let mut naming: Vec<String> = files
        .iter()
        .filter(|file| {
            let text = std::fs::read_to_string(file).expect("a Rust file");
            tokens(&text)
                .iter()
                .any(|token| PRESS_COMMANDS.contains(&token.as_str()))
        })
        .map(|file| from_root(file, &root))
        .collect();
    naming.sort();
    assert_eq!(
        naming, NAMING_THE_COMMANDS,
        "only the command handler list may name the window's accept command"
    );
    // Both commands are the window's alone: no link and no chat may send either.
    for command in PRESS_COMMANDS {
        assert!(
            purlis_session_protocol::ui::WINDOW_ONLY.contains(command),
            "{command} is not on the window-only list"
        );
    }
}
