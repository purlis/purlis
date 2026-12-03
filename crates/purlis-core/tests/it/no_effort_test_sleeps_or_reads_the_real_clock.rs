// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **No file of the Repos view effort sleeps or reads the real clock** (R-606, D24.2).
//!
//! The sweeper, the measure worker and `MergeWatch` wait and stamp through the shared clock
//! (`purlis_core::forge::budget::{Clock, Time}`), and their tests move a `VirtualClock`. One
//! `thread::sleep`, one `Instant::now` or one `jiff::Timestamp::now()` in them makes a test that
//! is slow, or one that passes on a fast machine and fails on a loaded one.
//!
//! The effort's files are chosen **by path prefix**, so a new module joins by its name and no
//! list of files is kept: in the core, `src/` followed by one of [`CORE_MODULES`] (the file and
//! its folder), and every `it` test whose name has one of them as a word; in the app host,
//! `src/` followed by one of [`APP_MODULES`]. A prefix that matches nothing yet is printed, not
//! failed: each later ticket names its module so a prefix finds it.
//!
//! It fails on each of [`BANNED`] in any of them, however the path is imported (`thread::sleep`,
//! `sleep(` after a `use`, `time::Instant::now`), naming the file, the line and the call. The
//! one allowance is the real clock's three reads, in [`ALLOWED`], read from its file and held
//! exactly as `seven_unsafe_blocks.rs` holds its audited blocks, so a second real-time read is a
//! visible change to this test. The calls already there are [`DEBTS`], by file and count, each
//! with its reason: one more fails, and a debt is paid off by the next ticket that edits its
//! file, never by widening the rule.
//!
//! **It reads one file at a time.** A call is seen where it is written, so a wrapper written in
//! a module no prefix matches (`fn pause(d: Duration) { std::thread::sleep(d) }` in some helper)
//! is not seen when an effort file calls it. A prefix names whole modules for that reason: keep
//! the effort's waiting and stamping inside them, or behind the shared clock.
//!
//! It is a test, not a clippy rule: `clippy.toml`'s `disallowed-methods` binds the whole crate,
//! and this binds only the effort's files.

use std::collections::BTreeMap;
use std::path::Path;

use super::seven_unsafe_blocks::rust_files;

/// The core's modules of the effort: `crates/purlis-core/src/<name>.rs` and `<name>/`, and the
/// `it` tests whose name has `<name>` as a word.
const CORE_MODULES: [&str; 5] = ["sweep", "reposmodel", "measure", "finished", "mergewatch"];

/// The app host's: the sweeper (phase 1's V2.3), the model's assembly and `repos_model`
/// (V2.4), the emitter that coalesces `repos-model-changed` (V2.5), the measure worker (phase
/// 2's D2) and the `MergeWatch` loop (phase 2's C2), under `app/src-tauri/src/`.
const APP_MODULES: [&str; 5] = [
    "sweeper",
    "reposmodel",
    "reposevents",
    "measure",
    "mergewatch",
];

/// R-606's calls, each by its full path. A written path that is one of these, or its last two
/// or more segments, is the call; so is any path whose head a `use` brings in from one.
const BANNED: [&[&str]; 18] = [
    &["std", "thread", "sleep"],
    &["tokio", "time", "sleep"],
    &["std", "time", "Instant", "now"],
    &["tokio", "time", "Instant", "now"],
    &["std", "time", "SystemTime", "now"],
    &["std", "sync", "Condvar", "wait_timeout"],
    &["std", "sync", "mpsc", "Receiver", "recv_timeout"],
    &["std", "thread", "park_timeout"],
    &["tokio", "time", "sleep_until"],
    &["tokio", "time", "interval"],
    &["tokio", "time", "timeout"],
    &["jiff", "Timestamp", "now"],
    &["ulid", "Ulid", "generate"],
    // Their nearer kin, which wait or read the same clocks (review of #8272).
    &["std", "sync", "Condvar", "wait_timeout_while"],
    &["std", "sync", "mpsc", "Receiver", "recv_deadline"],
    &["tokio", "time", "timeout_at"],
    &["tokio", "time", "interval_at"],
    &["jiff", "Zoned", "now"],
];

