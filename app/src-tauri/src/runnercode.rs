// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's code on the runner its chats run on** (#2046, ADR 0078 §7): what the window
//! sends a pool's runner over the link it holds the project on, and what it fetches back.
//!
//! - **As it holds the project there**, the window sends the project's own repository: the
//!   branch it is on and its uncommitted work, less purlis's state folder and the local settings
//!   file ([`purlis_core::codelink::plane_leaves_out`]). The runner checks it out once, in
//!   `<data>/projects/<project id>`, so its chats find the project's personas, workspaces and
//!   memory as here.
//! - **Before a chat starts in a workspace there**, the window sends each of that workspace's
//!   clones the same way, so the chat works on the code as it is here, uncommitted work and all.
//! - **It fetches each clone's branches back** into `refs/remotes/<pool>/*`, and nowhere else,
//!   where Changes shows them ready to push or open as a pull request here; and, from a runner
//!   of 1.78, the turns its chats recorded there into `refs/purlis/runners/<pool>/turns/*`,
//!   where the turn diff reads them (#5427).
//!
//! What the runner held after each send is kept for the next, so a send carries only what the
//! runner lacks. It is forgotten after a send that failed, and whenever the project is held
//! again. **A repository whose holding is not known is asked of the runner** (1.100, #7866, #7186
//! Q6): the branches and snapshots it holds there, which the send leaves out, so a reconnect
//! sends nothing the runner kept. A wrong claim fails safe: a bundle names its prerequisites by
//! hash, a runner that lacks one refuses it, and a send that left anything out and was refused
//! is made again: cut beside what the runner holds where only the history below it was missing
//! (#10411), else whole. The git calls are the core's ([`purlis_core::codelink`]).
//!
//! **One send of a repository to a runner goes at a time** ([`in_its_slot`], #10411): chats that
//! start together on a runner without the project cause one whole send, and each other then sends
//! its difference.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use purlis_core::codelink::{self, Cut, Ref};
use purlis_session_protocol::session::CodeRef;

use crate::hostedsessions::{HostLink, NotSent, ThisTry};

pub(crate) mod fetchedfolders;
mod forge;
mod resume;
mod slots;
mod toolarge;
mod tries;

pub(crate) use forge::Asks as ForgeAsks;
pub(crate) use slots::{HeldSlot, Progress, Sends};
pub(crate) use toolarge::notices as too_large_to_fetch;
#[cfg(test)]
pub(crate) use toolarge::refused_for_tests;

use purlis_core::codelink::kept;
use purlis_session_protocol::code::SendId;
use purlis_session_protocol::session;
use purlis_session_protocol::steps;
use std::time::{Duration, Instant};
use tries::{Back, Budget, Over};

/// A send's link, as its tries read it (#9347).
struct Linked<'a> {
    link: &'a HostLink,
    project: &'a str,
    rel: &'a str,
}

impl Over for Linked<'_> {
    fn now(&self) -> Instant {
        Instant::now()
    }

    fn link_back(&self, until: Instant) -> Back {
        // A pause first: the refusal may come before the host's word that the link is down.
        std::thread::sleep(tries::LOOKS_AGAIN_EVERY);
        let mut waiting = None;
        let back = loop {
            if self.link.no_send_goes_on() {
                break Back::No;
            }
            if !self.link.runner_link_is_down() {
                break Back::Up;
            }
            if Instant::now() >= until {
                break Back::No;
            }
            waiting.get_or_insert_with(|| steps::begin(steps::Name::LinkWait));
            std::thread::sleep(tries::LOOKS_AGAIN_EVERY);
        };
        if let Some(step) = waiting {
            match back {
                Back::Up => step.done(),
                Back::No => step.gave_up(),
            }
        }
        back
    }

    fn runner_stopped(&self) -> bool {
        self.link.runner_has_stopped()
    }

    fn held(&self) -> Result<Vec<CodeRef>, String> {
        // A runner too old to say what it holds names nothing: it is sent again all the same.
        let held = self.link.heads_held(self.project, self.rel)?;
        Ok(held.map(|held| held.heads).unwrap_or_default())
    }

    fn pause(&self) {
        std::thread::sleep(tries::LOOKS_AGAIN_EVERY);
    }
}

/// What one send over `link` has to spend on its tries.
fn budget_of(link: &HostLink) -> Budget {
    Budget::new(link.code_tries(), Instant::now(), link.code_send_time())
}

/// [`tries::tries`] of one send of the repository at `rel` over `link`, naming `sent`.
fn tried(
    link: &HostLink,
    project: &str,
    rel: &str,
    budget: &mut Budget,
    sent: &[CodeRef],
    once: impl FnMut(Duration) -> Result<Vec<CodeRef>, NotSent>,
) -> Result<Vec<CodeRef>, NotSent> {
    let over = Linked { link, project, rel };
    let waits = link.answer_within();
    tries::tries(&over, budget, Some(sent), waits, |held| held, once)
}

/// What makes two sends of a repository the same work: the refs named, the commits left out of
/// the bundle, the paths left out of the work, and the commits it was cut at (#9929): a cut
/// bundle is another bundle than the whole history of the same refs.
fn carried_by(
    refs: &[CodeRef],
    have: &[String],
    leave_out: &[String],
    shallow: &[String],
) -> Vec<String> {
    let mut have = have.to_vec();
    have.sort();
    refs.iter()
        .map(|one| format!("ref {} {}", one.name, one.oid))
        .chain(have.iter().map(|oid| format!("have {oid}")))
        .chain(leave_out.iter().map(|path| format!("leave {path}")))
        .chain(shallow.iter().map(|oid| format!("cut {oid}")))
        .collect()
}

/// The name one bundle's send goes by, where the runner resumes one (#9355).
fn naming(link: &HostLink, bundle: Option<&Path>) -> Option<resume::Naming> {
    bundle
        .filter(|_| link.runner_resumes())
        .and_then(resume::Naming::of)
}

/// A send id as the store writes one.
fn id_of(text: &str) -> Option<SendId> {
    u128::from_str_radix(text, 16).ok().map(SendId)
}

/// **Tells the runner of every send it is still to let go of** (#9356), before anything else is
/// asked of it.
fn drops_pending(link: &HostLink) {
    let Some(store) = link.kept_code() else {
        return;
    };
    for text in store.to_drop(link.kept_for()) {
        if id_of(&text).is_none_or(|id| link.code_drop(id)) {
            store.dropped(&text);
        }
    }
}

/// **One start's send of a repository, as it is kept** (#9356).
struct Keeping<'a> {
    link: &'a HostLink,
    store: kept::Store,
    root: &'a Path,
    rel: &'a str,
}

impl<'a> Keeping<'a> {
    fn of(link: &'a HostLink, root: &'a Path, rel: &'a str) -> Option<Keeping<'a>> {
        Some(Keeping {
            store: link.kept_code().filter(|_| link.runner_resumes())?,
            link,
            root,
            rel,
        })
    }

    fn whose(&self) -> kept::For<'_> {
        kept::For {
            runner: self.link.kept_for(),
            project: self.root,
            repo: self.rel,
        }
    }

    /// Whether the last send of the repository at `rel` left its bundle kept (#10411): not one too
    /// large to keep, nor one that landed.
    fn is_kept(link: &HostLink, root: &Path, rel: &str) -> bool {
        Keeping::of(link, root, rel).is_some_and(|kept| kept.store.keeps(kept.whose()))
    }

    /// The bundle to send for `bundle`, carrying `carries`, and its name: the one kept of the
    /// same work, else `bundle`, kept now.
    fn bundle(&self, bundle: &Path, carries: &[String]) -> (PathBuf, Option<resume::Naming>) {
        let now = std::time::SystemTime::now();
        match self.store.find(self.whose(), carries, now) {
            kept::Found::Same(id, path) => {
                if let Some(naming) = id_of(&id).and_then(|id| resume::Naming::kept(id, &path)) {
                    return (path, Some(naming));
                }
            }
            kept::Found::Stale(id) => self.lets_go(&id),
            kept::Found::Nothing => {}
        }
        let naming = resume::Naming::of(bundle);
        if let Some(naming) = &naming
            && let Err(why) =
                self.store
                    .keep(self.whose(), &naming.id().to_string(), carries, bundle, now)
        {
            // Only a resume of a later Start is lost.
            tracing::warn!("purlis: a bundle could not be kept to be resumed: {why}");
        }
        (bundle.to_path_buf(), naming)
    }

