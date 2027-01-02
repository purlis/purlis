// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! `charter save`: git for the control plane itself — staging, the secret guard, committing,
//! and pushing over the plane's OWN forge's HTTPS token. A port of `charter/planegit.py` and
//! `charter/commands.py`'s `cmd_save`.
//!
//! # `save` commits whatever is pending, and says so before it does
//!
//! `charter save` runs `git add -A` in the plane. That is charter's documented behaviour and
//! it is a foot-gun: measured on the operator's own plane on 2026-09-12, a save reported "169
//! file(s)" — which read as a large but ordinary batch of persona memories — and carried a
//! `uv.lock` that had never existed in that repository, created by some agent's local `uv run`
//! and never gitignored. A project file reached `main` with no pull request and nobody
//! choosing it, and the only visible evidence was a count.
//!
//! **A count is not a description**, so this port prints the directory breakdown of what is
//! staged BEFORE the commit is made. It is the one thing the incident's own write-up says is
//! the whole check, and it is the only block this command has that Python does not. Being
//! charter's alone is not a reason for nothing to check it: the differential harness takes it
//! out of the Rust stderr (`rust_only_lines`) and then compares the block it took out, byte
//! for byte, against what the scenario declares (`rust_only_block`) — the headline's counts,
//! every row's count and directory, the order they are in, and the tail that says how many
//! directories were not listed. The behaviour itself is ported faithfully:
//! `save` still stages everything, because narrowing it would silently stop saving things
//! planes rely on it saving.
//!
//! # Where the credential is, and where it is not
//!
//! The token itself never enters this process. Every push goes through
//! [`crate::worktree::git::run_network`], which hands git ONE credential helper — the forge
//! CLI's, by absolute path — and resets every other one, refuses SSH, `ext::`, `git://` and
//! plain `http://`, and passes the forge CLI's own credential environment to the child
//! without ever reading it here. So:
//!
//! - **argv** carries a helper COMMAND, never a secret;
//! - **an error** is git's stderr, and the URL charter pushes to is one it BUILT from the
//!   forge's own HTTPS base rather than one it was handed. A remote carrying userinfo
//!   (`https://x:tok@host/…`) is not that URL, so [`origin_https`] answers `None` and the
//!   warning that follows names no URL at all: a token an operator put in their remote is
//!   neither pushed with nor printed;
//! - **a commit** is guarded by [`crate::secretshape`]: a file that looks like it holds a
//!   credential is held back, and the rest is saved (ADR 0141).
//!
//! # Where this is stricter than Python, on purpose
//!
//! - **The plane's own git hooks do not run for charter's commit.** Every call goes through
//!   the hardened runner, which sets `core.hooksPath=/dev/null`. That is the same policy that
//!   turns signing off: a `pre-commit` that prompts, builds or waits hangs an autonomous agent
//!   exactly the way a signer prompt does, and a hook charter triggers is not one the operator
//!   asked for. Python runs them.
//! - **A memory or ref file that leads out of the plane is refused rather than read through.**
//!   Python reads it and scans whatever is on the other end; charter #442 is what a read
//!   through a committed link costs, and a memory file charter cannot read is not one it will
//!   commit unexamined.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use crate::counts::{counted, plural};
use crate::forge::{self, Forge};
use crate::gitstate;
use crate::repocmd::{Say, Sink};
use crate::secretshape;
use crate::shown;
use crate::unknownkeys::Unknown;
use crate::worktree::git;

/// What a push of the plane root's HEAD did, in one word. Python's module constants.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    /// It landed on the branch HEAD is on.
    Pushed,
    /// The branch requires a pull request → it landed on `purlis/<sha>`. `push` mode's
    /// fallback, and `charter save`'s recorded one; the request modes use a save branch instead.
    Branched,
    /// The branch requires a pull request and THAT push failed too.
    Stranded,
    /// An ordinary push failure, reported rather than diagnosed.
    Failed,
    /// The remote moved and the rebase onto it conflicted.
    Conflict,
    /// No origin on a forge charter knows — nothing to push to.
    Unreachable,
    /// A request mode pushed it to the save branch, and one pull request is open from there into
    /// the target branch (charter-app#298).
    PrOpen,
    /// A request mode cannot go further without a person: its pull request was closed without
    /// merging, the target branch no longer holds what was pushed, or somebody else pushed to
    /// this machine's save branch.
    Blocked,
}

impl Outcome {
    /// The word the record carries, which `doctor` reads back. Python's literals.
    pub fn word(self) -> &'static str {
        match self {
            Outcome::Pushed => "pushed",
            Outcome::Branched => "branched",
            Outcome::Stranded => "stranded",
            Outcome::Failed => "failed",
            Outcome::Conflict => "conflict",
            Outcome::Unreachable => "unreachable",
            Outcome::PrOpen => "pr-open",
            Outcome::Blocked => "blocked",
        }
    }
}

/// What [`push_head`] did, in a shape both a human and `doctor` can read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PushResult {
    pub outcome: Outcome,
    /// The branch charter tried to advance (the plane root's HEAD).
    pub branch: String,
    /// The remote branch the commit actually reached, when that is a different one. "It is on
    /// the remote under another name" and "it is on this laptop only" are one exit code apart
    /// and worlds apart in consequence.
    pub landed: Option<String>,
    pub url: Option<String>,
    /// The pull request's number, when a request mode opened or updated one.
    pub number: Option<u64>,
    pub detail: String,
    /// The files a rebase onto the remote conflicted in (charter-app#295).
    pub conflicts: Vec<String>,
    /// Of [`PushResult::conflicts`], the settings file merged key by key, with the keys both
    /// sides changed (#5824 F6), as dotted paths. Beside the files, never in them: the files are
    /// what Resolve's Continue stages.
    pub conflict_keys: BTreeMap<String, Vec<String>>,
    /// Why the push record of this outcome could not be written or cleared, where it could
    /// not: what purlis shows of the plane's saving may then not match it until the next
    /// save, and the save says so ([`said_if_unrecorded`], #1144).
    pub unrecorded: Option<String>,
}

impl PushResult {
    fn of(outcome: Outcome, branch: &str) -> PushResult {
        PushResult {
            outcome,
            branch: branch.to_string(),
            landed: None,
            url: None,
            number: None,
            detail: String::new(),
            conflicts: Vec::new(),
            conflict_keys: BTreeMap::new(),
            unrecorded: None,
        }
    }

    /// A conflict bringing `target` in met in what a person wrote, said as a save says it.
    fn conflicted(target: &str, conflict: bringin::Conflicted) -> PushResult {
        PushResult {
            detail: bringin::said_conflict(target, &conflict),
            conflicts: conflict.files,
            conflict_keys: conflict.keys,
            ..PushResult::of(Outcome::Conflict, target)
        }
    }
}

/// Says, as a warning, that the push record of `res` was not written, where it was not
/// ([`PushResult::unrecorded`]), and answers `res` as it was. What every push a save makes
/// ends with, so a reader of the save's output knows its standing may be stale.
pub(crate) fn said_if_unrecorded(res: PushResult, say: Sink) -> PushResult {
    if let Some(why) = &res.unrecorded {
        say(Say::Warn(
            format!(
                "This save's outcome was not recorded ({why}), so purlis may show the plane's \
             saving as it was before it until the next save."
            )
            .into(),
        ));
    }
    res
}

// --------------------------------------------------------------------------------------- //
// the plane's origin                                                                        //
// --------------------------------------------------------------------------------------- //

/// The control plane's own `origin` as an HTTPS URL, rewriting an SSH one through ITS forge's
/// own rewrite rule — or `None` when there is no origin, when its host is not a forge this
/// charter knows, or when it carries userinfo.
///
/// `None` rather than a guess: the caller then warns and skips the push instead of silently
/// trying — and failing — against the wrong forge. Python's `_origin_https`.
///
/// **A remote carrying a credential is refused here, by construction.** A CI machine's
/// `https://x-access-token:<token>@github.com/acme/plane.git` does not start with the forge's
/// HTTPS base and is not one of its SSH forms, so it falls out of the rewrite below with
/// `None` — the token is neither pushed with nor named in the warning the caller then prints.
/// That is a property worth a test rather than a second check: the danger is not the `@`, it is
/// handing git a URL charter did not build.
///
/// # Testing this against a local stand-in forge, and the trap in doing so
///
/// **`git remote get-url` APPLIES `url.<base>.insteadOf`.** A test that stands a bare
/// repository up beside the plane and rewrites the forge's URL onto it — which is the only way
/// to exercise a push without reaching a real forge — decides, by which URL it keys the
/// rewrite, whether this function sees a forge at all:
///
/// - keyed on the HTTPS base (`url.file:///…/forge/acme/.insteadOf =
///   https://github.com/acme/`) with `origin` in the SSH form, `get-url` returns the SSH URL
///   untouched, [`forge::resolve_host`] places it, the rewrite below runs, and git maps the
///   HTTPS URL charter built onto the bare repository. This is the arrangement that tests
///   anything.
/// - keyed on the SSH form, or with `origin` already HTTPS, `get-url` hands back
///   `file:///…`. [`forge::resolve_host`] answers `None`, this function answers `None`, and
///   the caller warns and skips the push. **Both implementations agree perfectly and nothing
///   is pushed** — a green differential scenario over a code path neither side entered.
///
/// `env_clear()` in [`crate::worktree::git`] does not close this: `insteadOf` arrives through
/// CONFIG, not the environment, and `HOME` is the one variable that runner deliberately keeps
/// (its module docs say why), so `~/.gitconfig`'s rewrite reaches every git call charter
/// makes. It cannot be measured by looking at argv either — the rewrite happens inside git.
///
/// The differential therefore measured what `origin` resolved to before it ran the command,
/// and failed any scenario whose plane had a stand-in forge beside it and an origin that came
/// back `file://` without the scenario saying it meant that. Its scenarios are recorded now
/// (ADR 0046) and their setups cannot move; a NEW forge scenario has to make the same check by
/// hand: key `url.<local>.insteadOf` on the HTTPS base and leave `origin` in the SSH form.
pub fn origin_https(root: &Path) -> Option<String> {
    origin_https_of(root, root)
}

/// [`origin_https`] for a clone of a workspace: its own `origin`, placed on a forge the plane
/// at `plane` declares or a kind's default host.
pub fn origin_https_of(plane: &Path, root: &Path) -> Option<String> {
    let url = git::run(root, &["remote", "get-url", "origin"], git::READ)
        .ok()
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    if url.is_empty() {
        return None;
    }
    let forge = forge::resolve_host(&url, plane)?;
    forge::https_of(&url, &forge)
}

/// A one-click "open a pull request for this branch" URL, or `None`. Python's `_compare_url`.
///
/// A plain HTTPS link, deliberately: it closes the pull-request-gated workflow with no API call
/// and no extra token scope. The request modes open their PR through [`forge::pr`] instead, into an
/// explicit base (ADR 0051, #298); this link is left to `push` mode's protected-branch
/// fallback, where it is still resolved against the repo's default branch. Which form to
/// build is decided by RESOLVING the forge, never by
/// looking for a hostname inside the URL string: a self-hosted GitLab with a
/// `mirrors/github.com/…` namespace was handed GitHub's compare URL by the substring check
/// this replaces.
pub fn compare_url(https: &str, branch: &str, root: &Path) -> Option<String> {
    let base = https.strip_suffix(".git").unwrap_or(https);
    if !base.starts_with("https://") {
        return None;
    }
    let forge = forge::resolve_host(base, root)?;
    match forge.kind {
        forge::Kind::GitHub => Some(format!("{base}/compare/{branch}?expand=1")),
        // GitLab, and self-hosted GitLab, use the same new-MR form.
        forge::Kind::GitLab => Some(format!(
            "{base}/-/merge_requests/new?merge_request%5Bsource_branch%5D={branch}"
        )),
    }
}

// --------------------------------------------------------------------------------------- //
// the push record                                                                           //
// --------------------------------------------------------------------------------------- //

/// Where the push record lives. Public because `doctor` names it, which is what gives the
/// recorded `detail` — git's own words about a push nobody heard — a reader.
///
/// Under [`crate::plane::state_dir`] and not `<root>/.charter`, because `$CHARTER_HOME` moves
/// that directory verbatim: hardcoding the default wrote the record where `doctor` — which
/// already resolves it — would never look, and a record nobody reads is the same as no record.
pub fn push_record_path(root: &Path) -> PathBuf {
    crate::plane::state_dir(root).join("plane-push.json")
}

/// Write down what a push of the plane root's HEAD did, and return `res` unchanged.
///
/// A record and not a printed line, because the reactive-memory push runs detached with
/// `/dev/null` for a voice and has no caller to tell. What is written is the PAST tense — *a
/// push of commit `head` at time `at` came out this way* — which is the carve-out ADR 0011
/// makes: the present tense is reconstructed at read time by joining `head` against git
/// ([`is_spent`]), so a stale file cannot contradict a reality nobody re-derived.
///
/// A clean push DELETES the file rather than writing "pushed": the record exists to carry a
/// condition that outlives the process, and there is no condition left to carry.
///
/// Never fails loudly. Every caller is a push, and a push that cannot write a note must still
/// have pushed.
pub fn record_push(root: &Path, mut res: PushResult, head: &str) -> PushResult {
    let path = push_record_path(root);
    if res.outcome == Outcome::Pushed {
        match std::fs::remove_file(&path) {
            Ok(()) => {}
            Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
            Err(why) => res.unrecorded = Some(why.to_string()),
        }
        return res;
    }
    let at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or_default();
    let mut doc = serde_json::json!({
        "outcome": res.outcome.word(),
        "branch": res.branch,
        "landed": res.landed,
        "url": res.url,
        "number": res.number,
        "detail": res.detail,
        "head": head,
        "at": at,
    });
    // Only when there are some, so a record without a conflict is the record it always was.
    if !res.conflicts.is_empty() {
        doc["conflicts"] = serde_json::json!(res.conflicts);
    }
    if !res.conflict_keys.is_empty() {
        doc["conflict_keys"] = serde_json::json!(res.conflict_keys);
    }
    // NOT gated on `within_plane`: the state directory is machine-local and `$CHARTER_HOME`
    // may legitimately put it outside the plane, so that question is the wrong one to ask
    // about this file. `private_dir` refuses a state directory that is a symlink, and
    // `rewrite::replace` refuses a record that is one — so a link planted AT the record is
    // never written through.
    //
    // The state directory is what the containment walk is ROOTED at, for that same reason:
    // it is the deepest thing here charter already trusts, `private_dir` has just refused it
    // as a link, and the walk then covers the temp file the bytes actually land on
    // (charter-app#113).
    let written = match path.parent() {
        Some(dir) => crate::profiletrust::private_dir(dir).and_then(|()| {
            crate::rewrite::replace(
                dir,
                &path,
                crate::pyjson::dumps_indent2(&doc).as_bytes(),
                crate::rewrite::Mode::Private,
            )
        }),
        None => Err(std::io::Error::other("the record has no directory")),
    };
    if let Err(why) = written {
        res.unrecorded = Some(why.to_string());
    }
    res
}

/// The last recorded push outcome, or `None` when there is nothing to report.
///
/// `None` for a missing file AND for an unreadable or malformed one, deliberately: the only
/// consumer runs from a hook, where a defect in this file is charter's own to fix and not a
/// reason to take the session down.
///
/// # It is read the way `reopen` reads its record, and for the same reasons
///
/// This runs inside `charter save`, which an operator runs all day, and `read_to_string` on a
/// path is two hazards charter has already paid for once (charter-app #28):
///
/// - **A FIFO is not a link**, so a link check waves it through and reading one never
///   returns. There is no window to close and nothing to cancel — the save simply stops.
/// - **A planted giant** is read whole into memory. git cannot carry a FIFO, but a sparse
///   multi-gigabyte file packs small and arrives full size.
///
/// So the descriptor is opened with `O_NOFOLLOW | O_NONBLOCK` ([`crate::contain::open_no_link`])
/// and both questions are asked of THAT ([`crate::reopen::refuse_unusable`]), not of the name:
/// an `lstat` and a later open are two different objects with a window between them, and the
/// swap through that window is the failure the check exists to stop (ADR 0028).
///
/// **The walk starts at the state directory, not the plane root**, and that is the boundary
/// this file actually has: `$CHARTER_HOME` can put charter's machine-local state outside the
/// plane entirely, and "does any link leave the plane" is not a question about a path that was
/// never inside it. One component is left to walk — the record's own name — and that is
/// exactly the component a link or a FIFO can be.
pub fn push_record(root: &Path) -> Option<serde_json::Value> {
    let doc = read_json(&push_record_path(root))?;
    let has_outcome = doc
        .get("outcome")
        .and_then(serde_json::Value::as_str)
        .is_some_and(|w| !w.is_empty());
    (doc.is_object() && has_outcome).then_some(doc)
}

/// A JSON file in the state directory, read as [`push_record`] reads its own: no link, no FIFO,
/// nothing bigger than a record, and `None` for anything unreadable.
fn read_json(path: &Path) -> Option<serde_json::Value> {
    let mut open = crate::contain::open_no_link(path.parent()?, path).ok()?;
    crate::reopen::refuse_unusable(path, &open.metadata().ok()?).ok()?;
    let text = {
        use std::io::Read;
        let mut text = String::new();
        // Bounded again on the way in: `refuse_unusable` asked how big it was, and a writer
        // that appends between the `fstat` and the read would otherwise still be unbounded.
        open.by_ref()
            .take(crate::reopen::MAX_BYTES)
            .read_to_string(&mut text)
            .ok()?;
        text
    };
    serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .filter(serde_json::Value::is_object)
}

/// An object name as charter writes one: hex, and the length `rev-parse` answers with.
///
/// Both values this module takes out of `plane-push.json` end up in git's ARGV, and the file
/// is ordinary machine-local state that anything running as the operator can rewrite. A `head`
/// of `--help` makes `merge-base` exit 0 — which this module reads as "it landed" and a memory
/// is never pushed again. So each is held to the shape charter itself wrote rather than passed
/// through: git has no `--` that separates a revision from an option here, and a check is
/// cheaper than one that does.
fn is_object_name(text: &str) -> bool {
    (7..=64).contains(&text.len()) && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// Has the commit a record is ABOUT since reached the tracked upstream?
///
/// `--is-ancestor` exits 0 for yes, 1 for no, and non-zero-not-1 for a ref it cannot resolve.
/// **Only a clean 0 counts**: "I could not check" must never read as "it landed", which is the
/// one place where getting that wrong loses a memory.
pub fn is_spent(root: &Path, head: &str) -> bool {
    if !is_object_name(head) {
        return false;
    }
    git::run(
        root,
        &["merge-base", "--is-ancestor", head, "@{upstream}"],
        git::READ,
    )
    .is_ok_and(|r| r.ok())
}

/// The recorded push outcome that is STILL true, or `None`. One decision, several renderings:
/// `doctor`'s row, the status line's one word, and [`land_via_branch`]'s "may I still advance
/// that branch".
pub fn unlanded(root: &Path) -> Option<serde_json::Value> {
    let rec = push_record(root)?;
    let head = rec.get("head").and_then(serde_json::Value::as_str)?;
    if prsave::is_pr_record(&rec) {
        return prsave::still_holds(root, &rec, head).then_some(rec);
    }
    (!is_spent(root, head)).then_some(rec)
}

/// What the Saving view and the title bar say of a push record that calls itself a conflict
/// and names nothing (qw382): a build before qw348 wrote every failed rebase that way, so the
/// word is not believed, and the next save retries the push.
pub const STOPPED_EARLIER: &str = "Save stopped earlier — Save to retry";

/// Whether a push record says `conflict` and names neither a reason nor a file: a record no
/// conflict is believed of (qw382). A conflict this build records always names its files.
fn names_no_conflict(rec: &serde_json::Value) -> bool {
    let empty = |key: &str| match rec.get(key) {
        None | Some(serde_json::Value::Null) => true,
        Some(serde_json::Value::String(text)) => text.trim().is_empty(),
        Some(serde_json::Value::Array(all)) => all.is_empty(),
        Some(_) => false,
    };
    rec.get("outcome").and_then(serde_json::Value::as_str) == Some(Outcome::Conflict.word())
        && empty("detail")
        && empty("conflicts")
}

/// Whether the next save of a clean plane pushes again because its last push stopped and has
/// not landed since (qw382): a push-path record of a conflict or a stranded commit. A Save
/// pressed on such a plane re-runs the push and its retry even where it names no mode, so the
/// answer it leaves is a current one: the push lands and the record goes, or it is written
/// again in today's words.
fn retries_its_push(root: &Path) -> bool {
    unlanded(root).is_some_and(|rec| {
        !prsave::is_pr_record(&rec)
            && matches!(
                rec.get("outcome").and_then(serde_json::Value::as_str),
                Some("conflict" | "stranded")
            )
    })
}

/// Forget a push-path record once the project's own commits were replayed onto the remote's
/// by the window's Update (qw382): the record is about a commit the replay rewrote, so it can
/// never land, and the rebase it says stopped has since gone through. A request mode's record
/// is its request's, and is left to it.
pub(crate) fn forget_replayed_push(root: &Path) {
    let Some(rec) = push_record(root) else {
        return;
    };
    if prsave::is_pr_record(&rec) {
        return;
    }
    let _ = std::fs::remove_file(push_record_path(root));
    touch(root);
}

// --------------------------------------------------------------------------------------- //
// where unsaved work sits                                                                   //
// --------------------------------------------------------------------------------------- //

/// Where a plane's unsaved work sits, furthest back first (ADR 0051). The Saving view and the
/// title bar show the furthest-back one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    /// A save cannot go further without a person: the last push conflicted or failed, and
    /// its commit has not landed since.
    Blocked,
    /// Files the next save would commit.
    Changed,
    /// Commits the remote does not have yet.
    Committed,
    /// Pushed, and waiting on a pull request.
    PrOpen,
    /// On the target branch.
    Saved,
}

impl Stage {
    pub fn word(self) -> &'static str {
        match self {
            Self::Blocked => "blocked",
            Self::Changed => "changed",
            Self::Committed => "committed",
            Self::PrOpen => "pr-open",
            Self::Saved => "saved",
        }
    }
}

/// A plane's save standing, read from git and the push record — never from the network.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Standing {
    pub stage: Stage,
    /// What the next save would commit: tracked changes and new files git does not ignore,
    /// as `git add -A` would take them, sorted, without those it holds back
    /// ([`Standing::held`]).
    pub changed: Vec<String>,
    /// Commits on HEAD that the remote-tracking branch does not have. `None` when there is no
    /// remote-tracking branch to count against.
    pub ahead: Option<u32>,
    /// The pull request a pushed commit is waiting on.
    pub pr: Option<String>,
    /// Why the save is blocked, in git's own words.
    pub blocked: Option<String>,
    /// The target branch commits are counted against: `[plane] branch`, or the one HEAD is on.
    pub branch: String,
    /// Whether a save would push: a mode that goes past the commit, and an origin on a forge
    /// charter knows. When it would not, a commit is as far as a save goes, and a plane with
    /// nothing left to commit is saved.
    pub pushes: bool,
    /// Commits the remote-tracking branch has that HEAD does not: what the last fetch brought
    /// in and has not been fast-forwarded to. `None` when there is nothing to count against.
    pub behind: Option<u32>,
    /// Why the last push did not land, when it failed rather than conflicted — offline, a
    /// token, the forge down. Not blocked: auto-save tries again later.
    pub push_failed: Option<String>,
    /// The files to settle, when conflicts are why it is blocked: those a merge or rebase
    /// stopped part-way left unmerged, else those the last save's rebase conflicted in.
    pub conflicts: Vec<String>,
    /// Of [`Standing::conflicts`], the settings file merged key by key, with the keys both sides
    /// changed (#5824 F6): what the window names beside the file.
    pub conflict_keys: BTreeMap<String, Vec<String>>,
    /// What a save cannot do here that is not a block — a request mode on a remote no forge adapter
    /// serves, where a save still commits and goes no further.
    pub notice: Option<String>,
    /// Whether a file git tracks is among [`Standing::changed`]: the plane root being worked
    /// in, as the alerts say (`alerts::tracked_dirty`'s rule, read from this same `status` in
    /// the app, FD-11). New files alone are not.
    pub tracked: bool,
    /// HEAD's commit as it was read, or empty when there is none: what auto-save's
    /// [`fingerprint_of`] starts from, so a look asks git for it once.
    pub head: String,
    /// Each changed file the next save would hold back (ADR 0141), and why: none of them is in
    /// [`Standing::changed`], so held files alone never start an automatic save. Listed whatever
    /// else stops the save.
    pub held: Vec<HeldFile>,
    /// The changed paths no save commits while [`Standing::held`] is as it is, and so not in
    /// [`Standing::changed`] either: the old name of a held file that was moved, and a memory
    /// index whose only change is a held memory's line.
    pub waiting: Vec<String>,
    /// The held files the remote's incoming commits change, so those commits and every push wait
    /// for them: what [`Standing::blocked`] says, where nothing else blocks. A save still commits
    /// here ([`Standing::saves_by_itself`]).
    pub waits_on: Vec<String>,
    /// Whether those commits change none of [`Standing::waits_on`] itself, only files that wait
    /// with them ([`WaitsFor::beside`]).
    pub waits_beside: bool,
    /// Whether the save is blocked by the push record of a save's replay or bring-in that
    /// conflicted, git not being stopped part-way and no resolve open now: the window offers
    /// Resolve, which settles it in a resolve folder beside the project (#5824 F7, [`TO_RESOLVE`]).
    pub resolve_offered: bool,
    /// What git is stopped part-way in, by kind (qw382): an operation's
    /// [`gitstate::Operation::kind`], or `conflicts` for unmerged files and no operation.
    /// `None` when it is not. A window decides by it which ways out it offers: a chat may
    /// finish a merge, and may not continue the others in the plane root.
    pub stopped_by: Option<&'static str>,
    /// Where the open pull request of a `pr-merge` plane stands with merging, as the last look
    /// at the forge found it: waiting on its checks, red with the checks that failed, in a
    /// merge queue, unable to merge, or merged and not moved onto yet. `None` when no request
    /// is open, or the mode does not merge it. Never a block: a red request stays open, and a
    /// later save pushes onto it (ADR 0051, amended 2026-10-13).
    pub merge: Option<Merging>,
    /// A fetch of the target failed while a request is open, and none has gone through since
    /// (#5824 F8): the plane may be behind the remote by more than [`Standing::behind`] says.
    /// Never a block: the next look tries again. `None` with no request open.
    pub stale: Option<Stale>,
}

/// **The plane is stale** (#5824 F8): since when a fetch of its target has failed while a
/// request is open, and why, in the latest failure's words.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Stale {
    /// When the first failure of the run was, in seconds since the epoch.
    pub since: u64,
    /// Why the latest one failed, as a sentence fragment of at most 600 bytes.
    pub why: String,
    /// The keys a newer build put here ([`Unknown`]).
    pub rest: Unknown,
}

impl Standing {
    /// What the next save holds back, in a sentence that names the first file and its line
    /// ([`blockedby::said`]). `None` when it holds nothing back.
    pub fn held_said(&self) -> Option<String> {
        blockedby::said(&self.held)
    }
}