/// Methods called on a value, whose receiver's type the line does not say: any call of one is
/// the call (`guard.wait_timeout(…)`, `rx.recv_timeout(…)`).
const BANNED_METHODS: [&str; 4] = [
    "wait_timeout",
    "wait_timeout_while",
    "recv_timeout",
    "recv_deadline",
];

/// **The allowance**: the real clock's two real reads and its wait, all three in
/// `forge::budget::SystemClock` (T1, R-605), as `(call, the line as written)`. This file is read
/// too, and must hold exactly these.
const ALLOWED: (&str, [(&str, &str); 3]) = (
    "crates/purlis-core/src/forge/budget.rs",
    [
        (
            "std::time::Instant::now",
            "started: std::time::Instant::now(),",
        ),
        ("std::time::SystemTime::now", "std::time::SystemTime::now()"),
        (
            "wait_timeout",
            ".wait_timeout(guard, std::time::Duration::from_millis(left))",
        ),
    ],
);

/// Why the finished tests read the real clock: to stamp the records they write, before the
/// shared clock existed. Paid off by the next ticket that edits each file.
const STAMPS: &str = "stamps the records it writes with the real time";

/// **The calls already there**, as `(file, call, count, why)`, exactly: a new one fails, and one
/// paid off is taken off here by the ticket that edits its file.
const DEBTS: [(&str, &str, usize, &str); 3] = [
    (
        "crates/purlis-core/tests/it/a_chat_s_finished_branch_folder_is_removed_by_the_app.rs",
        "jiff::Timestamp::now",
        5,
        STAMPS,
    ),
    (
        "crates/purlis-core/tests/it/a_workspace_s_finished_folders_are_pruned.rs",
        "jiff::Timestamp::now",
        7,
        STAMPS,
    ),
    (
        "crates/purlis-core/tests/it/a_finished_task_folder_is_removed_without_force.rs",
        "jiff::Timestamp::now",
        1,
        STAMPS,
    ),
];

/// One banned call found: its line, the call as R-606 names it, and the line as written.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Call {
    line: usize,
    call: String,
    text: String,
}

/// `source` with its comments and string and char literals blanked to spaces, newlines kept,
/// so a call named in a doc comment or a message is not one.
fn masked(source: &str) -> String {
    let chars: Vec<char> = source.chars().collect();
    let mut out = String::with_capacity(source.len());
    let blank = |c: char| if c == '\n' { '\n' } else { ' ' };
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        let next = chars.get(i + 1).copied();
        if c == '/' && next == Some('/') {
            while i < chars.len() && chars[i] != '\n' {
                out.push(' ');
                i += 1;
            }
        } else if c == '/' && next == Some('*') {
            let mut depth = 0;
            while i < chars.len() {
                if chars[i] == '/' && chars.get(i + 1) == Some(&'*') {
                    depth += 1;
                    out.push_str("  ");
                    i += 2;
                } else if chars[i] == '*' && chars.get(i + 1) == Some(&'/') {
                    depth -= 1;
                    out.push_str("  ");
                    i += 2;
                    if depth == 0 {
                        break;
                    }
                } else {
                    out.push(blank(chars[i]));
                    i += 1;
                }
            }
        } else if c == 'r' && (next == Some('"') || next == Some('#')) && raw_starts(&chars, i) {
            let mut hashes = 0;
            let mut j = i + 1;
            while chars.get(j) == Some(&'#') {
                hashes += 1;
                j += 1;
            }
            if chars.get(j) != Some(&'"') {
                out.push(c);
                i += 1;
                continue;
            }
            j += 1;
            while j < chars.len() {
                if chars[j] == '"' && (1..=hashes).all(|k| chars.get(j + k) == Some(&'#')) {
                    j += 1 + hashes;
                    break;
                }
                j += 1;
            }
            for &skipped in &chars[i..j.min(chars.len())] {
                out.push(blank(skipped));
            }
            i = j;
        } else if c == '"' {
            out.push(' ');
            i += 1;
            while i < chars.len() && chars[i] != '"' {
                if chars[i] == '\\' {
                    out.push(' ');
                    i += 1;
                }
                if i < chars.len() {
                    out.push(blank(chars[i]));
                    i += 1;
                }
            }
            out.push(' ');
            i += 1;
        } else if c == '\'' {
            // A char literal ('a', '\n', '"'), or a lifetime, which is left as it is.
            let end = if next == Some('\\') {
                (i + 3..chars.len()).find(|&j| chars[j] == '\'')
            } else if chars.get(i + 2) == Some(&'\'') {
                Some(i + 2)
            } else {
                None
            };
            match end {
                Some(end) => {
                    for _ in i..=end {
                        out.push(' ');
                    }
                    i = end + 1;
                }
                None => {
                    out.push(c);
                    i += 1;
                }
            }
        } else {
            out.push(c);
            i += 1;
        }
    }
    out
}