    /// Has the runner let go of send `id` now, or on the next link to it.
    fn lets_go(&self, id: &str) {
        let told =
            !self.link.runner_link_is_down() && id_of(id).is_none_or(|id| self.link.code_drop(id));
        if !told && let Err(why) = self.store.drop_later(self.link.kept_for(), id) {
            tracing::warn!("purlis: a send's partial could not be noted to be dropped: {why}");
        }
    }

    /// The send named `id` ended with `failed`, or landed.
    fn ended(&self, id: Option<SendId>, failed: Option<&NotSent>) {
        let Some(failed) = failed else {
            return self.store.forget(self.whose());
        };
        let code = failed.code.as_str();
        if failed.cancelled && !failed.reached {
            self.store.forget(self.whose());
            if let Some(id) = id {
                self.lets_go(&id.to_string());
            }
        } else if [session::MISSING_BASE, session::TOO_LARGE, session::NO_ROOM].contains(&code) {
            self.store.forget(self.whose());
        }
    }
}

/// **A moving chat's conversation, sent with the waits and tries of any send** (#9347): one the
/// runner may have taken is never sent again.
pub(crate) fn send_conversation(
    link: &HostLink,
    project: &str,
    carried: &purlis_host::Carried,
    file: &Path,
) -> Result<(), NotSent> {
    let over = Linked {
        link,
        project,
        rel: "",
    };
    let waits = link.answer_within();
    let once = |_| link.send_conversation(project, carried, file);
    tries::tries(&over, &mut budget_of(link), None, waits, |_| (), once)
}

/// What a runner held of each repository after the last send, by its folder in the project
/// (empty for the project's own): the commits a next send leaves out. A repository not in it is
/// asked of the runner ([`have_of`]).
pub(crate) type Sent = Mutex<HashMap<String, Vec<String>>>;

fn code_refs(refs: Vec<Ref>) -> Vec<CodeRef> {
    refs.into_iter()
        .map(|one| CodeRef {
            name: one.name,
            oid: one.oid,
        })
        .collect()
}

fn core_refs(refs: Vec<CodeRef>) -> Vec<Ref> {
    refs.into_iter()
        .map(|one| Ref {
            name: one.name,
            oid: one.oid,
        })
        .collect()
}

fn lock(sent: &Sent) -> std::sync::MutexGuard<'_, HashMap<String, Vec<String>>> {
    sent.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **Forget what the runner held of every repository**: the project is held again, and the
/// runner may hold any of it or none, so the next send of each asks it ([`have_of`]).
pub(crate) fn forget(sent: &Sent) {
    lock(sent).clear();
}

/// **The commits a send of the repository at `rel` leaves out** (#7866): what the runner held
/// after the last send there, or, where that is not known, what the runner says it holds now.
/// A runner that can't say, or doesn't, is sent the repository whole.
fn have_of(link: &HostLink, project: &str, rel: &str, sent: &Sent) -> Vec<String> {
    if let Some(have) = lock(sent).get(rel) {
        return have.clone();
    }
    match link.heads_held(project, rel) {
        Ok(Some(held)) => held.heads.into_iter().map(|one| one.oid).collect(),
        Ok(None) => Vec::new(),
        Err(why) => {
            tracing::info!(
                "purlis: the runner did not say what it holds of {}, so it is sent whole: {why}",
                shown(rel)
            );
            Vec::new()
        }
    }
}

/// **`work`, as the one send of the repository at `rel` to `link`'s runner** (#10411): waited for
/// where another chat's goes, as [`slots`] says, by what it `sends`. A wait that ends without the
/// slot is worded by `said`, as a send that did not land is.
pub(crate) fn in_its_slot<T>(
    link: &HostLink,
    project: &str,
    rel: &str,
    sends: Sends,
    said: impl Fn(&str, &NotSent) -> String,
    work: impl FnOnce(&HeldSlot) -> Result<T, String>,
) -> Result<T, String> {
    let slot = slots::slot_of(slots::RepoThere {
        runner: link.kept_for().to_owned(),
        project: project.to_owned(),
        rel: rel.to_owned(),
    });
    match slot.take(sends, || link.stops_a_wait()) {
        slots::Waited::Held(held) => work(&held),
        slots::Waited::Stopped(why) => Err(said(rel, &why)),
        slots::Waited::OutOfTime(out) => {
            // This start is refused on that limit as the send it waited on was.
            if let Some(hit) = &out.hit {
                purlis_core::poollimits::hits_on(&hit.pool, &hit.hits);
            }
            let why = format!(
                "another chat was sending it, and that send ended: {}",
                out.why
            );
            Err(said(rel, &NotSent::from(why)))
        }
    }
}

/// **What a whole send out of its time leaves those that waited on it.**
enum Leaves {
    /// Nothing: each would send the same code from the beginning.
    Nothing,
    /// Its bundle, kept, and what the runner has of it: for a send of the same work alone, and only
    /// where this was the first way it went, as that is the one the next send begins with.
    ItsBundle,
    /// Nothing, but each would send far less than it did.
    LessToSend,
}

/// **[`whole_if_refused`] of `repo`, offering only the limits of the send that answers**, and told
/// to those that waited on `slot` where it went whole and hit the pool's Longest code send: each of
/// them would run out the same way, but for what it `leaves`. That limit is read as the one it hit,
/// never from a clock here: a runner held to whole seconds may say so first, and a send whose link
/// stayed down to the end hit none, which others' links need not share.
///
/// **Whole is what left nothing out** (#10440): one told only of commits this clone does not hold
/// carries all of it too.
fn sent_in_its_slot<T>(
    slot: &HeldSlot,
    leaves: impl FnOnce() -> Leaves,
    repo: &Path,
    have: &[String],
    cut: Cut,
    mut once: impl FnMut(&[String], Cut) -> Result<T, NotSent>,
) -> Result<T, NotSent> {
    let mut hit = None;
    let mut left_out = Vec::new();
    let answered = whole_if_refused(have, cut, |have, cut| {
        left_out = have.to_vec();
        let (answered, hit_by_it) = purlis_core::poollimits::attempt(|| once(have, cut));
        hit = hit_by_it;
        answered
    });
    if let Some(hit) = &hit {
        purlis_core::poollimits::hits_on(&hit.pool, &hit.hits);
    }
    let out_of_time = hit.as_ref().is_some_and(|hit| {
        let limit = purlis_core::poollimits::LimitId::CodeSendTime;
        hit.hits.iter().any(|one| one.limit == limit)
    });
    let whole = || {
        !left_out
            .iter()
            .any(|oid| codelink::a_held_commit(repo, oid))
    };
    if let Err(why) = &answered
        && out_of_time
        && whole()
    {
        let kept = match leaves() {
            Leaves::Nothing => false,
            Leaves::ItsBundle => left_out == have,
            Leaves::LessToSend => return answered,
        };
        slot.ran_out(slots::OutOfTime {
            why: why.why.clone(),
            hit,
            kept,
        });
    }
    answered
}

/// **`once` with what the runner holds left out, and made again where the runner refused that for
/// a base it lacks** (#7866, #9347): `missing_base`, or a runner before the typed refusals,
/// which says only `not_started`. No runner's words are read, so a claim of what the runner holds
/// that is wrong costs one send, never the send. A failure that is not the runner's (a bundle that could not be made
/// here, a send out of its time) is not made again: whole, it would fail the same way. Where
/// the send whole fails too, both are said.
///
/// **Cut beside what the runner holds before it goes whole** (#10411), where `cut` is by tips: a
/// runner that holds a tip cut lacks the history a sibling branch shares with it, but not the
/// files. Not where what it lacks is a commit it was said to hold: then nothing is known of it.
fn whole_if_refused<T>(
    have: &[String],
    cut: Cut,
    mut once: impl FnMut(&[String], Cut) -> Result<T, NotSent>,
) -> Result<T, NotSent> {
    let for_a_base = |refused: &NotSent| refused.refused && may_lack_a_base(refused);
    let first = match once(have, cut) {
        Err(first) if !have.is_empty() && for_a_base(&first) => first,
        answered => return answered,
    };
    let and_first = |again: NotSent| NotSent {
        why: format!(
            "{again}. Sent first with what the runner said it held left out, it said: {first}"
        ),
        ..again
    };
    let holds_what_it_said = !first.lacks.iter().any(|oid| have.contains(oid));
    if cut == Cut::Tips && holds_what_it_said {
        match once(have, Cut::TipsBesideHeld) {
            Err(again) if for_a_base(&again) => {}
            answered => return answered.map_err(and_first),
        }
    }
    once(&[], cut).map_err(and_first)
}

