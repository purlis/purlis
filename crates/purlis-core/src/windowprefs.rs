// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! How one operator likes their window: **the layout and the theme, each a file beside
//! `machine.json`** in charter's own config directory.
//!
//! Both are "how one operator likes their window" rather than facts about a plane — the
//! argument ADR 0040 made for pins — so neither is committed to `charter.toml`, where it
//! would arrive with every clone and rearrange or repaint somebody else's window. And neither is
//! a field of the machine store: [`crate::machine`] keeps five things and says the count is
//! load-bearing, and a region arrangement or a colour names nothing that store holds.
//!
//! **Files, because a file is the one form an operator can hand-edit** (M6.9). A layout's `side`
//! and `order` have no control in the window yet, so until one exists the file is the only way
//! to reach them; `docs/design-system.md` documents both formats for exactly that reader.
//!
//! **Read before the window exists, and handed to it at creation.** A webview answers a Tauri
//! command asynchronously, so a layout fetched *from* the window lands after the first paint:
//! the default arrangement is painted and then re-laid-out, which is the flash
//! charter-app#141 left and ADR 0038 removed. So `app/src-tauri` reads both files here, before
//! the window is built, and puts what it read into the page with the window's initialization
//! script. The first frame has it; nothing is fetched.
//!
//! # What this module decides, and what it leaves to the window
//!
//! The **envelope** is decided here: the file is a JSON object, and a layout says which version
//! of the format it is and holds a `regions` array. A file that fails any of that is not in
//! force and the reason travels with the reading ([`Reading::trouble`]), so the window can put
//! it where purlis says such things — the Inbox — rather than in a console nobody
//! reads.
//!
//! **What a region means is the window's**, because the vocabulary is: the regions are
//! `app/src/regions.ts`'s catalogue, and its `load` takes whatever this module hands it, falls
//! back field by field and says what it put right. **What a token means is the theme engine's**
//! ([`crate::theme`]): [`crate::theme::read_theirs`] reads the theme file's text through a
//! handle on the config folder, as [`read_theme_text`] does, and resolves it before the window
//! is handed anything.
//!
//! # Everything read back is attacker-influenced
//!
//! The same rule as the store beside it, and the same read: [`crate::machine::read_beside`] —
//! no link on the way or at the leaf, a plain file asked of the open descriptor, a size bound,
//! `O_NONBLOCK` — because this read happens before there is a window, and a FIFO or a planted
//! giant here is a launch that never finishes. The theme's values are additionally held to a
//! hex grammar by the theme engine, which is what stands between a theme file and a stylesheet.

use std::io;
use std::path::{Path, PathBuf};

/// The window's arrangement, inside [`crate::machine::DIR`].
pub const LAYOUT: &str = "layout.json";

/// The operator's own theme, inside [`crate::machine::DIR`]. The address
/// `docs/design-system.md` has given it since M6.
pub const THEME: &str = "theme.json";

/// The version of the layout format purlis writes: 2, where each project keeps its own
/// arrangement and the left side its open view (#1673).
///
/// A newer purlis's format read by an older one is exactly the case a version exists to catch,
/// so any version but [`LAYOUT_READS`] is not in force: the window draws the default and says
/// so.
pub const LAYOUT_VERSION: u64 = 2;

/// The versions purlis reads: version 1 too, which the window moves forward field by field
/// (`app/src/regions.ts`), so an upgrade keeps every arrangement a person saved.
pub const LAYOUT_READS: &[u64] = &[1, 2];

/// The layout's field for each project's own arrangement (#1673), by the project's path.
pub const PROJECTS: &str = "projects";

/// The most projects whose entries the file keeps: past it, the projects opened longest ago
/// lose theirs first and are drawn from the machine's arrangement.
pub const MOST_PROJECTS: usize = 32;

/// The most bytes the projects' entries take of the file, written out (#1686): each keeps what
/// its views keep beside its arrangement (`app/src/projectViews.ts`), so a count alone no
/// longer bounds them. With the dismissals' half ([`DISMISSED_MOST_BYTES`]) the rest of the
/// file keeps an eighth of [`MAX_BYTES`]. Past it, the projects opened longest ago lose theirs
/// first. `app/src/regions.ts` holds what a window sends to the same number.
pub const PROJECTS_MOST_BYTES: u64 = MAX_BYTES * 3 / 8;

/// The most either file may be.
///
/// A layout is three placements and a theme is some sixty colours and nine timings; both fit in
/// a few kilobytes with room to spare. Read whole, before there is a window.
pub const MAX_BYTES: u64 = 64 * 1024;

/// What a read of one of these files came back with.
///
/// Serialised as it is into the window's initialization script, so its field names are the
/// ones the window reads (`app/src/regions.ts`); the theme's reading is resolved by
/// [`crate::theme::read_theirs`] before it reaches the window.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct Reading {
    /// Where the file is, or would be — what the window names when it tells the operator to
    /// fix one or to write one. Empty only when the machine has no config home at all.
    pub path: String,
    /// Whether there is a file at all — the one question a first launch after an upgrade asks
    /// before it moves the arrangement web storage used to hold into the file.
    pub found: bool,
    /// The document, when the file was there and charter can use it.
    pub document: Option<serde_json::Value>,
    /// Why a file that is there is not in force, in the words to put in front of whoever wrote
    /// it. `None` whenever [`Self::document`] is `Some`, and whenever there is no file.
    pub trouble: Option<String>,
}

impl Reading {
    fn absent(target: &Path) -> Self {
        Self {
            path: target.display().to_string(),
            ..Self::default()
        }
    }

    fn refused(target: &Path, why: impl std::fmt::Display) -> Self {
        Self {
            path: target.display().to_string(),
            found: true,
            document: None,
            trouble: Some(format!("{} {why}", target.display())),
        }
    }
}

/// Where the layout file is under `config_root`.
pub fn layout_path(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join(LAYOUT)
}

/// Where the operator's theme is under `config_root`.
pub fn theme_path(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join(THEME)
}

/// **Use built-in** (NO-6): the operator's theme file moved aside to `theme.aside.json`, or
/// the next free `theme.aside-N.json`, **never over anything** and never deleted, so the next
/// launch draws what is in force without it and the file is still there to mend. Answers where
/// it went. Only on the operator's press, after the window asked. Refused, moving nothing, when
/// there is no theme file or it is not a plain file (a link is moved by nobody here).
pub fn use_built_in_theme(config_root: &Path) -> Result<String, String> {
    move_aside(config_root, THEME, "theme", |file| {
        format!(
            "there is no theme file at {}, so the built-in is already in force",
            file.display()
        )
    })
}

/// **Use the default layout** (#1289): the layout file moved aside to `layout.aside.json`, or
/// the next free `layout.aside-N.json`, as [`use_built_in_theme`] moves the theme: **never over
/// anything**, never deleted, refused for no file or one that is not a plain file. The next
/// launch draws the default arrangement, and the file is still there to mend.
///
/// **What goes aside with it** is everything the file keeps besides the arrangement: the text
/// sizes, the editor, how chats are listed, the Notices dismissed in each project
/// ([`set_dismissed`]) and the ones seen once on this machine ([`see_on_this_machine`]). Pins
/// are the machine store's, and stay. The window says so before it asks. Under the
/// layout's lock, so a dismissal written meanwhile goes either into the file moved aside or
/// into the next one, and is never written over the move.
pub fn use_default_layout(config_root: &Path) -> Result<String, String> {
    let _held = crate::machine::Lock::named(config_root, LAYOUT_LOCK);
    move_aside(config_root, LAYOUT, "layout", |file| {
        format!(
            "there is no layout file at {}, so the default layout is already in force",
            file.display()
        )
    })
}

/// `name` in the machine's directory, moved to `<stem>.aside.json` or the next free
/// `<stem>.aside-N.json`, never over a file; `absent` says there is none to move.
fn move_aside(
    config_root: &Path,
    name: &str,
    stem: &str,
    absent: impl FnOnce(&Path) -> String,
) -> Result<String, String> {
    let dir = crate::machine::dir(config_root);
    let file = dir.join(name);
    match file.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Err(absent(&file)),
        Err(e) => return Err(format!("purlis could not look at {}: {e}", file.display())),
        Ok(meta) if !meta.is_file() => {
            return Err(format!(
                "{} is not a plain file, so purlis moves nothing",
                file.display()
            ));
        }
        Ok(_) => {}
    }
    for n in 1..=99 {
        let to = if n == 1 {
            dir.join(format!("{stem}.aside.json"))
        } else {
            dir.join(format!("{stem}.aside-{n}.json"))
        };
        match crate::guest::rename_new(&file, &to) {
            Ok(true) => return Ok(to.display().to_string()),
            Ok(false) => continue,
            Err(e) => {
                return Err(format!(
                    "purlis could not move {} aside: {e}",
                    file.display()
                ));
            }
        }
    }
    Err(format!(
        "every name from {stem}.aside.json to {stem}.aside-99.json is taken beside {}, so \
         nothing was moved",
        file.display()
    ))
}

/// The window's layout, as a document the window can load, or why not.
///
/// **This never fails**, because its only caller is a launch. No file is a first launch; a file
/// charter cannot read or cannot use is the default arrangement plus a reason.
pub fn read_layout(config_root: &Path) -> Reading {
    read(config_root, LAYOUT, "the window's layout", layout_problem)
}

/// The operator's theme file as text, read the way every file beside `machine.json` is.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ThemeText {
    /// Where the file is, or would be.
    pub path: String,
    /// Whether there is a file at all.
    pub found: bool,
    /// Its text, when purlis could read it.
    pub text: Option<String>,
    /// Why a file that is there could not be read.
    pub trouble: Option<String>,
}

