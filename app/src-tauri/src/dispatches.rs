// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of the dispatch record (#1452): writing one for each dispatch it starts, and
//! handing the window the list its Dispatches tab draws.
//!
//! `purlis_core::dispatchrecord` is the store and argues where it lives. This module is the
//! **only caller of its writers**, and every fact it writes comes from the app's own record of
//! the two chats: [`opened`] where the app starts a persona chat, [`needed_you`] where that
//! chat comes to wait on the person's answer to a prompt, [`reported`] where the app accepts its report,
//! [`message`] where the app takes a message between the two chats, [`ended`] where the app
//! closes it, and [`session_recorded`] where the app writes a chat's session record. Nothing on the hook channel names a record, so no line a chat sends makes
//! one, points one at another asker or sets its counts. **A report's own line does carry how
//! the task ended**, which is the persona chat's to say, and that outcome is written to the
//! record of the dispatch that chat was started by, and to no other.
//!
//! **The cost is the one figure that is not the app's own.** It is what the persona chat's
//! harness reported through its status line (`purlis_core::usage::spent`), read as the dispatch
//! ends from the chat's own file in the app's folder, by the chat's id: a folder no sandboxed
//! chat can write (#1457, D-1452-12), filled by the status line its harness runs outside the
//! sandbox. So the window says *Cost (reported)*: as the harness said it, absent for a
//! harness that reports none.
//!
//! What the window draws is only what passes `dispatchrecord::sound`: a record in the store
//! holding text purlis refuses to draw is counted and not shown.
//!
//! # A dispatch's worktree (#1453)
//!
//! A dispatch that gave its persona chat a worktree lists it on its row, with how it stands:
//! kept, merged, discarded or gone. **Nothing merges it, ever.** It goes one of two ways, and
//! both are here:
//!
//! - **Discard** ([`dispatch_worktree_discard`]) is a window command, so only the person runs
//!   it: no line on the hook channel reaches it. It asks first
//!   ([`dispatch_worktree_loss`] reads exactly what would go), is refused while any chat
//!   stands in the worktree, and removes the folder only where the paths it holds are still
//!   the ones the person was shown. **It loses no commit**: the branch stays unless git finds it merged
//!   (ADR 0072 §4).
//! - **purlis takes a merged one away itself** ([`tidy_closed`], and
//!   `purlis_core::dispatchplace::tidy_at_open`), looking when its chat is closed and when the
//!   project is opened and at no other time. Only by git's safe removal: a folder holding
//!   anything uncommitted stays exactly as it is.
//!
//! The window says all of this of a **branch** and its **folder**, never of a worktree
//! (ADR 0072 §4), so the sentences here that a person reads do too.

use std::collections::HashSet;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use purlis_core::dispatchrecord::{self, ChatRef, Ending, Event, Opening, Outcome, Record, Taken};

use crate::planes::Held;

/// Which of a project's chats were waiting on the person at their last report, so that
/// [`needed_you`] counts each wait once: the move into the queue, not every report made while
/// in it.
#[derive(Default)]
pub struct Waiting(Mutex<HashSet<u32>>);

impl Waiting {
    /// Chat `session` is `waiting` now. Whether that is a wait that has just begun.
    fn began(&self, session: u32, waiting: bool) -> bool {
        let mut held = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if waiting {
            held.insert(session)
        } else {
            held.remove(&session);
            false
        }
    }

    fn forget(&self, session: u32) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(&session);
    }
}

/// Chat `session` as a record names it, from the app's own record of the open chats.
pub(crate) fn chat_ref(held: &Held, session: u32) -> Option<ChatRef> {
    let chat = held.chats().recorded_chat(session)?;
    Some(ChatRef {
        chat: session,
        id: chat.identity.id.clone(),
        name: held
            .chats()
            .shown_name(session)
            .unwrap_or_else(|| chat.name.clone()),
        persona: chat.persona,
    })
}

/// Where `cwd` is, as a record says it: relative to the project (`.` for its root), or the
/// path itself for a folder outside it.
pub(crate) fn folder(root: &Path, cwd: &Path) -> String {
    // One rule, which a launch holds a restored task to (#1513).
    dispatchrecord::folder_of(root, cwd)
}

/// The app started a persona chat: its dispatch has a record from now, under `id` where one
/// was minted before the chat started (a worktree task's folder and branch are named for it,
/// #1453). A record that could not be written is said in the app's log and costs the dispatch
/// nothing: the chat is open.
pub(crate) fn opened(held: &Held, id: Option<String>, opening: Opening) {
    let now = jiff::Timestamp::now();
    let brief = opening.brief.clone();
    let started = opening.worker.chat.chat;
    let on = where_it_runs(held, started);
    let from_a_phone = held
        .chats()
        .recorded_chat(started)
        .is_some_and(|chat| chat.from_a_phone);
    // A task was dispatched, for Usage data (#10710): a handoff moves work, and gives none.
    if opening.mode == dispatchrecord::Mode::Task {
        held.tell_usage_data(purlis_core::usagedata::Milestone::FirstTaskDispatched);
    }
    let id = id.unwrap_or_else(dispatchrecord::mint);
    let written = dispatchrecord::open_on(held.root(), id, opening, Some(&on), from_a_phone, now);
    match written {
        // An open Activity tab hears of the dispatch as it starts (#1495). And the brief the
        // chat was started on is kept, as a digest in this app's memory, for a start of it
        // again with no conversation to be handed only that brief (#1609).
        Ok(record) => {
            held.chats().brief_was_sent(&record, &brief);
            crate::activity::dispatched(held, &record);
        }
        Err(why) => tracing::warn!("purlis: a dispatch's record was not written ({why})"),
    }
}

/// Where chat `session` runs now, whatever its start chose or its workspace says (#9798).
fn where_it_runs(held: &Held, session: u32) -> purlis_core::machine::StartChoice {
    use purlis_core::machine::StartChoice;
    held.chats()
        .pool_of(session)
        .map_or(StartChoice::ThisMachine, StartChoice::Pool)
}

/// Chat `session` was moved: the record of the dispatch it works on says where it runs now.
pub(crate) fn moved(held: &Held, session: u32) {
    let Some(record) =
        chat_ref(held, session).and_then(|me| dispatchrecord::running_for(held.root(), &me))
    else {
        return;
    };
    let on = where_it_runs(held, session);
    if let Err(why) = dispatchrecord::now_runs_on(held.root(), &record.id, &on) {
        tracing::warn!("purlis: a dispatch's record does not say where it moved ({why})");
    }
}

/// **Opens dispatch `id`'s record before its worktree is cut** (#1472): a worktree task let
/// through has a record before git cuts anything, so an app that quits between the cut and
/// the chat's start leaves a worktree a dispatch lists, which the project's next open settles
/// and, where nothing was written in it, takes away. Its chat's record is written over it once
/// the chat starts ([`opened`]), or a record of a start that did not happen where it is
/// refused. A record that could not be written is said in the app's log, as [`opened`] says
/// one, and the cut goes on as it did before.
///
/// Whether it was written.
pub(crate) fn before_the_cut(held: &Held, id: &str, opening: Opening) -> bool {
    dispatchrecord::open_as(held.root(), id.to_owned(), opening, jiff::Timestamp::now())
        .inspect_err(|why| {
            tracing::warn!(
                "purlis: a worktree task's record was not opened before its cut ({why})"
            );
        })
        .is_ok()
}

/// **Takes back dispatch `id`'s record opened before its cut** ([`before_the_cut`]) where the
/// start failed and nothing was written in its place: the worktree went back with it, so it
/// is nothing to list. A record of a start that did not happen, or of a chat that started, is
/// never taken back (`dispatchrecord::withdraw`).
pub(crate) fn withdrawn(held: &Held, id: &str) {
    if let Err(why) = dispatchrecord::withdraw(held.root(), id) {
        tracing::warn!("purlis: a worktree task's early record was not taken back ({why})");
    }
}

/// The worktree the app cut for the dispatch chat `session` worked on, where it cut one: this
/// app's record, which is what the task's report names as its branch.
///
/// **Of its newest dispatch, running or ended**: a report sent after the record ended (a
/// follow-up's, a stopped chat's last one) names the branch as the first did.
pub(crate) fn worktree_of(held: &Held, session: u32) -> Option<dispatchrecord::Worktree> {
    dispatchrecord::latest_for(held.root(), &chat_ref(held, session)?)?
        .place
        .worktree
}

/// The branch a report of chat `session` names: the one the app cut for its dispatch, from
/// the record ([`worktree_of`]). For a report a chat sends and for one the app writes in a
/// chat's place alike.
pub(crate) fn branch_of(held: &Held, session: u32) -> Option<purlis_core::handback::Branch> {
    let tree = worktree_of(held, session)?;
    Some(purlis_core::handback::Branch {
        name: tree.branch?,
        repo: tree.repo,
        home: None,
    })
}

