// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's acceptances of a repo's lock are written by the window's accept press alone**
//! (#9434, made structural by #9449). The store's writes are private to
//! `forge/lock/accepted.rs`, and its one way out, `accepted::press`, exists only in a build with
//! purlis-core's `window-press` feature. Two checks hold that:
//!
//! 1. **Who turns the feature on** is read from every manifest: the app alone, never the CLI
//!    (which is also the MCP server, `purlis mcp`, and the link handler) nor any other crate,
//!    by any spelling Cargo takes (the workspace's own dependency line, a renamed dependency, a
//!    feature of another crate, or a feature of purlis-core that implies it). A build of the CLI
//!    alone (`cargo build -p purlis-cli`, the workspace's default members) then has no `press`.
//! 2. **Who names `press`** is read from every Rust source outside the app. The feature is not
//!    enough alone: a build of several packages in one cargo run unifies their features, so the
//!    release desktop build, which builds the app and the CLI together, and `cargo clippy
//!    --workspace`, which takes in the app, compile the CLI against a purlis-core that has
//!    `press`. So no source but the app's may name it: a reference to `accepted::press`, a call
//!    of `press::accept` or `press::withdraw`, or a `use` that brings `press` in, however it is
//!    grouped, renamed, split over lines or put behind a `#[cfg(...)]`. This check reads tokens,
//!    with comments and strings taken out, so a spelling no token shows (a macro building the
//!    path) slips past it: it is a lint beside the first check, not a wall.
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

/// The files of the app that may name `press`: the window's accept command, once G12b lands it.
/// Each name is a path from the repo's root.
const APP_WRITERS: &[&str] = &[];

/// The folders of the repo whose Rust sources are read for a reference to `press`: everything
/// with Rust in it but the app.
const SCANNED: &[&str] = &["crates", "operator", "tools"];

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

/// **Whether `manifest` turns purlis-core's [`FEATURE`] on**: from a dependency on it, under its
/// own name or a renamed key, in any dependency table (plain, dev, build, or a target's) or the
/// workspace's own (`[workspace.dependencies]`, which every `workspace = true` line inherits),
/// or from a feature of its own that names it through any of those names (`core/window-press`
/// or `core?/window-press`).
fn turns_the_press_on(manifest: &toml::Table) -> bool {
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
    let names: Vec<(String, &toml::Value)> = tables.into_iter().flat_map(names_of_core).collect();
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
    for dir in ["crates", "app", "operator", "tools"] {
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

/// **Whether `text`, a Rust source, names the press**: a path `accepted::press` (or through an
/// alias of `accepted`), a call of `press::accept` or `press::withdraw`, or a `use` that names
/// both `accepted` (or its alias) and `press` (in a group, under an alias, over several lines,
/// or behind a `#[cfg(...)]`). Another module's `press` (a held act's) is not this one.
fn names_the_press(text: &str) -> bool {
    let tokens = tokens(text);
    let at = |i: usize| tokens.get(i).map(String::as_str);
    // `accepted` and each name a `use … accepted as <name>` gives it.
    let mut store = vec!["accepted".to_owned()];
    for i in 0..tokens.len() {
        if at(i) == Some("accepted")
            && at(i + 1) == Some("as")
            && let Some(alias) = at(i + 2)
        {
            store.push(alias.to_owned());
        }
    }
    let is_store = |token: Option<&str>| token.is_some_and(|t| store.iter().any(|s| s == t));
    let paths = (0..tokens.len()).any(|i| {
        at(i + 1) == Some("::")
            && ((is_store(at(i)) && at(i + 2) == Some("press"))
                || (at(i) == Some("press") && matches!(at(i + 2), Some("accept" | "withdraw"))))
    });
    let mut item: Option<Vec<&str>> = None;
    let mut uses = false;
    for token in &tokens {
        match (token.as_str(), &mut item) {
            ("use", None) => item = Some(Vec::new()),
            (";", Some(words)) => {
                uses |= words.contains(&"press") && words.iter().any(|w| is_store(Some(w)));
                item = None;
            }
            (word, Some(words)) => words.push(word),
            _ => {}
        }
    }
    paths || uses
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
