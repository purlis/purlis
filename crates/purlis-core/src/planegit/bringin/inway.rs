// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Move the root over files with uncommitted changes that purlis generates.**
//!
//! `reset --keep` refuses a file that holds uncommitted work and differs between the two
//! commits. Chats write session records, todos and memories all day, so the files purlis
//! generates from them nearly always hold some, and a plane whose target moved would wait for
//! ever on files nobody wrote.
//!
//! Such a file is put back to HEAD, the root moves, and the file is given its uncommitted
//! lines again.
//!
//! # No line is lost
//!
//! - **A copy first.** Before any file is put back, its text and HEAD's are written to
//!   [`ASIDE`] in the clone's own state, whole or not at all. With no copy, nothing is touched.
//! - **One way back.** [`give_back`] is the only thing that gives a file its lines again, from
//!   that copy and from **what the file holds at that moment**, under the lock its writers
//!   take. A move that worked, one git refused, and one purlis quit in the middle of all end in
//!   it. A line it cannot merge, such as one memory retitled twice, is kept beside the other
//!   at the end of the file, never dropped. A file leaves the copy once it has its lines;
//!   until they all have, no move is made.
//! - **No sandboxed chat writes the copy** ([`crate::sandbox`]): it is applied outside any
//!   sandbox. So a chat's own save or update gives nothing back from it; the app's does.
//! - **Their folders are locked while git moves**, so a chat's write waits and is not written
//!   over.
//! - **Only what is known to come back is put back** ([`rebuildable`]). That is asked before
//!   anything moves: a file that would lose a line, or one changed in more than purlis writes,
//!   stays where it is and the move waits, naming it.

use std::collections::{BTreeSet, HashSet};
use std::io;
use std::path::{Path, PathBuf};

use super::super::{git, tail};
use super::{Generated, SET_ASIDE, blob, changed, generated};
use crate::active::Place;
use crate::sessionrecord;

/// The copy of what is put back for a move, in the project's own state folder.
pub(crate) const ASIDE: &str = "set-aside.json";

/// How many times a move is tried where a chat writes a generated file as it runs.
const TRIES: usize = 3;

/// The most bytes of file names a sentence holds, so what the standing keeps of it
/// (`merging::bounded`) is all of it. One name is said whatever its length.
const NAMES_BYTES: usize = 260;

/// A generated file with an uncommitted change, as it was before the move.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
struct Held {
    path: String,
    /// Its text at HEAD, where HEAD had it.
    base: Option<String>,
    /// Its text on disk.
    saved: String,
    /// The memories an index listed whose files were here. Only one of these can have been
    /// forgotten since: a file only the target has was never here.
    #[serde(default)]
    here: BTreeSet<String>,
}

/// [`ASIDE`]'s shape.
#[derive(Debug, serde::Serialize, serde::Deserialize)]
struct Aside {
    /// The project's folder, so a copy brought along with another's is not applied.
    root: PathBuf,
    files: Vec<Held>,
}

/// **Move the root from HEAD onto `onto`**, keeping all uncommitted work. `Err` is why not, or
/// what could not be given back, as a sentence for the person.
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
    recover(root)?;
    let mut refused = String::new();
    for _ in 0..TRIES {
        let held = match held_in_the_way(root, onto, target) {
            Ok(held) => held,
            Err(why) if refused.is_empty() => return Err(why),
            // A move that failed part-way leaves files it had made, which would read here as
            // a person's: git's own refusal is the truth to say.
            Err(_) => break,
        };
        if let Err(why) = keep_aside(root, &held) {
            return Err(format!(
                "{target} is not brought in yet: purlis could not keep a copy of {} first, so \
                 nothing was touched: {why}",
                named(held.iter().map(|one| one.path.as_str()))
            ));
        }
        // Locked until git has moved: a chat's write would otherwise land between git finding
        // a file clean and git replacing it.
        let run = match set_back(root, &held).and_then(|()| locked(root, &held)) {
            Ok(_locks) => Some(reset()),
            Err(why) => {
                refused = why;
                None
            }
        };
        // Whatever the reset came to, and from the copy: the one way back.
        recover(root)?;
        match run {
            Some(Ok(run)) if run.ok() => return Ok(()),
            Some(Ok(run)) => refused = tail(&run),
            Some(Err(unavailable)) => {
                return Err(format!(
                    "bringing {target} in did not finish: {unavailable}"
                ));
            }
            None => {}
        }
    }
    Err(format!(
        "{target} is not brought in yet: git would not move the project: {refused}"
    ))
}

