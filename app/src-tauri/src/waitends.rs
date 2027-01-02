// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What becomes of a task waiting on its request as the chats above it end** (#10649), and who
//! is told as it is closed.
//!
//! A waiting task waits on while its asking chat, or an open chat that may wake it
//! (`Lineage::above`), is there to send it a fix, and ends when none is: the nearest open chat on
//! the plain asking-chat chain is told, and the person gets one Update for every task that ended
//! with one chat. A close by the person or by the asking chat ends it too, and says who can still
//! merge its request.
//!
//! **Which chats are above a task is read here, and never under the lock a close is made under**
//! (#8558): a close hands over what it ended ([`chats_ended`]) once that lock is let go, and it is
//! looked at on a thread of its own. The close of a waiting task does end that task's own dispatch
//! record under the lock, as every close does; that its end was said is written once the lock is let
//! go ([`crate::waitback::write_told`]). **While a launch is still putting chats back nothing is
//! decided**: what ended meanwhile is kept for the look its settling makes ([`put_back_settled`]).
//! A record that does not read ends nothing.

use std::collections::{BTreeMap, HashSet};

use purlis_core::dispatched::Landed;
use purlis_core::dispatchrecord::{
    self, ABOVE_MAX_HOPS, Asked, ChatRef, Dispatches, Lineage, Link, WaitsFor, lineage_of,
};
use purlis_core::reopen::Mode;
use purlis_core::requestended::{self, How};
use purlis_core::waitingwords::{self, Became, StillMerges, WaitWord};

use crate::planes::Held;

/// A chat that ended, and no session of it is open.
#[derive(Debug, Clone)]
pub(crate) struct Ended {
    pub(crate) id: String,
    pub(crate) name: String,
}

/// **The chats in `ended` are no longer open**: the tasks waiting below them are looked at, once
/// the launch's put-back has settled. Called with no lock held.
pub(crate) fn chats_ended(held: &Held, ended: Vec<Ended>) {
    if ended.is_empty() || held.chats().ending() {
        return;
    }
    held.tasks().chats_ended(ended);
    // Asked after they are kept: a launch that settles in between finds them.
    stop_over(held);
}

/// **A stop or a cancel of a waiting task is over**: what was kept for the look after it
/// ([`left_for_later`]) is looked at.
pub(crate) fn stop_over(held: &Held) {
    if !held.chats().ending() && held.chats().still_coming() == 0 {
        crate::dispatched::look_at_waits(held, false);
    }
}

/// Whether chat `chat` is being stopped or cancelled, which ends it or leaves it waiting by itself.
fn in_a_stop(held: &Held, chat: u32) -> bool {
    held.stopping().is_stopping(chat) || held.stopping().is_cancelling(chat)
}

/// **What a look leaves for the one made once a stop is over**: the tasks of `waiting` that are in a
/// stop, and every one below a chat whose end would end one of those, so all that ends with one
/// chat ends together, in its one Update. `counts` says which chats' ends this look is about.
fn left_for_later<'a>(
    held: &Held,
    waiting: &'a [Waiting],
    counts: impl Fn(&str) -> bool,
) -> HashSet<&'a str> {
    let mut later: HashSet<&str> = waiting
        .iter()
        .filter(|one| in_a_stop(held, one.chat))
        .map(|one| one.id.as_str())
        .collect();
    loop {
        let before = later.len();
        let above: HashSet<&str> = waiting
            .iter()
            .filter(|one| later.contains(one.id.as_str()))
            .flat_map(|one| one.chain.iter().map(|up| up.id.as_str()))
            .filter(|up| counts(up))
            .collect();
        later.extend(
            waiting
                .iter()
                .filter(|one| one.chain.iter().any(|up| above.contains(up.id.as_str())))
                .map(|one| one.id.as_str()),
        );
        if later.len() == before {
            return later;
        }
    }
}

/// **The launch's put-back has settled** (#10649): where `settles`, every waiting task is looked
/// at; where the launch knows nothing of what is gone, those below a chat that ended meanwhile.
pub(crate) fn put_back_settled(held: &Held, settles: bool) {
    crate::dispatched::look_at_waits(held, settles);
}

