// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How the forge route treats a chat's merge: the project's `guards.merge`** (ADR 0128, as
//! amended 2026-11-22).
//!
//! The merge guard in the hook honours `[policy] guards.merge`: `enforce` holds a merge for the
//! person, `log` lets it through and writes one line to the chat's enforcement log, `off` lets it
//! through. The route asks the same family **on each request**, the policy read live (the way
//! [`super::pin::PolicyPin`] reads an administrator's pin) and held to what the chat started
//! under, as its hook is:
//!
//! **Only on an explicit opt-in, that the person accepted** (the person's ruling, 2026-11-22, and
//! round 4): the route forwards a merge only where the project's committed `[policy]` names
//! `guards.merge` itself or a template other than `watch`
//! ([`enforcement::Settings::merges_opted_in`]) **and** the person pressed Accept for it, like
//! every loosening ([`enforcement::Resolved::merges_opted_in`]): the opt-in is part of what is
//! accepted, so committing it waits for the press, and taking it out of `HEAD` holds at once. The
//! default `watch` runs the guard as `log` for the hook, but the route holds every merge of a
//! project that never wrote the setting.
//!
//! - **`enforce`** (and every mode this cannot read): the merge is a held act, as it was.
//! - **`log`**: a merge the route would otherwise refuse is forwarded, and one line is recorded
//!   ([`MergeStance::forwarded`]): the family, the chat and the repo, never a body.
//! - **`off`**: forwarded, and only what merges is recorded.
//!
//! **A merge that is carried has its line before it is sent, in both** (#10657), with the request
//! and the commit, or it is held for the person: no merge goes without the person and without a
//! record of it.
//!
//! **The one source of truth is [`crate::enforcement`]**: [`PolicyMergeStance`] asks
//! [`crate::enforcement::in_force`], the stricter of the project's file and what the person
//! accepted, never below an administrator's lock, and `enforce` wherever the policy cannot be read
//! or this process is not the app, **for the chat** ([`crate::enforcement::Resolved::for_chat`]:
//! never looser than the chain that dispatched it) and **never looser than the chat started**
//! ([`crate::enforcement::at_start`]): the answer the chat's own hook gets. A dispatched chat whose
//! asker ran under `enforce` is held here as it is there, whatever its project now says. **Once the
//! person presses Accept**, a chat running then is held to neither its start nor a chain the press
//! lifted, as its hook is not ([`ChatFloors`], #7729). Nothing here parses a file.
//!
//! **What this never loosens**: the route still serves only a recorded repo of the chat's own run,
//! still checks its sentinel, and still refuses an administration, tag, release, ruleset or branch
//! protection write. Only the merge routes of [`super::proxy::ChatPolicy::decide_merging`] open.
//!
//! **Tier** (ADR 0069): nothing is stored here. The enforcement-log line is the enforcement
//! log's own store.

use std::path::{Path, PathBuf};

use crate::enforcement::{self, CarriedMerge, Family, Mode, RULE_MERGE_HOLD};
use crate::forge::mergeending::MergeEnding;
use crate::forge::proxy::{MergeHeldBy, Merging};

/// What says how `guards.merge` runs for the chat's project.
pub trait MergeStance: Send + Sync {
    /// How the family runs now: [`Mode::Enforce`] holds a merge, anything else lets it through.
    fn mode(&self) -> Mode;

    /// A merge of `repo` on `host` is about to be forwarded for chat `chat`: record it first.
    /// `merging` is what the decision came to: [`Merging::Carried`] with the request, its head and
    /// the vouch it rests on, under `log` and `off` alike, or, under `log`,
    /// [`Merging::NotAMerge`] for auto-merge or the queue undone.
    ///
    /// **A carried merge that could not be recorded is not sent**: the error is what holds it for
    /// the person. An undoing merges nothing, so it is sent whatever this answers.
    fn forwarded(
        &self,
        chat: &str,
        host: &str,
        repo: &str,
        merging: &Merging,
    ) -> Result<(), MergeHeldBy>;

    /// **The forge answered the merge [`Self::forwarded`] recorded** (#10662), or did not: `ending`
    /// is what became of it. The person is told first, and the line is written once they are, so a
    /// line with no ending is a merge still to be told of.
    fn answered(&self, _chat: &str, _host: &str, _repo: &str, _: &Merging, _: &MergeEnding) {}

    /// **Whether merges are held only because this machine has not accepted the project's
    /// policy** (Broken or Waiting; ADR 0130 §7): the committed `[policy]` lets them through and
    /// what this person accepted does not. A refused merge then says so (#7779), and names no
    /// family to loosen.
    fn unaccepted(&self) -> bool {
        false
    }

    /// **Whether the project's committed `[merge_lineage]` waits for this person's Accept**
    /// (R-241): with [`MergeHeldBy::is_the_key_alone`], that is all a held merge is missing.
    fn key_unaccepted(&self) -> bool {
        false
    }

    /// **Whether the chat runs on a runner or a native host** (#10651): no merge of its is carried
    /// without the person, whatever [`Self::mode`] answers, and it is told that is why.
    fn away(&self) -> bool {
        false
    }

    /// **Whether a new issue chat `chat` is opening in `repo` on `host` is refused**
    /// (`guards.issues`): only for a chat that works for a task, where the family is `enforce`.
    /// Under `log` it writes the line and refuses nothing. Asked once for each request that would
    /// make an issue, before it is sent. A stance with no policy to read refuses none.
    fn refuses_new_issue(&self, _chat: &str, _host: &str, _repo: &str) -> bool {
        false
    }
}