/// **A send of `refs` with no bundle that the runner did not allow** lacks those commits (#10411):
/// here they are in the history of what it holds, which it may hold cut. A runner since #10463 says
/// so itself, with `missing_base`; this is for one before it.
fn lacks_if_unbundled(why: NotSent, refs: &[CodeRef], bundled: bool) -> NotSent {
    if bundled || why.code != session::NOT_ALLOWED {
        return why;
    }
    NotSent {
        code: session::MISSING_BASE.to_owned(),
        lacks: refs.iter().map(|one| one.oid.clone()).collect(),
        ..why
    }
}

/// Whether a refusal may be of a base the runner lacks.
fn may_lack_a_base(refused: &NotSent) -> bool {
    ["", session::NOT_STARTED, session::MISSING_BASE].contains(&refused.code.as_str())
}

/// **What kind of pool and runner a transfer goes to**, as the window's line for it names them
/// (#9338, D9.1, D9.2 of the code-to-runners effort): only this desktop knows them, from the
/// runners it keeps, so its line is what tells a send that died on a fresh runner from one on a
/// kept or a successor runner, and on which kind of pool. Never the pool's or the runner's name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Bound {
    /// `docker` (this machine's), `remote-docker`, `cluster`, `ssh-host`; `none` on a link to no pool, and
    /// `unknown` where the pool is not found among those this machine keeps.
    pub(crate) pool: &'static str,
    /// `fresh` (a chat's own), `successor` (made after an update beside the runner it replaces,
    /// #2749), or `kept`; `none` on a link to no pool, and `unknown` where no runner of its name
    /// is kept.
    pub(crate) runner: &'static str,
}

/// [`Bound`] for a link the window keeps under `named` (`<pool>`, or `<pool>/<runner>`), whose
/// host said it is `reached` (its runner's name in the pool), from one reading of the runners
/// kept in `pools_in`: `unknown` for both where there is none, it cannot be read or it keeps no
/// such pool, and `unknown` for the runner where it keeps no runner of the name.
pub(crate) fn bound_of(
    pools_in: Option<&Path>,
    named: Option<&str>,
    reached: Option<&str>,
) -> Bound {
    let Some(named) = named else {
        return Bound {
            pool: "none",
            runner: "none",
        };
    };
    let (pool, runner) = named.split_once('/').unwrap_or((named, named));
    let runner = reached.unwrap_or(runner);
    let Some(bearing) =
        pools_in.and_then(|config| purlis_core::runners::bearing(config, pool, runner).ok())
    else {
        return Bound {
            pool: "unknown",
            runner: "unknown",
        };
    };
    if bearing.pool == "unknown" {
        return Bound {
            pool: "unknown",
            runner: "unknown",
        };
    }
    Bound {
        pool: bearing.pool,
        // A chat's own runner by its name in the pool, never the pool's own name: a pool may be
        // named anything, `fresh-` too.
        runner: if runner != pool && runner.starts_with("fresh-") {
            "fresh"
        } else if !bearing.kept {
            "unknown"
        } else if bearing.successor {
            "successor"
        } else {
            "kept"
        },
    }
}

/// **This app run's id in its transfer lines** (#9338): drawn once, at random, because a
/// transfer's number starts again at each run and on each desktop, so the number alone does not
/// tell two runs' transfers apart.
fn run_id() -> u64 {
    static RUN: std::sync::OnceLock<u64> = std::sync::OnceLock::new();
    *RUN.get_or_init(|| {
        let mut bytes = [0u8; 8];
        // Without the system's randomness the run is still told by its time.
        if getrandom::fill(&mut bytes).is_err() {
            bytes = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |since| {
                    since.as_secs().rotate_left(32) ^ u64::from(since.subsec_nanos())
                })
                .to_le_bytes();
        }
        u64::from_le_bytes(bytes)
    })
}

/// **Whether this app run has moved code to or from `runner` before** (#9338), and notes that it
/// has now: what tells a successor or a runner made again, empty, from one kept and used all
/// along, whose kind alone reads the same. Sends and fetches alike; it starts empty at each run.
fn transferred_before(runner: &str) -> bool {
    static SEEN: std::sync::Mutex<std::collections::BTreeSet<String>> =
        std::sync::Mutex::new(std::collections::BTreeSet::new());
    let mut seen = SEEN
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    !seen.insert(runner.to_owned())
}

/// **What a link's transfers are told apart by** in [`said_starting`]: the runner and the key its
/// host proved (`<pool>/<runner>@<key>`), so a runner made again under its name counts anew; else
/// the name the link keeps.
pub(crate) fn transferred_with<'a>(
    reached: Option<&'a str>,
    named: Option<&'a str>,
    pool: Option<&'a str>,
) -> &'a str {
    reached.or(named).or(pool).unwrap_or("")
}

/// **The window's line for transfer `transfer`, as it starts** (#9338): where it goes, by kind,
/// under the number the runner's host and the relay name it by, with this run's id and whether
/// this run moved code with `runner` (its key, never logged) before.
pub(crate) fn said_starting(transfer: u64, bound: Bound, runner: &str) {
    tracing::info!(
        target: purlis_host::CODE_TRANSFER_LOG,
        transfer,
        // A letter first, so no run of its digits ever reads as a card number to the redactor.
        run = format_args!("r{:016x}", run_id()),
        pool_kind = bound.pool,
        runner_kind = bound.runner,
        transferred_before = transferred_before(runner),
        "purlis: this window started a code transfer"
    );
}

fn scratch() -> Result<tempfile::TempDir, String> {
    tempfile::Builder::new()
        .prefix("purlis-code-")
        .tempdir()
        .map_err(|why| format!("there is no room on this machine to bundle the code: {why}"))
}

/// **A send of the repository at `rel`, kept at `repo`, landed**: `held`, what the runner then
/// said it holds, is what the next send leaves out. `carried`, the branches this machine sent,
/// is, for a workspace's clone, what the first fetch back from its pool leaves out
/// ([`codelink::note_sent`], #9793).
fn landed(
    link: &HostLink,
    rel: &str,
    repo: &Path,
    sent: &Sent,
    carried: &[CodeRef],
    held: Vec<Ref>,
) {
    // The project's own repository is never fetched back, so nothing would retire its note.
    if let Some(pool) = link.pool_reached().filter(|_| !rel.is_empty())
        && let Err(why) = codelink::note_sent(repo, pool, &core_refs(carried.to_vec()))
    {
        tracing::warn!(
            "purlis: what {} was sent to {pool} at is not noted: {why}",
            shown(rel)
        );
    }
    lock(sent).insert(
        rel.to_owned(),
        held.into_iter().map(|one| one.oid).collect(),
    );
}

/// **Pool `pool` was removed or forgotten**: no refused fetch of it is said any more, and the
/// clones of the projects at `roots` keep no note of what it was sent, no mark of what runs
/// there and none of what came back from it, but for each branch whose commits no local branch
/// has, kept apart where no pool is offered it ([`codelink::forget_pool`], #9793).
pub(crate) fn pool_gone(roots: &[&Path], pool: &str) {
    toolarge::pool_gone(pool);
    for root in roots {
        let Ok(workspaces) = std::fs::read_dir(root.join("workspaces")) else {
            continue;
        };
        for workspace in workspaces.flatten() {
            let Ok(workspace) = workspace.file_name().into_string() else {
                continue;
            };
            for rel in clones_of(root, &workspace) {
                let forgot = folder_of(root, &rel).and_then(|repo| {
                    codelink::forget_pool(&repo, pool).map_err(|why| why.to_string())
                });
                match forgot {
                    Ok(kept) if !kept.is_empty() => tracing::info!(
                        kept = kept.len(),
                        "purlis: in {}: branches that came back from {pool} are kept apart",
                        shown(&rel)
                    ),
                    Ok(_) => {}
                    Err(why) => tracing::warn!("purlis: in {}: {why}", shown(&rel)),
                }
            }
        }
    }
}

/// **A fetch asked every runner of `pool` there is** (#9793): `reached` says whether one of them
/// is a runner of that name, and a refused fetch from any other is not said any more.
pub(crate) fn asked_every_runner(
    root: &Path,
    workspace: &str,
    pool: &str,
    reached: impl Fn(&str) -> bool,
) {
    toolarge::asked_every_runner(root, workspace, pool, reached);
}