/// Where the plane at `root`'s unsaved work sits.
pub fn standing(root: &Path) -> Standing {
    let plane = crate::planesave::Settings::read(root).plane;
    let here = git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|r| r.line().trim().to_string());
    let Some(here) = here else {
        return Standing {
            stage: Stage::Blocked,
            changed: Vec::new(),
            ahead: None,
            pr: None,
            blocked: Some(
                "this plane is not a git repository, so there is nothing to commit to".into(),
            ),
            branch: String::new(),
            pushes: false,
            behind: None,
            push_failed: None,
            conflicts: Vec::new(),
            conflict_keys: BTreeMap::new(),
            notice: None,
            held: Vec::new(),
            waiting: Vec::new(),
            waits_on: Vec::new(),
            waits_beside: false,
            resolve_offered: false,
            stopped_by: None,
            merge: None,
            stale: None,
            // An unborn branch is a repository with nothing to count against, and what is
            // staged in it is still the root being worked in (FD-11: the alerts read this).
            tracked: status_of(root).is_ok_and(|unsaved| unsaved.tracked),
            head: String::new(),
        };
    };
    let here_branch = here.clone();
    let head = git::run(root, &["rev-parse", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let branch = plane.branch.value.clone().unwrap_or(here);
    // A request mode whose settings cannot work on a forge charter knows — a save_branch that is
    // the target branch itself — is blocked until they are fixed, read from the settings as
    // they are now (charter-app#298). A request mode on a remote no forge adapter serves is the
    // notice below, not a block.
    let misconfigured = plane
        .mode
        .value
        .filter(|mode| mode.opens_a_pr() && origin_https(root).is_some())
        .and_then(|_| prsave::config(root, &plane).err());
    let pushes = matches!(
        plane.mode.value,
        None | Some(
            crate::planesave::Mode::Push
                | crate::planesave::Mode::Pr
                | crate::planesave::Mode::PrMerge
        )
    ) && misconfigured.is_none()
        && origin_https(root).is_some();
    let remembered = heldbefore::Before::of(root);
    // A status that failed says nothing of what is unsaved: it is a block, never a clean tree.
    let (unsaved, unread) = match status_of(root) {
        Ok(unsaved) => (unsaved, None),
        Err(why) => (Unsaved::default(), Some(why)),
    };
    let Unsaved {
        paths: mut changed,
        tracked,
        ..
    } = unsaved;
    // Git stopped part-way through a merge or rebase, asked of the tree now (#433): named
    // before any other block, since a save refuses it first and auto-save waits while it is.
    let stopped = gitstate::stopped(root);
    // Asked of the files as they are, so a file mended is one to save at once.
    let reads = unread.is_none();
    let holding = blockedby::holding(root, &changed, Chosen::default());
    // Every changed file was asked, so what is remembered is exactly what is held now. A status that
    // failed names no file, and says nothing of any.
    if reads {
        heldbefore::looked(root, &remembered, &changed, &holding.files, true);
    }
    let mut waits_for = WaitsFor::default();
    if !holding.files.is_empty() {
        changed.retain(|path| !holding.leaves_out(path));
        // Where a save pushes to the branch the commits are on: a request's own branch is not
        // held up by them.
        if pushes
            && !plane
                .mode
                .value
                .is_some_and(crate::planesave::Mode::opens_a_pr)
        {
            waits_for = held_among(&holding, &changed_there(root, &branch));
        }
    }
    let blockedby::Holding {
        files: held,
        waiting: beside,
        ..
    } = holding;
    let ahead = count(root, &format!("refs/remotes/origin/{branch}..HEAD"));
    let behind = count(root, &format!("HEAD..refs/remotes/origin/{branch}"));
    let record = unlanded(root);
    let said = |key: &str| {
        record
            .as_ref()
            .and_then(|r| r.get(key))
            .and_then(serde_json::Value::as_str)
            .filter(|v| !v.is_empty())
            .map(str::to_string)
    };
    // A record that calls itself a conflict and names nothing is not believed (qw382): it is a
    // save that stopped, which the next save retries, and never a block.
    let unnamed = record.as_ref().is_some_and(names_no_conflict);
    let outcome = said("outcome").filter(|_| !unnamed);
    let pr = matches!(outcome.as_deref(), Some("branched" | "pr-open"))
        .then(|| said("url"))
        .flatten()
        .or_else(|| {
            // A request mode's open PR stays known when a later save failed (charter-app#298).
            plane
                .mode
                .value
                .is_some_and(crate::planesave::Mode::opens_a_pr)
                .then(|| prsave::known_pr_url(root))
                .flatten()
        });
    let push_failed = (outcome.as_deref() == Some(Outcome::Failed.word()))
        .then(|| said("detail").unwrap_or_else(|| "the push failed".into()))
        .or_else(|| unnamed.then(|| STOPPED_EARLIER.to_owned()));
    let conflicts: Vec<String> = record
        .as_ref()
        .and_then(|r| r.get("conflicts"))
        .and_then(serde_json::Value::as_array)
        .map(|all| {
            all.iter()
                .filter_map(|v| v.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    // Read as written, and only where every key is a string: a record a later build widened is
    // shown without its keys rather than wrongly.
    let conflict_keys: BTreeMap<String, Vec<String>> = record
        .as_ref()
        .and_then(|r| r.get("conflict_keys"))
        .and_then(|keys| serde_json::from_value(keys.clone()).ok())
        .unwrap_or_default();
    let notice = plane
        .mode
        .value
        .filter(|mode| mode.opens_a_pr() && origin_https(root).is_none())
        .map(|mode| {
            format!(
                "[plane] mode is {}, and this plane's origin is not a GitHub or GitLab forge \
                 purlis knows, so a save goes no further than a commit",
                mode.as_str()
            )
        });
    // Every block is read from what is true now, never kept as a note: a block resolved by
    // hand — a rebase finished in a terminal, the right branch checked out —
    // is gone the moment it is, because auto-save waits while a plane is blocked and would
    // never write the line that cleared a stored one.
    // A request mode's `blocked` record (charter-app#298) holds only while the plane is still on the
    // commit it is about and that commit is not on the target (`unlanded`): moving the plane
    // off it by hand, or a save that opens a new pull request, clears it.
    let blocked = matches!(
        outcome.as_deref(),
        Some("conflict" | "stranded" | "blocked")
    )
    .then(|| said("detail").unwrap_or_else(|| outcome.clone().unwrap_or_default()))
    .or(misconfigured)
    // The plane on another branch than the one it saves into: a save commits and does not
    // push (#293), and that is the operator's to settle.
    .or_else(|| {
        plane
            .branch
            .value
            .as_deref()
            .filter(|target| *target != here_branch)
            .map(|target| format!("this plane is on {here_branch}, and [plane] branch is {target}"))
    });
    // The record's conflict is the block only while git is not stopped part-way, which is
    // named first and settled by its own way out.
    let resolve_offered = stopped.is_none()
        && blocked.is_some()
        && outcome.as_deref() == Some(Outcome::Conflict.word());
    // A resolve open in its folder off to the side (#5824 F7): the root is not stopped, and the
    // files to settle are the folder's.
    let resolving = resolvefolder::conflicts(root);
    let stopped_by = stopped
        .as_ref()
        .map(|stopped| {
            stopped
                .operation
                .map_or("conflicts", gitstate::Operation::kind)
        })
        .or(resolving.as_ref().map(|_| RESOLVING));
    let resolve_offered = resolve_offered && resolving.is_none();
    // A step purlis left part-way that a look could not recover says why, in place of git's
    // generic words (#5824 F3).
    let blocked = stopped
        .as_ref()
        .map(|stopped| recover::said(root).unwrap_or_else(|| stopped.why()))
        .or_else(|| unread.map(|why| said_unread(&why)))
        .or_else(|| resolving.as_ref().map(|_| SAID_RESOLVING.to_owned()))
        .or(blocked);
    if blocked.is_some() {
        waits_for = WaitsFor::default();
    }
    let blocked = blocked.or_else(|| (!waits_for.is_empty()).then(|| said_waits_on(&waits_for)));
    // A request mode's pull request carries the commit it was last pushed at; a commit made since
    // is not in it yet.
    let waiting = match outcome.as_deref() {
        Some("branched") => pr.is_some(),
        Some("pr-open") => said("head").as_deref() == Some(head.as_str()),
        _ => false,
    };
    let stage = if blocked.is_some() {
        Stage::Blocked
    } else if !changed.is_empty() {
        Stage::Changed
    } else if waiting {
        Stage::PrOpen
    } else if pushes && ahead != Some(0) {
        // Nothing to count against is not nothing unpushed: say committed, never saved.
        Stage::Committed
    } else if !held.is_empty() {
        // Held files are unsaved work, so never saved: `changed` is empty, and says that no save
        // would take them.
        Stage::Changed
    } else {
        Stage::Saved
    };
    // Only while a request is known to be open: what is kept goes when it is settled.
    let merge = (plane.mode.value == Some(crate::planesave::Mode::PrMerge) && pr.is_some())
        .then(|| prsave::known_merging(root))
        .flatten();
    // The files a stopped merge or rebase left unmerged are the ones to settle now, or a resolve
    // folder's still unsettled, and the keys named are those of the files still to settle.
    let conflicts = match (stopped, resolving) {
        (Some(stopped), _) if !stopped.unmerged.is_empty() => stopped.unmerged,
        (_, Some(left)) => {
            let mut files: Vec<String> = left
                .marked
                .into_iter()
                .chain(left.by_hand)
                .chain(left.keyed)
                .collect();
            files.sort();
            files
        }
        _ => conflicts,
    };
    let mut conflict_keys = conflict_keys;
    conflict_keys.retain(|path, _| conflicts.contains(path));
    // Kept only while a request is open ([`prsave::fetched`]).
    let stale = prsave::known_stale(root);
    Standing {
        stage,
        changed,
        ahead,
        pr,
        blocked,
        branch,
        pushes,
        behind,
        push_failed,
        // The files a stopped merge or rebase left unmerged are the ones to settle now.
        conflicts,
        conflict_keys,
        notice,
        tracked,
        head,
        held,
        waiting: beside,
        waits_on: waits_for.files,
        waits_beside: waits_for.beside,
        resolve_offered,
        stopped_by,
        merge,
        stale,
    }
}

impl Standing {
    /// Whether auto-save may save here: it waits while a project is blocked, but for one whose
    /// pushes wait on a held file, where a save still makes the other files safe on this machine.
    pub fn saves_by_itself(&self) -> bool {
        self.stage != Stage::Blocked || !self.waits_on.is_empty()
    }
}

/// The files the commits of origin's `branch` that are not here change, as last fetched.
fn changed_there(root: &Path, branch: &str) -> Vec<String> {
    let range = format!("HEAD...refs/remotes/origin/{branch}");
    git::run(
        root,
        &["diff", "--name-only", "--no-renames", "-z", &range],
        git::READ,
    )
    .ok()
    .filter(git::Run::ok)
    .map(|run| {
        run.out
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_owned)
            .collect()
    })
    .unwrap_or_default()
}

/// [`Standing::stopped_by`] while a resolve is open in its folder ([`resolvefolder`]).
pub const RESOLVING: &str = "resolve";

/// [`Standing::blocked`] while a resolve is open in its folder.
pub const SAID_RESOLVING: &str = "a resolve is open: settle the files in the resolve folder, then \
     Continue, or Abort";

/// Where a look at a save's open request is run from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Looker {
    /// The app, for the person whose window it is.
    Window,
    /// Anything else, with nobody there.
    Unattended,
}

/// **Who the app's own look asks the forge as.** The one place it is chosen, for the plane's
/// look and every repo's.
///
/// From the window it asks as a save pressed there would, with nobody waiting on it: with the
/// person's purlis sign-in where there is one for the forge, and through the forge's own CLI
/// otherwise (ADR 0070 §5, amended 2026-10-14 by the operator's ruling, for this one job).
/// Anywhere else it is a trigger, which never takes the person's sign-in.
///
/// Nothing else that runs with nobody at the keyboard asks as the window: an automatic save's
/// own calls stay a trigger's ([`Trigger::caller`]).
pub fn look_caller(from: Looker) -> forge::Caller {
    match from {
        Looker::Window => forge::Caller::window().background(),
        Looker::Unattended => forge::Caller::trigger(),
    }
}

/// The commit the project's open request is at and where it stands, as the clone keeps
/// them: what a confirmation of the person's merge shows, and hands back ([`merge_as_seen`]).
pub fn seen(root: &Path) -> Option<Seen> {
    let (head, merge) = prsave::kept_seen(root)?;
    Some(Seen {
        head,
        shown: merge?.shown(),
    })
}

/// **The person's merge, of what they were shown** (the operator's ruling P1): the request is
/// looked at afresh first, with every check read, and merged as it stands only when it is at
/// the commit and in the standing the confirmation showed ([`changed_since`]). A check that
/// failed since, or a commit pushed since, is never merged past: the refusal says it changed,
/// and what the look found is kept for the window to draw. A request the look itself merged,
/// because every check on it passed, is merged and nothing more is asked.
pub fn merge_as_seen(
    root: &Path,
    caller: &forge::Caller,
    seen: &Seen,
    say: Sink,
) -> Result<MergedAsItStands, String> {
    let looked = look(root, caller, say)?;
    touch(root);
    let Some((head, now)) = prsave::kept_seen(root) else {
        return Ok(if looked.moved {
            MergedAsItStands::Moved
        } else {
            MergedAsItStands::Later(
                "Every check on it passed, and purlis merged it as its checks stand.".into(),
            )
        });
    };
    if let Some(changed) = changed_since(seen, &head, now.as_ref()) {
        return Err(changed);
    }
    merge_as_it_stands(root, caller, seen, say)
}

/// **What the window's Fix hands a chat about the project's red pull request** (the operator's
/// ruling P2, 2026-10-13): the request's number, and what failed on it with what each failed
/// check found, asked of the forge as `caller`. Refused unless the last look found it red.
/// Nothing is written and nothing is merged.
pub fn trouble(
    root: &Path,
    caller: &forge::Caller,
) -> Result<(u64, crate::savefix::Trouble), String> {
    let plane = crate::planesave::Settings::read(root).plane;
    let here = git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let branch = plane.branch.value.clone().unwrap_or(here);
    prsave::trouble(root, &plane, &branch, caller)
}

/// What a look at a `pr-merge` plane's open pull request came to ([`look`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Looked {
    /// A request is still open after the look, so there is something to look at again.
    pub open: bool,
    /// What the standing says changed: the request merged, or its state did.
    pub changed: bool,
    /// The plane was moved onto what merged, so its working tree moved.
    pub moved: bool,
}

/// The request this plane's saves keep open: when its head was pushed (seconds since the
/// epoch; `None` when not kept) and its head. `None` when nothing is open. One small file, and
/// no git: what the app paces its looks by ([`crate::autosave::Looks`]). It does not ask the
/// mode, which [`look`] does: a caller that has the settings asks only for a `pr-merge` plane.
pub fn request_to_look_at(root: &Path) -> Option<(Option<u64>, String)> {
    prsave::open_request(root)
}

/// **Look again at a request mode plane's open pull request**, with no save. In `pr-merge`, merge
/// it if every check has passed since, or if it has been there long enough and nothing says a check will
/// run, and then move the plane onto what merged; otherwise keep where it stands (waiting,
/// red with the failed checks, unable to merge) for the standing to say. This is what merges a
/// green request without the person saving again (ADR 0051, amended 2026-10-13). In either mode,
/// a target that moved under a request that needs it is brought in and pushed (#5338).
///
/// One look is a handful of forge reads. The caller paces them (the app's auto-save worker
/// backs off from a minute to five, and stops after two hours; `app/src-tauri/src/autosave.rs`).
/// `Err` when a save of the plane is running, or the target could not be fetched from.
pub fn look(root: &Path, caller: &forge::Caller, say: Sink) -> Result<Looked, String> {
    let _claim = Claim::of(root).ok_or(ALREADY_SAVING)?;
    git_files_refused(root)?;
    let plane = crate::planesave::Settings::read(root).plane;
    use crate::planesave::Mode;
    if !matches!(plane.mode.value, Some(Mode::Pr | Mode::PrMerge)) {
        return Ok(Looked::default());
    }
    let here = git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let branch = plane.branch.value.clone().unwrap_or_else(|| here.clone());
    if here != branch {
        return Ok(Looked::default());
    }
    let before = prsave::known_merging(root);
    let fetch = prsave::fetch_for_a_look(root, &plane)?;
    let fetch = fetch
        .as_ref()
        .map(|(https, helper)| (https.as_str(), helper.as_str()));
    let settled = prsave::settle(root, &plane, &branch, plane.sign.value, fetch, caller, say);
    // What is kept beside the request moved, and no git file did: the shared standing is told.
    touch(root);
    let moved = settled == prsave::Settled::Moved;
    // A moved target, while the request stays open. A request that may still merge by itself
    // is left: each new head starts the wait for its checks again, so a busy target could keep
    // it from ever merging, and its merge brings the target in anyway. A request a person
    // merges has no such wait, and nothing else would come back to it.
    let bring_in = settled == prsave::Settled::Open
        && (plane.mode.value == Some(Mode::Pr)
            || prsave::known_merging(root).is_some_and(|m| m.state == MergeState::CannotMerge));
    // What the settle above did is the look's answer whatever this comes to: a target that could
    // not be fetched is said, and the next look tries again.
    let (brought, said) = if bring_in {
        prsave::bring_in_for_a_look(root, &plane, &branch, caller, say).unwrap_or_else(|why| {
            say(Say::Info(
                format!("{branch} on the remote was not looked at: {why}").into(),
            ));
            (false, false)
        })
    } else {
        (false, false)
    };
    if said {
        touch(root);
    }
    let after = prsave::known_merging(root);
    Ok(Looked {
        open: prsave::knows_a_pr(root),
        changed: moved || said || before != after || matches!(settled, prsave::Settled::Blocked(_)),
        moved: moved || brought,
    })
}

/// **Merge the plane's open save request as it stands**, its failed and missing checks
/// included. The person's own action in the window, and only there: no save, no look and no
/// chat ever calls this (the operator's ruling P1, 2026-10-13). Every other rule still holds: a
/// conflict, a review the branch requires and whatever the forge itself enforces refuse it.
///
/// Private, and reached only from [`merge_as_seen`] (#1978): the press that showed the
/// request's checks. `seen` is what that press showed, and it is checked again under this
/// merge's own claim: a request at another commit by now, or one whose standing changed since
/// (its checks failed after the look), is refused.
fn merge_as_it_stands(
    root: &Path,
    caller: &forge::Caller,
    seen: &Seen,
    say: Sink,
) -> Result<MergedAsItStands, String> {
    let _claim = Claim::of(root).ok_or(ALREADY_SAVING)?;
    git_files_refused(root)?;
    let plane = crate::planesave::Settings::read(root).plane;
    let here = git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let branch = plane.branch.value.clone().unwrap_or_else(|| here.clone());
    if here != branch {
        return Err(format!(
            "this project is on {here}, and its saves go into {branch}"
        ));
    }
    let merged =
        prsave::merge_as_it_stands(root, &plane, &branch, plane.sign.value, seen, caller, say);
    touch(root);
    merged
}

/// The longest a shared plane standing is kept without its git files moving or anyone saying
/// the plane changed: the backstop for an edit no watcher reported, which is how stale the
/// title bar could already be between its reads.
pub const SHARED_FOR: std::time::Duration = std::time::Duration::from_secs(10);

/// Every plane's standing, one per plane.
static PLANES: std::sync::LazyLock<crate::standings::Shared<Standing>> =
    std::sync::LazyLock::new(|| crate::standings::Shared::new(SHARED_FOR));

/// [`standing`], **shared by every caller in this process** (FD-11, #651): auto-save's look, the
/// title bar, the Saving tab and the alerts ask this, and git runs once for all of them —
/// one computation at a time per plane, again only when the plane's git files move
/// ([`crate::standings::Stamp`]), [`touch`] says it changed, or [`SHARED_FOR`] has passed.
///
/// A save's own decisions read [`standing`] directly, as they always did: what is committed is
/// decided from the tree as it is at that moment, never from a shared answer.
pub fn shared_standing(root: &Path) -> Standing {
    PLANES.get(root, || standing(root))
}

/// [`shared_standing`], **answered at once** (H6c): while the shared answer is not current, the
/// last one is answered and the plane is read again behind it, no sooner than
/// [`crate::standings::SETTLE`] after the last read, so a burst of watcher batches costs one
/// read. What [`tell_when_standing_moves`] names is told when that read differs.
///
/// For the window's readers only — the Saving rows and the alerts — which a busy plane's
/// recomputation must not hold. A save, a push and auto-save's look decide from
/// [`standing`] or [`shared_standing`], never from this.
pub fn kept_standing(root: &Path) -> Standing {
    let at = root.to_path_buf();
    PLANES.kept(root, move || standing(&at))
}

/// Names who is told that the plane at `root`'s standing moved after a reader of
/// [`kept_standing`] was answered from an older one, or (`None`) that nobody is: the app tells
/// the window the plane's git answer changed, and the window reads it again.
pub fn tell_when_standing_moves(root: &Path, told: Option<crate::standings::Told>) {
    PLANES.tell(root, told);
}

/// Who [`tell_when_standing_moves`] named for the plane at `root`.
pub(crate) fn told_when_standing_moves(root: &Path) -> Option<crate::standings::Told> {
    PLANES.told(root)
}

/// A watch now hears every move in the plane at `root`'s working tree (`true`) and says so
/// through [`tree_moved`], or no longer does (`false`). While it does, the plane's shared
/// standing is read again on what moved and its git files, not on [`SHARED_FOR`]'s clock
/// (#5505): only on the long backstop a covered repo keeps for a watch that went quiet
/// ([`crate::standings::WATCHED_FOR`]).
pub fn cover(root: &Path, covered: bool) {
    PLANES.cover(root, covered);
}

/// Whether a watch covers the plane at `root` now ([`cover`]).
pub fn covered(root: &Path) -> bool {
    PLANES.covered(root)
}

/// Something in the plane at `root`'s working tree moved that its git status may show: the
/// plane's next shared standing reads git again. Its clones are not touched: a move in the
/// plane is not one in them.
pub fn tree_moved(root: &Path) {
    PLANES.touch(root);
}

/// Something at or under `dir` changed — a plane its watcher saw move, a plane or a clone a save
/// or a fetch let go of, a setting written: the next shared standing of every plane and every
/// clone there ([`shared_standing`], [`crate::reposave::shared_standing`]), and the next count of
/// what each clone changed ([`crate::files::repo_changes`]), reads git again. The one call for
/// every store, since a plane's settings are what each of its clones reads too.
pub fn touch(dir: &Path) {
    PLANES.touch_within(dir);
    crate::reposave::touch_within(dir);
    // What each clone's own folder changed, for the explorer's closed repo rows (#3489).
    crate::files::counts_touch_within(dir);
}

/// `git rev-list --count <range>`, or `None` when git cannot count it — a ref that is not there.
pub(crate) fn count(root: &Path, range: &str) -> Option<u32> {
    git::run(root, &["rev-list", "--count", range], git::READ)
        .ok()
        .filter(git::Run::ok)
        .and_then(|r| r.line().trim().parse().ok())
}

/// What is unsaved in the plane, as one string that changes whenever it does: HEAD, the
/// commits the remote lacks, and each changed file with its size and modification time — so a
/// file written again is a change even when git's one-letter status for it is not.
///
/// Auto-save's quiet period is measured from the last time this changed
/// ([`crate::autosave::Quiet`]).
pub fn fingerprint(root: &Path) -> String {
    fingerprint_of(root, &standing(root))
}

/// [`fingerprint`], from a [`Standing`] already read — so a look at the plane asks git for its
/// status once, not twice.
pub fn fingerprint_of(root: &Path, standing: &Standing) -> String {
    let mut out = format!("{}\0{:?}", standing.head, standing.ahead);
    for path in &standing.changed {
        let seen = std::fs::symlink_metadata(root.join(path)).ok().map(|meta| {
            let at = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map_or(0, |d| d.as_nanos());
            (meta.len(), at)
        });
        out.push('\0');
        out.push_str(path);
        out.push_str(&format!("{seen:?}"));
    }
    out
}

/// What a fetch of the plane's target branch found, and whether the plane was moved onto it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Incoming {
    /// Commits the fetch found on the remote that the plane did not have.
    pub behind: u32,
    /// How many of them the plane was moved onto: fewer than `behind` where one of them changes a
    /// file held back here, which it and those after it wait for ([`Held::HeldBack`]).
    pub brought: u32,
    /// Whether the plane was fast-forwarded onto them.
    pub moved: bool,
    /// Why commits that came in were left on the remote-tracking branch: `Some` only when a
    /// fast-forward was asked for, something came in, and the plane was not moved onto all of it.
    pub held: Option<Held>,
}

/// Why a fetch left incoming commits where they are rather than moving the plane onto them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// A merge, rebase or bisect stopped part-way, or files git still calls unmerged. First:
    /// it is the one a person has to settle, and a save now would commit the markers.
    Stopped(gitstate::Stopped),
    /// Another git command holds the index, or one died holding it.
    IndexLocked,
    /// The plane is checked out on a branch that is not its target branch.
    OffTarget { here: String, branch: String },
    /// The plane has commits of its own the remote lacks, so a fast-forward cannot reach.
    Ahead(u32),
    /// Changed files nobody has saved yet.
    Unsaved,
    /// The next commit waits for these files, which a save holds back here (ADR 0141).
    HeldBack(WaitsFor),
    /// The next commit changes these files, which no commit has.
    InTheWay(Vec<String>),
    /// git could not say what is unsaved, in its words, so nothing says a move is safe.
    Unread(String),
    /// `git merge --ff-only` itself refused, in git's words.
    Refused(String),
    /// This process runs under a chat's sandbox, which denies it writing these files the
    /// incoming commits change: the move would stop partway (qw346).
    Sandbox(Vec<String>),
}

impl Held {
    /// The reason, as a clause: "N incoming commits left on origin/main: <this>".
    pub fn why(&self) -> String {
        match self {
            Self::Stopped(stopped) => stopped.why(),
            Self::IndexLocked => "git's index is locked by another git command".into(),
            Self::OffTarget { here, branch } => {
                format!("the plane is on `{here}`, not its target branch `{branch}`")
            }
            Self::Ahead(n) => format!(
                "the plane has {} of its own the remote lacks, and a pull only \
                 fast-forwards",
                counted(*n, "commit", "commits")
            ),
            Self::Unsaved => "the tree has unsaved changes, and a pull never moves them".into(),
            Self::HeldBack(waits_for) => said_waits_on(waits_for),
            Self::InTheWay(files) => said_in_the_way(files),
            Self::Unread(why) => said_unread(why),
            Self::Refused(detail) => format!("git refused the fast-forward: {detail}"),
            Self::Sandbox(files) => format!(
                "{}; the window's Update brings them in, or the person runs `purlis save \
                 --pull` in their own terminal",
                said_sandbox_stops(files)
            ),
        }
    }
}

