// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The held acts the app holds**, until the person answers (ADR 0128 D8).
//!
//! In memory only. One ask per chat and key (a tag's name, a release's tag, a branch, a source);
//! [`AT_MOST_PER_CHAT`] of one chat's at most.
//!
//! **Every ending reaches the chat** (#7691): an ask that is done, fails, is withdrawn (its branch
//! behind its base, or what it was read from gone), is put away by the person's Don't, or waits
//! longer than [`MOST_WAIT`] is told to whoever [`HeldActs::tell_endings_to`] names, as the one
//! line of [`crate::askoutcome::Outcome`], and kept for the chat's next ask of the same act
//! ([`HeldActs::take_ended`]). An ask the window could not show ([`HeldActs::withdraw`]) is told
//! in the answer to the request that raised it, and a closed chat has nobody to tell.

use std::sync::{Arc, Mutex};

use super::{
    AT_MOST_PER_CHAT, Act, MOST_QUEUED, Prepared, Refused, Requested, Shown, World, locked, pinned,
    prepare, scope_of,
};
use crate::askoutcome::{About, Answer, Outcome};
use crate::harness::asks::{Answerer, HumanScope};
use crate::mergehold::HeadSha;

/// **How long a held act waits on the person**, in seconds (#7691): past it, it goes unanswered
/// and its chat is told so ([`Answer::NotAnswered`]), so no chat waits on an ask for ever.
pub const MOST_WAIT: u64 = 4 * 60 * 60;

/// **How long an ending is kept for its chat's next ask**, in seconds from the ask it ends was
/// last made (#7691): an ask ends within [`MOST_WAIT`] of that, so its ending is kept at least
/// [`MOST_WAIT`] more, and a push much later is never answered with a stale line.
pub const MOST_KEPT: u64 = 2 * MOST_WAIT;

/// The most endings kept for chats' next asks, across every chat: the oldest goes first.
const MOST_ENDED: usize = 64;

/// **Who is told how a held act ended**: the chat's session, and the line it is told.
pub type Told = Arc<dyn Fn(u32, Outcome) + Send + Sync>;

/// **What became of an ask.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Asked {
    /// The person is asked: the ask's id, and whether it is a new row (`false`: the chat's ask
    /// for it waits already, and shows what was read now).
    Held { id: u64, new: bool },
    /// Not offered, for this reason. Nobody is asked.
    Refused(Refused),
    /// The chat has as many held acts waiting as one chat may.
    TooMany,
}

/// **One held act that waits.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waiting {
    pub id: u64,
    pub session: u32,
    /// What the chat asked, pinned to what the ask read ([`pinned`]).
    pub requested: Requested,
    /// What will happen, and what the person is shown of it.
    pub prepared: Prepared,
    pub since: u64,
    /// **The nonce the first press returned** (ADR 0128 D8.5): the second press names it, so a
    /// second press is only ever of a first the window was answered, and a double click of the
    /// first is not a second.
    pub nonce: Option<String>,
}

/// **What a press did.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pressed {
    /// The first press: the facts were read again and are as shown. The second press names the
    /// nonce and performs. A repeat of the first press gets the same nonce and performs nothing.
    AsksOnceMore { shown: Box<Shown>, nonce: String },
    /// The act was performed.
    Done(Box<Performed>),
}

/// **What a performed act was.** The act is the one the person was shown.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Performed {
    pub act: Act,
    /// The human who pressed, which no chat can be.
    pub by: HumanScope,
    /// A fork, made: the app records it (ADR 0128 D4).
    pub forked: Option<super::Forked>,
    /// **The commit a CI-file push published**, as the forge named it (#8273): one commit on the
    /// base with the tip's tree, never the tip itself. The app brings the chat's branch to it.
    pub published: Option<HeadSha>,
}

