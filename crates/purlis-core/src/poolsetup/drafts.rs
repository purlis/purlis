// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A pool being set up is a draft, with a file of its own** (`<config>/pool-drafts/<id>.json`).
//!
//! - **One file per draft.** One that is damaged, or a newer purlis wrote, costs that draft alone:
//!   it is named ([`NotRead`]) and never read as empty nor written over. What a build does not
//!   know in a file it can read outlives its writes, for as long as what it was said of is there.
//! - **A lock of their own, held only to write.** An add holds the pools' lock
//!   ([`crate::runners::lock`]) for as long as it takes, and no draft waits on that. Where both
//!   are taken, the pools' lock is taken first.
//! - **Every change names what the window showed**: the draft as it was drawn. An answer the
//!   change touches that has moved since is refused; one it doesn't touch is no reason to.
//! - **Work is written into the draft before it starts and cleared as it ends** ([`under_way`]), so
//!   work found with nothing running means purlis closed in the middle.
//! - **Discarding is removing the file**, so nothing a draft owns can outlive it: the machine and
//!   its trust, the wait for an admin, the operator's image.
//! - **A draft goes once its pool is made** ([`made`]): the pool's own row takes over.
//! - **No credential is kept**: a machine's address that carries one is refused, and a refusal's
//!   words are kept without it.
//!
//! What a pool has proved or had skipped is no draft's, and stays in `pool-setup.json`.

use std::path::{Path, PathBuf};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};

use purlis_same_user::PrivateDirectory;

pub(super) mod copies;
pub(super) mod moving;
mod running;

use super::declined::Declined;
use super::{Chosen, Kind, MadeKey, admin, setup_on};
use crate::runners::{self, Refused};

/// The folder of drafts, in this machine's folder.
pub(crate) const FOLDER: &str = "pool-drafts";
const LOCK: &str = "pool-drafts.lock";
const VERSION: u64 = 1;

/// **A draft's id**, which is its file's name: one plain name, never a path.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct DraftId(String);

impl DraftId {
    /// `text` as an id: lower-case letters, digits and `-`, at most 64.
    #[must_use]
    pub fn parse(text: &str) -> Option<DraftId> {
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
        (!text.is_empty() && text.len() <= 64 && text.chars().all(plain))
            .then(|| DraftId(text.to_owned()))
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }

    fn new() -> DraftId {
        DraftId(new_ulid())
    }

    fn file(&self) -> String {
        format!("{}.json", self.0)
    }
}

impl std::fmt::Display for DraftId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// **A pool being set up**: the answers a person gave, and nothing that can be read again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    id: DraftId,
    started: u64,
    work: Vec<Work>,
    /// The name typed.
    pub name: Option<String>,
    /// That no pool had `name` when it was typed: one that has it now was made since, by hand.
    pub name_free: bool,
    /// Where its chats will run.
    pub place: Option<Kind>,
    pub cluster: Cluster,
    /// The machine Connect read, and the pin the person trusted there.
    pub machine: Option<Chosen>,
    /// That the person sent the words to their cluster's admin, and waits.
    pub admin: Option<admin::Asked>,
    /// The signing key made for it, by its public half.
    pub made: Option<MadeKey>,
    /// The add that was refused, and why.
    pub refused: Option<Declined>,
}

/// **A cluster's answers**, each as `pool-setup.json` held it.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Cluster {
    pub context: Option<String>,
    pub kubeconfig: Option<PathBuf>,
    pub plugin_dir: Option<PathBuf>,
    /// The cluster operator's image, by its digest.
    pub image: Option<String>,
}

/// **Work under way on a draft**: what, which part of it, since when, and which start of it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Work {
    pub kind: WorkKind,
    /// The part of the install ([`super::install::PartId`]), where the work is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
    pub id: String,
    pub since: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum WorkKind {
    /// Putting a part of purlis's operator in the cluster.
    Install,
    /// Making the Pool in the cluster.
    MakePool,
    /// Adding the pool here, with its runner.
    AddPool,
    /// Checking the machine the person trusts.
    Trust,
}

impl Draft {
    /// One with no answer yet, on no file.
    pub(super) fn new() -> Draft {
        Draft::empty(DraftId::new(), now())
    }

