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
//! `ios/` too, holds UniFFI to that one crate ([`UNIFFI_CRATE`]), and pins the iPhone app's
//! workspace: the bridge its one member, `unsafe_code` denied there and the bridge's lints taken
//! from it, and the bridge's dependencies by name ([`BRIDGE_DEPENDENCIES`]).
//!
//! `deny` can be allowed anywhere, so this is what stops another allow from arriving unnoticed:
//! it reads every Rust file in the workspace and in `ios/` as tokens, as the compiler's lexer does
//! (only the repository root's `vendor` and `target`, and the build output Cargo marks, are left
//! out), and fails on any use of the `unsafe` keyword (a block, function, impl, trait, extern,
//! attribute or a macro's) and any mention of the lint, outside those six functions and that
//! module. A comment, a string or a longer word is no hit. Another is a new ruling, not an edit
//! to [`AUDITED`], [`AUDITED_MODULE`] or [`UNIFFI_CRATE`].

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

/// What one token of a Rust file writes: an `unsafe` block, any other use of the keyword (a
/// function, impl, trait, extern block, attribute or a macro's `unsafe $body`), or the lint's
/// name, as an allow or an expect of it writes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Hit {
    Block,
    Keyword,
    Lint,
}

/// Every [`Hit`] in the Rust source `text`, with its line, in order. The text is read as the
/// compiler's macros read it, by proc-macro2's lexer, so `unsafe{`, `unsafe` and its `{` on two
/// lines or with a comment between them are hits, and a comment, a doc comment, a string and a
/// word that only holds the letters (`unsafe_thing`) are not. Text that does not lex is an error.
fn hits(text: &str) -> Result<Vec<(usize, Hit)>, String> {
    // The lexer keeps each text it read for its spans' lines: let go of the last file's first.
    proc_macro2::extra::invalidate_current_thread_spans();
    let stream: proc_macro2::TokenStream = text
        .parse()
        .map_err(|error: proc_macro2::LexError| error.to_string())?;
    let mut into = Vec::new();
    token_hits(stream, &mut into);
    Ok(into)
}

fn token_hits(stream: proc_macro2::TokenStream, into: &mut Vec<(usize, Hit)>) {
    use proc_macro2::{Delimiter, TokenTree};
    let mut trees = stream.into_iter().peekable();
    while let Some(tree) = trees.next() {
        let ident = match tree {
            TokenTree::Group(group) => {
                token_hits(group.stream(), into);
                continue;
            }
            TokenTree::Ident(ident) => ident,
            TokenTree::Punct(_) | TokenTree::Literal(_) => continue,
        };
        let hit = match ident.to_string().as_str() {
            "unsafe" => match trees.peek() {
                Some(TokenTree::Group(next)) if next.delimiter() == Delimiter::Brace => Hit::Block,
                _ => Hit::Keyword,
            },
            "unsafe_code" | "unsafe_op_in_unsafe_fn" => Hit::Lint,
            _ => continue,
        };
        into.push((ident.span().start().line, hit));
    }
}

/// The lines of `text` (counted from 1) that hold a [`Hit`], once each, or why it does not lex.
fn unsafe_lines(text: &str) -> Result<Vec<usize>, String> {
    let mut lines: Vec<usize> = hits(text)?.into_iter().map(|(line, _)| line).collect();
    lines.dedup();
    Ok(lines)
}

#[test]
fn unsafe_is_found_in_every_written_form_and_never_in_a_comment_a_string_or_a_word() {
    purlis_core::unsteered!();
    let written = [
        "fn a() { unsafe { f() } }",
        "fn a() { unsafe{ f() } }",
        "fn a() {\n    unsafe\n    {\n        f()\n    }\n}",
        "fn a() { unsafe /* why */ { f() } }",
        "pub\tunsafe  fn g() {}",
        "unsafe impl Send for T {}",
        "pub unsafe trait T {}",
        "unsafe extern \"C\" { fn h(); }",
        "#[ unsafe (no_mangle) ]\npub extern \"C\" fn i() {}",
        "type F = unsafe extern \"C\" fn();",
        "macro_rules! m { ($b:block) => { unsafe $b }; }",
        "#[allow(unsafe_code)]\nfn j() {}",
        "#![expect(\n    unsafe_op_in_unsafe_fn,\n)]",
        "#[cfg_attr(all(), allow(unsafe_code))]\nfn k() {}",
    ];
    for text in written {
        assert!(
            !hits(text).expect("it lexes").is_empty(),
            "no hit in:\n{text}"
        );
    }
    let not_code = [
        "// unsafe { f() }\nfn a() {}",
        "/* unsafe { f() }\n   #[allow(unsafe_code)] */\nfn a() {}",
        "/// An `unsafe fn` is never written here.\nfn a() {}",
        "//! No `unsafe_code` is allowed.\nfn a() {}",
        "fn a() { f(); // unsafe { trailing }\n}",
        "const S: &str = \"unsafe { f() } unsafe_code\";",
        "const R: &str = r#\"#[allow(unsafe_code)] \"unsafe\" fn\"#;",
        "fn is_unsafe_thing(unsafe_ok: u8) -> u8 { unsafe_ok }",
    ];
    for text in not_code {
        assert_eq!(hits(text), Ok(Vec::new()), "a hit in:\n{text}");
    }
    // The line of each, so a finding names where it is.
    assert_eq!(
        hits("fn a() {\n    unsafe\n    {}\n}\n#[allow(unsafe_code)]\nfn b() {}"),
        Ok(vec![(2, Hit::Block), (5, Hit::Lint)])
    );
    assert!(hits("fn a() { unsafe { \n").is_err());
}

