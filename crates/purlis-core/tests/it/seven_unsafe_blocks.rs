// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Seven audited `unsafe` places in the whole workspace, each one the operator allowed by name,
//! and an eighth that only a generator writes.**
//!
//! `unsafe_code` is `deny` rather than `forbid` for exactly six functions and one module:
//!
//! 1. `purlis_core::executor::inherit_nothing_else`, the `pre_exec` that closes every
//!    descriptor an extension's program would otherwise inherit (the operator, 2026-09-23:
//!    "Allow one audited block").
//! 2. `purlis_same_user`'s `ancestry::pidinfo::read`, the `proc_pidinfo` call that reads a
//!    process's parent and start time in-process on macOS, where it was one `/bin/ps` run per
//!    hook line before (the operator's ruling D-1407-8, 2026-10-07: a second audited block,
//!    in `purlis-same-user`, for `proc_pidinfo`).
//! 3. `purlis_linux_sandbox`'s `linux::notify::raw`, the seccomp notification calls the Linux
//!    sandbox's supervisor makes (the operator's ruling of 2026-10-16, #1040: one more small,
//!    isolated, audited `unsafe` module, with no new C dependency).
//! 4. `purlis-app`'s `specimen::photograph::snapshot`, WebKit's snapshot of the theme
//!    specimen's webview on macOS, which only `unsafe` reaches (the operator's ruling of
//!    2026-10-17, #2330: a fourth audited block, for the specimen snapshot).
//! 5. `purlis-crash-handler`'s `attach::on_crash`, the one call of crash-handler's `unsafe fn`
//!    `make_crash_event` that attaches the native crash handler (the operator's ruling of
//!    2026-11-10, #5691: own minidumper-child's glue, at the cost of one commented `unsafe`
//!    call; ADR 0083 as amended that day).
//! 6. `purlis_same_user`'s `win_ffi`, the Windows-only module of Win32 security and process
//!    calls: a token's SID, a file's owner and DACL, a process's parent and creation time (the
//!    operator's ruling D27.4, 2026-11-30, #8278; ADR 0031 as amended that day; a named pipe's
//!    client is T5.2b's, D27.6), and the NTFS change time G1's ruling allowed (D27.1, #8346), kept in the same
//!    module so it is no seventh place. The module is allowed whole, by its one inner `allow`, because each call sits in
//!    a small safe function of its own; every block in it carries a `SAFETY` comment just above
//!    it, and it writes no `unsafe fn`, `impl`, `trait` or `extern`.
//! 7. `purlis_same_user`'s `volume::apple::call`, the one `getattrlist(ATTR_VOL_UUID)` call that
//!    names the volume a clone is on, which a clone's key holds in place of `st_dev`, which a
//!    reboot deals out again (the operator's rulings of 2026-11-30 and 2026-12-01, #8359: a
//!    single call behind a small safe wrapper, as for `proc_pidinfo`, made the seventh place once
//!    `win_ffi` had landed as the sixth).
//!
//! The eighth is no place in a source file: the code UniFFI's macros generate in `ios/bridge`, the
//! iPhone app's bridge from Swift to the client protocol's Rust (the operator's ruling of
//! 2026-12-19, #9910). No `unsafe` is written there by hand. So this reads every Rust file under
//! `ios/` too, and holds UniFFI to that one crate ([`UNIFFI_CRATE`]).
//!
//! `deny` can be allowed anywhere, so this is what stops another allow from arriving unnoticed:
//! it reads every Rust file in the workspace and in `ios/`, and fails on any `unsafe` block,
//! function, impl, trait, extern or attribute, and any mention of the lint, outside those six
//! functions and that module. Another is a new ruling, not an edit to [`AUDITED`],
//! [`AUDITED_MODULE`] or [`UNIFFI_CRATE`].

use std::path::{Path, PathBuf};