/// **The branch folder the app cut for dispatch chat `session`, and who asked for it** (#10175):
/// from its newest dispatch's record, the workspace and the worktree (repo, piece, branch), and
/// the asking chat's session where it is open now, matched by its lasting id. This app's own
/// record, never anything the chat said: what a pool chat's push from here may push.
pub(crate) fn cut_for(held: &Held, session: u32) -> Option<CutFor> {
    let record = dispatchrecord::latest_for(held.root(), &chat_ref(held, session)?)?;
    let worktree = record.place.worktree?;
    let asker = record.asker.chat.id.as_deref().and_then(|id| {
        held.chats()
            .open_now()
            .into_iter()
            .map(|open| open.session)
            .find(|open| held.chats().id_of(*open).as_deref() == Some(id))
    });
    Some(CutFor {
        workspace: record.place.workspace,
        worktree,
        task: record.task,
        asker,
    })
}

/// What [`cut_for`] reads of a dispatch's record.
pub(crate) struct CutFor {
    pub workspace: Option<String>,
    pub worktree: dispatchrecord::Worktree,
    /// The task's name, as purlis's words give it.
    pub task: Option<String>,
    /// The asking chat's session, where it is open now.
    pub asker: Option<u32>,
}

/// **Where the last commit of task `session` is, as it reports** (#9796), for one on a pool's
/// runner with a branch of its own: `None` for any other. Reads this machine's clone with local
/// git, so never under the lock its report is decided under.
pub(crate) fn home_of(held: &Held, session: u32) -> Option<purlis_core::handback::Home> {
    use purlis_core::runnerhome::At;
    let pool = held.chats().pool_of(session)?;
    let workspace = held.chats().workspace_of(session)??;
    let branch = branch_of(held, session)?;
    let at = match held.chats().fetched_since_its_commit(session) {
        None => At::NotKnown,
        Some(false) => At::NotFetched,
        Some(true) => {
            let repo =
                purlis_core::repofolder::folder(held.root(), &workspace, &branch.repo).ok()?;
            purlis_core::runnerhome::fetched(&repo, &pool, &branch.name)
        }
    };
    Some(purlis_core::handback::Home { pool, at })
}

/// **How each task ended, by its dispatch record, for one reading of the rows** (#1484).
///
/// The store is listed at most once, and only when a row asks: a sidebar with no settled task
/// reads nothing, and one with twenty reads the store once, not twenty times. **Listed by its
/// summary of what ended** (`dispatchrecord::ledger`, #5502): the running records, and of the
/// ended ones only each row's newest, so a long history costs nothing.
pub(crate) struct Outcomes<'a> {
    held: &'a Held,
    listed: Option<dispatchrecord::Ledger>,
}

impl<'a> Outcomes<'a> {
    pub(crate) fn of(held: &'a Held) -> Self {
        Self { held, listed: None }
    }

    /// How task `session` ended, in its record's word, where its newest dispatch ended with a
    /// report: its own, or the one the app wrote in its place. The app's record, which a
    /// restart of the app keeps.
    pub(crate) fn of_task(&mut self, session: u32) -> Option<&'static str> {
        // **A task the person ended says which way** (#1488), by the app's own fact and never
        // its report's word: `stopped_by_person` or `closed_by_person`. Every other end is its
        // record's outcome word, as it was.
        dispatchrecord::outcome_word(&self.newest(session)?)
    }

    /// What the record of task `session`, which waits on its request, says of that wait (#10654).
    pub(crate) fn waiting_of(&mut self, session: u32) -> Option<crate::WaitingNote> {
        let record = self.newest(session)?;
        Some(crate::WaitingNote {
            repo: record.place.worktree.map(|tree| tree.repo),
            // Each report it sends while it waits is kept there (`reported_while_waiting`).
            reported: record.earlier.last().map(|one| one.at.clone()),
            id: record.id,
        })
    }

    /// The newest dispatch of task `session`, from the one reading of the store.
    fn newest(&mut self, session: u32) -> Option<dispatchrecord::Record> {
        let me = chat_ref(self.held, session)?;
        let root = self.held.root();
        let listed = self
            .listed
            .get_or_insert_with(|| dispatchrecord::ledger(root));
        // A task no chat ever was is nobody's by its number (#1497).
        listed.latest_for(root, &me)
    }
}

/// What a chat's list of its tasks says of the branch task `session` was given, where it was
/// given one: the branch, and how it stands (`purlis_core::dispatchplace::Standing::said`).
/// From `listed`, the list's one reading of the store, which every row of it shares.
pub(crate) fn branch_listed(
    held: &Held,
    listed: &dispatchrecord::Ledger,
    session: u32,
) -> Option<(String, String)> {
    let record = listed.latest_for(held.root(), &chat_ref(held, session)?)?;
    let branch = record.place.worktree.as_ref()?.branch.clone()?;
    let stands = purlis_core::dispatchplace::standing(held.root(), &record)?;
    Some((branch, stands.said().to_owned()))
}

/// The board took a report from chat `session`: where it has just come to wait on the person,
/// and it is a persona chat with a running dispatch, that dispatch needed the person once
/// more.
///
/// **Only a wait for the person's input counts** (#1457, D-1457-5): a prompt it asked mid-turn
/// and is stopped on, or an ask of its open in the window. The needs-you queue holds more than
/// that (a turn that ended, a report that reached nobody, a task below that came to nothing),
/// and none of those is the task needing the person to go on.
pub(crate) fn needed_you(held: &Held, session: u32) {
    // Read one at a time: the board's lock is let go before the asks are read.
    let on_its_prompt = held.hooks().board().waits_on_its_prompt(session);
    let waiting = on_its_prompt || held.asks_open_for(session);
    if !held.dispatches().began(session, waiting) {
        return;
    }
    // Only a chat a dispatch opened has a record to count on, and the app's own record of the
    // chat says so without reading the store.
    if held.chats().handed_from(session).is_none() {
        return;
    }
    note(held, session, Event::NeededYou);
}

/// `event` on the running dispatch whose persona chat is `session`, where there is one.
pub(crate) fn note(held: &Held, session: u32, event: Event) {
    let Some(record) = running_for(held, session) else {
        return;
    };
    if let Err(why) = dispatchrecord::note(held.root(), &record.id, event) {
        tracing::warn!("purlis: a dispatch's record was not updated ({why})");
    }
}

/// The app took `said`, a message between persona chat `task` and the chat that asked for it:
/// a follow-up, a progress note, a question or an answer. Its dispatch counts one more, and
/// keeps the message's text for the session's Activity (#1495), in one write. Called only once
/// the message is left for its reader, with the app's own record of which chat is the task: no
/// line names a record.
pub(crate) fn message(held: &Held, task: u32, said: &purlis_core::dispatchtalk::Message) {
    use purlis_core::dispatchtalk::Kind;
    // A record's kinds each name one of its two chats, and an older purlis reads no other: one
    // from a chat above them is a follow-up, said to be that chat's (#10646).
    if said.kind == Kind::FromAbove {
        let text = format!(
            "From '{}', a chat above the one that asked. It said: {}",
            said.from, said.text
        );
        return kept(held, task, Kind::FollowUp, None, &text, None);
    }
    kept(held, task, said.kind, None, &said.text, None);
}

/// **A message between persona chat `task` and its asking chat that purlis could not deliver**
/// (#3902): its sender closed with it still queued, and it could not be delivered then. Kept on
/// the task's dispatch record with why, in purlis's words around the message, where the person
/// reads it in the Dispatches tab.
pub(crate) fn not_delivered(
    held: &Held,
    task: u32,
    kind: purlis_core::dispatchtalk::Kind,
    text: &str,
    why: &str,
) {
    let said = format!(
        "Not delivered: its sender closed with it still queued, and it could not be delivered \
         ({why}). It said: {text}"
    );
    kept(held, task, kind, None, &said, None);
}

/// [`message`], for the asking chat's answer to question `number` of `task` (#1496): the
/// window is told which question the line answers, so an open Activity tab closes that one
/// and no other.
pub(crate) fn answered(
    held: &Held,
    task: u32,
    said: &purlis_core::dispatchtalk::Message,
    number: u32,
) {
    kept(held, task, said.kind, None, &said.text, Some(number));
}

/// One message on `task`'s running dispatch: counted, its text kept, and the window told.
/// `by` is who said it where that is not the chat its kind names, and `answers` the number of
/// the question it answered, where it is an answer.
fn kept(
    held: &Held,
    task: u32,
    kind: purlis_core::dispatchtalk::Kind,
    by: Option<dispatchrecord::By>,
    text: &str,
    answers: Option<u32>,
) {
    let Some(record) = running_for(held, task) else {
        return;
    };
    kept_on(held, &record.id, kind, by, text, answers);
}