/// Whether a walk from the repository `root` leaves the folder `dir` out: a hidden folder,
/// installed packages, the root's own `vendor` (the vendored third-party crates) and `target`,
/// and a `target` folder Cargo built (it writes a `CACHEDIR.TAG` into each). A folder deeper
/// down that is only named `vendor` or `target` is read like any other.
fn left_out(root: &Path, dir: &Path) -> bool {
    let name = dir
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.starts_with('.') || name == "node_modules" {
        return true;
    }
    if name != "vendor" && name != "target" {
        return false;
    }
    let at_the_root = dir
        .parent()
        .and_then(|parent| std::fs::canonicalize(parent).ok())
        .is_some_and(|parent| std::fs::canonicalize(root).ok() == Some(parent));
    at_the_root || (name == "target" && dir.join("CACHEDIR.TAG").is_file())
}

/// Every file under `dir` whose name `wanted` takes, less the folders [`left_out`] names.
fn walk(root: &Path, dir: &Path, wanted: &dyn Fn(&str) -> bool, into: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if !left_out(root, &path) {
                walk(root, &path, wanted, into);
            }
        } else if wanted(&entry.file_name().to_string_lossy()) {
            into.push(path);
        }
    }
}

fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

pub(crate) fn rust_files(dir: &Path, into: &mut Vec<PathBuf>) {
    walk(&repository_root(), dir, &|name| name.ends_with(".rs"), into);
}