/// Why a press performed nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotDone {
    /// No such ask waits: answered already, put away, or its chat gone.
    #[error("this is not waiting any more, so nothing was done")]
    NotHeld,
    /// Only the person at the window answers a held act (ADR 0128 D5): not `charter inbox`, not a
    /// shell, not a socket.
    #[error("a held act is answered in the purlis window only, so nothing was done")]
    NotTheWindow,
    /// The tag was made but the release was not: said exactly, so nobody reads it as nothing done.
    #[error(
        "the tag {tag} was made at {at}, but the release was not: {why}. The ask now shows the \
         release against that tag"
    )]
    TagMadeReleaseFailed {
        tag: String,
        at: String,
        why: String,
    },
    /// The press was of a row that is not what the ask shows now.
    #[error("the ask no longer shows what you pressed, so nothing was done. Read it again")]
    NotWhatYouSaw,
    /// The forge says something else now, so the ask is the new one and nothing was done.
    #[error(
        "what you were asked about has changed since: it is now {now}. Nothing was done, and the \
         ask shows it as it stands"
    )]
    Changed { now: String },
    /// What the ask shows changed while the act stayed the same: it asks again.
    #[error("what the ask shows changed since you read it, so nothing was done. Read it again")]
    ShowsOtherwise,
    /// The act is no longer offered, for this reason. The ask is withdrawn, and its chat told.
    #[error("This ask is withdrawn, and the chat was told why. {0}")]
    Refused(Refused),
    /// **The read before the press could not be done for a reason that may pass** (#7691,
    /// #8243): purlis could not check the push. Nothing was done, the ask waits as it was, and its
    /// chat is told nothing, since nothing ended.
    #[error("{}", waits_said(.0))]
    Waits(Refused),
    /// **An approved push failed**, in these words (#7691), for good: the ask has ended and its
    /// chat was told. The chat pushes again for a new ask.
    #[error("failed: {0}. The ask has ended, and the chat was told")]
    PushFailed(String),
    /// **Whether an approved push was made is not known** (#7691): the forge gave no clear answer
    /// to moving the branch. The ask has ended, and its chat was told to fetch and check.
    #[error(
        "the forge gave no clear answer to moving the branch ({0}), so purlis cannot tell whether \
         it was pushed. The ask has ended, and the chat was told to fetch the branch and check"
    )]
    PushUnknown(String),
    /// **The second sign-in could not be had now** (#8265), in these words, which say what the
    /// person does (make it, or unlock the keychain): nothing was pushed, and the ask waits for
    /// them to press again. Its chat is told nothing, since nothing ended.
    #[error("{0}. Nothing was pushed, and the ask waits")]
    WorkflowCredential(String),
    /// The forge did not say it was done, in its words, and the ask waits. A tag, release or
    /// fork call that got no answer may have been done after all (#8254), so this never claims
    /// it was not.
    #[error(
        "the forge did not confirm it: {0}. The ask waits: check the forge, and if it was not \
         done, press it again"
    )]
    Forge(String),
    /// purlis did not send it, in its words: the push was more than purlis sends through the
    /// forge's API, the branch had moved from the base the ask showed, or its name is not one git
    /// allows (#8275). The forge was asked nothing. Every such cause is permanent for this tip, so
    /// **the ask ends** ([`Answer::Failed`]) and its chat is told: pressing again could never send
    /// it.
    #[error("purlis did not send the push: {0}. The ask has ended, and the chat was told")]
    NotSent(String),
    /// The forge answered 401 to the second sign-in: it is dead and sending the push again can
    /// never work, so the ask ends. Carries the host and the forge's words.
    #[error(
        "{host} refused the sign-in that allows CI files, so nothing was pushed: {said}. Allow CI \
         files again in Settings › You › Accounts, then ask the chat to push again"
    )]
    SecondSignInRefused { host: String, said: String },
    /// The fork the forge made is not in the person's own account. Nothing was recorded.
    #[error(
        "the forge made {made}, which is not in your account {account}, so purlis did not record it"
    )]
    ForkElsewhere { made: String, account: String },
}