fn ident_before(chars: &[char], i: usize) -> bool {
    i > 0 && (chars[i - 1].is_alphanumeric() || chars[i - 1] == '_')
}

/// Whether the `r` at `i` opens a raw string: alone, or after a lone `b` or `c` (`br"…"`).
fn raw_starts(chars: &[char], i: usize) -> bool {
    !ident_before(chars, i) || (matches!(chars[i - 1], 'b' | 'c') && !ident_before(chars, i - 1))
}

/// A path written in code: its segments, where it starts, and whether a `.` comes before it
/// (a field or a method, not a path).
struct Written {
    segments: Vec<String>,
    start: usize,
    after_dot: bool,
}

fn is_start(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_'
}

fn is_ident(b: u8) -> bool {
    b.is_ascii_alphanumeric() || b == b'_'
}

/// Past any whitespace, newlines included, from `i`.
fn skip_space(bytes: &[u8], mut i: usize) -> usize {
    while bytes.get(i).is_some_and(u8::is_ascii_whitespace) {
        i += 1;
    }
    i
}

/// The segments of a path from `i`, an identifier first (`r#` dropped from a raw one) and each
/// next one after `::`, with whitespace and newlines allowed around it; and where it ends.
fn path_at(code: &str, mut i: usize) -> Option<(Vec<String>, usize)> {
    let bytes = code.as_bytes();
    let mut segments = Vec::new();
    loop {
        if code[i..].starts_with("r#") && bytes.get(i + 2).copied().is_some_and(is_start) {
            i += 2;
        }
        if !bytes.get(i).copied().is_some_and(is_start) {
            return None;
        }
        let from = i;
        while bytes.get(i).copied().is_some_and(is_ident) {
            i += 1;
        }
        segments.push(code[from..i].to_owned());
        let next = skip_space(bytes, i);
        if !code[next..].starts_with("::") {
            return Some((segments, i));
        }
        let after = skip_space(bytes, next + 2);
        let raw =
            code[after..].starts_with("r#") && bytes.get(after + 2).copied().is_some_and(is_start);
        if !raw && !bytes.get(after).copied().is_some_and(is_start) {
            return Some((segments, i));
        }
        i = after;
    }
}

/// Every path in `code` (already masked): `a::b::c`, `b::c`, `c`, and `<a::B>::c` as `a::B::c`.
fn paths(code: &str) -> Vec<Written> {
    let bytes = code.as_bytes();
    let mut found = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        let start = i;
        let after_dot = code[..start].trim_end().ends_with('.');
        // A qualified path's type, `<P>::x`, where nothing names a generic before the `<`.
        if bytes[i] == b'<' && !(i > 0 && is_ident(bytes[i - 1])) {
            let inner = skip_space(bytes, i + 1);
            if let Some((mut segments, end)) = path_at(code, inner) {
                let close = skip_space(bytes, end);
                if bytes.get(close) == Some(&b'>') {
                    let colons = skip_space(bytes, close + 1);
                    if code[colons..].starts_with("::")
                        && let Some((rest, end)) = path_at(code, skip_space(bytes, colons + 2))
                    {
                        segments.extend(rest);
                        found.push(Written {
                            segments,
                            start,
                            after_dot,
                        });
                        i = end;
                        continue;
                    }
                }
            }
            i += 1;
            continue;
        }
        if !is_start(bytes[i]) || (i > 0 && (is_ident(bytes[i - 1]) || bytes[i - 1] == b'#')) {
            i += 1;
            continue;
        }
        match path_at(code, i) {
            Some((segments, end)) => {
                found.push(Written {
                    segments,
                    start,
                    after_dot,
                });
                i = end;
            }
            None => i += 1,
        }
    }
    found
}