/// Where the copy of what is put back is kept: the project's own state folder, never the one
/// `$PURLIS_HOME` shares between projects, where one project's copy would write over another's.
fn aside(root: &Path) -> PathBuf {
    crate::names::state(root).join(ASIDE)
}

/// Write the copy of `held`, whole or not at all.
fn keep_aside(root: &Path, held: &[Held]) -> Result<(), String> {
    if held.is_empty() {
        return Ok(());
    }
    let path = aside(root);
    let bytes = serde_json::to_vec(&Aside {
        root: root.to_owned(),
        files: held.to_vec(),
    })
    .map_err(|e| e.to_string())?;
    let dir = crate::names::state(root);
    // The temp file in the app's own folder, which no chat writes: one beside the copy could be
    // opened by a chat before the rename and written through after it.
    let app = dir.join("app");
    crate::profiletrust::private_dir(&app).map_err(|e| e.to_string())?;
    crate::rewrite::replace_from(&dir, &app, &path, &bytes, crate::rewrite::Mode::Private)
        .map_err(|e| e.to_string())
}

/// Whether files are put aside now: a move is running, or one did not give them all back.
pub(in crate::planegit) fn left_aside(root: &Path) -> bool {
    aside(root).exists()
}

/// **Give back what an earlier move put aside and did not**, if anything: asked before anything
/// that moves or saves the project. `Err` names the files that still lack their lines; the copy
/// is then kept.
pub(in crate::planegit) fn recover(root: &Path) -> Result<(), String> {
    let path = aside(root);
    // Relative to the project, which it is in: short enough for a bounded standing to keep.
    let within = path.strip_prefix(root).unwrap_or(&path);
    let shown = crate::shown::readable(&within.display().to_string(), crate::shown::DISPLAY_LIMIT);
    // The way out where the cause does not end by itself: saves go on, only the move waits.
    // Said before the cause, which a bounded standing may cut.
    let way_out = "If this does not clear, copy your lines out of that file, then delete it.";
    let unread = |why: String| {
        format!(
            "purlis set files aside for a move and cannot read its copy, `{shown}`, so nothing \
             is moved. {way_out} The cause: {why}"
        )
    };
    let bytes = match std::fs::read(&path) {
        Ok(bytes) => bytes,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(e) => return Err(unread(e.to_string())),
    };
    // A chat's sandbox reads the copy and may not write it: lines given back there would leave
    // it to be applied a second time. Asked before any file is touched.
    let within_text = within.to_string_lossy().into_owned();
    if !crate::sandbox::held::checkout_held(root, &[within_text]).is_empty() {
        return Err(format!(
            "purlis set files aside for a move, and a chat's sandbox does not write its copy, \
             `{shown}`, so nothing is moved here. The app gives the lines back at its next save \
             or look."
        ));
    }
    if let Some(why) = crate::compat::read_only(root) {
        return Err(unread(why.to_string()));
    }
    let kept: Aside = serde_json::from_slice(&bytes).map_err(|e| unread(e.to_string()))?;
    // A folder that is gone is this project before it was moved.
    if kept.root != root && kept.root.is_dir() {
        return Err(unread(format!(
            "it is the project at `{}`'s",
            kept.root.display()
        )));
    }
    let mut failed = Vec::new();
    let mut why = String::new();
    for one in &kept.files {
        if let Err(e) = give_back(root, one) {
            failed.push(one.clone());
            why = e;
        }
    }
    if failed.is_empty() {
        return std::fs::remove_file(&path)
            .map_err(|e| format!("purlis could not remove `{shown}`, its copy: {e}"));
    }
    // Only what still lacks its lines stays in the copy. Best effort: giving a file its lines
    // twice changes nothing.
    let _ = keep_aside(root, &failed);
    Err(format!(
        "purlis could not give {} back its unsaved lines, so nothing more is moved. They are \
         kept in `{shown}`. {way_out} The cause: {why}",
        named(failed.iter().map(|one| one.path.as_str()))
    ))
}