/// **The operator's theme, as text** for the theme engine ([`crate::theme::load_text`]), or why
/// it could not be read. Nothing about what it says is judged here: whether it is JSON, an
/// object and a theme is the engine's one rule, the same for every theme wherever it comes from.
pub fn read_theme_text(config_root: &Path) -> ThemeText {
    crate::theme::TheirsOpened::open(config_root).text()
}

fn read(
    config_root: &Path,
    name: &str,
    what: &str,
    problem: fn(&serde_json::Value) -> Option<String>,
) -> Reading {
    let target = crate::machine::dir(config_root).join(name);
    let text = match crate::machine::read_beside(config_root, name, MAX_BYTES, what) {
        Ok(None) => return Reading::absent(&target),
        Ok(Some(text)) => text,
        // The refusal already names the path; saying it twice reads as two files.
        Err(why) => {
            return Reading {
                trouble: Some(format!("purlis could not read it: {why}")),
                found: true,
                ..Reading::absent(&target)
            };
        }
    };
    let document: serde_json::Value = match serde_json::from_str(&text) {
        Ok(document) => document,
        Err(why) => return Reading::refused(&target, format!("is not JSON: {why}")),
    };
    if let Some(why) = problem(&document) {
        return Reading::refused(&target, why);
    }
    Reading {
        found: true,
        document: Some(document),
        ..Reading::absent(&target)
    }
}

/// [`LAYOUT_READS`] as a sentence says them: `1 and 2`, or `1, 2 and 3`.
fn versions_read() -> String {
    let said: Vec<String> = LAYOUT_READS.iter().map(u64::to_string).collect();
    match said.split_last() {
        Some((last, rest)) if !rest.is_empty() => format!("{} and {last}", rest.join(", ")),
        _ => said.concat(),
    }
}

/// What is wrong with a layout's envelope, or `None` when the window can load it.
fn layout_problem(document: &serde_json::Value) -> Option<String> {
    let Some(object) = document.as_object() else {
        return Some("is not a layout: it is not a JSON object".to_owned());
    };
    match object.get("version") {
        None => {
            return Some(format!(
                "says no version, so purlis cannot say what it means; a layout says \
                 \"version\": {LAYOUT_VERSION}"
            ));
        }
        Some(found)
            if found
                .as_u64()
                .is_some_and(|one| LAYOUT_READS.contains(&one)) => {}
        Some(found) => {
            return Some(format!(
                "is version {found}, and this purlis reads versions {}",
                versions_read()
            ));
        }
    }
    if !object
        .get("regions")
        .is_some_and(serde_json::Value::is_array)
    {
        return Some("has no \"regions\" list".to_owned());
    }
    None
}

/// Writes into the window's layout **only the keys the window changed** (#9988).
///
/// `text` is a patch, as the window serialised it: a JSON object of the keys this window
/// changed, each with what it holds now, or `null` where it is back at its default and the file
/// leaves it out. Under the file's lock, each is put into the document on disk and every other
/// key is kept as the file has it, so two windows changing different keys both keep theirs, in
/// whichever order they write: a window holds what it read at its launch, and a whole document
/// written back by one would put back its stale copy of what another changed since.
///
/// - **The envelope still holds**: a `version` sent is one [`read_layout`] reads, and `regions`
///   sent is a list, so the window can never write a file the next launch refuses. No file yet,
///   or one that is not in force, is the default arrangement (`"regions": []`) with the patch in
///   it: the window drew the default and said why, so of a file it could not use only the
///   dismissals and the projects' entries are carried over ([`carried_over`]), as a whole
///   document written before kept them too.
/// - **The dismissals are the file's, never the window's** (NO-2): [`set_dismissed`] writes them,
///   and a patch's are ignored.
/// - **A project the window sends replaces the file's entry for it**, and the file keeps every
///   project it did not send (#1673, [`keep_other_projects`]).
///
/// What lands on disk is always a JSON document purlis wrote. **A file purlis could not read is
/// never overwritten** — a link, a FIFO, a giant, a permission it lacks. That is
/// [`crate::machine::update`]'s rule, for its reason: content that did not parse is replaced,
/// because the operator acted on a window that told them so, but a path purlis could not read is
/// a compromised path or a failing disk, and writing over it fixes nothing.
pub fn write_layout(config_root: &Path, text: &str) -> io::Result<()> {
    write_layout_then(config_root, text, |_| {})
}

/// [`write_layout`], then **`told` with the patch**, once it has landed and while the file's
/// lock is still held (#9988): the app tells every window from there, so two windows writing the
/// same key hear the changes in the order the file took them. What is told is the patch as the
/// window sent it, less the dismissals, which are never a window's; a project the bounds let go
/// of is still among it, and each window keeps its own projects anyway. A patch refused, or not
/// written, is never told.
pub fn write_layout_then(
    config_root: &Path,
    text: &str,
    told: impl FnOnce(&serde_json::Value),
) -> io::Result<()> {
    let refused = |why: String| io::Error::new(io::ErrorKind::InvalidInput, why);
    let patch: serde_json::Value = serde_json::from_str(text)
        .map_err(|why| refused(format!("the window sent a layout that is not JSON: {why}")))?;
    let serde_json::Value::Object(mut patch) = patch else {
        return Err(refused(
            "the window sent a layout that is not a JSON object".to_owned(),
        ));
    };
    if let Some(version) = patch.get("version")
        && !version
            .as_u64()
            .is_some_and(|one| LAYOUT_READS.contains(&one))
    {
        return Err(refused(format!(
            "the window sent a layout of version {version}, and this purlis reads versions {}",
            versions_read()
        )));
    }
    if patch
        .get("regions")
        .is_some_and(|regions| !regions.is_array())
    {
        return Err(refused(
            "the window sent a layout whose \"regions\" is not a list".to_owned(),
        ));
    }
    patch.remove(DISMISSED);
    let applied = serde_json::Value::Object(patch.clone());
    let _held = crate::machine::Lock::named(config_root, LAYOUT_LOCK);
    let on_disk =
        match crate::machine::read_beside(config_root, LAYOUT, MAX_BYTES, "the window's layout") {
            Ok(text) => text,
            Err(why) => {
                return Err(io::Error::new(
                    io::ErrorKind::PermissionDenied,
                    format!("purlis will not overwrite a layout it could not read: {why}"),
                ));
            }
        };
    let mut document =
        match on_disk.and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok()) {
            Some(was) if layout_problem(&was).is_none() => was,
            refused => carried_over(refused),
        };
    let object = document
        .as_object_mut()
        .expect("layout_problem refuses a document that is not an object");
    let was_projects = object.remove(PROJECTS);
    let sent_projects = patch.remove(PROJECTS);
    for (key, value) in patch {
        if value.is_null() {
            object.remove(&key);
        } else {
            object.insert(key, value);
        }
    }
    let sent: Vec<String> = sent_projects
        .as_ref()
        .and_then(serde_json::Value::as_object)
        .map(|projects| projects.keys().cloned().collect())
        .unwrap_or_default();
    match sent_projects {
        // Not sent: the file's, as it has them.
        None => {
            if let Some(was) = was_projects {
                object.insert(PROJECTS.to_owned(), was);
            }
        }
        Some(serde_json::Value::Null) => {}
        Some(projects) => {
            object.insert(PROJECTS.to_owned(), projects);
            let mut was_projects = was_projects;
            keep_other_projects(config_root, object, was_projects.as_mut());
        }
    }
    within_the_file(config_root, &mut document, &sent)?;
    write_document(config_root, &document)?;
    told(&applied);
    Ok(())
}

/// **What a patch goes onto when the file is not in force** (#9988): the default arrangement
/// (`"regions": []`), and of a file that parsed only its dismissals and its projects' entries,
/// which are never the window's to forget. A file that is not in force is drawn as the default,
/// so nothing else of it is kept; but what was dismissed, and how each project was left, are
/// kept by the core and the projects' own entries, and a window that drew the default did not
/// mean to drop them (before #9988 the core kept both from such a file too).
fn carried_over(refused: Option<serde_json::Value>) -> serde_json::Value {
    let mut fresh = serde_json::Map::new();
    fresh.insert("version".to_owned(), LAYOUT_VERSION.into());
    fresh.insert("regions".to_owned(), serde_json::Value::Array(Vec::new()));
    if let Some(serde_json::Value::Object(mut was)) = refused {
        for key in [DISMISSED, PROJECTS] {
            if let Some(kept) = was.remove(key) {
                fresh.insert(key.to_owned(), kept);
            }
        }
    }
    serde_json::Value::Object(fresh)
}

/// **The whole file is never one the next launch refuses for its size** (F4, #1686): should
/// the dismissals, the projects and the rest together still be past [`MAX_BYTES`], projects
/// are let go until it fits: first the ones this window did not send, then the ones it did,
/// each the one opened longest ago first, so the project in front goes last. Whole entries
/// go, never part of one, and the document is written out again after each, so what lands is
/// always JSON. Should it still be past [`MAX_BYTES`] with no project left, **nothing is
/// written**: the file on disk, which a launch reads, is kept rather than replaced by one the
/// next launch refuses whole.
fn within_the_file(
    config_root: &Path,
    document: &mut serde_json::Value,
    sent: &[String],
) -> io::Result<()> {
    let size = |document: &serde_json::Value| {
        serde_json::to_string_pretty(document).map_or(u64::MAX, |text| text.len() as u64 + 1)
    };
    if size(document) <= MAX_BYTES {
        return Ok(());
    }
    let (theirs, ours): (Vec<String>, Vec<String>) = document
        .get(PROJECTS)
        .and_then(serde_json::Value::as_object)
        .map(|projects| projects.keys().cloned().collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        .partition(|project| !sent.contains(project));
    // Popped from the end: the window's own last, each list the one opened longest ago first.
    let mut oldest_last = by_opened(config_root, ours);
    oldest_last.extend(by_opened(config_root, theirs));
    while size(document) > MAX_BYTES {
        let Some(oldest) = oldest_last.pop() else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "the window sent a layout that would be past {MAX_BYTES} bytes with no \
                     project's own kept, so the layout on disk was kept"
                ),
            ));
        };
        if let Some(projects) = document
            .get_mut(PROJECTS)
            .and_then(serde_json::Value::as_object_mut)
        {
            projects.remove(&oldest);
        }
    }
    Ok(())
}