    fn empty(id: DraftId, started: u64) -> Draft {
        Draft {
            id,
            started,
            work: Vec::new(),
            name: None,
            name_free: false,
            place: None,
            cluster: Cluster::default(),
            machine: None,
            admin: None,
            made: None,
            refused: None,
        }
    }

    /// Whether its answers are those of `other`, whichever draft each is.
    pub(super) fn has_the_answers_of(&self, other: &Draft) -> bool {
        let (one, other) = (to_json(self), to_json(other));
        KEYS.iter().all(|key| one.get(*key) == other.get(*key))
    }

    fn is_blank(&self) -> bool {
        self.has_the_answers_of(&Draft::empty(self.id.clone(), 0))
    }

    #[must_use]
    pub fn id(&self) -> &DraftId {
        &self.id
    }

    /// When it was started, in seconds since the epoch.
    #[must_use]
    pub fn started(&self) -> u64 {
        self.started
    }

    /// The work under way on it, which only [`under_way`] writes.
    #[must_use]
    pub fn work(&self) -> &[Work] {
        &self.work
    }
}

/// **A file that could not be read**, by its path, and why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotRead {
    pub path: PathBuf,
    pub why: String,
}

/// **Every draft on this machine**, the oldest first, and each file that could not be read.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Drafts {
    pub drafts: Vec<Draft>,
    pub not_read: Vec<NotRead>,
}

/// **Every draft on this machine**, the one setup an older purlis kept moved into one first
/// (`moving`). It never waits on the pools' lock.
#[must_use]
pub fn all(config: &Path) -> Drafts {
    let waited = moving::is_waiting(config);
    let moved = moving::moved(config);
    if waited && moved.is_ok() {
        // What the old file named and no draft took, such as a machine alone.
        copies::sweep(config);
    }
    after_moving(config, moved)
}

/// [`all`], for a caller that holds the pools' lock.
pub(super) fn all_under_the_pools_lock(config: &Path) -> Drafts {
    let moved = moving::moved_locked(config);
    after_moving(config, moved)
}

fn after_moving(config: &Path, moved: Result<(), Refused>) -> Drafts {
    let mut found = listed(config);
    if let Err(why) = moved {
        found.not_read.push(NotRead {
            path: moving::old_file(config),
            why: why.to_string(),
        });
    }
    found.not_read.sort_by(|a, b| a.path.cmp(&b.path));
    found
}

/// **The draft Pool setup is on**, while the window shows one: the one started last. A file that
/// can't be read stops no other draft and no new one; it is named by whoever shows drafts
/// ([`Drafts::not_read`]).
#[must_use]
pub fn current(config: &Path) -> Option<Draft> {
    all(config).drafts.pop()
}

/// The draft `id` as it is on file now. Refused where it is gone or can't be read.
pub(super) fn read(config: &Path, id: &DraftId) -> Result<Draft, Refused> {
    load(config, id).map(|on_file| on_file.draft)
}

/// **The pool `pool` is made**, from the draft `shown`, or from none. The draft goes, whatever
/// was answered in it since, and Pool setup goes on with the pool where that draft is still the one
/// it is on: a setup started since is left as it is.
pub(super) fn made(config: &Path, shown: Option<&DraftId>, pool: &str) -> Result<(), Refused> {
    {
        let _locked = lock(config);
        let last = listed(config).drafts.pop();
        if last.as_ref().map(Draft::id) == shown {
            setup_on::write(config, Some(pool))?;
        }
        if let Some(shown) = shown {
            match std::fs::remove_file(folder(config).join(shown.file())) {
                Err(why) if why.kind() != std::io::ErrorKind::NotFound => {
                    return Err(Refused::Other(format!(
                        "the draft of a pool that is made could not be cleared: {why}"
                    )));
                }
                _ => {}
            }
        }
    }
    copies::sweep(config);
    Ok(())
}

/// **Does `work`, which contacts a machine or adds a pool for no draft**, such as `purlis pool
/// add`: for as long as it runs, no copy of a TLS file is swept.
pub(super) fn contacting<T>(config: &Path, work: impl FnOnce() -> T) -> Result<T, Refused> {
    let running = {
        let _locked = lock(config);
        running::begin(config, &new_ulid())?
    };
    let done = work();
    drop(running);
    copies::sweep(config);
    Ok(done)
}