#[test]
fn a_folder_named_vendor_or_target_is_read_below_the_root_and_cargo_s_output_is_not() {
    purlis_core::unsteered!();
    let root = tempfile::tempdir().expect("a folder");
    let root = root.path();
    let make = |file: &str| {
        let path = root.join(file);
        std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
        std::fs::write(&path, "").expect("a file");
    };
    for file in [
        "vendor/third/Cargo.toml",
        "target/debug/Cargo.toml",
        "crate/vendor/Cargo.toml",
        "crate/target/Cargo.toml",
        "crate/src/vendor/Cargo.toml",
        "built/target/CACHEDIR.TAG",
        "built/target/debug/Cargo.toml",
        "crate/node_modules/Cargo.toml",
        "crate/.hidden/Cargo.toml",
        "Cargo.toml",
    ] {
        make(file);
    }
    let mut found = Vec::new();
    walk(root, root, &|name| name == "Cargo.toml", &mut found);
    let mut found: Vec<String> = found
        .iter()
        .map(|file| {
            let at = file.strip_prefix(root).expect("under the root");
            at.to_string_lossy().replace('\\', "/")
        })
        .collect();
    found.sort();
    assert_eq!(
        found,
        [
            "Cargo.toml",
            "crate/src/vendor/Cargo.toml",
            "crate/target/Cargo.toml",
            "crate/vendor/Cargo.toml",
        ]
    );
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
    let found = match hits(text) {
        Ok(found) => found,
        Err(error) => return (vec![format!("it does not read as Rust: {error}")], 0),
    };
    let mut at_lines: Vec<usize> = found.iter().map(|(line, _)| line - 1).collect();
    at_lines.dedup();
    for n in at_lines {
        let here: Vec<Hit> = found
            .iter()
            .filter(|(line, _)| line - 1 == n)
            .map(|(_, hit)| *hit)
            .collect();
        let code = lines.get(n).map_or("", |line| line.trim());
        if here.contains(&Hit::Lint) {
            let is_the_allow = here == [Hit::Lint]
                && code == "unsafe_code,"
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
        if here.contains(&Hit::Keyword) {
            faults.push(format!("{}: {code}: only blocks are allowed here", n + 1));
            continue;
        }
        let here = here.len();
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
        let lines: Vec<&str> = text.lines().collect();
        if let Some(which) = audited {
            for (n, line) in lines.iter().enumerate() {
                if line.trim_start().starts_with(AUDITED[which].function) {
                    named[which].push(n + 1);
                }
            }
        }
        let unsafe_at = match unsafe_lines(&text) {
            Ok(unsafe_at) => unsafe_at,
            Err(error) => {
                found.push(format!("{at}: does not read as Rust: {error}"));
                continue;
            }
        };
        for n in unsafe_at {
            let line = lines.get(n - 1).map_or("", |line| line.trim()).to_owned();
            match audited {
                Some(which) => allowed[which].push((n, line)),
                None => found.push(format!("{at}:{n}: {line}")),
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

/// Every `Cargo.toml` under the repository `root`, less the folders [`left_out`] names.
fn manifests(root: &Path, into: &mut Vec<PathBuf>) {
    walk(root, root, &|name| name == "Cargo.toml", into);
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
    let root = repository_root();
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
    // And that crate is the one member of the iPhone app's own workspace, which denies the lint
    // for it, and it takes only the dependencies named here.
    let (workspace, bridge) = iphone_manifests();
    let faults = iphone_workspace_faults(&workspace, &bridge);
    assert!(
        faults.is_empty(),
        "the iPhone app's workspace is no longer the one CLAUDE.md's eighth exception allows:\n{}",
        faults.join("\n")
    );
    assert!(
        !root.join("ios/bridge/build.rs").exists(),
        "the bridge has a build script, which could write code into it"
    );
}

/// What the bridge depends on, by name: UniFFI, whose macros generate its FFI, and crates
/// whose own code is theirs. Another is a change to this list, and a review of what it writes.
/// Besides UniFFI's, the only macros of these the bridge expands are serde's and thiserror's
/// derives, whose generators write no `unsafe`.
const BRIDGE_DEPENDENCIES: [&str; 14] = [
    "base64",
    "getrandom",
    "httparse",
    "purlis-client-protocol",
    "purlis-usage-data",
    "serde",
    "serde_json",
    "sha1",
    "sha2",
    "snow",
    "thiserror",
    "tungstenite",
    "uniffi",
    "zeroize",
];

/// What the bridge's tests depend on, by name. Of these, only `#[tokio::test]` expands in the
/// bridge, and its generator writes no `unsafe`.
const BRIDGE_DEV_DEPENDENCIES: [&str; 3] = ["p256", "purlis-session-protocol", "tokio"];

/// The iPhone app's workspace manifest and its bridge's, as they are on disk.
fn iphone_manifests() -> (String, String) {
    let root = repository_root();
    let read = |at: &str| std::fs::read_to_string(root.join(at)).expect(at);
    (read("ios/Cargo.toml"), read(UNIFFI_CRATE))
}

/// The value at `path` in `table`, if every key on the way is there.
fn toml_at<'a>(table: &'a toml::Table, path: &[&str]) -> Option<&'a toml::Value> {
    let (last, before) = path.split_last()?;
    let mut table = table;
    for key in before {
        table = table.get(*key)?.as_table()?;
    }
    table.get(*last)
}

/// The keys of the table at `path` in `table`, sorted, or none if it is not there.
fn toml_keys(table: &toml::Table, path: &[&str]) -> Vec<String> {
    let mut keys: Vec<String> = toml_at(table, path)
        .and_then(toml::Value::as_table)
        .map(|found| found.keys().cloned().collect())
        .unwrap_or_default();
    keys.sort();
    keys
}

/// What is wrong with the iPhone app's workspace manifest (`workspace`) and its bridge's
/// (`bridge`): the bridge must be the workspace's one member, `unsafe_code` must be denied in
/// the workspace's lints and the bridge must take its lints from there and only from there, no
/// source may be patched in, and the bridge's dependencies are those named above, none renamed,
/// with no build dependency, no platform's own dependency and no build script.
fn iphone_workspace_faults(workspace: &str, bridge: &str) -> Vec<String> {
    let read = |name: &str, text: &str| {
        text.parse::<toml::Table>()
            .map_err(|error| format!("{name} does not parse: {error}"))
    };
    let (workspace, bridge) = match (
        read("ios/Cargo.toml", workspace),
        read(UNIFFI_CRATE, bridge),
    ) {
        (Ok(workspace), Ok(bridge)) => (workspace, bridge),
        (workspace, bridge) => return workspace.err().into_iter().chain(bridge.err()).collect(),
    };
    let mut faults = Vec::new();
    let members: Option<Vec<&str>> = toml_at(&workspace, &["workspace", "members"])
        .and_then(toml::Value::as_array)
        .map(|members| members.iter().filter_map(toml::Value::as_str).collect());
    if members != Some(vec!["bridge"]) {
        faults.push(format!(
            "ios/Cargo.toml: the members are {members:?}, not the bridge alone"
        ));
    }
    let lint = toml_at(&workspace, &["workspace", "lints", "rust", "unsafe_code"]);
    if lint.and_then(toml::Value::as_str) != Some("deny") {
        faults.push(format!(
            "ios/Cargo.toml: `unsafe_code` is {lint:?}, not \"deny\""
        ));
    }
    for key in ["patch", "replace"] {
        if workspace.contains_key(key) {
            faults.push(format!("ios/Cargo.toml: a `[{key}]` table"));
        }
    }
    let lints = bridge.get("lints").and_then(toml::Value::as_table);
    let from_the_workspace = lints.is_some_and(|lints| {
        lints.len() == 1 && lints.get("workspace").and_then(toml::Value::as_bool) == Some(true)
    });
    if !from_the_workspace {
        faults.push(format!(
            "{UNIFFI_CRATE}: its lints are {lints:?}, not the workspace's alone"
        ));
    }
    for key in ["workspace", "build-dependencies", "target"] {
        if bridge.contains_key(key) {
            faults.push(format!("{UNIFFI_CRATE}: a `[{key}]` table"));
        }
    }
    if toml_at(&bridge, &["package", "build"]).is_some() {
        faults.push(format!("{UNIFFI_CRATE}: a build script"));
    }
    for (table, pinned) in [
        ("dependencies", &BRIDGE_DEPENDENCIES[..]),
        ("dev-dependencies", &BRIDGE_DEV_DEPENDENCIES[..]),
    ] {
        let names = toml_keys(&bridge, &[table]);
        if names != pinned {
            faults.push(format!(
                "{UNIFFI_CRATE}: [{table}] names {names:?}, not {pinned:?}"
            ));
        }
        for name in &names {
            if toml_at(&bridge, &[table, name.as_str(), "package"]).is_some() {
                faults.push(format!(
                    "{UNIFFI_CRATE}: [{table}] {name} is another package renamed"
                ));
            }
        }
    }
    faults
}

#[test]
fn the_iphone_workspace_s_pins_refuse_a_member_a_lint_or_a_dependency_changed() {
    purlis_core::unsteered!();
    let (workspace, bridge) = iphone_manifests();
    assert_eq!(
        iphone_workspace_faults(&workspace, &bridge),
        Vec::<String>::new()
    );
    let changed = |text: &str, from: &str, to: &str| {
        assert!(text.contains(from), "the manifest no longer holds {from:?}");
        text.replacen(from, to, 1)
    };
    let workspace_changes = [
        changed(
            &workspace,
            "members = [\"bridge\"]",
            "members = [\"bridge\", \"other\"]",
        ),
        changed(
            &workspace,
            "unsafe_code = \"deny\"",
            "unsafe_code = \"allow\"",
        ),
        changed(
            &workspace,
            "unsafe_code = \"deny\"",
            "unsafe_code = { level = \"warn\" }",
        ),
        changed(&workspace, "unsafe_code = \"deny\"", ""),
        format!("{workspace}\n[patch.crates-io]\nuniffi = {{ path = \"uniffi\" }}\n"),
    ];
    for workspace in workspace_changes {
        assert_ne!(
            iphone_workspace_faults(&workspace, &bridge),
            Vec::<String>::new(),
            "{workspace}"
        );
    }
    let bridge_changes = [
        changed(
            &bridge,
            "[lints]\nworkspace = true",
            "[lints.rust]\nunsafe_code = \"allow\"",
        ),
        format!("{bridge}\n[lints.rust]\nunsafe_code = \"allow\"\n"),
        changed(&bridge, "[lints]\nworkspace = true", ""),
        changed(
            &bridge,
            "thiserror = \"2\"",
            "thiserror = \"2\"\npaste = \"1\"",
        ),
        changed(
            &bridge,
            "thiserror = \"2\"",
            "thiserror = { package = \"paste\", version = \"1\" }",
        ),
        changed(
            &bridge,
            "publish = false",
            "publish = false\nbuild = \"gen.rs\"",
        ),
        format!("{bridge}\n[build-dependencies]\ncc = \"1\"\n"),
        format!("{bridge}\n[target.'cfg(unix)'.dependencies]\nlibc = \"0.2\"\n"),
        format!("{bridge}\n[workspace]\n"),
    ];
    for bridge in bridge_changes {
        assert_ne!(
            iphone_workspace_faults(&workspace, &bridge),
            Vec::<String>::new(),
            "{bridge}"
        );
    }
}