/// [`kept`], on the dispatch record `id`: whether the record took it (it runs, and was written).
fn kept_on(
    held: &Held,
    id: &str,
    kind: purlis_core::dispatchtalk::Kind,
    by: Option<dispatchrecord::By>,
    text: &str,
    answers: Option<u32>,
) -> bool {
    let now = jiff::Timestamp::now();
    match dispatchrecord::said_by(held.root(), id, kind, by, text, now) {
        Ok(Taken::Kept(kept)) => crate::activity::said(held, &kept, answers),
        // Counted, and past what a record keeps the text of: the tab is told how many, and
        // none of the message's words.
        Ok(Taken::Counted(counted)) => crate::activity::unkept(held, &counted, answers),
        Ok(Taken::Nothing) => return false,
        Err(why) => {
            tracing::warn!("purlis: a dispatch's record was not updated ({why})");
            return false;
        }
    }
    true
}

/// **A message a chat left queued when it did not come back after a restart** (#3958): kept on
/// the running dispatch `record` it was between, in purlis's words around its line
/// ([`purlis_core::dispatchqueue::undelivered::Message::line`]: masked, or without its words
/// where they held a secret), where the person reads it in the Dispatches tab. **Once**: the
/// line names the message's id, and a record that holds it already takes it no second time.
/// Whether the record holds it now.
pub(crate) fn undelivered_on(
    held: &Held,
    record: &Record,
    message: &purlis_core::dispatchqueue::undelivered::Message,
) -> bool {
    let named = format!("(queued as {})", message.id);
    if record.talk.iter().any(|said| said.text.contains(&named)) {
        return true;
    }
    let said = format!(
        "Not delivered {named}: its sender queued it while purlis did not answer, and did not \
         come back after purlis restarted, so it was never delivered. It was {}.",
        message.line()
    );
    kept_on(held, &record.id, message.what.kind(), None, &said, None)
}

/// The person answered the question persona chat `task` put to its asking chat (#1496), with
/// `text`: its dispatch counts one more message and keeps the answer **with who said it**, so
/// the session's Activity says it was the person's and not the asking chat's. Called only from
/// the window's own command, once the answer is taken.
pub(crate) fn person_answered(held: &Held, task: u32, text: &str, number: u32) {
    kept(
        held,
        task,
        purlis_core::dispatchtalk::Kind::Answer,
        Some(dispatchrecord::By::Person),
        text,
        Some(number),
    );
}

/// The app accepted chat `session`'s report: its dispatch ends with it. `outcome` and `text`
/// are the report's, and `changed` is what it says changed, where it says; what it cost is
/// read from the app's record of the chat.
///
/// **The window is told the rows changed, once the record is closed** (#1484): every caller has
/// just settled what the chat owed, and its row says how it ended from the record this closes.
/// Told after, so the read the window then makes finds the outcome.
pub(crate) fn reported(
    held: &Held,
    session: u32,
    outcome: Outcome,
    text: &str,
    changed: Option<&str>,
    // Who ended it, where that was not the chat's own report alone (#1485): the person's
    // stop, or purlis saying it went without one.
    by: Option<dispatchrecord::EndedBy>,
    // Which way the person ended it, where they did (#1488).
    way: Option<dispatchrecord::EndedWay>,
) {
    close_with_report(held, session, outcome, text, changed, by, way);
    // A report that reached no chat goes to the chat that resumed the one that asked (#1513).
    crate::restored::to_a_resumed_asker(held, session);
    held.rows_changed();
}

/// **Task chat `session` reported once more** (#1768): its report came out blocked, or the
/// person took it up again after it, and this is the one more report that left. Its record,
/// which ended with the report before, ends with this one and keeps that one too, and an open
/// Activity tab hears of it as of any report. Answers whether the record says the person took
/// the task over ([`crate::finished::taken_over`]).
pub(crate) fn reported_again(
    held: &Held,
    session: u32,
    outcome: Outcome,
    text: &str,
    changed: Option<&str>,
) -> bool {
    let Some(record) =
        chat_ref(held, session).and_then(|me| dispatchrecord::latest_for(held.root(), &me))
    else {
        return false;
    };
    let ending = ending_of(held, session, &record, outcome, text, changed);
    match dispatchrecord::reported_again(held.root(), &record.id, ending, jiff::Timestamp::now()) {
        Ok(true) => crate::activity::ended(held, &record.id),
        Ok(false) => {}
        Err(why) => tracing::warn!("purlis: a dispatch's record was not given its report ({why})"),
    }
    crate::restored::to_a_resumed_asker(held, session);
    held.rows_changed();
    record.kept_open
}

/// **Task chat `session` reported while it waits on its request** (#10641): its record stays
/// open and keeps the report among the earlier ones, and an open Activity tab hears of it as of
/// any report.
pub(crate) fn reported_while_waiting(
    held: &Held,
    session: u32,
    outcome: Outcome,
    text: &str,
    changed: Option<&str>,
) {
    let Some(record) = running_for(held, session) else {
        return;
    };
    let ending = ending_of(held, session, &record, outcome, text, changed);
    let now = jiff::Timestamp::now();
    match dispatchrecord::reported_while_waiting(held.root(), &record.id, ending, now) {
        Ok(true) => crate::activity::ended(held, &record.id),
        Ok(false) => {}
        Err(why) => tracing::warn!("purlis: a dispatch's record was not given its report ({why})"),
    }
    held.rows_changed();
}

/// **The wait of task chat `session` on its request is over** (#10650): its record ends with the
/// last report it kept, or with `otherwise`, purlis's words, where it kept none
/// ([`dispatchrecord::wait_over`]), and the window and an open Activity tab hear of it as of any
/// report.
pub(crate) fn wait_over(held: &Held, session: u32, otherwise: &str) {
    let Some(record) = running_for(held, session) else {
        return;
    };
    end_its_wait(held, session, &record, otherwise, true);
    held.rows_changed();
}

/// Ends `record`, of waiting task chat `session`, as [`wait_over`] says: `request_ended` where that
/// is why, and otherwise with its request open.
fn end_its_wait(held: &Held, session: u32, record: &Record, otherwise: &str, request_ended: bool) {
    let (usage, now) = (spent(held, session), jiff::Timestamp::now());
    match dispatchrecord::wait_over(held.root(), &record.id, otherwise, usage, now) {
        Ok(true) => {
            crate::waitback::wait_ended(held, record, request_ended);
            crate::activity::ended(held, &record.id);
            forget_where_its_asker_is_gone(held, record);
        }
        Ok(false) => {}
        Err(why) => tracing::warn!("purlis: a dispatch's record was not closed ({why})"),
    }
    ended_in(held, session, record);
}

/// **The files task chat `session` changed are written on its record** (#1457), beside its
/// report: `report.changed.files`, each a path inside the folder it worked in. They are what
/// its Changes tab lists at this moment ([`crate::taskchanges::changes_of`]): for a task on a
/// branch of its own, what that branch holds against the one it was cut from; for one in a
/// folder other chats work in, the files its own edit tools wrote that git still finds changed
/// there. purlis's reading of the folder, never the chat's word, so the Activity tab's "also
/// changed by" mark no longer needs to read file names out of a report's prose.
///
/// **Never under the lock a report is taken under**: it runs git, so it is asked once that
/// lock is let go ([`crate::handoff::after_a_report`]), and writes through the store's own
/// lock. Nothing is written where purlis cannot say which files were the task's, or found
/// none: the record then lists no file, as before.
pub(crate) fn files_changed(held: &Held, session: u32) {
    let Some(record) =
        chat_ref(held, session).and_then(|me| dispatchrecord::latest_for(held.root(), &me))
    else {
        return;
    };
    if record.mode != dispatchrecord::Mode::Task || record.report.is_none() {
        return;
    }
    let Ok(changes) = crate::taskchanges::changes_of(held, &record.id) else {
        return;
    };
    let files: Vec<String> = changes
        .places
        .iter()
        .flat_map(|place| place.files.iter().map(|file| file.path.clone()))
        .collect();
    match dispatchrecord::changed_files(held.root(), &record.id, &files) {
        // An open Activity tab draws the report's line again, with its files.
        Ok(true) => crate::activity::ended(held, &record.id),
        Ok(false) => {}
        Err(why) => tracing::warn!("purlis: a dispatch's record was not given its files ({why})"),
    }
}

fn close_with_report(
    held: &Held,
    session: u32,
    outcome: Outcome,
    text: &str,
    changed: Option<&str>,
    by: Option<dispatchrecord::EndedBy>,
    way: Option<dispatchrecord::EndedWay>,
) {
    let Some(record) = running_for(held, session) else {
        return;
    };
    let ending = ending_of(held, session, &record, outcome, text, changed);
    close(held, &record, ending, by, way);
    crate::waitback::wait_ended(held, &record, false);
    ended_in(held, session, &record);
}

/// What dispatch `record`, of chat `session`, ends with: its report, and what the chat said it
/// cost.
fn ending_of(
    held: &Held,
    session: u32,
    record: &Record,
    outcome: Outcome,
    text: &str,
    changed: Option<&str>,
) -> Ending {
    dispatchrecord::ended_reporting(record, outcome, text, changed, spent(held, session))
}