/// [`all`], as the folder holds them.
fn listed(config: &Path) -> Drafts {
    let mut found = Drafts::default();
    let folder = folder(config);
    let entries = match std::fs::read_dir(&folder) {
        Ok(entries) => entries,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return found,
        Err(why) => {
            found.not_read.push(NotRead {
                path: folder,
                why: format!("your pool drafts could not be read: {why}"),
            });
            return found;
        }
    };
    for entry in entries {
        let path = match entry {
            Ok(entry) => entry.path(),
            Err(why) => {
                found.not_read.push(NotRead {
                    path: folder.clone(),
                    why: format!("your pool drafts could not all be read: {why}"),
                });
                continue;
            }
        };
        // A write under way, or one cut off, is `.<name>.part` until it is whole.
        if path.extension().is_none_or(|kind| kind != "json") {
            continue;
        }
        let id = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .and_then(DraftId::parse);
        let read = match id {
            Some(id) => read_file(&path, id),
            None => Err(FileRefused::Said(not_the_form(&path))),
        };
        match read {
            Ok(on_file) => found.drafts.push(on_file.draft),
            // Discarded since the folder was listed.
            Err(FileRefused::Gone) => {}
            Err(FileRefused::Said(why)) => found.not_read.push(NotRead { path, why }),
        }
    }
    found
        .drafts
        .sort_by(|a, b| (a.started, &a.id).cmp(&(b.started, &b.id)));
    found
}

/// **Starts a draft**, with the answers `with` gives it.
pub fn start(
    config: &Path,
    with: impl FnOnce(&mut Draft) -> Result<(), Refused>,
) -> Result<Draft, Refused> {
    let mut draft = Draft::new();
    with(&mut draft)?;
    hold_no_credential(&mut draft)?;
    let _locked = lock(config);
    draft.started = after_every_other(config, draft.started);
    write(config, &draft.id, &to_json(&draft))?;
    Ok(draft)
}

/// `started`, or later where a draft here says it started then or after, as it does once the
/// clock was set back: the one started last is the one Pool setup is on.
fn after_every_other(config: &Path, started: u64) -> u64 {
    let last = listed(config).drafts.iter().map(Draft::started).max();
    started.max(last.map_or(0, |last| last.saturating_add(1)))
}

/// **Changes the draft `shown` is of**, and answers it as it is now. `edit` is given the draft as
/// it is on file. Refused, with nothing written, where an answer it changes is not the one shown.
pub fn change(
    config: &Path,
    shown: &Draft,
    edit: impl FnOnce(&mut Draft) -> Result<(), Refused>,
) -> Result<Draft, Refused> {
    let _locked = lock(config);
    let on_file = load(config, &shown.id)?;
    let mut draft = on_file.draft.clone();
    edit(&mut draft)?;
    hold_no_credential(&mut draft)?;
    let (before, after, seen) = (to_json(&on_file.draft), to_json(&draft), to_json(shown));
    for key in KEYS {
        if before.get(key) != after.get(key) && before.get(key) != seen.get(key) {
            return Err(moved_since_shown());
        }
    }
    if before != after {
        write(config, &shown.id, &merged(&on_file.raw, &before, &after))?;
    }
    Ok(draft)
}

/// **Keeps `draft`, edited from `shown`**: each answer that differs between the two, and no other,
/// so what changed on file since in another answer stands. Refused, with nothing written, where one
/// that differs has changed on file too. With no `shown`, none was there: one that is there by now
/// is refused.
pub(super) fn save(config: &Path, shown: Option<&Draft>, mut draft: Draft) -> Result<(), Refused> {
    hold_no_credential(&mut draft)?;
    let _locked = lock(config);
    let Some(shown) = shown else {
        if draft.is_blank() {
            return Ok(());
        }
        if !listed(config).drafts.is_empty() {
            return Err(moved_since_shown());
        }
        return write(config, &draft.id, &to_json(&draft));
    };
    let on_file = load(config, &shown.id)?;
    let (before, after, seen) = (to_json(&on_file.draft), to_json(&draft), to_json(shown));
    let mut wanted = before.clone();
    for key in KEYS {
        let (was, is) = (before.get(key), after.get(key));
        if seen.get(key) == is || was == is {
            continue;
        }
        if was != seen.get(key) {
            return Err(moved_since_shown());
        }
        wanted.remove(key);
        put(&mut wanted, key, is.cloned());
    }
    if wanted == before {
        return Ok(());
    }
    write(config, &shown.id, &merged(&on_file.raw, &before, &wanted))
}