#[derive(Debug, Default)]
struct State {
    next: u64,
    held: Vec<Waiting>,
    desk: Vec<(u32, Requested)>,
    /// When each chat's reads were last made (seconds), within [`RATE_WINDOW`].
    asked: Vec<(u32, u64)>,
    /// How each chat's last ask of a key ended, with when that ask was last made, until its next
    /// ask of that key takes it or [`MOST_KEPT`] passes.
    ended: Vec<Ended>,
}

/// The most asks one chat may have read in [`RATE_WINDOW`] seconds. Each read is calls on the
/// person's API budget, and a try again of an ask that changed resets the press's nonce.
pub const RATE_LIMIT: usize = 20;

/// The most asks all chats together may have read in [`RATE_WINDOW`] seconds: many chats, each
/// under [`RATE_LIMIT`], are still one person's API budget.
pub const RATE_LIMIT_ALL: usize = 60;

/// The window [`RATE_LIMIT`] counts in, in seconds.
pub const RATE_WINDOW: u64 = 600;

/// **How one ask ended**, kept for its chat's next ask of the same key.
#[derive(Debug)]
struct Ended {
    session: u32,
    key: String,
    /// When the ask it ends was last made.
    since: u64,
    outcome: Outcome,
}

/// **The held acts the app holds.**
#[derive(Default)]
pub struct HeldActs {
    state: Mutex<State>,
    told: Mutex<Option<Told>>,
}

impl std::fmt::Debug for HeldActs {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeldActs")
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// [`RATE_LIMIT`] and [`RATE_WINDOW`], for a test to count against.
pub fn holds_limits() -> (usize, u64) {
    (RATE_LIMIT, RATE_WINDOW)
}

/// [`RATE_LIMIT_ALL`], for a test to count against.
pub fn holds_global_limit() -> usize {
    RATE_LIMIT_ALL
}

/// What a chat is told when every chat together has asked too often.
const RATE_LIMITED_ALL: &str = "Chats have asked for held acts 60 times in the last 10 minutes, \
    which is the most all chats may, so this ask was not read. Wait, then ask once";

/// What a chat is told when it has asked too often.
const RATE_LIMITED: &str = "This chat has asked for held acts 20 times in the last 10 minutes, \
    which is the most one chat may, so this ask was not read. Wait, then ask once";

/// A request whose words are longer than purlis shows is not queued.
fn bounded(requested: &Requested) -> Result<(), Refused> {
    if let Requested::Release { title, notes, .. } = requested {
        super::prepare::within_title_and_notes(title, notes)?;
    }
    Ok(())
}

/// The key two asks of one chat share when they are the same act asked again.
fn key(requested: &Requested) -> String {
    match requested {
        Requested::Tag { repo, name, .. } => format!("tag {} {}", repo.as_str(), name.as_str()),
        Requested::Release { repo, tag, .. } => {
            format!("release {} {}", repo.as_str(), tag.as_str())
        }
        Requested::CiPush { repo, branch, .. } => {
            format!("ci {} {}", repo.as_str(), branch.as_str())
        }
        Requested::Fork { source } => format!("fork {}", source.as_str()),
        Requested::Merge(request) => format!("merge {}", request.number),
    }
}

impl HeldActs {
    /// **Chat `session` asks for `requested`** at `now`. The act is read from the forge and the
    /// clone ([`prepare`]), and held for the person.
    ///
    /// **Unattended, nothing is asked and nothing is done** (D8.4): `attended` false refuses with
    /// [`super::NOBODY_HERE`] and queues the request for a desktop that connects.
    ///
    /// A try again for the same key at the same act shows what is read now, the one ask still. At
    /// another act (a base that moved, another commit) it retires the old and waits as a new one,
    /// so what the person was looking at is never rewritten under them.
    pub fn ask(
        &self,
        world: &World<'_>,
        session: u32,
        attended: bool,
        requested: &Requested,
        now: u64,
    ) -> Asked {
        if !attended {
            // What is queued is held in memory until a desktop connects: a release's words are
            // bounded before they are, as they are before they are shown.
            if let Err(why) = bounded(requested) {
                return Asked::Refused(why);
            }
            let mut state = locked(&self.state);
            let queued = state.desk.len() < MOST_QUEUED
                && !state
                    .desk
                    .iter()
                    .any(|(of, one)| *of == session && key(one) == key(requested));
            if queued {
                state.desk.push((session, requested.clone()));
            }
            return Asked::Refused(Refused::Unattended { queued });
        }
        {
            // Counted before anything is read from the forge: a chat that asks in a loop spends
            // no more of the person's API budget, and cannot keep resetting a nonce.
            let mut state = locked(&self.state);
            state
                .asked
                .retain(|(_, at)| at.saturating_add(RATE_WINDOW) > now);
            if state.asked.iter().filter(|(of, _)| *of == session).count() >= RATE_LIMIT {
                return Asked::Refused(Refused::Text(RATE_LIMITED));
            }
            if state.asked.len() >= RATE_LIMIT_ALL {
                return Asked::Refused(Refused::Text(RATE_LIMITED_ALL));
            }
            state.asked.push((session, now));
        }
        let prepared = match prepare(world, requested) {
            Ok(prepared) => prepared,
            Err(why) => return Asked::Refused(why),
        };
        let requested = pinned(requested, &prepared);
        let wanted = key(&requested);
        let mut state = locked(&self.state);
        if let Some(at) = state
            .held
            .iter()
            .position(|one| one.session == session && key(&one.requested) == wanted)
        {
            if state.held[at].prepared.act == prepared.act {
                let one = &mut state.held[at];
                // The wait counts from the latest ask of it (#7691).
                one.since = now;
                if one.prepared != prepared {
                    one.prepared = prepared;
                    one.nonce = None;
                }
                return Asked::Held {
                    id: one.id,
                    new: false,
                };
            }
            state.held.remove(at);
        }
        if state
            .held
            .iter()
            .filter(|one| one.session == session)
            .count()
            >= AT_MOST_PER_CHAT
        {
            return Asked::TooMany;
        }
        state.next += 1;
        let id = state.next;
        state.held.push(Waiting {
            id,
            session,
            requested,
            prepared,
            since: now,
            nonce: None,
        });
        Asked::Held { id, new: true }
    }