/// **Send the repository at `rel` in the project at `root`** to the runner `link` holds
/// `project` on: the project's own for an empty `rel`, else `workspaces/<workspace>/<repo>`.
pub(crate) fn send(
    link: &HostLink,
    project: &str,
    root: &Path,
    rel: &str,
    sent: &Sent,
) -> Result<(), String> {
    in_its_slot(link, project, rel, Sends::WithCheckout, not_sent, |slot| {
        send_on(slot, link, project, root, rel, sent)
    })
}

/// [`send`], in the repository's `slot`.
pub(crate) fn send_on(
    slot: &HeldSlot,
    link: &HostLink,
    project: &str,
    root: &Path,
    rel: &str,
    sent: &Sent,
) -> Result<(), String> {
    let repo = folder_of(root, rel)?;
    let leave_out = leave_out_of(root, rel)?;
    drops_pending(link);
    let mut have = have_of(link, project, rel, sent);
    forge::first(link, project, root, rel, &repo, None, &mut have);
    let mut budget = budget_of(link);
    let mut carried = Vec::new();
    let once = |have: &[String], cut: Cut| -> Result<(Vec<Ref>, Vec<String>), NotSent> {
        let scratch = scratch()?;
        let mut not_sent = None;
        let sent = codelink::send(&repo, &leave_out, have, scratch.path(), cut, |sending| {
            let refs = code_refs(sending.refs);
            carried.clone_from(&refs);
            let (checkout, bundle, shallow) = (sending.checkout, sending.bundle, sending.shallow);
            // Kept for a later send of the same work: what it names, what it was cut against
            // and what it leaves out.
            let keeping = Keeping::of(link, root, rel).filter(|_| bundle.is_some());
            let (bundle_at, mut naming) = match (&keeping, bundle) {
                (Some(keeping), Some(bundle)) => {
                    let (path, naming) =
                        keeping.bundle(bundle, &carried_by(&refs, have, &leave_out, &shallow));
                    (Some(path), naming)
                }
                _ => (bundle.map(Path::to_path_buf), naming(link, bundle)),
            };
            let bundle = bundle_at.as_deref();
            let id = naming.as_ref().map(resume::Naming::id);
            let landed = tried(link, project, rel, &mut budget, &refs, |left| {
                let checkout = Some(checkout.clone());
                let named = resume::next(&mut naming, link)?;
                let progress = Some(slot.progress());
                let this = ThisTry {
                    named,
                    left,
                    progress,
                };
                link.send_code_within(
                    project,
                    rel,
                    refs.clone(),
                    checkout,
                    bundle,
                    shallow.clone(),
                    this,
                )
            });
            if let Some(keeping) = &keeping {
                keeping.ended(id, landed.as_ref().err());
            }
            landed.map(core_refs).map_err(|why| {
                let why = lacks_if_unbundled(why, &refs, bundle.is_some());
                let said = why.why.clone();
                not_sent = Some(why);
                said
            })
        });
        // The host's own words, kept as its refusal where it was one, with its code and what it
        // lacks: those alone decide a send made again. Its cause and a Cancel are said already, on
        // the step's line (`send_in_its_step`) and in its words, so nothing here carries them
        // (#8498), but whether it had all gone to the runner, which may have taken it (#8527,
        // #8550): that is said once, by [`not_sent`].
        sent.map_err(|why| {
            let host = not_sent.take();
            NotSent {
                refused: host.as_ref().is_some_and(|host| host.refused),
                reached: host.as_ref().is_some_and(|host| host.reached),
                code: host
                    .as_ref()
                    .map(|host| host.code.clone())
                    .unwrap_or_default(),
                lacks: host.map(|host| host.lacks).unwrap_or_default(),
                ..NotSent::from(why.to_string())
            }
        })
    };
    // A send that leaves out what the runner held last may be refused where the runner no
    // longer holds it: that send is made again, and what the runner held is not known
    // after a send that failed, so the next one asks it ([`have_of`]).
    //
    // One whose bundle is kept goes on from what the runner has of it, so the next start of the
    // same work may land.
    let leaves = || {
        if Keeping::is_kept(link, root, rel) {
            Leaves::ItsBundle
        } else {
            Leaves::Nothing
        }
    };
    let answered = sent_in_its_slot(slot, leaves, &repo, &have, link.cut(), once);
    let (held, left_out) = answered.map_err(|why| {
        lock(sent).remove(rel);
        not_sent(rel, &why)
    })?;
    // Named where the person looks: Changes, under the clone (`panels::left_out_of_send`).
    if !left_out.is_empty() {
        tracing::info!(
            "purlis: {} of {} not sent to the runner, as a save to the forge would refuse them",
            purlis_core::counts::counted(left_out.len(), "file", "files"),
            shown(rel)
        );
    }
    crate::panels::sent_leaving(&repo, left_out);
    landed(link, rel, &repo, sent, &carried, held);
    Ok(())
}

/// What a send of the repository at `rel` leaves out: purlis's state for the project's own; for
/// a workspace's clone, what the person named in the workspace's settings
/// (`settings.runners.leave_out`).
fn leave_out_of(root: &Path, rel: &str) -> Result<Vec<String>, String> {
    if rel.is_empty() {
        return Ok(codelink::plane_leaves_out());
    }
    match rel
        .strip_prefix("workspaces/")
        .and_then(|rest| rest.split('/').next())
    {
        // A list that cannot be read is never taken as one that names nothing: the send is
        // refused in its words, and what the person listed stays here.
        Some(workspace) => Ok(
            purlis_core::settings::workspace::send_leaves_out(root, workspace)
                .map_err(|why| {
                    format!(
                        "the code of {} was not sent to the runner: {why}. Mend the list in the \
                     workspace's settings, Sent to runners",
                        shown(rel)
                    )
                })?
                .into_iter()
                // A folder is named by its path: git's pathspec takes it without the slash.
                .map(|entry| entry.trim_end_matches('/').to_owned())
                .collect(),
        ),
        None => Ok(Vec::new()),
    }
}

/// **Send every clone of `workspace` ahead of a move** (#2048): each clone's branch, committed,
/// with nothing checked out on the runner, so the move itself carries only what changed since.
/// A send ahead that fails moves nothing and is said: the move carries it all then.
pub(crate) fn send_ahead(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    sent: &Sent,
) -> Result<(), String> {
    for rel in clones_of(root, workspace) {
        let repo = folder_of(root, &rel)?;
        let Some(branch) = codelink::current_branch(&repo) else {
            continue;
        };
        send_committed(link, project, root, &repo, rel, &branch, sent)?;
    }
    Ok(())
}

/// Send what `branch` of the clone `repo`, at `rel`, has committed, with nothing checked out on
/// the runner, and note in `sent` what the runner then holds.
fn send_committed(
    link: &HostLink,
    project: &str,
    root: &Path,
    repo: &Path,
    rel: String,
    branch: &str,
    sent: &Sent,
) -> Result<(), String> {
    in_its_slot(
        link,
        project,
        &rel,
        Sends::WithoutKeeping,
        not_sent,
        |slot| send_committed_on(slot, link, project, root, repo, &rel, branch, sent),
    )
}

/// [`send_committed`], in the repository's `slot`.
#[allow(clippy::too_many_arguments)]
fn send_committed_on(
    slot: &HeldSlot,
    link: &HostLink,
    project: &str,
    root: &Path,
    repo: &Path,
    rel: &str,
    branch: &str,
    sent: &Sent,
) -> Result<(), String> {
    let mut have = have_of(link, project, rel, sent);
    forge::first(link, project, root, rel, repo, Some(branch), &mut have);
    let mut budget = budget_of(link);
    let mut carried = Vec::new();
    // Its bundle is never kept, so the next would begin it again.
    let leaves = || Leaves::Nothing;
    let held = sent_in_its_slot(slot, leaves, repo, &have, link.cut(), |have, cut| {
        let scratch = scratch()?;
        let into = scratch.path().join("ahead.bundle");
        codelink::bundle_branch_cut(repo, None, branch, have, &into, scratch.path(), cut)
            .map_err(|why| NotSent::from(why.to_string()))
            .and_then(|bundled| {
                let bundle =
                    (bundled.bundled == codelink::Bundled::Wrote).then_some(into.as_path());
                let refs = code_refs(bundled.refs);
                carried.clone_from(&refs);
                let shallow = bundled.shallow;
                let mut naming = naming(link, bundle);
                tried(link, project, rel, &mut budget, &refs, |left| {
                    let named = resume::next(&mut naming, link)?;
                    let progress = Some(slot.progress());
                    let this = ThisTry {
                        named,
                        left,
                        progress,
                    };
                    link.send_code_within(
                        project,
                        rel,
                        refs.clone(),
                        None,
                        bundle,
                        shallow.clone(),
                        this,
                    )
                })
                .map_err(|why| lacks_if_unbundled(why, &refs, bundle.is_some()))
            })
    });
    match held {
        Ok(held) => {
            landed(link, rel, repo, sent, &carried, core_refs(held));
            Ok(())
        }
        Err(why) => {
            lock(sent).remove(rel);
            Err(not_sent(rel, &why))
        }
    }
}