/// Give one file the lines it had, over what it holds now.
fn give_back(root: &Path, one: &Held) -> Result<(), String> {
    let what = match generated(&one.path) {
        Some(Generated::Rules) | None => {
            return Err(format!("{} is no file purlis generates", one.path));
        }
        Some(what) => what,
    };
    let file = root.join(&one.path);
    crate::contain::writable(root, &file).map_err(|e| e.to_string())?;
    if let Some(dir) = file.parent()
        && !dir.is_dir()
    {
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    }
    crate::rewrite::update(root, &file, |now| given(root, &what, one, now))
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// What `one`'s file is to hold, where it holds `now`; `None` leaves it.
fn given(
    root: &Path,
    what: &Generated,
    one: &Held,
    now: Option<&str>,
) -> io::Result<Option<String>> {
    if now == Some(one.saved.as_str()) {
        return Ok(None);
    }
    // A copy purlis made differs from HEAD's text only in what purlis writes. One that says
    // otherwise is not written over a file.
    let base = one.base.as_deref().unwrap_or_default();
    if !only_purlis_lines(root, what, base, &one.saved) {
        return Err(io::Error::other(format!(
            "the copy of `{}` holds more than purlis puts aside",
            one.path
        )));
    }
    // The records are read to write these two, and one that cannot be listed reads as none.
    match what {
        Generated::Sessions(ws) => can_read(
            &ws.as_deref()
                .map_or_else(|| root.to_owned(), |ws| root.join("workspaces").join(ws))
                .join("sessions"),
        )?,
        Generated::Charter(ws) => {
            can_read(&root.join("workspaces").join(ws).join("sessions"))?;
        }
        _ => {}
    }
    // As it was put back: the move did not happen here.
    if now == one.base.as_deref() {
        return Ok(Some(match what {
            Generated::Todos(ws) => still_there(root, &format!("workspaces/{ws}/todos"), one)?,
            Generated::Memory(store) => still_there(root, store, one)?,
            _ => one.saved.clone(),
        }));
    }
    Ok(match what {
        Generated::Rules => None,
        // The records are on disk, so the index is all of them. A line it would not write is
        // somebody's: then it stays, and the lines put aside join it.
        Generated::Sessions(ws) => {
            let place = place_of(ws.as_deref());
            let text = sessionrecord::index_text(&place, &sessionrecord::list(root, &place));
            let now = now.unwrap_or_default();
            let all = added(now, &text).next().is_none();
            Some(if all {
                text
            } else {
                with_lines(
                    now,
                    added(&one.saved, base).filter(|line| !now.lines().any(|at| at == *line)),
                )
            })
        }
        // Only purlis's line under `## Sessions`: every other line stays as the file has it.
        Generated::Charter(ws) => now.map(|now| repointed(root, ws, now)),
        Generated::Todos(ws) => Some(merged_back(
            root,
            &format!("workspaces/{ws}/todos"),
            one,
            now,
        )?),
        Generated::Memory(store) => Some(merged_back(root, store, one, now)?),
    }
    .filter(|next| Some(next.as_str()) != now))
}

fn place_of(ws: Option<&str>) -> Place {
    ws.map_or(Place::PlaneRoot, |ws| Place::Workspace(ws.to_owned()))
}

/// `text` with each pointer line under `## Sessions` saying what `ws`'s records are now.
fn repointed(root: &Path, ws: &str, text: &str) -> String {
    let none_yet = sessionrecord::none_yet(root);
    let now = sessionrecord::pointer(
        root,
        &sessionrecord::list(root, &Place::Workspace(ws.to_owned())),
    );
    let mut under_sessions = false;
    text.split_inclusive('\n')
        .map(|whole| {
            let line = whole.trim_end_matches(['\n', '\r']);
            if line.starts_with("## ") {
                under_sessions = line.trim_end() == "## Sessions";
            }
            if under_sessions && is_pointer(line, &none_yet) {
                format!("{now}{}", &whole[line.len()..])
            } else {
                whole.to_owned()
            }
        })
        .collect()
}

/// The non-blank lines of `text` that `base` does not have.
fn added<'a>(text: &'a str, base: &str) -> impl Iterator<Item = &'a str> {
    let base: HashSet<String> = base.lines().map(str::to_owned).collect();
    text.lines()
        .filter(move |line| !line.trim().is_empty() && !base.contains(*line))
}

/// The memory files of `store` on disk. A folder that cannot be listed is an error and never
/// an empty one: every line of its index would read as a forgotten memory's.
fn files_of(root: &Path, store: &str) -> io::Result<BTreeSet<String>> {
    let mut files = BTreeSet::new();
    for entry in std::fs::read_dir(root.join(store))? {
        let entry = entry?;
        if !entry.file_type()?.is_file() {
            continue;
        }
        if let Ok(name) = entry.file_name().into_string()
            && name != crate::memstore::INDEX
            && name.ends_with(".md")
        {
            files.insert(name);
        }
    }
    Ok(files)
}