    /// Every held act that waits, oldest first.
    pub fn every(&self) -> Vec<Waiting> {
        locked(&self.state).held.clone()
    }

    /// What the person is shown of ask `id`, with the digest a press hands back.
    pub fn shown(&self, id: u64) -> Option<(Shown, String)> {
        locked(&self.state)
            .held
            .iter()
            .find(|one| one.id == id)
            .map(|one| (one.prepared.shown.clone(), one.prepared.digest()))
    }

    /// The requests queued while nobody was present, taken by a desktop that connects. Each is
    /// asked again, and read again, when it is.
    pub fn take_queued(&self) -> Vec<(u32, Requested)> {
        std::mem::take(&mut locked(&self.state).desk)
    }

    /// **The person's press** of ask `id`, of the row whose digest is `digest`.
    ///
    /// The forge and the clone are read again ([`prepare`]) and the ask is checked against what
    /// they say now:
    ///
    /// - the act is no longer offered: the ask is gone, nothing was done, and its chat is told
    ///   why; but where purlis could not look ([`Refused::CannotCheck`]), the ask waits as it was
    ///   ([`NotDone::Waits`]), so a press again is the retry. A CI-file push no sign-in could make
    ///   ([`Refused::NoWorkflowCredential`], #8265) is withdrawn like any other: making a sign-in
    ///   cannot help it. One whose second sign-in is not made yet is read at the push
    ///   ([`NotDone::WorkflowCredential`]) and waits there;
    /// - the act is another (a tag now exists, a base moved, a repository is another): the ask is
    ///   replaced by one at what is true now, and nothing was done ([`NotDone::Changed`]);
    /// - the act is the same and what is shown differs: it is shown as it is now, and asks again
    ///   ([`NotDone::ShowsOtherwise`]);
    /// - otherwise, the first press only asks once more ([`Pressed::AsksOnceMore`]) and the second
    ///   performs, **exactly the act the store holds**, once: a second press of a done act finds
    ///   nothing.
    ///
    /// A performed act that fails for good ends the ask and tells its chat ([`NotDone::PushFailed`],
    /// [`NotDone::SecondSignInRefused`], [`NotDone::PushUnknown`], [`NotDone::NotSent`]); one that
    /// may work if pressed
    /// again (a timeout, a server error, a rate limit, a missing CI-file sign-in) waits again.
    ///
    /// `by` is the human who pressed, made only from the window's own connection.
    pub fn press(
        &self,
        world: &World<'_>,
        id: u64,
        digest: &str,
        nonce: Option<&str>,
        by: Answerer,
    ) -> Result<Pressed, NotDone> {
        if scope_of(by) != HumanScope::LocalUi {
            return Err(NotDone::NotTheWindow);
        }
        let held = {
            let state = locked(&self.state);
            state
                .held
                .iter()
                .find(|one| one.id == id)
                .cloned()
                .ok_or(NotDone::NotHeld)?
        };
        if held.prepared.digest() != digest {
            return Err(NotDone::NotWhatYouSaw);
        }
        // The read just before the press: the only thing that can be performed is what it says.
        let fresh = match prepare(world, &held.requested) {
            Ok(fresh) => fresh,
            // Nobody could look (a commit it is compared with could not be fetched): the ask
            // waits as it was, with nothing done, and pressing again reads it again (#8243).
            // A CI-file push no sign-in could make is not among them (#8265): it is withdrawn
            // below, and its chat told why.
            Err(why @ Refused::CannotCheck(_)) => {
                return Err(NotDone::Waits(why));
            }
            Err(why) => {
                if let Some(one) = self.drop_ask(id) {
                    self.end(&one, withdrawn(&why));
                }
                return Err(NotDone::Refused(why));
            }
        };
        if fresh.act != held.prepared.act {
            let now = fresh
                .shown
                .rows
                .iter()
                .map(|row| format!("{}: {}", row.label, row.value))
                .collect::<Vec<_>>()
                .join("; ");
            self.replace(id, fresh);
            return Err(NotDone::Changed { now });
        }
        if fresh != held.prepared {
            self.replace(id, fresh);
            return Err(NotDone::ShowsOtherwise);
        }
        // Decided on what the store holds now, in one hold of its lock: an ask another press or a
        // chat's try again replaced meanwhile is never taken as the one that was read.
        let taken = {
            let mut state = locked(&self.state);
            let at = state
                .held
                .iter()
                .position(|one| one.id == id)
                .ok_or(NotDone::NotHeld)?;
            if state.held[at].prepared != fresh {
                return Err(NotDone::ShowsOtherwise);
            }
            match (state.held[at].nonce.clone(), nonce) {
                // The first press: it asks once more, and hands back the nonce the second names.
                (None, _) => {
                    let nonce = uuid::Uuid::new_v4().to_string();
                    state.held[at].nonce = Some(nonce.clone());
                    return Ok(Pressed::AsksOnceMore {
                        shown: Box::new(fresh.shown),
                        nonce,
                    });
                }
                // The first press again (a double click): the same answer, and nothing performed.
                (Some(stored), None) => {
                    return Ok(Pressed::AsksOnceMore {
                        shown: Box::new(fresh.shown),
                        nonce: stored,
                    });
                }
                (Some(stored), Some(given)) if stored != given => {
                    return Err(NotDone::NotWhatYouSaw);
                }
                // Taken out, so a second press of this ask finds nothing, whatever the forge says.
                (Some(_), Some(_)) => state.held.remove(at),
            }
        };
        let pushing = matches!(taken.prepared.act, Act::CiPush { .. });
        match perform(world, &taken.prepared.act) {
            Ok(Made { forked, published }) => {
                self.end(&taken, Answer::Done { pushed: pushing });
                Ok(Pressed::Done(Box::new(Performed {
                    act: taken.prepared.act,
                    by: scope_of(by),
                    forked,
                    published,
                })))
            }
            // The second sign-in is dead: the ask ends, with no offer to press once more.
            Err(NotDone::SecondSignInRefused { host, said }) => {
                self.end(
                    &taken,
                    Answer::Failed {
                        why: format!(
                            "{host} refused the sign-in that allows CI files ({said}); the \
                             person must allow CI files again"
                        ),
                    },
                );
                Err(NotDone::SecondSignInRefused { host, said })
            }
            // An approved push the forge refused for good ends, and says why (#7691). One it may
            // take if pressed again (a timeout, a server error, a rate limit, a missing CI-file
            // sign-in) waits again, below.
            Err(NotDone::PushFailed(why)) => {
                self.end(&taken, Answer::Failed { why: why.clone() });
                Err(NotDone::PushFailed(why))
            }
            // purlis could never send this push (#8275): the ask ends, in purlis's words.
            Err(NotDone::NotSent(said)) => {
                self.end(
                    &taken,
                    Answer::Failed {
                        why: format!("purlis did not send the push: {said}"),
                    },
                );
                Err(NotDone::NotSent(said))
            }
            // The branch may have moved: pressing again is no answer, the chat fetches and checks.
            Err(NotDone::PushUnknown(why)) => {
                self.end(&taken, Answer::Unknown { why: why.clone() });
                Err(NotDone::PushUnknown(why))
            }
            Err(why) => {
                let mut state = locked(&self.state);
                // The ask waits again, as it was, unless the chat asked it again meanwhile.
                if !state.held.iter().any(|one| {
                    one.session == taken.session && key(&one.requested) == key(&taken.requested)
                }) {
                    state.held.push(taken.clone());
                }
                drop(state);
                // A tag made and a release not: the ask is read again, so it shows the release
                // against the tag that is there.
                if matches!(why, NotDone::TagMadeReleaseFailed { .. })
                    && let Ok(fresh) = prepare(world, &taken.requested)
                {
                    self.replace(taken.id, fresh);
                }
                Err(why)
            }
        }
    }