/// What a `use` brings in: the name it is known by here and the path it stands for, or a glob
/// (`name` empty) whose every item is the path's.
struct Import {
    name: String,
    path: Vec<String>,
}

/// The imports of one `use` tree, `a::b::{c, d as e, self, f::*}`, under `prefix`.
fn flatten(prefix: &[String], tree: &str, into: &mut Vec<Import>) {
    let tree = tree.trim();
    if tree.is_empty() {
        return;
    }
    // Split off a leading path, up to a `{`, a `*` or the end.
    if let Some(open) = tree.find('{') {
        let close = tree.rfind('}').unwrap_or(tree.len());
        let head: Vec<String> = tree[..open]
            .split("::")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect();
        let base: Vec<String> = prefix.iter().cloned().chain(head).collect();
        let inner = &tree[open + 1..close];
        let mut depth = 0;
        let mut from = 0;
        for (at, c) in inner.char_indices() {
            match c {
                '{' => depth += 1,
                '}' => depth -= 1,
                ',' if depth == 0 => {
                    flatten(&base, &inner[from..at], into);
                    from = at + 1;
                }
                _ => {}
            }
        }
        flatten(&base, &inner[from..], into);
        return;
    }
    let (path, alias) = match tree.split_once(" as ") {
        Some((path, alias)) => (path.trim(), Some(alias.trim())),
        None => (tree, None),
    };
    let mut segments: Vec<String> = prefix.to_vec();
    segments.extend(
        path.split("::")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned),
    );
    match segments.last().map(String::as_str) {
        Some("*") => {
            segments.pop();
            into.push(Import {
                name: String::new(),
                path: segments,
            });
        }
        Some("self") => {
            segments.pop();
            let name = alias
                .map(str::to_owned)
                .or_else(|| segments.last().cloned())
                .unwrap_or_default();
            into.push(Import {
                name,
                path: segments,
            });
        }
        Some(last) => {
            let name = alias.unwrap_or(last).to_owned();
            if name != "_" {
                into.push(Import {
                    name,
                    path: segments,
                });
            }
        }
        None => {}
    }
}

/// Whether a keyword after `before` opens a statement: at the start, after one ends or a block
/// or an attribute opens or closes, or after a visibility (`pub`, `pub(crate)`, `pub(in a::b)`).
fn starts_statement(before: &str) -> bool {
    let before = before.trim_end();
    let restricted = before.strip_suffix(')').is_some_and(|open| {
        open.rsplit_once("pub(")
            .is_some_and(|(_, inside)| !inside.contains(['(', ')']))
    });
    before.is_empty()
        || before.ends_with(';')
        || before.ends_with('{')
        || before.ends_with('}')
        || before.ends_with(']')
        || before.ends_with("pub")
        || restricted
}