/// **Send `branch` of the clone `clone` in `workspace`** to the runner, for the branch folder a
/// chat starts in there (#9608): committed work alone.
pub(crate) fn send_branch(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    clone: &str,
    branch: &str,
    sent: &Sent,
) -> Result<(), String> {
    let rel = clones_of(root, workspace)
        .into_iter()
        .find(|rel| rel.rsplit('/').next() == Some(clone))
        .ok_or_else(|| format!("workspace {workspace} holds no repository {clone} to send"))?;
    let repo = folder_of(root, &rel)?;
    send_committed(link, project, root, &repo, rel, branch, sent)
}

/// What a send of the repository at `rel` that did not land says, `why`, a start's or one ahead
/// of a move: one the runner may have taken (#8550) never says it did not reach it.
pub(crate) fn not_sent(rel: &str, why: &NotSent) -> String {
    why.said_of(
        &format!("the code of {}", shown(rel)),
        "did not reach the runner",
    )
}

/// What a move of clone `rel`'s work tree that did not land says, `why`. One the runner may have
/// taken (#8550) is never said as one that did not move: the move stops there all the same.
pub(crate) fn not_moved(rel: &str, why: &NotSent) -> String {
    why.said_of(
        &format!("the work in {}", shown(rel)),
        "did not move to the runner",
    )
}

/// **Moves the work tree of every clone of `workspace` to the runner** (#2048), as its chat
/// moves there: each clone's branch, its commits and its uncommitted work, less what its sends
/// leave out, taken over onto the runner's work tree where it is still what both ends last
/// agreed. The first clone the runner refuses stops the move, in its words.
pub(crate) fn move_workspace_to(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    sent: &Sent,
) -> Result<(), String> {
    for rel in clones_of(root, workspace) {
        in_its_slot(
            link,
            project,
            &rel,
            Sends::WithoutKeeping,
            not_moved,
            |slot| move_clone_on(slot, link, project, root, &rel, sent),
        )?;
    }
    Ok(())
}

/// [`move_workspace_to`]'s move of the clone at `rel`, in its `slot`.
fn move_clone_on(
    slot: &HeldSlot,
    link: &HostLink,
    project: &str,
    root: &Path,
    rel: &str,
    sent: &Sent,
) -> Result<(), String> {
    let repo = folder_of(root, rel)?;
    let leave_out = leave_out_of(root, rel)?;
    let have = have_of(link, project, rel, sent);
    let mut budget = budget_of(link);
    let mut carried = Vec::new();
    // A move's bundle is never cut: its work is taken over by its history.
    // One that waited may send its tip cut, which is far less: ended only where it would not.
    let leaves = || match link.cut() {
        Cut::Whole => Leaves::Nothing,
        _ => Leaves::LessToSend,
    };
    let moved = sent_in_its_slot(slot, leaves, &repo, &have, Cut::Whole, |have, _| {
        let scratch = scratch()?;
        let into = scratch.path().join("work.bundle");
        codelink::work_of(&repo, scratch.path(), &leave_out)
            .and_then(|work| {
                codelink::bundle_work(&repo, &work, have, &into).map(|bundled| (work, bundled))
            })
            .map_err(|why| NotSent::from(why.to_string()))
            .and_then(|(work, (refs, bundled))| {
                let bundle = (bundled == codelink::Bundled::Wrote).then_some(into.as_path());
                let checkout = format!("{}{}", codelink::HEADS, work.branch);
                let refs = code_refs(refs);
                carried.clone_from(&refs);
                let mut naming = naming(link, bundle);
                let held = tried(link, project, rel, &mut budget, &refs, |left| {
                    let checkout = checkout.clone();
                    let named = resume::next(&mut naming, link)?;
                    let progress = Some(slot.progress());
                    let this = ThisTry {
                        named,
                        left,
                        progress,
                    };
                    link.send_work(project, rel, refs.clone(), checkout, bundle, this)
                })?;
                codelink::sent(&repo, &work).map_err(|why| NotSent::from(why.to_string()))?;
                Ok(held)
            })
    });
    match moved {
        Ok(held) => {
            landed(link, rel, &repo, sent, &carried, core_refs(held));
            Ok(())
        }
        Err(why) => {
            lock(sent).remove(rel);
            Err(not_moved(rel, &why))
        }
    }
}

/// **Moves the work tree of every clone of `workspace` back from the runner** (#2048), as its
/// chat moves here: the runner's branches into `refs/remotes/<pool>/*`, and this clone's work
/// tree taken over onto the runner's, its branch, commits and uncommitted work, where it is
/// still what both ends last agreed. The first clone that is not stops the move, in its words.
/// A clone the runner chat made there, which this machine has none of, is made here fresh from
/// the runner's work (#3811, [`codelink::take_work_fresh`]), where the runner names its clones
/// (session protocol 1.51); a runner before it cannot, and such a clone stays there. Answers
/// what came back that the person is to look at, by its path in the project
/// ([`codelink::take_work_back`]), and each clone made fresh.
pub(crate) fn move_workspace_back(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    pool: &str,
) -> Result<crate::host::CameBack, String> {
    let here = clones_of(root, workspace);
    // Asked first, so a runner that cannot say changes nothing here.
    let (mut only_there, stayed) = made_there(link, project, root, workspace)?;
    let mut came_back = crate::host::CameBack {
        stayed,
        ..Default::default()
    };
    // An old clone named `repos` holds back only what would go in `repos/` (#5601).
    only_there.retain(|rel, _| match held_back_by_repos(root, rel) {
        Some(why) => {
            came_back.stayed.push(format!(
                "{}, which the runner's chat cloned, stayed on the runner: {why}",
                shown(rel)
            ));
            false
        }
        None => true,
    });
    // And each fresh one is checked to have room here before any clone here is taken over, so
    // one refused changes nothing.
    for rel in only_there.keys() {
        room_for(root, rel)?;
    }
    for rel in here {
        let repo = folder_of(root, &rel)?;
        let leave_out = leave_out_of(root, &rel)?;
        let scratch = scratch()?;
        let into = scratch.path().join("work.bundle");
        let have: Vec<String> = codelink::held_refs(&repo)
            .map(|refs| refs.into_iter().map(|one| one.oid).collect())
            .unwrap_or_default();
        let moved = link
            .fetch_work(project, &rel, have, &into)
            .and_then(|(heads, wrote)| {
                let bundle = wrote.then_some(into.as_path());
                codelink::take_work_back(
                    &repo,
                    scratch.path(),
                    &leave_out,
                    pool,
                    bundle,
                    &core_refs(heads),
                )
                .map_err(|why| why.to_string())
            });
        match moved {
            Ok(came) => came_back
                .watch
                .extend(came.into_iter().map(|path| in_clone(root, &repo, &path))),
            Err(why) => {
                return Err(format!(
                    "the work in {} did not come back from the runner: {why}",
                    shown(&rel)
                ));
            }
        }
    }
    for (rel, origin) in only_there {
        let made = codelink::new_repo_in(root, &rel)
            .map_err(|why| why.to_string())
            .and_then(|repo| {
                let scratch = scratch()?;
                let into = scratch.path().join("work.bundle");
                let (heads, wrote) = link.fetch_work(project, &rel, Vec::new(), &into)?;
                let bundle = wrote.then_some(into.as_path());
                let came = codelink::take_work_fresh(&repo, pool, bundle, &core_refs(heads))
                    .map_err(|why| why.to_string())?;
                // The clone is made with no remote: the runner's is only offered on the chat's
                // tab, or why there is none said.
                let remote = match origin {
                    Some(url) => {
                        codelink::offered_origin(pool, &url).map_err(|why| why.to_string())
                    }
                    None if link.names_clone_origins() => Err(NO_ORIGIN_NAMED.to_owned()),
                    None => Err(NO_ORIGIN_SAID.to_owned()),
                };
                Ok((repo, came, remote))
            });
        match made {
            Ok((repo, came, remote)) => {
                came_back
                    .watch
                    .extend(came.into_iter().map(|path| in_clone(root, &repo, &path)));
                came_back.made.push(crate::host::MadeHere {
                    clone: in_clone(root, &repo, ""),
                    remote,
                });
            }
            Err(why) => {
                return Err(format!(
                    "{rel}, which the runner's chat cloned, did not come back from the runner: \
                     {why}"
                ));
            }
        }
    }
    Ok(came_back)
}