/// Whether `folder` can be listed and each record in it opened, or it is not there: one that
/// cannot be reads as no record.
fn can_read(folder: &Path) -> io::Result<()> {
    let entries = match std::fs::read_dir(folder) {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        entries => entries?,
    };
    for entry in entries {
        let entry = entry?;
        if entry.file_type()?.is_file() && entry.path().extension().is_some_and(|it| it == "md") {
            std::fs::File::open(entry.path())?;
        }
    }
    Ok(())
}

/// Whether `line` lists a memory whose file was here as the copy was made and has gone since.
fn forgotten(line: &str, here: &BTreeSet<String>, files: &BTreeSet<String>) -> bool {
    crate::memstore::memory_of(line)
        .is_some_and(|name| here.contains(name) && !files.contains(name))
}

/// `one`'s saved index, less each line it added for a memory forgotten since.
fn still_there(root: &Path, store: &str, one: &Held) -> io::Result<String> {
    let files = files_of(root, store)?;
    let gone: HashSet<&str> = added(&one.saved, one.base.as_deref().unwrap_or_default())
        .filter(|line| forgotten(line, &one.here, &files))
        .collect();
    Ok(one
        .saved
        .split_inclusive('\n')
        .filter(|line| !gone.contains(line.trim_end_matches(['\n', '\r'])))
        .collect())
}