/// The `use` statements of `code` (masked): what each imports, and the byte spans they cover,
/// so an import is not read as a call.
fn imports(code: &str) -> (Vec<Import>, Vec<(usize, usize)>) {
    let mut found = Vec::new();
    let mut spans = Vec::new();
    let bytes = code.as_bytes();
    let mut i = 0;
    while let Some(at) = code[i..].find("use ") {
        let start = i + at;
        i = start + 4;
        if !starts_statement(&code[..start])
            || (start > 0 && (bytes[start - 1].is_ascii_alphanumeric() || bytes[start - 1] == b'_'))
        {
            continue;
        }
        let Some(end) = code[i..].find(';').map(|e| i + e) else {
            break;
        };
        let tree: String = code[i..end]
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        let tree = tree.trim_start_matches("::");
        flatten(&[], tree, &mut found);
        spans.push((start, end));
        i = end;
    }
    // A `type` alias of a plain path is an import by another name: `type Moment = Instant;`.
    let mut i = 0;
    while let Some(at) = code[i..].find("type ") {
        let start = i + at;
        i = start + 5;
        if !starts_statement(&code[..start]) || (start > 0 && is_ident(bytes[start - 1])) {
            continue;
        }
        let Some(end) = code[i..].find(';').map(|e| i + e) else {
            break;
        };
        let Some((name, path)) = code[i..end].split_once('=') else {
            continue;
        };
        let name = name.trim();
        if name.is_empty() || !name.bytes().all(is_ident) {
            continue;
        }
        if let Some((segments, stop)) = path_at(code, skip_space(bytes, end - path.len()))
            && code[stop..end].trim().is_empty()
        {
            found.push(Import {
                name: name.to_owned(),
                path: segments,
            });
        }
        i = end;
    }
    (found, spans)
}

/// The full paths a written path may stand for, after the file's imports.
fn resolved(written: &[String], imports: &[Import]) -> Vec<Vec<String>> {
    let mut all = vec![written.to_vec()];
    for import in imports {
        if import.name.is_empty() {
            let mut full = import.path.clone();
            full.extend(written.iter().cloned());
            all.push(full);
        } else if written[0] == import.name {
            let mut full = import.path.clone();
            full.extend(written[1..].iter().cloned());
            all.push(full);
        }
    }
    all
}

/// The banned call `path` is, if it is one: the full path itself, or its last two or more
/// segments written alone.
fn banned_as(path: &[String], fully: bool) -> Option<String> {
    BANNED.iter().find_map(|banned| {
        let named = banned.len() == path.len() && banned.iter().zip(path).all(|(a, b)| a == b);
        let tail = !fully
            && path.len() >= 2
            && path.len() <= banned.len()
            && banned[banned.len() - path.len()..]
                .iter()
                .zip(path)
                .all(|(a, b)| a == b);
        (named || tail).then(|| banned.join("::"))
    })
}

/// **Every banned call in `source`**, with its line.
fn calls_in(source: &str) -> Vec<Call> {
    let code = masked(source);
    let (imports, spans) = imports(&code);
    let line_of = |at: usize| code[..at].matches('\n').count() + 1;
    let lines: Vec<&str> = source.lines().collect();
    let mut found = Vec::new();
    for written in paths(&code) {
        if spans
            .iter()
            .any(|&(from, to)| written.start >= from && written.start < to)
        {
            continue;
        }
        let last = written.segments.last().map(String::as_str).unwrap_or("");
        let call = if BANNED_METHODS.contains(&last) {
            Some(last.to_owned())
        } else if written.after_dot {
            None
        } else {
            resolved(&written.segments, &imports)
                .iter()
                .enumerate()
                .find_map(|(n, full)| banned_as(full, n > 0))
        };
        if let Some(call) = call {
            let line = line_of(written.start);
            found.push(Call {
                line,
                call,
                text: lines
                    .get(line - 1)
                    .map(|l| l.trim().to_owned())
                    .unwrap_or_default(),
            });
        }
    }
    found
}

/// Whether `at` (a path from the repo's root) is one of the effort's files, and by which prefix.
fn prefix_of(at: &str) -> Option<String> {
    let module_of = |rest: &str, modules: &[&str]| {
        let first = rest.split('/').next().unwrap_or("");
        let first = first.strip_suffix(".rs").unwrap_or(first);
        modules.iter().find(|m| **m == first).map(|m| m.to_string())
    };
    if let Some(rest) = at.strip_prefix("crates/purlis-core/tests/it/") {
        // Every folder's name on the way and the file's own, so a test's helpers join it.
        let words = || {
            rest.split('/')
                .map(|part| part.strip_suffix(".rs").unwrap_or(part))
                .flat_map(|part| part.split('_'))
        };
        return CORE_MODULES
            .iter()
            .find(|m| words().any(|word| word == **m))
            .map(|m| format!("crates/purlis-core/tests/it/*{m}*"));
    }
    if let Some(rest) = at.strip_prefix("crates/purlis-core/src/") {
        return module_of(rest, &CORE_MODULES).map(|m| format!("crates/purlis-core/src/{m}"));
    }
    if let Some(rest) = at.strip_prefix("app/src-tauri/src/") {
        return module_of(rest, &APP_MODULES).map(|m| format!("app/src-tauri/src/{m}"));
    }
    None
}