/// **Whether a fresh clone at `rel` can be made here** (#3811): where a new clone goes
/// ([`codelink::new_repo_in`], `repos/<repo>`, #5534) is reached through no link and holds
/// nothing of that name yet, in a workspace whose folder is here. [`codelink::take_work_fresh`]
/// holds it to that again as it makes it, and makes `repos/` where it is not there yet.
fn room_for(root: &Path, rel: &str) -> Result<(), String> {
    let refused = |why: &str| {
        format!("{rel}, which the runner's chat cloned, did not come back from the runner: {why}")
    };
    if let Some(why) = held_back_by_repos(root, rel) {
        return Err(refused(&why));
    }
    let repo = codelink::new_repo_in(root, rel).map_err(|why| refused(&why.to_string()))?;
    if std::fs::symlink_metadata(&repo).is_ok() {
        return Err(refused("something of that name is here already"));
    }
    let folder = |path: &Path| std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir());
    let repos = repo.parent();
    if !repos.is_some_and(|repos| folder(repos) || repos.parent().is_some_and(folder)) {
        return Err(refused("its workspace's folder is not here"));
    }
    Ok(())
}

/// **Why a runner's clone named `name` cannot come back into `workspace`** (#5601), where a
/// folder here holds that name ([`purlis_core::repofolder::held`]) that is not one of the clones
/// work moves for ([`clones_of`]): a second copy in `repos/` would hide it, and nothing moves
/// into it, so the runner's work is said to stay rather than left there in silence. `None` where
/// a clone here has the name, or nothing does.
fn held_back_here(root: &Path, workspace: &str, name: &str) -> Option<String> {
    let row = purlis_core::repofolder::held(root, workspace, name)?;
    if clones_of(root, workspace)
        .iter()
        .any(|rel| rel.rsplit('/').next() == Some(row.repo.name.as_str()))
    {
        return None;
    }
    let what = match row.git {
        purlis_core::repofolder::Git::Link => "its .git is a link",
        purlis_core::repofolder::Git::File => "its .git is a file",
        purlis_core::repofolder::Git::Directory => "purlis does not move work for it",
    };
    let at = row.repo.path.strip_prefix(root).unwrap_or(&row.repo.path);
    Some(format!(
        "{} here holds that name and is not a clone work comes back into ({what}). Move it to \
         another name, and the runner's clone can come back",
        at.display()
    ))
}

/// **Why no fresh clone at `rel` can be made here**, while an old clone named `repos` stands where
/// new clones go in its workspace (#5601), in words that fit work coming back; `None` otherwise.
fn held_back_by_repos(root: &Path, rel: &str) -> Option<String> {
    let ["workspaces", workspace, name] = rel.split('/').collect::<Vec<_>>()[..] else {
        return None;
    };
    matches!(
        purlis_core::repofolder::new_folder(root, workspace, name),
        Err(purlis_core::repofolder::Refused::RepoNamedRepos { .. })
    )
    .then(|| {
        format!(
            "workspace '{workspace}' has an old clone named repos where new clones now go. \
             Rename it (move workspaces/{workspace}/repos to another name, then run `git \
             worktree repair` in it if it has branch folders), and the runner's clone can come \
             back"
        )
    })
}

/// Why a clone made fresh has no remote where the runner named none (#3985): it names none
/// that is not a forge's address with no sign-in in it.
const NO_ORIGIN_NAMED: &str = "the runner named no origin a forge reaches for it";

/// Why a clone made fresh has no remote from a runner before session protocol 1.54, which names
/// none (#3985): one of a later purlis would.
const NO_ORIGIN_SAID: &str =
    "the runner's purlis is too old to say where its clone came from; a newer one would";

/// Each clone [`made_there`] finds, by its folder in the project, with the `origin` the runner
/// names for it.
type MadeThere = std::collections::BTreeMap<String, Option<String>>;

/// **The clones of `workspace` the runner holds and this machine has none of** (#3811), by
/// their folders in the project: what its chat cloned there, each with the `origin` URL the
/// runner names for it (1.54, #3985), its word alone, which [`codelink::offered_origin`] holds to
/// this machine's rules. None from a runner before session protocol 1.51, which cannot say. A
/// name no repository's folder may have is refused, in words; one the workspace keeps for its
/// own is never a clone, and stays there. A clone here is the runner's of that name however
/// either is cased, as this machine's disk may not tell them apart, and whatever its `.git` is
/// ([`purlis_core::repofolder::holds`], #5601): a second copy in `repos/` would hide it. Where
/// what holds the name is no clone work comes back into, the runner's clone is said to stay, in
/// the sentences answered beside ([`held_back_here`]).
fn made_there(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
) -> Result<(MadeThere, Vec<String>), String> {
    let Some((there, mut origins)) = link
        .clones_of(project, workspace)
        .map_err(|why| format!("the runner did not say which clones it holds: {why}"))?
    else {
        return Ok(Default::default());
    };
    let mut only_there = std::collections::BTreeMap::new();
    let mut stayed = Vec::new();
    for name in there {
        if !purlis_core::contain::repo_name_ok(&name) {
            return Err(format!(
                "the runner named a clone `{name}`, which is not a repository's folder name, so \
                 nothing came back"
            ));
        }
        if purlis_core::contain::workspace_keeps(&name) {
            continue;
        }
        let rel = format!("workspaces/{workspace}/{name}");
        if let Some(why) = held_back_here(root, workspace, &name) {
            stayed.push(format!(
                "{rel}, which the runner's chat cloned, stayed on the runner: {why}"
            ));
        } else if !purlis_core::repofolder::holds(root, workspace, &name) {
            let origin = origins.remove(&name);
            only_there.insert(rel, origin);
        }
    }
    Ok((only_there, stayed))
}

/// The repositories of `workspace` in the project at `root`, in `repos/` or at its root
/// ([`purlis_core::repofolder::holdings`], #5371), each as `workspaces/<workspace>/<repo>`: the
/// name a transfer carries ([`codelink::repo_in`]), which each end finds on its own disk
/// ([`folder_of`]). Every repo, and at the root, as before, a linked worktree or a repository in
/// a name the workspace keeps.
fn clones_of(root: &Path, workspace: &str) -> Vec<String> {
    if !purlis_core::contain::workspace_name_ok(workspace) {
        return Vec::new();
    }
    let Ok(walked) = purlis_core::repofolder::holdings(root, workspace) else {
        return Vec::new();
    };
    let at_the_root = walked.others.iter().filter(|row| {
        row.layout == purlis_core::repofolder::Layout::Root
            && row.git != purlis_core::repofolder::Git::Link
    });
    let mut clones: Vec<String> = walked
        .repos
        .iter()
        .chain(at_the_root)
        .map(|row| format!("workspaces/{workspace}/{}", row.repo.name))
        .collect();
    clones.sort();
    clones
}

/// **Each clone of `workspace` here that is on a branch**, with that branch: what a chat that
/// works in the workspace's clones is sent on (#9798).
pub(crate) fn branches_here(root: &Path, workspace: &str) -> Vec<(std::path::PathBuf, String)> {
    clones_of(root, workspace)
        .into_iter()
        .filter_map(|rel| {
            let repo = folder_of(root, &rel).ok()?;
            let branch = codelink::current_branch(&repo)?;
            Some((repo, branch))
        })
        .collect()
}

/// **The folder of the repository at `rel`** in the project at `root`: the project's own for an
/// empty `rel`, else, for `workspaces/<workspace>/<repo>`, where that repo is in either layout
/// ([`purlis_core::repofolder::folder`]), refused where that is refused (a workspace reached
/// through a link, a name no repo has) rather than joined by hand around it. Anything else is
/// joined as it stands, as before.
fn folder_of(root: &Path, rel: &str) -> Result<std::path::PathBuf, String> {
    if rel.is_empty() {
        return Ok(root.to_path_buf());
    }
    match rel.split('/').collect::<Vec<_>>().as_slice() {
        ["workspaces", workspace, repo] => {
            purlis_core::repofolder::folder(root, workspace, repo).map_err(|why| why.to_string())
        }
        _ => Ok(root.join(rel)),
    }
}