/// Dispatch `record` has ended, with its persona chat `session` in the conversation the app
/// follows it in: kept on the record with where it runs, which is what a Reopen of the finished
/// task resumes (#1485), and where (#9798). Asked while the app still knows the chat.
fn ended_in(held: &Held, session: u32, record: &Record) {
    let Some(conversation) = conversation_of(held, session) else {
        return;
    };
    // Where it runs as it ends, not where it started: a chat can move between the two (#9798).
    let on = where_it_runs(held, session);
    if let Err(why) = dispatchrecord::ended_in(held.root(), &record.id, &conversation, Some(&on)) {
        tracing::warn!("purlis: a dispatch's record was not given its conversation ({why})");
    }
}

/// The conversation chat `session` is in: the one the board follows it in, else the one the
/// app started it on.
pub(crate) fn conversation_of(held: &Held, session: u32) -> Option<String> {
    held.board().conversation(session).or_else(|| {
        held.chats()
            .recorded_chat(session)
            .and_then(|chat| chat.resume)
            .map(|id| id.as_str().to_owned())
    })
}

/// The app is closing chat `session`: a dispatch it was still working on ends here, failed and
/// saying so where it owed a report, with none where it owed none. Asked before the chat is
/// taken off the board, while the app still knows its conversation.
///
/// **A chat started again in its place is the same chat** (its ULID, ADR 0066): where another
/// open chat carries it, the dispatch carries on.
pub(crate) fn ended(held: &Held, session: u32) {
    held.dispatches().forget(session);
    if held.chats().handed_from(session).is_none() {
        return;
    }
    let Some(me) = chat_ref(held, session) else {
        return;
    };
    if carried_on(held, session, &me) {
        return;
    }
    let Some(record) = dispatchrecord::running_for(held.root(), &me) else {
        // It reported, and its figure was kept as its reporting turn still ran: what its
        // harness said since is the whole (#1457).
        if let (Some(ended), Some(usage)) = (
            dispatchrecord::latest_for(held.root(), &me),
            spent(held, session),
        ) && let Err(why) = dispatchrecord::usage_settled(held.root(), &ended.id, usage)
        {
            tracing::warn!("purlis: a dispatch's record did not keep its final cost ({why})");
        }
        return;
    };
    // One that waited on its request had reported: it ends with the last report it sent (#10649).
    if let Some((_, request)) = crate::dispatched::waiting_on_its_request(held, session) {
        let kept = held
            .tasks()
            .ledger()
            .report(session)
            .map(|kept| kept.report.summary.clone());
        let otherwise =
            kept.unwrap_or_else(|| purlis_core::waitingwords::reported_and_waited_on(request));
        answer_never_handed(held, &record);
        end_its_wait(held, session, &record, &otherwise, false);
        return;
    }
    let ending = dispatchrecord::ended_unreported(&record, spent(held, session));
    // purlis's own word for a chat that went owing a report, said as the app's fact.
    let by = record
        .report_owed
        .then_some(dispatchrecord::EndedBy::Unreported);
    close(held, &record, ending, by, None);
    ended_in(held, session, &record);
}

/// Whether another open chat carries chat `session`, which is `me`, on: one started again in
/// its place is the same chat (its ULID, ADR 0066), under another number.
pub(crate) fn carried_on(held: &Held, session: u32, me: &ChatRef) -> bool {
    me.id.is_some()
        && held.chats().open_now().iter().any(|open| {
            open.session != session
                && held
                    .chats()
                    .chat_at(open.session)
                    .is_some_and(|other| other.id == me.id)
        })
}

/// The app wrote chat `session`'s session record at `path`: the dispatches it asked for are
/// listed on it, and the dispatch it worked on names it.
pub(crate) fn session_recorded(held: &Held, session: u32, path: &str) {
    if let Some(chat) = chat_ref(held, session) {
        dispatchrecord::session_recorded(held.root(), &chat, path);
    }
}

/// **The chat whose dispatch's worktree is to be looked at once chat `session` is closed**
/// (#1453): how its records name it, where it was handed its work. Asked before the chat is
/// closed, while the app still knows it; the look itself is [`worktree_to_tidy`], made once the
/// close's lock is let go (#8558).
pub(crate) fn worktree_owner(held: &Held, session: u32) -> Option<ChatRef> {
    held.chats().handed_from(session)?;
    chat_ref(held, session)
}

/// **The dispatch whose worktree is to be looked at now that chat `me` has closed** (#1453):
/// the newest dispatch that chat worked on, where the app cut it a worktree that is still kept.
/// `None` where a chat started again in its place carries on, or another open chat stands in
/// that folder.
pub(crate) fn worktree_to_tidy(held: &Held, me: &ChatRef) -> Option<String> {
    use purlis_core::dispatchplace::{self, Standing, Tree};

    let record = dispatchrecord::latest_for(held.root(), me)?;
    if dispatchplace::standing(held.root(), &record) != Some(Standing::Kept) {
        return None;
    }
    let tree = Tree::of(&record)?;
    let in_use = held.chats().open_now().iter().any(|open| {
        open.cwd
            .as_deref()
            .is_some_and(|cwd| tree.holds(held.root(), cwd))
            || (me.id.is_some()
                && held
                    .chats()
                    .chat_at(open.session)
                    .is_some_and(|other| other.id == me.id))
    });
    (!in_use).then_some(record.id)
}

/// **The chats open now, as a tidy reads them** (decision #7992: never a folder a live chat
/// holds): each a branch folder's claim is judged against ([`crate::gitbroker::live_chats`]),
/// the folder each open chat stands in, and whether a live one has no id its claim could be
/// matched by, which keeps every folder a claim of a chat not open by its id names (#8867).
pub(crate) fn tidy_open_chats(held: &Held) -> purlis_core::dispatchplace::OpenChats {
    let open = held.chats().open_now();
    purlis_core::dispatchplace::OpenChats {
        live: Some(crate::gitbroker::live_chats(held)),
        unnamed: open.iter().any(|chat| {
            crate::handoff::still_working(held, chat.session)
                && held.chats().id_of(chat.session).is_none()
        }),
        stand_at: open.into_iter().filter_map(|chat| chat.cwd).collect(),
        // The window's own chats: it knows them.
        unknown: false,
        unknown_why: None,
    }
}

/// How a tidy asks the forges of a branch: given a workspace, a repo of it and a branch of that,
/// what the forge says of the newest request whose head is that branch
/// (`purlis_core::finished::Forges`). Shared with the thread a tidy runs on.
pub(crate) type ForgeAsk = std::sync::Arc<
    dyn Fn(&str, &str, &str) -> purlis_core::finished::merged::Request + Send + Sync,
>;

/// How a merge's tidy is given a thread of its own: [`a_thread_for_the_tidy`], or a test's own
/// (`Planes::starting_tidies_with`). An `Err` runs nothing.
pub(crate) type StartsTidies =
    std::sync::Arc<dyn Fn(Box<dyn FnOnce() + Send>) -> std::io::Result<()> + Send + Sync>;

/// **A thread of its own for a merge's tidy** (#8021), named so a sample or a crash report
/// says what it was.
pub(crate) fn a_thread_for_the_tidy(tidy: Box<dyn FnOnce() + Send>) -> std::io::Result<()> {
    std::thread::Builder::new()
        .name("merge-tidy".into())
        .spawn(tidy)
        .map(drop)
}

/// How the forges a tidy asks are set up, given the project's folder: [`forges_of`], or a
/// test's own (`Planes::setting_up_forges_with`).
pub(crate) type SetsUpForges = std::sync::Arc<dyn Fn(&Path) -> ForgeAsk + Send + Sync>;

/// **The forges every tidy of the project at `root` asks** (#8006): the forge of each clone of
/// every workspace, as its `origin` names it and the plane declares it, asked as the window
/// asks it. The one setup a close's tidy, an open's and a merge's share.
pub(crate) fn forges_of(root: &Path) -> ForgeAsk {
    let root = root.to_owned();
    let caller = purlis_core::forge::Caller::window();
    std::sync::Arc::new(move |ws, repo, branch| {
        purlis_core::finished::merged::of_every_workspace(&root, &caller)(ws, repo, branch)
    })
}

/// Chat `session` is closed, and dispatch `id` was what it worked on: where its worktree's
/// branch is merged, the worktree is taken away and its record says so
/// (`purlis_core::dispatchplace::tidy_recorded`). Anything else leaves it listed, with
/// Discard, as is one a chat still `open` stands in or holds. Runs git, so the app calls it off
/// the thread that closed the chat.
pub(crate) fn tidy_closed(
    root: &Path,
    id: &str,
    open: &purlis_core::dispatchplace::OpenChats,
) -> purlis_core::dispatchplace::Tidied {
    match dispatchrecord::read(root, id) {
        Some(record) => {
            // A folder inside a merged request's head is finished too (ADR 0110, amended
            // 2026-11-28), so the forge is asked, as the window asks it.
            let ask = forges_of(root);
            purlis_core::dispatchplace::tidy_recorded(
                root,
                &record,
                open,
                &crate::gitbroker::isolation(),
                purlis_core::finished::Forges::asking(&*ask),
            )
        }
        None => purlis_core::dispatchplace::Tidied::Kept,
    }
}