#[test]
fn no_effort_test_sleeps_or_reads_the_real_clock() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let mut files = Vec::new();
    rust_files(&root.join("crates/purlis-core"), &mut files);
    rust_files(&root.join("app/src-tauri/src"), &mut files);
    assert!(files.len() > 50, "the walk found {} files", files.len());

    let mut matched: BTreeMap<String, usize> = BTreeMap::new();
    for m in CORE_MODULES {
        matched.insert(format!("crates/purlis-core/src/{m}"), 0);
        matched.insert(format!("crates/purlis-core/tests/it/*{m}*"), 0);
    }
    for m in APP_MODULES {
        matched.insert(format!("app/src-tauri/src/{m}"), 0);
    }

    let mut found = Vec::new();
    let mut owed: BTreeMap<(String, String), usize> = BTreeMap::new();
    let mut allowed = Vec::new();
    for file in &files {
        let at = file
            .strip_prefix(&root)
            .unwrap_or(file)
            .to_string_lossy()
            .replace('\\', "/");
        let at = at.trim_start_matches("./").to_owned();
        let prefix = prefix_of(&at);
        if prefix.is_none() && at != ALLOWED.0 {
            continue;
        }
        let source = std::fs::read_to_string(file).expect("a Rust file");
        let calls = calls_in(&source);
        if at == ALLOWED.0 {
            allowed = calls
                .iter()
                .map(|c| (c.call.clone(), c.text.clone()))
                .collect();
        }
        let Some(prefix) = prefix else { continue };
        *matched.entry(prefix).or_default() += 1;
        for call in calls {
            let debt = DEBTS
                .iter()
                .any(|(file, named, _, _)| *file == at && *named == call.call);
            if debt {
                *owed.entry((at.clone(), call.call.clone())).or_default() += 1;
            } else {
                found.push(format!("{at}:{}: {} ({})", call.line, call.call, call.text));
            }
        }
    }

    for (prefix, n) in &matched {
        if *n == 0 {
            println!("no file matches the prefix {prefix} yet");
        }
    }
    assert!(
        found.is_empty(),
        "the Repos view effort's files sleep or read the real clock; wait and stamp through \
         forge::budget's Clock and Time, and move a VirtualClock in a test (R-606):\n{}",
        found.join("\n")
    );
    let owed: Vec<(String, String, usize)> = owed
        .into_iter()
        .map(|((file, call), n)| (file, call, n))
        .collect();
    let mut debts: Vec<(String, String, usize)> = DEBTS
        .iter()
        .map(|(file, call, n, _)| (file.to_string(), call.to_string(), *n))
        .collect();
    debts.sort();
    assert_eq!(
        owed, debts,
        "the debts are no longer what the files hold: one more is a new call to take out, and \
         one paid off comes off DEBTS"
    );
    let allowance: Vec<(String, String)> = ALLOWED
        .1
        .iter()
        .map(|(call, text)| (call.to_string(), text.to_string()))
        .collect();
    assert_eq!(
        allowed, allowance,
        "{} no longer holds exactly the real clock's three reads: a second real-time read is \
         a change to ALLOWED, with its reason",
        ALLOWED.0
    );
}