/// One open task that waits on its request, and what the records say is above it.
struct Waiting {
    id: String,
    chat: u32,
    asker: u32,
    name: String,
    request: u64,
    repo: Option<String>,
    lineage: Lineage,
    chain: Vec<Asked>,
}

/// The requests that tasks waited on, each with its repo where that is known.
pub(crate) type Requests = Vec<(Option<String>, u64)>;

/// The number, the asking chat's and the request of each open task that waits on its request.
fn waiting_now(held: &Held) -> Vec<(u32, u32, u64)> {
    held.chats().deciding_over(|open, _| {
        open.iter()
            .filter_map(|(chat, record)| {
                let from = record.from.as_ref()?;
                let request = from.report.request()?;
                (from.mode == Mode::Task).then_some((*chat, from.chat, request))
            })
            .collect()
    })
}

/// The repo of the request chat `me`'s dispatch opened, where its record says one.
fn repo_of(held: &Held, me: &ChatRef) -> Option<String> {
    let place = dispatchrecord::latest_for(held.root(), me)?.place;
    place.worktree.map(|tree| tree.repo)
}

fn read(held: &Held, (chat, asker, request): (u32, u32, u64)) -> Option<Waiting> {
    let me = crate::dispatches::chat_ref(held, chat)?;
    let id = me.id.clone()?;
    let lineage = lineage_of(held.root(), &id, ABOVE_MAX_HOPS);
    Some(Waiting {
        chain: lineage.asked_by(),
        repo: repo_of(held, &me),
        name: me.name,
        lineage,
        id,
        chat,
        asker,
        request,
    })
}