/// The project at `root` was opened, and `at_open` is the chats its reopen record brought
/// back as the open read it: the worktrees of its ended dispatches are looked at, once
/// (`purlis_core::dispatchplace::tidy_at_open`). Runs git only where a record still names a
/// worktree purlis has not taken away, so opening a project that has none costs a read of the
/// store and no more.
pub(crate) fn tidy_opened(root: &Path, at_open: &purlis_core::dispatchplace::AtOpen) {
    let any = dispatchrecord::list(root).iter().any(|record| {
        record
            .place
            .worktree
            .as_ref()
            .is_some_and(|tree| tree.removed.is_none())
    });
    if any {
        let ask = forges_of(root);
        purlis_core::dispatchplace::tidy_at_open(
            root,
            at_open,
            &crate::gitbroker::isolation(),
            purlis_core::finished::Forges::asking(&*ask),
        );
    }
}

pub(crate) fn running_for(held: &Held, session: u32) -> Option<Record> {
    dispatchrecord::running_for(held.root(), &chat_ref(held, session)?)
}

/// **An answer of the person's the task never had** (#1496): where the app still holds one for the
/// task of `record` as its dispatch ends, no turn of the task was handed it. The record says so on
/// that answer, so the timeline does not read as if the task worked from it.
fn answer_never_handed(held: &Held, record: &Record) {
    let task = crate::activity::session_of(&record.worker.chat, &open_chats(held));
    if !task.is_some_and(|task| held.tasks().ledger().talk.unread_answer(task)) {
        return;
    }
    match dispatchrecord::answer_unread(held.root(), &record.id) {
        Ok(true) => crate::activity::answer_unread(held, &record.id),
        Ok(false) => {}
        Err(why) => tracing::warn!("purlis: a dispatch's record was not updated ({why})"),
    }
}

fn close(
    held: &Held,
    record: &Record,
    ending: Ending,
    by: Option<dispatchrecord::EndedBy>,
    way: Option<dispatchrecord::EndedWay>,
) {
    answer_never_handed(held, record);
    match dispatchrecord::close_as(
        held.root(),
        &record.id,
        ending,
        by,
        way,
        jiff::Timestamp::now(),
    ) {
        // An open Activity tab hears of the report it ended with (#1495).
        Ok(true) => {
            crate::activity::ended(held, &record.id);
            forget_where_its_asker_is_gone(held, record);
        }
        Ok(false) => {}
        Err(why) => tracing::warn!("purlis: a dispatch's record was not closed ({why})"),
    }
}

/// **A task that ends after the chat that asked for it has closed** (#1520): its row is
/// cleared and what the two said to each other is forgotten now, as they would have been had
/// it ended before that chat closed (`finished::asker_closed`). Nobody is left to see its row,
/// so nothing would clear it. A chat started again in the asking chat's place is the same chat
/// and still open, so it keeps its row; so does an open chat that resumed the asking chat,
/// which is handed the report (#1556). Not while the app is quitting, when every chat is
/// kept for the next launch.
fn forget_where_its_asker_is_gone(held: &Held, record: &Record) {
    if record.mode != dispatchrecord::Mode::Task
        || held.chats().ending()
        || crate::activity::session_of(&record.asker.chat, &open_chats(held)).is_some()
        || crate::restored::asked_by_an_open_chat(held, record)
    {
        return;
    }
    match dispatchrecord::clear_forgetting(held.root(), &record.id) {
        // An open Activity tab stops showing what was forgotten (#1556).
        Ok(true) => crate::activity::forgotten(held, &record.id),
        Ok(false) => {}
        Err(why) => {
            tracing::warn!("purlis: a task whose asking chat closed was not forgotten ({why})");
        }
    }
}

/// What chat `session`'s harness says its session has cost, where it says: kept by the chat's
/// own id, never by the conversation its hooks name (#1457).
fn spent(held: &Held, session: u32) -> Option<dispatchrecord::Usage> {
    let chat = held.chats().recorded_chat(session)?;
    purlis_core::usage::spent(held.root(), chat.identity.id.as_deref()?)
}

// ---------------------------------------------------------------------------------------
// The Dispatches tab
// ---------------------------------------------------------------------------------------

/// One dispatch, as the Dispatches tab draws its row.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct DispatchRow {
    pub id: String,
    /// `task` or `handoff`.
    pub mode: String,
    /// The persona it went to; `null` for a chat started as none.
    pub persona: Option<String>,
    /// The task's name where the dispatch gave one, else the persona chat's name.
    pub task: String,
    /// The asking chat, by the name the person saw.
    pub asker: String,
    /// Which chat that is, for a filter: its id, or `#<number>` for one given none. Two chats
    /// that were called the same are still two.
    pub asker_key: String,
    pub asker_persona: Option<String>,
    /// Whether the person dispatched from that chat's tab themselves.
    pub by_person: bool,
    /// Where it worked: the workspace's name, or `project root`, and its worktree's branch.
    pub place: String,
    /// The folder it started in.
    pub folder: Option<String>,
    /// `running`; `done`, `blocked`, `failed`, `cancelled` or `stopped`, the report's own word;
    /// `handed off` for one that ended owing no report; or `not open` for one that has not
    /// ended and whose chat this app does not have open (it was not brought back, and runs
    /// again when it is).
    pub outcome: String,
    /// When it started, as the record keeps it (UTC, RFC 3339).
    pub started: String,
    /// When it ended, the same way; `null` while it runs.
    pub ended: Option<String>,
    /// How long it ran, or has run so far, spelled (`4m 30s`). Empty for one that is
    /// [`NOT_OPEN`]: no clock runs on a chat that is not there.
    pub duration: String,
    pub needed_you: u32,
    pub messages: u32,
    /// What its harness said it cost (`$0.42`); `null` where the harness reports none.
    pub cost: Option<String>,
    /// The tokens its harness counted, in and out (`15k in, 4k out`); `null` where it
    /// reports none.
    pub tokens: Option<String>,
    pub brief: String,
    /// The report's text, where it ended with one.
    pub report: Option<String>,
    /// What the report says changed, in the persona chat's words, where it said.
    pub changed: Option<String>,
    /// The persona chat's session, while it is still open: what the row opens.
    pub open_session: Option<u32>,
    /// Else its session record, by its project-relative path, once it wrote one.
    pub session_record: Option<String>,
    /// The worktree the app cut for it, where the dispatch gave it one (#1453), and how it
    /// stands. `null` for a dispatch that worked in a folder that was already there.
    pub worktree: Option<RowWorktree>,
}

/// A dispatch's worktree, as its row lists it (#1453).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct RowWorktree {
    /// The repo it was cut from.
    pub repo: String,
    /// The branch purlis cut for it.
    pub branch: Option<String>,
    /// `kept` while its folder is there; `merged` once purlis found its branch merged and took
    /// folder and branch away; `merged-branch-kept` where git kept the branch; `discarded` once the person discarded its folder;
    /// `gone` for one removed by other means.
    pub standing: String,
    /// Whether Discard is offered: its folder is there. Discard itself is refused while a chat
    /// still stands in it.
    pub discard: bool,
    /// Why purlis's last look kept its folder, as its record says (#8021, D26.7). Empty once
    /// it is taken away, and where no look kept it.
    pub kept: Vec<KeptBecause>,
}

/// Why purlis's last look kept a task's folder ([`purlis_core::dispatchrecord::Kept`],
/// mirrored for the bindings). The window says each in its words.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum KeptBecause {
    ChatOpen,
    Uncommitted,
    Ahead,
    Unasked,
    ClosedNotOnOrigin,
    Ignored,
    LinkedInto,
    OwnGitState,
    OtherBranch,
    Unread,
    BeingRemoved,
}

impl KeptBecause {
    /// `kept` as the window is told it: a word a newer build wrote is not said.
    fn of(kept: purlis_core::dispatchrecord::Kept) -> Option<Self> {
        use purlis_core::dispatchrecord::Kept;
        Some(match kept {
            Kept::ChatOpen => Self::ChatOpen,
            Kept::Uncommitted => Self::Uncommitted,
            Kept::Ahead => Self::Ahead,
            Kept::Unasked => Self::Unasked,
            Kept::ClosedNotOnOrigin => Self::ClosedNotOnOrigin,
            Kept::Ignored => Self::Ignored,
            Kept::LinkedInto => Self::LinkedInto,
            Kept::OwnGitState => Self::OwnGitState,
            Kept::OtherBranch => Self::OtherBranch,
            Kept::Unread => Self::Unread,
            Kept::BeingRemoved => Self::BeingRemoved,
            Kept::Unknown => return None,
        })
    }
}