/// **Starts `next` in the place of the draft `shown`**, which is then discarded: `next` is written
/// first, so what it carries over is never no draft's, and both under one lock, so no change to
/// `shown` is lost between them. A blank one is written too: Pool setup is on it, and on no older one.
pub(super) fn replace(config: &Path, shown: &Draft, mut next: Draft) -> Result<(), Refused> {
    hold_no_credential(&mut next)?;
    {
        let _locked = lock(config);
        if load(config, &shown.id)?.draft != *shown {
            return Err(moved_since_shown());
        }
        next.started = after_every_other(config, next.started);
        write(config, &next.id, &to_json(&next))?;
        remove(config, shown).inspect_err(|_| {
            let _ = std::fs::remove_file(folder(config).join(next.id.file()));
        })?;
    }
    copies::sweep(config);
    Ok(())
}

/// **Discards the draft `shown`**, and with it everything it owns. Refused where any answer is
/// not the one shown; one already gone is discarded.
///
/// purlis's copies of its machine's TLS files go with it, unless a pool or another draft runs on
/// them, or a machine is being contacted or a pool added: then they go once that has ended. Copies
/// kept less than a day ago go once they are a day old ([`copies::sweep`]).
pub fn discard(config: &Path, shown: &Draft) -> Result<(), Refused> {
    {
        let _locked = lock(config);
        remove(config, shown)?;
    }
    copies::sweep(config);
    Ok(())
}

/// [`discard`], under the drafts' lock.
fn remove(config: &Path, shown: &Draft) -> Result<(), Refused> {
    let path = folder(config).join(shown.id.file());
    match read_file(&path, shown.id.clone()) {
        Ok(on_file) if on_file.draft == *shown => {}
        Ok(_) => return Err(moved_since_shown()),
        Err(FileRefused::Gone) => return Ok(()),
        Err(FileRefused::Said(why)) => return Err(Refused::Other(why)),
    }
    std::fs::remove_file(&path)
        .map_err(|why| Refused::Other(format!("the pool draft could not be discarded: {why}")))
}

/// **Does `work` with the draft `shown` saying it is under way**: written before it starts, with a
/// start id of its own, and cleared as it ends, a panic included. `work` is given the draft as it
/// is then, for what it writes later.
///
/// Refused, and not started, where the place, the cluster or the machine it would be done on is
/// not the one shown, or where the same part of the same work runs already. The same work left by a
/// purlis that closed in the middle is taken over; other work beside it stays.
pub fn under_way<T>(
    config: &Path,
    shown: &Draft,
    kind: WorkKind,
    part: Option<&str>,
    work: impl FnOnce(&Draft) -> T,
) -> Result<T, Refused> {
    let (draft, under_way) = {
        let _locked = lock(config);
        let mut on_file = load(config, &shown.id)?;
        let (before, seen) = (to_json(&on_file.draft), to_json(shown));
        if ["place", "cluster", "machine"]
            .into_iter()
            .any(|key| before.get(key) != seen.get(key))
        {
            return Err(moved_since_shown());
        }
        let same = |one: &Work| one.kind == kind && one.part.as_deref() == part;
        let earlier: Vec<Work> = on_file
            .draft
            .work
            .iter()
            .filter(|one| same(one))
            .cloned()
            .collect();
        if earlier.iter().any(|one| running::runs(config, &one.id)) {
            return Err(Refused::Other(
                "that is under way already, so it was not started again".to_owned(),
            ));
        }
        let started = Work {
            kind,
            part: part.map(str::to_owned),
            id: new_ulid(),
            since: now(),
        };
        let running = running::begin(config, &started.id)?;
        without_starts(&mut on_file.raw, |id| {
            earlier.iter().any(|one| one.id == id)
        });
        let all = on_file.raw.entry("work").or_insert_with(|| json!([]));
        if let Some(all) = all.as_array_mut() {
            all.push(json!(started));
        }
        write(config, &shown.id, &on_file.raw)?;
        on_file.draft.work.retain(|one| !same(one));
        on_file.draft.work.push(started.clone());
        let under_way = UnderWay {
            config,
            id: shown.id.clone(),
            start: started.id,
            _running: running,
        };
        (on_file.draft, under_way)
    };
    let done = work(&draft);
    drop(under_way);
    copies::sweep(config);
    Ok(done)
}