/// **Every waiting task below a chat that ended is looked at**, and at a launch every waiting one:
/// told on, or ended. Never under a lock. The records are read first, and all of it is decided under
/// one hold of the lock a stop is pressed under. **Then each that ends is closed under a hold of its
/// own** (#10653), so a report, a stop or a tell waits for one close and never for all of them: it is
/// asked again there, and one a stop has taken meanwhile is left for the look after that stop.
pub(crate) fn look(held: &Held, launch: bool) {
    if held.chats().ending() {
        return;
    }
    let ended = held.tasks().take_ended();
    if ended.is_empty() && !launch {
        return;
    }
    let mut waiting: Vec<Waiting> = waiting_now(held)
        .into_iter()
        .filter_map(|one| read(held, one))
        .collect();
    #[cfg(test)]
    crate::planes::tests_pause::before_a_look_decides(held.root());
    let deciding = held.chats().deciding();
    if held.chats().ending() {
        return;
    }
    waiting.retain_mut(|one| still_waits(held, one));
    for one in &waiting {
        if held.chats().recorded_chat(one.asker).is_none()
            && waits_for(held, one, &HashSet::new()) == WaitsFor::NotKnown
            && held.tasks().first_not_known(&one.id)
        {
            tracing::info!(
                "purlis: waiting task {} waits on though its asking chat is not open: its \
                 dispatch records do not say which chats are above it",
                one.chat
            );
        }
    }
    let later = left_for_later(held, &waiting, |up| {
        launch || ended.iter().any(|chat| chat.id == up)
    });
    let is_later = |one: &Waiting| later.contains(one.id.as_str());
    let (mut kept, ended): (Vec<Ended>, Vec<Ended>) = ended.into_iter().partition(|chat| {
        waiting
            .iter()
            .any(|one| is_later(one) && one.chain.iter().any(|up| up.id == chat.id))
    });
    // A launch names no chat that ended, so the look after is given the one it found gone.
    if launch {
        let found: Vec<Ended> = waiting
            .iter()
            .filter(|one| is_later(one) && ends(held, one, &HashSet::new()))
            .filter_map(|one| cause(one, &kept))
            .collect();
        kept.extend(found);
    }
    held.tasks().chats_ended(kept);
    let mut gone: HashSet<&str> = HashSet::new();
    let looked_at = |one: &Waiting, gone: &HashSet<&str>| {
        launch
            || one.chain.iter().any(|above| {
                gone.contains(above.id.as_str()) || ended.iter().any(|chat| chat.id == above.id)
            })
    };
    // One that ends is no longer there for a waiting task below it, so they end together.
    loop {
        let before = gone.len();
        for one in &waiting {
            if !is_later(one)
                && !gone.contains(one.id.as_str())
                && looked_at(one, &gone)
                && ends(held, one, &gone)
            {
                gone.insert(&one.id);
            }
        }
        if gone.len() == before {
            break;
        }
    }
    let (mut ending, on): (Vec<&Waiting>, Vec<&Waiting>) = waiting
        .iter()
        .partition(|one| gone.contains(one.id.as_str()));
    // The deepest first, as a stop ends them.
    ending.sort_by_key(|one| std::cmp::Reverse(one.chain.len()));
    drop(deciding);
    let closed: Vec<Closed> = ending
        .iter()
        .filter_map(|one| close_one(held, one, &gone, &ended))
        .collect();
    held.stops_carry_on();
    for one in on {
        if let WaitsFor::ChatAbove(may_wake) = waits_for(held, one, &gone) {
            // Told of a chat between the two alone: of one above it, nothing changed for it.
            let between = one.chain.iter().take_while(|above| **above != may_wake);
            if let Some(chat) = last_ended(between, &ended) {
                let became = Became::WaitsOn {
                    ended: chat.name.clone(),
                };
                tell(held, &may_wake.id, word(one, became));
            }
        }
    }
    let mut causes: BTreeMap<String, String> = BTreeMap::new();
    for one in closed {
        held.told_of_a_close(Some(one.asker));
        held.tell_stop(one.chat, crate::stopping::StopPhase::Stopped);
        if let Some(told) = one.told {
            crate::dispatched::told_or_settled(held, told);
        }
        causes.extend(one.cause.map(|cause| (cause.id, cause.name)));
    }
    for (id, name) in causes {
        // Every one that ended with this chat, those an earlier look ended too: one Update.
        let waited = held.tasks().all_ended_with(&id);
        held.tell_question_update(purlis_core::inboxupdates::Update {
            key: format!("waiting-ended:{id}"),
            kind: purlis_core::inboxupdates::Kind::TaskDone,
            at: crate::sandboxing::now_secs(),
            session: None,
            says: waitingwords::ended_with(&name, &waited),
            chain: vec![name],
            read: false,
            dismissed: false,
            baselined: false,
        });
    }
}

/// One task a look ended.
struct Closed {
    chat: u32,
    asker: u32,
    /// The chat whose end ended it.
    cause: Option<Ended>,
    /// The open chat a note was left for.
    told: Option<u32>,
}

/// **Ends `one` under a hold of its own**, as its report would have ended it, with no wake, and
/// leaves its note for the nearest open chat above it under that hold too: that chat is open as it
/// is chosen. `None` for one that waits no more or that a chat may wake again, and for one a stop has
/// or that purlis quits with, which the look after that ends.
fn close_one(held: &Held, one: &Waiting, gone: &HashSet<&str>, ended: &[Ended]) -> Option<Closed> {
    #[cfg(test)]
    crate::planes::tests_pause::before_a_look_closes(held.root());
    let deciding = held.chats().deciding();
    let cause = cause(one, ended);
    // A wake since it was decided gave it another number.
    let chat = held.chats().session_of_id(&one.id)?;
    crate::dispatched::waiting_on_its_request(held, chat)?;
    if held.chats().ending() || in_a_stop(held, chat) {
        held.tasks().chats_ended(cause.into_iter().collect());
        return None;
    }
    let WaitsFor::Nobody { tell } = waits_for(held, one, gone) else {
        return None;
    };
    if let Err(why) = held.close_chat_held(chat, &deciding) {
        tracing::warn!(
            "purlis: waiting task {chat}, with no chat left above it, did not end cleanly ({why})"
        );
    }
    if let Some(cause) = &cause {
        held.tasks()
            .ended_with(&cause.id, (one.repo.clone(), one.request));
    }
    let told = tell
        .and_then(|open| held.chats().session_of_id(&open.id))
        .zip(cause.as_ref())
        .map(|(told, cause)| {
            let became = Became::EndedWith {
                ended: cause.name.clone(),
            };
            leave_word(
                held,
                told,
                WaitWord {
                    chat,
                    ..word(one, became)
                },
            );
            told
        });
    Some(Closed {
        chat,
        asker: one.asker,
        cause,
        told,
    })
}