/// Fetch the plane's target branch, and — when `fast_forward` (auto-save is on, or `charter
/// save --pull` asked) — move onto it when that cannot touch anyone's work (charter-app#296): a
/// clean tree, on the target branch, with nothing of its own the remote lacks, and no merge or
/// rebase in progress. Otherwise the plane is left exactly as it is, [`Incoming::held`] says
/// why, and the next save's rebase brings the commits in.
///
/// `Err` when there is nothing to fetch from — no origin on a forge charter knows — or the
/// fetch failed, in git's words.
pub fn fetch(root: &Path, fast_forward: bool) -> Result<Incoming, String> {
    // A fetch moves refs and may move the tree: never while a save of the plane runs.
    let _claim = Claim::of(root).ok_or(ALREADY_SAVING)?;
    git_files_refused(root)?;
    let plane = crate::planesave::Settings::read(root).plane;
    // The window's look recovers a step purlis left part-way, as its save does (#5824 F3).
    // Nobody reads this look's words: what it refuses reaches the standing ([`recover::said`]).
    recover_first(root, plane.sign.value, &mut |_| {});
    let here = git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let branch = plane.branch.value.clone().unwrap_or_else(|| here.clone());
    fetch_branch(root, &branch)?;
    // A resolve folder is the window's: a chat's sandbox may not write it, or the root's refs.
    if !crate::sandbox::held::in_a_sandbox(root) {
        resolvefolder::follow(root);
    }
    // A pull request a request mode opened may have merged, or been closed, since the last look:
    // settled before the fast-forward below, which a merged PR's squash would never allow.
    let behind = count(root, &format!("HEAD..refs/remotes/origin/{branch}")).unwrap_or(0);
    let settled = fast_forward
        && here == branch
        && prsave::settle(
            root,
            &plane,
            &branch,
            plane.sign.value,
            None,
            &forge::Caller::command(),
            &mut |_| {},
        ) == prsave::Settled::Moved;
    let mine = count(root, &format!("refs/remotes/origin/{branch}..HEAD")).unwrap_or(0);
    let git_dir = git_dir_of(root);
    let held = (fast_forward && !settled && behind > 0)
        .then(|| hold(root, &git_dir, &here, &branch, mine))
        .flatten();
    let theirs = format!("refs/remotes/origin/{branch}");
    let (moved, held) = if settled {
        (true, None)
    } else if fast_forward && behind > 0 && held.is_none() {
        match update::reach(root, &theirs) {
            Ok(reach) => moved_as_far(root, reach),
            Err(why) => (false, Some(Held::Unread(why))),
        }
    } else {
        (false, held)
    };
    let brought = match (moved, &held) {
        (false, _) => 0,
        (true, None) => behind,
        (true, Some(_)) => {
            behind.saturating_sub(count(root, &format!("HEAD..{theirs}")).unwrap_or(0))
        }
    };
    Ok(Incoming {
        behind,
        brought,
        moved,
        held,
    })
}

/// The project at `root` moved by a fetch as far as `reach` says, and what the rest waits for.
fn moved_as_far(root: &Path, reach: update::Reach) -> (bool, Option<Held>) {
    let waits = (!reach.waits_for.is_empty()).then(|| {
        let held = held_now_among(root, &reach.waits_for);
        if held.is_empty() {
            Held::InTheWay(reach.waits_for.clone())
        } else {
            Held::HeldBack(held)
        }
    });
    let Some(to) = reach.to else {
        return (false, waits);
    };
    let untracked = any_untracked(root);
    // Untimed: a merge checks out a tree, and a killed one leaves it half-written.
    match git::run_untimed(root, &["merge", "--ff-only", "--no-overwrite-ignore", &to]) {
        Ok(run) if run.ok() => {
            // A held file may be beside what came in.
            if untracked {
                remember_the_folders_again(root);
            }
            (true, waits)
        }
        Ok(run) => (false, Some(Held::Refused(tail(&run)))),
        Err(unavailable) => (false, Some(Held::Refused(unavailable.to_string()))),
    }
}