/// One block the operator allowed: the file it is in, the function it is the whole of, and
/// exactly the lines there that write or allow `unsafe`, in order.
struct Audited {
    file: &'static str,
    function: &'static str,
    lines: [&'static str; 2],
}

/// The six, each named. Each is the allow on its function and that function's one block.
const AUDITED: [Audited; 6] = [
    Audited {
        file: "crates/purlis-core/src/executor.rs",
        function: "fn inherit_nothing_else(",
        lines: ["unsafe_code,", "unsafe {"],
    },
    Audited {
        file: "crates/same-user/src/ancestry.rs",
        function: "fn read(",
        lines: [
            "unsafe_code,",
            "let got = unsafe { libc::proc_pidinfo(pid, flavor, 0, bytes.as_mut_ptr().cast(), wanted) };",
        ],
    },
    Audited {
        file: "crates/linux-sandbox/src/linux/notify.rs",
        function: "fn raw(",
        lines: ["unsafe_code,", "let got: i64 = unsafe {"],
    },
    Audited {
        file: "app/src-tauri/src/specimen.rs",
        function: "fn snapshot(",
        lines: ["unsafe_code,", "unsafe {"],
    },
    Audited {
        file: "crates/crash-handler/src/attach.rs",
        function: "fn on_crash(",
        lines: ["unsafe_code,", "unsafe {"],
    },
    Audited {
        file: "crates/same-user/src/volume.rs",
        function: "fn call(",
        lines: ["unsafe_code,", "let got = unsafe {"],
    },
];

/// The one module the operator allowed whole: its file, and how many audited blocks it holds,
/// so a block added to it is a change this file says too.
struct AuditedModule {
    file: &'static str,
    /// Where it is declared, and the line just above the declaration, which keeps it Windows'.
    declared_in: &'static str,
    declaration: [&'static str; 2],
    blocks: usize,
}

const AUDITED_MODULE: AuditedModule = AuditedModule {
    file: "crates/same-user/src/win_ffi.rs",
    declared_in: "crates/same-user/src/lib.rs",
    declaration: ["#[cfg(windows)]", "mod win_ffi;"],
    blocks: 18,
};

/// What counts as writing `unsafe` code, or allowing it, on a line that is not a comment.
fn is_unsafe(line: &str) -> bool {
    let code = line.trim_start();
    if code.starts_with("//") {
        return false;
    }
    let words = [
        "unsafe {",
        "unsafe fn",
        "unsafe impl",
        "unsafe trait",
        "unsafe extern",
        // `#[unsafe(no_mangle)]` and its kind: an export written by hand.
        "#[unsafe(",
    ];
    words.iter().any(|word| code.contains(word))
        || code.contains("unsafe_code")
        || code.contains("unsafe_op_in_unsafe_fn")
}

pub(crate) fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if name == "target" || name == "node_modules" || name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            rust_files(&path, into);
        } else if name.ends_with(".rs") {
            into.push(path);
        }
    }
}

/// What is wrong with the audited module's `text`, line by line: its allow must be its first
/// code, an inner `#![allow(` with `unsafe_code,` on the line after it, and nothing else in it
/// may allow the lint; every other line that writes `unsafe` is a block (`unsafe {`), with a
/// `// SAFETY:` comment among the comment lines just above the statement it opens, and no
/// `unsafe fn`, `impl`, `trait` or `extern`.
fn module_faults(text: &str) -> (Vec<String>, usize) {
    let lines: Vec<&str> = text.lines().collect();
    let mut faults = Vec::new();
    let mut blocks = 0;
    let first_code = lines
        .iter()
        .position(|line| {
            let code = line.trim();
            !code.is_empty() && !code.starts_with("//")
        })
        .unwrap_or(0);
    for (n, line) in lines.iter().enumerate() {
        if !is_unsafe(line) {
            continue;
        }
        let code = line.trim();
        if code.contains("unsafe_code") || code.contains("unsafe_op_in_unsafe_fn") {
            let is_the_allow = code == "unsafe_code,"
                && n == first_code + 1
                && lines[first_code].trim() == "#![allow(";
            if !is_the_allow {
                faults.push(format!(
                    "{}: {code}: the lint is allowed once, at the top",
                    n + 1
                ));
            }
            continue;
        }
        if !code.contains("unsafe {") {
            faults.push(format!("{}: {code}: only blocks are allowed here", n + 1));
            continue;
        }
        let here = code.matches("unsafe").count();
        blocks += here;
        if here > 1 {
            faults.push(format!(
                "{}: {code}: one block a line, each under its own `// SAFETY:` comment",
                n + 1
            ));
        }
        // The comment lines just above the statement this block is in: up past the lines of
        // the statement itself (those that do not end one), to the comment.
        let mut at = n;
        while at > 0 && !lines[at - 1].trim().starts_with("//") {
            let above = lines[at - 1].trim();
            if above.ends_with(';')
                || above.ends_with('}')
                || above.ends_with('{')
                || above.is_empty()
            {
                break;
            }
            at -= 1;
        }
        let documented = lines[..at]
            .iter()
            .rev()
            .take_while(|above| above.trim().starts_with("//"))
            .any(|above| above.trim().starts_with("// SAFETY:"));
        if !documented {
            faults.push(format!(
                "{}: {code}: no `// SAFETY:` comment just above it",
                n + 1
            ));
        }
    }
    (faults, blocks)
}