/// **How many waiting tasks would end were the chats of each of `closings` to end** (#10654), as
/// [`look`] would end them: those below one of them, or below a waiting task that ends so, with no
/// chat left that may wake them. What a close says before it is answered. The waiting tasks are read
/// once.
pub(crate) fn ending_with_each<const N: usize>(held: &Held, closings: [&[u32]; N]) -> [u32; N] {
    let waiting: Vec<Waiting> = waiting_now(held)
        .into_iter()
        .filter_map(|one| read(held, one))
        .collect();
    closings.map(|closing| ending_among(held, &waiting, closing))
}

fn ending_among(held: &Held, waiting: &[Waiting], closing: &[u32]) -> u32 {
    if waiting.is_empty() {
        return 0;
    }
    let ids: Vec<String> = closing
        .iter()
        .filter_map(|chat| held.chats().id_of(*chat))
        .collect();
    let mut gone: HashSet<&str> = ids.iter().map(String::as_str).collect();
    let closed = gone.len();
    loop {
        let before = gone.len();
        for one in waiting {
            if one.chain.iter().any(|up| gone.contains(up.id.as_str())) && ends(held, one, &gone) {
                gone.insert(&one.id);
            }
        }
        if gone.len() == before {
            return u32::try_from(before - closed).unwrap_or(u32::MAX);
        }
    }
}

/// Whether `one` still waits on its request, by its id: a wake since it was read gave it another
/// number, which it is known by from here.
fn still_waits(held: &Held, one: &mut Waiting) -> bool {
    let Some(chat) = held.chats().session_of_id(&one.id) else {
        return false;
    };
    one.chat = chat;
    crate::dispatched::waiting_on_its_request(held, chat).is_some()
}

/// Whether `one` ends, with the tasks in `gone` counted as ended: no chat is left that may wake it.
fn ends(held: &Held, one: &Waiting, gone: &HashSet<&str>) -> bool {
    matches!(waits_for(held, one, gone), WaitsFor::Nobody { .. })
}

/// Whom `one` waits for, with the tasks in `gone` counted as ended. A chat a launch could not
/// start may yet start, so it counts as open until it is let go.
fn waits_for(held: &Held, one: &Waiting, gone: &HashSet<&str>) -> WaitsFor {
    let not_back = held.chats().not_back();
    one.lineage.waits_for(|id| {
        !gone.contains(id)
            && (held.chats().id_is_open(id) || not_back.iter().any(|(back, _)| back == id))
    })
}

/// The one furthest up `chain` of the chats that `ended`.
fn last_ended<'a>(chain: impl Iterator<Item = &'a Asked>, ended: &[Ended]) -> Option<Ended> {
    chain
        .filter_map(|above| ended.iter().find(|chat| chat.id == above.id))
        .last()
        .cloned()
}

/// The chat whose end ended `one`: the last that ended now, or, found at a launch, the furthest up
/// that could have woken it.
fn cause(one: &Waiting, ended: &[Ended]) -> Option<Ended> {
    last_ended(one.chain.iter(), ended).or_else(|| {
        let could_wake = one.chain.iter().rev().find(|up| one.lineage.above(&up.id));
        could_wake.or(one.chain.first()).map(|up| Ended {
            id: up.id.clone(),
            name: up.name.clone(),
        })
    })
}

fn word(one: &Waiting, became: Became) -> WaitWord {
    WaitWord {
        chat: one.chat,
        id: Some(one.id.clone()),
        task: one.name.clone(),
        request: one.request,
        repo: one.repo.clone(),
        became,
    }
}