    /// **The person's Don't**: the ask waits no more and nothing is done. Answers whether it was
    /// waiting.
    pub fn dont(&self, id: u64, by: Answerer) -> Result<bool, NotDone> {
        self.put_away(id, by, Answer::KeptBlocked { reason: None })
    }

    /// **The person protected `branch` in place of pressing** (#8747): the ask waits no more,
    /// nothing is pushed, and its chat is told to push again. Answers whether it was waiting.
    pub fn protected(&self, id: u64, by: Answerer, branch: &str) -> Result<bool, NotDone> {
        self.put_away(
            id,
            by,
            Answer::Protected {
                branch: branch.to_owned(),
            },
        )
    }

    fn put_away(&self, id: u64, by: Answerer, answer: Answer) -> Result<bool, NotDone> {
        if scope_of(by) != HumanScope::LocalUi {
            return Err(NotDone::NotTheWindow);
        }
        let Some(one) = self.drop_ask(id) else {
            return Ok(false);
        };
        self.end(&one, answer);
        Ok(true)
    }

    /// **Every ask that has waited [`MOST_WAIT`] or longer at `now` goes, unanswered**, and its
    /// chat is told so (#7691).
    pub fn expire(&self, now: u64) {
        let gone: Vec<Waiting> = {
            let mut state = locked(&self.state);
            let (gone, kept) = std::mem::take(&mut state.held)
                .into_iter()
                .partition(|one| one.since.saturating_add(MOST_WAIT) <= now);
            state.held = kept;
            gone
        };
        for one in &gone {
            self.end(one, Answer::NotAnswered);
        }
    }