/// Work that started, until it is dropped.
struct UnderWay<'a> {
    config: &'a Path,
    id: DraftId,
    start: String,
    _running: running::Running,
}

impl Drop for UnderWay<'_> {
    fn drop(&mut self) {
        if let Err(why) = ended(self.config, &self.id, &self.start) {
            tracing::warn!("purlis: a pool draft still says work is under way: {why}");
        }
    }
}

/// Clears the work started as `start`, and no other start's. The draft may be discarded by then.
fn ended(config: &Path, id: &DraftId, start: &str) -> Result<(), Refused> {
    let _locked = lock(config);
    let mut on_file = match read_file(&folder(config).join(id.file()), id.clone()) {
        Ok(on_file) => on_file,
        Err(FileRefused::Gone) => return Ok(()),
        Err(FileRefused::Said(why)) => return Err(Refused::Other(why)),
    };
    if !on_file.draft.work.iter().any(|one| one.id == start) {
        return Ok(());
    }
    without_starts(&mut on_file.raw, |id| id == start);
    write(config, id, &on_file.raw)
}

/// Takes the starts `gone` names out of the file's own list, and leaves every other as it is written.
fn without_starts(raw: &mut Map<String, Value>, gone: impl Fn(&str) -> bool) {
    let Some(all) = raw.get_mut("work").and_then(Value::as_array_mut) else {
        return;
    };
    all.retain(|one| !one.get("id").and_then(Value::as_str).is_some_and(&gone));
    if all.is_empty() {
        raw.remove("work");
    }
}

/* ---------- the file ---------- */

/// The keys an answer is under, each compared on its own.
const KEYS: [&str; 9] = [
    "name", "nameFree", "place", "cluster", "machine", "admin", "made", "refused", "work",
];

/// **What the unknown keys of an object were said of**: where one of these changes, it is another
/// cluster or machine, and what a newer purlis wrote of the last one goes with it. A changed object
/// not listed is another altogether.
const SAID_OF: [(&str, &[&str]); 3] = [
    ("cluster", &["context", "kubeconfig"]),
    ("machine", &["route"]),
    ("admin", &["context", "since"]),
];

struct OnFile {
    draft: Draft,
    raw: Map<String, Value>,
}

enum FileRefused {
    Gone,
    Said(String),
}

fn folder(config: &Path) -> PathBuf {
    crate::machine::dir(config).join(FOLDER)
}

/// The drafts' own lock. Nothing is done under it but reading and writing their files, and the
/// pools' lock is never taken inside it.
pub(super) fn lock(config: &Path) -> crate::machine::Lock {
    crate::machine::Lock::named(config, LOCK)
}

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

fn new_ulid() -> String {
    ulid::Ulid::generate().to_string().to_ascii_lowercase()
}

pub(super) fn moved_since_shown() -> Refused {
    Refused::Other(
        "this pool draft changed since it was shown, so nothing was changed. Look at it again, \
         then try again."
            .to_owned(),
    )
}

fn not_the_form(path: &Path) -> String {
    format!(
        "a pool draft isn't in the form purlis wrote ({}). Remove the file to give the draft up.",
        path.display()
    )
}

fn load(config: &Path, id: &DraftId) -> Result<OnFile, Refused> {
    read_file(&folder(config).join(id.file()), id.clone()).map_err(|why| {
        Refused::Other(match why {
            FileRefused::Gone => "this pool draft is no longer on this machine".to_owned(),
            FileRefused::Said(why) => why,
        })
    })
}