/// Leaves `word` for the next turn of the open chat whose id is `to`, and types it its line where
/// it takes one.
fn tell(held: &Held, to: &str, word: WaitWord) {
    let Some(to) = held.chats().session_of_id(to) else {
        return;
    };
    leave_word(held, to, word);
    crate::dispatched::told_or_settled(held, to);
}

/// Leaves `word` for the next turn of open chat `to`, kept until it has read it.
pub(crate) fn leave_word(held: &Held, to: u32, word: WaitWord) {
    {
        let mut ledger = held.tasks().ledger();
        ledger.landed(to, Landed::Wait(word.chat));
        ledger.talk.wait_word(to, word);
    }
    crate::dispatched::words_kept(held, to);
}

// ---- a close by the person or by the asking chat ------------------------------------------------

/// A waiting task as it is about to be closed: read from the app alone, while it still knows it.
/// **What closes it says so once the lock is let go**, and then [`Closing::told`]: until that, no
/// launch takes its end for one that was said.
#[derive(Debug, Clone)]
#[must_use = "its end is written down as said only once `told` is called"]
pub(crate) struct Closing {
    chat: u32,
    me: ChatRef,
    request: u64,
    /// The limit of the person's purlis stopped it at, where they did not close it themselves.
    limit: Option<purlis_core::dispatchlimits::Reached>,
    /// How its request ended while a stop or a cancel had it, and in which repo (#10659).
    request_ended: Option<(String, How)>,
}

impl Closing {
    /// Chat `task`, where it is a task that waits on its request. **Read under the lock it is
    /// closed under**: its request's end is taken under that lock too (`crate::requestends`), so
    /// the chat that asked is told the one or the other.
    pub(crate) fn of(held: &Held, task: u32) -> Option<Self> {
        let (_, request) = crate::dispatched::waiting_on_its_request(held, task)?;
        let me = crate::dispatches::chat_ref(held, task)?;
        if let Some(id) = me.id.as_deref() {
            crate::waitback::said_after(held, id);
        }
        let request_ended = me
            .id
            .as_deref()
            .and_then(|id| held.tasks().ended_in_a_stop(id));
        Some(Self {
            chat: task,
            me,
            request,
            limit: None,
            request_ended,
        })
    }

    /// This one, where its stop at a limit of the person's closes it, `limit`: a close of their own
    /// is theirs, whatever stop it was in.
    pub(crate) fn stopped_at(self, limit: Option<purlis_core::dispatchlimits::Reached>) -> Self {
        Self { limit, ..self }
    }

    /// `chat`, which a launch could not start, where it is a task that waits on its request.
    pub(crate) fn unopened(chat: &purlis_core::reopen::Chat) -> Option<Self> {
        let request = chat.from.as_ref()?.report.request()?;
        let number = chat.number.unwrap_or_default();
        Some(Self {
            chat: number,
            me: ChatRef {
                chat: number,
                id: Some(chat.identity.id.clone()?),
                name: purlis_core::reopen::shown_name(chat, None),
                ..ChatRef::default()
            },
            request,
            limit: None,
            request_ended: None,
        })
    }

    /// Whether purlis closes it at a limit of the person's.
    pub(crate) fn at_a_limit(&self) -> bool {
        self.limit.is_some()
    }

    /// Its end has been said, or there is nobody to say it to. Never under a lock.
    pub(crate) fn told(&self, held: &Held) {
        if let Some(id) = self.me.id.as_deref() {
            crate::waitback::told(held, id);
        }
    }

    /// The task, as its dispatch record names it.
    pub(crate) fn me(&self) -> &ChatRef {
        &self.me
    }

    /// What the asking chat, whose id is `asker`, is answered as it closes the task: that the
    /// request is still open, and who can still merge it, or how it ended.
    pub(crate) fn left(&self, held: &Held, asker: Option<&str>) -> String {
        if let Some((path, how)) = &self.request_ended {
            return requestended::in_place_of_a_report(self.request, path, *how);
        }
        let repo = repo_of(held, &self.me);
        waitingwords::still_open(self.request, repo.as_deref(), &self.merges(held, asker))
    }