/// `projects`, the ones opened last first (the machine store's recents), so the one opened
/// longest ago is popped first.
fn by_opened(config_root: &Path, mut projects: Vec<String>) -> Vec<String> {
    let store = crate::machine::read(config_root).store;
    let opened = |one: &str| store.recent(Path::new(one)).map_or(0, |entry| entry.opened);
    projects.sort_by_key(|one| std::cmp::Reverse(opened(one)));
    projects
}

/// **A window sends only the projects it arranged, and the file keeps everyone else's**
/// (#1673): another window may have arranged its own project since this one launched, and the
/// whole map written back by one would take that away. So the projects on disk that `object`
/// does not name are kept, and the file is held to [`MOST_PROJECTS`] and
/// [`PROJECTS_MOST_BYTES`]: the ones opened longest ago (the machine store's recents) are let
/// go first, and never one the window just sent, which the window holds to the same bounds.
fn keep_other_projects(
    config_root: &Path,
    object: &mut serde_json::Map<String, serde_json::Value>,
    on_disk: Option<&mut serde_json::Value>,
) {
    let Some(serde_json::Value::Object(on_disk)) = on_disk.map(serde_json::Value::take) else {
        return;
    };
    let sent = object
        .entry(PROJECTS.to_owned())
        .or_insert_with(|| serde_json::Value::Object(serde_json::Map::new()));
    let Some(sent) = sent.as_object_mut() else {
        // Not a map: the window's to explain, and nothing of the file's is merged into it.
        return;
    };
    let mut others: Vec<String> = Vec::new();
    for (project, held) in on_disk {
        if !sent.contains_key(&project) {
            others.push(project.clone());
            sent.insert(project, held);
        }
    }
    let bytes = |sent: &serde_json::Map<String, serde_json::Value>| {
        serde_json::to_string_pretty(sent).map_or(u64::MAX, |text| text.len() as u64)
    };
    if sent.len() <= MOST_PROJECTS && bytes(sent) <= PROJECTS_MOST_BYTES {
        return;
    }
    let mut others = by_opened(config_root, others);
    while sent.len() > MOST_PROJECTS || bytes(sent) > PROJECTS_MOST_BYTES {
        let Some(oldest) = others.pop() else { break };
        sent.remove(&oldest);
    }
}

fn write_document(config_root: &Path, document: &serde_json::Value) -> io::Result<()> {
    let dir = crate::machine::private_dir(config_root)?;
    let pretty = serde_json::to_string_pretty(document)
        .expect("a document that was just parsed can always be written");
    crate::machine::write_beside(config_root, &dir.join(LAYOUT), (pretty + "\n").as_bytes())
}

/// The layout's field for the Notices dismissed until their cause changes (NO-2, V91j).
pub const DISMISSED: &str = "dismissed";

/// **The key of what the person has seen once on this machine** (#1501), in [`DISMISSED`]
/// beside the projects' paths: a Notice shown once per machine, whatever the project, is kept
/// here. Never a project's key, since a project is keyed by its absolute path, and never pushed
/// out by the projects' dismissals ([`DISMISSED_MOST_BYTES`]): dropping it would show it again.
pub const ON_THIS_MACHINE: &str = "on this machine";

/// **The only causes kept [`ON_THIS_MACHINE`]**: each a Notice shown once per machine. Any
/// other cause given for that key, or found under it, is dropped, so the list is never more
/// than these few words and the file's bound holds without trimming it. `app/src/dismissals.ts`
/// holds the same list (`ONCE_ON_THIS_MACHINE`), and `windowprefs.test.ts` holds it to this one.
pub const ONCE_ON_THIS_MACHINE: &[&str] = &[
    "chip-explained",
    "theme-folder-offered",
    // The upgrade to the `watch` policy, announced once (Q308a).
    "policy-watch-announced",
    // The offer to put `purlis` on PATH, made once on a machine already set up (#10582).
    "purlis-not-in-terminal",
];

/// The lock a read-modify-write of the layout file holds, beside it.
const LAYOUT_LOCK: &str = "layout.json.lock";

/// The most the dismissals may take of the file, written out: half of [`MAX_BYTES`], so the
/// regions, the sizes and the editor always have the other half, and the file is never one the
/// next launch refuses whole for its size (F4).
pub const DISMISSED_MOST_BYTES: u64 = MAX_BYTES / 2;

/// **Keeps the Notices dismissed in one project** (NO-2, V91j), replacing only that project's
/// list in the layout file, under the file's lock: every other project's, and everything else
/// in the file, is as the file has it. Two windows each dismissing in their own project both
/// keep theirs. An empty list takes the project out.
///
/// **Bounded** ([`DISMISSED_MOST_BYTES`]): past it, the projects opened longest ago (the
/// machine store's recents) lose theirs first, and `project` keeps what fits last. A dismissal
/// dropped this way only shows its Notice again.
///
/// No file yet is a layout with nothing in it but this; a file charter could not read, or
/// cannot use, is refused and left as it is.
pub fn set_dismissed(config_root: &Path, project: &str, causes: &[String]) -> io::Result<()> {
    edit_dismissed(config_root, project, |_| causes.to_vec())
}

/// **Keeps `cause` as seen [`ON_THIS_MACHINE`]** (#1501): added to what the file holds there,
/// read and written under the file's lock, so two windows seeing two causes keep both and one
/// seeing what the other already saw changes nothing. A cause not in
/// [`ONCE_ON_THIS_MACHINE`] is refused.
pub fn see_on_this_machine(config_root: &Path, cause: &str) -> io::Result<()> {
    if !ONCE_ON_THIS_MACHINE.contains(&cause) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            format!("{cause:?} is not a Notice shown once per machine"),
        ));
    }
    edit_dismissed(config_root, ON_THIS_MACHINE, |held| {
        let mut causes = held.to_vec();
        if !causes.iter().any(|one| one == cause) {
            causes.push(cause.to_owned());
        }
        causes
    })
}

/// Whether `cause` was seen [`ON_THIS_MACHINE`], as the layout file says now: what a window
/// asks before it shows a Notice shown once per machine, since another window may have seen it
/// after this one launched. A file purlis cannot read or use says no.
pub fn seen_on_this_machine(config_root: &Path, cause: &str) -> bool {
    read_layout(config_root)
        .document
        .and_then(|document| document.get(DISMISSED)?.get(ON_THIS_MACHINE).cloned())
        .and_then(|held| held.as_array().cloned())
        .is_some_and(|held| held.iter().any(|one| one.as_str() == Some(cause)))
}

/// **Whether the layout file keeps anything of `project`** (#5648): an arrangement or a view's
/// own (`projects`), or a Notice dismissed there (`dismissed`), each by the project's root as the
/// window keys it. What this machine's window wrote of a project says it opened that project
/// before. A file purlis cannot read or use says no.
pub fn keeps_project(config_root: &Path, project: &str) -> bool {
    read_layout(config_root).document.is_some_and(|document| {
        [PROJECTS, DISMISSED].iter().any(|field| {
            document
                .get(field)
                .and_then(|held| held.get(project))
                .is_some()
        })
    })
}

/// Only the causes [`ONCE_ON_THIS_MACHINE`] lists, each once, in the order given.
fn only_once<'a>(causes: impl IntoIterator<Item = &'a str>) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for cause in causes {
        if ONCE_ON_THIS_MACHINE.contains(&cause) && !kept.iter().any(|one| one == cause) {
            kept.push(cause.to_owned());
        }
    }
    kept
}

/// Replaces `project`'s dismissals with what `next` makes of what the file holds for it, under
/// the file's lock, and holds the whole to its bound.
fn edit_dismissed(
    config_root: &Path,
    project: &str,
    next: impl FnOnce(&[String]) -> Vec<String>,
) -> io::Result<()> {
    let _held = crate::machine::Lock::named(config_root, LAYOUT_LOCK);
    let text = crate::machine::read_beside(config_root, LAYOUT, MAX_BYTES, "the window's layout")
        .map_err(|why| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("purlis will not write into a layout it could not read: {why}"),
        )
    })?;
    let mut document = match text {
        None => serde_json::json!({ "version": LAYOUT_VERSION, "regions": [] }),
        Some(text) => {
            let document: serde_json::Value = serde_json::from_str(&text).map_err(|why| {
                io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("the layout is not JSON, so nothing is written into it: {why}"),
                )
            })?;
            if let Some(why) = layout_problem(&document) {
                return Err(io::Error::new(
                    io::ErrorKind::InvalidData,
                    format!("the layout {why}, so nothing is written into it"),
                ));
            }
            document
        }
    };
    let object = document
        .as_object_mut()
        .expect("layout_problem refuses a document that is not an object");
    let mut dismissed = match object.remove(DISMISSED) {
        Some(serde_json::Value::Object(held)) => held,
        _ => serde_json::Map::new(),
    };
    let held: Vec<String> = dismissed
        .remove(project)
        .and_then(|held| held.as_array().cloned())
        .unwrap_or_default()
        .iter()
        .filter_map(|one| one.as_str().map(str::to_owned))
        .collect();
    let mut causes = next(&held);
    if project == ON_THIS_MACHINE {
        causes = only_once(causes.iter().map(String::as_str));
    }
    if !causes.is_empty() {
        dismissed.insert(project.to_owned(), serde_json::json!(causes));
    }
    // What was seen once is never trimmed by the bound, so it is held to its few words here,
    // whoever wrote it there: a hand-edited list under the key is cut to them.
    if project != ON_THIS_MACHINE
        && let Some(seen) = dismissed.remove(ON_THIS_MACHINE)
    {
        let seen = seen.as_array().cloned().unwrap_or_default();
        let kept = only_once(seen.iter().filter_map(serde_json::Value::as_str));
        if !kept.is_empty() {
            dismissed.insert(ON_THIS_MACHINE.to_owned(), serde_json::json!(kept));
        }
    }
    within_bound(config_root, project, &mut dismissed);
    if !dismissed.is_empty() {
        object.insert(DISMISSED.to_owned(), serde_json::Value::Object(dismissed));
    }
    write_document(config_root, &document)
}