fn read_file(path: &Path, id: DraftId) -> Result<OnFile, FileRefused> {
    let text = match purlis_same_user::read_private_file(path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Err(FileRefused::Gone),
        Err(why) => {
            return Err(FileRefused::Said(format!(
                "a pool draft could not be read safely ({}): {why}",
                path.display()
            )));
        }
    };
    let damaged = || FileRefused::Said(not_the_form(path));
    let Ok(Value::Object(raw)) = serde_json::from_str(&text) else {
        return Err(damaged());
    };
    match raw.get("version").and_then(Value::as_u64) {
        Some(VERSION) => {}
        Some(version) if version > VERSION => {
            return Err(FileRefused::Said(format!(
                "a pool draft was written by a newer purlis ({}). Update purlis to go on with it.",
                path.display()
            )));
        }
        _ => return Err(damaged()),
    }
    let draft = from_json(id, &raw).ok_or_else(damaged)?;
    Ok(OnFile { draft, raw })
}

fn write(config: &Path, id: &DraftId, draft: &Map<String, Value>) -> Result<(), Refused> {
    let said = |why: String| Refused::Other(format!("the pool draft could not be written: {why}"));
    let text = serde_json::to_string_pretty(draft).map_err(|why| said(why.to_string()))?;
    PrivateDirectory::open(&crate::machine::dir(config))
        .and_then(|_| PrivateDirectory::open(&folder(config)))
        .and_then(|folder| folder.replace_file(&id.file(), format!("{text}\n").as_bytes()))
        .map_err(|why| said(why.to_string()))
}

/// `raw` with what changed from `before` to `after`, and all else in it as it was.
fn merged(
    raw: &Map<String, Value>,
    before: &Map<String, Value>,
    after: &Map<String, Value>,
) -> Map<String, Value> {
    let mut merged = raw.clone();
    for key in before.keys().chain(after.keys()) {
        let (was, is) = (before.get(key), after.get(key));
        if was == is {
            continue;
        }
        let Some(is) = is else {
            merged.remove(key);
            continue;
        };
        let same_thing = SAID_OF.iter().any(|(object, names)| {
            object == key
                && was.is_some_and(|was| names.iter().all(|name| was.get(name) == is.get(name)))
        });
        let value = match (merged.get(key), was, is) {
            (Some(Value::Object(raw)), Some(Value::Object(was)), Value::Object(is))
                if same_thing =>
            {
                Value::Object(self::merged(raw, was, is))
            }
            _ => is.clone(),
        };
        merged.insert(key.clone(), value);
    }
    merged
}

fn to_json(draft: &Draft) -> Map<String, Value> {
    let shown = |path: &PathBuf| json!(path.display().to_string());
    let mut cluster = Map::new();
    put(
        &mut cluster,
        "context",
        draft.cluster.context.as_ref().map(|it| json!(it)),
    );
    put(
        &mut cluster,
        "kubeconfig",
        draft.cluster.kubeconfig.as_ref().map(shown),
    );
    put(
        &mut cluster,
        "pluginDir",
        draft.cluster.plugin_dir.as_ref().map(shown),
    );
    put(
        &mut cluster,
        "image",
        draft.cluster.image.as_ref().map(|it| json!(it)),
    );

    let mut held = Map::new();
    held.insert("version".to_owned(), json!(VERSION));
    held.insert("started".to_owned(), json!(draft.started));
    put(&mut held, "name", draft.name.as_ref().map(|it| json!(it)));
    put(&mut held, "nameFree", draft.name_free.then(|| json!(true)));
    put(&mut held, "place", draft.place.map(|it| json!(it)));
    let cluster = (!cluster.is_empty()).then_some(Value::Object(cluster));
    put(&mut held, "cluster", cluster);
    put(
        &mut held,
        "machine",
        draft.machine.as_ref().map(machine_to_json),
    );
    put(&mut held, "admin", draft.admin.as_ref().map(|it| json!(it)));
    put(&mut held, "made", draft.made.as_ref().map(|it| json!(it)));
    put(
        &mut held,
        "refused",
        draft.refused.as_ref().map(|it| json!(it)),
    );
    let work = (!draft.work.is_empty()).then(|| json!(draft.work));
    put(&mut held, "work", work);
    held
}

fn put(into: &mut Map<String, Value>, key: &str, value: Option<Value>) {
    if let Some(value) = value {
        into.insert(key.to_owned(), value);
    }
}

/// `connect`'s keys in `pool-setup.json`, spelled as a pool's row in `runners.json` spells them.
const MACHINE: [&str; 6] = [
    "route",
    "identity",
    "tls",
    "dockerContext",
    "trusted",
    "owned",
];