#[test]
fn the_audited_module_s_rules_refuse_a_block_without_its_reason_and_a_second_allow() {
    purlis_core::unsteered!();
    let good = "//! Head.\n\n#![allow(\n    unsafe_code,\n    reason = \"r\"\n)]\n\nfn a() {\n    // SAFETY: why.\n    let x = unsafe { f() };\n}\n";
    assert_eq!(module_faults(good), (Vec::new(), 1));
    let undocumented = good.replace("    // SAFETY: why.\n", "    // Something else.\n");
    assert_eq!(module_faults(&undocumented).0.len(), 1, "{undocumented}");
    let a_function = format!("{good}unsafe fn g() {{}}\n");
    assert_eq!(module_faults(&a_function).0.len(), 1);
    let a_second_allow = format!("{good}#[allow(unsafe_code)]\nfn h() {{}}\n");
    assert_eq!(module_faults(&a_second_allow).0.len(), 1);
    let allowed_late = good.replace("//! Head.\n\n", "//! Head.\n\nuse x;\n");
    assert_eq!(module_faults(&allowed_late).0.len(), 1, "{allowed_late}");
    // Two blocks on one line are two blocks, and one comment does not cover both.
    let two = good.replace("unsafe { f() };", "unsafe { f() }; let y = unsafe { g() };");
    let (faults, blocks) = module_faults(&two);
    assert_eq!((faults.len(), blocks), (1, 2), "{two}: {faults:?}");
}

/// Whether `line`, outside the audited module's own declaration, reaches that module's file
/// another way: by `#[path]`, `include!`, or a second `mod win_ffi`.
fn reaches_the_module(line: &str) -> bool {
    let code = line.trim_start();
    !code.starts_with("//")
        && (code.contains("win_ffi.rs") || (code.contains("mod win_ffi") && code != "mod win_ffi;"))
}