/// The network half of [`fetch`], and of the window's Update ([`update::update`]): `branch` of
/// the plane's origin, fetched into its remote-tracking ref and nothing else. One function, so
/// both are held to the same remote: the URL is one purlis built from the origin it reads, the
/// call goes through the runner's network entry point, and the window's own sign-in goes only
/// to the remote recorded for the plane, as its push does (#1851).
fn fetch_branch(root: &Path, branch: &str) -> Result<(), String> {
    let https = origin_https(root).ok_or("origin is not on a forge purlis knows")?;
    let forge = crate::gitpolicy::forge_for(root, root)
        .unwrap_or_else(|| Forge::default_of(forge::DEFAULT_KIND));
    let helper = forge::gitcredential::helper_for_fetch(&forge, root).map_err(str::to_string)?;
    let fetched = git::run_network(
        root,
        Some(helper.as_str()),
        &[
            "fetch",
            "--no-recurse-submodules",
            // What came is in the remote-tracking branch: nothing of purlis's reads FETCH_HEAD.
            "--no-write-fetch-head",
            &https,
            &format!("+refs/heads/{branch}:refs/remotes/origin/{branch}"),
        ],
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !fetched.ok() {
        return Err(tail(&fetched));
    }
    keep_fetched_upstream(root, &https, &helper, branch);
    Ok(())
}

/// **Keeps the upstream commit the remote names for `branch`** (#2156), in this machine's
/// config home, where no chat writes ([`crate::sandbox::local::keep_fetched_upstream`]): what
/// the project's sandbox off is checked against before its ask names a commit and an author.
/// The remote's own answer, asked after the fetch, never a ref in the clone, and kept only
/// where the fetch brought that commit here. Best effort: where it cannot be asked or kept, the
/// one kept before stands.
fn keep_fetched_upstream(root: &Path, https: &str, helper: &str, branch: &str) {
    let name = format!("refs/heads/{branch}");
    let Ok(listed) = git::run_network(root, Some(helper), &["ls-remote", https, &name]) else {
        return;
    };
    if !listed.ok() {
        return;
    }
    let Some(commit) = listed.out.lines().find_map(|line| {
        let (commit, at) = line.split_once('\t')?;
        (at.trim() == name && is_commit_id(commit)).then(|| commit.to_owned())
    }) else {
        return;
    };
    let here = git::run(
        root,
        &[
            "--no-replace-objects",
            "cat-file",
            "-e",
            &format!("{commit}^{{commit}}"),
        ],
        git::READ,
    );
    if here.is_ok_and(|run| run.ok()) {
        let _ = crate::sandbox::local::keep_fetched_upstream(root, &commit);
    }
}

/// **Recover a step purlis left part-way at `root`** ([`recover`], #5824 F3), for a caller that
/// holds the plane's [`Claim`], so no step of purlis's own is running. From the window or the
/// person's terminal (the person is there); under a chat's sandbox it is only said, and the
/// window's look makes it. A stop purlis did not start is left alone, and the save's own check
/// names it. A refusal is kept for the standing as well as said here ([`recover::said`]), so a
/// look with nobody to tell still shows it.
fn recover_first(root: &Path, sign: bool, say: Sink) {
    recover::drop_spent_marker(root);
    if !recover::is_ours(root) {
        return;
    }
    if crate::sandbox::held::in_a_sandbox(root) {
        say(Say::Info(
            "A step purlis left part-way here is recovered by the window, not by this chat.".into(),
        ));
        return;
    }
    let short = |commit: &str| commit[..commit.len().min(7)].to_owned();
    match recover::recover(root, sign) {
        recover::Recovered::Recovered {
            commit,
            lock_removed,
        } => {
            if let Some(lock) = lock_removed {
                say(Say::Info(
                    format!(
                        "Removed {}: the step purlis left part-way had left it locked.",
                        lock.display()
                    )
                    .into(),
                ));
            }
            say(Say::Done(
                format!(
                    "Recovered a step purlis left part-way: the plane is on its branch at {}.",
                    short(&commit)
                )
                .into(),
            ));
        }
        recover::Recovered::Conflict(files) => say(Say::Warn(
            format!(
                "Not recovered: what was written since conflicts in {}.",
                files.join(", ")
            )
            .into(),
        )),
        recover::Recovered::Unsettled(files) => say(Say::Warn(
            format!(
                "Not recovered: {} still {} a conflict to settle.",
                files.join(", "),
                if files.len() == 1 { "holds" } else { "hold" }
            )
            .into(),
        )),
        recover::Recovered::InTheWay(files) => say(Say::Warn(
            format!(
                "Not recovered: it would write over {}, which {} changes that are not saved.",
                files.join(", "),
                plural(files.len(), "has", "have")
            )
            .into(),
        )),
        recover::Recovered::Waiting(why) => {
            say(Say::Warn(format!("Not recovered here: {why}.").into()));
        }
        recover::Recovered::Failed(why) => {
            say(Say::Warn(format!("Not recovered: {why}.").into()));
        }
        recover::Recovered::Nothing | recover::Recovered::Persons(_) => {}
    }
}

/// Whether `said` is a commit's full id as git prints one.
fn is_commit_id(said: &str) -> bool {
    matches!(said.len(), 40 | 64) && said.bytes().all(|b| b.is_ascii_hexdigit())
}

/// Why a fast-forward onto incoming commits would touch someone's work, or `None` when it
/// cannot (charter-app#296): a clean tree, on the target branch, with nothing of its own the
/// remote lacks, and no merge or rebase in progress.
fn hold(root: &Path, git_dir: &Path, here: &str, branch: &str, mine: u32) -> Option<Held> {
    if let Some(stopped) = gitstate::stopped(root) {
        return Some(Held::Stopped(stopped));
    }
    if crate::gitstate::find(git_dir).is_some() {
        return Some(Held::IndexLocked);
    }
    if here != branch {
        return Some(Held::OffTarget {
            here: here.to_string(),
            branch: branch.to_string(),
        });
    }
    if mine > 0 {
        return Some(Held::Ahead(mine));
    }
    // What a save holds back stays unsaved until it is settled, so it alone holds nothing up but
    // the commits that change it ([`update::reach`]).
    match changed_paths(root) {
        Ok(changed) if changed.is_empty() => {}
        Ok(changed) => {
            let holding = blockedby::holding(root, &changed, Chosen::default());
            if !changed.iter().all(|path| holding.leaves_out(path)) {
                return Some(Held::Unsaved);
            }
        }
        Err(why) => return Some(Held::Unread(why)),
    }
    let stops = sandbox_would_stop(root, &format!("refs/remotes/origin/{branch}"));
    if !stops.is_empty() {
        return Some(Held::Sandbox(stops));
    }
    None
}

/// The files a move of the tree at `root` from HEAD to `target` would write that the sandbox
/// this process runs under denies it, or none: outside a chat's sandbox, where the two trees
/// are the same, and where git cannot say how they differ (the move then fails on its own,
/// before a file is written).
///
/// **A move that cannot finish does not start** (qw346). git checks a tree out file by file and
/// skips what it may not write, so a fast-forward, a rebase or a reset run by `purlis save`
/// inside a chat's sandbox left the project half-updated wherever the other commit changed the
/// manifest or a later-code file, with nothing to say an update was tried. The window's own
/// save runs under no sandbox and is never held here.
pub(crate) fn sandbox_would_stop(root: &Path, target: &str) -> Vec<String> {
    if !crate::sandbox::held::in_a_sandbox(root) {
        return Vec::new();
    }
    // `diff-tree`, the plumbing: two trees compared, the index neither read nor refreshed.
    let changed: Vec<String> = git::run(
        root,
        &[
            "diff-tree",
            "-r",
            "--name-only",
            "--no-renames",
            "-z",
            "HEAD",
            target,
        ],
        git::READ,
    )
    .ok()
    .filter(git::Run::ok)
    .map(|run| {
        run.out
            .split('\0')
            .filter(|path| !path.is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default();
    crate::sandbox::held::checkout_held(root, &changed)
}

/// Why a move of the tree is not made under a chat's sandbox, as a clause naming the files.
pub(crate) fn said_sandbox_stops(files: &[String]) -> String {
    let shown: Vec<String> = files.iter().take(4).map(|f| format!("`{f}`")).collect();
    let more = files.len().saturating_sub(shown.len());
    let and_more = if more > 0 {
        format!(" and {more} more")
    } else {
        String::new()
    };
    format!(
        "this chat's sandbox does not let it write {}{and_more}, which the remote's commits \
         change, so bringing them in from here would stop partway and leave the project \
         half-updated",
        shown.join(", ")
    )
}

/// Why the app's git does not write in the project at `root` now, or `Ok`: a file it writes in
/// the project's git directory is a link, a file with a second name, or cannot be read
/// ([`crate::worktree::git_files_refused`]). **Fails closed**: where git cannot name the git
/// directory, the `.git` beside `root` is the one looked at.
pub fn git_files_refused(root: &Path) -> Result<(), String> {
    crate::worktree::git_files_refused(&git_dir_of(root))
}

/// The repository's own directory, which is a file's target for a worktree plane.
fn git_dir_of(root: &Path) -> PathBuf {
    git::run(root, &["rev-parse", "--absolute-git-dir"], git::READ)
        .ok()
        .filter(git::Run::ok)
        .map_or_else(|| root.join(".git"), |r| PathBuf::from(r.line().trim()))
}

/// git's one-line answer at `root`, where git answered with one: a commit's id, a ref's name.
fn line_of(root: &Path, args: &[&str]) -> Option<String> {
    git::run(root, args, git::READ)
        .ok()
        .filter(git::Run::ok)
        .map(|run| run.line().trim().to_owned())
        .filter(|line| !line.is_empty())
}

/// `purlis save --pull` where nothing is committed first ([`save_and_pull`]): [`fetch`] the
/// plane's target branch and fast-forward onto it, exactly as the app's incoming loop does with auto-save on (ADR 0051), and say
/// what happened. The pull is asked for, so it is made whatever the plane's mode — `off`
/// included, where the save that follows then commits nothing.
///
/// `0` when there is nothing to stop the save that follows: nothing came in, it was brought
/// in, or it was left for a reason the save does not make worse (unsaved work, which the save
/// commits). `1` when the fetch failed, or the tree has conflicts — saving then would stage
/// the conflict markers, so the caller stops.
pub fn pull(root: &Path, say: Sink) -> u8 {
    let incoming = match fetch(root, true) {
        Ok(incoming) => incoming,
        Err(why) => {
            say(Say::Fail(format!("Could not pull the plane: {why}").into()));
            return 1;
        }
    };
    let n = incoming.behind;
    let commits = if n == 1 { "commit" } else { "commits" };
    // Conflicts stop the save even when nothing came in: a save would stage their markers.
    let held = incoming
        .held
        .or_else(|| gitstate::stopped(root).map(Held::Stopped));
    match (&held, incoming.moved) {
        (held, true) => {
            let said = |n| counted(n, "incoming commit", "incoming commits");
            say(Say::Done(
                format!("Brought in {}.", said(incoming.brought)).into(),
            ));
            if let Some(held) = held {
                let left = n.saturating_sub(incoming.brought);
                say(Say::Warn(
                    format!("{} not brought in: {}.", said(left), held.why()).into(),
                ));
            }
            0
        }
        (None, false) => {
            say(Say::Info("Nothing incoming.".into()));
            0
        }
        (Some(held), false) => {
            let line = if n == 0 {
                format!("Nothing incoming, but {}.", held.why())
            } else {
                format!("{n} incoming {commits} not brought in: {}.", held.why())
            };
            if matches!(held, Held::Stopped(_)) {
                say(Say::Fail(line.into()));
                say(Say::Info(
                    "  Nothing was saved. Settle that, then run `purlis save --pull` again.".into(),
                ));
                1
            } else {
                say(Say::Warn(line.into()));
                0
            }
        }
    }
}

/// Leaves git's untracked cache and its file system monitor's token in the index of the plane
/// at `root`, when nothing else holds the plane (#5486): what a save leaves there, so every
/// look at the standing after it reads only what moved. A plane nothing has saved yet, a fresh
/// clone or one where nothing changes, would otherwise have neither, and each look would read
/// the whole tree. Once, as its saving starts; under the claim, as a save's own status is, so
/// it never races a save. A plane someone is saving is left to that save, which writes them.
pub fn prime(root: &Path) {
    if let Some(_claim) = Claim::of(root) {
        let _ = git::run_status_writing_index(root, git::Tuning::here());
    }
}

/// `git status --porcelain=v1 -z`'s paths: what `git add -A` would take. `-z` for the same
/// reason the save's secret guard uses it — no quoting, NUL the only separator.
///
/// `Err` with why where git could not say: a status that failed, or that ran out of time part-way,
/// is never read as nothing unsaved, since a move of the project rests on this answer.
pub(crate) fn changed_paths(root: &Path) -> Result<Vec<String>, String> {
    status_of(root).map(|unsaved| unsaved.paths)
}

/// What a sentence says where [`changed_paths`], or [`update::in_the_way`], could not be asked.
fn said_unread(why: &str) -> String {
    format!("git could not say what is unsaved here ({why})")
}

/// What `git status` says is not saved.
#[derive(Debug, Default)]
struct Unsaved {
    /// Every path, sorted.
    paths: Vec<String>,
    /// Whether any of them is a file git tracks (any entry but `??`).
    tracked: bool,
    /// Whether any of them is a file git does not track.
    untracked: bool,
}

/// [`changed_paths`], and what kind of file they are.
fn status_of(root: &Path) -> Result<Unsaved, String> {
    #[cfg(test)]
    if tests::status_fails(root) {
        return Err("git did not finish".to_owned());
    }
    // What a save stages ([`save_stages`]): never what is [`never_staged`].
    // git's own file system monitor, where the installed git has one (#5505): the index a
    // save left says which files can have moved since, and only those are `lstat`ed.
    let mut args = git::Tuning::here().for_a_read();
    //
    // **No pathspec**: what is never staged is left out below, by [`kept_out`], the rule the
    // pathspecs are spelled from. git reads its untracked cache only for a status of the
    // whole tree; with `-- .` or an exclude it opens every folder again, which at 1,000
    // workspaces doubled each look (#5486).
    args.extend([
        "--no-optional-locks",
        "status",
        "--porcelain=v1",
        "-z",
        "--untracked-files=all",
    ]);
    let run = git::run(
        root,
        // `--no-optional-locks`, as `profiles.rs` and `guest.rs` ask: a plain `status`
        // refreshes the index and takes `index.lock`, and the title bar asks this every ten
        // seconds — a save's `git add -A` landing inside that window failed on the lock.
        // No `-c core.untrackedCache`: a read-only status uses the cache the index holds, which
        // a save writes for this mode (`git::run_status_writing_index`, #5505).
        &args,
        git::READ,
    )
    .map_err(|unavailable| unavailable.to_string())?;
    if !run.ok() {
        return Err(match run.code {
            None => "git did not finish".to_owned(),
            Some(_) => crate::personas::one_line(&tail(&run)),
        });
    }
    let mut out = Vec::new();
    let (mut tracked, mut untracked) = (false, false);
    let mut entries = run.out.split('\0');
    while let Some(entry) = entries.next() {
        if entry.len() < 4 {
            continue;
        }
        let (status, path) = entry.split_at(3);
        // A rename or copy names where it came from next, as an entry of its own.
        if status.contains(['R', 'C']) {
            entries.next();
        }
        if kept_out(path) {
            continue;
        }
        let new = status.starts_with("??");
        untracked |= new;
        tracked |= !new;
        out.push(path.to_string());
    }
    out.sort();
    Ok(Unsaved {
        paths: out,
        tracked,
        untracked,
    })
}

/// The `purlis/<sha>` branch an earlier push is STILL waiting on a pull request for — or the
/// `charter/<sha>` one a push made before the rename is waiting on, which carries on until its
/// request merges (V93j).
///
/// Advancing it is a fast-forward — each new HEAD is a descendant of the one before — so one
/// open pull request accumulates the commits instead of leaving one abandoned remote branch
/// per save. Safe because it is only ever a FIRST attempt: the caller pushes without
/// `--force`, so git itself refuses anything that is not a fast-forward.
fn open_pull_request_branch(root: &Path) -> Option<String> {
    let rec = unlanded(root)?;
    if rec.get("outcome").and_then(serde_json::Value::as_str) != Some(Outcome::Branched.word()) {
        return None;
    }
    // Held to the name `land_via_branch` mints, for the reason `is_object_name` gives: this
    // value becomes the remote ref a push writes, and a record naming `main` would make the
    // next save advance the branch the whole pull-request path exists to leave alone.
    rec.get("landed")
        .and_then(serde_json::Value::as_str)
        .filter(|name| {
            crate::names::BRANCH_PREFIX
                .strip(name)
                .is_some_and(is_object_name)
        })
        .map(str::to_owned)
}

// --------------------------------------------------------------------------------------- //
// pushing                                                                                   //
// --------------------------------------------------------------------------------------- //

/// Signatures a forge uses to say "this branch requires a pull request". Matched, never
/// interpolated, and each one observed rather than imagined (ADR 0009: charter may name a
/// cause it RECOGNISED, never one it inferred). An unmatched rejection falls through to the
/// generic "push failed" warning, which costs precision and can never mislead.
const PROTECTED_SIGNATURES: [&str; 8] = [
    "protected branch",
    "gh006",
    // A GitHub ruleset that protects the branch (GH013). Only its branch-protection rule lines,
    // never GH013 itself: GH013 also refuses a secret (push protection) or a file a ruleset
    // forbids, and neither is a protected branch.
    "changes must be made through a pull request",
    "cannot update this protected ref",
    "pre-receive hook declined",
    "required status check",
    "merge_request",
    "not allowed to push",
];

pub(crate) fn is_protected_rejection(stderr: &str) -> bool {
    let blob = stderr.to_lowercase();
    PROTECTED_SIGNATURES.iter().any(|s| blob.contains(s))
}

/// The last four lines of what git said, which is what charter repeats.
pub(crate) fn tail(run: &git::Run) -> String {
    // stderr when there IS any, exactly as Python's `p.stderr or p.stdout or ""` chooses.
    let text = if run.err.is_empty() {
        &run.out
    } else {
        &run.err
    };
    let lines: Vec<&str> = text.lines().collect();
    lines[lines.len().saturating_sub(4)..].join("\n")
}

/// Push the commit that is already on HEAD to a remote branch, and hand back a URL.
///
/// The sanctioned path for a control plane whose own repo requires pull requests. **The plane
/// root's HEAD never moves**: a push of HEAD's commit to `refs/heads/<new>` needs no checkout, no
/// branch creation and no worktree — only a different REMOTE ref for a commit that already exists.
fn land_via_branch(
    root: &Path,
    https: &str,
    helper: Option<&str>,
    head: &str,
    default_branch: &str,
    say: Sink,
) -> PushResult {
    let sha = git::run(root, &["rev-parse", "--short", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let fresh = format!(
        "{}{}",
        crate::names::BRANCH_PREFIX.write,
        if sha.is_empty() { "change" } else { &sha }
    );
    let kind = forge::request_words_of(root, root);
    let noun = kind.request_noun();
    let reuse = open_pull_request_branch(root).filter(|r| *r != fresh);
    // A reuse that did not fast-forward is not a failure to report: the fresh name has not
    // been tried yet, and naming a branch charter chose on the operator's behalf as the thing
    // that went wrong would send the reader after a problem they do not have.
    let mut attempt: Option<(String, git::Run)> = None;
    for candidate in reuse.into_iter().chain(std::iter::once(fresh.clone())) {
        let pushed = git::push_commit(
            root,
            helper,
            &[],
            https,
            head,
            &crate::worktree::name::as_ref(&candidate),
        );
        if let Ok(run) = pushed {
            let landed = run.ok();
            attempt = Some((candidate, run));
            if landed {
                break;
            }
        }
    }
    if !attempt.as_ref().is_some_and(|(_, run)| run.ok()) {
        let said = attempt
            .as_ref()
            .map(|(_, run)| tail(run))
            .unwrap_or_default();
        say(Say::Fail(format!(
            "'{default_branch}' requires a {noun}, and pushing the branch '{fresh}' also failed:"
        ).into()));
        for line in said.lines() {
            say(Say::Fail(format!("  {line}").into()));
        }
        return PushResult {
            detail: said,
            ..PushResult::of(Outcome::Stranded, default_branch)
        };
    }
    let branch = attempt.map(|(name, _)| name).unwrap_or(fresh);
    let url = compare_url(https, &branch, root);
    say(Say::Done(
        format!("'{default_branch}' requires a {noun} — pushed {branch} instead.").into(),
    ));
    if let Some(url) = &url {
        say(Say::Info(format!("  open it: {url}").into()));
    }
    say(Say::Info(
        format!(
            "  the commit is also on your local {default_branch}, one ahead of the remote. After \
         the {} merges: git -C {} pull --rebase",
            kind.request_short(),
            root.display()
        )
        .into(),
    ));
    PushResult {
        landed: Some(branch),
        url,
        ..PushResult::of(Outcome::Branched, default_branch)
    }
}

/// The deadline for every git call `save` makes that writes a commit — the commit, its unsigned
/// retry, the rebase a moved remote sends it through — and for the rebase's abort.
///
/// Not [`git::READ`]: a rebase checks out a tree, and a killed one leaves a rebase in progress
/// for the abort to clear. But not untimed either, which each of them was until
/// charter-app#242: a git that waits — on a signer, on a lock, on anything — held
/// `charter save`, and the hook that ran it, for ever. A plane's save commits a handful of
/// files and replays the few commits the remote does not have yet, so two minutes is ample
/// and still ends.
pub(crate) const WRITE: Duration = Duration::from_secs(120);

/// How the rebase onto a remote that moved ended.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Rebased {
    /// The plane's commits were replayed onto the remote's.
    Replayed,
    /// The trees conflict, in these files. Nothing moved: the replay is made off to the side.
    Conflict(Vec<String>),
    /// git did not replay the commits for a reason that is no conflict: it could not write a
    /// file, the disk is full, it refused, or it died. Carries git's own words. A rebase may
    /// or may not have started ([`rebase_in_progress`] says), so whoever undoes it asks first.
    Failed(String),
    /// git would not move onto them: it would write over a file with changes no commit has. It
    /// wrote nothing ([`would_write_over`]). Carries git's own words.
    Refused(String),
    /// Asked to sign (`--sign`), git could not write a replayed commit: the signer refused.
    /// Carries what the signer said (charter-app#267).
    Unsigned(String),
    /// Still running at its deadline, and killed.
    OutOfTime,
    /// Never started: this process runs under a chat's sandbox, which denies it writing these
    /// files the remote's commits change (qw346).
    Held(Vec<String>),
    /// Never moved: these files hold changes no commit has, such as one a save holds back
    /// (ADR 0141), and the move would write them. They are as they were.
    InTheWay(Vec<String>),
}

/// Rebase the plane root onto the commit a save's retry fetched ([`fetched_for_the_retry`]),
/// giving up at `deadline`.
///
/// **Signed exactly when the commit was** (charter-app#242). A rebase REPLAYS commits and a
/// replay is a commit, so it reads `commit.gpgsign` as the commit did. Unless the operator
/// asked for `--sign`, `-c commit.gpgsign=false` keeps it from the signer the commit was kept
/// from — the commit `save` made unsigned came back out of the rebase asking for a 1Password
/// prompt that blocks, or a signer that fails and turns a remote that merely moved into a
/// reported conflict. With `--sign` the `-c` is left off, as it is for the commit, so the
/// replay is signed the way the commit was; putting it on would hand the remote an unsigned
/// copy of a commit the operator asked to sign.
///
/// **A signer that refuses is not a conflict** (charter-app#267). Under `--sign` a replay that
/// cannot be signed stops the rebase exactly where a conflict would, with no conflict in it:
/// git says `failed to write commit object` (in the C locale the runner pins) after the
/// signer's own words, and a conflict never says that. What the signer said is kept for the
/// operator; which signer, and why, only it knows. A commit object git failed to write for
/// another reason — a full disk — would be put down to the signer too, but git's own words
/// follow the claim, so the operator reads the real cause either way.
///
/// A run with no exit code is out of time only once the deadline has passed: git killed by a
/// signal of somebody else's has no code either, and that is not charter stopping it.
///
/// **Only a conflict is called a conflict** (qw348). Every failure used to be read as one, so
/// a file git could not write, a full disk or a git that died sent the reader to settle a
/// conflict that did not exist. A conflict is a rebase that stopped with unmerged files; any
/// other failure is [`Rebased::Failed`], in git's words.
fn rebase_onto_fetched(root: &Path, onto_id: &str, sign: bool, deadline: Duration) -> Rebased {
    rebase_onto(root, onto_id, sign, deadline)
}

/// The remote's `branch` fetched for a save's retry into its remote-tracking branch, never
/// into `FETCH_HEAD`, and the commit it is at read once, as the id the rebase is run on and
/// put back from: what moves is what was fetched, whatever a ref of the plane's git directory
/// names by the time git runs. `None` where the fetch failed or brought no commit.
fn fetched_for_the_retry(root: &Path, helper: &str, https: &str, branch: &str) -> Option<String> {
    let tracking = format!("refs/remotes/origin/{branch}");
    let fetched = git::run_network(
        root,
        Some(helper),
        &[
            "fetch",
            "--no-recurse-submodules",
            "--no-write-fetch-head",
            https,
            &format!("+refs/heads/{branch}:{tracking}"),
        ],
    );
    if !fetched.is_ok_and(|run| run.ok()) {
        return None;
    }
    line_of(
        root,
        &[
            "rev-parse",
            "--verify",
            "-q",
            &format!("{tracking}^{{commit}}"),
        ],
    )
}

/// **Moves the project at `root` onto `onto` with one `reset --keep`**, which refuses rather than
/// write over unsaved work: a target brought in, a request that merged, and Resolve. Untimed: a
/// reset checks out a tree, and a killed one leaves it half-written.
///
/// Each may run with files nobody has saved, a held one among them, so where any is untracked git's
/// untracked cache is built again after it ([`remember_the_folders_again`]), as after a fetch's
/// fast-forward, which may run beside a held file. The other ways commits come in need none of
/// this: the window's Update moves only a project with nothing unsaved, and what a save brings in
/// ends in the save, which builds it again where it holds a new file.
fn move_keeping(root: &Path, onto: &str) -> Result<git::Run, git::GitUnavailable> {
    let untracked = any_untracked(root);
    let moved = git::run_untimed(root, &["reset", "-q", "--keep", onto])?;
    if untracked && moved.ok() {
        remember_the_folders_again(root);
    }
    Ok(moved)
}

/// Whether `root` has an untracked file nobody has saved, asked before a step that writes the
/// index: only what git remembers of the untracked files of a folder can go wrong by one. Where git
/// cannot say, there may be.
fn any_untracked(root: &Path) -> bool {
    status_of(root).map_or(true, |unsaved| unsaved.untracked)
}

/// Whether any file of `held` is on disk and untracked. Where git cannot say, there may be.
fn any_held_untracked(root: &Path, held: &[HeldFile]) -> bool {
    let here: Vec<&str> = held
        .iter()
        .map(|one| one.path.as_str())
        .filter(|path| std::fs::symlink_metadata(root.join(path)).is_ok())
        .collect();
    here.chunks(256).any(|part| {
        let specs: Vec<String> = part.iter().map(|path| literally(path)).collect();
        let mut args = vec!["ls-files", "-z", "--"];
        args.extend(specs.iter().map(String::as_str));
        ondisk::listed(root, &args).map_or(true, |tracked| {
            part.iter()
                .any(|path| !tracked.iter().any(|one| one == path))
        })
    })
}

/// Drops git's untracked cache at `root` and builds it again, with one full scan of the folders:
/// what follows a step that wrote the index over files nobody has saved
/// ([`git::forget_untracked_cache`] says why). The caller holds the claim.
fn remember_the_folders_again(root: &Path) {
    git::forget_untracked_cache(root, git::Tuning::here());
    let _ = git::run_status_writing_index(root, git::Tuning::here());
}

/// [`rebase_onto_fetched`], onto `onto`: the fetched commit for a save's retry, the remote-tracking
/// branch for the window's Update ([`update::update`]).
///
/// **Made off to the side** (#5855, #5824 D2): the plane's own commits are replayed with
/// `merge-tree` and `commit-tree` ([`replay`]), each keeping its author, date and message and
/// signed as the save signs, and the root then moves onto the last of them with one `reset
/// --keep`, which refuses rather than overwrite uncommitted work. Nothing at the root is ever
/// part-way: a conflict, a signer that refuses or the deadline changes nothing there, and a
/// conflict is the window's Resolve to settle in a resolve folder ([`resolvefolder`]).
fn rebase_onto(root: &Path, onto: &str, sign: bool, deadline: Duration) -> Rebased {
    let stops = sandbox_would_stop(root, onto);
    if !stops.is_empty() {
        return Rebased::Held(stops);
    }
    let started = std::time::Instant::now();
    let tip = match replay::replay(root, "HEAD", onto, sign, deadline) {
        Ok(tip) => tip,
        Err(stopped) => return stopped.into(),
    };
    let stops = sandbox_would_stop(root, &tip);
    if !stops.is_empty() {
        return Rebased::Held(stops);
    }
    match update::in_the_way(root, "HEAD", &tip) {
        Ok(files) if files.is_empty() => {}
        Ok(files) => return Rebased::InTheWay(files),
        // Nothing is moved while git cannot say what the move would write over.
        Err(why) => return Rebased::Refused(said_unread(&why)),
    }
    // One step: it checks out the tree and moves the branch, or refuses having moved nothing.
    // A run with no exit code is out of time only once the deadline has passed: git killed by a
    // signal of somebody else's has no code either.
    //
    // Bounded, unlike Resolve's move ([`resolvefolder`]'s `move_root`): this runs unattended, from
    // a save's retry in hooks and auto-save, where a filter or lock that never answers would hang
    // `purlis save` for ever (charter-app#242). A reset killed part-way is put back by `update::put_back`.
    let left = deadline.saturating_sub(started.elapsed());
    match git::run(root, &["reset", "-q", "--keep", &tip], left) {
        Ok(run) if run.ok() => Rebased::Replayed,
        Ok(run) if run.code.is_none() && started.elapsed() >= deadline => Rebased::OutOfTime,
        Ok(run) if would_write_over(&run) => Rebased::Refused(tail(&run)),
        Ok(run) => Rebased::Failed(tail(&run)),
        Err(unavailable) => Rebased::Failed(unavailable.to_string()),
    }
}

/// Whether git refused a move because it would have written over a file with changes no commit has,
/// or an untracked one. It looks at every file before it writes any, so nothing was written and
/// there is nothing to put back. **Its exit code does not say so**: a checkout that stopped at a
/// file it may not write exits with one too, having written the files before it.
///
/// Read by git's English words, which every call has (`worktree::git`, #5886).
fn would_write_over(run: &git::Run) -> bool {
    run.code.is_some()
        && !run.ok()
        && [
            "not uptodate. Cannot merge",
            "would be overwritten",
            "would be removed by merge",
            "would lose untracked files",
        ]
        .iter()
        .any(|words| run.err.contains(words))
}

/// **The one mapping of a replay that stopped** (#5886): each way it stops is the save's own.
impl From<replay::Unreplayed> for Rebased {
    fn from(stopped: replay::Unreplayed) -> Self {
        match stopped {
            replay::Unreplayed::Conflict(files) => Rebased::Conflict(files),
            replay::Unreplayed::Unsigned(signer) => Rebased::Unsigned(signer),
            replay::Unreplayed::OutOfTime => Rebased::OutOfTime,
            replay::Unreplayed::Failed(said) => Rebased::Failed(said),
        }
    }
}

/// Whether git has a rebase stopped part-way in the repository at `root`: the one thing
/// `git rebase --abort` undoes. Asked before every abort: where no rebase started, the abort
/// itself fails, and its failure used to be all that was done about a tree the failed checkout
/// had left half-written (qw348).
fn rebase_in_progress(root: &Path) -> bool {
    let git_dir = git_dir_of(root);
    git_dir.join("rebase-merge").is_dir() || git_dir.join("rebase-apply").is_dir()
}

/// The `-c` that decides signing for one git command, beating the operator's own
/// `commit.gpgsign` either way: a save that is not asked to sign never runs a signer, and one
/// that is — `--sign`, or `[plane] sign = true` (ADR 0051) — is signed whatever the machine's
/// default says.
pub(crate) fn gpgsign(sign: bool) -> &'static str {
    if sign {
        "commit.gpgsign=true"
    } else {
        "commit.gpgsign=false"
    }
}

/// What git's sequencer says when it cannot write a replayed commit — under `--sign`, because
/// the signer refused. `sequencer.c`'s own message, read in the C locale.
const UNWRITTEN: &str = "failed to write commit object";

/// The signer's words out of a rebase that stopped on it: everything git printed before
/// [`UNWRITTEN`], without its progress, its hints or its `error: ` prefixes.
///
/// git prints `Rebasing (1/1)` with a carriage return and no newline, so the line the signer's
/// error lands on starts with it; a line is read from its last `\r`.
pub(crate) fn signer_said(err: &str) -> String {
    let before = err.split(UNWRITTEN).next().unwrap_or_default();
    let said: Vec<&str> = before
        .lines()
        .map(|line| line.rsplit('\r').next().unwrap_or_default().trim())
        .map(|line| line.strip_prefix("error: ").unwrap_or(line))
        .filter(|line| !line.is_empty() && !line.starts_with("hint:") && *line != "error:")
        .collect();
    if said.is_empty() {
        "the signer gave no reason".to_string()
    } else {
        said.join(" ")
    }
}

/// Why the remote's commits wait where the project has `files` that no commit has, as a clause.
pub(crate) fn said_in_the_way(files: &[String]) -> String {
    format!(
        "the remote's commits change {}, which {} changes here that are not saved",
        update::named(files),
        plural(files.len(), "has", "have"),
    )
}

/// The held files that commits wait for ([`held_among`]).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct WaitsFor {
    pub files: Vec<String>,
    /// Whether the commits change none of them, only files that wait with them: the old name of
    /// one that was moved, or its memory's index.
    pub beside: bool,
}

impl WaitsFor {
    pub fn is_empty(&self) -> bool {
        self.files.is_empty()
    }
}

/// Why the remote's commits and this project's pushes wait on held files, as a clause: the
/// standing's block and a save's own words.
pub(crate) fn said_waits_on(waits_for: &WaitsFor) -> String {
    let held = &waits_for.files;
    format!(
        "the remote's commits change {}{}, which {} held back here, so they wait, and so does \
         every push from here. Settle {}, then save again",
        if waits_for.beside {
            "a file that waits with "
        } else {
            ""
        },
        update::named(held),
        plural(held.len(), "is", "are"),
        plural(held.len(), "the file", "the files"),
    )
}

/// Those of what `holding` holds back that wait where `files` change: the held files among
/// them, or, where none is, those a changed file waits with, such as a memory's index.
fn held_among(holding: &blockedby::Holding, files: &[String]) -> WaitsFor {
    let those = |waits: &dyn Fn(&HeldFile) -> bool| -> Vec<String> {
        let waiting = holding.files.iter().filter(|one| waits(one));
        waiting.map(|one| one.path.clone()).collect()
    };
    let own = those(&|one| files.contains(&one.path));
    if !own.is_empty() {
        return WaitsFor {
            files: own,
            beside: false,
        };
    }
    let with = those(&|one| files.iter().any(|path| holding.waits_with(one, path)));
    WaitsFor {
        beside: !with.is_empty(),
        files: with,
    }
}

/// [`held_among`], asked of the tree at `root` as it is now: empty too where git cannot say what
/// is unsaved.
fn held_now_among(root: &Path, files: &[String]) -> WaitsFor {
    changed_paths(root).map_or_else(
        |_| WaitsFor::default(),
        |changed| {
            held_among(
                &blockedby::holding(root, &changed, Chosen::default()),
                files,
            )
        },
    )
}

/// [`not_brought_in`], where git could not say what is unsaved here (`why`): the remote's commits
/// are never moved onto over what nobody can name.
fn unread_so_not_brought_in(
    root: &Path,
    branch: &str,
    head: &str,
    why: &str,
    say: Sink,
) -> PushResult {
    not_brought_in(
        root,
        branch,
        head,
        format!(
            "the remote's commits were not brought in: {}",
            said_unread(why)
        ),
        "Nothing was changed or pushed. `purlis save` tries again.",
        say,
    )
}

/// What a push ends as when the remote's commits past here change `files`, which no commit has.
/// **Not recorded where they are held back**: the standing reads that block from what is true
/// now, so it is gone the moment the file is settled.
fn left_waiting(root: &Path, branch: &str, head: &str, files: &[String], say: Sink) -> PushResult {
    let held = held_now_among(root, files);
    if held.is_empty() {
        let detail = said_in_the_way(files);
        say(Say::Warn(
            format!("Committed locally, but {detail}.").into(),
        ));
        say(Say::Info(IN_THE_WAY_NEXT.into()));
        return record_push(
            root,
            PushResult {
                detail,
                ..PushResult::of(Outcome::Failed, branch)
            },
            head,
        );
    }
    let detail = said_waits_on(&held);
    say(Say::Warn(format!("Not pushed: {detail}.").into()));
    PushResult {
        detail,
        ..PushResult::of(Outcome::Blocked, branch)
    }
}

/// What [`said_in_the_way`] is followed by.
const IN_THE_WAY_NEXT: &str = "  They wait, and nothing was pushed. Save those changes, or move \
     what is in the way, then save again.";

/// Replays the project's own commits onto `onto_id`, the remote's `branch` as fetched. `None`
/// once they are; otherwise how it stopped: said, recorded as a push that did not land, and
/// nothing here changed. `head` is the commit they end at. What a push that met a moved remote
/// does, and what a save that brings the remote in does before it pushes.
fn replayed_onto(
    root: &Path,
    branch: &str,
    head: &str,
    onto_id: &str,
    sign: bool,
    deadline: Duration,
    say: Sink,
) -> Option<PushResult> {
    // Known before anything starts: what is unsaved is never written over, so where git
    // cannot say what it is, nothing is replayed.
    let unsaved = match changed_paths(root) {
        Ok(unsaved) => unsaved,
        Err(why) => {
            return Some(unread_so_not_brought_in(root, branch, head, &why, say));
        }
    };
    match rebase_onto_fetched(root, onto_id, sign, deadline) {
        Rebased::Replayed => None,
        Rebased::Conflict(conflicts) => {
            // Nothing was started at the root: the replay was made off to the side.
            say(Say::Warn(
                "Committed locally, not pushed: the remote changed the same lines. Press \
                 Resolve in the Saving view to settle it in a resolve folder beside the \
                 project."
                    .into(),
            ));
            let detail = if conflicts.is_empty() {
                String::new()
            } else {
                format!(
                    "the remote changed the same lines in: {}",
                    conflicts.join(", ")
                )
            };
            Some(record_push(
                root,
                PushResult {
                    detail,
                    conflicts,
                    ..PushResult::of(Outcome::Conflict, branch)
                },
                head,
            ))
        }
        Rebased::Unsigned(signer) => {
            // Stopped, not retried unsigned as the commit is: the commit stays on this
            // laptop, where re-signing it is the operator's to do, while a push is
            // public and final. The remote never gets an unsigned copy of a commit the
            // operator asked to sign.
            Some(rebase_undone(
                root,
                branch,
                head,
                onto_id,
                &unsaved,
                format!("the rebase could not sign the replayed commit: {signer}"),
                "Nothing was pushed, so nothing unsigned reached the remote. Fix the \
                 signer, then rebase onto the remote and push by hand.",
                say,
            ))
        }
        Rebased::Refused(said) => {
            // git wrote nothing, so nothing is put back: the file it named holds the
            // only copy of what is in it.
            Some(not_brought_in(
                root,
                branch,
                head,
                format!("the rebase onto the remote did not go through: {said}"),
                "Nothing was pushed. Settle what git names, then `purlis save`.",
                say,
            ))
        }
        Rebased::Failed(said) => {
            // Not a conflict, and not called one (qw348): git's own words say what
            // stopped it. Whatever the failed checkout wrote is put back.
            // git refusing purlis's own call is purlis's fault, not a rebase that
            // failed (#7627).
            let refused = said.starts_with(bringin::REFUSED_BY_GIT);
            Some(rebase_undone(
                root,
                branch,
                head,
                onto_id,
                &unsaved,
                if refused {
                    said
                } else {
                    format!("the rebase onto the remote did not go through: {said}")
                },
                if refused {
                    "Nothing was pushed. There is nothing in your project to settle: \
                     report this with `purlis report bug`, or update purlis."
                } else {
                    "Nothing was pushed. Settle what git names, then `purlis save`."
                },
                say,
            ))
        }
        Rebased::Held(files) => {
            // Nothing was started, so there is nothing to undo. Recorded as failed,
            // not blocked: the window's own save runs under no sandbox and lands it.
            let detail = said_sandbox_stops(&files);
            say(Say::Warn(
                format!("Committed locally, but {detail}.").into(),
            ));
            say(Say::Info(
                "  Nothing was rebased or pushed. The window's save brings the remote's \
                 commits in and pushes this one, or the person runs `purlis save` in \
                 their own terminal."
                    .into(),
            ));
            Some(record_push(
                root,
                PushResult {
                    detail,
                    ..PushResult::of(Outcome::Failed, branch)
                },
                head,
            ))
        }
        Rebased::InTheWay(files) => {
            // Nothing was moved, so there is nothing to undo.
            let detail = said_in_the_way(&files);
            say(Say::Warn(
                format!("Committed locally, but {detail}.").into(),
            ));
            say(Say::Info(IN_THE_WAY_NEXT.into()));
            Some(record_push(
                root,
                PushResult {
                    detail,
                    ..PushResult::of(Outcome::Failed, branch)
                },
                head,
            ))
        }
        Rebased::OutOfTime => {
            // Not a conflict, and not called one: nothing says the trees disagree,
            // only that git did not finish. The push that started this is what failed
            // to land.
            Some(rebase_undone(
                root,
                branch,
                head,
                onto_id,
                &unsaved,
                format!(
                    "the rebase onto the remote did not finish within {} seconds, so \
                     purlis stopped it",
                    deadline.as_secs()
                ),
                "Rebase by hand, then `purlis save`.",
                say,
            ))
        }
    }
}

/// A rebase that stopped for a reason other than a conflict, undone: aborted, the operator
/// told `detail` and what to do `next`, and recorded as `failed` with that detail — the
/// commit is on this laptop only.
#[allow(clippy::too_many_arguments)]
fn rebase_undone(
    root: &Path,
    branch: &str,
    head: &str,
    onto_id: &str,
    unsaved: &[String],
    detail: String,
    next: &str,
    say: Sink,
) -> PushResult {
    // The save's own commit is HEAD: put back to it, but for what was not saved when the replay
    // began, which is what the save holds back and anything written since.
    let detail = match update::put_back(root, head, onto_id, unsaved) {
        Ok(()) => detail,
        Err(left) => format!("{detail}; {}", update::said_not_put_back(&left)),
    };
    not_brought_in(root, branch, head, detail, next, say)
}

/// The remote's commits did not come in, and the project is as it was: the person told `detail`
/// and what to do `next`, and the push recorded as `failed` with that detail.
fn not_brought_in(
    root: &Path,
    branch: &str,
    head: &str,
    detail: String,
    next: &str,
    say: Sink,
) -> PushResult {
    say(Say::Warn(
        format!("Committed locally, but {detail}.").into(),
    ));
    say(Say::Info(format!("  {next}").into()));
    record_push(
        root,
        PushResult {
            detail,
            ..PushResult::of(Outcome::Failed, branch)
        },
        head,
    )
}

/// The journal's and the push record's words for a save's push the secret scan refused —
/// matched whole, never searched for.
pub const PUSH_SECRET_REFUSED: &str = "a secret-shaped value in a commit the push would send";

/// Why a save's push to an origin that could not be asked what it has is refused, `sent`
/// commits being more than the `most` read for such a remote. A save already asks origin at its
/// https address with the plane's credential, so what it needs is origin reached and asked.
fn origin_unasked(sent: usize, most: usize) -> String {
    format!(
        "origin could not be asked which commits it already has, so this push would send \
         {sent} commits that purlis would have to read, more than the {most} it reads for a \
         remote it cannot ask. Nothing was pushed. Check that this machine can reach origin and \
         that its forge's sign-in is current, then `purlis save` again"
    )
}

/// **What a save's own push would send, scanned before it is sent** (SQ-7), or `None` when the
/// push may go on. Pushes purlis makes run git with no hooks, so the `pre-push` scan a chat's
/// push gets never runs for them: a commit made by hand in the plane, then pushed by a save,
/// was published unscanned.
///
/// The scan is [`crate::diffscan::pushed`]'s, over HEAD as `branch` on `origin` (at `url`),
/// past what origin itself says it has, asked of it now with the credential a fetch of the
/// plane gets ([`crate::diffscan::remote_has`]); where it cannot be asked, the whole history,
/// up to [`crate::diffscan::UNASKED_AT_MOST`] commits. **It refuses on a credential only**: the
/// save's own scan lets personal data through, as a plane's memory names people, so a push
/// does not refuse what the save just committed. A scan git could not answer refuses too (fail
/// closed), and says why. Refused, nothing is pushed, the findings are said masked, and the
/// outcome is recorded as `blocked`, with [`PUSH_SECRET_REFUSED`] for a finding.
fn refused_push(root: &Path, branch: &str, url: &str, head: &str, say: Sink) -> Option<PushResult> {
    // What origin has is what it says it has, every branch and tag: so the remote's side of the
    // one ref is left as nothing.
    let theirs = "0".repeat(head.len().max(40));
    let updates = format!("HEAD {head} refs/heads/{branch} {theirs}\n");
    let forge = crate::gitpolicy::forge_for(root, root)
        .unwrap_or_else(|| Forge::default_of(forge::DEFAULT_KIND));
    let helper = forge::gitcredential::helper_for_fetch(&forge, root).ok();
    let scanned = match crate::diffscan::remote_has(root, helper.as_deref(), url) {
        Some(known) => crate::diffscan::pushed_knowing(root, &updates, &known),
        None => crate::diffscan::pushed_without_asking_saying(root, &updates, origin_unasked),
    };
    let refused: Vec<crate::diffscan::Finding> = match scanned {
        Ok(scan) => scan
            .refused
            .into_iter()
            .filter(|finding| !secretshape::is_personal(finding.rule))
            .collect(),
        Err(why) => {
            let detail = format!("purlis could not scan what the push would send: {why}");
            say(Say::Fail(format!("Not pushed — {detail}").into()));
            return Some(record_push(
                root,
                PushResult {
                    detail,
                    ..PushResult::of(Outcome::Blocked, branch)
                },
                head,
            ));
        }
    };
    if refused.is_empty() {
        return None;
    }
    say(Say::Fail(
        "Not pushed — a commit the push would send holds what looks like a secret:".into(),
    ));
    for finding in refused.iter().take(20) {
        say(Say::Fail(
            format!(
                "  {}",
                shown::readable(&crate::diffscan::one_line(finding), shown::DISPLAY_LIMIT)
            )
            .into(),
        ));
    }
    if refused.len() > 20 {
        say(Say::Fail(
            format!("  … and {} more", refused.len() - 20).into(),
        ));
    }
    say(Say::Info(
        "It is committed on this machine only. Take it out of that commit's history (amend it, \
         or rebase and edit the commit that added it), revoke it if it is a live credential, \
         then `purlis save`. Secrets belong in the vault (`purlis persona secret set`)."
            .into(),
    ));
    Some(record_push(
        root,
        PushResult {
            detail: PUSH_SECRET_REFUSED.into(),
            ..PushResult::of(Outcome::Blocked, branch)
        },
        head,
    ))
}

/// [`prsave::push`], after [`refused_push`]'s scan of what it would send, where the plane has an
/// origin to push to at all.
fn push_for_a_request(
    root: &Path,
    plane: &crate::planesave::Plane,
    sign: bool,
    caller: &forge::Caller,
    say: Sink,
) -> PushResult {
    if let Some(url) = origin_https(root) {
        let head = git::run(root, &["rev-parse", "HEAD"], git::READ)
            .map(|r| r.line().trim().to_string())
            .unwrap_or_default();
        if let Some(refused) = refused_push(root, "", &url, &head, say) {
            return said_if_unrecorded(refused, say);
        }
    }
    prsave::push(root, plane, sign, caller, say)
}

/// What a save the app makes for a chat says where it was asked to sign, by `--sign` or by
/// `[plane] sign`: it is left unsigned.
pub const SIGN_LEFT_FOR_A_CHAT: &str = "This save is left unsigned: purlis does not sign a save it \
     makes for a chat. The person signs a save by saving from the window, or with \
     `purlis save --sign` in their own terminal.";

/// What a save the app makes for a chat says when the remote moved: what brings it in.
pub const MOVED_FOR_A_CHAT: &str = "Run `purlis worktree update` to bring them in, then \
     `purlis save` to push this commit.";

/// What a save the app makes for a chat says in a project that saves through a request.
pub const REQUEST_FOR_A_CHAT: &str = "Committed, not pushed: this project saves through a pull \
     request, and opening or settling one may bring the remote's commits in, which purlis does \
     only for the person. The window's save pushes it.";

/// Push the plane root's HEAD to its own branch on origin — **the one pusher**.
///
/// **The branch is never predicted.** Nothing here asks the forge whether the branch is
/// protected before committing: charter cannot know that without a network call it has no
/// business making from a hook, and guessing it from the branch name is the unearned diagnosis
/// ADR 0009 forbids. The rejection IS the evidence, and it arrives only after the commit
/// exists — so the commit is made, and the OUTCOME is what gets reported honestly.
///
/// `sign` is the `--sign` the commit was made under: a remote that moved sends HEAD through a
/// rebase, and the commit it replays is signed exactly when the commit was.
///
/// `target` is the branch to advance: `[plane] branch`, or `None` for the one HEAD is on.
pub fn push_head(root: &Path, target: Option<&str>, sign: bool, say: Sink) -> PushResult {
    let res = push_head_within(root, target, sign, TheirCommits::BroughtIn, WRITE, say);
    said_if_unrecorded(res, say)
}

/// What a push does with the commits of a remote that moved under it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TheirCommits {
    /// Fetched and rebased onto, then the push is tried again: every save but a chat's.
    BroughtIn,
    /// Left on the remote, and the commit here: a save the app makes for a chat brings nothing
    /// of the remote's into the project. The chat's `purlis worktree update` does, as judged
    /// for that chat, and the next save pushes.
    LeftThere,
}

/// Whether a save brings the remote's commits in between its commit and its push (ADR 0141).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pulls {
    /// Only where its push meets a remote that moved: auto-save, and a bare `purlis save`.
    No,
    /// Where it pushes to the target branch: the window's Save button. A remote that cannot be
    /// asked is said, and the push still tries.
    WithThePush,
    /// Always, whatever the mode: `purlis save --pull`.
    Asked,
}

/// [`push_head`] for a save the app makes for a chat: a remote that moved is not brought in.
fn push_head_for_a_chat(root: &Path, target: Option<&str>, sign: bool, say: Sink) -> PushResult {
    let res = push_head_within(root, target, sign, TheirCommits::LeftThere, WRITE, say);
    said_if_unrecorded(res, say)
}

/// [`push_head`], with the rebase given `deadline` rather than [`WRITE`] — so a test can drive
/// a rebase that runs out of time without waiting out the real one.
fn push_head_within(
    root: &Path,
    target: Option<&str>,
    sign: bool,
    incoming: TheirCommits,
    deadline: Duration,
    say: Sink,
) -> PushResult {
    if let Err(why) = git_files_refused(root) {
        say(Say::Warn(format!("Not pushed: {why}.").into()));
        return PushResult {
            detail: why,
            ..PushResult::of(Outcome::Blocked, target.unwrap_or_default())
        };
    }
    let branch = match target {
        Some(target) => target.to_string(),
        None => git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
            .map(|r| r.line().trim().to_string())
            .unwrap_or_default(),
    };
    let mut head = git::run(root, &["rev-parse", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    let Some(https) = origin_https(root) else {
        say(Say::Warn(
            "origin isn't on a forge purlis knows (gitlab.com/github.com/…) — committed \
             locally; push manually."
                .into(),
        ));
        // Returned UNRECORDED, deliberately. `unreachable` is the one outcome `doctor` never
        // reports — a plane with no origin charter knows has a CONFIGURATION to fix, not a
        // commit to rescue — so writing it could only ever DESTROY a real notice, and it did.
        return PushResult::of(Outcome::Unreachable, &branch);
    };
    if let Some(refused) = refused_push(root, &branch, &https, &head, say) {
        return refused;
    }
    // The forge of the plane's OWN origin, and its CLI's helper by absolute path. One
    // credential per forge: a GitHub-hosted plane authenticates with `gh`, never with
    // whichever helper happens to be first in the operator's config.
    // `origin_https` answered, so the host IS one this plane manages and `forge_for` resolves
    // it; the fallback is here so a future divergence between the two cannot panic a push.
    let forge = crate::gitpolicy::forge_for(root, root)
        .unwrap_or_else(|| Forge::default_of(forge::DEFAULT_KIND));
    // The window's own sign-in goes only to the remote recorded for this plane (#752).
    let helper = match forge::gitcredential::helper_for_push(&forge, root, &https) {
        Ok(helper) => helper,
        Err(why) => {
            say(Say::Warn(
                format!("Committed, but not pushed: {why}.").into(),
            ));
            return PushResult {
                detail: why.to_string(),
                ..PushResult::of(Outcome::Blocked, &branch)
            };
        }
    };
    let cli = forge.kind.cli();
    // The full ref, asked for: `--abbrev-ref` answers `heads/main` where a tag is called `main`. A
    // detached HEAD has none to say, and `HEAD` is left to fail, never to make a remote branch.
    let to = match target {
        Some(target) if target.starts_with("refs/heads/") => target.to_owned(),
        Some(target) => crate::worktree::name::as_ref(target),
        None => git::run(root, &["symbolic-ref", "--quiet", "HEAD"], git::READ)
            .ok()
            .filter(|run| run.ok() && run.line().starts_with("refs/heads/"))
            .map_or_else(|| "HEAD".to_owned(), |run| run.line().trim().to_owned()),
    };
    // A push for a chat is never signed, whatever `push.gpgSign` says: the person's key signs
    // only what the person pushes.
    let options: &[&str] = match incoming {
        TheirCommits::LeftThere => &["--no-signed"],
        TheirCommits::BroughtIn => &[],
    };
    // The commit scanned, by its id: one landing since sends nothing unscanned.
    let push = |root: &Path, head: &str| {
        git::push_commit(root, Some(helper.as_str()), options, &https, head, &to)
    };

    let mut run = match push(root, &head) {
        Ok(run) => run,
        Err(unavailable) => {
            say(Say::Warn(
                format!("Committed, but the {cli} push failed:").into(),
            ));
            say(Say::Warn(format!("  {unavailable}").into()));
            say(Say::Info(format!("Check `{cli} auth status`.").into()));
            return record_push(
                root,
                PushResult {
                    detail: unavailable.to_string(),
                    ..PushResult::of(Outcome::Failed, &branch)
                },
                &head,
            );
        }
    };
    let said = |run: &git::Run| {
        if run.err.is_empty() {
            run.out.clone()
        } else {
            run.err.clone()
        }
    };
    if !run.ok() && is_protected_rejection(&said(&run)) {
        // Asked BEFORE the non-fast-forward retry, and the ordering is load-bearing: git
        // prints its own `! [remote rejected]` line above a server-side hook decline, so the
        // word "rejected" in the retry test below matches a protected branch too. Measured
        // against a real bare remote with a pre-receive hook refusing `refs/heads/main`:
        // taking the retry first fetched an unreachable origin, so the rebase had nothing to
        // go onto and the outcome was recorded as `conflict` — the pull-request path
        // never reached and charter telling the operator to resolve a conflict that did not
        // exist.
        return record_push(
            root,
            land_via_branch(root, &https, Some(helper.as_str()), &head, &branch, say),
            &head,
        );
    }
    let moved = ["fetch first", "non-fast-forward", "rejected"];
    if !run.ok()
        && moved.iter().any(|s| run.err.contains(*s))
        && incoming == TheirCommits::LeftThere
    {
        say(Say::Warn(
            "Committed locally, but not pushed: the remote has commits this project does not."
                .into(),
        ));
        say(Say::Info(MOVED_FOR_A_CHAT.into()));
        return record_push(
            root,
            PushResult {
                detail: format!("the remote has commits this project does not. {MOVED_FOR_A_CHAT}"),
                ..PushResult::of(Outcome::Failed, &branch)
            },
            &head,
        );
    }
    if !run.ok() && moved.iter().any(|s| run.err.contains(*s)) {
        say(Say::Info(
            "remote moved — fetching + rebasing, then retrying …".into(),
        ));
        match fetched_for_the_retry(root, &helper, &https, &branch) {
            None => {
                // A failed fetch leaves no commit to rebase onto, so rebasing anyway fails for
                // a reason that has nothing to do with a conflict. Calling that `conflict` would
                // send the reader to resolve one that does not exist while the real answer — the
                // push failure below, in git's own words — is discarded.
                say(Say::Warn(
                    "Could not reach origin to fetch, so the retry was skipped.".into(),
                ));
            }
            Some(onto_id) => {
                // Up to the first commit that changes a file held back here (ADR 0141).
                let reach = match update::reach(root, &onto_id) {
                    Ok(reach) => reach,
                    Err(why) => return unread_so_not_brought_in(root, &branch, &head, &why, say),
                };
                if let Some(to) = &reach.to
                    && let Some(stopped) =
                        replayed_onto(root, &branch, &head, to, sign, deadline, say)
                {
                    return stopped;
                }
                // The rebase rewrote it, so the commit the record names is a different one now.
                head = git::run(root, &["rev-parse", "HEAD"], git::READ)
                    .map(|r| r.line().trim().to_string())
                    .unwrap_or_default();
                if !reach.waits_for.is_empty() {
                    if reach.to.is_some() {
                        forget_replayed_push(root);
                    }
                    return left_waiting(root, &branch, &head, &reach.waits_for, say);
                }
                match push(root, &head) {
                    Ok(again) => run = again,
                    Err(_) => {
                        return record_push(root, PushResult::of(Outcome::Failed, &branch), &head);
                    }
                }
            }
        }
    }
    if run.ok() {
        // Keep the tracking ref in step, as Python does, so the next status is not one behind.
        let _ = git::run(
            root,
            &[
                "update-ref",
                &format!("refs/remotes/origin/{branch}"),
                "HEAD",
            ],
            git::READ,
        );
        say(Say::Done(
            format!("Pushed {branch} via {cli} (HTTPS token — no SSH, no 1Password).").into(),
        ));
        return record_push(root, PushResult::of(Outcome::Pushed, &branch), &head);
    }
    if is_protected_rejection(&said(&run)) {
        // Not redundant with the identical check above the retry: the FIRST push can fail
        // plain non-fast-forward, and the SECOND — after a rebase that succeeded — is the one
        // the protected branch refuses. Same policy, reached from the other side.
        return record_push(
            root,
            land_via_branch(root, &https, Some(helper.as_str()), &head, &branch, say),
            &head,
        );
    }
    let detail = tail(&run);
    say(Say::Warn(
        format!("Committed, but the {cli} push failed:").into(),
    ));
    for line in detail.lines() {
        say(Say::Warn(format!("  {line}").into()));
    }
    say(Say::Info(format!("Check `{cli} auth status`.").into()));
    record_push(
        root,
        PushResult {
            detail,
            ..PushResult::of(Outcome::Failed, &branch)
        },
        &head,
    )
}

// --------------------------------------------------------------------------------------- //
// staging                                                                                   //
// --------------------------------------------------------------------------------------- //

/// Pathspecs that name the whole repository rather than a path inside it. `git add .` run with
/// `-C <root>` is `git add -A` wearing a different spelling, and `:/` says so outright.
const WHOLE_TREE_PATHSPECS: [&str; 4] = [".", "./", ":/", ":/:"];

/// Flags that, with NO pathspec, make git operate on the whole tree instead of on nothing.
/// `-u` is here with `-A`: it stages only tracked modifications, which is precisely the
/// operator's mid-edit `charter.toml`.
const WHOLE_TREE_FLAGS: [&str; 5] = ["-A", "--all", "--no-ignore-removal", "-u", "--update"];

/// **What a save never stages** ([`save_stages`]): every level's local skills (ADR 0099 §1,
/// #2767; a persona's, #3124), spelled by the one level rule ([`purlis_skills::local_globs`]),
/// and the lockfile of the skills installed there (ADR 0100 §2, #2773), whatever the plane's
/// `.gitignore` says, since `skills.local/` is this machine's own and a plane whose `.gitignore`
/// lost its line would otherwise commit it to the team; a Try it's throwaway pieces (#2772),
/// which last as long as their chats; a resolve folder ([`resolvefolder`]); and the list of the
/// files held back.
pub fn never_staged() -> Vec<String> {
    purlis_skills::local_globs()
        .iter()
        .map(|dir| format!(":(exclude,glob){dir}/**"))
        .chain([
            ":(exclude,literal)skills.local.lock".to_owned(),
            ":(exclude,glob)workspaces/.throwaway/**".to_owned(),
        ])
        // A resolve folder (#5824 F7) and the list of files held back, under each spelling of the
        // state folder, where `.gitignore` does not already keep them out.
        .chain(crate::names::STATE_DIR.spellings().flat_map(|state| {
            ["resolve", heldbefore::FILE].map(|kept| format!(":(exclude,literal){state}/{kept}"))
        }))
        .collect()
}

/// **What a plane save stages**: the whole tree, but what is [`never_staged`].
pub fn save_stages() -> Vec<String> {
    ["add", "-A", "--", "."]
        .into_iter()
        .map(str::to_owned)
        .chain(never_staged())
        .collect()
}

/// Would `add_cmd` stage EVERYTHING under the root it is run in?
///
/// The property that makes a call dangerous is not which command issued it — it is that it
/// sweeps up files the caller never named and, from another working tree, cannot see. So the
/// worktree refusal is keyed on this rather than on `charter save`, and the next caller to copy
/// that shape inherits the guard.
///
/// **With no pathspec, the flags decide, and a bare `--` bounds nothing.** Measured against git
/// on a repo with one edited tracked file and one untracked file: `git add` and `git add --`
/// stage nothing, `git add -A` and `git add -A --` stage both, `git add -u` stages the tracked
/// edit. The first draft treated `["add", "-A", "--"]` as scoped, and it stages the whole tree.
pub fn stages_the_whole_tree(add_cmd: &[&str]) -> bool {
    let args = &add_cmd[1.min(add_cmd.len())..];
    let (flags, paths): (Vec<&str>, Vec<&str>) = match args.iter().position(|a| *a == "--") {
        // Everything past the separator is a pathspec, even one that starts with a dash: a
        // file really can be called `-A`, and past `--` git stages that file rather than
        // reading the flag.
        Some(i) => (args[..i].to_vec(), args[i + 1..].to_vec()),
        None => (
            args.to_vec(),
            args.iter()
                .copied()
                .filter(|a| !a.starts_with('-'))
                .collect(),
        ),
    };
    if !paths.is_empty() {
        // `any`, not `all`: measured, `git add -- . u.txt` stages the whole tree. One
        // whole-tree spelling anywhere in the list widens the call, and the named paths beside
        // it change nothing.
        return paths.iter().any(|p| WHOLE_TREE_PATHSPECS.contains(p));
    }
    flags.iter().any(|f| WHOLE_TREE_FLAGS.contains(f))
}

/// The linked worktree of `plane`'s repository that `start` stands in, else `None`.
///
/// A plane and a working tree are not the same object. The PLANE is identity and
/// machine-local state; the TREE is committed content on a branch. `save` commits, so an
/// unbounded stage typed in a worktree would commit the plane's clone — the operator's
/// half-finished files under the agent's message — and none of the agent's own work.
pub fn tree_of(plane: &Path, start: &Path) -> Option<PathBuf> {
    let here = start.canonicalize().ok()?;
    let target = plane.canonicalize().ok()?;
    here.ancestors()
        .find(|d| crate::plane::main_worktree_of(d).as_deref() == Some(target.as_path()))
        .map(Path::to_path_buf)
}

/// The plane nested inside `plane`'s `workspaces/` that `start` stands in, else `None`.
///
/// [`tree_of`]'s sibling and deliberately a SECOND route rather than a widening of it: a
/// linked worktree is marked by a `.git` file, and a nested plane is a different repository
/// with a real `.git` directory that happens to carry a tracked `charter.toml` — which every
/// clone of a plane does. `charter clone` puts clones at `workspaces/<ws>/<repo>`, and charter
/// dogfoods on a clone of itself, so this is an everyday layout rather than an exotic one.
///
/// Root-relative, exactly like [`tree_of`], and that is what makes `$CHARTER_ROOT` work: with
/// the plane being committed set to the one the caller stands in, this answers `None` and the
/// operator gets what they explicitly asked for.
pub fn nested_plane_in(plane: &Path, start: &Path) -> Option<PathBuf> {
    let here = start.canonicalize().ok()?;
    let target = plane.canonicalize().ok()?;
    let marked = here.ancestors().find(|d| crate::names::has_manifest(d))?;
    let inner = crate::plane::plane_of(marked);
    // The chain is WALKED rather than shortcut through `outermost`: in a plane inside a plane
    // inside a plane, under `$CHARTER_ROOT=<the middle one>`, the outermost is not the tree
    // being committed, yet standing in the leaf still commits a tree the caller is not in.
    let mut cur = inner.clone();
    loop {
        let outer = crate::plane::enclosing(&cur)?;
        if outer == target {
            return Some(inner);
        }
        cur = outer;
    }
}

// --------------------------------------------------------------------------------------- //
// the command                                                                               //
// --------------------------------------------------------------------------------------- //

/// What `charter save` was asked for.
pub struct Request<'a> {
    pub root: &'a Path,
    /// The commit message, or `None` for `charter save: N file(s)`.
    pub message: Option<&'a str>,
    /// Sign the commit. Off by default so a signer prompt can never hang an agent.
    pub sign: bool,
    /// Commit only; do not push.
    pub no_push: bool,
    /// Where the operator is standing — what the two refusals below are about.
    pub cwd: &'a Path,
    /// The agent run this save is for, when a chat's `charter save` asked for it: its trailers
    /// go on the commit (GL-8, V67). `None` for every save the operator or the app made.
    pub provenance: Option<&'a crate::provenance::Provenance>,
    /// The app saves for a chat that left the project's git to it: the save commits and pushes
    /// what the chat made, and brings nothing of the remote's in. A remote that moved, and a
    /// project that saves through a request, leave the commit here for the chat's
    /// `purlis worktree update` or the person's own save.
    pub for_a_chat: bool,
}

/// `charter save`: [`save_as`] started from the command line.
pub fn save(request: &Request, say: Sink) -> u8 {
    save_as(request, Trigger::Cli, say)
}

/// The planes a save — or a fetch — is running in, in this process, so a second one waits its
/// turn in words rather than racing the first for git's index lock (charter-app#294, #296).
static RUNNING: std::sync::LazyLock<std::sync::Mutex<std::collections::HashSet<PathBuf>>> =
    std::sync::LazyLock::new(|| std::sync::Mutex::new(std::collections::HashSet::new()));

/// The file in a repository's git directory whose lock a save or a fetch of it holds, so that
/// two processes never run one at once (#2002): the window, `purlis save` in a terminal and
/// the session host's auto-save are three.
pub const SAVE_LOCK: &str = "purlis-save.lock";

/// A save or a fetch running in one plane, for as long as it is held: in this process, and,
/// where the plane is a repository, against every other process too ([`SAVE_LOCK`]).
#[derive(Debug)]
pub struct Claim {
    root: PathBuf,
    /// The repository's lock this claim shares in this process, while it is held.
    across: Option<PathBuf>,
}

/// The [`SAVE_LOCK`]s this process holds, by the git directory, with how many claims share
/// each (#2002). The lock is between processes: within one, a claim's rule is [`RUNNING`]'s, as
/// it was before there was a lock, so two claims of one repository under two spellings (a
/// nested one, reaching it through a link) share the lock rather than refuse each other.
static ACROSS: std::sync::LazyLock<
    std::sync::Mutex<std::collections::HashMap<PathBuf, (usize, crate::filelock::Held)>>,
> = std::sync::LazyLock::new(Default::default);

impl Claim {
    /// The plane at `root`, unless something already holds it, in this process or another.
    pub fn of(root: &Path) -> Option<Self> {
        let running = || {
            RUNNING
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
        };
        if !running().insert(root.to_path_buf()) {
            return None;
        }
        match across_processes(root) {
            Ok(across) => Some(Self {
                root: root.to_path_buf(),
                across,
            }),
            Err(HeldElsewhere) => {
                running().remove(root);
                None
            }
        }
    }

    /// The plane at `root`, waiting up to `bound` for whatever holds it to let go.
    pub fn within(root: &Path, bound: Duration) -> Option<Self> {
        let until = std::time::Instant::now() + bound;
        loop {
            if let Some(claim) = Self::of(root) {
                return Some(claim);
            }
            if std::time::Instant::now() >= until {
                return None;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
    }
}

/// Another process holds the plane's [`SAVE_LOCK`].
struct HeldElsewhere;

/// A share of the lock on the [`SAVE_LOCK`] of the repository at `root`, by its git directory,
/// or [`HeldElsewhere`] when another process holds it. A folder that is no repository has no
/// git directory to lock and nothing a save could race on, and a lock file that cannot be made
/// or locked for another reason leaves the claim to this process alone, as it was before there
/// was a lock: neither is a refusal.
fn across_processes(root: &Path) -> Result<Option<PathBuf>, HeldElsewhere> {
    let Some(git_dir) = root
        .to_str()
        .and_then(crate::gitconfig::git_dir_at)
        .map(PathBuf::from)
    else {
        return Ok(None);
    };
    let git_dir = git_dir.canonicalize().unwrap_or(git_dir);
    let mut across = ACROSS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some((shares, _)) = across.get_mut(&git_dir) {
        *shares += 1;
        return Ok(Some(git_dir));
    }
    let Ok(lock) = std::fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(git_dir.join(SAVE_LOCK))
    else {
        return Ok(None);
    };
    match lock.try_lock() {
        Ok(()) => {
            across.insert(git_dir.clone(), (1, crate::filelock::Held::locked(lock)));
            Ok(Some(git_dir))
        }
        Err(std::fs::TryLockError::WouldBlock) => Err(HeldElsewhere),
        Err(std::fs::TryLockError::Error(_)) => Ok(None),
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        // Other processes first, once no claim here shares the lock: the lock is let go of
        // explicitly (`filelock::Held`), so a copy of its descriptor in a child this process is
        // forking does not keep it held.
        if let Some(git_dir) = self.across.take() {
            let mut across = ACROSS
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let last = across.get_mut(&git_dir).is_some_and(|(shares, _)| {
                *shares -= 1;
                *shares == 0
            });
            if last {
                across.remove(&git_dir);
            }
        }
        RUNNING
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(&self.root);
        // Every save and fetch of a plane or a clone holds its claim, so letting go of one is
        // when what it committed, pushed or fetched is there to be read (FD-11).
        touch(&self.root);
    }
}

/// The journal's words for a save with nothing to commit but what it holds back.
pub const HELD_BACK: &str = "every changed file is held back";

/// The most bytes of a file outside memory, refs and artifacts the secret guard reads. A larger
/// one the last commit has is committed unscanned and named in the save's output; a new one is
/// held back ([`too_large_and_new`]).
pub const SCAN_LIMIT: usize = 10 << 20;

/// How far into a file git looks for a NUL before it calls the file binary, and so does the
/// secret guard.
const BINARY_PROBE: usize = 8000;

/// A memory or ref file: scanned whole whatever its size or bytes, and refused when it is a
/// link, as it was before every staged file was scanned.
fn memory_or_ref(path: &str) -> bool {
    path.contains("/memory/") || path.contains("/refs/")
}

/// A file of an artifact's folder, `workspaces/<ws>/artifacts/…` (ADR 0122, #5954): a page the
/// team is shown, so it is scanned whole whatever its size or bytes, as memory is. Its size cap
/// (`artifact::SIZE_CAP`, below [`SCAN_LIMIT`]) keeps a pinned one small; the scan does not
/// lean on it, since a file nobody pinned yet is committed all the same.
fn in_an_artifact(path: &str) -> bool {
    let mut parts = path.split('/');
    parts.next() == Some("workspaces")
        && parts.next().is_some_and(|ws| !ws.is_empty())
        && parts.next() == Some(crate::artifact::DIR)
        && parts.next().is_some()
}

/// What the file at `path` holds that looks like a credential, or why it is not read: `over 10 MB`,
/// or `binary` as git judges it. Memory, refs and artifacts are read whatever they are.
///
/// Text in UTF-16 is read as the text it is, **and as written too**: a byte-order mark in front of
/// other text, or text of two kinds in one file, hides nothing. What still holds a NUL once it is
/// read so may be no text at all (UTF-32, or a binary whose first bytes are a mark's), and is called
/// `binary` only where nothing was found in it.
fn found_in(path: &str, bytes: &[u8]) -> Result<Sightings, &'static str> {
    let whole = memory_or_ref(path) || in_an_artifact(path);
    if !whole && bytes.len() > SCAN_LIMIT {
        return Err("over 10 MB");
    }
    let wide = utf16(bytes);
    if !whole && wide.is_none() && bytes.iter().take(BINARY_PROBE).any(|b| *b == 0) {
        return Err("binary");
    }
    let as_written = secrets_in(path, &String::from_utf8_lossy(bytes));
    let Some(wide) = wide else {
        return Ok(as_written);
    };
    let decoded = secrets_in(path, &wide);
    if !whole && wide.contains('\0') && as_written.is_empty() && decoded.is_empty() {
        return Err("binary");
    }
    let more = as_written
        .iter()
        .filter(|one| !decoded.iter().any(|d| d.fingerprint == one.fingerprint));
    Ok(decoded.iter().chain(more).cloned().collect())
}

/// `bytes` as UTF-16 text: with a byte-order mark, or without one where it plainly is, one byte of
/// at least every fourth pair being zero and always the same one of the two. `None` for anything
/// else.
pub(crate) fn utf16(bytes: &[u8]) -> Option<String> {
    let (little, body) = match bytes {
        [0xff, 0xfe, body @ ..] => (true, body),
        [0xfe, 0xff, body @ ..] => (false, body),
        _ => {
            let probe = &bytes[..bytes.len().min(BINARY_PROBE)];
            let (pairs, _) = probe.as_chunks::<2>();
            let zeros = |at: usize| pairs.iter().filter(|pair| pair[at] == 0).count();
            let most = probe.len() / 2;
            match (zeros(0), zeros(1)) {
                (0, high) if high > 0 && high * 4 >= most => (true, bytes),
                (high, 0) if high > 0 && high * 4 >= most => (false, bytes),
                _ => return None,
            }
        }
    };
    let units = body.as_chunks::<2>().0.iter().map(|pair| {
        if little {
            u16::from_le_bytes(*pair)
        } else {
            u16::from_be_bytes(*pair)
        }
    });
    Some(
        char::decode_utf16(units)
            .map(|one| one.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect(),
    )
}

/// What the secret guard read of a file on disk.
#[derive(Debug, Clone, Default)]
struct OnDiskRead {
    /// What it holds that looks like a credential, before the allowlist is asked.
    found: Sightings,
    /// Whether it is a file whose text the guard does not read ([`found_in`]), or could not.
    unread: bool,
}

impl OnDiskRead {
    fn unread() -> Self {
        Self {
            unread: true,
            ..Self::default()
        }
    }

    /// What a read that failed with `why` says: nothing of a file that is not there, and of any
    /// other that it was not read, never that it is clean.
    fn failed(why: &std::io::Error) -> Self {
        if says_nothing_is_there(why) {
            Self::default()
        } else {
            Self::unread()
        }
    }
}

/// Whether nothing is at `file`. A look that failed any other way does not say so.
fn nothing_at(file: &Path) -> bool {
    std::fs::symlink_metadata(file).is_err_and(|why| says_nothing_is_there(&why))
}

fn says_nothing_is_there(why: &std::io::Error) -> bool {
    matches!(
        why.kind(),
        std::io::ErrorKind::NotFound | std::io::ErrorKind::NotADirectory
    )
}

/// What the working-tree file at `path` holds that looks like a credential, every one of them,
/// before the allowlist is asked ([`not_allowed`]). Outside memory and refs only a regular file
/// within [`SCAN_LIMIT`] is read, and of a link the path it holds, never what it leads to, so a link
/// to a device or a huge export never stalls the standing.
fn read_on_disk(root: &Path, path: &str) -> OnDiskRead {
    let file = root.join(path);
    if !memory_or_ref(path) {
        let meta = match std::fs::symlink_metadata(&file) {
            Ok(meta) => meta,
            Err(why) => return OnDiskRead::failed(&why),
        };
        // What is committed for a link is the path it holds.
        if meta.file_type().is_symlink() {
            return match std::fs::read_link(&file) {
                Ok(to) => OnDiskRead {
                    found: secrets_in(path, &to.to_string_lossy()),
                    unread: false,
                },
                Err(why) => OnDiskRead::failed(&why),
            };
        }
        if !meta.is_file() {
            return OnDiskRead::default();
        }
        if !in_an_artifact(path) && usize::try_from(meta.len()).is_ok_and(|len| len > SCAN_LIMIT) {
            return OnDiskRead::unread();
        }
    }
    remembered(&file, || {
        #[cfg(test)]
        tests::reads(&file);
        // The next look may read it, so a failure is no answer to keep.
        let bytes = std::fs::read(&file).map_err(|why| OnDiskRead::failed(&why))?;
        Ok(match found_in(path, &bytes) {
            Ok(found) => OnDiskRead {
                found,
                unread: false,
            },
            Err(_) => OnDiskRead::unread(),
        })
    })
}

/// The size of the file on disk at `path` where a save holds it back for that (ADR 0141): over
/// [`SCAN_LIMIT`], in no place that is read whatever its size, and new, which is a file the last
/// commit does not have. git is asked only about a file that large.
fn too_large_and_new(root: &Path, path: &str) -> Option<u64> {
    if memory_or_ref(path) || in_an_artifact(path) {
        return None;
    }
    let meta = std::fs::symlink_metadata(root.join(path)).ok()?;
    let large = meta.is_file() && usize::try_from(meta.len()).is_ok_and(|len| len > SCAN_LIMIT);
    (large && !in_head(root, path)).then_some(meta.len())
}

/// Whether the last commit has a file at `path`: a folder of that name is none. False where git
/// cannot say, and then a large file is held back rather than saved unread.
fn in_head(root: &Path, path: &str) -> bool {
    git::run(
        root,
        &["cat-file", "-t", &format!("HEAD:{path}")],
        git::READ,
    )
    .is_ok_and(|run| run.ok() && run.line().trim() == "blob")
}

/// [`read_on_disk`]'s findings alone.
fn secrets_on_disk(root: &Path, path: &str) -> Sightings {
    read_on_disk(root, path).found
}

/// The file at `path` as `HEAD` has it, or `None` where it has none.
fn at_head(root: &Path, path: &str) -> Option<Vec<u8>> {
    raw(root, &["cat-file", "blob", &format!("HEAD:{path}")])
}

/// What `args` print at `root`, byte for byte, or `None` where git refused.
fn raw(root: &Path, args: &[&str]) -> Option<Vec<u8>> {
    git::run_with_input(root, args, Vec::new(), git::READ)
        .ok()
        .filter(|run| run.code == Some(0))
        .map(|run| run.out)
}

/// The files held back as of the last save that looked, as the journal has them.
fn last_held(root: &Path) -> Vec<serde_json::Value> {
    journal(root)
        .iter()
        .rev()
        .find_map(|line| line["held"].as_array().cloned())
        .unwrap_or_default()
}

/// **Since when each file is held back**, in seconds since the epoch, by its path: the first of the
/// saves in a row, up to the newest that looked, that held it. Read from the save journal, so a
/// file no save has met yet has none, and one held since before the journal begins has its start.
pub fn held_since(root: &Path) -> std::collections::HashMap<String, f64> {
    let mut since: Option<std::collections::HashMap<String, f64>> = None;
    let mut going: std::collections::HashSet<String> = std::collections::HashSet::new();
    for line in journal(root).iter().rev() {
        let (Some(held), Some(at)) = (line["held"].as_array(), line["at"].as_f64()) else {
            continue;
        };
        let here: std::collections::HashSet<String> = held
            .iter()
            .filter_map(|one| one["path"].as_str().map(str::to_owned))
            .collect();
        let found = since.get_or_insert_with(|| {
            going.clone_from(&here);
            std::collections::HashMap::new()
        });
        going.retain(|path| here.contains(path));
        if going.is_empty() {
            break;
        }
        for path in &going {
            found.insert(path.clone(), at);
        }
    }
    since.unwrap_or_default()
}

/// What a file holds that looks like a credential: shared, since the standing keeps it.
type Sightings = std::sync::Arc<[secretshape::Sighting]>;

/// Those of `found`, in the file at `path`, that no entry of `allowlist` lets through. **Each is
/// asked on its own**, so an allowed value never answers for another in its file.
fn not_allowed<'f>(
    allowlist: &crate::scanallow::Allowlist,
    path: &str,
    found: &'f [secretshape::Sighting],
) -> Vec<&'f secretshape::Sighting> {
    found
        .iter()
        .filter(|one| {
            allowlist
                .allowing(crate::scanallow::Seen {
                    rule: one.rule,
                    path,
                    fingerprint: &one.fingerprint,
                })
                .is_none()
        })
        .collect()
}

/// What changes whenever a file's content does: its length, its modification time, and on
/// Unix its inode and change time — the change time moves on every write and no caller can
/// set it back, so a rewrite of the same length within one tick is still a change.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Stamp {
    len: u64,
    modified: Option<SystemTime>,
    #[cfg(unix)]
    inode: u64,
    #[cfg(unix)]
    changed: (i64, i64),
}

impl Stamp {
    fn of(file: &Path) -> Option<Self> {
        let meta = std::fs::metadata(file).ok()?;
        #[cfg(unix)]
        use std::os::unix::fs::MetadataExt;
        Some(Self {
            len: meta.len(),
            modified: meta.modified().ok(),
            #[cfg(unix)]
            inode: meta.ino(),
            #[cfg(unix)]
            changed: (meta.ctime(), meta.ctime_nsec()),
        })
    }

    /// Whether the file was last modified long enough ago for an answer about it to be kept
    /// ([`SETTLED`]).
    fn settled(&self) -> bool {
        self.modified
            .and_then(|at| SystemTime::now().duration_since(at).ok())
            .is_some_and(|age| age >= SETTLED)
    }
}

/// The most files whose standing answer is remembered; past it the memory starts again.
const REMEMBERED: usize = 4096;

/// How long ago a file must have been modified for its answer to be remembered. A file's
/// times move in ticks of the clock its filesystem keeps, and a second write within one
/// tick of the first can leave every time as it was — git's "racily clean" — so an answer
/// about a file that recent is never kept.
const SETTLED: Duration = Duration::from_secs(3);

/// `ask`'s answer for `file`, asked again only once the file has changed ([`Stamp`]) — the
/// standing is read often and a changed JSON or TOML file is parsed each time it is asked
/// (#1304). Only the standing remembers: a save asks every staged file every time. A file
/// whose metadata cannot be read, or that changed in the last [`SETTLED`], is asked every
/// time.
///
/// **What is remembered is what the file holds, never whether it blocks**: the allowlist is
/// asked of it each time ([`not_allowed`]), so an entry committed or taken away changes the
/// standing with no file touched. An answer given as `Err` is never remembered.
fn remembered(file: &Path, ask: impl FnOnce() -> Result<OnDiskRead, OnDiskRead>) -> OnDiskRead {
    use std::sync::{Mutex, OnceLock};
    static ANSWERS: OnceLock<Mutex<std::collections::HashMap<PathBuf, (Stamp, OnDiskRead)>>> =
        OnceLock::new();
    let Some(before) = Stamp::of(file) else {
        return ask().unwrap_or_else(|failed| failed);
    };
    let answers = ANSWERS.get_or_init(Mutex::default);
    let known = answers
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
        .get(file)
        .filter(|(stamp, _)| *stamp == before)
        .map(|(_, answer)| answer.clone());
    if let Some(answer) = known {
        return answer;
    }
    let answer = match ask() {
        Ok(answer) => answer,
        Err(failed) => return failed,
    };
    // Remembered only for a file that has settled and did not change while it was read.
    if before.settled() && Stamp::of(file) == Some(before) {
        let mut answers = answers
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if answers.len() >= REMEMBERED {
            answers.clear();
        }
        answers.insert(file.to_path_buf(), (before, answer.clone()));
    }
    answer
}

/// What the secret guard finds in the text of the file at `path`: every credential, each with
/// its kind, and the line it starts on when the text spells it. The one question the save and
/// the standing both ask.
///
/// The text first, as it always was. Then what it spells through its escapes
/// ([`secretshape::decoded_kind`]): the parsed document for a file whose name says JSON or
/// TOML (#1295), and the text with its escapes decoded for every file, parsed or not (#1304) —
/// with no line, since the decoded text's lines are not the file's. The settings editors ask the
/// same of what is typed into them.
fn secrets_in(path: &str, text: &str) -> Sightings {
    secretshape::sightings(secretshape::Structured::of(path), text).into()
}

/// What a save says of a change to the scan's allowlist (ADR 0141): whoever changes it decides what
/// every scan lets through, so no save takes one, the window's Save included. The window's own
/// *Not a secret* and its removal change it ([`heldacts`]), and so does the person's own commit.
pub const ALLOWLIST_CHANGED: &str = "a change to the scan's allowlist, which no save takes: \
     commit an edit of your own from your own terminal";

/// Why the file at `path` is one purlis will not read, so a save holds it back unexamined: it
/// leads out of the plane, or it is a link. `None` for a file it reads.
fn not_read(root: &Path, path: &str) -> Option<HeldFor> {
    let file = root.join(path);
    // charter #442's shape, asked first so its own sentence is the one a committed
    // `memory/x -> /etc/passwd` gets: charter will not read through a link that leaves the
    // plane, and a memory file it cannot read is not one it commits.
    if !crate::contain::within_plane(root, &file) {
        return Some(HeldFor::Outside);
    }
    // A link that lands back INSIDE the plane is held back too, and the blob is why: what a save
    // commits for a link is the link — a blob holding the target's path — so scanning that blob
    // would answer "no secret" about a file charter never read. Following it instead would be a
    // guard whose answer is about bytes the commit does not carry.
    std::fs::symlink_metadata(&file)
        .is_ok_and(|found| found.file_type().is_symlink())
        .then_some(HeldFor::Link)
}

/// The paths staged at `root`. **`-z`, and the reason is the secret guard** (M3): without it git
/// applies `core.quotePath`, which is on by default, and a staged `personas/café/memory/note.md`
/// comes back quoted and octal-escaped, a name no file has. `-z` turns the quoting off, and NUL
/// is then the only separator, which is also the only one a filename cannot hold.
///
/// `Err` with git's words where it could not say, never an empty list: the guard reads what is
/// listed here, and the commit takes whatever is staged.
fn staged_paths(root: &Path) -> Result<Vec<String>, String> {
    ondisk::listed(root, &["diff", "--cached", "--name-only", "-z"])
}

/// [`staged_paths`], a rename as the two names it is.
fn staged_names(root: &Path) -> Result<Vec<String>, String> {
    ondisk::listed(
        root,
        &["diff", "--cached", "--name-only", "-z", "--no-renames"],
    )
}

/// What a refusal says purlis was doing where git could not list what is staged.
const LISTING_STAGED: &str = "listing what is staged failed";

/// Says each file a save holds back: its path, and the line and kind of each value, never one.
pub(crate) fn say_held(held: &[HeldFile], say: Sink) {
    say(Say::Warn(
        format!(
            "Held back, so not saved: {}, left on disk as {}:",
            counted(held.len(), "file", "files"),
            plural(held.len(), "it is", "they are")
        )
        .into(),
    ));
    for one in held {
        let path = shown::readable(&one.path, shown::DISPLAY_LIMIT);
        if one.found.is_empty() {
            say(Say::Warn(
                format!("  {path}  ({})", one.reason.said()).into(),
            ));
        }
        for found in &one.found {
            let at = found
                .line
                .map(|line| format!(":{line}"))
                .unwrap_or_default();
            say(Say::Warn(format!("  {path}{at}  ({})", found.kind).into()));
        }
        if let Some(was) = &one.was {
            say(Say::Info(
                format!(
                    "  It stays saved under its old name, {}, until then.",
                    shown::readable(was, shown::DISPLAY_LIMIT)
                )
                .into(),
            ));
        }
    }
    if held.iter().any(|one| one.reason == HeldFor::Value) {
        say(Say::Info(
            "Secrets belong in the vault (`purlis persona secret set`). Take the value out of the \
             file, then save again."
                .into(),
        ));
    }
}

/// Says what a save took out of the index that is not what is on disk, so nothing a person staged
/// goes without a word.
pub(crate) fn say_unstaged(root: &Path, unstaged: &ondisk::Unstaged, say: Sink) {
    for path in &unstaged.other_than_disk {
        say(Say::Info(
            format!(
                "  Another version of {} was staged, and is not staged any more.",
                shown::readable(path, shown::DISPLAY_LIMIT)
            )
            .into(),
        ));
    }
    for (path, object) in &unstaged.only_copies {
        say(Say::Warn(
            format!(
                "Held back, so not saved: {} was staged and is not on disk. It is not staged any \
                 more, and git keeps what was staged for it: git -C {} cat-file blob {object}",
                shown::readable(path, shown::DISPLAY_LIMIT),
                root.display()
            )
            .into(),
        ));
    }
}

/// How many `git show`s the secret guard runs at once. Each is a process of its own, and a
/// save that stages thousands of files spends its time starting them, not scanning.
const READERS: usize = 8;

/// What the index holds for each of `paths`, in their order ([`blobs_of`]). `:<path>` is the
/// index's own blob for that path, resolved from the top of the tree, which is what `--name-only`
/// printed and what `-C root` puts git in.
fn staged_blobs(root: &Path, paths: &[&String]) -> Vec<Option<Vec<u8>>> {
    blobs_of(root, "", paths)
}

/// What the tree `of` holds for each of `paths`, in their order, or the index where `of` is empty:
/// `None` for one git could not show. Read-only, so the reads run side by side.
fn blobs_of(root: &Path, of: &str, paths: &[&String]) -> Vec<Option<Vec<u8>>> {
    let show = |path: &String| raw(root, &["show", &format!("{of}:{path}")]);
    let readers = std::thread::available_parallelism().map_or(1, |n| n.get().min(READERS));
    let chunk = paths.len().div_ceil(readers).max(1);
    // What each reader starts counts where this thread's does (#7892).
    let counting = &crate::forklock::counting::carried();
    std::thread::scope(|scope| {
        let handles: Vec<_> = paths
            .chunks(chunk)
            .map(|part| {
                let reader = scope.spawn(move || {
                    counting.within(|| part.iter().map(|p| show(p)).collect::<Vec<_>>())
                });
                (part.len(), reader)
            })
            .collect();
        // A reader that panicked answers `None` for every path it held, so each of them is
        // refused as unread rather than dropped from the list and never scanned.
        handles
            .into_iter()
            .flat_map(|(len, reader)| reader.join().unwrap_or_else(|_| vec![None; len]))
            .collect()
    })
}

/// The sentence a save refused for [`Claim`] says.
pub const ALREADY_SAVING: &str = "A save of this plane is already running — wait for it to finish.";

/// What started a save — the journal's `trigger`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trigger {
    /// The window's save button.
    Manual,
    /// Auto-save, after the quiet period.
    Quiet,
    /// Auto-save, when a session ended.
    SessionEnd,
    /// Auto-save, as the app quit.
    Quit,
    /// A launch pushing what the last run left unpushed.
    Launch,
    /// `charter save`.
    Cli,
    /// A workspace going LIVE or LOCAL.
    Live,
    /// A workspace renamed (`charter workspace rename`), whose tracked files moved.
    Rename,
    /// A skill made, edited, renamed, moved, deleted, restored, granted or turned off (#2770):
    /// from the Skill studio in the window, or by `purlis skill`.
    Skill(crate::skills::verbs::By),
}