fn machine_to_json(chosen: &Chosen) -> Value {
    let mut held = Map::new();
    held.insert("route".to_owned(), json!(chosen.route));
    let identity = chosen.identity.as_ref();
    put(
        &mut held,
        "identity",
        identity.map(|path| json!(path.display().to_string())),
    );
    put(
        &mut held,
        "tls",
        chosen.tls.as_ref().map(runners::tls_to_row),
    );
    put(
        &mut held,
        "dockerContext",
        chosen.docker_context.as_ref().map(|it| json!(it)),
    );
    put(&mut held, "trusted", chosen.pin_json());
    put(&mut held, "owned", chosen.owned.then(|| json!(true)));
    Value::Object(held)
}

/// The draft `raw` holds, or none where what it knows of it isn't as purlis writes it.
fn from_json(id: DraftId, raw: &Map<String, Value>) -> Option<Draft> {
    let cluster = match raw.get("cluster") {
        None => Cluster::default(),
        Some(cluster) => {
            let cluster = cluster.as_object()?;
            Cluster {
                context: known(cluster, "context")?,
                kubeconfig: known(cluster, "kubeconfig")?,
                plugin_dir: known(cluster, "pluginDir")?,
                image: known(cluster, "image")?,
            }
        }
    };
    let machine = match raw.get("machine") {
        None => None,
        Some(machine) => {
            let mut machine = machine.as_object()?.clone();
            machine.retain(|key, _| MACHINE.contains(&key.as_str()));
            let held = serde_json::from_value(Value::Object(machine)).ok()?;
            Some(super::chosen_from(held)?)
        }
    };
    Some(Draft {
        id,
        started: raw.get("started")?.as_u64()?,
        work: work_known(raw)?,
        name: known(raw, "name")?,
        name_free: known(raw, "nameFree")?.unwrap_or(false),
        place: known(raw, "place")?,
        cluster,
        machine,
        admin: known(raw, "admin")?,
        made: known(raw, "made")?,
        refused: known(raw, "refused")?,
    })
}

/// The work `raw` says is under way, but for what is of a kind only a newer purlis knows: that stays
/// in the file, and the draft is read without it.
fn work_known(raw: &Map<String, Value>) -> Option<Vec<Work>> {
    let all: Vec<Value> = known(raw, "work")?.unwrap_or_default();
    let is_known = |one: &Value| {
        !one.get("kind")
            .is_some_and(|kind| kind.is_string() && WorkKind::deserialize(kind).is_err())
    };
    all.into_iter()
        .filter(is_known)
        .map(|one| serde_json::from_value(one).ok())
        .collect()
}

/// What `raw` holds under `key`, where it does: none where that isn't a `T`.
#[expect(
    clippy::option_option,
    reason = "not there is one answer, not readable another"
)]
fn known<T: DeserializeOwned>(raw: &Map<String, Value>, key: &str) -> Option<Option<T>> {
    match raw.get(key) {
        None => Some(None),
        Some(value) => serde_json::from_value(value.clone()).ok().map(Some),
    }
}

/* ---------- credentials ---------- */

/// Refuses a machine whose address or vault entry carries a credential, and takes one out of a
/// refusal's words, which can hold what Docker or kubectl said.
fn hold_no_credential(draft: &mut Draft) -> Result<(), Refused> {
    if let Some(refused) = draft.refused.as_mut() {
        refused.hold_no_credential();
    }
    match draft.machine.as_ref().and_then(credential_in) {
        Some(why) => Err(Refused::Other(why)),
        None => Ok(()),
    }
}

fn credential_in(machine: &Chosen) -> Option<String> {
    if crate::sshroute::carries_a_password(&machine.route) {
        return Some(crate::sshroute::PASSWORD_IN_IT.to_owned());
    }
    if admin::held_free_of_secrets(&machine.route) != machine.route {
        return Some(
            "that address carries a password or a token, which purlis doesn't keep. Leave it out \
             of the address."
                .to_owned(),
        );
    }
    match machine.tls.as_ref().map(|files| &files.key) {
        Some(crate::tlsroute::KeyFrom::Vault { vault, key, .. }) => {
            crate::secrets::pasted(&[vault, key])
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests;