/// Drops dismissals until they fit [`DISMISSED_MOST_BYTES`]: other projects, opened longest
/// ago first, then `project`'s own from the end.
fn within_bound(
    config_root: &Path,
    project: &str,
    dismissed: &mut serde_json::Map<String, serde_json::Value>,
) {
    let size = |dismissed: &serde_json::Map<String, serde_json::Value>| {
        serde_json::to_string_pretty(dismissed).map_or(u64::MAX, |text| text.len() as u64)
    };
    if size(dismissed) <= DISMISSED_MOST_BYTES {
        return;
    }
    let store = crate::machine::read(config_root).store;
    let opened = |one: &str| store.recent(Path::new(one)).map_or(0, |entry| entry.opened);
    // What was seen once on this machine is a handful of words, and dropping it would show it
    // again: it is never one of the others pushed out.
    let mut others: Vec<String> = dismissed
        .keys()
        .filter(|one| *one != project && *one != ON_THIS_MACHINE)
        .cloned()
        .collect();
    others.sort_by_key(|one| std::cmp::Reverse(opened(one)));
    while size(dismissed) > DISMISSED_MOST_BYTES {
        let Some(oldest) = others.pop() else { break };
        dismissed.remove(&oldest);
    }
    // Then `project`'s own, last first. Each cause is counted off as it goes (its text, its
    // quotes, the indent, the comma and the line), and the whole is measured again after, so a
    // list of thousands is not written out once per cause.
    let mut over = size(dismissed).saturating_sub(DISMISSED_MOST_BYTES);
    while over > 0 {
        let Some(serde_json::Value::Array(own)) = dismissed.get_mut(project) else {
            return;
        };
        let Some(last) = own.pop() else {
            dismissed.remove(project);
            return;
        };
        if own.is_empty() {
            dismissed.remove(project);
            return;
        }
        over = over.saturating_sub(last.to_string().len() as u64 + 8);
        if over == 0 {
            over = size(dismissed).saturating_sub(DISMISSED_MOST_BYTES);
        }
    }
}

/// **Re-keys the projects' own entries when a project moves** (#1698): each key of
/// [`PROJECTS`] and of [`DISMISSED`] that `moved` answers for is put under the key it answers,
/// read and written under the file's lock.
///
/// - **Never over another entry**: where the file already holds the answered key, both entries
///   are left as they are, never merged and never one put over the other.
/// - **Only a project's key**: [`ON_THIS_MACHINE`] is never asked about.
/// - **Fail closed**: a file purlis could not read, or that is not a layout, is refused and left
///   as it is, with why. No file is nothing to do. The file is written only when a key moved.
///
/// Answers how many entries moved.
pub fn rekey_projects(
    config_root: &Path,
    moved: impl Fn(&str) -> Option<String>,
) -> io::Result<usize> {
    let _held = crate::machine::Lock::named(config_root, LAYOUT_LOCK);
    let text = crate::machine::read_beside(config_root, LAYOUT, MAX_BYTES, "the window's layout")
        .map_err(|why| {
        io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("purlis will not write into a layout it could not read: {why}"),
        )
    })?;
    let Some(text) = text else {
        return Ok(0);
    };
    let mut document: serde_json::Value = serde_json::from_str(&text).map_err(|why| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the layout is not JSON, so nothing is written into it: {why}"),
        )
    })?;
    if let Some(why) = layout_problem(&document) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!("the layout {why}, so nothing is written into it"),
        ));
    }
    let mut count = 0;
    for field in [PROJECTS, DISMISSED] {
        let Some(map) = document
            .get_mut(field)
            .and_then(serde_json::Value::as_object_mut)
        else {
            continue;
        };
        let pairs: Vec<(String, String)> = map
            .keys()
            .filter(|key| *key != ON_THIS_MACHINE)
            .filter_map(|key| moved(key).map(|to| (key.clone(), to)))
            .filter(|(from, to)| from != to && to != ON_THIS_MACHINE)
            .collect();
        for (from, to) in pairs {
            if map.contains_key(&to) {
                continue;
            }
            if let Some(entry) = map.remove(&from) {
                map.insert(to, entry);
                count += 1;
            }
        }
    }
    if count > 0 {
        write_document(config_root, &document)?;
    }
    Ok(count)
}

/// Writes the layout **only when there is no file yet**, and says whether it did.
///
/// This is the one-time move of the arrangement web storage used to hold (`charter.layout`)
/// into the file. It must never replace a file: the operator may have written one by hand
/// before the first launch of this version, and a migration that clobbered it would be the
/// upgrade throwing their edit away. Anything at the path — a file, a link, something charter
/// cannot read — means the move has nothing to do.
pub fn adopt_layout(config_root: &Path, text: &str) -> io::Result<bool> {
    match std::fs::symlink_metadata(layout_path(config_root)) {
        Ok(_) => return Ok(false),
        Err(gone) if gone.kind() == io::ErrorKind::NotFound => {}
        Err(other) => return Err(other),
    }
    write_layout(config_root, text).map(|()| true)
}

#[cfg(all(test, unix))]
mod tests {
    use std::os::unix::fs::PermissionsExt;

    use super::*;

    const A_LAYOUT: &str =
        r#"{"version":1,"regions":[{"id":"explorer","side":"right","order":0,"collapsed":false}]}"#;

    fn home() -> tempfile::TempDir {
        tempfile::tempdir().expect("a temp config home")
    }

    fn put(home: &Path, name: &str, text: &str) {
        std::fs::create_dir_all(crate::machine::dir(home)).unwrap();
        std::fs::write(crate::machine::dir(home).join(name), text).unwrap();
    }

    fn trouble(reading: &Reading) -> &str {
        reading.trouble.as_deref().unwrap_or_default()
    }

    // ---------------------------------------------------------------- read

    #[test]
    fn no_file_is_a_first_launch_and_nothing_to_complain_about() {
        let home = home();
        let reading = read_layout(home.path());
        assert!(!reading.found);
        assert_eq!(reading.document, None);
        assert_eq!(reading.trouble, None);
        // Named all the same, so the window can say where one would go.
        assert_eq!(reading.path, layout_path(home.path()).display().to_string());
        let theme = read_theme_text(home.path());
        assert_eq!(
            theme,
            ThemeText {
                path: theme_path(home.path()).display().to_string(),
                ..ThemeText::default()
            }
        );
    }

    #[test]
    fn a_layout_on_disk_is_handed_to_the_window_as_it_was_written() {
        let home = home();
        put(home.path(), LAYOUT, A_LAYOUT);
        let reading = read_layout(home.path());
        assert!(reading.found);
        assert_eq!(reading.trouble, None);
        let document = reading.document.expect("a layout in force");
        assert_eq!(document["regions"][0]["side"], "right");
    }

    #[test]
    fn a_region_charter_does_not_know_is_the_windows_to_judge_not_a_refusal() {
        // The catalogue is `regions.ts`'s. A hand-edited file naming a region this build does
        // not have is still a layout: the window drops that one row and says so.
        let home = home();
        put(
            home.path(),
            LAYOUT,
            r#"{"version":1,"regions":[{"id":"minimap","side":"left","order":0}]}"#,
        );
        let reading = read_layout(home.path());
        assert_eq!(reading.trouble, None);
        assert!(reading.document.is_some());
    }

    #[test]
    fn a_layout_that_is_not_json_is_not_in_force_and_says_where_and_why() {
        let home = home();
        put(home.path(), LAYOUT, "{\"version\": 1, \"regions\": [");
        let reading = read_layout(home.path());
        assert!(reading.found);
        assert_eq!(reading.document, None);
        assert!(trouble(&reading).contains("is not JSON"), "{reading:?}");
        assert!(trouble(&reading).contains("layout.json"), "{reading:?}");
    }