/// `record`'s worktree as its row lists it, in the project at `root`.
pub(crate) fn worktree_row(root: &Path, record: &Record) -> Option<RowWorktree> {
    use purlis_core::dispatchplace::{self, Standing};
    let tree = record.place.worktree.as_ref()?;
    let standing = dispatchplace::standing(root, record)?;
    Some(RowWorktree {
        repo: tree.repo.clone(),
        branch: tree.branch.clone(),
        standing: standing.word().to_owned(),
        discard: standing == Standing::Kept,
        kept: if standing == Standing::Kept {
            tree.kept
                .iter()
                .copied()
                .filter_map(KeptBecause::of)
                .collect()
        } else {
            Vec::new()
        },
    })
}

/// What a row says of a dispatch that has not ended and whose chat is not open.
pub(crate) const NOT_OPEN: &str = "not open";

/// A chat the app has open, as far as a row needs it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct OpenChat {
    pub session: u32,
    pub id: Option<String>,
}

/// `record` as its row, given the chats open now and the time. `last` reads the worker's newest
/// session record (#9641), each chat's file once however many rows name it.
pub(crate) fn row(
    record: &Record,
    open: &[OpenChat],
    now: jiff::Timestamp,
    last: &mut dispatchrecord::LastRecords,
) -> DispatchRow {
    let worker = &record.worker.chat;
    // By the chat's id, which a restart keeps; by its number only for a record with no id.
    let open_session = open
        .iter()
        .find(|chat| dispatchrecord::named(worker, chat.id.as_deref(), Some(chat.session)))
        .map(|chat| chat.session);
    let outcome = match (&record.report, record.running()) {
        (Some(report), _) => report.outcome.word(),
        (None, true) if open_session.is_some() => "running",
        // Not ended, and its chat is not one this app has open: a chat the reopen record
        // lists that was not brought back. It is not running, and is not said to be (#1457).
        (None, true) => NOT_OPEN,
        (None, false) => "handed off",
    };
    let mut place = record
        .place
        .workspace
        .clone()
        .unwrap_or_else(|| "project root".to_owned());
    if let Some(branch) = record
        .place
        .worktree
        .as_ref()
        .and_then(|tree| tree.branch.as_deref())
    {
        place = format!("{place} · {branch}");
    }
    let usage = record.usage.as_ref();
    DispatchRow {
        id: record.id.clone(),
        mode: match record.mode {
            dispatchrecord::Mode::Task => "task",
            dispatchrecord::Mode::Handoff => "handoff",
        }
        .to_owned(),
        persona: record.persona.clone(),
        task: record.task.clone().unwrap_or_else(|| worker.name.clone()),
        asker: record.asker.chat.name.clone(),
        asker_key: record
            .asker
            .chat
            .id
            .clone()
            .unwrap_or_else(|| format!("#{}", record.asker.chat.chat)),
        asker_persona: record.asker.chat.persona.clone(),
        by_person: record.asker.by_person,
        place,
        folder: record.place.folder.clone(),
        outcome: outcome.to_owned(),
        started: record.started.clone(),
        ended: record.ended.clone(),
        duration: if outcome == NOT_OPEN {
            String::new()
        } else {
            lasted(record, now)
        },
        needed_you: record.needed_you,
        messages: record.messages,
        cost: usage.and_then(|usage| usage.cost_usd).map(dollars),
        tokens: usage.and_then(|usage| counted(usage.input_tokens, usage.output_tokens)),
        // Drawn masked (#1872): a secret in a brief or a report is not shown back.
        brief: dispatchrecord::masked(&record.brief),
        report: record
            .report
            .as_ref()
            .map(|report| dispatchrecord::masked(&report.text)),
        changed: record
            .report
            .as_ref()
            .and_then(dispatchrecord::Report::changed_said_masked),
        open_session,
        // The chat's newest: the record's own key names its first (#9641).
        session_record: last.worker(record),
        // Read from the project by the caller that lists rows ([`worktree_row`]).
        worktree: None,
    }
}

/// How long `record`'s dispatch ran, or has run by `now`: `45s`, `4m 30s`, `2h 5m`. Empty for
/// a record whose times do not read.
fn lasted(record: &Record, now: jiff::Timestamp) -> String {
    let at = |stamp: &str| str::parse::<jiff::Timestamp>(stamp).ok();
    let Some(started) = at(&record.started) else {
        return String::new();
    };
    let ended = match record.ended.as_deref() {
        Some(ended) => match at(ended) {
            Some(ended) => ended,
            None => return String::new(),
        },
        None => now,
    };
    let seconds = ended.duration_since(started).as_secs().max(0);
    let (hours, minutes, secs) = (seconds / 3600, seconds % 3600 / 60, seconds % 60);
    if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {secs}s")
    } else {
        format!("{secs}s")
    }
}

/// A harness's cost figure as the window says it. A cost too small for two places is said as
/// under a cent, never as a zero the harness did not say.
fn dollars(cost: f64) -> String {
    if cost > 0.0 && cost < 0.005 {
        "under $0.01".to_owned()
    } else {
        format!("${cost:.2}")
    }
}

/// A harness's token counts as the window says them, or `None` where it counted neither.
pub(crate) fn counted(input: Option<u64>, output: Option<u64>) -> Option<String> {
    let spelled = |n: u64, way: &str| {
        format!(
            "{} {way}",
            purlis_core::usage::tokens(n.min(i64::MAX as u64) as i64)
        )
    };
    let parts: Vec<String> = input
        .map(|n| spelled(n, "in"))
        .into_iter()
        .chain(output.map(|n| spelled(n, "out")))
        .collect();
    (!parts.is_empty()).then(|| parts.join(", "))
}

/// **A dispatch that never started, and so has no record** (#1456): one held on the person's
/// answer to its grant Notice, or one they kept blocked; one waiting on this machine's memory,
/// or one that waited past the bound (#1467). Listed from what the app holds in memory, and
/// gone with the app.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct NotStartedRow {
    /// `held` while it waits on the person's answer; `kept-blocked` once they kept it blocked;
    /// `waiting-on-memory` while every check let it through and this machine is short on
    /// memory; `gave-up-on-memory` once it waited past the bound and started nothing.
    pub state: String,
    /// `task` or `handoff`.
    pub mode: String,
    /// The persona asked for; `null` for the asking chat's own.
    pub persona: Option<String>,
    /// The task's name, or where a handoff's work was to go; `null` for one purlis will not
    /// draw.
    pub task: Option<String>,
    /// The asking chat, by the name its tab has; `null` for one that is not open.
    pub asker: Option<String>,
    /// Whether the person asked from the chat's tab, not the chat.
    pub by_person: bool,
    /// When it was held, or kept blocked (RFC 3339, UTC).
    pub at: Option<String>,
}

/// `wanted`, as a row of a dispatch that never started.
fn not_started(
    held: &Held,
    wanted: &crate::handoff::Wanted,
    state: &str,
    at: Option<String>,
) -> NotStartedRow {
    NotStartedRow {
        state: state.to_owned(),
        mode: if wanted.moved.is_some() {
            "handoff"
        } else {
            "task"
        }
        .to_owned(),
        persona: wanted.to.clone(),
        task: wanted.shown(),
        asker: held.chats().shown_name(wanted.chat),
        by_person: wanted.by == purlis_core::dispatchdecision::By::Person,
        at,
    }
}

/// The dispatches of `held`'s project that never started: those held on the person now, then
/// those waiting on memory (#1467), then those the person kept blocked, then those that gave
/// up on memory, newest first each.
pub(crate) fn not_started_rows(held: &Held) -> Vec<NotStartedRow> {
    let dispatches = held.held_dispatches();
    let waiting = dispatches
        .listed()
        .into_iter()
        .rev()
        .map(|(wanted, at)| not_started(held, &wanted, "held", at));
    let on_memory = dispatches
        .on_memory_listed()
        .into_iter()
        .rev()
        .map(|(wanted, at)| not_started(held, &wanted, "waiting-on-memory", Some(at)));
    let blocked = dispatches
        .kept_blocked_listed()
        .into_iter()
        .rev()
        .map(|(wanted, at)| not_started(held, &wanted, "kept-blocked", Some(at)));
    let gave_up = dispatches
        .gave_up_listed()
        .into_iter()
        .rev()
        .map(|(wanted, at)| not_started(held, &wanted, "gave-up-on-memory", Some(at)));
    waiting
        .chain(on_memory)
        .chain(blocked)
        .chain(gave_up)
        .collect()
}

/// What the Dispatches tab is handed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct Dispatches {
    /// Newest first.
    pub rows: Vec<DispatchRow>,
    /// The dispatches that never started (#1456): held on the person, or kept blocked by
    /// them. In memory only: none is listed after the app is started again.
    pub not_started: Vec<NotStartedRow>,
    /// How many records in the store purlis will not draw (`dispatchrecord::sound`): text it
    /// refuses to put on the screen, or more of it than the store ever writes.
    pub undrawn: u32,
}