    /// From now on, `told` is told how each held act ended (#7691): the last one set.
    pub fn tell_endings_to(&self, told: Told) {
        *locked(&self.told) = Some(told);
    }

    /// **How chat `session`'s last ask of the act `requested` names ended**, once, at `now`: its
    /// next ask of it is answered with this too, so it is never told only that the person is
    /// asked. An ending older than [`MOST_KEPT`] is gone.
    pub fn take_ended(&self, session: u32, requested: &Requested, now: u64) -> Option<Outcome> {
        let wanted = key(requested);
        let mut state = locked(&self.state);
        state
            .ended
            .retain(|one| one.since.saturating_add(MOST_KEPT) > now);
        let at = state
            .ended
            .iter()
            .position(|one| one.session == session && one.key == wanted)?;
        Some(state.ended.remove(at).outcome)
    }

    /// **Ask `one` has ended with `answer`**: kept for its chat's next ask of it, and told.
    fn end(&self, one: &Waiting, answer: Answer) {
        let outcome = Outcome {
            about: About::HeldAct {
                ask: one.id,
                act: one.prepared.shown.kind.to_owned(),
                repo: one.prepared.shown.repo.clone(),
                named: super::said::named(&one.prepared.shown)
                    .unwrap_or_default()
                    .to_owned(),
            },
            answer,
        };
        {
            let wanted = key(&one.requested);
            let mut state = locked(&self.state);
            state
                .ended
                .retain(|kept| !(kept.session == one.session && kept.key == wanted));
            if state.ended.len() >= MOST_ENDED {
                state.ended.remove(0);
            }
            state.ended.push(Ended {
                session: one.session,
                key: wanted,
                since: one.since,
                outcome: outcome.clone(),
            });
        }
        // Told outside the store's lock: the teller takes locks of its own.
        let told = locked(&self.told).clone();
        if let Some(told) = told {
            told(one.session, outcome);
        }
    }