    #[test]
    fn a_layout_with_no_version_or_another_one_is_not_in_force() {
        let home = home();
        put(home.path(), LAYOUT, r#"{"regions":[]}"#);
        assert!(trouble(&read_layout(home.path())).contains("says no version"));
        put(home.path(), LAYOUT, r#"{"version":3,"regions":[]}"#);
        assert!(trouble(&read_layout(home.path())).contains("is version 3"));
    }

    #[test]
    fn a_layout_of_either_version_this_purlis_reads_is_handed_to_the_window() {
        // Version 1 is what every purlis before #1673 wrote: the window moves it forward, so
        // the core hands it over as it is rather than refusing an upgrade's own file.
        let home = home();
        for version in LAYOUT_READS {
            put(
                home.path(),
                LAYOUT,
                &format!(r#"{{"version":{version},"regions":[]}}"#),
            );
            let reading = read_layout(home.path());
            assert_eq!(reading.trouble, None, "version {version}");
            assert_eq!(reading.document.expect("in force")["version"], *version);
        }
    }

    // ---------------------------------------------------------------- projects (#1673)

    fn projects_in(home: &Path) -> serde_json::Value {
        read_layout(home).document.expect("in force")[PROJECTS].clone()
    }

    #[test]
    fn two_windows_arranging_different_projects_both_keep_theirs() {
        // Each window sends only the projects it arranged; the file keeps the others'.
        let home = home();
        write_layout(
            home.path(),
            r#"{"version":2,"regions":[],"projects":{"/one":{"regions":[]}}}"#,
        )
        .unwrap();
        write_layout(
            home.path(),
            r#"{"version":2,"regions":[],"projects":{"/two":{"regions":[]}}}"#,
        )
        .unwrap();
        assert_eq!(
            projects_in(home.path()),
            serde_json::json!({ "/one": { "regions": [] }, "/two": { "regions": [] } })
        );
    }

    #[test]
    fn a_project_the_window_sends_replaces_what_the_file_held_for_it() {
        let home = home();
        let one = |view: &str| {
            format!(
                r#"{{"version":2,"regions":[],"projects":{{"/one":{{"regions":[{{"id":"navigation","view":"{view}"}}]}}}}}}"#
            )
        };
        write_layout(home.path(), &one("chats")).unwrap();
        write_layout(home.path(), &one("explorer")).unwrap();
        assert_eq!(
            projects_in(home.path())["/one"]["regions"][0]["view"],
            "explorer"
        );
    }

    #[test]
    fn the_projects_kept_are_bounded_and_the_ones_just_sent_are_never_let_go() {
        let home = home();
        let many: serde_json::Map<String, serde_json::Value> = (0..MOST_PROJECTS)
            .map(|at| (format!("/old/{at}"), serde_json::json!({ "regions": [] })))
            .collect();
        write_layout(
            home.path(),
            &serde_json::json!({ "version": 2, "regions": [], "projects": many }).to_string(),
        )
        .unwrap();
        write_layout(
            home.path(),
            r#"{"version":2,"regions":[],"projects":{"/new":{"regions":[]}}}"#,
        )
        .unwrap();
        let projects = projects_in(home.path());
        let kept = projects.as_object().expect("a map");
        assert_eq!(kept.len(), MOST_PROJECTS);
        assert!(kept.contains_key("/new"));
    }

    /// A project's entry with what its views keep (#1686), about `bytes` long as written.
    fn a_project_keeping(bytes: usize) -> serde_json::Value {
        let folded: Vec<String> = (0..bytes / 50)
            .map(|at| format!("workspace/repo-{at:0>30}"))
            .collect();
        serde_json::json!({ "explorer": { "folded": folded } })
    }

    #[test]
    fn the_projects_are_held_to_their_bytes_the_ones_opened_longest_ago_let_go_first() {
        // #1686: each project keeps what its views keep beside its arrangement, so a count
        // alone no longer holds the projects inside the file.
        let home = home();
        crate::machine::update(home.path(), |store| {
            for at in 0..20u64 {
                store.remember(Path::new(&format!("/old/{at}")), 100 + at);
            }
        })
        .unwrap();
        for at in 0..20 {
            write_layout(
                home.path(),
                &serde_json::json!({
                    "version": 2,
                    "regions": [],
                    "projects": { format!("/old/{at}"): a_project_keeping(2000) },
                })
                .to_string(),
            )
            .unwrap();
        }
        let projects = projects_in(home.path());
        let kept = projects.as_object().expect("a map");
        let bytes = serde_json::to_string_pretty(&projects).unwrap().len() as u64;
        assert!(bytes <= PROJECTS_MOST_BYTES, "{bytes} bytes");
        assert!(kept.contains_key("/old/19"), "the one just sent is kept");
        assert!(
            kept.contains_key("/old/18"),
            "the one opened next to last is kept"
        );
        assert!(
            !kept.contains_key("/old/0"),
            "the one opened first goes first"
        );
    }

    #[test]
    fn a_window_write_never_grows_the_file_past_what_a_launch_reads() {
        // F4 for the projects (#1686): with the dismissals at their half, whatever the
        // projects hold, the whole file is still one the next launch reads.
        let home = home();
        let causes: Vec<String> = (0..2000).map(|i| format!("pin-dormant:{i:0>60}")).collect();
        set_dismissed(home.path(), "/d", &causes).unwrap();
        let many: serde_json::Map<String, serde_json::Value> = (0..MOST_PROJECTS)
            .map(|at| (format!("/p/{at}"), a_project_keeping(2000)))
            .collect();
        write_layout(
            home.path(),
            &serde_json::json!({ "version": 2, "regions": [], "projects": many }).to_string(),
        )
        .unwrap();
        assert!(std::fs::metadata(layout_path(home.path())).unwrap().len() <= MAX_BYTES);
        assert!(read_layout(home.path()).trouble.is_none());
    }

    #[test]
    fn the_whole_file_lets_go_of_other_windows_projects_before_the_ones_sent() {
        // #1686: when the rest of the file leaves the projects less than their bound, the
        // project in front of the window that wrote is the last to go, however recently
        // another window opened its own.
        let home = home();
        crate::machine::update(home.path(), |store| {
            store.remember(Path::new("/mine"), 100);
            store.remember(Path::new("/theirs"), 200);
        })
        .unwrap();
        write_layout(
            home.path(),
            &serde_json::json!({
                "version": 2, "regions": [], "projects": { "/theirs": a_project_keeping(2000) },
            })
            .to_string(),
        )
        .unwrap();
        let causes: Vec<String> = (0..2000).map(|i| format!("pin-dormant:{i:0>60}")).collect();
        set_dismissed(home.path(), "/d", &causes).unwrap();
        // The rest of the file: room for one project's entry beside the dismissals, not two.
        let on_disk = std::fs::metadata(layout_path(home.path())).unwrap().len();
        let rest = "x".repeat(usize::try_from(MAX_BYTES - on_disk - 500).unwrap());
        write_layout(
            home.path(),
            &serde_json::json!({
                "version": 2, "regions": [], "rest": rest,
                "projects": { "/mine": a_project_keeping(2000) },
            })
            .to_string(),
        )
        .unwrap();
        let projects = projects_in(home.path());
        let kept = projects.as_object().expect("a map");
        assert!(kept.contains_key("/mine"), "the window's own is kept");
        assert!(!kept.contains_key("/theirs"), "another window's goes first");
        assert!(std::fs::metadata(layout_path(home.path())).unwrap().len() <= MAX_BYTES);
    }

    #[test]
    fn a_layout_past_the_file_with_no_project_left_is_not_written() {
        // #1686: a file past MAX_BYTES is refused whole at the next launch, so one that fits
        // only by losing more than its projects is not written, and the one on disk stays.
        let home = home();
        put(home.path(), LAYOUT, A_LAYOUT);
        let causes: Vec<String> = (0..2000).map(|i| format!("pin-dormant:{i:0>60}")).collect();
        set_dismissed(home.path(), "/d", &causes).unwrap();
        let before = std::fs::read_to_string(layout_path(home.path())).unwrap();
        let rest = "x".repeat(usize::try_from(MAX_BYTES).unwrap() / 2);
        let refused = write_layout(
            home.path(),
            &serde_json::json!({
                "version": 2, "regions": [], "rest": rest,
                "projects": { "/p": a_project_keeping(200) },
            })
            .to_string(),
        )
        .expect_err("past the file");
        assert_eq!(refused.kind(), io::ErrorKind::InvalidInput);
        assert_eq!(
            std::fs::read_to_string(layout_path(home.path())).unwrap(),
            before
        );
        assert!(read_layout(home.path()).trouble.is_none());
    }

    #[test]
    fn a_version_this_purlis_does_not_read_is_answered_with_every_one_it_does() {
        let home = home();
        put(home.path(), LAYOUT, r#"{"version":9,"regions":[]}"#);
        let said = trouble(&read_layout(home.path())).to_owned();
        assert!(
            said.contains("this purlis reads versions 1 and 2"),
            "{said}"
        );
    }

    #[test]
    fn a_version_1_file_on_disk_takes_the_windows_version_2_write() {
        let home = home();
        put(home.path(), LAYOUT, A_LAYOUT);
        write_layout(
            home.path(),
            r#"{"version":2,"regions":[{"id":"navigation","side":"right","order":0,"collapsed":false}]}"#,
        )
        .unwrap();
        let document = read_layout(home.path()).document.expect("in force");
        assert_eq!(document["version"], 2);
        assert_eq!(document["regions"][0]["id"], "navigation");
    }

    #[test]
    fn a_layout_that_is_not_an_object_or_holds_no_regions_is_not_in_force() {
        let home = home();
        put(home.path(), LAYOUT, "[1, 2, 3]");
        assert!(trouble(&read_layout(home.path())).contains("not a JSON object"));
        put(
            home.path(),
            LAYOUT,
            r#"{"version":1,"regions":{"explorer":"left"}}"#,
        );
        assert!(trouble(&read_layout(home.path())).contains("no \"regions\" list"));
    }

    #[test]
    fn a_link_where_the_layout_should_be_is_refused_rather_than_followed() {
        let home = home();
        let elsewhere = home.path().join("elsewhere.json");
        std::fs::write(&elsewhere, A_LAYOUT).unwrap();
        std::fs::create_dir_all(crate::machine::dir(home.path())).unwrap();
        std::os::unix::fs::symlink(&elsewhere, layout_path(home.path())).unwrap();
        let reading = read_layout(home.path());
        assert!(reading.found);
        assert_eq!(reading.document, None);
        assert!(trouble(&reading).contains("could not read"), "{reading:?}");
    }

    #[test]
    fn a_giant_layout_is_refused_before_it_is_read() {
        let home = home();
        put(
            home.path(),
            LAYOUT,
            &" ".repeat(usize::try_from(MAX_BYTES).unwrap() + 1),
        );
        assert!(trouble(&read_layout(home.path())).contains("never larger than"));
    }

    #[test]
    fn a_layout_exactly_as_large_as_the_bound_is_read() {
        // Padded with the whitespace JSON ignores, to the byte: 64 KiB is the bound.
        let home = home();
        let padding = usize::try_from(MAX_BYTES).unwrap() - A_LAYOUT.len();
        put(
            home.path(),
            LAYOUT,
            &format!("{A_LAYOUT}{}", " ".repeat(padding)),
        );
        let reading = read_layout(home.path());
        assert_eq!(reading.trouble, None, "{reading:?}");
        assert!(reading.document.is_some());
        assert_eq!(MAX_BYTES, 65_536);
    }

    #[test]
    fn a_theme_is_read_whole_and_judged_by_the_theme_engine() {
        let home = home();
        put(
            home.path(),
            THEME,
            r##"{"name":"Mine","appearance":"light","tokens":{"surface.base":"#fff","nonsense":1}}"##,
        );
        let reading = read_theme_text(home.path());
        assert_eq!(reading.trouble, None);
        assert!(reading.text.expect("a theme").contains("\"Mine\""));

        // Neither JSON nor an object is asked about here: the engine refuses both, by the rule
        // it holds every theme to.
        for text in ["\"purlis-light\"", "[[[ not json"] {
            put(home.path(), THEME, text);
            let reading = read_theme_text(home.path());
            assert_eq!(reading.trouble, None);
            assert_eq!(reading.text.as_deref(), Some(text));
        }
        put(home.path(), THEME, "\"purlis-light\"");
        let theirs = crate::theme::read_theirs(Some(home.path()));
        assert!(theirs.theme.is_none());
        assert!(
            theirs
                .trouble
                .is_some_and(|why| why.contains("a theme is a JSON object"))
        );
    }

    // ---------------------------------------------------------------- use the built-in

    /// **Use built-in** (NO-6): the operator's theme file is moved aside, never deleted and
    /// never over another file, so the next launch draws what is in force without it and the
    /// file is still theirs to mend.
    #[test]
    fn using_the_built_in_moves_the_theme_aside_and_never_over_a_file() {
        let home = home();
        put(home.path(), THEME, "[[[ not json");
        let dir = crate::machine::dir(home.path());

        let first = use_built_in_theme(home.path()).expect("moved aside");
        assert_eq!(first, dir.join("theme.aside.json").display().to_string());
        assert!(!read_theme_text(home.path()).found);
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "[[[ not json");

        put(home.path(), THEME, "{}");
        let second = use_built_in_theme(home.path()).expect("moved aside again");
        assert_eq!(second, dir.join("theme.aside-2.json").display().to_string());
        assert_eq!(std::fs::read_to_string(&first).unwrap(), "[[[ not json");
    }

    #[test]
    fn using_the_built_in_with_no_theme_file_or_a_link_moves_nothing() {
        let home = home();
        let none = use_built_in_theme(home.path()).expect_err("nothing to move");
        assert!(none.contains("no theme file"), "{none}");

        #[cfg(unix)]
        {
            let target = home.path().join("elsewhere.json");
            std::fs::write(&target, "{}").unwrap();
            std::fs::create_dir_all(crate::machine::dir(home.path())).unwrap();
            std::os::unix::fs::symlink(&target, theme_path(home.path())).unwrap();
            let link = use_built_in_theme(home.path()).expect_err("a link is not moved");
            assert!(link.contains("not a plain file"), "{link}");
            assert!(theme_path(home.path()).symlink_metadata().is_ok());
        }
    }

    /// **Use the default layout** (#1289): the layout file is moved aside as the theme is,
    /// never deleted and never over another file, and the next read has no layout in force.
    #[test]
    fn using_the_default_layout_moves_the_layout_aside_and_never_over_a_file() {
        let home = home();
        put(home.path(), LAYOUT, "{\"version\": 99}");
        assert!(
            read_layout(home.path()).trouble.is_some(),
            "a layout not in force"
        );
        let dir = crate::machine::dir(home.path());

        let first = use_default_layout(home.path()).expect("moved aside");
        assert_eq!(first, dir.join("layout.aside.json").display().to_string());
        let after = read_layout(home.path());
        assert!(!after.found, "{after:?}");
        assert_eq!(after.trouble, None);
        assert_eq!(
            std::fs::read_to_string(&first).unwrap(),
            "{\"version\": 99}"
        );

        put(home.path(), LAYOUT, "[[[ not json");
        let second = use_default_layout(home.path()).expect("moved aside again");
        assert_eq!(
            second,
            dir.join("layout.aside-2.json").display().to_string()
        );
        assert_eq!(
            std::fs::read_to_string(&first).unwrap(),
            "{\"version\": 99}"
        );
        // The theme is not the layout's to move.
        assert!(!dir.join("theme.aside.json").exists());
    }

    #[test]
    fn using_the_default_layout_with_no_layout_file_or_a_link_moves_nothing() {
        let home = home();
        let none = use_default_layout(home.path()).expect_err("nothing to move");
        assert!(none.contains("no layout file"), "{none}");

        #[cfg(unix)]
        {
            let target = home.path().join("elsewhere.json");
            std::fs::write(&target, A_LAYOUT).unwrap();
            std::fs::create_dir_all(crate::machine::dir(home.path())).unwrap();
            std::os::unix::fs::symlink(&target, layout_path(home.path())).unwrap();
            let link = use_default_layout(home.path()).expect_err("a link is not moved");
            assert!(link.contains("not a plain file"), "{link}");
            assert!(layout_path(home.path()).symlink_metadata().is_ok());
            assert_eq!(std::fs::read_to_string(&target).unwrap(), A_LAYOUT);
        }
    }

    #[test]
    fn a_layout_moved_aside_takes_its_dismissals_with_it() {
        // What the window's ask says: the dismissals live in the file, so they go with it.
        let home = home();
        write_layout(home.path(), A_LAYOUT).unwrap();
        set_dismissed(home.path(), "/p", &["pin-dormant:a".to_owned()]).unwrap();
        assert_eq!(
            dismissed_in(home.path()),
            serde_json::json!({ "/p": ["pin-dormant:a"] })
        );

        let aside = use_default_layout(home.path()).expect("moved aside");

        assert!(!read_layout(home.path()).found, "no layout in force");
        assert!(
            std::fs::read_to_string(aside)
                .unwrap()
                .contains("pin-dormant:a")
        );
    }

    // ---------------------------------------------------------------- write

    #[test]
    fn what_the_window_wrote_is_what_the_next_launch_reads() {
        let home = home();
        write_layout(home.path(), A_LAYOUT).expect("the layout is written");
        let reading = read_layout(home.path());
        assert_eq!(reading.trouble, None);
        assert_eq!(
            reading.document,
            Some(serde_json::from_str(A_LAYOUT).unwrap())
        );
    }

    #[test]
    fn the_layout_is_written_for_a_person_to_read_and_for_nobody_else_to() {
        let home = home();
        write_layout(home.path(), A_LAYOUT).unwrap();
        let path = layout_path(home.path());
        let text = std::fs::read_to_string(&path).unwrap();
        // Pretty, because this is the file an operator opens to move a region by hand.
        assert!(text.contains("\n  \"version\": 1"), "{text}");
        let mode = |at: &Path| std::fs::metadata(at).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&path), 0o600);
        assert_eq!(mode(&crate::machine::dir(home.path())), 0o700);
    }

    #[test]
    fn the_window_cannot_write_a_layout_the_next_launch_would_refuse() {
        let home = home();
        for sent in [
            "not json",
            "[]",
            r#"{"version":9}"#,
            r#"{"version":null}"#,
            r#"{"regions":{}}"#,
            r#"{"regions":null}"#,
        ] {
            let refused = write_layout(home.path(), sent).expect_err(sent);
            assert_eq!(refused.kind(), io::ErrorKind::InvalidInput, "{sent}");
        }
        assert!(!layout_path(home.path()).exists());
    }

    #[test]
    fn the_text_sizes_the_window_keeps_beside_the_regions_are_written_and_read_back() {
        // charter-app#283: the window and terminal text sizes are in this file too, and what
        // they mean is the window's (`textSize.ts`), so the envelope carries them untouched.
        let home = home();
        let with_text = r#"{"version":1,"regions":[],"text":{"window":16,"terminal":12}}"#;
        write_layout(home.path(), with_text).expect("written");
        let document = read_layout(home.path()).document.expect("in force");
        assert_eq!(document["text"]["window"], 16);
        assert_eq!(document["text"]["terminal"], 12);
    }

    // ---------------------------------------------------------------- per-key patches (#9988)

    #[test]
    fn two_windows_patching_different_keys_both_keep_theirs_in_either_order() {
        // Each window holds what it read at its launch: a whole document written back by one
        // would put back its stale copy of what the other changed since.
        let text = r#"{"version":2,"text":{"window":16,"terminal":12}}"#;
        let rail = r#"{"version":2,"rail":"auto"}"#;
        for (first, second) in [(text, rail), (rail, text)] {
            let home = home();
            write_layout(home.path(), A_LAYOUT).unwrap();
            write_layout(home.path(), first).expect(first);
            write_layout(home.path(), second).expect(second);
            let document = read_layout(home.path()).document.expect("in force");
            assert_eq!(document["text"]["window"], 16, "{first} then {second}");
            assert_eq!(document["rail"], "auto", "{first} then {second}");
            assert_eq!(
                document["regions"][0]["side"], "right",
                "the arrangement nobody sent is kept"
            );
        }
    }

    #[test]
    fn a_key_the_window_sends_as_null_is_taken_out_and_the_rest_are_kept() {
        // A preference back at its default is left out of the file: the window says so with
        // null, the one key it changed.
        let home = home();
        write_layout(
            home.path(),
            r#"{"version":2,"regions":[],"rail":"auto","notices":"expanded"}"#,
        )
        .unwrap();
        write_layout(home.path(), r#"{"version":2,"rail":null}"#).unwrap();
        let document = read_layout(home.path()).document.expect("in force");
        let object = document.as_object().expect("an object");
        assert!(!object.contains_key("rail"), "{document}");
        assert_eq!(document["notices"], "expanded");
    }

    #[test]
    fn a_patch_with_no_file_yet_is_a_layout_of_the_default_arrangement() {
        let home = home();
        write_layout(home.path(), r#"{"version":2,"rail":"auto"}"#).unwrap();
        let reading = read_layout(home.path());
        assert_eq!(reading.trouble, None, "{reading:?}");
        let document = reading.document.expect("in force");
        assert_eq!(document["version"], LAYOUT_VERSION);
        assert_eq!(document["regions"], serde_json::json!([]));
        assert_eq!(document["rail"], "auto");
    }

    #[test]
    fn a_patch_over_a_file_not_in_force_starts_from_nothing_of_it() {
        // The window drew the default and said why; the file it could not use is replaced, as
        // a whole document replaced it before, never patched into something half its.
        let home = home();
        put(
            home.path(),
            LAYOUT,
            r#"{"version":9,"regions":[],"rail":"auto"}"#,
        );
        write_layout(home.path(), r#"{"version":2,"notices":"expanded"}"#).unwrap();
        let document = read_layout(home.path()).document.expect("in force");
        assert_eq!(document["version"], 2);
        assert!(document.get("rail").is_none(), "{document}");
        assert_eq!(document["notices"], "expanded");
    }

    #[test]
    fn a_patch_over_a_file_not_in_force_keeps_its_dismissals_and_its_projects() {
        // The dismissals and the projects' entries are never the window's whole copy: a window
        // that drew the default arrangement still did not mean to forget what was dismissed or
        // how each project was left, and before #9988 a whole document kept both.
        for refused in [
            r#"{"version":9,"regions":[],"dismissed":{"/p":["c"]},"projects":{"/p":{"explorer":{"closed":["files"]}}}}"#,
            r#"{"version":2,"dismissed":{"/p":["c"]},"projects":{"/p":{"explorer":{"closed":["files"]}}}}"#,
        ] {
            let home = home();
            put(home.path(), LAYOUT, refused);
            write_layout(home.path(), r#"{"version":2,"rail":"auto"}"#).expect(refused);
            let document = read_layout(home.path()).document.expect("in force");
            assert_eq!(
                document["dismissed"],
                serde_json::json!({"/p": ["c"]}),
                "{refused}"
            );
            assert_eq!(
                document["projects"]["/p"]["explorer"]["closed"],
                serde_json::json!(["files"]),
                "{refused}"
            );
            assert_eq!(document["rail"], "auto", "{refused}");
            assert_eq!(document["regions"], serde_json::json!([]), "{refused}");
        }
    }

    #[test]
    fn a_patch_with_projects_over_a_file_not_in_force_keeps_the_projects_it_did_not_send() {
        let home = home();
        put(
            home.path(),
            LAYOUT,
            r#"{"version":9,"regions":[],"projects":{"/a":{"regions":[]}}}"#,
        );
        write_layout(
            home.path(),
            r#"{"version":2,"projects":{"/b":{"regions":[]}}}"#,
        )
        .unwrap();
        let document = read_layout(home.path()).document.expect("in force");
        assert!(document["projects"].get("/a").is_some(), "{document}");
        assert!(document["projects"].get("/b").is_some(), "{document}");
    }

    #[test]
    fn a_written_patch_is_told_under_the_files_lock_once_it_landed() {
        let home = home();
        let mut told = Vec::new();
        write_layout_then(
            home.path(),
            r#"{"version":2,"rail":"auto","dismissed":{}}"#,
            |patch| {
                // The write has landed, and the lock is still held: another writer waits.
                assert_eq!(read_layout(home.path()).document.unwrap()["rail"], "auto");
                #[cfg(unix)]
                {
                    let lock = crate::machine::locks_dir(home.path())
                        .unwrap()
                        .join(LAYOUT_LOCK);
                    let other = std::fs::File::open(lock).expect("the lock's file");
                    assert!(
                        rustix::fs::flock(
                            &other,
                            rustix::fs::FlockOperation::NonBlockingLockExclusive
                        )
                        .is_err(),
                        "the layout's lock is held while it is told"
                    );
                }
                told.push(patch.clone());
            },
        )
        .unwrap();
        // What is told is what was applied: the dismissals a window sent are never its own.
        assert_eq!(told, [serde_json::json!({"version": 2, "rail": "auto"})]);
    }

    #[test]
    fn a_refused_patch_is_never_told() {
        let home = home();
        let mut told = 0;
        let _ = write_layout_then(home.path(), r#"{"version":9}"#, |_| told += 1);
        assert_eq!(told, 0);
    }

    // ---------------------------------------------------------------- dismissed (NO-2)

    fn dismissed_in(home: &Path) -> serde_json::Value {
        read_layout(home).document.expect("in force")["dismissed"].clone()
    }

    #[test]
    fn two_windows_dismissing_in_different_projects_both_keep_theirs() {
        // Each window holds only what it read at its launch; writing that whole map back would
        // take the other window's dismissal away. Each writes its own project's, under the lock.
        let home = home();
        write_layout(home.path(), A_LAYOUT).unwrap();
        set_dismissed(home.path(), "/one", &["pin-dormant:a".to_owned()]).unwrap();
        set_dismissed(home.path(), "/two", &["pin-dormant:b".to_owned()]).unwrap();

        assert_eq!(
            dismissed_in(home.path()),
            serde_json::json!({ "/one": ["pin-dormant:a"], "/two": ["pin-dormant:b"] })
        );
    }

    #[test]
    fn a_layout_written_by_a_window_leaves_the_dismissals_on_disk_alone() {
        // A window's layout carries the dismissals it read at launch, or none: either is stale.
        let home = home();
        set_dismissed(home.path(), "/one", &["pin-dormant:a".to_owned()]).unwrap();
        write_layout(
            home.path(),
            r#"{"version":1,"regions":[],"dismissed":{"/one":[],"/old":["pin-dormant:x"]}}"#,
        )
        .unwrap();
        write_layout(home.path(), A_LAYOUT).unwrap();

        assert_eq!(
            dismissed_in(home.path()),
            serde_json::json!({ "/one": ["pin-dormant:a"] })
        );
        assert_eq!(
            read_layout(home.path()).document.unwrap()["regions"][0]["side"],
            "right"
        );
    }

    #[test]
    fn a_project_with_nothing_dismissed_is_taken_out() {
        let home = home();
        set_dismissed(home.path(), "/one", &["pin-dormant:a".to_owned()]).unwrap();
        set_dismissed(home.path(), "/one", &[]).unwrap();
        assert!(
            dismissed_in(home.path()).is_null(),
            "no field once nothing is dismissed"
        );
    }

    #[test]
    fn dismissals_never_grow_the_file_past_what_a_launch_reads() {
        // F4: a file over MAX_BYTES is refused whole at the next launch, layout and all. So
        // the projects opened longest ago lose theirs first, and the one being written last.
        let home = home();
        crate::machine::update(home.path(), |store| {
            for (at, project) in (0u64..).zip(["/p0", "/p1", "/p2", "/p3", "/p4", "/p5"]) {
                store.remember(Path::new(project), 100 + at);
            }
        })
        .unwrap();
        let causes = |n: &str| -> Vec<String> {
            (0..200)
                .map(|i| format!("pin-dormant:{n}-{i:0>40}"))
                .collect()
        };
        for project in ["/p5", "/p0", "/p1", "/p2", "/p3", "/p4"] {
            set_dismissed(home.path(), project, &causes(project)).unwrap();
        }

        let size = std::fs::metadata(layout_path(home.path())).unwrap().len();
        assert!(size <= DISMISSED_MOST_BYTES + 1024, "{size} bytes");
        let kept = dismissed_in(home.path());
        let kept = kept.as_object().unwrap();
        assert!(kept.contains_key("/p4"), "the one just written is kept");
        assert!(kept.contains_key("/p5"), "the one opened last is kept");
        assert!(!kept.contains_key("/p0"), "the one opened first goes first");

        // And one project alone past the bound keeps what fits of its own.
        let many: Vec<String> = (0..2000).map(|i| format!("pin-dormant:{i:0>60}")).collect();
        set_dismissed(home.path(), "/p5", &many).unwrap();
        assert!(std::fs::metadata(layout_path(home.path())).unwrap().len() <= MAX_BYTES);
        assert!(read_layout(home.path()).trouble.is_none());
    }

    #[test]
    fn what_was_seen_once_on_this_machine_outlasts_every_project_s_dismissals() {
        // A Notice shown once per machine (#1501) is kept under no project, and no project's
        // dismissals push it out of the file: dropping it would show it a second time.
        let home = home();
        // Every project was opened on this machine; what was seen once was never "opened".
        crate::machine::update(home.path(), |store| {
            for (at, project) in (0u64..).zip(["/p0", "/p1", "/p2", "/p3"]) {
                store.remember(Path::new(project), 100 + at);
            }
        })
        .unwrap();
        set_dismissed(home.path(), ON_THIS_MACHINE, &["chip-explained".to_owned()]).unwrap();
        let many = |n: &str| -> Vec<String> {
            (0..400)
                .map(|i| format!("pin-dormant:{n}-{i:0>40}"))
                .collect()
        };
        for project in ["/p0", "/p1", "/p2", "/p3"] {
            set_dismissed(home.path(), project, &many(project)).unwrap();
        }

        let kept = dismissed_in(home.path());
        assert_eq!(
            kept[ON_THIS_MACHINE],
            serde_json::json!(["chip-explained"]),
            "{kept}"
        );
        assert!(
            Path::new(ON_THIS_MACHINE).is_relative(),
            "never a project's path"
        );
    }

    #[test]
    fn only_a_notice_shown_once_per_machine_is_kept_on_this_machine_and_never_past_the_bound() {
        // Whoever writes under the key, and whatever was hand-edited there, the key holds the
        // few causes purlis shows once per machine, so the file stays one a launch reads.
        let home = home();
        let many: Vec<String> = (0..1200).map(|i| format!("chip-{i:0>50}")).collect();
        let mut given = many.clone();
        given.push("chip-explained".to_owned());
        given.push("chip-explained".to_owned());
        set_dismissed(home.path(), ON_THIS_MACHINE, &given).unwrap();
        assert!(std::fs::metadata(layout_path(home.path())).unwrap().len() < MAX_BYTES);
        assert_eq!(
            dismissed_in(home.path())[ON_THIS_MACHINE],
            serde_json::json!(["chip-explained"])
        );

        // A hand-edited list under the key is cut at the next write of any project.
        let mut document = read_layout(home.path()).document.unwrap();
        document["dismissed"][ON_THIS_MACHINE] = serde_json::json!(many[..400]);
        put(home.path(), LAYOUT, &document.to_string());
        set_dismissed(home.path(), "/one", &["pin-dormant:a".to_owned()]).unwrap();
        assert!(dismissed_in(home.path()).get(ON_THIS_MACHINE).is_none());

        assert!(see_on_this_machine(home.path(), "pin-dormant:a").is_err());
    }

    #[test]
    fn what_one_window_saw_on_this_machine_another_reads_at_once_and_keeps() {
        // Two windows: each adds what it saw under the lock, and each asks the file before
        // showing a Notice shown once per machine (#1501).
        let home = home();
        assert!(!seen_on_this_machine(home.path(), "chip-explained"));
        see_on_this_machine(home.path(), "chip-explained").unwrap();
        assert!(seen_on_this_machine(home.path(), "chip-explained"));
        // A second see, and another project's dismissal, change nothing of it.
        see_on_this_machine(home.path(), "chip-explained").unwrap();
        set_dismissed(home.path(), "/one", &["pin-dormant:a".to_owned()]).unwrap();
        assert_eq!(
            dismissed_in(home.path())[ON_THIS_MACHINE],
            serde_json::json!(["chip-explained"])
        );
    }

    #[test]
    fn dismissals_are_never_written_into_a_layout_charter_cannot_use() {
        let home = home();
        put(home.path(), LAYOUT, "{ half a layout");
        set_dismissed(home.path(), "/one", &["pin-dormant:a".to_owned()]).expect_err("refused");
        assert_eq!(
            std::fs::read_to_string(layout_path(home.path())).unwrap(),
            "{ half a layout"
        );
    }

    #[test]
    fn a_layout_that_did_not_parse_is_replaced_by_the_next_change() {
        // The window drew the default and said so; the operator then moved something, and
        // that is theirs to keep.
        let home = home();
        put(home.path(), LAYOUT, "{ half a layout");
        write_layout(home.path(), A_LAYOUT).expect("replaced");
        assert_eq!(read_layout(home.path()).trouble, None);
    }

    #[test]
    fn a_layout_charter_could_not_read_is_never_written_over() {
        let home = home();
        let elsewhere = home.path().join("elsewhere.json");
        std::fs::write(&elsewhere, "theirs").unwrap();
        std::fs::create_dir_all(crate::machine::dir(home.path())).unwrap();
        std::os::unix::fs::symlink(&elsewhere, layout_path(home.path())).unwrap();
        let refused = write_layout(home.path(), A_LAYOUT).expect_err("a link is not written");
        assert!(
            refused.to_string().contains("will not overwrite"),
            "{refused}"
        );
        assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), "theirs");
    }

    // ---------------------------------------------------------------- migrate

    #[test]
    fn the_arrangement_web_storage_held_moves_into_the_file_once() {
        let home = home();
        assert!(adopt_layout(home.path(), A_LAYOUT).expect("adopted"));
        assert_eq!(
            read_layout(home.path()).document,
            Some(serde_json::from_str(A_LAYOUT).unwrap())
        );
        // A second launch that still found the old key has nothing to move.
        let later = r#"{"version":1,"regions":[]}"#;
        assert!(!adopt_layout(home.path(), later).expect("nothing to do"));
        assert_eq!(
            read_layout(home.path()).document,
            Some(serde_json::from_str(A_LAYOUT).unwrap())
        );
    }

    #[test]
    fn the_move_never_replaces_a_file_the_operator_wrote_first_even_a_broken_one() {
        let home = home();
        put(home.path(), LAYOUT, "{ written by hand, not finished");
        assert!(!adopt_layout(home.path(), A_LAYOUT).expect("nothing to do"));
        assert_eq!(
            std::fs::read_to_string(layout_path(home.path())).unwrap(),
            "{ written by hand, not finished"
        );
    }

    // ---------------------------------------------------------------- a project moved (#1698)

    fn moved_from_old(key: &str) -> Option<String> {
        (key == "/old/project").then(|| "/new/project".to_owned())
    }

    #[test]
    fn a_moved_projects_entries_are_found_under_its_new_key_and_no_other_moves() {
        let home = home();
        put(
            home.path(),
            LAYOUT,
            r#"{"version": 2, "regions": [{"id": "explorer"}],
                "projects": {"/old/project": {"chats": "mine"}, "/other": {"chats": "theirs"}},
                "dismissed": {"/old/project": ["a"], "/other": ["b"], "on this machine": ["chip-explained"]}}"#,
        );

        assert_eq!(rekey_projects(home.path(), moved_from_old).unwrap(), 2);

        let document = read_layout(home.path()).document.expect("in force");
        assert_eq!(
            document[PROJECTS],
            serde_json::json!({"/new/project": {"chats": "mine"}, "/other": {"chats": "theirs"}})
        );
        assert_eq!(
            document[DISMISSED],
            serde_json::json!({"/new/project": ["a"], "/other": ["b"], "on this machine": ["chip-explained"]})
        );
        assert_eq!(document["regions"], serde_json::json!([{"id": "explorer"}]));
    }

    #[test]
    fn an_entry_already_under_the_new_key_is_never_overwritten_or_merged() {
        let home = home();
        let text = r#"{"version": 2, "regions": [],
            "projects": {"/old/project": {"chats": "old"}, "/new/project": {"chats": "new"}},
            "dismissed": {"/old/project": ["a"], "/new/project": ["b"]}}"#;
        put(home.path(), LAYOUT, text);

        assert_eq!(rekey_projects(home.path(), moved_from_old).unwrap(), 0);

        assert_eq!(
            std::fs::read_to_string(layout_path(home.path())).unwrap(),
            text,
            "nothing moved, so nothing was written"
        );
    }

    #[test]
    fn the_key_of_what_was_seen_once_on_this_machine_is_never_moved() {
        let home = home();
        let text = r#"{"version": 2, "regions": [], "dismissed": {"on this machine": ["chip-explained"]}}"#;
        put(home.path(), LAYOUT, text);

        let moved = rekey_projects(home.path(), |_| Some("/anywhere".to_owned())).unwrap();

        assert_eq!(moved, 0);
        assert_eq!(
            std::fs::read_to_string(layout_path(home.path())).unwrap(),
            text
        );
    }

    #[test]
    fn no_layout_is_nothing_to_move_and_none_is_made() {
        let home = home();
        assert_eq!(rekey_projects(home.path(), moved_from_old).unwrap(), 0);
        assert!(!layout_path(home.path()).exists());
    }

    #[test]
    fn a_layout_purlis_cannot_read_or_use_is_refused_and_left_as_it_is() {
        for text in ["{ not json", r#"{"version": 9, "regions": []}"#] {
            let home = home();
            put(home.path(), LAYOUT, text);
            assert!(
                rekey_projects(home.path(), moved_from_old).is_err(),
                "{text}"
            );
            assert_eq!(
                std::fs::read_to_string(layout_path(home.path())).unwrap(),
                text
            );
        }
        // A link is never read or written through.
        let home = home();
        let outside = home.path().join("outside.json");
        let text = r#"{"version": 2, "regions": [], "projects": {"/old/project": {}}}"#;
        std::fs::write(&outside, text).unwrap();
        std::fs::create_dir_all(crate::machine::dir(home.path())).unwrap();
        std::os::unix::fs::symlink(&outside, layout_path(home.path())).unwrap();
        assert!(rekey_projects(home.path(), moved_from_old).is_err());
        assert_eq!(std::fs::read_to_string(&outside).unwrap(), text);
    }
}