/// Every merge is held: for a run with no policy to read (a test, a stub).
pub struct HoldMerges;

impl MergeStance for HoldMerges {
    fn mode(&self) -> Mode {
        Mode::Enforce
    }

    fn forwarded(&self, _: &str, _: &str, _: &str, _: &Merging) -> Result<(), MergeHeldBy> {
        Ok(())
    }
}

/// Every merge is held, and the chat is told it is because of where it runs
/// ([`MergeStance::away`]): for a native host's own route.
pub struct HoldAway;

impl MergeStance for HoldAway {
    fn mode(&self) -> Mode {
        Mode::Enforce
    }

    fn forwarded(&self, _: &str, _: &str, _: &str, _: &Merging) -> Result<(), MergeHeldBy> {
        Ok(())
    }

    fn away(&self) -> bool {
        true
    }
}

/// **Who tells the person of a merge carried without them** (#10662): the app, in its Inbox.
pub trait MergeTeller: Send + Sync {
    /// Whether a merge can be told of now. Asked before one is sent, which goes only where it can.
    fn can_tell(&self) -> bool;

    /// Tells of `merge`, which the chat of lasting id `chat` merged. Answers whether the person
    /// will see it.
    fn tell(&self, chat: &str, merge: &CarriedMerge<'_>, ending: &MergeEnding) -> bool;

    /// **Lists `merge`, which the chat of lasting id `chat` asks a merge queue to take, as queued**
    /// (#11202), before it is sent: a push to its head is refused from here on, whatever becomes of
    /// the answer. Where it can't be listed, the merge is not sent.
    fn will_queue(&self, chat: &str, merge: &CarriedMerge<'_>) -> Result<(), Unlisted>;

    /// **The forge answered a merge [`Self::will_queue`] listed**, or it was not sent: one the forge
    /// refused is listed no more, and any other is watched (#10664), so it is told of once more as
    /// it merges or leaves the queue.
    fn queue_answered(&self, chat: &str, merge: &CarriedMerge<'_>, ending: &MergeEnding);
}

/// **Why a request could not be listed as in a merge queue** ([`MergeTeller::will_queue`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unlisted {
    /// The list was not written: the file it is kept in, where it has one.
    Unkept { list: Option<std::path::PathBuf> },
    /// A write that moves the request's head is on its way to the forge (#11212).
    HeadMoving,
    /// The project was opened again since the chat's route was made, and the list, in the file `list`
    /// where it has one, is that opening's (#11229).
    OpenedAgain { list: Option<std::path::PathBuf> },
}

/// A teller that can tell nobody, so no merge is carried: for a route with no Inbox behind it, and
/// for a chat whose project the app does not hold open.
pub struct TellsNobody;

impl MergeTeller for TellsNobody {
    fn can_tell(&self) -> bool {
        false
    }

    fn tell(&self, _: &str, _: &CarriedMerge<'_>, _: &MergeEnding) -> bool {
        false
    }

    fn will_queue(&self, _: &str, _: &CarriedMerge<'_>) -> Result<(), Unlisted> {
        Err(Unlisted::Unkept { list: None })
    }

    fn queue_answered(&self, _: &str, _: &CarriedMerge<'_>, _: &MergeEnding) {}
}

/// How a request that undoes a merge is recorded: the chat, and the repo as `host/owner/repo`.
type Record = Box<dyn Fn(&str, &str) + Send + Sync>;

/// How a carried merge is recorded for a chat, before it is sent.
type RecordCarried =
    Box<dyn Fn(&str, &CarriedMerge<'_>) -> Result<(), enforcement::NotLogged> + Send + Sync>;

/// How what became of a carried merge is recorded, once the person is told.
type RecordEnding = Box<
    dyn Fn(&str, &CarriedMerge<'_>, &MergeEnding) -> Result<(), enforcement::NotLogged>
        + Send
        + Sync,
>;

/// How a chat's merges are recorded, and who tells the person of them.
struct Records {
    undone: Record,
    carried: RecordCarried,
    ending: RecordEnding,
    /// The id its log is under, for its teller; the id the route names it by where there is none.
    lasting: Option<String>,
    /// `None` only of [`PolicyMergeStance::reading`], whose merges `record` alone is told of.
    teller: Option<std::sync::Arc<dyn MergeTeller>>,
}

/// The project's own `guards.merge` for one chat, read afresh on each ask ([`enforcement::in_force`]).
pub struct PolicyMergeStance {
    mode: Box<dyn Fn() -> Mode + Send + Sync>,
    records: Records,
    unaccepted: Box<dyn Fn() -> bool + Send + Sync>,
    key_unaccepted: Box<dyn Fn() -> bool + Send + Sync>,
    away: bool,
    refuses_new_issue: NewIssue,
}

/// Whether a new issue of a chat, by its id, in a repo, as `host/owner/repo`, is refused.
type NewIssue = Box<dyn Fn(&str, &str) -> bool + Send + Sync>;

/// **What the route reads of its chat on each ask** (#7729): from the same records the app makes
/// the chat's hook's answer with, so the two never disagree.
pub struct ChatFloors {
    /// **The chat's chain floor now**: the strictest policy along the chain that dispatched it,
    /// none for a chat nobody dispatched or whose chain the person's press lifted (the app's
    /// `chain_floor`, [`crate::reopen::chain_floor`]).
    pub chain: Box<dyn Fn() -> Option<String> + Send + Sync>,
    /// **Whether the person pressed Accept for this project since the chat started**
    /// ([`enforcement::Presses`]): only then does its start no longer floor the route.
    pub pressed: Box<dyn Fn() -> bool + Send + Sync>,
    /// **What the chat started under, as its host recorded it** (R11, #7729), for a chat the app
    /// took back after it restarted: `PURLIS_POLICY` as its launch spelled it, which the route
    /// holds it to as its hook is held. `None` for a chat started now, and for one whose host
    /// recorded no start: the route takes the policy in force as it is made
    /// ([`enforcement::at_start`]; the person's ruling of 2026-11-27). A recorded start carries
    /// no merge opt-in, so after a restart the route follows the opt-in the person accepted.
    pub started: Option<String>,
    /// **Whether the chat runs on a runner or a native host**, whose merges all wait for the
    /// person ([`MergeStance::away`]).
    pub away: bool,
    /// **The chat's lasting id** (ADR 0066), whose enforcement log its merges go to. `None` where
    /// the app holds no record of the chat: they go to the log of the id its route has for it.
    pub chat: Option<String>,
    /// **Whether the chat works for a task** ([`crate::lineageroot::works_for_a_task`]), which
    /// `guards.issues` refuses a new issue. Read on each ask. **A chat the app holds no record
    /// of is one**, so nothing unknown opens issues where a project refuses them.
    pub for_a_task: Box<dyn Fn() -> bool + Send + Sync>,
    /// **Who tells the person of its carried merges** (#10662). One that can't, as
    /// [`TellsNobody`] can't, has every merge wait for the person.
    pub teller: std::sync::Arc<dyn MergeTeller>,
}

impl ChatFloors {
    /// [`Self::fixed`], of a chat on a runner or a native host.
    pub fn away(chain: Option<&str>) -> Self {
        Self {
            away: true,
            ..Self::fixed(chain)
        }
    }

    /// The floors of a chat whose chain is `chain` for the route's life, which no press reaches:
    /// a route made with no record of its chat to read.
    pub fn fixed(chain: Option<&str>) -> Self {
        let chain = chain.map(str::to_owned);
        Self {
            chain: Box::new(move || chain.clone()),
            pressed: Box::new(|| false),
            started: None,
            away: false,
            chat: None,
            for_a_task: Box::new(|| true),
            teller: std::sync::Arc::new(TellsNobody),
        }
    }
}

/// **The policy a chat's route runs**: `live`, no looser than the chat's `chain` and, unless the
/// person pressed Accept since the chat started, than what it `started` under.
fn run_for(
    live: &enforcement::Resolved,
    chain: Option<&str>,
    started: &enforcement::Resolved,
    pressed: bool,
) -> enforcement::Resolved {
    let run = live.clone().for_chat(chain);
    if pressed { run } else { run.stricter(started) }
}

/// How `guards.merge` runs for a chat on the route: `live`, no looser than the chat's `chain`
/// ([`enforcement::Resolved::for_chat`], what the hook's answer is made with), and, **unless the
/// person pressed Accept since the chat started** (`pressed`), no looser than what the chat
/// `started` under (the stricter-of-start rule of the hook's environment, [`enforcement::in_force`]);
/// and `enforce` unless the project's opt-in is both committed and accepted
/// ([`enforcement::Resolved::merges_opted_in`]), in the chat's start as well as now.
fn merge_mode(
    live: &enforcement::Resolved,
    chain: Option<&str>,
    started: &enforcement::Resolved,
    pressed: bool,
) -> Mode {
    let run = run_for(live, chain, started, pressed);
    if !run.merges_opted_in() {
        return Mode::Enforce;
    }
    run.mode(Family::GuardsMerge)
}

/// **Whether merges are held for a chat of `chain` only because this machine has not accepted the
/// project's policy** (ADR 0130 §7), with `now` the policy in force ([`enforcement::in_force`])
/// and `committed` what the project's file says ([`enforcement::committed`]):
///
/// - where merges are opted in and accepted, `guards.merge` is enforced only by the acceptance
///   ([`enforcement::Resolved::unaccepted`]), never by the chain, the file or a lock;
/// - where they are not ([`enforcement::Resolved::merges_opted_in`]), the committed file opts in
///   and lets them through, and the acceptance of it is what is missing.
fn merges_unaccepted(
    now: &enforcement::Resolved,
    committed: &enforcement::Resolved,
    chain: Option<&str>,
) -> bool {
    let run = now.clone().for_chat(chain);
    if run.merges_opted_in() {
        run.mode(Family::GuardsMerge) == Mode::Enforce && run.unaccepted(Family::GuardsMerge)
    } else {
        merge_mode(committed, chain, committed, false) != Mode::Enforce
    }
}

impl PolicyMergeStance {
    /// The stance of the chat whose dispatch chain's strictest policy is `chain` for the route's
    /// life ([`ChatFloors::fixed`]), in the project at `root`.
    pub fn of(root: &Path, chain: Option<&str>) -> Self {
        Self::for_chat(root, ChatFloors::fixed(chain))
    }

    /// The stance of the chat whose `floors` the route reads on each ask, in the project at
    /// `root`; a log line goes to that project's enforcement log.
    ///
    /// **It answers what the chat's hook does**, so the two never disagree: the project's policy
    /// as the app holds it now, made no looser than the chat's chain floor as the app's record
    /// holds it now ([`ChatFloors::chain`], the call the hook's answer is made with), and then the
    /// stricter of that and what the chat **started** under ([`enforcement::at_start`], taken here,
    /// when the route is made, with the chain it had then: what the hook has in its environment),
    /// **unless the person pressed Accept for this project since the chat started**
    /// ([`ChatFloors::pressed`]), when the hook too runs its answer without that floor. So a
    /// tightening reaches an open chat's route at once, and a loosening the person pressed from
    /// its next ask, as it does the hook.
    pub fn for_chat(root: &Path, floors: ChatFloors) -> Self {
        let for_mode: PathBuf = root.to_path_buf();
        let for_unaccepted = for_mode.clone();
        let for_the_key = for_mode.clone();
        let records = logging_to(root, &floors);
        let started = match &floors.started {
            // As its hook reads it from `PURLIS_POLICY`: what it does not spell is enforced.
            Some(recorded) => enforcement::Resolved::parse(recorded),
            None => enforcement::at_start(root).for_chat((floors.chain)().as_deref()),
        };
        let away = floors.away;
        let floors = std::sync::Arc::new(floors);
        let unaccepted_floors = floors.clone();
        let refuses_new_issue = refusing_new_issues(root, started.clone(), floors.clone());
        Self {
            away,
            refuses_new_issue,
            mode: Box::new(move || {
                if away {
                    return Mode::Enforce;
                }
                merge_mode(
                    &enforcement::in_force(&for_mode),
                    (floors.chain)().as_deref(),
                    &started,
                    (floors.pressed)(),
                )
            }),
            records,
            unaccepted: Box::new(move || {
                // No Accept lets an away chat's merge through.
                !away
                    && merges_unaccepted(
                        &enforcement::in_force(&for_unaccepted),
                        &enforcement::committed(&for_unaccepted),
                        (unaccepted_floors.chain)().as_deref(),
                    )
            }),
            // The project's, for every chat of it but one that runs elsewhere.
            key_unaccepted: Box::new(move || {
                !away && enforcement::merge_lineage_waiting(&for_the_key)
            }),
        }
    }

    /// The stance of whatever `mode` answers each time, recording through `record(chat, said)`.
    pub fn reading(
        mode: impl Fn() -> Mode + Send + Sync + 'static,
        record: impl Fn(&str, &str) + Send + Sync + 'static,
    ) -> Self {
        let record = std::sync::Arc::new(record);
        let carried = record.clone();
        Self {
            mode: Box::new(mode),
            records: Records {
                undone: Box::new(move |chat, said| record(chat, said)),
                carried: Box::new(move |chat, merge| {
                    carried(chat, merge.repo);
                    Ok(())
                }),
                ending: Box::new(|_, _, _| Ok(())),
                lasting: None,
                teller: None,
            },
            unaccepted: Box::new(|| false),
            key_unaccepted: Box::new(|| false),
            away: false,
            refuses_new_issue: Box::new(|_, _| false),
        }
    }

    /// The stance of whatever `mode` answers each time, whatever the project's policy says, its
    /// lines written to the enforcement logs of the project at `root` as [`Self::for_chat`]'s are.
    pub fn reading_into(
        root: &Path,
        floors: &ChatFloors,
        mode: impl Fn() -> Mode + Send + Sync + 'static,
    ) -> Self {
        Self {
            records: logging_to(root, floors),
            ..Self::reading(mode, |_, _| {})
        }
    }
}

/// `guards.issues` for the chat of `floors`, in the project at `root`, read on each ask.
fn refusing_new_issues(
    root: &Path,
    started: enforcement::Resolved,
    floors: std::sync::Arc<ChatFloors>,
) -> NewIssue {
    let root = root.to_path_buf();
    Box::new(move |chat, repo| {
        let mode = run_for(
            &enforcement::in_force(&root),
            (floors.chain)().as_deref().filter(|_| false),
            &started,
            (floors.pressed)(),
        )
        .mode(Family::GuardsIssues);
        if mode == Mode::Off || !(floors.for_a_task)() {
            return false;
        }
        if mode == Mode::Log {
            enforcement::record(
                &root,
                floors.chat.as_deref().unwrap_or(chat),
                Family::GuardsIssues,
                enforcement::RULE_ISSUE_FROM_TASK,
                Some(repo),
            );
        }
        mode == Mode::Enforce
    })
}

/// How what the chat of `floors` merges is recorded in the project at `root`.
fn logging_to(root: &Path, floors: &ChatFloors) -> Records {
    let (for_undone, for_carried, for_ending) =
        (root.to_path_buf(), root.to_path_buf(), root.to_path_buf());
    Records {
        undone: Box::new(move |chat, said| {
            enforcement::record(
                &for_undone,
                chat,
                Family::GuardsMerge,
                RULE_MERGE_HOLD,
                Some(said),
            );
        }),
        carried: Box::new(move |chat, merge| enforcement::write_carried(&for_carried, chat, merge)),
        ending: Box::new(move |chat, merge, ending| {
            enforcement::write_ending(&for_ending, chat, merge, &ending.logged())
        }),
        lasting: floors.chat.clone(),
        teller: Some(floors.teller.clone()),
    }
}

impl Records {
    /// The id `chat`'s merges are recorded under.
    fn id_of<'a>(&'a self, chat: &'a str) -> &'a str {
        self.lasting.as_deref().unwrap_or(chat)
    }

    /// Who lists `merging` as in a merge queue (#11202), where it asks for a place in one.
    fn lists(&self, merging: &Merging) -> Option<&dyn MergeTeller> {
        matches!(merging, Merging::Carried { queues: true, .. })
            .then_some(self.teller.as_deref())
            .flatten()
    }
}

/// `merging` as its line names it, of the repo `repo`; `None` for what is not carried.
fn carried_of<'a>(repo: &'a str, merging: &'a Merging) -> Option<CarriedMerge<'a>> {
    let Merging::Carried {
        request,
        head,
        voucher,
        pushed_by,
        base,
        ..
    } = merging
    else {
        return None;
    };
    Some(CarriedMerge {
        repo,
        request: *request,
        head,
        voucher: Some(voucher),
        pushed_by: pushed_by.as_deref(),
        base,
    })
}

impl MergeStance for PolicyMergeStance {
    fn mode(&self) -> Mode {
        (self.mode)()
    }

    fn refuses_new_issue(&self, chat: &str, host: &str, repo: &str) -> bool {
        (self.refuses_new_issue)(chat, &format!("{host}/{repo}"))
    }

    fn forwarded(
        &self,
        chat: &str,
        host: &str,
        repo: &str,
        merging: &Merging,
    ) -> Result<(), MergeHeldBy> {
        // The log's one free field names the repo as `host/owner/repo`: where it happened, never
        // what the request said.
        let repo = format!("{host}/{repo}");
        let chat = self.records.id_of(chat);
        let Some(merge) = carried_of(&repo, merging) else {
            (self.records.undone)(chat, &repo);
            return Ok(());
        };
        if let Some(teller) = &self.records.teller
            && !teller.can_tell()
        {
            return Err(MergeHeldBy::UpdateUnkept);
        }
        let lists = self.records.lists(merging);
        if let Some(teller) = lists {
            teller
                .will_queue(chat, &merge)
                .map_err(|unlisted| match unlisted {
                    Unlisted::Unkept { list } => MergeHeldBy::QueueListUnkept {
                        list: list.map(|list| list.display().to_string()),
                    },
                    Unlisted::HeadMoving => MergeHeldBy::HeadMoving,
                    Unlisted::OpenedAgain { list } => MergeHeldBy::OpenedAgain {
                        list: list.map(|list| list.display().to_string()),
                    },
                })?;
        }
        (self.records.carried)(chat, &merge).map_err(|why| {
            if let Some(teller) = lists {
                let unsent = MergeEnding::Refused("not sent".to_owned());
                teller.queue_answered(chat, &merge, &unsent);
            }
            match why {
                enforcement::NotLogged::Full => MergeHeldBy::LogFull,
                enforcement::NotLogged::Unwritten { log } => MergeHeldBy::LogUnwritten {
                    log: log.display().to_string(),
                },
            }
        })
    }

    fn answered(
        &self,
        chat: &str,
        host: &str,
        repo: &str,
        merging: &Merging,
        ending: &MergeEnding,
    ) {
        let repo = format!("{host}/{repo}");
        let Some(merge) = carried_of(&repo, merging) else {
            return;
        };
        let chat = self.records.id_of(chat);
        if let Some(teller) = &self.records.teller
            && !teller.tell(chat, &merge, ending)
        {
            tracing::warn!("purlis: a carried merge's Inbox update was not kept");
        } else if let Err(why) = (self.records.ending)(chat, &merge, ending) {
            tracing::warn!("purlis: what became of a carried merge was not written ({why:?})");
        }
        // Last, so the watch ends a queued one only once its line says it is queued.
        if let Some(teller) = self.records.lists(merging) {
            teller.queue_answered(chat, &merge, ending);
        }
    }

    fn unaccepted(&self) -> bool {
        (self.unaccepted)()
    }

    fn key_unaccepted(&self) -> bool {
        (self.key_unaccepted)()
    }

    fn away(&self) -> bool {
        self.away
    }
}

#[cfg(test)]
mod carried_tests;

#[cfg(test)]
mod reach_tests;

#[cfg(test)]
mod refusal_tests;

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    #[test]
    fn a_stance_with_no_policy_holds_every_merge() {
        assert_eq!(HoldMerges.mode(), Mode::Enforce);
    }

    #[test]
    fn a_stance_reads_the_mode_on_each_ask() {
        let now = Arc::new(Mutex::new(Mode::Enforce));
        let seen = now.clone();
        let stance = PolicyMergeStance::reading(move || *seen.lock().unwrap(), |_, _| {});
        assert_eq!(stance.mode(), Mode::Enforce);
        *now.lock().unwrap() = Mode::Log;
        assert_eq!(stance.mode(), Mode::Log);
    }

    #[test]
    fn a_forwarded_merge_is_recorded_by_chat_and_repo_alone() {
        let lines = Arc::new(Mutex::new(Vec::new()));
        let kept = lines.clone();
        let stance = PolicyMergeStance::reading(
            || Mode::Log,
            move |chat, said| {
                kept.lock()
                    .unwrap()
                    .push((chat.to_owned(), said.to_owned()))
            },
        );
        let carried = Merging::Carried {
            request: 7,
            head: "1".repeat(40),
            voucher: "01JB0000000000000000000009".to_owned(),
            pushed_by: None,
            base: "main".to_owned(),
            queues: false,
        };
        assert_eq!(
            stance.forwarded("chat-a", "github.com", "acme/app", &carried),
            Ok(())
        );
        assert_eq!(
            *lines.lock().unwrap(),
            [("chat-a".to_owned(), "github.com/acme/app".to_owned())]
        );
    }

    #[test]
    fn a_process_the_app_did_not_answer_holds_even_where_the_project_says_log() {
        // Outside the app the policy a project's file names is never read (`enforcement::in_force`):
        // what cannot be read is enforced.
        enforcement::set_in_the_app_for_this_test(false);
        let stance = PolicyMergeStance::of(Path::new("/nonexistent/plane"), None);
        assert_eq!(stance.mode(), Mode::Enforce);
    }

    fn settings(text: &str) -> enforcement::Settings {
        enforcement::Settings::from_text(Some(text))
    }

    fn resolved(text: &str) -> enforcement::Resolved {
        enforcement::Resolved::of(&settings(text), &crate::sandbox::policy::Locks::none())
    }

    /// How the route runs the guard for a chat nobody dispatched, whose project's committed file
    /// says `text`, now and at its start.
    fn route_mode(text: &str) -> Mode {
        let live = resolved(text);
        merge_mode(&live, None, &live, false)
    }

    #[test]
    fn a_project_with_no_policy_holds_every_merge() {
        assert_eq!(route_mode(""), Mode::Enforce);
        assert_eq!(route_mode("[other]\nkey = 1\n"), Mode::Enforce);
    }

    #[test]
    fn the_default_template_holds_every_merge_though_the_hook_runs_the_guard_as_log() {
        let text = "[policy]\ntemplate = \"watch\"\n";
        assert_eq!(resolved(text).mode(Family::GuardsMerge), Mode::Log);
        assert_eq!(route_mode(text), Mode::Enforce);
        assert_eq!(route_mode("[policy]\nnetwork = \"log\"\n"), Mode::Enforce);
    }

    #[test]
    fn a_guards_merge_key_of_log_or_off_opts_in() {
        assert_eq!(route_mode("[policy]\nguards.merge = \"log\"\n"), Mode::Log);
        assert_eq!(route_mode("[policy]\nguards.merge = \"off\"\n"), Mode::Off);
        let beside = "[policy]\ntemplate = \"watch\"\nguards.merge = \"log\"\n";
        assert_eq!(route_mode(beside), Mode::Log);
        let enforce = "[policy]\nguards.merge = \"enforce\"\n";
        assert_eq!(route_mode(enforce), Mode::Enforce);
    }

    #[test]
    fn the_open_template_opts_in_and_the_stricter_templates_hold() {
        assert_eq!(route_mode("[policy]\ntemplate = \"open\"\n"), Mode::Off);
        for held in ["hold", "team", "strict"] {
            let text = format!("[policy]\ntemplate = \"{held}\"\n");
            assert_eq!(route_mode(&text), Mode::Enforce, "{held}");
        }
    }

    #[test]
    fn a_dispatched_chat_under_an_enforcing_asker_is_held_where_the_project_says_log() {
        let log = resolved("[policy]\nguards.merge = \"log\"\n");
        let asker = enforcement::Resolved::strict().spelled();
        assert_eq!(merge_mode(&log, None, &log, false), Mode::Log);
        assert_eq!(merge_mode(&log, Some(&asker), &log, false), Mode::Enforce);
    }

    #[test]
    fn a_loosening_after_the_chat_started_does_not_reach_its_route() {
        let enforce = resolved("[policy]\nguards.merge = \"enforce\"\n");
        let log = resolved("[policy]\nguards.merge = \"log\"\n");
        // Started under enforce; the project now says log: still held, as the hook holds it.
        assert_eq!(merge_mode(&log, None, &enforce, false), Mode::Enforce);
        // Started under log; the project now enforces: held at once.
        assert_eq!(merge_mode(&enforce, None, &log, false), Mode::Enforce);
    }

    #[test]
    fn a_lock_keeps_the_family_held_whatever_the_project_says() {
        use crate::sandbox::policy::Locks;
        let settings = enforcement::Settings::from_text(Some("[policy]\nguards.merge = \"log\"\n"));
        let locked = Locks::parse(
            r#"{"owner": "it", "enforcement": ["guards.merge"]}"#,
            Path::new("/etc/purlis/policy.json"),
        );
        assert_eq!(
            enforcement::under(&settings, &locked, Family::GuardsMerge),
            Mode::Enforce
        );
        assert_eq!(
            enforcement::under(&settings, &Locks::none(), Family::GuardsMerge),
            Mode::Log
        );
    }

    /// A plane whose committed file says `text`, the app's view of it, in a config home of its own.
    pub(super) fn app_plane(
        text: &str,
    ) -> (tempfile::TempDir, crate::sandbox::local::OwnConfigHome) {
        let home = crate::sandbox::local::OwnConfigHome::new();
        enforcement::set_in_the_app_for_this_test(true);
        let root = tempfile::tempdir().expect("a folder");
        commit(root.path(), text);
        (root, home)
    }

    pub(super) fn commit(root: &Path, text: &str) {
        std::fs::write(root.join("charter.toml"), text).expect("the committed file");
    }

    pub(super) fn press(root: &Path) {
        enforcement::press(root, &enforcement::digest_of(root)).expect("the press is kept");
    }

    #[test]
    fn an_opt_in_committed_on_a_watch_project_is_held_until_the_person_accepts_it() {
        // `watch` already runs `guards.merge` as `log`, so the opt-in changes no mode.
        let (root, _home) = app_plane(
            "[policy]
template = \"watch\"\n",
        );
        assert_eq!(
            PolicyMergeStance::of(root.path(), None).mode(),
            Mode::Enforce
        );
        commit(root.path(), "[policy]\nguards.merge = \"log\"\n");
        let before = PolicyMergeStance::of(root.path(), None);
        assert_eq!(before.mode(), Mode::Enforce, "committed, not accepted");
        assert!(
            enforcement::waiting(root.path())
                .iter()
                .any(|(family, _, _)| *family == Family::GuardsMerge),
            "the window offers the press"
        );
        press(root.path());
        // A chat started after the press forwards; one started before keeps what it started under.
        assert_eq!(PolicyMergeStance::of(root.path(), None).mode(), Mode::Log);
        assert_eq!(before.mode(), Mode::Enforce);
        assert!(enforcement::waiting(root.path()).is_empty());
    }

    /// What a chat's hook runs for `guards.merge`, as a process that is not the app, given the
    /// app's answer for it now (`pressed`: whether it says the person pressed since the chat
    /// started) and what the chat started under (its `PURLIS_POLICY`).
    fn hook_runs(root: &Path, started: &enforcement::Resolved, pressed: bool) -> Mode {
        let answer = enforcement::in_force(root).with_pressed(pressed);
        enforcement::set_in_the_app_for_this_test(false);
        enforcement::answered_by_the_app(Some(answer));
        enforcement::set_started_for_this_test(Some(&started.spelled()));
        let runs = enforcement::in_force(root).mode(Family::GuardsMerge);
        enforcement::set_started_for_this_test(None);
        enforcement::set_in_the_app_for_this_test(true);
        runs
    }

    #[test]
    fn within_one_run_of_the_app_the_route_runs_what_the_hook_runs_before_and_after_a_press() {
        // Accepted as `enforce`, and the chat started then; the project now says `log`.
        let (root, _home) = app_plane("[policy]\nguards.merge = \"enforce\"\n");
        press(root.path());
        let started = enforcement::at_start(root.path());
        let presses = std::sync::Arc::new(enforcement::Presses::default());
        let reads = presses.clone();
        let stance = PolicyMergeStance::for_chat(
            root.path(),
            ChatFloors {
                chain: Box::new(|| None),
                pressed: Box::new(move || reads.since_started(Some("chat-1"))),
                started: None,
                away: false,
                chat: None,
                teller: Arc::new(TellsNobody),
                for_a_task: Box::new(|| false),
            },
        );
        commit(root.path(), "[policy]\nguards.merge = \"log\"\n");
        // Before the press both keep the start's floor.
        assert_eq!(stance.mode(), Mode::Enforce);
        assert_eq!(hook_runs(root.path(), &started, false), Mode::Enforce);
        press(root.path());
        // Committed and accepted, but no press reached this chat yet: both still floored.
        assert_eq!(stance.mode(), Mode::Enforce);
        assert_eq!(hook_runs(root.path(), &started, false), Mode::Enforce);
        presses.pressed(["chat-1"], []);
        assert_eq!(stance.mode(), Mode::Log);
        assert_eq!(hook_runs(root.path(), &started, true), Mode::Log);
    }

    #[test]
    fn after_an_app_restart_a_reattached_route_holds_merges_unless_its_hook_would_let_them_through()
    {
        // Accepted and opted in to `log` now; the chat started under `enforce`, as its host
        // recorded it, and its hook still reads that start from `PURLIS_POLICY`.
        let (root, _home) = app_plane("[policy]\nguards.merge = \"log\"\n");
        press(root.path());
        let recorded = resolved("[policy]\nguards.merge = \"enforce\"\n");
        let reattached = |started: Option<String>| {
            PolicyMergeStance::for_chat(
                root.path(),
                ChatFloors {
                    chain: Box::new(|| None),
                    pressed: Box::new(|| false),
                    started,
                    away: false,
                    chat: None,
                    teller: Arc::new(TellsNobody),
                    for_a_task: Box::new(|| false),
                },
            )
        };
        let held = reattached(Some(recorded.spelled()));
        assert_eq!(held.mode(), Mode::Enforce);
        assert_eq!(hook_runs(root.path(), &recorded, false), Mode::Enforce);
        // Started under `log`, as recorded: both let it through.
        let let_through = enforcement::at_start(root.path());
        assert_eq!(
            reattached(Some(let_through.spelled())).mode(),
            hook_runs(root.path(), &let_through, false)
        );
        assert_eq!(hook_runs(root.path(), &let_through, false), Mode::Log);
        // No recorded start: the policy in force, not the strictest floor.
        assert_eq!(reattached(None).mode(), Mode::Log);
        // A recorded start that does not read is enforced, as the hook reads it.
        assert_eq!(
            reattached(Some("nonsense".to_owned())).mode(),
            Mode::Enforce
        );
    }

    #[test]
    fn a_route_made_after_an_app_restart_reads_no_press_and_keeps_the_floor_it_was_made_with() {
        let enforce = resolved("[policy]\nguards.merge = \"enforce\"\n");
        let log = resolved("[policy]\nguards.merge = \"log\"\n");
        // A new app's record holds no press: the start floors the route.
        let presses = enforcement::Presses::default();
        assert_eq!(
            merge_mode(&log, None, &enforce, presses.since_started(Some("chat-1"))),
            Mode::Enforce
        );
        // A chain the press did not lift keeps flooring it, pressed or not.
        let strict = enforcement::Resolved::strict().spelled();
        assert_eq!(merge_mode(&log, Some(&strict), &log, true), Mode::Enforce);
    }

    #[test]
    fn an_off_committed_and_not_accepted_is_held_not_forwarded() {
        let (root, _home) = app_plane("[policy]\nguards.merge = \"off\"\n");
        assert_eq!(
            PolicyMergeStance::of(root.path(), None).mode(),
            Mode::Enforce
        );
        press(root.path());
        assert_eq!(PolicyMergeStance::of(root.path(), None).mode(), Mode::Off);
    }

    #[test]
    fn an_accepted_opt_in_removed_from_head_is_held_at_once() {
        let (root, _home) = app_plane("[policy]\nguards.merge = \"log\"\n");
        press(root.path());
        let stance = PolicyMergeStance::of(root.path(), None);
        assert_eq!(stance.mode(), Mode::Log);
        commit(root.path(), "[policy]\ntemplate = \"watch\"\n");
        assert_eq!(stance.mode(), Mode::Enforce, "a tightening is immediate");
        // Put back, it is a loosening again and waits for its own press.
        commit(root.path(), "[policy]\nguards.merge = \"log\"\n");
        assert_eq!(stance.mode(), Mode::Enforce);
        press(root.path());
        assert_eq!(PolicyMergeStance::of(root.path(), None).mode(), Mode::Log);
    }

    #[test]
    fn an_acceptance_kept_before_the_opt_in_existed_reads_as_not_opted_in() {
        let mut kept = enforcement::committed_for_test("[policy]\nguards.merge = \"log\"\n")
            .as_kept_for_test();
        assert_eq!(
            kept.remove("guards.merge.opted_in").as_deref(),
            Some("true")
        );
        assert!(!enforcement::Resolved::of_kept_for_test(&kept).merges_opted_in());
    }

    /// The `guards.merge` rows of `text` against an acceptance of the same file, minus its opt-in.
    fn merge_rows(text: &str) -> Vec<(Family, Mode, Mode)> {
        let committed = enforcement::committed_for_test(text);
        let mut kept = committed.as_kept_for_test();
        kept.remove("guards.merge.opted_in");
        committed
            .looser_than(&enforcement::Resolved::of_kept_for_test(&kept))
            .into_iter()
            .filter(|(family, _, _)| *family == Family::GuardsMerge)
            .collect()
    }

    #[test]
    fn an_opt_in_that_resolves_to_enforce_waits_for_nothing() {
        for text in [
            "[policy]\ntemplate = \"strict\"\n",
            "[policy]\ntemplate = \"team\"\n",
            "[policy]\ntemplate = \"hold\"\n",
            "[policy]\nguards.merge = \"enforce\"\n",
            "[policy]\ntemplate = \"open\"\nguards.merge = \"enforce\"\n",
        ] {
            assert!(merge_rows(text).is_empty(), "{text}");
            assert!(
                !enforcement::committed_for_test(text).merges_opted_in(),
                "{text}"
            );
        }
    }

    #[test]
    fn an_opt_in_that_resolves_below_enforce_still_waits() {
        assert_eq!(
            merge_rows("[policy]\ntemplate = \"watch\"\nguards.merge = \"log\"\n"),
            vec![(Family::GuardsMerge, Mode::Log, Mode::Log)],
            "a row with equal modes is the opt-in's, not a change of the hook's mode"
        );
        assert!(!merge_rows("[policy]\ntemplate = \"open\"\n").is_empty());
    }

    #[test]
    fn a_spelling_reads_as_opted_in_only_to_be_joined_with_an_accepted_answer() {
        // `Resolved::parse` says nothing of the opt-in and so defaults it to `true`, which is safe
        // only because the route always joins it (`stricter`) with a committed-and-accepted answer.
        let spelled = enforcement::Resolved::parse("guards.merge=log");
        assert!(spelled.merges_opted_in());
        let not_accepted = enforcement::committed_for_test("[policy]\nguards.merge = \"log\"\n");
        let accepted_nothing = enforcement::Resolved::strict();
        assert!(!not_accepted.stricter(&accepted_nothing).merges_opted_in());
        assert!(!spelled.stricter(&accepted_nothing).merges_opted_in());
    }

    #[test]
    fn merges_are_unaccepted_where_the_committed_file_lets_them_through_and_the_acceptance_does_not()
     {
        let text = |mode: &str| format!("[policy]\nguards.merge = \"{mode}\"\n");
        let log = enforcement::committed_for_test(&text("log"));
        let enforce = enforcement::committed_for_test(&text("enforce"));
        let watch = enforcement::committed_for_test("");
        let now = enforcement::in_force_for_test;
        // Waiting: the file opts in, this machine accepted nothing of it.
        assert!(merges_unaccepted(&now(&log, &watch), &log, None));
        // Broken: what a broken acceptance counts as lets nothing through.
        let broken = enforcement::broken_accepted();
        assert!(merges_unaccepted(&now(&log, &broken), &log, None));
        // Waiting, opted in on both sides: the file loosened `guards.merge` and the acceptance
        // still enforces it, which `Resolved::unaccepted` says.
        assert!(merges_unaccepted(&now(&log, &enforce), &log, None));
        // Accepted, the acceptance is not the cause.
        assert!(!merges_unaccepted(&now(&log, &log), &log, None));
        // A file that enforces merges on its own merits, or never opted in, holds them whatever
        // was accepted.
        assert!(!merges_unaccepted(&now(&enforce, &enforce), &enforce, None));
        assert!(!merges_unaccepted(&now(&watch, &watch), &watch, None));
        assert!(!merges_unaccepted(&now(&watch, &broken), &watch, None));
    }
}
