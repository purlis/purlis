// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Move the root over files with uncommitted changes that purlis generates.**
//!
//! `reset --keep` refuses a file that holds uncommitted work and differs between the two
//! commits. Chats write session records, todos and memories all day, so the files purlis
//! generates from them nearly always hold some, and a plane whose target moved would wait for
//! ever on files nobody wrote.
//!
//! Such a file is put back to HEAD, the root moves, and the file is written again from its
//! sources on disk, which hold what was committed on both sides and what is not committed yet.
//!
//! **Only what purlis can write again is ever put back**, so a quit part-way costs no word a
//! person wrote. In a `workspace.md` that is purlis's own line under `## Sessions`, and in a
//! memory or todo index the lines that name a memory. A change to anything else, in those
//! files or any other, stays where it is and the move waits, naming the file. Each file is
//! put back only while it still reads as it was read, so what a chat writes in between is
//! left and the move is tried again.

use std::collections::{BTreeSet, HashSet};
use std::path::Path;

use super::super::{WRITE, git, tail};
use super::{Generated, SET_ASIDE, blob, changed, generated};
use crate::active::Place;
use crate::sessionrecord;

/// How many times a move is tried where a chat writes a generated file as it runs.
const TRIES: usize = 3;

/// How many files in the way a sentence names.
const NAMED: usize = 5;

/// A generated file with an uncommitted change, as it was before the move.
struct Held {
    path: String,
    what: Generated,
    /// Its text on disk.
    worktree: String,
    /// Its text at HEAD, where HEAD has it.
    head: Option<String>,
}

/// **Move the root from HEAD onto `onto`**, keeping all uncommitted work. `Err` is why not, as
/// a sentence for the person; nothing has moved then.
pub(in crate::planegit) fn move_onto(root: &Path, onto: &str, target: &str) -> Result<(), String> {
    // Untimed: a reset checks out a tree, and a killed one leaves it half-written.
    move_with(root, onto, target, &mut || {
        git::run_untimed(root, &["reset", "-q", "--keep", onto])
    })
}

/// [`move_onto`], with `reset` as the step that moves the root: what a test interrupts.
pub(super) fn move_with(
    root: &Path,
    onto: &str,
    target: &str,
    reset: &mut dyn FnMut() -> Result<git::Run, git::GitUnavailable>,
) -> Result<(), String> {
    let mut refused = String::new();
    for _ in 0..TRIES {
        let held = match held_in_the_way(root, onto, target) {
            Ok(held) => held,
            Err(why) if refused.is_empty() => return Err(why),
            // A move that failed part-way leaves files it had made, which would read here as
            // a person's: git's own refusal is the truth to say.
            Err(_) => break,
        };
        if let Err(why) = set_back(root, &held) {
            put_back(root, &held);
            refused = why;
            continue;
        }
        match reset() {
            Ok(run) if run.ok() => {
                rebuild(root, &held);
                return Ok(());
            }
            Ok(run) => {
                put_back(root, &held);
                refused = tail(&run);
            }
            Err(unavailable) => {
                put_back(root, &held);
                return Err(format!(
                    "bringing {target} in did not finish: {unavailable}"
                ));
            }
        }
    }
    Err(format!(
        "{target} is not brought in yet. purlis tries again at its next look: git would not \
         move the project: {refused}"
    ))
}