#[test]
fn each_banned_call_is_found_however_it_is_imported() {
    purlis_core::unsteered!();
    let calls =
        |source: &str| -> Vec<String> { calls_in(source).into_iter().map(|c| c.call).collect() };
    // Written in full, or by its last segments.
    assert_eq!(calls("std::thread::sleep(d);"), ["std::thread::sleep"]);
    assert_eq!(calls("thread::sleep(d);"), ["std::thread::sleep"]);
    assert_eq!(
        calls("let t = Instant::now();"),
        ["std::time::Instant::now"]
    );
    assert_eq!(
        calls("let t = time::Instant::now();"),
        ["std::time::Instant::now"]
    );
    assert_eq!(calls("SystemTime::now()"), ["std::time::SystemTime::now"]);
    assert_eq!(calls("jiff::Timestamp::now()"), ["jiff::Timestamp::now"]);
    assert_eq!(calls("ulid::Ulid::generate()"), ["ulid::Ulid::generate"]);
    assert_eq!(
        calls("std::thread::park_timeout(d);"),
        ["std::thread::park_timeout"]
    );
    assert_eq!(
        calls("tokio::time::sleep(d).await;"),
        ["tokio::time::sleep"]
    );
    assert_eq!(
        calls("tokio::time::sleep_until(at).await;"),
        ["tokio::time::sleep_until"]
    );
    assert_eq!(
        calls("let mut tick = tokio::time::interval(d);"),
        ["tokio::time::interval"]
    );
    assert_eq!(
        calls("tokio::time::timeout(d, f).await"),
        ["tokio::time::timeout"]
    );
    // Methods, on any receiver.
    assert_eq!(
        calls("let (g, _) = woken.wait_timeout(g, d).unwrap();"),
        ["wait_timeout"]
    );
    assert_eq!(calls("rx.recv_timeout(d)"), ["recv_timeout"]);
    // A name a `use` brings in, as itself, under another name, through `self` or a glob.
    assert_eq!(
        calls("use std::thread::sleep;\nsleep(d);"),
        ["std::thread::sleep"]
    );
    assert_eq!(
        calls("use std::thread::sleep as nap;\nnap(d);"),
        ["std::thread::sleep"]
    );
    assert_eq!(
        calls("use tokio::time::{self as t, Duration};\nt::sleep(d).await;"),
        ["tokio::time::sleep"]
    );
    assert_eq!(
        calls("use tokio::time::{interval, Duration};\nlet i = interval(d);"),
        ["tokio::time::interval"]
    );
    assert_eq!(
        calls("use std::time::{Duration, Instant as Clocky};\nClocky::now()"),
        ["std::time::Instant::now"]
    );
    assert_eq!(
        calls("use ulid::*;\nUlid::generate()"),
        ["ulid::Ulid::generate"]
    );
    // A `use` with a visibility of its own.
    assert_eq!(
        calls("pub(crate) use std::thread as t;\nt::sleep(d);"),
        ["std::thread::sleep"]
    );
    assert_eq!(
        calls("pub(super) use std::time::Instant as M;\nM::now()"),
        ["std::time::Instant::now"]
    );
    // A raw identifier, and a path spaced or broken across lines.
    assert_eq!(calls("std::thread::r#sleep(d);"), ["std::thread::sleep"]);
    assert_eq!(calls("Instant::r#now()"), ["std::time::Instant::now"]);
    assert_eq!(calls("Instant :: now()"), ["std::time::Instant::now"]);
    let broken = calls_in("let t = Instant\n    ::now();");
    assert_eq!(
        broken
            .iter()
            .map(|c| (c.line, c.call.as_str()))
            .collect::<Vec<_>>(),
        [(1, "std::time::Instant::now")]
    );
    // A type written as `<P>::`, and a `type` alias.
    assert_eq!(calls("<Instant>::now()"), ["std::time::Instant::now"]);
    assert_eq!(
        calls("<std::time::Instant>::now()"),
        ["std::time::Instant::now"]
    );
    assert_eq!(
        calls("type Moment = std::time::Instant;\nMoment::now()"),
        ["std::time::Instant::now"]
    );
    // The nearer kin of R-606's calls.
    assert_eq!(
        calls("let (g, _) = woken.wait_timeout_while(g, d, |x| *x).unwrap();"),
        ["wait_timeout_while"]
    );
    assert_eq!(calls("rx.recv_deadline(at)"), ["recv_deadline"]);
    assert_eq!(
        calls("tokio::time::timeout_at(at, f).await"),
        ["tokio::time::timeout_at"]
    );
    assert_eq!(
        calls("let i = tokio::time::interval_at(at, d);"),
        ["tokio::time::interval_at"]
    );
    assert_eq!(calls("jiff::Zoned::now()"), ["jiff::Zoned::now"]);
    // Each call once, on its line.
    let both = calls_in("fn f() {\n    thread::sleep(d);\n    let t = Instant::now();\n}");
    assert_eq!(
        both.iter()
            .map(|c| (c.line, c.call.as_str()))
            .collect::<Vec<_>>(),
        [(2, "std::thread::sleep"), (3, "std::time::Instant::now")]
    );
}