/// `text` with each of `lines` added at its end.
fn with_lines<'a>(text: &str, lines: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = text.to_owned();
    for line in lines {
        if !out.is_empty() && !out.ends_with('\n') {
            out.push('\n');
        }
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// A memory or todo index merged of HEAD's before the move, the one on disk before it, and
/// `theirs`, over `files`, with the lines the merge would not hold: each line either side
/// added, and each both still have.
fn merged<'a>(
    store: &str,
    base: &str,
    [ours, theirs]: [&'a str; 2],
    files: &BTreeSet<String>,
) -> (String, Vec<&'a str>) {
    let listed: Vec<(String, String)> = files
        .iter()
        .map(|name| (name.clone(), String::new()))
        .collect();
    // A workspace's todos and memories are named by the time they were written.
    let text = crate::memstore::index_merged(
        crate::memstore::INDEX_FALLBACK,
        [base, ours, theirs],
        &listed,
        store.starts_with("workspaces/"),
    );
    let holds: HashSet<&str> = text.lines().collect();
    let both: HashSet<&str> = theirs.lines().collect();
    let mut seen = HashSet::new();
    let lost = added(ours, base)
        .chain(added(theirs, base))
        .chain(
            ours.lines()
                .filter(|line| !line.trim().is_empty() && both.contains(line)),
        )
        .filter(|line| !holds.contains(line) && seen.insert(*line))
        .collect();
    (text, lost)
}

/// [`merged`] for [`given`]: over what the file holds now. A line of a memory forgotten since
/// goes with it. Any other line the merge would not hold is added at the end.
fn merged_back(root: &Path, store: &str, one: &Held, now: Option<&str>) -> io::Result<String> {
    let base = one.base.as_deref().unwrap_or_default();
    let files = files_of(root, store)?;
    let (text, lost) = merged(store, base, [&one.saved, now.unwrap_or(base)], &files);
    let kept = lost
        .into_iter()
        .filter(|line| !forgotten(line, &one.here, &files));
    Ok(with_lines(&text, kept))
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

/// The files whose mode differs from HEAD's, as git counts a mode here (`core.fileMode`).
fn mode_changed(root: &Path) -> Result<BTreeSet<String>, String> {
    let run = git::run(
        root,
        &["diff", "--raw", "-z", "--no-renames", "HEAD", "--"],
        git::READ,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !run.ok() {
        return Err(tail(&run));
    }
    let mut rows = run.out.split('\0');
    let mut out = BTreeSet::new();
    // `:<mode> <mode> <object> <object> <letter>` and then the path, each ended by a NUL.
    while let (Some(row), Some(path)) = (rows.next(), rows.next()) {
        let mut modes = row.trim_start_matches(':').split(' ');
        let (was, now) = (modes.next(), modes.next());
        if was != now && was != Some("000000") && now != Some("000000") {
            out.insert(path.to_owned());
        }
    }
    Ok(out)
}

/// What stands in the way of the move and can be written again. `Err` names what cannot.
fn held_in_the_way(root: &Path, onto: &str, target: &str) -> Result<Vec<Held>, String> {
    let unread = |why: String| format!("{target} is not brought in yet: {why}");
    let moved = changed(root, "HEAD", onto).map_err(unread)?;
    let modes = mode_changed(root).map_err(unread)?;
    let mut held = Vec::new();
    let mut persons = Vec::new();
    for path in uncommitted(root, &moved).map_err(unread)? {
        match rebuildable(root, onto, &path).filter(|_| !modes.contains(&path)) {
            Some(one) => held.push(one),
            None => persons.push(path),
        }
    }
    if persons.is_empty() {
        return Ok(held);
    }
    Err(format!(
        "{target} is not brought in yet: {} with uncommitted changes, which it also changed: {}. \
         Save the project, or set the changes aside, and purlis brings it in once the way is \
         clear.",
        crate::counts::plural(
            persons.len(),
            "a file is in the way",
            "files are in the way"
        ),
        named(persons.iter().map(String::as_str)),
    ))
}

/// `paths` as a sentence names them: as many as fit in [`NAMES_BYTES`], one at least, and how
/// many more there are.
fn named<'a>(paths: impl IntoIterator<Item = &'a str>) -> String {
    let mut out = String::new();
    let mut more = 0;
    for path in paths {
        let one = format!(
            "`{}`",
            crate::shown::readable(path, crate::shown::DISPLAY_LIMIT)
        );
        if out.is_empty() {
            out = one;
        } else if more == 0 && out.len() + one.len() < NAMES_BYTES {
            out = format!("{out}, {one}");
        } else {
            more += 1;
        }
    }
    if more > 0 {
        out = format!("{out} and {more} more");
    }
    out
}

/// `path` as a file purlis may put back and give its lines again, or `None` where its
/// uncommitted change may be a person's or would not come back: a file purlis does not
/// generate, one changed in more than purlis writes, one whose lines would not all be in what
/// is written after the move onto `onto`, or one that is not a plain file of text on disk
/// (deleted, a link) and at HEAD.
fn rebuildable(root: &Path, onto: &str, path: &str) -> Option<Held> {
    let what = generated(path)?;
    let file = root.join(path);
    if !crate::contain::within_plane(root, &file)
        || !std::fs::symlink_metadata(&file).is_ok_and(|meta| meta.is_file())
    {
        return None;
    }
    let saved = std::fs::read_to_string(&file).ok()?;
    // Absent is asked apart from unreadable: a file that is there and cannot be read as text
    // is a person's.
    let text_at = |rev: &str| -> Option<Option<String>> {
        let text = blob(root, rev, path);
        (text.is_some() || !exists(root, &format!("{rev}:{path}"))).then_some(text)
    };
    let base = text_at("HEAD")?;
    let staged = text_at("")?;
    let was = base.clone().unwrap_or_default();
    // Listed as changed with its text as HEAD has it: something that is not text changed.
    if base.as_ref() == Some(&saved) && (staged.is_none() || staged == base) {
        return None;
    }
    // Only the worktree comes back, so what is staged has to be in it. A pointer line is
    // purlis's, and written afresh.
    if let Some(staged) = &staged {
        let none_yet = sessionrecord::none_yet(root);
        let on_disk: HashSet<&str> = saved.lines().collect();
        let only_staged =
            added(staged, &was).any(|line| !on_disk.contains(line) && !is_pointer(line, &none_yet));
        if only_staged {
            return None;
        }
    }
    let mut here = BTreeSet::new();
    match &what {
        Generated::Rules => return None,
        // Wholly written from the records: held only where it is exactly what they say.
        Generated::Sessions(ws) => {
            let place = place_of(ws.as_deref());
            if saved != sessionrecord::index_text(&place, &sessionrecord::list(root, &place)) {
                return None;
            }
        }
        Generated::Charter(_) => {
            for now in [Some(&saved), staged.as_ref()].into_iter().flatten() {
                if !only_purlis_lines(root, &what, &was, now) {
                    return None;
                }
            }
        }
        Generated::Todos(ws) => {
            let store = format!("workspaces/{ws}/todos");
            index_keeps(root, onto, &store, &what, [&was, &saved])?;
            here = listed_here(root, &store, &saved)?;
        }
        Generated::Memory(store) => {
            index_keeps(root, onto, store, &what, [&was, &saved])?;
            here = listed_here(root, store, &saved)?;
        }
    }
    Some(Held {
        path: path.to_owned(),
        base,
        saved,
        here,
    })
}

/// The memories `index` lists whose files are in `store` now.
fn listed_here(root: &Path, store: &str, index: &str) -> Option<BTreeSet<String>> {
    let files = files_of(root, store).ok()?;
    Some(
        index
            .lines()
            .filter_map(crate::memstore::memory_of)
            .filter(|name| files.contains(*name))
            .map(str::to_owned)
            .collect(),
    )
}

/// Whether `text` differs from HEAD's `base` only in lines purlis writes. A file HEAD lacks
/// may hold no more than purlis's headings beside them.
fn only_purlis_lines(root: &Path, what: &Generated, base: &str, text: &str) -> bool {
    match (what, beside(root, what, text)) {
        (_, None) => false,
        (Generated::Sessions(_), _) => true,
        (_, Some(own)) if base.is_empty() => own.iter().all(|line| line.starts_with('#')),
        (_, own) => own == beside(root, what, base),
    }
}

/// Whether an index's own lines are as HEAD has them and the merge the move will make holds
/// every line either side added.
fn index_keeps(
    root: &Path,
    onto: &str,
    store: &str,
    what: &Generated,
    [base, saved]: [&str; 2],
) -> Option<()> {
    if !only_purlis_lines(root, what, base, saved) {
        return None;
    }
    let path = format!("{store}/{}", crate::memstore::INDEX);
    let theirs = blob(root, onto, &path).unwrap_or_default();
    let [was, will] = ["HEAD", onto].map(|rev| listed(root, rev, store));
    let (was, will) = (was?, will?);
    // The files there will be: the ones here, less those the move takes away, plus its own.
    let mut files = files_of(root, store).ok()?;
    files.retain(|name| !was.contains(name) || will.contains(name));
    files.extend(will);
    merged(store, base, [saved, &theirs], &files)
        .1
        .is_empty()
        .then_some(())
}

/// The names `rev` has in `store`.
fn listed(root: &Path, rev: &str, store: &str) -> Option<BTreeSet<String>> {
    let folder = format!("{store}/");
    let run = git::run(
        root,
        &["ls-tree", "--name-only", "-z", rev, "--", &folder],
        git::READ,
    )
    .ok()
    .filter(git::Run::ok)?;
    Some(
        run.out
            .split('\0')
            .filter_map(|path| path.rsplit('/').next())
            .filter(|name| !name.is_empty())
            .map(str::to_owned)
            .collect(),
    )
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

/// The locks the writers of `held`'s folders take, each folder once.
fn locked(root: &Path, held: &[Held]) -> Result<Vec<crate::rewrite::Lock>, String> {
    let folders: BTreeSet<PathBuf> = held
        .iter()
        .filter_map(|one| root.join(&one.path).parent().map(Path::to_owned))
        .filter(|dir| dir.is_dir())
        .collect();
    folders
        .iter()
        .map(|dir| crate::rewrite::Lock::bounded(dir).map_err(|e| e.to_string()))
        .collect()
}

/// Put each held file back to HEAD, or take it away where HEAD has none: each under the lock
/// its writers take, and only while it still reads as it was read.
fn set_back(root: &Path, held: &[Held]) -> Result<(), String> {
    for one in held {
        let file = root.join(&one.path);
        let meanwhile = || format!("{} was written meanwhile", one.path);
        match &one.base {
            Some(base) => {
                let mut wrote = false;
                crate::rewrite::update(root, &file, |now| {
                    wrote = now == Some(one.saved.as_str());
                    Ok(wrote.then(|| base.clone()))
                })
                .map_err(|e| e.to_string())?;
                // `update` answers whether the bytes changed, which they need not.
                if !wrote {
                    return Err(meanwhile());
                }
            }
            None => {
                let dir = file.parent().ok_or_else(meanwhile)?;
                let _lock = crate::rewrite::Lock::bounded(dir).map_err(|e| e.to_string())?;
                if std::fs::read_to_string(&file).ok().as_deref() != Some(one.saved.as_str()) {
                    return Err(meanwhile());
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
    let ran = |args: &[&str]| -> Result<(), String> {
        let run = git::run(root, args, super::super::WRITE)
            .map_err(|unavailable| unavailable.to_string())?;
        if run.ok() { Ok(()) } else { Err(tail(&run)) }
    };
    ran(&args)?;
    ran(&["update-index", "-q", "--refresh"])
}