impl Trigger {
    /// Who the forge is asked as for a save this started (ADR 0070 §5): the person in the
    /// window for the save button and the window's LIVE switch, so their purlis sign-in opens
    /// the request (#1816); a `purlis` command for `purlis save` and a rename; and a trigger,
    /// which never gets a sign-in, for every save nobody pressed for.
    pub fn caller(self) -> forge::Caller {
        match self {
            Self::Manual | Self::Live | Self::Skill(crate::skills::verbs::By::Window) => {
                forge::Caller::window()
            }
            Self::Cli | Self::Rename | Self::Skill(crate::skills::verbs::By::Command) => {
                forge::Caller::command()
            }
            Self::Quiet | Self::SessionEnd | Self::Quit | Self::Launch => forge::Caller::trigger(),
        }
    }

    pub fn word(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Quiet => "quiet",
            Self::SessionEnd => "session-end",
            Self::Quit => "quit",
            Self::Launch => "launch",
            Self::Cli => "cli",
            Self::Live => "live",
            Self::Rename => "rename",
            Self::Skill(_) => "skill",
        }
    }
}

/// Every save of the plane: the one save function (ADR 0051). Returns the exit status, and
/// leaves one line in the save journal ([`journal`]) saying how it ended.
///
/// How far it goes is `[plane] mode` ([`crate::planesave`]). A plane that names no mode is
/// saved as `charter save` always saved it — committed and pushed — because a bare command is
/// the operator asking for exactly that; only the app asks such a plane which mode it wants.
pub fn save_as(request: &Request, trigger: Trigger, say: Sink) -> u8 {
    let Some(claim) = Claim::of(request.root) else {
        say(Say::Fail(ALREADY_SAVING.into()));
        return 1;
    };
    save_claimed(request, trigger, &claim, say)
}