/// **Send every clone of `workspace`** to the runner, before a chat starts there, but for the
/// clone named `leaving`, whose branch folder the chat stands in (#10018): that branch goes on its
/// own ([`send_branch`]), and the clone's own checkout, often a `main` left far behind, would put
/// a second tree and a stale cut on the runner.
pub(crate) fn send_workspace(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    leaving: Option<&str>,
    sent: &Sent,
) -> Result<(), String> {
    for rel in clones_of(root, workspace) {
        if leaving.is_some() && rel.rsplit('/').next() == leaving {
            continue;
        }
        send(link, project, root, &rel, sent)?;
    }
    Ok(())
}

/// **Fetch the branches of every clone of `workspace` back from the runner**, into each clone's
/// `refs/remotes/<pool>/*`. Each clone fetches on its own: one that fails is said, and the rest
/// still fetch. `left` is a pool the workspace no longer runs on (#4590). Each branch tip that
/// came is recorded in `tips_in`, this machine's config home, where there is one: a tip fetched
/// once is home when an older runner is let go (ruled 2026-11-07, [`purlis_core::tipsfetched`]).
#[allow(clippy::too_many_arguments)]
pub(crate) fn fetch_workspace(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    pool: &str,
    beside: bool,
    left: bool,
    tips_in: Option<&Path>,
) -> Vec<String> {
    fetch_clones(
        link,
        project,
        root,
        &clones_of(root, workspace),
        pool,
        beside,
        left,
        tips_in,
    )
}

/// **Whether a task's commits from pool `pool` may be written into a branch folder here**: only
/// from a runner shown to be the person's own, as `engine`, this machine's Docker engine, and the
/// pools under `config` say.
pub(crate) fn comes_home_from(
    engine: Result<std::path::PathBuf, String>,
    config: &Path,
    pool: &str,
) -> bool {
    // `Bound` answers for a pool on another machine too, where this one has a Docker socket.
    let elsewhere = purlis_core::runners::pools(config).map_or(true, |pools| {
        pools
            .iter()
            .any(|one| one.name() == pool && one.on_another_machine())
    });
    !elsewhere && purlis_core::poollogins::Bound::read_with(engine, config, pool).is_ok()
}

/// **A branch started on pool `pool`'s runner is noted as running there**, where its commits may
/// come home from it ([`comes_home_from`]); where they may not, no earlier note stands.
pub(crate) fn notes_the_run(
    engine: Result<std::path::PathBuf, String>,
    config: &Path,
    clone: &Path,
    pool: &str,
    branch: &str,
) -> Result<(), String> {
    if comes_home_from(engine, config, pool) {
        codelink::sent_to_run(clone, pool, branch)
    } else {
        codelink::forget_run(clone, branch)
    }
    .map_err(|why| why.to_string())
}

/// **The moves owed to ended runs on `pool`**, in each clone of `workspace`, listed before any
/// runner of the pool is asked ([`codelink::ended_runs`]).
pub(crate) fn ended_runs(
    root: &Path,
    workspace: &str,
    pool: &str,
) -> Vec<(std::path::PathBuf, Vec<String>)> {
    clones_of(root, workspace)
        .iter()
        .filter_map(|rel| folder_of(root, rel).ok())
        .filter_map(|repo| {
            let ended = codelink::ended_runs(&repo, pool).ok()?;
            (!ended.is_empty()).then_some((repo, ended))
        })
        .collect()
}

/// [`fetch_workspace`], of the clones `clones`.
#[allow(clippy::too_many_arguments)]
fn fetch_clones(
    link: &HostLink,
    project: &str,
    root: &Path,
    clones: &[String],
    pool: &str,
    beside: bool,
    left: bool,
    tips_in: Option<&Path>,
) -> Vec<String> {
    let mut failed = Vec::new();
    for rel in clones {
        let fetched = scratch().and_then(|scratch| {
            let asked = toolarge::Asked {
                link,
                project,
                root,
                rel,
                pool,
                left,
            };
            let through = |have, into: &Path| {
                asked
                    .unless_still_too_large(have, |have| link.fetch_code(project, rel, have, into))
                    .map(|(heads, wrote)| (core_refs(heads), wrote))
            };
            let repo = folder_of(root, rel)?;
            // A runner of 1.78 gives its chats' turns too (#5427), kept beside its branches.
            if !left && !beside && link.knows_turns() {
                let through = |have, into: &Path| {
                    asked
                        .unless_still_too_large(have, |have| {
                            link.fetch_code_with_turns(project, rel, have, into)
                        })
                        .map(|(heads, wrote)| (core_refs(heads), wrote))
                };
                return codelink::fetch_back_with_turns(&repo, pool, scratch.path(), through)
                    .map_err(|why| why.to_string());
            }
            if left {
                codelink::fetch_back_left(&repo, pool, beside, scratch.path(), through)
            } else if beside {
                codelink::fetch_back_beside(&repo, pool, scratch.path(), through)
            } else {
                codelink::fetch_back(&repo, pool, scratch.path(), through)
            }
            .map_err(|why| why.to_string())
        });
        match fetched {
            Ok(came) => {
                // A branch that ran there takes its commits here (#9608). What does not stays
                // under `refs/remotes/<pool>/`, so a failure is only logged.
                // Only from a runner shown to be the person's own, as Move here (2026-10-27).
                let own = tips_in.is_some_and(|config| {
                    comes_home_from(
                        purlis_core::dockerpool::Docker::engine_on_this_machine(),
                        config,
                        pool,
                    )
                });
                // Each fetch that brought something says what, and where it stays (#9931); one
                // that brought nothing, as most of a pool's every-10-seconds fetches do, is quiet.
                if !came.is_empty() {
                    tracing::info!(
                        "purlis: fetched back {} of {} from pool {pool}{}",
                        purlis_core::counts::counted(came.len(), "branch", "branches"),
                        shown(rel),
                        if own {
                            ""
                        } else {
                            ", kept under its remote refs: only a pool on this machine brings a \
                             task's commits onto its branch here"
                        }
                    );
                }
                if own
                    && let Err(why) = folder_of(root, rel).and_then(|repo| {
                        let scratch = scratch()?;
                        codelink::bring_home(&repo, scratch.path(), pool)
                            .map_err(|why| why.to_string())
                    })
                {
                    tracing::warn!("purlis: in {}: {why}", shown(rel));
                }
                if let Some(config) = tips_in {
                    let tips: Vec<String> = came.into_iter().map(|one| one.oid).collect();
                    // Only a record: a tip not in it keeps an older runner, never loses work.
                    if let Err(why) = purlis_core::tipsfetched::record(config, project, &tips) {
                        tracing::warn!("purlis: in {}: {why}", shown(rel));
                    }
                }
            }
            Err(why) => failed.push(format!(
                "the runner's branches of {} were not fetched: {why}",
                shown(rel)
            )),
        }
    }
    failed
}

/// **What a chat's fresh runner holds comes back to stay** (#4569): the branches of the project's
/// own repository and of each clone of `workspace` under `refs/remotes/<runner>/`, and a clone made
/// there as a clone here, since nothing of it would be left anywhere once the runner goes. Every
/// clone here is asked for, whatever state it is in there: only the runner's word that it holds
/// no repository there, as for a clone made here since, is nothing to fetch. A runner that can't
/// say what it holds is a failure, since what it made would be lost. Answers what did not come:
/// every clone is tried. What a clone here already holds is not kept twice
/// ([`codelink::keep_only_whats_new`]).
pub(crate) fn fetch_whole(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    runner: &str,
) -> Vec<String> {
    // Each sentence holds what a runner said, so each is marked by purlis's one rule (#5103).
    codelink::held::marked(fetch_whole_said(link, project, root, workspace, runner))
}