/// The chats `held` has open now, as a row needs them.
pub(crate) fn open_chats(held: &Held) -> Vec<OpenChat> {
    held.chats()
        .open_now()
        .into_iter()
        .map(|chat| OpenChat {
            session: chat.session,
            id: held.chats().chat_at(chat.session).and_then(|at| at.id),
        })
        .collect()
}

/// Every dispatch of `held`'s project purlis draws, newest first, and the count of those it
/// will not.
pub(crate) fn rows(held: &Held) -> Dispatches {
    let open = open_chats(held);
    let now = jiff::Timestamp::now();
    let drawn = dispatchrecord::drawn(held.root());
    let mut last = dispatchrecord::LastRecords::new(held.root());
    Dispatches {
        rows: drawn
            .records
            .iter()
            .map(|record| DispatchRow {
                worktree: worktree_row(held.root(), record),
                ..row(record, &open, now, &mut last)
            })
            .collect(),
        not_started: not_started_rows(held),
        undrawn: u32::try_from(drawn.refused).unwrap_or(u32::MAX),
    }
}

/// Every dispatch of the project purlis draws, newest first, for its Dispatches tab (#1452):
/// the running ones and the past ones this machine still keeps. On a blocking thread, as it reads every
/// record.
#[tauri::command]
#[specta::specta]
pub(crate) async fn dispatches(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
) -> Result<Dispatches, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "dispatches",
        "reading the project's dispatches",
        move || Ok(rows(&held)),
    )
    .await
}

// ---------------------------------------------------------------------------------------
// Discard
// ---------------------------------------------------------------------------------------

/// What discarding the folder of a dispatch's own branch would take with it, as the window
/// shows it before it asks (#1453), and as the window hands it back with the answer: **the
/// paths discarded are the ones the person was shown, or nothing is.**
///
/// Compared whole, with a fingerprint of everything in the folder beside the paths
/// ([`WorktreeLoss::seal`]), so a listed file written again, a file added inside a folder git
/// ignores whole and a commit made in a nested repository are each a change (#1472). The last
/// comparison is made in the same call as the removal. What it does not cover: a write to an
/// entry after that last walk read it, through the rest of the walk, one git call and git's own
/// removal of the folder. A folder too big to fingerprint whole is not discarded.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub(crate) struct WorktreeLoss {
    /// The task, by the name its row has.
    pub task: String,
    /// The repo the branch is in.
    pub repo: String,
    /// The branch purlis cut for the task, by the dispatch's record: the one a discard may
    /// delete, and only where git finds it merged.
    pub branch: Option<String>,
    /// The branch the folder is on now; `null` for a folder on no branch (a detached HEAD).
    /// The record's, unless the chat switched its folder away from it.
    pub on: Option<String>,
    /// Every uncommitted path, as git prints it (`?? new.txt`, ` M a.rs`): lost with the
    /// folder.
    pub changes: Vec<String>,
    /// Every path git ignores there, a folder as one entry (`target/`): build output, local
    /// settings, and what purlis keeps hidden in a chat's folder. Deleted with the folder.
    pub ignored: Vec<String>,
    /// The uncommitted folders of `changes` that are repositories of their own (`?? vendor/lib/`):
    /// git lists each as one line, and all its files and its history go with the folder.
    pub nested: Vec<String>,
    /// A fingerprint of everything the folder holds, read as the question was asked
    /// (`purlis_core::dispatchplace::sealed`): what tells a file written again from the same list.
    pub seal: String,
    /// How many commits the folder holds that exist on no other branch and no remote. **Where
    /// the folder is on a branch they are not lost**: that branch stays. Where it is on none,
    /// nothing keeps them and they go with the folder.
    pub unmerged: u32,
    /// Those commits, newest first, as `<short sha> <subject>` and at most eleven of them,
    /// **where they would be lost**: the folder is on no branch. Empty otherwise.
    pub lost: Vec<String>,
    /// **What git keeps for this folder alone** (#1472), one line each: a ref only it has, its
    /// own settings, a commit only its history of HEAD holds. All of it goes with the folder.
    /// Empty where it has none; null where git would not say, which is never read as none.
    #[serde(default)]
    #[specta(optional)]
    pub own: Option<Vec<String>>,
}

/// What a discard is told of a folder that is no longer there.
const ALREADY_GONE: &str = "That branch's folder is already gone, so there is nothing to discard.";

/// Why a branch's folder is not discarded while a chat stands in it.
fn still_open(task: &str) -> String {
    format!(
        "A chat is still open in the folder of the branch cut for '{task}'. Close it first: \
         purlis will not remove a folder a chat is working in."
    )
}

/// What stands in the way of discarding the worktree of `record`, where something does: its
/// dispatch still runs, its chat is open, or any other open chat stands in its folder.
fn in_the_way(
    held: &Held,
    record: &Record,
    tree: &purlis_core::dispatchplace::Tree,
) -> Option<String> {
    let task = record
        .task
        .clone()
        .unwrap_or_else(|| record.worker.chat.name.clone());
    chat_in_the_way(held, record, tree).then(|| still_open(&task))
}

/// Whether the task of `record` still runs, its chat is open, or any other open chat stands in
/// the folder of its own branch: what a discard and a merge (#1511) are both refused over.
pub(crate) fn chat_in_the_way(
    held: &Held,
    record: &Record,
    tree: &purlis_core::dispatchplace::Tree,
) -> bool {
    let open = held.chats().open_now();
    let its_chat = open.iter().any(|chat| {
        let id = held.chats().chat_at(chat.session).and_then(|at| at.id);
        dispatchrecord::named(&record.worker.chat, id.as_deref(), Some(chat.session))
    });
    let stood_in = open.iter().any(|chat| {
        chat.cwd
            .as_deref()
            .is_some_and(|cwd| tree.holds(held.root(), cwd))
    });
    record.running() || its_chat || stood_in
}

/// The dispatch `id` and its worktree, where it has one that is still kept and no chat stands
/// in the way.
fn discardable(
    held: &Held,
    id: &str,
) -> Result<(Record, purlis_core::dispatchplace::Tree), String> {
    use purlis_core::dispatchplace::{self, Standing, Tree};
    let record = dispatchrecord::read(held.root(), id)
        .ok_or_else(|| "purlis has no record of that dispatch.".to_owned())?;
    if dispatchplace::standing(held.root(), &record) != Some(Standing::Kept) {
        return Err(ALREADY_GONE.to_owned());
    }
    let tree = Tree::of(&record).ok_or_else(|| ALREADY_GONE.to_owned())?;
    if let Some(why) = in_the_way(held, &record, &tree) {
        return Err(why);
    }
    Ok((record, tree))
}

/// What discarding the folder of dispatch `id`'s branch would take with it, read now.
///
/// Refused where git will not say what is there: a confirmation that cannot name what would
/// be lost is not one purlis asks for.
pub(crate) fn loss_of(held: &Held, id: &str) -> Result<WorktreeLoss, String> {
    let (record, tree) = discardable(held, id)?;
    let risk =
        purlis_core::dispatchplace::at_risk(held.root(), &tree, &crate::gitbroker::isolation())
            .map_err(|not_done| not_done.in_window(&tree.repo))?
            .ok_or_else(|| ALREADY_GONE.to_owned())?;
    let folder = tree.folder(held.root()).ok_or_else(unread)?;
    let changes = risk.changes.as_deref().ok_or_else(unread)?;
    let seal = purlis_core::dispatchplace::sealed(&folder, changes).map_err(not_sealed)?;
    loss_from(&record, &tree, risk, seal)
}

use purlis_core::dispatchplace::NotSealed;

/// What is said of a branch's folder too big to check that nothing in it changes between the
/// person's look and the removal (#1472): Discard fails closed there, and says the way on.
pub(crate) const TOO_MANY: &str = "That branch's folder holds more than 100,000 files and \
     folders, too many for purlis to check that nothing in it changes between your look and the \
     removal, so it will not discard it. Review changes shows what its branch holds. Remove its \
     build output (an ignored folder such as node_modules or target) yourself, then press \
     Discard again.";

/// What is said where a branch's folder has no fingerprint, by why.
fn not_sealed(not: NotSealed) -> String {
    match not {
        NotSealed::TooMany => TOO_MANY.to_owned(),
        NotSealed::Unread => unread(),
        NotSealed::Vanished => STILL_WRITING.to_owned(),
    }
}

/// What is said where an entry of a branch's folder went away while purlis read it (#1472):
/// something is still writing there, and Discard would keep refusing until it stops.
pub(crate) const STILL_WRITING: &str = "Something is still writing in that branch's folder: a \
     file went away while purlis read what the folder holds, so it will not discard it yet. \
     Stop what runs there (a watcher, a build or a server left running in it), then press \
     Discard again.";

/// What is said where the folder's files were written again since the person was asked and
/// the list of what would be lost is the same (#1472).
pub(crate) const WRITTEN_AGAIN: &str = "A file in that branch's folder was written again since you were \
     asked, though the list of what would be lost is the same. Nothing was removed. If this \
     keeps happening, something is still writing there (a watcher, a build or a server left \
     running in it). Stop it, then press Discard again.";