/// **`purlis save --pull`**: commit what is unsaved, bring the remote's commits in, then push, in
/// one run (ADR 0141). A conflict leaves the commit and the folder as they are, for Resolve.
///
/// A project whose mode is `off` commits nothing, so what comes in does where [`pull`] allows;
/// a tree git has stopped part-way is refused there too, in the same words.
pub fn save_and_pull(request: &Request, say: Sink) -> u8 {
    let root = request.root;
    let off = crate::planesave::Settings::read(root).plane.mode.value
        == Some(crate::planesave::Mode::Off);
    if off || gitstate::stopped(root).is_some() {
        let code = pull(root, say);
        return if code == 0 { save(request, say) } else { code };
    }
    let Some(claim) = Claim::of(root) else {
        say(Say::Fail(ALREADY_SAVING.into()));
        return 1;
    };
    save_whole(request, Trigger::Cli, &claim, Pulls::Asked, say)
}

/// [`save_as`], for a caller that already holds the plane's [`Claim`].
pub fn save_claimed(request: &Request, trigger: Trigger, claim: &Claim, say: Sink) -> u8 {
    let pulls = if trigger == Trigger::Manual {
        Pulls::WithThePush
    } else {
        Pulls::No
    };
    save_whole(request, trigger, claim, pulls, say)
}

/// A save of the whole tree, bringing the remote in as `pulls` says.
fn save_whole(request: &Request, trigger: Trigger, claim: &Claim, pulls: Pulls, say: Sink) -> u8 {
    let stages = save_stages();
    let stages: Vec<&str> = stages.iter().map(String::as_str).collect();
    save_bringing(request, trigger, claim, Staging::Add(&stages), pulls, say)
}

/// **[`save`], staging nothing at or below any of `kept_out`**: each a path relative to the
/// plane, `/` between its parts, with whether it is held under every spelling of its case. A
/// save the app makes for a chat leaves out what the chat's sandbox keeps it from reading, so
/// git never reads it back to the chat.
pub fn save_keeping_out(request: &Request, kept_out: &[(String, bool)], say: Sink) -> u8 {
    let Some(claim) = Claim::of(request.root) else {
        say(Say::Fail(ALREADY_SAVING.into()));
        return 1;
    };
    let stages: Vec<String> = save_stages()
        .into_iter()
        .chain(kept_out.iter().map(|(path, any_case)| {
            let magic = if *any_case {
                "exclude,literal,icase"
            } else {
                "exclude,literal"
            };
            format!(":({magic}){path}")
        }))
        .collect();
    let stages: Vec<&str> = stages.iter().map(String::as_str).collect();
    save_staging(request, Trigger::Cli, &claim, Staging::Add(&stages), say)
}

/// What a save of exactly some paths says when something else is staged already.
pub const OTHERS_STAGED: &str = "Not saved: other changes are staged in this project, and this \
     save commits only its own files. Commit or unstage them, and the next save takes this one \
     too.";

/// **A save of exactly `paths`** (#2770), relative to the plane, `/` between their parts: one
/// commit that holds those paths and nothing else, through the one save ([`save_as`]), so the
/// plane's mode, its secret guard, its push and its journal are a skill change's too. The
/// paths-scoped staging of `doctor --fix rename-plane`'s commit, in the save itself.
///
/// A path is staged where git tracks something under it, or where it is on disk and git does
/// not ignore it: a removed folder's files leave the index, a new one's join it, and a local
/// file (a `skills.local/`, a workspace that is not LIVE) is never named, and each is named
/// literally. Refused, with nothing staged, for each reason [`paths_unsaved`] gives.
pub fn save_paths(request: &Request, trigger: Trigger, paths: &[String], say: Sink) -> u8 {
    let Some(claim) = Claim::of(request.root) else {
        say(Say::Fail(ALREADY_SAVING.into()));
        return 1;
    };
    let root = request.root;
    if let Some(why) = paths_unsaved(root, paths) {
        say(Say::Fail(why.into()));
        return 1;
    }
    let named: Vec<String> = paths
        .iter()
        .filter(|path| !kept_out(path) && stageable(root, path))
        .cloned()
        .collect();
    if named.is_empty() {
        say(Say::Info(
            "Nothing to save: the change is in files that stay on this machine.".into(),
        ));
        return 0;
    }
    // Each file under them is staged from one open descriptor ([`ondisk::stage_named`]), and
    // one inside what a save never stages is left out by [`kept_out`], file by file: no exclude
    // pathspec, which would make `git add -A` skip an untracked file named beside it (git 2.50,
    // measured for #2772).
    let literal: Vec<String> = named.iter().map(|path| literally(path)).collect();
    let literal: Vec<&str> = literal.iter().map(String::as_str).collect();
    save_staging(request, trigger, &claim, Staging::Named(&literal), say)
}

/// What a save stages: what `git add -A` of its pathspecs would, each file from one open
/// descriptor ([`ondisk::stage_named`]).
#[derive(Clone, Copy)]
enum Staging<'a> {
    /// The `git add` arguments of a whole-tree save ([`save_stages`]), whose pathspecs are
    /// staged.
    Add(&'a [&'a str]),
    /// These literal pathspecs.
    Named(&'a [&'a str]),
    /// These literal pathspecs of the one file at this path, which the person chose to include
    /// though it is too large to read ([`heldacts::include`]).
    Including(&'a [&'a str], &'a str),
    /// Nothing: what is committed already is carried as far as the project's mode goes
    /// ([`heldacts::ignore`], which makes its commit off to the side).
    Nothing,
}

impl<'a> Staging<'a> {
    /// The pathspecs the staging stages, and looks at before anything is staged
    /// ([`ondisk::second_names_ahead`]).
    fn pathspec(self) -> Vec<&'a str> {
        match self {
            Staging::Add(add) => ondisk::pathspec_of(add),
            Staging::Named(specs) | Staging::Including(specs, _) => specs.to_vec(),
            // git lists nothing of its own folder; an empty pathspec would be the whole tree.
            Staging::Nothing => vec![":(literal).git"],
        }
    }

    /// The file the person chose to include though it is too large to read.
    fn including(self) -> Option<&'a str> {
        match self {
            Staging::Including(_, path) => Some(path),
            Staging::Add(_) | Staging::Named(_) | Staging::Nothing => None,
        }
    }
}

/// Whether `path` (plane-relative) is inside what a save never stages ([`never_staged`]): a
/// level's `skills.local/` by the one level rule, the installed skills' local lockfile, a
/// throwaway piece, a resolve folder or the list of the files held back.
fn kept_out(path: &str) -> bool {
    let parts: Vec<&str> = path.split('/').collect();
    purlis_skills::in_local_level(path)
        || matches!(
            parts.as_slice(),
            ["skills.local.lock"] | ["workspaces", ".throwaway", ..]
        )
        || matches!(
            parts.as_slice(),
            [state, "resolve", ..] | [state, heldbefore::FILE]
                if crate::names::STATE_DIR.spellings().any(|s| s == *state)
        )
}

/// Whether the next save would take the file at `path` (plane-relative): git shows it as changed
/// or new, so it is neither ignored nor as `HEAD` has it, and it is not [`kept_out`].
fn a_save_takes(root: &Path, path: &str) -> bool {
    !kept_out(path)
        && git::run(
            root,
            &[
                "--no-optional-locks",
                "status",
                "--porcelain=v1",
                "-z",
                "--untracked-files=all",
                "--no-renames",
                "--",
                &format!(":(literal){path}"),
            ],
            git::READ,
        )
        .ok()
        .filter(git::Run::ok)
        .is_some_and(|run| {
            run.out
                .split('\0')
                .any(|entry| entry.get(3..) == Some(path))
        })
}

/// Whether `path` (plane-relative) can be named to `git add -A`: git tracks something under it,
/// or it is on disk and git does not ignore it. A name matching nothing would fail the add.
fn stageable(root: &Path, path: &str) -> bool {
    let spec = literally(path);
    let tracked = git::run(root, &["ls-files", "-z", "--", &spec], git::READ)
        .is_ok_and(|run| run.ok() && !run.out.is_empty());
    if tracked {
        return true;
    }
    if std::fs::symlink_metadata(root.join(path)).is_err() {
        return false;
    }
    // `check-ignore -q` exits 0 for an ignored path and 1 for one that is not.
    git::run(root, &["check-ignore", "-q", "--", path], git::READ)
        .is_ok_and(|run| run.code == Some(1))
}

/// `path` as a pathspec git reads letter for letter (`:(literal)`): a folder named `*` or `[a]`
/// names that folder and no other.
pub fn literally(path: &str) -> String {
    format!(":(literal){path}")
}

/// **Why a save of exactly `paths` would make no commit now**, or `None` where it would: the
/// project is one purlis may not write, has not been told how it is saved, saves nothing, or
/// already holds something staged outside `paths`, which the commit would carry. Asked before a
/// change that only a commit keeps (a skill's delete, #2770), and by [`save_paths`] itself.
pub fn paths_unsaved(root: &Path, paths: &[String]) -> Option<String> {
    if let Some(why) = crate::compat::read_only(root) {
        return Some(format!("nothing was written: {why}"));
    }
    match crate::planesave::Settings::read(root).plane.mode.value {
        None => {
            return Some(
                "Not saved: this project has not been told how it is saved yet, so the next \
                 save takes this change."
                    .to_owned(),
            );
        }
        Some(crate::planesave::Mode::Off) => {
            return Some("Not saved: this project's saving is off.".to_owned());
        }
        Some(_) => {}
    }
    others_staged(root, paths)
}

/// Why a commit made now would carry more than `paths`: something else is staged, or git cannot
/// say that nothing is.
fn others_staged(root: &Path, paths: &[String]) -> Option<String> {
    // A file somebody moved is both of its names: the old one's removal would be committed too.
    let Ok(staged) = staged_names(root) else {
        return Some(
            "Not saved: purlis could not ask git what is staged in this project.".to_owned(),
        );
    };
    let ours = |one: &str| {
        paths.iter().any(|path| {
            one == path
                || one
                    .strip_prefix(path.as_str())
                    .is_some_and(|rest| rest.starts_with('/'))
        })
    };
    staged
        .iter()
        .any(|one| !ours(one))
        .then(|| OTHERS_STAGED.to_owned())
}

/// [`save_claimed`], staging as `staging` says, and bringing nothing in before its push.
fn save_staging(
    request: &Request,
    trigger: Trigger,
    claim: &Claim,
    staging: Staging<'_>,
    say: Sink,
) -> u8 {
    save_bringing(request, trigger, claim, staging, Pulls::No, say)
}

/// [`save_staging`], bringing the remote in as `pulls` says.
fn save_bringing(
    request: &Request,
    trigger: Trigger,
    _claim: &Claim,
    staging: Staging<'_>,
    pulls: Pulls,
    say: Sink,
) -> u8 {
    let started = std::time::Instant::now();
    let plane = crate::planesave::Settings::read(request.root).plane;
    let mut attempt = Attempt::default();
    // The first thing the save refused with, in its own words, for a journal line that would
    // otherwise say only "failed".
    let mut refused: Option<String> = None;
    let mut heard = |line: Say| {
        if let Say::Fail(text) = &line
            && refused.is_none()
        {
            refused = Some(text.clone().to_string());
        }
        say(line);
    };
    let say: Sink = &mut heard;
    // A commit changes the committed tree, so a project this purlis may not write is not
    // saved, whoever asks: the window, the auto-save a chat's end pokes, or the command
    // (FR-24, #826). Nothing is staged, committed or pushed.
    let code = if let Some(why) = crate::compat::read_only(request.root) {
        say(Say::Fail(format!("nothing was written: {why}").into()));
        attempt.outcome = "blocked";
        1
    } else if let Err(why) = git_files_refused(request.root) {
        say(Say::Fail(format!("Not saved: {why}.").into()));
        attempt.outcome = "blocked";
        1
    } else if plane.mode.value == Some(crate::planesave::Mode::Off) {
        say(Say::Info(
            format!(
                "[plane] mode is off ({}), so purlis commits nothing here — commit with git \
             yourself, or set another mode.",
                plane.mode.source.file().unwrap_or("default")
            )
            .into(),
        ));
        attempt.outcome = "skipped";
        0
    } else {
        // A save of named files looks at no other, so it cannot say that nothing else is held.
        let beside = !matches!(staging, Staging::Add(_)) && any_untracked(request.root);
        let code = commit_push(request, &plane, staging, trigger, pulls, &mut attempt, say);
        // One held back once it was staged is remembered as one held before it was.
        if let Some(held) = &attempt.held {
            heldbefore::also(request.root, held);
        }
        // A new file held back stays untracked, so what git remembers of its folder has to be right.
        if beside
            || attempt
                .held
                .as_ref()
                .is_some_and(|held| any_held_untracked(request.root, held))
        {
            git::forget_untracked_cache(request.root, git::Tuning::here());
        }
        // Under the claim, where the save's own `add` and `commit` just wrote the index: the
        // one `status` that may write it too, so the reads after it are cheap (#5505).
        let _ = git::run_status_writing_index(request.root, git::Tuning::here());
        code
    };
    if attempt.detail.is_empty()
        && let Some(refused) = refused
    {
        attempt.detail = refused;
    }
    let mode = match (request.no_push, plane.mode.value) {
        (true, Some(crate::planesave::Mode::Off)) | (false, _) => plane.mode.value,
        (true, _) => Some(crate::planesave::Mode::Commit),
    };
    journal_append(
        request.root,
        &serde_json::json!({
            "at": now(),
            "target": "plane",
            "trigger": trigger.word(),
            "mode": mode.unwrap_or(crate::planesave::Mode::Push).as_str(),
            "files": attempt.files,
            "commit": attempt.commit,
            "pr": attempt.pr,
            "ms": u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX),
            "outcome": attempt.outcome,
            "detail": attempt.detail,
            "held": attempt.held_json(request.root),
        }),
    );
    code
}