#[test]
fn a_name_that_only_looks_like_a_banned_call_is_not_one() {
    purlis_core::unsteered!();
    let calls = |source: &str| calls_in(source).len();
    // Comments, docs and messages.
    assert_eq!(
        calls("// never thread::sleep here\n/// nor Instant::now()"),
        0
    );
    assert_eq!(calls(r#"panic!("it called thread::sleep");"#), 0);
    assert_eq!(calls(r##"let s = r#"Instant::now"#;"##), 0);
    assert_eq!(calls("let q = '\"'; let s = \"Instant::now\";"), 0);
    // A prefixed raw string ends at its own quote, so what follows it is still read.
    assert_eq!(calls(r#"let b = br"\"; std::thread::sleep(d);"#), 1);
    // A use is not a call, and a local `sleep` nothing imports is the file's own.
    assert_eq!(calls("use std::thread::sleep;"), 0);
    assert_eq!(calls("fn sleep(d: u64) {}\nsleep(3);"), 0);
    // The shared clock's own reads, and a field that shares a banned name.
    assert_eq!(calls("let now = clock.now(); clock.wait_until(at);"), 0);
    assert_eq!(
        calls("use tokio::time::interval;\nlet d = config.interval;"),
        0
    );
    assert_eq!(calls("let t = jiff::Timestamp::from_second(at);"), 0);
    assert_eq!(calls("let id = ulid::Ulid::from_parts(at, bits);"), 0);
}

#[test]
fn a_module_word_in_any_folder_under_it_names_an_effort_file() {
    purlis_core::unsteered!();
    let it = |rest: &str| prefix_of(&format!("crates/purlis-core/tests/it/{rest}"));
    let sweep = Some("crates/purlis-core/tests/it/*sweep*".to_owned());
    assert_eq!(it("sweep_cases/mod.rs"), sweep);
    assert_eq!(it("sweep/helpers.rs"), sweep);
    assert_eq!(
        it("a_drafts_sweep_under_a_shared_home_adopts_no_folder.rs"),
        sweep
    );
    // A word that only contains one is not it.
    assert_eq!(it("sweeping/helpers.rs"), None);
    assert_eq!(it("a_sweeper_s_own_case.rs"), None);
}

#[test]
fn a_planted_sleep_in_a_sweep_test_fails_the_lint() {
    purlis_core::unsteered!();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let planted = [
        (
            "crates/purlis-core/tests/it/sweep_holds_the_effort_s_types_in_one_core_module.rs",
            "\n#[test]\nfn planted() {\n    std::thread::sleep(std::time::Duration::from_millis(1));\n}\n",
            "std::thread::sleep",
        ),
        (
            "crates/purlis-core/src/sweep.rs",
            "\nfn planted() -> ulid::Ulid {\n    ulid::Ulid::generate()\n}\n",
            "ulid::Ulid::generate",
        ),
    ];
    for (at, plant, call) in planted {
        assert!(prefix_of(at).is_some(), "{at} is one of the effort's files");
        let source = std::fs::read_to_string(root.join(at)).expect("the sweep's file");
        assert!(
            calls_in(&source).is_empty(),
            "{at} as it stands calls nothing the lint refuses"
        );
        let with = format!("{source}{plant}");
        let found = calls_in(&with);
        let line = source.lines().count()
            + plant
                .lines()
                .position(|l| l.contains(call.rsplit("::").next().unwrap()))
                .unwrap()
            + 1;
        assert_eq!(
            found
                .iter()
                .map(|c| (c.line, c.call.as_str()))
                .collect::<Vec<_>>(),
            [(line, call)],
            "the planted call in {at} is found, by its line"
        );
    }
}