/// The files with uncommitted changes, untracked ones included, among `paths`.
fn uncommitted(root: &Path, paths: &BTreeSet<String>) -> Result<Vec<String>, String> {
    let run = git::run(
        root,
        &[
            "status",
            "--porcelain",
            "-z",
            "--untracked-files=all",
            "--no-renames",
        ],
        git::READ,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !run.ok() {
        return Err(tail(&run));
    }
    Ok(run
        .out
        .split('\0')
        .filter_map(|row| row.get(3..))
        .filter(|path| paths.contains(*path))
        .map(str::to_owned)
        .collect())
}

/// What stands in the way of the move and can be written again. `Err` names what cannot.
fn held_in_the_way(root: &Path, onto: &str, target: &str) -> Result<Vec<Held>, String> {
    let unread = |why: String| format!("{target} is not brought in yet: {why}");
    let moved = changed(root, "HEAD", onto).map_err(unread)?;
    let mut held = Vec::new();
    let mut persons = Vec::new();
    for path in uncommitted(root, &moved).map_err(unread)? {
        match rebuildable(root, &path) {
            Some(one) => held.push(one),
            None => persons.push(path),
        }
    }
    if persons.is_empty() {
        return Ok(held);
    }
    let shown: Vec<String> = persons
        .iter()
        .take(NAMED)
        .map(|path| {
            format!(
                "`{}`",
                crate::shown::readable(path, crate::shown::DISPLAY_LIMIT)
            )
        })
        .collect();
    let more = persons.len() - shown.len();
    let and_more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    Err(format!(
        "{target} is not brought in yet. Save the project, or set the changes aside, and purlis \
         brings it in at its next look. The remote also changed {}, with uncommitted changes in: \
         {}{and_more}",
        crate::counts::plural(persons.len(), "a file", "files"),
        shown.join(", "),
    ))
}

/// `path` as a file purlis may write again, or `None` where its uncommitted change may be a
/// person's: a file purlis does not generate, one changed in more than purlis writes
/// ([`beside`]), or one that is not a plain file of text on disk (deleted, a link) and at HEAD.
fn rebuildable(root: &Path, path: &str) -> Option<Held> {
    let what = generated(path)?;
    let file = root.join(path);
    if !crate::contain::within_plane(root, &file)
        || !std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file())
    {
        return None;
    }
    let worktree = std::fs::read_to_string(&file).ok()?;
    // Absent from HEAD is asked apart from unreadable: a file that is there and cannot be
    // read as text is a person's.
    let head = blob(root, "HEAD", path);
    if head.is_none() && exists(root, &format!("HEAD:{path}")) {
        return None;
    }
    let staged = blob(root, "", path);
    if staged.is_none() && exists(root, &format!(":{path}")) {
        return None;
    }
    let was = beside(root, &what, head.as_deref().unwrap_or_default())?;
    // What is staged is put back too, so it is held to the same rule.
    for now in [Some(worktree.as_str()), staged.as_deref()]
        .into_iter()
        .flatten()
    {
        let now = beside(root, &what, now)?;
        // An index HEAD lacks may hold no more than purlis's headings beside its lines.
        let theirs = if head.is_some() {
            now != was
        } else {
            now.iter().any(|line| !line.starts_with('#'))
        };
        if theirs {
            return None;
        }
    }
    Some(Held {
        path: path.to_owned(),
        what,
        worktree,
        head,
    })
}

/// Whether git has an object named `name`.
fn exists(root: &Path, name: &str) -> bool {
    git::run(root, &["cat-file", "-e", name], git::READ).is_ok_and(|run| run.ok())
}

/// What of a generated file's `text` purlis does not write from its sources, which a change to
/// must leave alone. `None` for a file purlis does not write again at all.
fn beside(root: &Path, what: &Generated, text: &str) -> Option<Vec<String>> {
    let lines = text.trim_end().lines();
    match what {
        Generated::Rules => None,
        // Wholly written from the records, as its own second line says.
        Generated::Sessions(_) => Some(Vec::new()),
        Generated::Charter(_) => {
            let none_yet = sessionrecord::none_yet(root);
            let mut under_sessions = false;
            Some(
                lines
                    .map(|line| {
                        if line.starts_with("## ") {
                            under_sessions = line.trim_end() == "## Sessions";
                        }
                        if under_sessions && is_pointer(line, &none_yet) {
                            SET_ASIDE.to_owned()
                        } else {
                            line.to_owned()
                        }
                    })
                    .collect(),
            )
        }
        Generated::Todos(_) | Generated::Memory(_) => Some(
            lines
                .filter(|line| {
                    !line.trim().is_empty() && crate::memstore::memory_of(line).is_none()
                })
                .map(str::to_owned)
                .collect(),
        ),
    }
}

/// Whether `line` is the `## Sessions` line as purlis writes it ([`sessionrecord::pointer`]).
fn is_pointer(line: &str, none_yet: &str) -> bool {
    line == none_yet
        || (line.starts_with(|c: char| c.is_ascii_digit())
            && line.contains(" session record")
            && line.contains(" — the latest is [")
            && line.ends_with("(sessions/index.md)."))
}