/// What one save attempt came to, filled in as it goes — the journal's line.
#[derive(Debug)]
struct Attempt {
    /// `saved`, `committed`, `pr-open`, `held`, `blocked`, `skipped` or `failed`.
    outcome: &'static str,
    files: usize,
    commit: Option<String>,
    pr: Option<String>,
    detail: String,
    /// The files it held back, and why each was: `None` where it stopped before it looked.
    held: Option<Vec<HeldFile>>,
    /// Of a save of named files, the files it looked at: what an earlier save held of the others is
    /// still so, and its journal line carries it on ([`Attempt::held_json`]).
    looked: Option<Vec<String>>,
}

impl Attempt {
    /// The journal's `held`.
    fn held_json(&self, root: &Path) -> Option<Vec<serde_json::Value>> {
        let mut all: Vec<_> = self.held.as_ref()?.iter().map(HeldFile::json).collect();
        if let Some(looked) = &self.looked {
            all.extend(last_held(root).into_iter().filter(|one| {
                one["path"]
                    .as_str()
                    .is_some_and(|path| !looked.iter().any(|at| at == path))
            }));
        }
        Some(all)
    }
}

impl Attempt {
    /// It ended as its push did.
    fn ended(&mut self, pushed: &PushResult) {
        self.outcome = match pushed.outcome {
            Outcome::Pushed => "saved",
            Outcome::Branched | Outcome::PrOpen => "pr-open",
            Outcome::Unreachable => "committed",
            Outcome::Conflict | Outcome::Blocked => "blocked",
            Outcome::Stranded | Outcome::Failed => "failed",
        };
        self.pr = pushed.url.clone();
        self.detail = pushed.detail.clone();
    }
}

impl Default for Attempt {
    fn default() -> Self {
        Self {
            // Every path that is not a failure says what it was, so one that says nothing is.
            outcome: "failed",
            files: 0,
            commit: None,
            pr: None,
            detail: String::new(),
            held: None,
            looked: None,
        }
    }
}

/// Bring an existing plane's managed merge rules up to this build's, so a plane scaffolded before
/// a rule was added takes it with its next whole save (#5338). A rule a newer build added stays. `.gitattributes` is committed, so
/// it reaches the plane's other machines by the save it lands in. Only a block already there:
/// `init` and `reinit` are what add one. A file it may not write is left, as a chat's sandbox
/// holds it: the window's own save takes it, and nothing depends on the rules arriving first,
/// since what purlis generates is rebuilt with or without them.
fn refresh_merge_rules(root: &Path) {
    let path = root.join(".gitattributes");
    let Ok(text) = std::fs::read_to_string(&path) else {
        return;
    };
    // A link at the file is somebody's own arrangement, and is not written through.
    if crate::scaffold::without_merge_rules(&text) == text
        || !std::fs::symlink_metadata(&path).is_ok_and(|meta| meta.is_file())
    {
        return;
    }
    let _ = crate::scaffold::refresh_gitattributes(&path);
}

/// The most lines the journal keeps. The Saving view shows the newest fifty.
const JOURNAL_LINES: usize = 500;

/// Where the save journal lives: beside the push record, in the plane's state directory.
pub fn journal_path(root: &Path) -> PathBuf {
    crate::plane::state_dir(root).join("save-journal.jsonl")
}

/// The save journal, oldest first. A line that is not JSON is left out.
pub fn journal(root: &Path) -> Vec<serde_json::Value> {
    std::fs::read_to_string(journal_path(root))
        .unwrap_or_default()
        .lines()
        .filter_map(|line| serde_json::from_str(line).ok())
        .collect()
}

/// Add `entry` to the journal, keeping the newest [`JOURNAL_LINES`]. Never fails loudly: a save
/// that cannot write its note must still have saved.
///
/// Read, then renamed over, with no lock: two saves finishing at the same instant — the app's
/// auto-save and a `charter save` — can lose one line between them. The file is never torn,
/// because the rename is atomic, and a lost line costs one row of the Saving view's history.
pub(crate) fn journal_append(root: &Path, entry: &serde_json::Value) {
    let path = journal_path(root);
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    let mut lines: Vec<&str> = text.lines().filter(|l| !l.trim().is_empty()).collect();
    let entry = entry.to_string();
    lines.push(&entry);
    let keep = &lines[lines.len().saturating_sub(JOURNAL_LINES)..];
    let mut out = keep.join("\n");
    out.push('\n');
    // As the push record is written: into the state directory `private_dir` has refused as a
    // link, whole, through `rewrite::replace`.
    if let Some(dir) = path.parent()
        && crate::profiletrust::private_dir(dir).is_ok()
    {
        let _ = crate::rewrite::replace(dir, &path, out.as_bytes(), crate::rewrite::Mode::Private);
    }
}

/// Seconds since the epoch, as the push record writes them.
pub(crate) fn now() -> f64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// Outcome three of three: charter could not determine the tree's state, so it stops.
///
/// **The refusal is the feature.** `charter save` returning 0 is what every caller reads as "it
/// is saved", and charter #917 is entirely made of what happens downstream of believing that.
/// The word "clean" appears nowhere on this path: the whole defect was a sentence containing
/// it.
fn refuse_unreadable(root: &Path, git_dir: &Path, doing: &str, said: &str, say: Sink) -> u8 {
    say(Say::Fail(
        format!(
            "Refusing to save — purlis could not read the state of {}, so it cannot tell an \
         unchanged tree from an unreadable one.",
            root.display()
        )
        .into(),
    ));
    say(Say::Fail(
        format!(
            "  {doing}{}",
            if said.is_empty() {
                " without saying why".to_string()
            } else {
                format!(" — {said}")
            }
        )
        .into(),
    ));
    match gitstate::find(git_dir) {
        Some(lock) => {
            say(Say::Info(format!("  {}", lock.describe()).into()));
            for line in lock.remedy() {
                say(Say::Info(format!("  {line}").into()));
            }
        }
        // No lock, so charter has nothing to name and says so rather than inventing a remedy.
        None => say(Say::Info(
            format!(
                "  Nothing purlis can name is holding this index. `git -C {} status` is where the \
             reason will be.",
                root.display()
            )
            .into(),
        )),
    }
    1
}

/// How many directory rows the breakdown prints before it summarises the rest.
const BREAKDOWN_ROWS: usize = 12;

/// Say what is about to be committed, grouped by directory — the check the 2026-09-12 incident
/// says is the whole check.
fn show_what_is_staged(root: &Path, staged: &[String], say: Sink) {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for path in staged {
        let dir = match path.rsplit_once('/') {
            Some((dir, _)) => dir.to_string(),
            // A file at the top of the plane. Named rather than left under a bare `.`, because
            // a stray `uv.lock` at the root is exactly what this breakdown exists to surface.
            None => "(the plane root)".to_string(),
        };
        *counts.entry(dir).or_default() += 1;
    }
    say(Say::Warn(
        format!(
            "purlis save commits everything pending in {} — {} across {}, \
         not only what you meant:",
            root.display(),
            counted(staged.len(), "file", "files"),
            counted(counts.len(), "directory", "directories")
        )
        .into(),
    ));
    // Biggest first, ties by name, so the row that explains the count is the first one read.
    let mut rows: Vec<(&String, &usize)> = counts.iter().collect();
    rows.sort_by(|a, b| b.1.cmp(a.1).then_with(|| a.0.cmp(b.0)));
    for &(dir, count) in rows.iter().take(BREAKDOWN_ROWS) {
        // Contained: a path comes out of the operator's tree, and a control character in one
        // would otherwise redraw the line it is printed on.
        say(Say::Info(
            format!(
                "  {count:>5}  {}",
                shown::readable(dir, shown::DISPLAY_LIMIT)
            )
            .into(),
        ));
    }
    if rows.len() > BREAKDOWN_ROWS {
        say(Say::Info(
            format!(
                "  … and {} more directories. The whole list: git -C {} diff --cached --name-only",
                rows.len() - BREAKDOWN_ROWS,
                root.display()
            )
            .into(),
        ));
    }
}

/// How many groups a generated message names before it says how many more there are.
const SUMMARY_GROUPS: usize = 4;

/// The message a save writes when it is given none: how many files, and what they are in the
/// plane's own words — `charter save: 3 files (steward memory 2, ide todos 1)` — biggest group
/// first, ties by name. `program` is the program as the plane spells it in its history
/// (D-RN11a-4): `charter` until rename-plane, `purlis` after.
fn summary(staged: &[String], program: &str) -> String {
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for path in staged {
        *counts.entry(group_of(path)).or_default() += 1;
    }
    let mut groups: Vec<(String, usize)> = counts.into_iter().collect();
    groups.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
    let mut named: Vec<String> = groups
        .iter()
        .take(SUMMARY_GROUPS)
        .map(|(group, n)| format!("{group} {n}"))
        .collect();
    if groups.len() > SUMMARY_GROUPS {
        named.push(format!("+{} more", groups.len() - SUMMARY_GROUPS));
    }
    let files = if staged.len() == 1 { "file" } else { "files" };
    format!(
        "{program} save: {} {files} ({})",
        staged.len(),
        named.join(", ")
    )
}

/// What a plane path is part of, as a person would name it: a persona's memory, a
/// workspace's todos, the dispatch log, a skill by its folder's name (`skill deploy`,
/// `ops skill deploy`, SK-29) — or, for anything else, its top directory.
fn group_of(path: &str) -> String {
    if let Some(skill) = crate::planechange::skill_at(path) {
        let owner = match &skill.whose {
            purlis_skills::Whose::Project => String::new(),
            purlis_skills::Whose::Workspace(name) | purlis_skills::Whose::Persona(name) => {
                format!("{name} ")
            }
        };
        return match skill.folder {
            Some(folder) => format!("{owner}skill {folder}"),
            None => format!("{owner}skills"),
        };
    }
    let parts: Vec<&str> = path.split('/').collect();
    match parts.as_slice() {
        ["personas", "_dispatch", ..] => "dispatch".into(),
        ["personas", "_skills", ..] => "skills".into(),
        ["personas", who, kind @ ("memory" | "refs"), _, ..] => format!("{who} {kind}"),
        ["personas", who, _, ..] => format!("{who} persona"),
        [
            "workspaces",
            ws,
            kind @ ("memory" | "todos" | "changes" | "pieces" | "refs"),
            _,
            ..,
        ] => {
            format!("{ws} {kind}")
        }
        ["workspaces", ws, _, ..] => format!("{ws} workspace"),
        [only] => (*only).to_string(),
        [top, ..] => (*top).to_string(),
        [] => String::new(),
    }
}

/// A save refused because a file is not the one file on disk ([`ondisk`]): `header`, then a
/// line for each path, then what became of them.
fn refuse_on_disk(header: &str, refusal: ondisk::Refusal, attempt: &mut Attempt, say: Sink) -> u8 {
    say(Say::Fail(header.to_owned().into()));
    for line in refusal.named {
        say(Say::Fail(format!("  {line}").into()));
    }
    say(Say::Info(refusal.then.into()));
    attempt.outcome = "blocked";
    attempt.detail = ondisk::NOT_AS_STAGED.into();
    1
}

/// [`refuse_on_disk`] for what is held back once staged.
fn refuse_not_as_staged(refusal: ondisk::Refusal, attempt: &mut Attempt, say: Sink) -> u8 {
    refuse_on_disk(
        "Refusing to save — a staged file is not the one file on disk:",
        refusal,
        attempt,
        say,
    )
}

fn commit_push(
    request: &Request,
    plane: &crate::planesave::Plane,
    staging: Staging<'_>,
    trigger: Trigger,
    pulls: Pulls,
    attempt: &mut Attempt,
    say: Sink,
) -> u8 {
    let root = request.root;
    let caller = &trigger.caller();
    // `--sign` asks for it this once; `[plane] sign` asks for it every time.
    // A save for a chat is never signed, whatever `--sign` or `[plane] sign` says: the
    // person's key signs only the person's own saves, from the window or a terminal.
    let asked_to_sign = request.sign || plane.sign.value;
    let sign = asked_to_sign && !request.for_a_chat;
    if asked_to_sign && request.for_a_chat {
        say(Say::Info(SIGN_LEFT_FOR_A_CHAT.into()));
    }
    if let Staging::Add(add_cmd) = staging
        && stages_the_whole_tree(add_cmd)
    {
        // BEFORE the git-repo check and before any staging: a refusal that has already run
        // `git add -A` has done the damage and merely declined to name it.
        if let Some(tree) = tree_of(root, request.cwd) {
            let tree = tree.display();
            say(Say::Fail(format!(
                "Refusing to stage all of {} — you are standing in {tree}, a linked worktree of \
                 it. Committing every change in a tree you are not in would take that tree's \
                 uncommitted work under your message, and leave your own work here unsaved.",
                root.display()
            ).into()));
            say(Say::Info(
                format!("  your own work:   git -C {tree} add -A && git -C {tree} commit").into(),
            ));
            say(Say::Info(
                format!(
                    "  the plane's own: run `purlis save` from {}",
                    root.display()
                )
                .into(),
            ));
            say(Say::Info(format!(
                "  you really do mean this tree: PURLIS_ROOT={tree} CHARTER_ROOT={tree} purlis save"
            ).into()));
            return 1;
        }
        // A SECOND ROUTE, not a widening of the first. A clone has a real `.git` directory, so
        // `tree_of` answers `None` here and must keep doing so. REFUSE rather than commit the
        // inner plane instead: committing the inner one would make `save` disagree with every
        // other command about which plane it acts on, and committing the outer one is the
        // defect. So charter names both trees and lets the caller say which they meant.
        if let Some(nested) = nested_plane_in(root, request.cwd) {
            let nested = nested.display();
            say(Say::Fail(format!(
                "Refusing to stage all of {} — you are standing in {nested}, a control plane of \
                 its own under that plane's workspaces/. purlis resolves outward to the plane \
                 holding the vault, so committing every change there would take that tree's \
                 uncommitted work under your message, and leave your own work here unsaved.",
                root.display()
            ).into()));
            say(Say::Info(
                format!("  your own work:   git -C {nested} add -A && git -C {nested} commit")
                    .into(),
            ));
            say(Say::Info(
                format!(
                    "  the plane's own: run `purlis save` from {}",
                    root.display()
                )
                .into(),
            ));
            say(Say::Info(
                format!(
                    "  you really do mean this plane: PURLIS_ROOT={nested} CHARTER_ROOT={nested} \
                 purlis save"
                )
                .into(),
            ));
            return 1;
        }
        refresh_merge_rules(root);
    }

    // A plane is not always a git repo: `charter init` in a fresh directory does not run `git
    // init`, and that is the README's own 60-second path. Every git call below tolerates a
    // non-zero exit, so without this the add failed silently, the probe answered "no
    // difference", and charter printed `✓ Committed : charter save: 0 file(s)` over a plane
    // with no history at all.
    let found = git::run(root, &["rev-parse", "--git-dir"], git::READ);
    let Some(found) = found.ok().filter(git::Run::ok) else {
        say(Say::Fail(
            format!(
                "{} is not a git repository, so there is nothing to commit to.",
                root.display()
            )
            .into(),
        ));
        say(Say::Info(
            "  purlis init does not create one. Run: git init && git remote add origin <url>  \
             — personas and memory are meant to be committed and shared."
                .into(),
        ));
        return 1;
    };
    // Kept rather than thrown away with the return code it was asked for: it is where the
    // index lock lives, and for a linked worktree that is `<plane>/.git/worktrees/<name>`
    // rather than `<root>/.git` — the tree whose index this call is about.
    let named = found.line().trim();
    let git_dir = root.join(if named.is_empty() { ".git" } else { named });

    // A step purlis left part-way here is recovered first, off to the side (#5824 F3): what
    // it recovers is saved by this save, and what it cannot is said and refused below.
    recover_first(root, sign, say);

    // Before anything is staged (#433): `git add -A` in a tree git has stopped part-way
    // through a merge or rebase stages the conflict markers as the resolution, and the commit
    // lands them. Refused whatever started the save — this command, the window's button,
    // auto-save — and the Saving view reads the same check as Blocked ([`standing`]).
    if let Some(stopped) = gitstate::stopped(root) {
        let why = stopped.why();
        say(Say::Fail(
            format!("Not saved: in {}, {why}.", root.display()).into(),
        ));
        say(Say::Info(
            "  Nothing was staged or committed. Settle that, then save again.".into(),
        ));
        attempt.outcome = "blocked";
        attempt.detail = why;
        return 1;
    }

    // The push reads what a commit says as well as what it holds, so a message it would refuse for
    // a key is refused before there is a commit. A guess is not: the push lets one through.
    if let Some(found) = request.message.and_then(|text| {
        secrets_in("", text)
            .iter()
            .find(|one| one.certainty == secretshape::Certainty::Definite)
            .map(|one| one.kind)
    }) {
        say(Say::Fail(
            format!("Not saved: the message holds what looks like a secret ({found}).").into(),
        ));
        say(Say::Info(
            "  Nothing was staged or committed. Take it out of the message, then save again."
                .into(),
        ));
        attempt.outcome = "blocked";
        attempt.detail = "the message holds what looks like a secret".into();
        return 1;
    }

    if matches!(staging, Staging::Nothing) {
        attempt.outcome = "committed";
        attempt.commit = line_of(root, &["rev-parse", "HEAD"]);
        return carry(request, plane, sign, caller, attempt, say);
    }

    // What is held back is known before anything is staged (ADR 0141), so git is never handed it:
    // no ending of this save leaves a held file staged, or its text in the object store.
    let remembered = heldbefore::Before::of(root);
    let chose = Chosen {
        including: staging.including(),
    };
    let earlier = match staged_names(root) {
        Ok(listed) => listed,
        Err(said) => return refuse_unreadable(root, &git_dir, LISTING_STAGED, &said, say),
    };
    let mut paths = match ondisk::to_stage(root, &staging.pathspec(), ondisk::Listing::All) {
        Ok(listed) => listed,
        Err(said) => {
            unstage_flagged(root, chose, attempt, say);
            return refuse_unreadable(root, &git_dir, "staging the files failed", &said, say);
        }
    };
    paths.retain(|path| !kept_out(path));
    // One staged before this save is judged as it is staged too: a file git is told not to look
    // at on disk is staged as it was, whatever is there now.
    let as_staged = guarded(root, &earlier, &std::collections::HashSet::new(), chose).0;
    let mut asked = paths.clone();
    asked.extend(earlier.iter().filter(|path| !paths.contains(path)).cloned());
    let mut holding = blockedby::holding(root, &asked, chose);
    heldbefore::looked(root, &remembered, &asked, &holding.files, false);
    let mut unstage: Vec<&str> = earlier
        .iter()
        .map(String::as_str)
        .filter(|path| holding.leaves_out(path) || holding.indexes.contains_key(*path))
        .collect();
    unstage.extend(as_staged.iter().map(|one| one.path.as_str()));
    unstage.sort_unstable();
    unstage.dedup();
    let unstaged = if unstage.is_empty() {
        Ok(ondisk::Unstaged::default())
    } else {
        ondisk::hold_back(root, &unstage)
    };
    // One with no file left on disk was held as it was staged: this save says so and journals it,
    // and it is not among the files left on disk.
    let gone: Vec<HeldFile> = as_staged
        .iter()
        .filter(|one| one.reason == HeldFor::Value)
        .filter(|one| std::fs::symlink_metadata(root.join(&one.path)).is_err())
        .cloned()
        .collect();
    // One the staging takes again is judged by what is on disk, which is then what is staged.
    holding.files.extend(
        as_staged
            .into_iter()
            .filter(|one| !paths.contains(&one.path) && !gone.contains(one))
            .filter(|one| !holding.files.iter().any(|held| held.path == one.path))
            .collect::<Vec<_>>(),
    );
    if !holding.files.is_empty() {
        say_held(&holding.files, say);
    }
    attempt.held = Some(holding.files.iter().cloned().chain(gone).collect());
    attempt.looked = (!matches!(staging, Staging::Add(_))).then_some(asked);
    match unstaged {
        Ok(unstaged) => say_unstaged(root, &unstaged, say),
        Err(said) => return refuse_still_staged(&said, attempt, say),
    }

    // Before anything is staged, too: a file the staging would take that has a second name
    // refuses the save here, so its bytes never reach the object store ([`ondisk`]).
    if let Some(refusal) =
        ondisk::refused_ahead(&ondisk::second_names_ahead(root, &staging.pathspec()))
    {
        return refuse_on_disk(
            "Refusing to save — a file to be saved is not the one file on disk:",
            refusal,
            attempt,
            say,
        );
    }

    #[cfg(test)]
    tests::before_the_add(root);
    // Each file is staged from one open descriptor, the whole tree's as a named path's, so a
    // file with a second name is never hashed into the object store ([`ondisk::stage_named`]).
    // One inside what a save never stages is left out by [`kept_out`], as the whole tree's
    // pathspec leaves it out. **Staging's failure is the whole fix**: under a held
    // `.git/index.lock` git stages nothing, and the probe below would then answer 0, because
    // there is no difference between HEAD and an index nothing was written to.
    let staged = ondisk::stage_named(
        root,
        &staging.pathspec(),
        |path| kept_out(path) || holding.leaves_out(path),
        |path| {
            holding
                .indexes
                .get(path)
                .map(|text| text.clone().into_bytes())
        },
    );
    let held = match staged {
        Ok(held) => held,
        Err(said) => {
            unstage_flagged(root, chose, attempt, say);
            return refuse_unreadable(root, &git_dir, "staging the files failed", &said, say);
        }
    };
    #[cfg(test)]
    tests::after_the_add(root);
    // A file whose own descriptor showed a second name was not staged, and is refused as one
    // found once staged is.
    if let Some(refusal) = ondisk::refused(root, &Ok(held)) {
        unstage_flagged(root, chose, attempt, say);
        return refuse_not_as_staged(refusal, attempt, say);
    }

    // Three outcomes, and `diff --quiet` has always answered in three: 0 for no difference, 1
    // for a difference, anything else for a failure. Read as `== 0` / else, the third collapsed
    // into the second and reached `git commit` with a message about zero files.
    let probe = match git::run(root, &["diff", "--cached", "--quiet"], git::READ) {
        Ok(run) => run,
        Err(unavailable) => {
            unstage_flagged(root, chose, attempt, say);
            return refuse_unreadable(
                root,
                &git_dir,
                "`git diff --cached --quiet` could not be run",
                &unavailable.to_string(),
                say,
            );
        }
    };
    match probe.code {
        Some(0) => {
            return nothing_to_commit(request, plane, sign, caller, pulls, attempt, say);
        }
        Some(1) => {}
        other => {
            unstage_flagged(root, chose, attempt, say);
            return refuse_unreadable(
                root,
                &git_dir,
                &format!(
                    "`git diff --cached --quiet` exited {}",
                    other.map_or_else(|| "None".to_string(), |c| c.to_string())
                ),
                &gitstate::said(&probe),
                say,
            );
        }
    }
    let mut staged = match staged_paths(root) {
        Ok(listed) => listed,
        Err(said) => {
            unstage_flagged(root, chose, attempt, say);
            return refuse_unreadable(root, &git_dir, LISTING_STAGED, &said, say);
        }
    };

    attempt.files = staged.len();
    show_what_is_staged(root, &staged, say);
    // Each staged file is the one name it has on disk, as the readers ask of a file: asked now.
    // A row with a second name, changed since it was staged, or gone is taken out of the index,
    // and its blob out of the object store where nothing else reaches it, before the secret
    // guard below reads any blob. A row git does not look at is read by the guard, which names
    // what it finds, and taken out after it. What the refusal says comes
    // after the guard's own findings, so a save the guard refuses names both ([`ondisk`]).
    // An index staged without a held memory's line is not as it is on disk, and is meant not to be.
    let not_as_staged = ondisk::not_as_staged(root).map(|mut all| {
        all.retain(|one| {
            one.why != ondisk::Why::Changed || !holding.indexes.contains_key(&one.path)
        });
        all
    });
    let (first, after) = ondisk::split_for_guard(not_as_staged);
    let held_back: std::collections::HashSet<String> = first
        .as_ref()
        .map(|held| held.iter().map(|one| one.path.clone()).collect())
        .unwrap_or_default();
    let refused_first = ondisk::refused(root, &first);
    #[cfg(test)]
    tests::at_the_secret_guard(root);

    // The secret guard again, over what is staged now: a file that changed between the look above
    // and its staging is held back by what git holds of it. Asked by both names of a file that was
    // moved: the allowlist's old name is a change to it too.
    let names = match staged_names(root) {
        Ok(listed) => listed,
        Err(said) => {
            unstage_flagged(root, chose, attempt, say);
            return refuse_unreadable(root, &git_dir, LISTING_STAGED, &said, say);
        }
    };
    let (mut late, skipped) = guarded(root, &names, &held_back, chose);
    let refusal = ondisk::Refusal::joined(refused_first, ondisk::refused(root, &Ok(after)));
    if !skipped.is_empty() {
        say(Say::Info(
            "Not scanned for secrets — git calls it binary, or it is over 10 MB:".into(),
        ));
        for (path, why) in &skipped {
            say(Say::Info(
                format!("  {} ({why})", shown::readable(path, shown::DISPLAY_LIMIT)).into(),
            ));
        }
    }
    // Out of the index before anything else is said or done, so nothing after this commits one.
    if !late.is_empty() {
        // Its old name stays committed, as one's held before the staging does.
        let removed = ondisk::listed(
            root,
            &[
                "diff",
                "--cached",
                "--name-only",
                "-z",
                "--no-renames",
                "--diff-filter=D",
            ],
        );
        let taken_out = removed.inspect_err(|_| {
            // Refused below, and still with none of them left staged.
            let paths: Vec<&str> = late.iter().map(|one| one.path.as_str()).collect();
            let _ = ondisk::hold_back(root, &paths);
        });
        let taken_out = taken_out.and_then(|removed| {
            movedfrom::name_before(root, &mut late, &removed.iter().collect::<Vec<_>>());
            let paths: Vec<&str> = late
                .iter()
                .flat_map(|one| [Some(one.path.as_str()), one.was.as_deref()])
                .flatten()
                .collect();
            ondisk::hold_back(root, &paths)
        });
        say_held(&late, say);
        attempt
            .held
            .get_or_insert_default()
            .extend(late.iter().cloned());
        match taken_out {
            Ok(unstaged) => say_unstaged(root, &unstaged, say),
            Err(said) => return refuse_still_staged(&said, attempt, say),
        }
    }
    if let Some(refusal) = refusal {
        return refuse_not_as_staged(refusal, attempt, say);
    }
    if !late.is_empty() {
        // Asked again rather than filtered: a rename's old name is listed only once its new one
        // is out.
        staged = match staged_paths(root) {
            Ok(listed) => listed,
            Err(said) => return refuse_unreadable(root, &git_dir, LISTING_STAGED, &said, say),
        };
        attempt.files = staged.len();
        if staged.is_empty() {
            return nothing_to_commit(request, plane, sign, caller, pulls, attempt, say);
        }
    }

    let msg = match request.message {
        Some(text) if !text.is_empty() => text.to_string(),
        _ => summary(&staged, crate::names::BINARY.writes_for(root)),
    };
    // The agent run's trailers (GL-8, V67), appended by charter itself and never through git's
    // `--trailer`, which reads trailer configuration and reformats the message's own lines.
    let msg = match request.provenance {
        Some(p) => crate::provenance::append(&msg, &p.trailers(plane.assisted_by.value), None),
        None => msg,
    };
    // Unsigned by default so a signer never hangs; `--sign` opts in. `-c` on the command line
    // beats the operator's global `commit.gpgsign = true`, which is the whole point: their
    // preference keeps working everywhere else on their machine, and inside the plane the
    // command-line value wins.
    let mut commit: Vec<&str> = vec!["-c", gpgsign(sign)];
    commit.extend(["commit", "-q", "-m", msg.as_str()]);
    let committed = git::run(root, &commit, WRITE);
    let still_staged = |root: &Path| {
        git::run(root, &["diff", "--cached", "--quiet"], git::READ).is_ok_and(|r| !r.ok())
    };
    if sign && still_staged(root) {
        // Asked to sign — `--sign`, or `[plane] sign` — and the signer refused. There is no
        // unsigned retry: an unsigned commit is exactly what the operator asked charter not to
        // make, and the next push would carry it to the remote (ADR 0051).
        let signer = committed
            .map(|run| signer_said(&run.err))
            .unwrap_or_default();
        let why = if signer.is_empty() {
            "purlis could not sign the commit".to_string()
        } else {
            format!("purlis could not sign the commit: {signer}")
        };
        say(Say::Fail(
            format!(
                "{why} — {} staged but not committed.",
                files_are(staged.len())
            )
            .into(),
        ));
        say(Say::Info(
            "  Fix the signer, or set sign = false under [plane], then save again.".into(),
        ));
        attempt.detail = why;
        return 1;
    }
    // Still staged = nothing was committed. Reporting success here is how a
    // failed commit became `✓ Committed :` with an empty sha — the sha was empty precisely
    // BECAUSE there was no commit, and that was the only visible symptom.
    if still_staged(root) {
        say(Say::Fail(
            format!(
                "git commit failed — {} staged but not committed.",
                files_are(staged.len())
            )
            .into(),
        ));
        say(Say::Info(
            format!(
                "  Run `git -C {} status` to see why; purlis has left them staged.",
                root.display()
            )
            .into(),
        ));
        return 1;
    }
    attempt.outcome = "committed";
    attempt.commit = git::run(root, &["rev-parse", "HEAD"], git::READ)
        .ok()
        .map(|r| r.line().trim().to_string())
        .filter(|sha| !sha.is_empty());
    let short = git::run(root, &["rev-parse", "--short", "HEAD"], git::READ)
        .map(|r| r.line().trim().to_string())
        .unwrap_or_default();
    // Names the TREE. charter #806 lived for months because it did not: a commit landing in
    // the plane's clone while the operator stood in a worktree read exactly like a commit
    // landing where they meant.
    say(Say::Done(
        format!(
            "Committed {short} in {}: {msg}  ({})",
            root.display(),
            counted(staged.len(), "file", "files")
        )
        .into(),
    ));

    if let Err(code) = bring_in_first(request, plane, sign, caller, pulls, attempt, say) {
        return code;
    }
    carry(request, plane, sign, caller, attempt, say)
}