    /// Who can still merge its request, as the chat whose id is `told` is told it.
    fn merges(&self, held: &Held, told: Option<&str>) -> StillMerges {
        match self.me.id.as_deref().and_then(|id| can_merge(held, id)) {
            None => StillMerges::OnlyThePerson,
            Some(chat) if told == Some(chat.id.as_str()) => StillMerges::ThisChat,
            Some(chat) => StillMerges::Chat(chat.name),
        }
    }
}

/// **The person closed waiting task `closed`, or purlis did at a limit of theirs**: the nearest open
/// chat on its plain chain is told, with who can still merge its request, and not one that ends in
/// the same stop. Its dispatch records are read here, never on the thread that closed it.
pub(crate) fn closed_by_the_person(held: &Held, closed: &Closing) {
    let Some(id) = closed.me.id.as_deref() else {
        return;
    };
    let chain = lineage_of(held.root(), id, ABOVE_MAX_HOPS).asked_by();
    let stays = |one: &&Asked| {
        let open = held.chats().session_of_id(&one.id);
        open.is_some_and(|chat| !in_a_stop(held, chat))
    };
    // With nobody above it, the person closed it, or set the limit, and sees it.
    if let Some(told) = chain.iter().find(stays) {
        if let Some((repo, how)) = closed.request_ended.clone() {
            let word = requestended::Word {
                chat: closed.chat,
                id: Some(id.to_owned()),
                task: closed.me.name.clone(),
                request: closed.request,
                repo,
                how,
            };
            if let Some(to) = held.chats().session_of_id(&told.id) {
                crate::dispatched::request_ended_said(held, to, word);
                crate::dispatched::told_or_settled(held, to);
            }
            closed.told(held);
            return;
        }
        let merges = closed.merges(held, Some(&told.id));
        let word = WaitWord {
            chat: closed.chat,
            id: Some(id.to_owned()),
            task: closed.me.name.clone(),
            request: closed.request,
            repo: repo_of(held, &closed.me),
            became: match closed.limit {
                Some(limit) => Became::StoppedAtALimit {
                    limit: limit.named().to_owned(),
                    merges,
                },
                None => Became::ClosedByThePerson { merges },
            },
        };
        tell(held, &told.id, word);
    }
    closed.told(held);
}

/// **The open chat that can still merge the request of the task whose id is `task`** once that task
/// has ended, by the name it is shown under: the nearest above it that the merge rule itself lets
/// merge the branch purlis cut for it, or that it was given ([`Dispatches::link_to`]), which is its asking chat alone
/// unless `[merge_lineage]` is in force. `None` is only the person.
pub(crate) fn can_merge(held: &Held, task: &str) -> Option<Asked> {
    let root = held.root();
    let me = ChatRef {
        id: Some(task.to_owned()),
        ..ChatRef::default()
    };
    let cut = dispatchrecord::latest_for(root, &me)?
        .place
        .worktree?
        .branch?;
    let dispatches = Dispatches::of(root);
    // A branch it was given was cut for another task, and the merge rule takes the give for it.
    let given = held.merge_holds().records_in().and_then(|config_root| {
        let project = purlis_core::scaffold::planefile::id_to_hold_by(root).ok()?;
        purlis_core::forge::createdbranches::given_to(&config_root, &project, task, &cut)
    });
    let link = |above: &str| match &given {
        Some(owner) => dispatches.link_to(above, owner, &cut),
        None => dispatches.link_on(above, task, &cut),
    };
    let above = dispatches.lineage(task, ABOVE_MAX_HOPS).asked_by();
    // One reading of the policy for every chat asked about.
    let can = purlis_core::enforcement::resolved_once(|| {
        above
            .into_iter()
            .find(|one| held.chats().id_is_open(&one.id) && matches!(link(&one.id), Link::Task(_)))
    })?;
    Some(Asked {
        name: held.chats().shown_name_of(&can.id).unwrap_or(can.name),
        id: can.id,
    })
}