/// [`fetch_whole`]'s sentences, as they are made.
fn fetch_whole_said(
    link: &HostLink,
    project: &str,
    root: &Path,
    workspace: &str,
    runner: &str,
) -> Vec<String> {
    // **What still runs there may yet commit** (#4569): a close is answered before its program
    // ends, so nothing is fetched until every program of the project there has ended.
    if let Err(why) = programs_ended(link, project, PROGRAMS_END_WITHIN) {
        return vec![why];
    }
    let there = match link.clones_of(project, workspace) {
        Ok(Some((there, _))) => there,
        Ok(None) => return vec![format!("runner {runner} is too old to say what it holds")],
        Err(why) => {
            return vec![format!(
                "the runner did not say which clones it holds: {why}"
            )];
        }
    };
    let mut here = clones_of(root, workspace);
    let mut failed = Vec::new();
    for name in there {
        if !purlis_core::contain::repo_name_ok(&name) {
            failed.push(format!(
                "the runner holds a clone named `{name}`, which can't come here"
            ));
            continue;
        }
        let rel = format!("workspaces/{workspace}/{name}");
        if purlis_core::contain::workspace_keeps(&name) {
            continue;
        }
        // Held here in any case and by any `.git`, it is not made again beside (#5601), and
        // where no work comes back into what holds it, that is said.
        if let Some(why) = held_back_here(root, workspace, &name) {
            failed.push(format!(
                "the clone {rel} did not come back from its runner: {why}"
            ));
            continue;
        }
        if purlis_core::repofolder::holds(root, workspace, &name) {
            continue;
        }
        if let Err(why) = comes_here_whole(link, project, root, &rel, runner) {
            failed.push(format!(
                "the clone {} did not come back from its runner: {why}",
                shown(&rel)
            ));
        }
    }
    if codelink::a_repository(root) {
        here.push(String::new());
    }
    failed.extend(
        fetch_clones(link, project, root, &here, runner, true, false, None)
            .into_iter()
            .filter(|why| !why.contains(codelink::NO_REPOSITORY_THERE)),
    );
    if failed.is_empty() {
        for rel in &here {
            if let Err(why) = folder_of(root, rel).and_then(|repo| {
                codelink::keep_only_whats_new(&repo, runner).map_err(|why| why.to_string())
            }) {
                // Only tidiness: every branch is here.
                tracing::warn!("purlis: in {}: {why}", shown(rel));
            }
        }
    }
    failed
}

/// **Only proof lets a fresh runner go** (#4569): what it holds, listed by the runner itself and
/// not the clones this machine expected, each commit reached from a ref here. Answers what is
/// missing, in sentences. Runs after [`fetch_whole`], outside the lock on fetches (#5393).
///
/// **A look that took long is taken again** (#5393): where the first took longer than the wait for
/// any answer, the runner goes only on a second that passes within that wait, so a proof is as
/// recent as when a look had only that wait. A look warms the runner's file system and what its
/// first look found of the image is kept, so a second is far quicker.
pub(crate) fn proof_of(link: &HostLink, project: &str, root: &Path, runner: &str) -> Vec<String> {
    let again_within = link.answer_within();
    codelink::held::marked(proved_recently(
        again_within,
        || not_home(link, project, root, runner),
        || not_home_within(link, project, root, runner, again_within),
    ))
}

/// [`proof_of`]'s rule: what `look` finds, and where it passed but took longer than `long`, what
/// `again` finds.
fn proved_recently(
    long: std::time::Duration,
    look: impl FnOnce() -> Vec<String>,
    again: impl FnOnce() -> Vec<String>,
) -> Vec<String> {
    proved_recently_by(std::time::Instant::now, long, look, again)
}

/// [`proved_recently`], by the clock `now`: a test's, which a look moves on as it likes.
fn proved_recently_by(
    now: impl Fn() -> std::time::Instant,
    long: std::time::Duration,
    look: impl FnOnce() -> Vec<String>,
    again: impl FnOnce() -> Vec<String>,
) -> Vec<String> {
    let began = now();
    let missing = look();
    if missing.is_empty() && now().duration_since(began) > long {
        again()
    } else {
        missing
    }
}

/// **What runner `runner` holds that the project at `root` does not** (#4569), in sentences:
/// none only where the runner listed every repository it holds and this project has each one's
/// every commit ([`codelink::held::not_home`]). A runner that cannot list them proves nothing.
pub(crate) fn not_home(link: &HostLink, project: &str, root: &Path, runner: &str) -> Vec<String> {
    not_home_within(link, project, root, runner, link.proof_within())
}

/// [`not_home`], waiting at most `within` for the runner's list.
pub(crate) fn not_home_within(
    link: &HostLink,
    project: &str,
    root: &Path,
    runner: &str,
    within: std::time::Duration,
) -> Vec<String> {
    let (repos, unread) = match link.repos_held_within(within) {
        Ok(Some(held)) => held,
        Ok(None) => {
            return vec![format!(
                "runner {runner} is too old to list what it holds, so purlis can't tell its work is here"
            )];
        }
        // What a runner said is marked as the proof's sentences are (#5103).
        Err(why) => {
            return codelink::held::marked(vec![format!(
                "the runner did not list what it holds: {why}"
            )]);
        }
    };
    codelink::held::not_home(root, project, &held_of(repos), &unread)
}

/// The repositories a runner listed, as the proof reads them.
pub(crate) fn held_of(
    repos: Vec<purlis_session_protocol::session::RepoHeld>,
) -> Vec<codelink::held::Held> {
    repos
        .into_iter()
        .map(|one| codelink::held::Held {
            project: one.project,
            path: one.path,
            refs: core_refs(one.refs),
            changed: one
                .changed
                .into_iter()
                .map(|change| codelink::held::Changed {
                    path: change.path,
                    now: change.now,
                })
                .collect(),
        })
        .collect()
}

/// How long a fresh runner's end waits for the programs of its project there to end (#4569).
pub(crate) const PROGRAMS_END_WITHIN: std::time::Duration = std::time::Duration::from_secs(60);

/// **Whether every program of `project` on the host `link` reaches has ended**, waiting at most
/// `within` (#4569): one still running may commit after a fetch, so its runner is not let go of
/// meanwhile. The host answers this window's programs alone: another checkout's task is kept
/// from this window by its row's checkout ([`purlis_core::runners::FreshOf::is_of`]).
pub(crate) fn programs_ended(
    link: &HostLink,
    project: &str,
    within: std::time::Duration,
) -> Result<(), String> {
    use purlis_session_protocol::session::{Answer, Command};
    let until = std::time::Instant::now() + within;
    loop {
        let running = match link.call(Command::ProgramsOf {
            project: project.to_owned(),
        }) {
            Ok(Answer::Programs(programs)) => still_running(&programs),
            Ok(_) => return Err("the runner did not say what still runs there".to_owned()),
            Err(why) => {
                return Err(format!(
                    "the runner did not say what still runs there: {why}"
                ));
            }
        };
        if running == 0 {
            return Ok(());
        }
        if std::time::Instant::now() >= until {
            return Err(running_said(running));
        }
        std::thread::sleep(std::time::Duration::from_secs(1));
    }
}

/// How many of `programs` have not ended.
fn still_running(programs: &[purlis_session_protocol::session::HeldProgram]) -> usize {
    programs
        .iter()
        .filter(|program| program.exit.is_none())
        .count()
}

/// Why a runner whose `running` programs have not ended is not let go of.
fn running_said(running: usize) -> String {
    format!(
        "{} of this project {} on the runner, and could still commit",
        purlis_core::counts::counted(running, "program", "programs"),
        purlis_core::counts::plural(running, "still runs", "still run"),
    )
}

/// The clone `rel`, made on the runner, as a clone here.
fn comes_here_whole(
    link: &HostLink,
    project: &str,
    root: &Path,
    rel: &str,
    runner: &str,
) -> Result<(), String> {
    room_for(root, rel)?;
    let repo = codelink::new_repo_in(root, rel).map_err(|why| why.to_string())?;
    let scratch = scratch()?;
    let into = scratch.path().join("work.bundle");
    let (heads, wrote) = link.fetch_work(project, rel, Vec::new(), &into)?;
    codelink::take_work_fresh(
        &repo,
        runner,
        wrote.then_some(into.as_path()),
        &core_refs(heads),
    )
    .map(|_| ())
    .map_err(|why| why.to_string())
}

/// `path` in the clone at `repo`, by its path in the project, wherever this machine holds the
/// clone (#5534): the clone itself for an empty one, what [`codelink::take_work_back`] names
/// where what came could not be listed.
fn in_clone(root: &Path, repo: &Path, path: &str) -> String {
    let rel = repo.strip_prefix(root).unwrap_or(repo).to_string_lossy();
    match (rel.is_empty(), path.is_empty()) {
        (_, true) => rel.into_owned(),
        (true, false) => path.to_owned(),
        (false, false) => format!("{rel}/{path}"),
    }
}

fn shown(rel: &str) -> &str {
    if rel.is_empty() { "the project" } else { rel }
}

#[cfg(test)]
mod tests;