/// How many changed paths a refused Discard names before it counts the rest.
const NAMED_AT_MOST: usize = 3;

/// **What changed in a branch's folder between the question and the Discard** (#1472), as
/// the sentence that refuses the Discard: the paths that are new to, or gone from, what would
/// be lost, a change in its commits or its branch, or, where none of those moved, that a file
/// was written again and something may still be writing there.
pub(crate) fn what_changed(seen: &WorktreeLoss, now: &WorktreeLoss) -> String {
    use std::collections::BTreeSet;
    // Each line by the paths it names: a status line by its path or both sides of a rename,
    // an ignored entry as it is listed.
    let paths = |lines: &[String], status: bool| -> BTreeSet<(String, String)> {
        lines
            .iter()
            .flat_map(|line| {
                let named = if status {
                    purlis_core::dispatchplace::porcelain_paths(line)
                } else {
                    vec![line.clone()]
                };
                named.into_iter().map(move |path| (path, line.clone()))
            })
            .collect()
    };
    let mut changed: BTreeSet<String> = BTreeSet::new();
    for (was, is, status) in [
        (&seen.changes, &now.changes, true),
        (&seen.ignored, &now.ignored, false),
        (&seen.nested, &now.nested, false),
    ] {
        let (was, is) = (paths(was, status), paths(is, status));
        changed.extend(was.symmetric_difference(&is).map(|(path, _)| path.clone()));
    }
    let mut said: Vec<String> = Vec::new();
    if !changed.is_empty() {
        let shown: Vec<String> = changed
            .iter()
            .take(NAMED_AT_MOST)
            .map(|path| format!("'{}'", purlis_core::shown::short(path)))
            .collect();
        let more = changed.len().saturating_sub(NAMED_AT_MOST);
        said.push(if more == 0 {
            format!("{} changed", shown.join(", "))
        } else {
            format!("{} and {more} more changed", shown.join(", "))
        });
    }
    if seen.unmerged != now.unmerged || seen.lost != now.lost {
        said.push(format!(
            "it holds {} of its own now, where it held {}",
            purlis_core::counts::counted(now.unmerged, "commit", "commits"),
            seen.unmerged
        ));
    }
    if seen.own != now.own {
        said.push("what git keeps for it alone has changed".to_owned());
    }
    if seen.on != now.on {
        said.push(match &now.on {
            Some(on) => format!("it is on '{}' now", purlis_core::shown::short(on)),
            None => "it is on no branch now".to_owned(),
        });
    }
    if said.is_empty() {
        return WRITTEN_AGAIN.to_owned();
    }
    format!(
        "What that branch's folder holds has changed since you were asked: {}. Nothing was \
         removed. Press Discard again to see what would be lost now.",
        said.join("; ")
    )
}

/// What is said where purlis cannot read what a branch's folder holds.
fn unread() -> String {
    "purlis could not read what that branch's folder holds, so it will not discard it: it \
     could not tell you what would be lost. Look in the folder by hand."
        .to_owned()
}

/// The question a discard asks of `record`'s folder, from what git and the fingerprint read.
fn loss_from(
    record: &Record,
    tree: &purlis_core::dispatchplace::Tree,
    risk: purlis_core::worktree::standing::AtRisk,
    seal: String,
) -> Result<WorktreeLoss, String> {
    let changes = risk.changes.ok_or_else(unread)?;
    let own = risk
        .own
        .as_ref()
        .map(purlis_core::worktree::standing::OwnGit::said);
    Ok(WorktreeLoss {
        task: record
            .task
            .clone()
            .unwrap_or_else(|| record.worker.chat.name.clone()),
        repo: tree.repo.clone(),
        // The record's branch, never whatever the folder is on now: it is the only branch a
        // discard touches.
        branch: tree.branch.clone(),
        nested: purlis_core::dispatchplace::nested_repositories(&changes),
        changes,
        ignored: risk.ignored.ok_or_else(unread)?,
        unmerged: risk.unmerged.ok_or_else(unread)?,
        // On no branch, nothing keeps the folder's own commits: they are named, as lost.
        lost: if risk.branch.is_none() {
            risk.commits
        } else {
            Vec::new()
        },
        on: risk.branch,
        seal,
        own,
    })
}

/// **Discards the folder of dispatch `id`'s own branch**, whatever is in it, where that is
/// exactly what `seen` says the person was shown. Its branch goes too only where git finds it
/// merged; one that holds a commit stays (`purlis_core::dispatchplace::discard`).
///
/// Read again at this moment and compared: a file written or a commit made since the question
/// was asked is something the person did not agree to, so nothing is removed and they are
/// asked again. And refused, as the question was, while any chat stands in the folder.
///
/// **The folder is marked as going first** (#1472): from then until it is gone, no chat starts
/// in it or below it ([`crate::chats::Chats::taking_away`]), and only then is it asked whether
/// a chat stands there. The last comparison is made in the same call as the removal
/// (`purlis_core::dispatchplace::discard_as_shown`), so a write by any chat, one standing above
/// the folder too, refuses it up to the moment git runs.
pub(crate) fn discard(held: &Held, id: &str, seen: &WorktreeLoss) -> Result<(), String> {
    let now = loss_of(held, id)?;
    if now != *seen {
        return Err(what_changed(seen, &now));
    }
    let folder = discardable(held, id)?
        .1
        .folder(held.root())
        .ok_or_else(|| ALREADY_GONE.to_owned())?;
    let _going = held.chats().taking_away(&folder)?;
    // Asked once more, with the folder marked: a chat started there while git was read stands
    // in the way too, and none can start there now.
    let (record, tree) = discardable(held, id)?;
    // What the last look read, where it read something else: said instead of the plain
    // "changed" (#1472).
    let mut differs = None;
    purlis_core::dispatchplace::discard_as_shown(
        held.root(),
        &tree,
        &crate::gitbroker::isolation(),
        |risk, seal| match loss_from(&record, &tree, risk.clone(), seal.to_owned()) {
            Ok(now) if now == *seen => true,
            Ok(now) => {
                differs = Some(what_changed(seen, &now));
                false
            }
            Err(_) => false,
        },
    )
    .map_err(|not_done| match (not_done, differs) {
        (purlis_core::dispatchplace::NotDone::Changed, Some(said)) => said,
        (not_done, _) => not_done.in_window(&tree.repo),
    })?;
    if let Err(why) = dispatchrecord::worktree_removed(
        held.root(),
        &record.id,
        dispatchrecord::Removed::Discarded,
    ) {
        tracing::warn!("purlis: a discarded worktree's record was not updated ({why})");
    }
    Ok(())
}

/// What discarding the folder of dispatch `id`'s own branch would take with it (#1453): every
/// uncommitted file, every ignored one, and how many commits its branch holds that exist
/// nowhere else, for the question the window asks before it discards. Refused while a chat is
/// still open in the folder, and where git will not say what is there.
#[tauri::command]
#[specta::specta]
pub(crate) async fn dispatch_worktree_loss(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: String,
) -> Result<WorktreeLoss, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "dispatch_worktree_loss",
        "reading what the branch's folder holds",
        move || loss_of(&held, &id),
    )
    .await
}

/// **Discard** on a dispatch's own branch (#1453): removes its folder, for good, with every
/// uncommitted and ignored file in it. The branch is kept unless git finds it merged, so no
/// commit is lost. `seen` is what the window showed the person would go, as
/// `dispatch_worktree_loss` answered it: where the folder holds anything else by now, nothing
/// is removed. Refused while a chat is still open in the folder. Nothing is merged.
#[tauri::command]
#[specta::specta]
pub(crate) async fn dispatch_worktree_discard(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    id: String,
    seen: WorktreeLoss,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "dispatch_worktree_discard",
        "discarding the branch's folder",
        move || discard(&held, &id, &seen),
    )
    .await
}

/// One dispatch a chat made, as its session record's tab lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct DispatchMade {
    pub persona: Option<String>,
    pub task: String,
    /// As a row's ([`DispatchRow::outcome`]).
    pub outcome: String,
}

/// The dispatches listed on the session record at `path`, in the order they were made. `open`
/// is the chats the app has open now ([`open_chats`]), which is what says a dispatch that has
/// not ended is running.
pub(crate) fn made_on(root: &Path, path: &str, open: &[OpenChat]) -> Vec<DispatchMade> {
    let now = jiff::Timestamp::now();
    let mut last = dispatchrecord::LastRecords::new(root);
    dispatchrecord::listed_on(root, path)
        .iter()
        .map(|record| {
            let row = row(record, open, now, &mut last);
            DispatchMade {
                persona: row.persona,
                task: row.task,
                outcome: row.outcome,
            }
        })
        .collect()
}

/// [`made_on`] for the project `held` holds: what a session record's tab lists, with the
/// chats open now.
pub(crate) fn made_by(held: &Held, path: &str) -> Vec<DispatchMade> {
    made_on(held.root(), path, &open_chats(held))
}

#[cfg(test)]
mod tests;