/// **The remote's commits, brought in between a save's commit and its push** (ADR 0141), as
/// `pulls` says. `Err` is the exit status of a save that goes no further: the remote could not
/// be asked, or the two sides do not go together by themselves. What was committed stays.
///
/// The person's folder is written only once the commits are known to fit: a conflict is met off
/// to the side, and the first commit that changes a file with unsaved changes, such as one this
/// save holds back, waits with every commit after it ([`update::reach`]). Nothing is pushed then,
/// since the remote would refuse it.
///
/// In a request mode the project's own commits go through its request ([`prsave`]), so only a
/// project with none of its own, or whose request merged, moves here.
fn bring_in_first(
    request: &Request,
    plane: &crate::planesave::Plane,
    sign: bool,
    caller: &forge::Caller,
    pulls: Pulls,
    attempt: &mut Attempt,
    say: Sink,
) -> Result<(), u8> {
    use crate::planesave::Mode;
    let root = request.root;
    let asked = pulls == Pulls::Asked;
    let by_request = plane.mode.value.is_some_and(Mode::opens_a_pr);
    let pushes = !request.no_push
        && !by_request
        && plane.mode.value != Some(Mode::Commit)
        && origin_https(root).is_some();
    if pulls == Pulls::No || request.for_a_chat || !(asked || pushes) {
        return Ok(());
    }
    let here = line_of(root, &["rev-parse", "--abbrev-ref", "HEAD"]).unwrap_or_default();
    let branch = plane.branch.value.clone().unwrap_or_else(|| here.clone());
    if let Err(why) = fetch_branch(root, &branch) {
        if asked {
            say(Say::Fail(format!("Could not pull the plane: {why}").into()));
            attempt.detail = why;
            return Err(1);
        }
        say(Say::Warn(
            format!("Could not ask the remote what is new: {why}").into(),
        ));
        return Ok(());
    }
    let theirs = format!("refs/remotes/origin/{branch}");
    let behind = count(root, &format!("HEAD..{theirs}")).unwrap_or(0);
    if behind == 0 {
        if asked {
            say(Say::Info("Nothing incoming.".into()));
        }
        return Ok(());
    }
    let commits = |n: u32| counted(n, "incoming commit", "incoming commits");
    let waits = |why: String, say: Sink| {
        say(Say::Warn(
            format!("{} not brought in: {why}.", commits(behind)).into(),
        ));
        Ok(())
    };
    if here != branch {
        // The push says so itself; nothing else would say it of a pull.
        return if asked {
            waits(Held::OffTarget { here, branch }.why(), say)
        } else {
            Ok(())
        };
    }
    let request_is = if by_request {
        prsave::settle(root, plane, &branch, sign, None, caller, &mut |_| {})
    } else {
        prsave::Settled::Nothing
    };
    // What stopped the request stops the save here, as it stops a push: a push after it would ask
    // again, know no request any more, and open a new one in this same run.
    if let prsave::Settled::Blocked(stopped) = &request_is
        && !request.no_push
    {
        say(Say::Fail(
            format!(
                "Blocked: {} not brought in and nothing pushed: {}.",
                commits(behind),
                stopped.detail
            )
            .into(),
        ));
        attempt.ended(stopped);
        return Err(0);
    }
    let settled = request_is == prsave::Settled::Moved;
    let mine = count(root, &format!("{theirs}..HEAD")).unwrap_or(0);
    let reach = if settled {
        // The merged request moved it.
        update::Reach::default()
    } else {
        match update::reach(root, &theirs) {
            Ok(reach) => reach,
            // The push goes on, and stops in the same words where the remote has moved.
            Err(why) => return waits(said_unread(&why), say),
        }
    };
    if let Some(to) = reach.to.as_deref().filter(|_| mine == 0) {
        let stops = sandbox_would_stop(root, to);
        if !stops.is_empty() {
            return waits(Held::Sandbox(stops).why(), say);
        }
        // Untimed: a merge checks out a tree, and a killed one leaves it half-written.
        let refused =
            match git::run_untimed(root, &["merge", "--ff-only", "--no-overwrite-ignore", to]) {
                Ok(run) if run.ok() => None,
                Ok(run) => Some(tail(&run)),
                Err(unavailable) => Some(unavailable.to_string()),
            };
        if let Some(refused) = refused {
            return waits(Held::Refused(refused).why(), say);
        }
    } else if by_request && !settled && mine > 0 {
        let why = match request_is {
            // The push asks the same and says why it waits.
            prsave::Settled::Waiting(why) | prsave::Settled::Unknown(why)
                if !why.is_empty() && !request.no_push =>
            {
                return Ok(());
            }
            // What stopped the request is why they wait, and a save that pushes nothing has no
            // later step that says it.
            prsave::Settled::Blocked(PushResult { detail: why, .. })
            | prsave::Settled::Waiting(why)
            | prsave::Settled::Unknown(why)
                if !why.is_empty() =>
            {
                why
            }
            _ => format!(
                "this project's own commits go through its {}, which brings them in",
                forge::request_words_of(root, root).request_noun()
            ),
        };
        return waits(why, say);
    } else if let Some(to) = &reach.to {
        let head_now = || line_of(root, &["rev-parse", "--verify", "-q", "HEAD^{commit}"]);
        let Some(head) = head_now() else {
            return waits("git could not read the commits".into(), say);
        };
        if let Some(stopped) = replayed_onto(root, &branch, &head, to, sign, WRITE, say) {
            attempt.ended(&stopped);
            return Err(0);
        }
        // The record there was is about a commit the replay rewrote.
        forget_replayed_push(root);
        attempt.commit = head_now();
    }
    let left = if settled {
        0
    } else {
        count(root, &format!("HEAD..{theirs}")).unwrap_or(0)
    };
    if behind > left {
        say(Say::Done(
            format!("Brought in {}.", commits(behind - left)).into(),
        ));
    }
    if reach.waits_for.is_empty() {
        return Ok(());
    }
    let held = held_now_among(root, &reach.waits_for);
    let detail = if held.is_empty() {
        said_in_the_way(&reach.waits_for)
    } else {
        said_waits_on(&held)
    };
    say(Say::Warn(
        format!("{} not brought in: {detail}.", commits(left)).into(),
    ));
    if !pushes {
        // A commit goes no further here, or goes through its request, which nothing holds up.
        return Ok(());
    }
    attempt.outcome = if held.is_empty() { "failed" } else { "blocked" };
    if held.is_empty() {
        say(Say::Info(IN_THE_WAY_NEXT.into()));
        // As [`left_waiting`] does: a push that did not land, where there was one to make.
        if mine > 0
            && let Some(head) = line_of(root, &["rev-parse", "HEAD"])
        {
            let stopped = PushResult {
                detail: detail.clone(),
                ..PushResult::of(Outcome::Failed, &branch)
            };
            said_if_unrecorded(record_push(root, stopped, &head), say);
        }
    }
    attempt.detail = detail;
    Err(0)
}

/// Takes what is staged and flagged out of the index and the object store, for a save about to
/// refuse for another reason, so that no refusal after the save began to look leaves it there.
///
/// A save refused before it looks at any file (git stopped part-way through a merge, a project
/// purlis may not write) leaves the index as the person has it: nothing is committed or sent, and
/// what is staged there is theirs to finish.
fn unstage_flagged(root: &Path, chose: Chosen<'_>, attempt: &mut Attempt, say: Sink) {
    let staged = match staged_names(root) {
        Ok(listed) => listed,
        Err(said) => {
            say(Say::Warn(
                format!("git could not say what is staged ({said}), so nothing was unstaged.")
                    .into(),
            ));
            return;
        }
    };
    let flagged = guarded(root, &staged, &std::collections::HashSet::new(), chose).0;
    if flagged.is_empty() {
        return;
    }
    let paths: Vec<&str> = flagged.iter().map(|one| one.path.as_str()).collect();
    let taken_out = ondisk::hold_back(root, &paths);
    say_held(&flagged, say);
    match taken_out {
        Ok(unstaged) => say_unstaged(root, &unstaged, say),
        Err(said) => say(Say::Warn(
            format!("git could not take what is held back out of the index ({said}).").into(),
        )),
    }
    attempt.held.get_or_insert_default().extend(flagged);
}

/// Refuses a save whose held files git could not take out of the index: a commit would carry them.
fn refuse_still_staged(said: &str, attempt: &mut Attempt, say: Sink) -> u8 {
    say(Say::Fail(
        format!(
            "Refusing to save — git could not take what is held back out of the index ({said}). \
             Nothing was committed."
        )
        .into(),
    ));
    attempt.outcome = "blocked";
    attempt.detail = "what is held back is still staged".into();
    1
}

/// **The secret guard over what is staged**: each of `staged` a save holds back for what the index
/// has of it, and each it commits unread, with why. `not_asked` are no longer staged.
///
/// **It reads the STAGED BLOB, which is the thing about to be committed** (M3). Reading the
/// working-tree file instead asked about bytes that need not be the bytes of the commit, and the
/// gap is not theoretical — measured with git 2.50.1:
///
/// ```text
/// git add <memory file with the secret in it>
/// git update-index --skip-worktree <that file>     # `add -A` now skips it
/// printf 'clean\n' > <that file>
/// ```
///
/// leaves the secret in the index, `clean` on disk, and the row still listed by
/// `diff --cached --name-only`. `git show :<path>` asks the index instead. It also answers for a
/// row with no file on disk at all.
fn guarded(
    root: &Path,
    staged: &[String],
    not_asked: &std::collections::HashSet<String>,
    chose: Chosen<'_>,
) -> (Vec<HeldFile>, Vec<(String, &'static str)>) {
    let (mut flagged, mut skipped) = (Vec::new(), Vec::new());
    if staged.is_empty() {
        return (flagged, skipped);
    }
    // A path the save DELETES carries no content to disclose, and has no staged blob to read:
    // asked for one, the guard below would refuse every save that removes a memory — which is
    // what going LOCAL does to a workspace's (charter-app#301).
    let deleted: std::collections::HashSet<String> = git::run(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "-z",
            "--no-renames",
            "--diff-filter=D",
        ],
        git::READ,
    )
    .map(|r| {
        r.out
            .split('\0')
            .filter(|l| !l.trim().is_empty())
            .map(str::to_string)
            .collect()
    })
    .unwrap_or_default();
    let mut to_read: Vec<&String> = Vec::new();
    for path in staged.iter().filter(|path| !not_asked.contains(*path)) {
        // Asked before whether it is deleted: taking the allowlist away changes it too.
        if crate::scanallow::is_the_file(path) {
            flagged.push(HeldFile::whole(path, HeldFor::Allowlist));
            continue;
        }
        if deleted.contains(path) {
            continue;
        }
        // What is committed for a link outside memory and refs is the link, a path and no
        // text of its target: that path is what is read. A directory is a nested repository's
        // gitlink, a commit id, with no blob to scan. A memory or ref link goes on to be held back.
        if !memory_or_ref(path)
            && let Ok(found) = std::fs::symlink_metadata(root.join(path))
        {
            if found.is_dir() {
                continue;
            }
            if found.file_type().is_symlink() {
                to_read.push(path);
                continue;
            }
        }
        if let Some(why) = not_read(root, path) {
            flagged.push(HeldFile::whole(path, why));
            continue;
        }
        to_read.push(path);
    }
    let blobs = staged_blobs(root, &to_read);
    let (held, unread) = guarded_blobs(root, to_read.iter().copied().zip(blobs), chose);
    flagged.extend(held);
    skipped.extend(unread);
    (flagged, skipped)
}

/// [`guarded`] of `blobs`, each the text git has for a path: `None` for one it could not show.
fn guarded_blobs<'p>(
    root: &Path,
    blobs: impl Iterator<Item = (&'p String, Option<Vec<u8>>)>,
    chose: Chosen<'_>,
) -> (Vec<HeldFile>, Vec<(String, &'static str)>) {
    let (mut flagged, mut skipped) = (Vec::new(), Vec::new());
    // Read once, and only for a save that found something.
    let allowlist = std::cell::OnceCell::new();
    let held_before = std::cell::OnceCell::new();
    for (path, blob) in blobs {
        // A row purlis could not read what is staged for is not one it commits unexamined.
        //
        // **No test reaches this, and that is measured rather than assumed**: a sha that is not
        // in the object store does not survive the staging before it, and what is left is a `git
        // show` that fails for a reason a fixture cannot manufacture (a corrupt object store, the
        // deadline, git gone from PATH mid-command). Deleting it therefore turns nothing red.
        let Some(blob) = blob else {
            flagged.push(HeldFile::whole(path, HeldFor::Unreadable));
            continue;
        };
        let size = u64::try_from(blob.len()).unwrap_or(u64::MAX);
        // Asked again of what is staged: a file the person includes may have grown since.
        if !chose.holds_for_size(path) && heldacts::include_refused(root, size).is_some() {
            flagged.push(HeldFile::whole(path, HeldFor::Large(size)));
            continue;
        }
        let found = match found_in(path, &blob) {
            Ok(found) => found,
            // Held for a value before, and still held: see [`blockedby::holding`].
            Err(_)
                if held_before
                    .get_or_init(|| heldbefore::Before::of(root))
                    .has(path) =>
            {
                flagged.push(HeldFile::whole(path, HeldFor::Unreadable));
                continue;
            }
            Err(why) => {
                if blob.len() > SCAN_LIMIT && chose.holds_for_size(path) && !in_head(root, path) {
                    flagged.push(HeldFile::whole(path, HeldFor::Large(size)));
                } else {
                    skipped.push((path.clone(), why));
                }
                continue;
            }
        };
        if !found.is_empty() {
            let allowlist = allowlist.get_or_init(|| crate::diffscan::allowlist_at_head(root));
            flagged.extend(HeldFile::of(path, &not_allowed(allowlist, path, &found)));
        }
    }
    (flagged, skipped)
}

/// A save with nothing to commit: the tree is clean, or every change in it is held back
/// ([`Attempt::held`]). It never makes an empty commit, and still carries on commits this machine
/// has not saved yet.
fn nothing_to_commit(
    request: &Request,
    plane: &crate::planesave::Plane,
    sign: bool,
    caller: &forge::Caller,
    pulls: Pulls,
    attempt: &mut Attempt,
    say: Sink,
) -> u8 {
    let root = request.root;
    if let Err(code) = bring_in_first(request, plane, sign, caller, pulls, attempt, say) {
        // Nothing was saved where every changed file is held back, whatever else stopped.
        let all_held = attempt.held.as_ref().is_some_and(|held| !held.is_empty());
        return if all_held { 1 } else { code };
    }
    // Commits a save of an explicit pushing mode left behind — pushed at quit past its bound, or
    // made by an agent with plain git — are carried on by the next save, which is what a
    // launch's save is for (ADR 0051). A plane that names no mode keeps `charter save`'s
    // recorded answer.
    // In a request mode, a known PR is settled by any save, so a clean `charter save` is how a
    // plane with auto-save off moves onto its merged PR.
    let pr_known = plane
        .mode
        .value
        .is_some_and(crate::planesave::Mode::opens_a_pr)
        && prsave::knows_a_pr(root);
    // The person's own press in the window carries a mode-less plane's commits too, and so does a
    // save that has just replayed them: the record that would have carried them on was about the
    // commits it rewrote.
    let replayed = attempt.commit.is_some();
    let pressed = replayed || caller.surface() == forge::backend::Surface::Window;
    let unpushed = unpushed(root, plane, pressed);
    if !request.no_push && (unpushed.is_some() || pr_known) {
        say(Say::Info(match unpushed {
            Some(n) => format!(
                "Nothing new to commit — carrying on {} this machine has not saved yet.",
                counted(n, "commit", "commits")
            )
            .into(),
            None => format!(
                "Nothing new to commit — asking after the open {}.",
                forge::request_words_of(root, root).request_noun()
            )
            .into(),
        }));
        attempt.outcome = "committed";
        attempt.commit = git::run(root, &["rev-parse", "HEAD"], git::READ)
            .ok()
            .map(|r| r.line().trim().to_string())
            .filter(|sha| !sha.is_empty());
        return carry(request, plane, sign, caller, attempt, say);
    }
    if let Some(held) = attempt.held.as_deref().and_then(blockedby::said) {
        say(Say::Fail(
            format!("Nothing was saved: {HELD_BACK}, {held}.").into(),
        ));
        // Not a failure, and said apart from one: the save did all it may.
        attempt.outcome = "held";
        attempt.detail = HELD_BACK.into();
        return 1;
    }
    attempt.outcome = "skipped";
    say(Say::Info(
        "Nothing to save — the control-plane working tree is clean.".into(),
    ));
    0
}

/// How many commits a clean plane has that its mode would still push: `None` unless the plane
/// names a mode past `commit` and the target branch on the remote lacks commits HEAD has —
/// and, in a request mode, the pull request does not already carry HEAD. A plane that names no
/// mode counts too when the window's Save was `pressed`, or this save replayed those commits, or
/// while its last push stopped and has not landed ([`retries_its_push`]): the window never answers "nothing to save" while the
/// remote lacks commits HEAD has (qw382).
/// `1 file is`, `3 files are`: what a failed commit left staged.
pub(crate) fn files_are(n: usize) -> String {
    format!("{} {}", counted(n, "file", "files"), plural(n, "is", "are"))
}

fn unpushed(root: &Path, plane: &crate::planesave::Plane, pressed: bool) -> Option<u32> {
    use crate::planesave::Mode;
    let mode = match plane.mode.value {
        Some(mode @ (Mode::Push | Mode::Pr | Mode::PrMerge)) => mode,
        None if pressed || retries_its_push(root) => Mode::Push,
        _ => return None,
    };
    let branch = match &plane.branch.value {
        Some(branch) => branch.clone(),
        None => git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
            .ok()?
            .line()
            .trim()
            .to_string(),
    };
    let ahead = count(root, &format!("refs/remotes/origin/{branch}..HEAD"))?;
    if ahead == 0 {
        return None;
    }
    if mode.opens_a_pr()
        && let Some(rec) = unlanded(root)
        && rec.get("outcome").and_then(serde_json::Value::as_str) == Some("pr-open")
    {
        let head = git::run(root, &["rev-parse", "HEAD"], git::READ)
            .map(|r| r.line().trim().to_string())
            .unwrap_or_default();
        if rec.get("head").and_then(serde_json::Value::as_str) == Some(head.as_str()) {
            return None;
        }
    }
    Some(ahead)
}

/// Take a plane whose work is committed as far as its mode goes: nowhere, a push to the target
/// branch, or the save branch and its pull request.
fn carry(
    request: &Request,
    plane: &crate::planesave::Plane,
    sign: bool,
    caller: &forge::Caller,
    attempt: &mut Attempt,
    say: Sink,
) -> u8 {
    let root = request.root;
    if request.no_push {
        say(Say::Info("Skipped push (--no-push).".into()));
        return 0;
    }
    let file = plane.mode.source.file().unwrap_or("default");
    let key = if plane.from_share {
        "[memory] share"
    } else {
        "[plane] mode"
    };
    if plane.mode.value == Some(crate::planesave::Mode::Commit) {
        say(Say::Info(
            format!("Not pushed: {key} is commit ({file}).").into(),
        ));
        return 0;
    }
    let pr_mode = plane
        .mode
        .value
        .is_some_and(crate::planesave::Mode::opens_a_pr);
    if !pr_mode && origin_https(root).is_none() {
        say(Say::Warn(
            "origin isn't on a forge purlis knows (gitlab.com/github.com/…) — committed \
             locally; push manually."
                .into(),
        ));
        return 0;
    }
    // rc 1 only when the commit reached NOWHERE — a pull-request branch that also failed. An
    // ordinary push failure has been reported and stays rc 0: `charter save` having committed
    // successfully is not a failed command.
    let target = plane.branch.value.as_deref();
    if let Some(target) = target {
        // Pushing HEAD to a branch it is not on would rebase THIS branch onto that one the
        // moment the remote moved — replaying its history there and rewriting it here. Nothing
        // rewrites anyone's history (ADR 0051): the commit stays, and the operator says which
        // branch they meant.
        let here = git::run(root, &["rev-parse", "--abbrev-ref", "HEAD"], git::READ)
            .map(|r| r.line().trim().to_string())
            .unwrap_or_default();
        if here != target {
            let why = format!("this plane is on {here}, and [plane] branch is {target}");
            say(Say::Warn(
                format!(
                    "Not pushed: {why} ({}).",
                    plane.branch.source.file().unwrap_or("default")
                )
                .into(),
            ));
            say(Say::Info(
                format!("  Check out {target}, or change [plane] branch, then save again.").into(),
            ));
            attempt.outcome = "blocked";
            attempt.detail = why;
            return 0;
        }
    }
    if pr_mode && request.for_a_chat {
        // A request's save may bring the target in, or move onto a merged request: both bring
        // the remote's commits into the project, which a save for a chat never does.
        say(Say::Info(REQUEST_FOR_A_CHAT.into()));
        attempt.outcome = "committed";
        attempt.detail = REQUEST_FOR_A_CHAT.into();
        return 0;
    }
    let pushed = if pr_mode {
        push_for_a_request(root, plane, sign, caller, say)
    } else if request.for_a_chat {
        push_head_for_a_chat(root, target, sign, say)
    } else {
        push_head(root, target, sign, say)
    };
    // The push may have rebased: the commit that landed is HEAD now.
    attempt.commit = git::run(root, &["rev-parse", "HEAD"], git::READ)
        .ok()
        .map(|r| r.line().trim().to_string())
        .filter(|sha| !sha.is_empty());
    attempt.ended(&pushed);
    u8::from(pushed.outcome == Outcome::Stranded)
}

/// Push what a save of the plane at `root` committed, as its mode says: to the target branch,
/// or — in a request mode — to the save branch, with its pull request opened or updated. What
/// quitting runs once its commit is made ([`crate::autosave::at_quit`]).
pub fn push_saved(root: &Path, sign: bool, say: Sink) -> PushResult {
    let plane = crate::planesave::Settings::read(root).plane;
    if plane
        .mode
        .value
        .is_some_and(crate::planesave::Mode::opens_a_pr)
    {
        push_for_a_request(root, &plane, sign, &forge::Caller::trigger(), say)
    } else {
        push_head(root, plane.branch.value.as_deref(), sign, say)
    }
}

mod blockedby;
mod bringin;
pub mod heldacts;
mod heldbefore;
pub mod merging;
mod movedfrom;
pub(crate) mod ondisk;
mod prsave;
pub mod recover;
mod replay;
pub mod resolve;
pub(crate) mod resolvefolder;
mod update;
pub use merging::{MergeState, Merging, Seen, changed_since};
pub use prsave::{MergedAsItStands, settled_at, stamp_is_unusable};
pub use update::{Left, Moved, TO_RESOLVE, Updated, update, update_for_a_chat};

use blockedby::Chosen;
pub use blockedby::{
    Edit, Finding, HeldFile, HeldFor, READ_AS_WRITTEN, Written, file_of as blocked_file,
    short_name, to_be_written, written,
};
pub(crate) use heldbefore::workspace_renamed;

#[cfg(test)]
mod tests;