/// Put each held file back to HEAD, or take it away where HEAD has none: each only while it
/// still reads as it was read.
fn set_back(root: &Path, held: &[Held]) -> Result<(), String> {
    let ran = |args: &[&str]| -> Result<(), String> {
        let run = git::run(root, args, WRITE).map_err(|unavailable| unavailable.to_string())?;
        if run.ok() { Ok(()) } else { Err(tail(&run)) }
    };
    for one in held {
        let file = root.join(&one.path);
        match &one.head {
            Some(head) => replace(root, &file, &one.worktree, head)?,
            None => {
                if std::fs::read_to_string(&file).ok().as_deref() != Some(one.worktree.as_str()) {
                    return Err(format!("{} was written meanwhile", one.path));
                }
                std::fs::remove_file(&file).map_err(|e| e.to_string())?;
            }
        }
    }
    if held.is_empty() {
        return Ok(());
    }
    // The index only: the files are as HEAD has them already, or gone.
    let mut args = vec!["--literal-pathspecs", "reset", "-q", "HEAD", "--"];
    args.extend(held.iter().map(|one| one.path.as_str()));
    ran(&args)?;
    ran(&["update-index", "-q", "--refresh"])
}

/// Write `text` over `file` if it still reads `was`, under the lock every writer of it takes.
fn replace(root: &Path, file: &Path, was: &str, text: &str) -> Result<(), String> {
    let mut wrote = false;
    crate::rewrite::update(root, file, |now| {
        wrote = now == Some(was);
        Ok(wrote.then(|| text.to_owned()))
    })
    .map_err(|e| e.to_string())?;
    // `update` answers whether the bytes changed, which they need not where they are alike.
    if wrote {
        Ok(())
    } else {
        Err(format!("{} was written meanwhile", file.display()))
    }
}

/// Write `text` at `path`, through no link. Best effort: all it writes here is lines purlis
/// made from files that are still there.
fn write(root: &Path, path: &str, text: &str) {
    let file = root.join(path);
    if let Some(dir) = file.parent()
        && crate::contain::writable(root, &file).is_ok()
        && std::fs::create_dir_all(dir).is_ok()
    {
        let _ = crate::rewrite::update(root, &file, |_| Ok(Some(text.to_owned())));
    }
}

/// Each held file as it was: the move did not happen. A file written since [`set_back`] is
/// left as it is now.
fn put_back(root: &Path, held: &[Held]) {
    for one in held {
        let now = std::fs::read_to_string(root.join(&one.path)).ok();
        if now == one.head {
            write(root, &one.path, &one.worktree);
        }
    }
}

/// Write each held file again from its sources on disk, now that the root has moved.
fn rebuild(root: &Path, held: &[Held]) {
    let mut records: HashSet<Option<&str>> = HashSet::new();
    for one in held {
        match &one.what {
            Generated::Sessions(ws) => {
                records.insert(ws.as_deref());
            }
            Generated::Charter(ws) => {
                records.insert(Some(ws));
            }
            // A workspace's todos and memories are named by the time they were written.
            Generated::Todos(ws) => index(root, one, &format!("workspaces/{ws}/todos"), true),
            Generated::Memory(store) => {
                index(root, one, store, store.starts_with("workspaces/"));
            }
            Generated::Rules => {}
        }
    }
    for ws in records {
        let place = ws.map_or(Place::PlaneRoot, |ws| Place::Workspace(ws.to_owned()));
        let _ = sessionrecord::write_index(root, &place);
        if let Some(ws) = ws {
            let _ = sessionrecord::point(root, ws);
        }
    }
}

/// A memory or todo index, merged from HEAD's before the move, the one on disk before it, and
/// the one the move brought, over the files the store holds now.
fn index(root: &Path, held: &Held, store: &str, by_name: bool) {
    let files: Vec<(String, String)> = std::fs::read_dir(root.join(store))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| name != crate::memstore::INDEX && name.ends_with(".md"))
        .filter_map(|name| {
            let text = crate::memstore::read_text(&root.join(store).join(&name))?;
            Some((name, text))
        })
        .collect();
    let moved = std::fs::read_to_string(root.join(&held.path)).unwrap_or_default();
    let base = held.head.as_deref().unwrap_or_default();
    let text = crate::memstore::index_merged(
        crate::memstore::INDEX_FALLBACK,
        [base, &held.worktree, &moved],
        &files,
        by_name,
    );
    write(root, &held.path, &text);
}