    /// **Ask `id` is withdrawn, unanswered**: the person's window could not show it (#7685), so
    /// it waits on nobody. Answers whether it was waiting.
    pub fn withdraw(&self, id: u64) -> bool {
        self.drop_ask(id).is_some()
    }

    /// Chat `session` has closed: none of its held acts waits.
    pub fn forget(&self, session: u32) {
        let mut state = locked(&self.state);
        state.held.retain(|one| one.session != session);
        state.desk.retain(|(of, _)| *of != session);
        state.asked.retain(|(of, _)| *of != session);
        state.ended.retain(|one| one.session != session);
    }

    fn drop_ask(&self, id: u64) -> Option<Waiting> {
        let mut state = locked(&self.state);
        let at = state.held.iter().position(|one| one.id == id)?;
        Some(state.held.remove(at))
    }

    /// Ask `id` now shows `fresh`, and has not been asked once more of it.
    fn replace(&self, id: u64, fresh: Prepared) {
        let mut state = locked(&self.state);
        if let Some(one) = state.held.iter_mut().find(|one| one.id == id) {
            one.requested = pinned(&one.requested, &fresh);
            one.prepared = fresh;
            one.nonce = None;
        }
    }
}

/// What a performed act made: a fork, or the commit a CI-file push published.
#[derive(Default)]
struct Made {
    forked: Option<super::Forked>,
    published: Option<HeadSha>,
}

/// **Why an ask the read before its press no longer offers is withdrawn**, as the chat is told
/// it (#7691). The read fetches a moved base before it judges the push (#8243), so a push whose
/// base moved since the ask is refused as behind it, and the chat is told to merge it in.
fn withdrawn(why: &Refused) -> Answer {
    match why {
        Refused::Behind(base) => Answer::Behind { base: base.clone() },
        other => Answer::Withdrawn {
            why: super::said::refused(other),
        },
    }
}

/// **What the window says of a press that leaves the ask waiting**, because `why`: never that it
/// is withdrawn (#7691), and what the person does next.
fn waits_said(why: &Refused) -> String {
    match why {
        Refused::CannotCheck(why) => format!(
            "purlis could not check this push for CI files, because {why}. Nothing was pushed, \
             and the ask waits: press it again in a minute"
        ),
        other => format!("{other}. Nothing was done, and the ask waits: press it again"),
    }
}

/// **Performs `act`**, as the person, and nothing else.
fn perform(world: &World<'_>, act: &Act) -> Result<Made, NotDone> {
    let forge = world.forge;
    let said = NotDone::Forge;
    match act {
        Act::Tag { repo, name, target } => {
            forge.create_tag(repo, name, target).map_err(said)?;
            Ok(Made::default())
        }
        Act::Release {
            repo,
            tag,
            target,
            creates_tag,
            title,
            notes,
            draft,
            prerelease,
        } => {
            // The tag first, at the commit shown, and the release against the tag: a branch that
            // moves meanwhile changes nothing, and the release names no `target_commitish`.
            if *creates_tag {
                forge.create_tag(repo, tag, target).map_err(said)?;
            }
            forge
                .create_release(repo, tag, title, notes, *draft, *prerelease)
                .map_err(|why| {
                    if *creates_tag {
                        NotDone::TagMadeReleaseFailed {
                            tag: tag.as_str().to_owned(),
                            at: target.as_str().to_owned(),
                            why,
                        }
                    } else {
                        NotDone::Forge(why)
                    }
                })?;
            Ok(Made::default())
        }
        Act::CiPush {
            repo,
            branch,
            tip,
            against,
            base,
            ..
        } => {
            // GitHub's `workflow` scope is the second credential's, read for this push alone.
            // GitLab has no such scope: the person's everyday sign-in pushes a pipeline file.
            let secret = match forge.kind() {
                crate::forge::Kind::GitHub => Some(
                    world
                        .workflow
                        .secret(&forge.host())
                        .map_err(|why| NotDone::WorkflowCredential(why.0))?,
                ),
                crate::forge::Kind::GitLab => None,
            };
            let new_branch = !matches!(against, super::Against::BranchTip);
            let mut pushed = forge.push_tip(repo, branch, tip, base, new_branch, secret.as_ref());
            // A 401 to a second token that can still be renewed renews it, and the push is sent
            // once more with the new one (#8576): a 401 is the forge sending nothing, so nothing
            // is pushed twice. A second 401 ends it.
            if let (Err(super::PushError::SecondSignInRefused(_)), Some(refused)) =
                (&pushed, &secret)
                && let Some(again) = world.workflow.refused(&forge.host(), refused, true)
            {
                pushed = forge.push_tip(repo, branch, tip, base, new_branch, Some(&again));
                if matches!(pushed, Err(super::PushError::SecondSignInRefused(_))) {
                    world.workflow.refused(&forge.host(), &again, false);
                }
            }
            let published = pushed.map_err(|why| match why {
                super::PushError::SecondSignInRefused(said) => NotDone::SecondSignInRefused {
                    host: forge.host(),
                    said,
                },
                super::PushError::Failed(said) => NotDone::PushFailed(said),
                super::PushError::NotSent(said) => NotDone::NotSent(said),
                super::PushError::Again(said) => NotDone::Forge(said),
                super::PushError::Unknown(said) => NotDone::PushUnknown(said),
            })?;
            Ok(Made {
                forked: None,
                published: Some(published),
            })
        }
        Act::Fork {
            source,
            source_id,
            into,
        } => {
            let made = forge.make_fork(source, source_id).map_err(NotDone::Forge)?;
            // The person's own account is the only place a fork goes: anything else is not
            // recorded, and said.
            let owner = made.path.split('/').next().unwrap_or_default();
            if !owner.eq_ignore_ascii_case(into) {
                return Err(NotDone::ForkElsewhere {
                    made: made.path,
                    account: into.clone(),
                });
            }
            Ok(Made {
                forked: Some(made),
                published: None,
            })
        }
    }
}