#[test]
fn the_audited_module_is_reached_only_by_its_one_declaration() {
    purlis_core::unsteered!();
    assert!(reaches_the_module(r#"#[path = "win_ffi.rs"]"#));
    assert!(reaches_the_module(r#"include!("win_ffi.rs");"#));
    assert!(reaches_the_module("pub mod win_ffi;"));
    assert!(!reaches_the_module("mod win_ffi;"));
    assert!(!reaches_the_module("// `win_ffi.rs` says why"));
}

#[test]
fn unsafe_code_appears_only_in_the_six_audited_functions_and_the_one_module() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("crates"), &mut files);
    rust_files(&root.join("app/src-tauri"), &mut files);
    rust_files(&root.join("ios"), &mut files);
    assert!(files.len() > 50, "the walk found {} files", files.len());
    assert!(
        files
            .iter()
            .any(|file| file.ends_with("ios/bridge/src/lib.rs")),
        "the walk does not read the iPhone app's bridge"
    );

    let this = Path::new(file!()).file_name().expect("this file's name");
    let mut found = Vec::new();
    let mut allowed: [Vec<(usize, String)>; 6] = Default::default();
    let mut named: [Vec<usize>; 6] = Default::default();
    let mut module: Vec<String> = Vec::new();
    let mut declared = 0;
    for file in &files {
        if file.file_name() == Some(this) {
            continue;
        }
        let text = std::fs::read_to_string(file).expect("a Rust file");
        let at = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let at = at.trim_start_matches("./").to_owned();
        if at.ends_with(AUDITED_MODULE.file) {
            module.push(text.clone());
            continue;
        }
        if at.ends_with(AUDITED_MODULE.declared_in) {
            let lines: Vec<&str> = text.lines().map(str::trim).collect();
            declared += lines
                .windows(2)
                .filter(|pair| *pair == AUDITED_MODULE.declaration)
                .count();
        }
        let mods = text
            .lines()
            .filter(|line| line.trim() == "mod win_ffi;")
            .count();
        if mods > 0 && !at.ends_with(AUDITED_MODULE.declared_in) {
            found.push(format!("{at}: declares a `win_ffi` of its own"));
        }
        for (n, line) in text.lines().enumerate() {
            if reaches_the_module(line) {
                found.push(format!(
                    "{at}:{}: reaches the audited module: {}",
                    n + 1,
                    line.trim()
                ));
            }
        }
        let audited = AUDITED
            .iter()
            .position(|audited| at.ends_with(audited.file));
        for (n, line) in text.lines().enumerate() {
            if let Some(which) = audited
                && line.trim_start().starts_with(AUDITED[which].function)
            {
                named[which].push(n + 1);
            }
            if is_unsafe(line) {
                match audited {
                    Some(which) => allowed[which].push((n + 1, line.trim().to_owned())),
                    None => found.push(format!("{at}:{}: {}", n + 1, line.trim())),
                }
            }
        }
    }

    assert!(
        found.is_empty(),
        "unsafe code outside the seven audited places (see the workspace Cargo.toml), or written \
         by hand under ios/, where only UniFFI's macros may make it:\n{}",
        found.join("\n")
    );
    let file = AUDITED_MODULE.file;
    let [text] = &module[..] else {
        panic!("the audited module {file} is found {} times", module.len());
    };
    let (faults, blocks) = module_faults(text);
    assert!(
        faults.is_empty(),
        "{file} breaks its audit:\n{}",
        faults.join("\n")
    );
    assert_eq!(
        blocks, AUDITED_MODULE.blocks,
        "{file} holds {blocks} unsafe blocks, and its audit names {}: a block added or taken away is said here too",
        AUDITED_MODULE.blocks
    );
    assert_eq!(
        declared, 1,
        "{file} is declared `#[cfg(windows)] mod win_ffi;` in {} once, and is Windows' alone",
        AUDITED_MODULE.declared_in
    );
    for (which, audited) in AUDITED.iter().enumerate() {
        let (file, function) = (audited.file, audited.function);
        // In each file: the allow on the function, and its one block. Nothing more.
        let lines: Vec<&str> = allowed[which]
            .iter()
            .map(|(_, line)| line.as_str())
            .collect();
        assert_eq!(
            lines, audited.lines,
            "the unsafe in {file} is no longer the one audited block: {:?}",
            allowed[which]
        );
        // And both are the named function's: the allow just above its one definition, and
        // the block within a screen below it.
        let [at] = named[which][..] else {
            panic!(
                "`{function}` is defined {} times in {file}",
                named[which].len()
            );
        };
        let (allow, block) = (allowed[which][0].0, allowed[which][1].0);
        assert!(
            allow < at && at - allow < 6,
            "the allow in {file} (line {allow}) is not on `{function}` (line {at})"
        );
        assert!(
            at < block && block - at < 60,
            "the unsafe block in {file} (line {block}) is not in `{function}` (line {at})"
        );
    }
}

/// The one crate whose UniFFI macros may generate `unsafe` (the eighth exception, 2026-12-19).
const UNIFFI_CRATE: &str = "ios/bridge/Cargo.toml";

/// Whether the manifest `text` names UniFFI on a line, outside a comment.
fn names_uniffi(text: &str) -> bool {
    text.lines()
        .any(|line| line.split('#').next().unwrap_or("").contains("uniffi"))
}

/// Every `Cargo.toml` under `dir`, less build outputs, installed packages, hidden folders and
/// the vendored third-party crates.
fn manifests(dir: &Path, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let name = entry.file_name();
        let name = name.to_string_lossy();
        let skipped = ["target", "node_modules", "vendor"];
        if skipped.contains(&name.as_ref()) || name.starts_with('.') {
            continue;
        }
        if path.is_dir() {
            manifests(&path, into);
        } else if name == "Cargo.toml" {
            into.push(path);
        }
    }
}

#[test]
fn a_manifest_names_uniffi_only_on_a_line_of_code() {
    purlis_core::unsteered!();
    assert!(names_uniffi("uniffi = \"0.33\"\n"));
    assert!(names_uniffi("bindgen = [\"uniffi/cli\"]\n"));
    assert!(!names_uniffi(
        "# the FFI is UniFFI's: uniffi\nserde = \"1\"\n"
    ));
}

#[test]
fn uniffi_generates_code_in_the_iphone_bridge_alone() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut found = Vec::new();
    manifests(&root, &mut found);
    assert!(found.len() > 20, "the walk found {} manifests", found.len());
    let mut naming: Vec<String> = found
        .iter()
        .filter(|file| names_uniffi(&std::fs::read_to_string(file).expect("a manifest")))
        .map(|file| {
            let at = file.strip_prefix(&root).unwrap_or(file);
            at.to_string_lossy().replace('\\', "/")
        })
        .collect();
    naming.sort();
    assert_eq!(
        naming,
        [UNIFFI_CRATE],
        "UniFFI's generated unsafe is allowed in {UNIFFI_CRATE} alone (CLAUDE.md, the eighth exception)"
    );
    // And that crate is the one member of the iPhone app's own workspace.
    let workspace = std::fs::read_to_string(root.join("ios/Cargo.toml")).expect("ios/Cargo.toml");
    assert!(
        workspace
            .lines()
            .any(|line| line.trim() == "members = [\"bridge\"]"),
        "ios/Cargo.toml's workspace is the bridge alone"
    );
}
