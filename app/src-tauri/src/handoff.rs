// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of `charter handoff`: opening, in a window the operator is looking at, the
//! chat a chat of its own handed work to (charter-app#204).
//!
//! `charter handoff` does every check of the request in front of the open, and then asks the
//! app over the hook socket, in two lines on one connection: a ticket, and the open that
//! spends it. `purlis_core::hookwire::OpenChat` argues what that ticket is worth and what it
//! is not, and it is not repeated here.
//!
//! **A handoff is a dispatch in handoff mode, and this app decides it** (#1444, spec #1434
//! decisions 4 and 5). The harness's permission prompt consents to nothing. What does is the
//! dispatch grant: a handoff to the asking chat's own persona needs none, and one to another
//! persona is held with its brief until the person allows the pair on the asking chat's tab,
//! or is refused plainly for a chat nobody is at. Its limits, its depth, a policy's locks and
//! its profile are a task's, because one function decides both ([`dispatch_it`]). Nobody
//! approves the brief: it is the new chat's first message, it is in the dispatch's record,
//! and the Notice for a first grant shows it in full.
//!
//! What this module adds is **the questions only the app can answer**, and the one control
//! that module's argument rests on, which is visibility:
//!
//! - **The asking chat is one this app has open**, and the new chat starts on **its persona's
//!   own profile** where that persona's definition names one, else on the asking chat's, read
//!   from the app's own record of that chat (#1445). Either way it is a profile the project
//!   already offers on this machine and has approved
//!   (`purlis_core::personaprofile::for_dispatch`): a persona's file is one a chat can write,
//!   so a name it gives is only looked up, never run. One this machine does not offer falls
//!   back to the asking chat's profile, and the answer and the new chat's stamp say so
//!   (D-1445-8). The harness follows the profile, so a Claude Code chat can hand work to a
//!   persona that runs on Codex, and the first message reaches it by that harness's own route.
//! - **The first message carries the stamp** of a handoff from that chat
//!   (`purlis_core::handoff::is_stamped_from`), so the chat the operator finds on the strip
//!   always says where it came from.
//! - **It lands on a strip, and it does not take the operator's screen.** The window is told
//!   ([`ARRIVED`]) and draws a tab in the target workspace's strip without bringing it to the
//!   front and without raising the window. See [`Arrived`] for why.
//! - **It is named for its task** (charter-app#258): the `--name` the handoff carried, or the
//!   ordinary `<persona> <N>`. And it says where it came from by the parent's NAME — in its
//!   first message, and in the note its tab and header draw — never by the parent's number.
//!
//! And it answers the one ask a dispatched chat makes back: **a report** (charter-app#259,
//! #1436). The chat it goes to is the asker the app recorded when it started the chat, never
//! one the reporting chat names, and only for a task, or for a handed-off chat in the one turn
//! its stop gives it. **A handoff owes no report** (#1515, #1471): an open that still asks for
//! one is refused, naming `purlis dispatch`. See [`report_it`].
//!
//! # A dispatched task (#1436)
//!
//! A **task** is the other mode of the same act (ADR 0090, #1434): one chat starting another,
//! which runs as a persona and owes the chat that asked one report. It is answered here, on the
//! same road: the ticket, the stamped first message, the decision, the chat's start, the
//! lineage on its record and the report. What differs is what the request carries. A handoff's
//! carries a stamp and the workspace the work moves to, which this module checks ([`moving`]);
//! a task's carries a task's name. For both, **everything else is this app's own record of the
//! asking chat** ([`dispatch_it`]): who it is, where it works, what it runs as, and whether it
//! may. `purlis_core::dispatchdecision::decide` answers that last question, for every caller.
//!
//! # Where a task works (#1453)
//!
//! A dispatch may say one word about where its chat works: another workspace, or a worktree of
//! its own (`purlis_core::dispatchplace`). **The app cuts that worktree, never a chat**, by
//! the brokered route, under a folder and a branch purlis names for the dispatch; the persona
//! chat is started in it, on the sandbox the project compiles for its persona in that folder,
//! and purlis merges nothing for it by itself: only the person does, from the task's Changes
//! tab (#1511). Which branch that is, is written on the dispatch's record,
//! and the report names it from there.

use std::sync::Arc;
use std::time::Instant;

use purlis_core::active::Place;
use purlis_core::dispatchdecision::{self, Mode};
use purlis_core::engine::Size;
use purlis_core::hookwire::{Answer, Ask, DispatchAsk, OpenChat, TaskReport, Tickets};
use purlis_core::reopen::{Chat, HandedFrom, Owed};
use purlis_core::taskreport::comes::{self, Comes, Flag, Says, Shown, Standing, Word};
use purlis_core::taskreport::{Goes, Lands};

use crate::planes::{Held, PlaneId};

mod behind;

/// The event the window is sent when a handoff has opened a chat.
pub const ARRIVED: &str = "handoff-arrived";

/// A chat a handoff opened, as the window needs it to draw a tab.
///
/// # Where it lands, and why not in front
///
/// **A tab in the target workspace's strip, in the same window, behind whatever is in front.**
/// The operator runs many chats at once, and a handoff is by construction work they sent
/// *away* from the chat they are reading. A tab that took the front would cut them off
/// mid-sentence, and one filed in another workspace that took the front would move them to a
/// workspace they did not ask to look at. Python's handoff opens its chat in a background
/// window for the same reason: the design is "opened without taking your screen"
/// (`docs show handoff`).
///
/// **The window is not raised either.** An operator who has switched to another app did so on
/// purpose; the chat is on the strip when they come back.
///
/// **The one exception is a window with no tab at all**, where the new one takes the front:
/// there is nothing to interrupt, and a strip with a tab and nothing in front of it is a blank
/// pane that looks broken.
///
/// That the chat is on a strip at all, visibly, is what makes a handoff from inside the app
/// acceptable: see the justification on `purlis_core::hookwire::OpenChat`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Arrived {
    pub plane: PlaneId,
    pub session: u32,
    /// The chat's own name — its number, which the tab's default puts after the persona.
    pub name: String,
    /// The task name the handoff gave it (`--name`), which the tab says instead of its default
    /// (charter-app#258).
    pub label: Option<String>,
    /// Where it came from, for the note its tab and header draw.
    pub from: Option<crate::HandedFromNote>,
    /// The workspace whose strip it is filed on, or none for a task dispatched by a chat at the
    /// project's root, which is filed where that chat is.
    pub workspace: Option<String>,
    pub persona: Option<String>,
    /// The harness it runs, by the word the plane calls it — what its tab's default name puts
    /// before the number when it adopted no persona (charter-app#254).
    pub harness: Option<String>,
    /// **Whether it can't tell the person it needs them** (#4759): its harness's card says no
    /// to hooks or to reporting a wait ([`purlis_core::harness_card::reports_asks`]). A program
    /// purlis has no adapter for never arrives: [`told_first`] refuses it before it starts.
    /// A task on one is announced as a handoff
    /// is, and the asking chat is told the person must look at it.
    pub cant_report_asks: bool,
    /// **Whether the window announces it** (#4759, [`Chat::announced`]): a handoff, or a task
    /// that can't report asks, that the person did not start themselves. The same answer its
    /// record's `unseen` starts from, so the chip card, the Inbox Update and the row's "new" mark
    /// come together or not at all.
    pub announced: bool,
}

/// **What the asking chat is told of a task that can't report asks** (#4759, ADR
/// 0090 as amended 2026-11-02): one of the notes beside its start, which the CLI says as
/// `Note: …`. The task starts in no pane, and nothing it asks reaches the person, so the person
/// must look at it, and only the asking chat can tell them.
///
/// **Only a harness is ever to blame** (#5271): a program purlis has no adapter for is never
/// started as a task, since nothing knows how to hand it the brief ([`told_first`]), so no
/// asking chat is told this of one.
pub const CANT_REPORT_ASKS: &str =
    "its harness can't report asks, so tell the person they must look at it themselves";

/// [`CANT_REPORT_ASKS`] for a task that `arrived` and can't report its asks, and
/// nothing for a handoff, whose asking chat hears nothing back, or a task whose harness reports
/// its asks.
fn cant_report_note(arrived: &Arrived) -> Option<String> {
    arrived
        .from
        .as_ref()
        .is_some_and(|from| from.task && arrived.cant_report_asks)
        .then(|| CANT_REPORT_ASKS.to_owned())
}

/// Told when a handoff has opened a chat. The event carries its plane.
pub type Arrivals = Arc<dyn Fn(Arrived) + Send + Sync + 'static>;

/// A task a chat asked for, decided and started as every dispatch is: what the line is
/// answered.
fn task_dispatched(
    held: &Held,
    plane: &PlaneId,
    wanted: &Wanted,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> Answer {
    // **A start that takes a while goes on behind the answer** (#10245).
    let decided = match behind::dispatched(held, plane, wanted) {
        behind::Outcome::Decided(decided) => decided,
        behind::Outcome::StillStarting(answer) => return answer,
    };
    match decided {
        Ok(Dispatched::Started {
            it, note, works, ..
        }) => {
            let answer = Answer::Dispatched {
                chat: it.session,
                name: it.label.clone().unwrap_or_else(|| it.name.clone()),
                persona: it.persona.clone(),
                note,
                works,
            };
            crate::dispatched::started(held, it.session);
            arrived(*it);
            answer
        }
        Ok(Dispatched::Held {
            from, to, waiting, ..
        }) => Answer::NeedsGrant {
            from,
            to,
            waiting,
            held_by: None,
        },
        Ok(Dispatched::WaitsOnMemory { to }) => match waits_on_memory(held, wanted) {
            Ok(()) => Answer::WaitingOnMemory { to },
            Err(why) => no(why),
        },
        // Held for the person's answer on the sandbox (#7612 part 2).
        Ok(Dispatched::WaitsOnThePerson { to }) => Answer::HeldForTheSandbox { to },
        Ok(Dispatched::WaitsForDisk { number, persona }) => {
            waiting_for_disk(wanted, number, persona)
        }
        Err(why) => no(why),
    }
}

/// The answer to a dispatch that waits for disk as chat `number` (#8208).
fn waiting_for_disk(wanted: &Wanted, number: u32, persona: Option<String>) -> Answer {
    Answer::WaitingForDisk {
        chat: number,
        name: wanted.shown().unwrap_or_else(|| number.to_string()),
        persona,
    }
}

/// **A dispatch whose command returned long ago now waits for disk** (#8208): its asking chat is
/// told its number, and its start token is answered it.
fn waits_for_disk_late(held: &Held, wanted: &Wanted, number: u32, persona: Option<String>) {
    if let Some(token) = &wanted.start {
        let answer = waiting_for_disk(wanted, number, persona);
        let kept_for = kept_for_its_token(&answer);
        held.starts().record(wanted.chat, token, answer, kept_for);
    }
    tell_the_asker(
        held,
        wanted,
        purlis_core::handback::Answered::WaitingForDisk,
        &format!("it is chat {number}"),
    );
}

/// What a chat is told where an earlier ask of the same dispatch is still starting it.
const STILL_STARTING: &str = "this dispatch is still being started from an earlier ask of it, \
     so nothing was started by this ask. Do not dispatch it again: its task is listed once it \
     has started.";

/// **How long a dispatch's answer is kept for its start token** (#8264, #8339). A task that
/// started, for [`KEPT_FOR`](purlis_core::dispatchstart::KEPT_FOR): asked again, it is that
/// task. A hold or a wait on memory, for
/// [`ANSWERED_AGAIN_FOR`](purlis_core::dispatchstart::ANSWERED_AGAIN_FOR) only: a try of the
/// command asked just after hears the same hold instead of being queued twice, while a
/// dispatch run again later, after the person may have blocked it, is decided again (and the
/// stores that hold it keep one per token). A refusal is not kept: it started nothing, so
/// asking again is decided again. Whatever it is, every ask already waiting on the start hears
/// it ([`purlis_core::dispatchstart::Starting::answered`]).
pub(crate) fn kept_for_its_token(answer: &Answer) -> std::time::Duration {
    use purlis_core::dispatchstart::{ANSWERED_AGAIN_FOR, KEPT_FOR};
    match answer {
        // One still starting too: whoever ends that start puts its answer in place of this
        // one, or takes it away (`behind`, #10245). And one waiting for disk, which its start
        // answers in place of this ([`start_waiting`]).
        Answer::Dispatched { .. } | Answer::Starting { .. } | Answer::WaitingForDisk { .. } => {
            KEPT_FOR
        }
        Answer::NeedsGrant { waiting: None, .. }
        | Answer::HeldToMove { .. }
        | Answer::HeldForTheSandbox { .. }
        | Answer::WaitingOnMemory { .. } => ANSWERED_AGAIN_FOR,
        _ => std::time::Duration::ZERO,
    }
}

/// **A held dispatch was decided and started nothing** (#8412): what its start token was
/// answered (the hold, or the wait on memory) goes, so the same dispatch run again is decided
/// afresh rather than told it is held while nothing is.
fn its_token_decided_afresh(held: &Held, wanted: &Wanted) {
    if let Some(token) = &wanted.start {
        // A run of the same dispatch since may have started it: that start stays its token's.
        held.starts().forget(wanted.chat, token, |answer| {
            matches!(answer, purlis_core::hookwire::Answer::Dispatched { .. })
        });
    }
}

/// An answer to a dispatch asked before, as its ask again is told: a task it started is said
/// to be the one that dispatch started, and that nothing more was started.
fn asked_again(answer: Answer) -> Answer {
    match answer {
        Answer::Dispatched {
            chat,
            name,
            persona,
            note,
            works,
        } => {
            let again = "this dispatch was asked before, and this is the task it started; \
                         nothing more was started, and the task may have finished since";
            Answer::Dispatched {
                chat,
                name,
                persona,
                note: Some(match note {
                    Some(note) => format!("{note}; {again}"),
                    None => again.to_owned(),
                }),
                works,
            }
        }
        other => other,
    }
}

/// A chat's dispatch, its ticket spent: decided, and started, held or refused.
fn dispatch_asked(
    held: &Held,
    plane: &PlaneId,
    dispatch: &purlis_core::hookwire::DispatchAsk,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> Answer {
    let mut wanted = match Wanted::of(dispatch) {
        Ok(wanted) => wanted,
        Err(why) => return no(why),
    };
    // **A pool this machine doesn't keep can't start anything** (#4965): refused now, as
    // an unreadable word is, so nobody is asked to approve what no start could take.
    if let Err(why) = names_a_pool_kept(held, &wanted) {
        return no(why);
    }
    // Heard from a pool, it waits for the person, as an open does: a name purlis would
    // not draw is refused first, so nothing the person could not start waits on them.
    if let Some(pool) = crate::runnerdispatches::held_from_a_pool(held, wanted.chat) {
        if let Err(why) = dispatchdecision::task_name(&wanted.name)
            .and_then(|_| would_start(held, &wanted).map(|_| ()))
        {
            return no(why);
        }
        return crate::runnerdispatches::hold(held, Some(&pool), wanted);
    }
    // **A chat's dispatch that moves work needs the person's Ask** (#4536, the person's
    // ruling of 2026-11-02): one that names a place to run other than where its target's
    // own levels put it waits for their Approve, whatever grant or persona covers it.
    // A pool for a task at the project's root can never start: said now, before anyone is
    // asked about it.
    if let (Some(purlis_core::machine::StartChoice::Pool(pool)), Ok(would)) =
        (&wanted.runs_on, would_start(held, &wanted))
        && would.workspace.is_none()
    {
        return no(format!(
            "a chat at the project's root runs on this machine, so it can't run on pool \
             {pool}. Nothing was started: dispatch it into a workspace with \
             --in workspace:<name>, or leave out --pool."
        ));
    }
    if moves_work(held, &wanted) {
        if let Err(why) = dispatchdecision::task_name(&wanted.name)
            .and_then(|_| would_start(held, &wanted).map(|_| ()))
        {
            return no(why);
        }
        // **A pool the person already let this chat, or its persona in this workspace, use**
        // (#9677) is not asked about again. Only where it runs is answered: the dispatch is
        // decided as any is, so its grant to the persona it names, a locked policy and an
        // unattended chat are asked as they were, and it keeps the place the chat named.
        if crate::runnerdispatches::pool_allowed(held, &wanted) {
            return task_dispatched(held, plane, &wanted, arrived);
        }
        return crate::runnerdispatches::hold(held, None, wanted);
    }
    // A place that is where the levels put it now is no choice of the chat's to keep: the
    // task follows the levels, so a change the person makes before it starts still holds.
    wanted.runs_on = None;
    task_dispatched(held, plane, &wanted, arrived)
}

/// Answers one ask on the hook socket of `held`'s plane.
///
/// `connection` is the listener's number for the connection the ask came on, which is what a
/// ticket is bound to.
pub fn answer(
    held: &Held,
    plane: &PlaneId,
    tickets: &Tickets,
    connection: u64,
    ask: Ask,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> Answer {
    let now = Instant::now();
    match ask {
        Ask::Ticket { chat } => {
            // Only for a chat this app is running. The ticket's chat is the one whose profile
            // the new chat inherits, so a number the app has no chat under has nothing to
            // inherit and nothing to mint for.
            if !is_open(held, chat) {
                return no(format!("chat {chat} is not one this app has open"));
            }
            // **A chat the person is stopping is still given a ticket** (D-T59-j9). Its one
            // last report is sent on one, by either report command (D-1448-4). What it may
            // not do is start a chat, and that is refused where the ticket is spent on an
            // open or a dispatch, which is where it is known what the ticket is for.
            match tickets.mint(chat, connection, now) {
                Ok(ticket) => Answer::Ticket { ticket },
                Err(why) => no(why),
            }
        }
        Ask::Open(open) => {
            // Spent FIRST, before anything below can refuse, so a request that is refused for
            // any reason has used its ticket up.
            if let Err(why) = tickets.spend(open.chat, connection, &open.ticket, now) {
                return no(why);
            }
            // **A handoff that asks for a report is retired** (#1471): no command of purlis's
            // sends one since `purlis handoff --report` sends a dispatch (#1515), and a line
            // that still does is refused, its ticket spent, naming the one route for work that
            // reports back. Nothing opens a handoff that owes a report.
            if open.older_report {
                return no(an_open_asking_a_report(&open));
            }
            // Decided as every dispatch is (#1444): started, held for the person, or refused.
            let wanted = Wanted::moved(&open);
            // **Heard from a pool, it waits for the person**, whatever the persona
            // (`crate::runnerdispatches`).
            if let Some(pool) = crate::runnerdispatches::held_from_a_pool(held, wanted.chat) {
                if let Err(why) = would_start(held, &wanted) {
                    return no(why);
                }
                return crate::runnerdispatches::hold(held, Some(&pool), wanted);
            }
            match dispatch_it(held, plane, &wanted, STARTING) {
                Ok(Dispatched::Started { it, note, .. }) => {
                    let chat = it.session;
                    arrived(*it);
                    Answer::Opened { chat, note }
                }
                Ok(Dispatched::Held {
                    from, to, waiting, ..
                }) => Answer::NeedsGrant {
                    from,
                    to,
                    waiting,
                    held_by: None,
                },
                // Waits on memory, as a task does (#1467): opened once memory frees.
                Ok(Dispatched::WaitsOnMemory { to }) => match waits_on_memory(held, &wanted) {
                    Ok(()) => Answer::WaitingOnMemory { to },
                    Err(why) => no(why),
                },
                // A handoff is the person's to read, and is never passed a start without the
                // sandbox, so it never waits on that question (#7612 part 2).
                Ok(Dispatched::WaitsOnThePerson { .. }) => no(
                    "purlis did not open the handoff: it waited on a question about the sandbox \
                     that a handoff is never asked. Hand it off again."
                        .to_owned(),
                ),
                // Nor does one wait for disk ([`LetThrough::to_wait`]).
                Ok(Dispatched::WaitsForDisk { .. }) => no(
                    "purlis did not open the handoff: it waited for disk, which a handoff never \
                     does. Hand it off again."
                        .to_owned(),
                ),
                Err(why) => no(why),
            }
        }
        Ask::Report(back) => {
            // Spent first, for the open's reason.
            if let Err(why) = tickets.spend(back.chat, connection, &back.ticket, now) {
                return no(why);
            }
            report_it(
                held,
                back.chat,
                &back.summary,
                back.task.as_ref(),
                Voice::Chat,
            )
            .unwrap_or_else(no)
        }
        Ask::Dispatch(dispatch) => {
            // Spent first, for the open's reason: one run of the command starts one chat.
            if let Err(why) = tickets.spend(dispatch.chat, connection, &dispatch.ticket, now) {
                return no(why);
            }
            // **Asked again, it starts once** (#8264, #7593): a start token answered before is
            // answered the same, and one still being started is waited on.
            let token = dispatch
                .start
                .as_deref()
                .filter(|token| purlis_core::dispatchstart::well_formed(token));
            let Some(token) = token else {
                return dispatch_asked(held, plane, &dispatch, arrived);
            };
            use purlis_core::dispatchstart::{A_START_IS_WAITED_ON_FOR, Begun};
            match held
                .starts()
                .begin(dispatch.chat, token, A_START_IS_WAITED_ON_FOR)
            {
                Begun::Known(answer) => asked_again(answer),
                Begun::StillStarting => no(STILL_STARTING.to_owned()),
                Begun::Fresh(starting) => {
                    let answer = dispatch_asked(held, plane, &dispatch, arrived);
                    let kept_for = kept_for_its_token(&answer);
                    starting.answered(answer.clone(), kept_for);
                    answer
                }
            }
        }
        // A brokered write, not a handoff: no ticket, because a record is the chat's own to
        // write and the line can only name the chat whose token it carries (#1332).
        Ask::SessionRecord(record) => crate::smartclose::record(held, &record),
        // Another brokered write: the project's own files, for the chat that asks (#1333).
        Ask::Write(write) => crate::brokered::write(held, &write),
        // A workspace the chat asks the person to remove (qw356): no ticket, for the record's
        // reason. The line names a workspace; the app removes nothing for it, and holds the
        // question for the person on the tab of the chat whose token the line carries.
        Ask::Removal(removal) => crate::removalasks::asked(held, &removal),
        // A merge the chat's hook held (R-114): no ticket, for the removal's reason. The app
        // merges nothing for it; it answers before it reads the forge, and holds the ask for
        // the person once it has.
        Ask::Merge(merge) => crate::mergeholds::asked(&held.weak(), &merge),
        // **The chat's quick questions** (#10617), answered by the core over what this window
        // knows of its chats: the same answers the project's home gives its own chats before they
        // reach here, so these are a runner's chats, one its home was not told of yet, and every
        // chat of a host too old to decide, or of none.
        // No ticket, for the record's reason: each reads this app's record of the chat whose token
        // the line carries, and what a line says of attendance can only lower that answer (T1-18,
        // R-109). A log line is refused for a chat this app has no open record of, a family or
        // rule purlis does not have, or a host that is no `host:port` (the re-review of #6992, S3).
        ask @ (Ask::Attendance(_)
        | Ask::Policy(_)
        | Ask::PolicyLog(_)
        | Ask::Prerequisites(_)
        | Ask::WhereWorking(_)
        | Ask::Chats(_)) => {
            let still_waits = || !held.hooks().asker_gone(connection);
            crate::homefacts::answer(held, plane, &ask, &still_waits)
                .unwrap_or_else(|| no(format!("chat {} is not one this app has open", ask.chat())))
        }
        // The ref tips a remote has, for the pre-push scan (#7302): asked by the app, outside the
        // chat's sandbox, on the route of the run of the chat whose token the line carries, and
        // only of a repository recorded for that run. Never a route or a chat the line names.
        Ask::RemoteRefs(asked) => remote_refs_answer(held, asked.chat, &asked.url),
        // What the chat says of a request's head (#10645): who says it is the chat whose token
        // the line carries, by the app's record of it, never by a word of the line.
        Ask::Vouch(asked) => vouch_answer(held, &asked),
        // Where a pool's link stands (#7865, ruling Q8): read from the links this window keeps,
        // typed words and numbers only. No ticket, for the record's reason: it reads.
        Ask::PoolStatus(asked) => pool_status_answer(held, &asked.pool),
        Ask::PoolStandings(_) => pool_standings_answer(held),
        // A brokered git action (#1335): no ticket, for the record's reason — the line names
        // only the chat whose token it carries, and what it asks is checked against the app's
        // record of that chat.
        Ask::Git(git) => crate::gitbroker::answer(held, &git),
        // A commit in the branch folder the asking chat stands in (#1055): no ticket, for the
        // record's reason. The line names a message and paths; the folder and the branch are
        // this app's record of the chat whose token it carries.
        Ask::Commit(commit) => crate::gitbroker::commit(held, &commit),
        // `purlis vault list` from a sandboxed chat (#1430): no ticket, because it changes
        // nothing, and whose vaults it lists is the app's record of the chat the token is for.
        Ask::Vaults { chat } => crate::vaults::list_for_chat(held, chat),
        // `purlis secret list <vault>` from a sandboxed chat (qw385): no ticket, for the
        // listing's reason. The project's listener answers it before this, with the window's
        // teller so a refusal raises the vault's Notice (`planes.rs`); here it is answered the
        // same way with the refusal noted for the Notice and told to nobody.
        Ask::Keys { chat, vault } => {
            crate::vaults::keys_for_chat(held, plane, &|_| {}, chat, &vault)
        }
        // A vault read a sandboxed chat made in its own process (#9897): one line in this app's
        // log, under its own record of the chat whose token the line carries, never a value. No
        // ticket, for the record's reason: it changes nothing but the log.
        Ask::VaultReadHere(read) => crate::vaults::read_here_for_chat(held, &read),
        // A runner's host answers this itself (#10429); this app ends nothing for want of memory.
        Ask::EndedForMemory(_) => Answer::EndedForMemory {
            told: Vec::new(),
            through: 0,
        },
        // A value a `purlis` command read in the asking chat (#9917): no ticket, as all it does is
        // have this app mask it. Never logged, and kept only as this app keeps what it reads.
        Ask::VaultValueRead(read) => crate::vaults::value_read_in_chat(held, &read),
        // A chat's Secret ask (#5072, ADR 0109): no ticket, for the listing's reason. It can
        // only ask: the vault is this app's record of the chat's persona unless the line names
        // one, which the broker authorises, and only the person, in the window, fills it.
        Ask::Secret(asked) => crate::secretasks::asked(held, &asked),
        // A proposed change (#1975): no ticket, for the removal's reason. The line names a file
        // and a change; the app writes nothing for it, and holds it for the person on the tab
        // of the chat whose token the line carries.
        Ask::Propose(proposal) => crate::proposals::asked(held, &proposal),
        // A report a chat drafted (#5694): no ticket, for the proposal's reason. Nothing is
        // sent for it; it is held for the person's Inbox, with their yes to Agent drafts.
        Ask::ReportDraft(draft) => crate::reportdrafts::asked(held, &draft),
        // A proposed value for a pool's limit (#4284): no ticket, for the removal's reason. The
        // app writes nothing for it, and holds it for the person.
        Ask::ProposeLimit(proposal) => crate::proposals::asked_limit(held, &proposal),
        Ask::ProposeSkillSet(proposal) => crate::proposals::asked_skills(held, &proposal),
        // A proposed pin (#5963): no ticket, for the removal's reason. The line names a folder;
        // the app pins nothing for it, and holds it for the person in the chat's workspace.
        Ask::ProposePin(proposal) => crate::pinproposals::asked(held, &proposal),
        // A prompt for the asking chat's router (SK-15c): no ticket, for the record's reason.
        // Its router and the skills its list leaves out are this app's record of the chat whose
        // token the line carries, never anything the line names.
        Ask::Prompt(asked) => Answer::Pointed {
            pointer: held.chats().pointed(asked.chat, &asked.prompt),
        },
        // An ask after a task this chat dispatched (#1441): no ticket, for the record's reason,
        // and whose task it names is the app's record of that chat.
        Ask::Task(asked) => crate::dispatched::answer(held, &asked, connection),
        // A browser tool's call (#2013): no ticket, for the record's reason. The line names a
        // browser of the chat whose token it carries, looked up among that chat's alone.
        Ask::Browse(browse) => crate::chatbrowsers::answered(held, &browse, connection),
        // The theme specimen (#2330): no ticket, for the record's reason. The line names a theme
        // by its id, an appearance and option values; where the chat works, and whose drafts are
        // its own, are this app's record of the chat whose token the line carries (#2536). The
        // picture is of the specimen's own sample content.
        Ask::ThemePreview(asks) => crate::specimen::answered(
            &|chat| chat_at(held, chat),
            // This machine's store as the app resolved it at startup, as a theme draft's ask
            // reads it: never looked up again here.
            held.config().map(std::path::Path::to_path_buf),
            crate::specimen::painter().as_deref(),
            &asks,
        ),
        // A theme draft (#2332): no ticket, for the record's reason. The line names a theme
        // folder; whose draft it is, and where that chat works, are this app's record of the
        // chat whose token it carries.
        Ask::ThemeDraft(draft) => crate::themedrafts::asked(held, &draft),
    }
}

/// Writes task `chat`'s report for it, with `outcome`, in the app's own voice: for a test that
/// stands in for a report, and that a stop refuses. Not in the app: a cancelled task's report
/// is written under its cancel's hold ([`report_for_held`]).
#[cfg(test)]
pub(crate) fn report_for(
    held: &Held,
    chat: u32,
    text: &str,
    outcome: purlis_core::handback::Outcome,
) -> Result<(), String> {
    let task = TaskReport {
        outcome,
        changed: None,
    };
    report_it(held, chat, text, Some(&task), Voice::Purlis).map(|_| ())
}

/// **Writes task `chat`'s report for it**, with `outcome`: the report of a cancelled task whose
/// chat sent none (#1441, #1459). The app's own sentence, delivered as any report is, under
/// the caller's hold of the lock a report is taken under: one the chat sent first is its one
/// report, and this is refused. Answers the asking chat to tell once that hold is let go
/// ([`after_a_report`]).
pub(crate) fn report_for_held(
    held: &Held,
    chat: u32,
    text: &str,
    outcome: purlis_core::handback::Outcome,
    _deciding: &Deciding<'_>,
) -> Result<Option<u32>, String> {
    let task = TaskReport {
        outcome,
        changed: None,
    };
    report_under(held, chat, text, Some(&task), false, ReadBefore::default()).map(|(_, tell)| tell)
}

/// What follows a report of task `chat` once the lock it was taken under is let go: the chat
/// that asked is woken, `tell` where it was told, and **the task's program is now to be
/// ended** (#1485).
pub(crate) fn after_a_report(held: &Held, chat: u32, tell: Option<u32>) {
    // What it committed on a runner comes home now, and not as its chat is closed (#9796).
    held.chats().bring_home_soon(chat);
    if let Some(asker) = tell {
        // Typed the line where it takes one. Where it does not, and this was the last task
        // it waited on, its held end of turn is the person's from here (#1491).
        crate::dispatched::told_or_settled(held, asker);
    } else if let Some(from) = held.chats().handed_from(chat) {
        // Its report reached no chat, and it owes none now: whoever waited on it waits no
        // more.
        crate::dispatched::settle_above(held, from.chat);
    }
    // The files it changed are read now, with the lock let go and its folder as it left it
    // (#1457): after the report is kept, so a slow read holds up nobody's report.
    crate::dispatches::files_changed(held, chat);
    // **Delivered, and only then is the task's program to be ended** (#1485): the report is
    // kept for the chat that asked and its record says sent, both under the lock just let go.
    // The end takes that lock again as a close does, so the exit it causes finds nothing
    // owed ([`its_program_ended`]) and marks nothing failed.
    crate::dispatched::delivered(held, chat);
}

/// What an open that still asks for a report (an older command line's `--report`) is refused
/// with (#1471): work that needs an answer is a task, and the command that sends one into the
/// workspace it named, **to the persona it named** (none for the chat's own). Where the older
/// line was to create that workspace, the refusal names the command that creates it first: a
/// dispatch into a workspace that is not there yet is refused before it would say so.
fn an_open_asking_a_report(open: &OpenChat) -> String {
    let one = purlis_core::personas::one_line;
    let workspace = one(&open.workspace);
    // A name the line sent that is no persona's name is not echoed as one: the placeholder
    // stands in for it, as it did before.
    let to = match open.persona.as_deref().map(str::trim) {
        None | Some("") => String::new(),
        Some(persona) if purlis_core::personas::valid_name(persona) => format!(" --to {persona}"),
        Some(_) => " --to <persona>".to_owned(),
    };
    let dispatch = format!("purlis dispatch --name \"<task>\"{to} --in workspace:{workspace}");
    match open.create_vision {
        Some(_) => format!(
            "a handoff asks for no report, so nothing was opened and workspace '{workspace}' \
             was not created. Work this chat needs an answer from is a task, sent into a \
             workspace that exists: create it first with purlis workspace create {workspace} \
             --vision \"<the goal>\", then {dispatch}"
        ),
        None => format!(
            "a handoff asks for no report, so nothing was opened. Work this chat needs an \
             answer from is a task: {dispatch}"
        ),
    }
}

/// Whose words a report is: the chat's own, or purlis's, written in its place.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Voice {
    Chat,
    /// **purlis writing in a task's place never takes a stop's last words** (#1488): those
    /// are the one report a stopped chat itself may send. And while the person is stopping
    /// the task nothing is written for it at all: the stop tells the chat that asked.
    Purlis,
}

/// Hands `summary` back from `chat` to the chat whose handoff opened it, or says why not
/// (charter-app#259).
///
/// **The recipient is the app's record, never the request.** `chat` is the one this ticket was
/// minted for, and the chat its report goes to is the parent the app wrote into that chat's own
/// record when it opened it ([`HandedFrom`]). Nothing the reporting chat says can point it
/// anywhere else.
///
/// **A report goes to the chat that asked, and not to the person** (#1448), a handoff's and a
/// task's alike. While that chat is open the report is left for its next turn ([`deliver`])
/// and raises no needs-you item, on either chat: the asking chat reads it, and the chat that
/// wrote it now waits on that chat. When the asking chat has gone the report has nowhere to
/// go, and that is a needs-you item on the chat that wrote it; the report is kept for the
/// workspace, where the next chat to start reads it.
///
/// **A chat the person is stopping may send one last report whatever it owed** (#1448): its
/// stop asked for it ([`crate::stopping`]). It is taken in one call, and given back if the
/// report is then refused or cannot be kept, so one last turn is one report. That turn is the
/// only report a handed-off chat sends: a handoff owes none (#1471), and its stop's report is
/// delivered as its words alone, with no outcome of a task's.
///
/// **Every report is sent by `purlis dispatch report`**, with how the work ended (#1471). A
/// line without that part, which only an older `purlis handoff report` wrote, is refused with
/// the command that sends it.
///
/// **A task's report** (#1436) is the same report with three more parts: its outcome and what
/// changed, which the persona chat says, and its session record's path, which is this app's
/// own record of what it wrote for that chat and never a path the chat named.
fn report_it(
    held: &Held,
    chat: u32,
    summary: &str,
    task: Option<&TaskReport>,
    voice: Voice,
) -> Result<Answer, String> {
    settled_at_home(held, chat);
    // Read before the lock, since it runs git (#9796). A branch of its own is a task's alone.
    let home = task.and_then(|_| crate::dispatches::home_of(held, chat));
    // And this asks the forge (#10659): only for a report that may start the task waiting.
    let found = task
        .filter(|_| voice == Voice::Chat)
        .and_then(|said| crate::waitstarts::read(held, chat, said));
    // From "is one owed" to "one was sent" under one lock, so two reports in flight are one
    // report and one refusal, and a restart of the chat that asked lands on one side of it.
    let deciding = held.chats().deciding();
    // Asked under the lock a stop is recorded under, so it is one or the other.
    if voice == Voice::Purlis && held.stopping().is_stopping(chat) {
        let how = match held.stopping().limit_of(chat) {
            // purlis's stop at a limit says so, never "by the person" (#1512).
            Some(reached) => purlis_core::dispatched::being_stopped_as(reached),
            None => "being stopped by the person".to_owned(),
        };
        return Err(format!(
            "chat {chat} is {how}, and its stop tells the chat that asked"
        ));
    }
    // The one report a stop asks for, tested and taken in one call.
    let last_words = voice == Voice::Chat && held.stopping().take_last_report(chat);
    let known = ReadBefore { home, found };
    let said = report_under(held, chat, summary, task, last_words, known);
    if said.is_err() && last_words {
        held.stopping().give_back_last_report(chat);
    }
    // The lock is let go before anything is typed: a program that has stopped reading its
    // terminal must not hold up every dispatch and report in the project (#1441).
    drop(deciding);
    let (answer, tell) = said?;
    after_a_report(held, chat, tell);
    Ok(answer)
}

/// What [`report_it`] reads of a task before its lock.
#[derive(Default)]
struct ReadBefore {
    /// Where its last commit is, of a task on a runner ([`crate::dispatches::home_of`]).
    home: Option<purlis_core::handback::Home>,
    /// The open request it may start to wait on ([`crate::waitstarts::read`]).
    found: Option<crate::waitstarts::Found>,
}

/// [`report_it`], under its lock. `asked_for_it` says this is the one report its stop, or its
/// cancel, asked for; `known` is what was read before it. Answers, beside the answer, the asking
/// chat to tell that a task's report landed, once the lock is let go.
fn report_under(
    held: &Held,
    chat: u32,
    summary: &str,
    task: Option<&TaskReport>,
    asked_for_it: bool,
    ReadBefore { home, found }: ReadBefore,
) -> Result<(Answer, Option<u32>), String> {
    let from = held.chats().handed_from(chat).ok_or_else(|| {
        // A chat reopened from a finished task is an ordinary chat (#1485, V100-8): the task
        // it was has reported, and nothing it says now is a report to anyone.
        if let Some(was) = crate::finished::reopened_from(held, chat) {
            return purlis_core::dispatched::reopened_reports_nothing(&was);
        }
        format!(
            "chat {chat} was not started by a dispatch, so there is no chat waiting on a report \
             from it"
        )
    })?;
    // Whether it is taken, and all it comes to, is the core's rule (#2226), from this app's record
    // of the chat. **The branch a worktree task worked on is this app's record of what it cut**
    // (#1453), read from the dispatch's own record and never from the line.
    let mut at = standing(held, chat, &from);
    at.stop.asked_for_it = asked_for_it;
    at.known.branch = at
        .known
        .branch
        .map(|branch| purlis_core::handback::Branch { home, ..branch });
    let start = found
        .as_ref()
        .and_then(|found| crate::waitstarts::decided(held, chat, &from, found));
    let word = Word::Report {
        summary,
        said: task,
        below: held.stopping().ended_below(chat),
        starts: match &start {
            Some(crate::waitstarts::Start::Waits(request)) => Some(*request),
            _ => None,
        },
    };
    let Some(comes) = comes::comes_to(at, word)? else {
        return Err(format!("chat {chat} has nothing to report"));
    };
    let delivered = delivered_and_settled(held, chat, &from, &comes)?;
    if let (Some(found), Some(crate::waitstarts::Start::Ends(why))) = (&found, start) {
        crate::waitstarts::told_why(held, found, *why);
    }
    // **Whether its program is now to be ended is the ledger's own word**, set as the report
    // was delivered (#1485): from what this app holds of that delivery, never from a record on
    // disk. A task whose asking chat has gone ends at its report too (#1510, V100-64).
    let ends = held.tasks().ledger().ending(chat);
    show(held, chat, comes.shown(ends), &delivered.to);
    // **The chat is told its program will be ended only where it will be** (#1485). Never a
    // handoff's chat, a blocked task or one the person started.
    Ok((comes.answer(delivered.to, ends), comes.tells))
}

/// How chat `chat`, dispatched as `from`, stands, by what this app holds of it: what the core's
/// one answer ([`comes::comes_to`]) is given, under the lock a report is taken under.
fn standing<'a>(held: &Held, chat: u32, from: &'a HandedFrom) -> Standing<'a> {
    use purlis_core::{handback, taskreport};

    Standing {
        from,
        asker_reads: asker_reads(held, from),
        stop: taskreport::Stop {
            stopping: held.stopping().is_stopping(chat),
            asked_for_it: false,
            cancelling: held.stopping().is_cancelling(chat),
        },
        limit: held.stopping().limit_of(chat),
        known: taskreport::Known {
            cancelled: crate::dispatched::was_cancelled(held, chat),
            record: crate::restored::its_session_record(held, chat)
                .and_then(|path| handback::record_path(&path)),
            stepped_in: crate::dispatched::stepped_in(held, chat),
            came_out_blocked: crate::waitstarts::came_out_blocked(held, chat, from),
            branch: crate::dispatches::branch_of(held, chat),
        },
    }
}

/// **Whether the chat that asked, by `from`, will read what is left for it**: its tab is open AND
/// its program is still running. One that has ended will never fire the prompt its report waits
/// for.
fn asker_reads(held: &Held, from: &HandedFrom) -> bool {
    held.chats()
        .open_now()
        .iter()
        .any(|open| open.session == from.chat)
        && !matches!(
            held.board().glance(from.chat).state,
            purlis_core::state::State::Done | purlis_core::state::State::Failed
        )
}

/// **Carries out what a word of chat `chat` comes to**: what it says is left for the chat that
/// asked, and only once that is kept is the chat's debt settled and its record ended. Nothing is
/// settled by one that could not be kept.
fn delivered_and_settled(
    held: &Held,
    chat: u32,
    from: &HandedFrom,
    comes: &Comes,
) -> Result<Delivered, String> {
    let delivered = match &comes.says {
        Some(says) => deliver(held, chat, from, says)?,
        None => Delivered {
            to: from.name.clone(),
            file: None,
        },
    };
    if let Some(owes) = comes.owes {
        held.chats().owes(chat, owes);
    }
    let Some(record) = &comes.record else {
        return Ok(delivered);
    };
    let (outcome, text) = (record.outcome, record.text.as_str());
    let changed = record.changed.as_deref();
    match record.lands {
        Lands::WhileItWaits => {
            crate::dispatches::reported_while_waiting(held, chat, outcome, text, changed);
        }
        Lands::OnceMore => {
            let taken_over = crate::dispatches::reported_again(held, chat, outcome, text, changed);
            // **A task the person took up again is still not ended by purlis** (#1485): their
            // key stood its end down for good, and this report does not bring one back.
            if taken_over {
                held.tasks().ledger().end_stood_down(chat);
            }
        }
        Lands::AsItsEnd => {
            let (by, way) = (record.by, record.way);
            crate::dispatches::reported(held, chat, outcome, text, changed, by, way);
        }
    }
    Ok(delivered)
}

/// Shows chat `chat` as its delivered report leaves it; the chat that asked is shown as `asker`.
fn show(held: &Held, chat: u32, shown: Shown, asker: &str) {
    match shown {
        Shown::Reported => held.board().reported_to_its_asker(chat),
        // Nowhere to go, and the chat that wrote it stays open: the person is told there. So
        // is the report of a task the person started whose tab chat is gone (D-1443-9), and a
        // blocked one whose asking chat has gone.
        Shown::NeedsThePerson => held.needs_the_person(
            chat,
            purlis_core::state::Need::ReportUndelivered {
                asker: asker.to_owned(),
            },
        ),
        Shown::AsItWas => {}
    }
}

/// Where [`deliver`] left what a chat said.
pub(crate) struct Delivered {
    /// The chat that asked, as the person sees it.
    pub to: String,
    /// The file it waits in, for that chat or for the place; none where it was left nowhere.
    pub file: Option<std::path::PathBuf>,
}

/// **The one delivery from a chat to the chat that started it** (charter-app#259, #1448):
/// what the core's answer `says` of `chat`, to the chat `from` names. A report travels by it,
/// whoever wrote it — the chat itself ([`report_it`]) or the app in its place ([`unreported`]) —
/// and so does purlis's own word that the person stopped the chat (`says.stopped`,
/// [`crate::stopping`]), which carries no words of the chat's and is marked so nothing a chat reports can pass for it.
///
/// Nothing is typed into the asking chat. While it is open and its program runs, what is
/// delivered is left in the plane for its next `UserPromptSubmit` hook to hand its turn as
/// context (`purlis_core::handback`), and its row says who reported back, or who was stopped.
/// When it has gone, it is kept for the workspace it asked from, and the next chat to start there
/// reads it. No needs-you item is raised here, for a handoff or a task (#1448).
pub(crate) fn deliver(
    held: &Held,
    chat: u32,
    from: &HandedFrom,
    says: &Says,
) -> Result<Delivered, String> {
    use purlis_core::handback::{self, For};
    use purlis_core::taskreport;

    let parent_open = says.goes == Goes::ToTheAsker;
    let chats = held.chats().open_now();
    let child = chats
        .iter()
        .find(|open| open.session == chat)
        .ok_or_else(|| format!("chat {chat} is not one this app has open"))?;
    let child_name = held
        .chats()
        .shown_name(chat)
        .unwrap_or_else(|| child.name.clone());
    let to = if parent_open {
        held.chats()
            .shown_name(from.chat)
            .unwrap_or_else(|| from.name.clone())
    } else {
        from.name.clone()
    };
    // By the router's record of where the reporting chat runs, whoever's line is heard now.
    let pool = held.chats().pool_of(chat);
    let sender = taskreport::Sender {
        name: &child_name,
        pool: pool.as_deref(),
        workspace: child
            .cwd
            .as_deref()
            .and_then(|cwd| workspace_of(held.root(), cwd))
            .map(Place::Workspace),
    };
    let report = taskreport::written(
        from,
        sender,
        &to,
        says.summary.clone(),
        says.task.clone(),
        says.stopped.clone(),
    );
    let whose = match says.goes {
        Goes::ToTheAsker => For::Chat(from.chat),
        Goes::ToItsWorkspace => For::Place(&from.workspace),
        // It stays with the persona chat, and that chat is marked as needing the person.
        Goes::ToThePerson => {
            return Ok(Delivered { to, file: None });
        }
    };
    // The chat that asked reads it also where it is gone now and comes back.
    held.chats()
        .hands_words_to(chat, from.chat, from.id.as_deref());
    // One sent again, where its home left it and stopped before the record said so, takes that
    // one's place (#2226).
    let settlement = crate::dispatches::chat_ref(held, chat)
        .and_then(|me| purlis_core::dispatchrecord::latest_for(held.root(), &me))
        .map(|record| purlis_core::dispatchrecord::settlement_of(&record));
    let id = held.chats().id_of(chat);
    let by = id.as_deref();
    let kept = match settlement {
        Some(it) => handback::leave_settling(held.root(), whose, &report, by, &it),
        None => handback::leave_of(held.root(), whose, &report, by),
    }
    .map_err(|why| format!("the report could not be kept ({why})"))?;
    // **Kept for a workspace because the chat that asked has gone**: a task's record says so,
    // and the report is handed to that chat if the person reopens it (#1513, V100-64).
    if !parent_open && from.mode == Mode::Task {
        crate::restored::kept_for_its_asker(held, chat, &kept, says.again);
    }
    // A command waiting on this task has its report now (#1441); the asking chat is told it
    // landed once the lock is let go, by whoever holds it ([`report_it`], and the end of a
    // program). Only a file left for the chat itself is one a
    // wait may take back: one kept for a workspace is the next chat's there.
    if from.mode == Mode::Task {
        if says.waits {
            let file = parent_open.then(|| kept.clone());
            crate::dispatched::reported_while_waiting(held, chat, from.chat, report.clone(), file);
        } else if parent_open {
            crate::dispatched::reported(held, chat, from.chat, report.clone(), Some(kept.clone()));
        } else {
            // **And it ends at its report, as every other task does** (#1510, V100-64): the
            // report is on its dispatch record, where the person reads it.
            crate::dispatched::reported_with_its_asker_gone(held, chat, from.chat, report.clone());
        }
    }
    if parent_open {
        // **A task that came to nothing is a needs-you item on the chat that asked** (#1491,
        // V100-15): it failed, was blocked, or ended without a report. One that finished as
        // done or cancelled changes that chat's count and no more. **And so does one the
        // person stopped, whatever its one short report says of itself** (#1488): the stop's
        // own line asks it to say what is left undone, so "blocked" is the ordinary answer,
        // and the person who stopped it is not then flagged for a failure.
        // A task's later report (#1768) takes the item its blocked report raised: what it says
        // now is the word on it, and one blocked again raises it afresh.
        if says.again
            && let Some((id, _)) = crate::finished::task_record(held, chat)
        {
            held.task_failure_cleared(from.chat, &id);
        }
        if let Some(flag) = &says.flags {
            held.task_failed(from.chat, named(held, chat, flag));
        }
        if says.stopped.is_some() {
            held.stopped_below(from.chat, &child_name);
        } else {
            held.reported_back(from.chat, &child_name);
        }
    }
    Ok(Delivered {
        to,
        file: Some(kept),
    })
}

/// What the chat that asked is flagged for of task `chat`, by `flag`, named as its finished row
/// will name it (`crate::finished::task_name`), so the item leads to that row and is cleared with
/// it.
fn named(held: &Held, chat: u32, flag: &Flag) -> purlis_core::state::FailedTask {
    // Named, and told apart from every other failure, by its dispatch record: its finished
    // row carries the same id. A task with no record is named by its chat.
    let (id, name) = crate::finished::task_record(held, chat).unwrap_or_else(|| {
        (
            format!("chat-{chat}"),
            held.chats()
                .shown_name(chat)
                .unwrap_or_else(|| chat.to_string()),
        )
    });
    flag.named(&id, &name, chat)
}

/// The hold [`crate::chats::Chats::deciding`] gives: proof, to the functions below, that the
/// caller is the one deciding. They read and then write the chats' records, and none of them
/// takes the lock itself, so one hold covers a whole close.
pub type Deciding<'a> = std::sync::MutexGuard<'a, ()>;

/// **A persona chat whose program ended without a report is reported for** (#1443): chat
/// `chat` still owed its asking chat a task's report, and its program ended on its own. The
/// app says `failed: ended without a report` in its place, with the path of the session record
/// it wrote for that chat where it wrote one.
///
/// **Once, by nobody's word but the app's, and final** (D-1443-10). Under the caller's hold
/// of the lock a report is taken under, so the program's end, a close of its tab and the
/// chat's own report are one report between them. The record is marked only once the report
/// is kept: one that could not be written is still owed. It goes where that chat's own report
/// would have gone ([`deliver`]).
///
/// **Only for a program that ended on its own.** Not at a quit, not as the project is let go
/// of, not when every agent is stopped and not for a chat started again in its own place:
/// those chats are kept, and report when they run again. And not for a chat the person closed
/// or stopped: that is [`operator_stopped`]'s to say.
pub fn unreported(held: &Held, chat: u32, _deciding: &Deciding<'_>) {
    let sessions = held.chats().sessions();
    let text = purlis_core::taskreport::ended_saying(
        sessions.lost_with_its_runner(chat),
        sessions.lost_left_behind(chat).is_some(),
    );
    unreported_as(held, chat, text);
}

/// [`unreported`], in `text`: [`handback::UNREPORTED`], or the words for its runner gone for good
/// (#4420) or left behind on another engine (#8473).
///
/// [`handback::UNREPORTED`]: purlis_core::handback::UNREPORTED
fn unreported_as(held: &Held, chat: u32, text: &'static str) {
    let Some(from) = held.chats().owed_task_report(chat) else {
        return;
    };
    let settled = settled_by_its_host(held, chat);
    if let Some(settled) = settled
        .as_ref()
        .filter(|one| purlis_core::taskreport::told_by_its_host(one))
    {
        told_already(held, chat, &from, settled);
        return;
    }
    let was_owed = settled.is_some_and(|one| one.undelivered.is_some());
    // What the app says in a chat's place names the branch it cut for it, as that chat's own
    // report would have (#1453): the work on it is still there to find.
    let mut at = standing(held, chat, &from);
    // A cancel was asked about before the lock was waited for ([`ended_owing`]).
    at.stop.cancelling = false;
    let Ok(Some(comes)) = comes::comes_to(at, Word::Ended { text }) else {
        return;
    };
    match delivered_and_settled(held, chat, &from, &comes) {
        Ok(delivered) => {
            // Left first, then claimed, as every late hand-over is. **Only now that the record has
            // ended**, by this window or by its host: a host that was still settling this end as
            // the window linked can mark it owed up to here.
            let says = comes.says.as_ref();
            let reached = says.is_some_and(|says| says.goes == Goes::ToTheAsker);
            if let Some(left) = delivered.file.filter(|_| reached) {
                owed_no_more(held, chat, was_owed, &left);
            }
            tracing::info!(
                "purlis: chat {chat} {text}, so '{}' is told{}",
                delivered.to,
                says.and_then(|says| says.kept_for.as_ref())
                    .map(|place| format!(" (kept for {place}: that chat is gone)"))
                    .unwrap_or_default()
            );
        }
        Err(why) => tracing::warn!(
            "purlis: chat {chat} {text}, and its asking chat could not be told yet ({why})"
        ),
    }
}

/// **The chats that asked for what their home settled while no window was there have read it**, or will
/// as they come back: each was handed words of the task's (ADR 0138). Read from the dispatches'
/// records, so of a task that is not open here too. Asked once the home has said which chats read a
/// value this window does not mask, and before the wait for that ends and [`settled_at_home`] takes a
/// record's word off.
pub(crate) fn handed_over_at_home(held: &Held) {
    use purlis_core::handback::Whose;
    let mut left: Vec<_> = purlis_core::dispatchrecord::list(held.root())
        .into_iter()
        .filter(|record| record.settled_at_home.is_some())
        .filter_map(|record| {
            let asker = its_asker(held, &record)?;
            let whose = record.worker.chat.id.map_or(Whose::NotKnown, Whose::Chat);
            Some((whose, asker))
        })
        .collect();
    // A chat that had one task's words may have reported in turn, whichever record comes first.
    loop {
        let before = (left.len(), held.chats().marked_next());
        left.retain(|(whose, (asker, id))| {
            let chats = held.chats();
            !chats.is_handed_a_kept_report(whose, *asker, id.as_deref())
        });
        if (left.len(), held.chats().marked_next()) == before {
            return;
        }
    }
}

/// The chat that asked for `record`'s task, by its number and its lasting id. Where the record has no id
/// of it, its number alone does not say which it is, as another chat may have that number now: then the
/// open task's own word on who asked, of a chat that is open, and none otherwise.
fn its_asker(
    held: &Held,
    record: &purlis_core::dispatchrecord::Record,
) -> Option<(u32, Option<String>)> {
    let asker = &record.asker.chat;
    if asker.id.is_some() {
        return Some((asker.chat, asker.id.clone()));
    }
    let chats = held.chats();
    let task = chats.session_of_id(record.worker.chat.id.as_deref()?)?;
    let from = chats.handed_from(task)?;
    chats
        .workspace_of(from.chat)
        .is_some()
        .then_some((from.chat, from.id))
}

/// **Takes over what task `chat`'s home settled while no window was there** (#2226), if it did:
/// what follows a report follows it now, as it does one taken here ([`after_a_report`]). Asked
/// before anything of the task is decided here, and as its home says so ([`crate::homefacts`]):
/// from the moment a window holds the project its home settles nothing more.
pub(crate) fn settled_at_home(held: &Held, chat: u32) {
    let taken = {
        let _deciding = held.chats().deciding();
        taken_over(held, chat)
    };
    if let Some(tell) = taken {
        after_a_report(held, chat, tell);
    }
}

/// [`settled_at_home`], under the caller's hold of the lock a report is taken under. The asking
/// chat to tell, where one was settled. **Whose task it is is this app's record**, and the
/// dispatch's says only that its report was settled.
fn taken_over(held: &Held, chat: u32) -> Option<Option<u32>> {
    use purlis_core::dispatchrecord;

    let from = held.chats().handed_from(chat)?;
    if from.mode != Mode::Task {
        return None;
    }
    let me = crate::dispatches::chat_ref(held, chat)?;
    let record = dispatchrecord::latest_for(held.root(), &me)?;
    let settled = record.settled_at_home.as_ref()?;
    held.chats()
        .hands_words_to(chat, from.chat, from.id.as_deref());
    // Read as it was settled, or handed since to the chat that asked, as that one came back: one
    // the person started is kept for no workspace, so nothing hands it over later.
    let reached = !settled.unread || (record.undelivered.is_none() && !from.by_person);
    held.chats().owes(chat, settled.owes);
    if let Err(why) = dispatchrecord::settlement_known(held.root(), &record.id, &settled.id) {
        tracing::warn!("purlis: a report settled at home still says so ({why})");
    }
    // A waiting task goes on waiting, and its report was no end of it.
    let waits = settled.owes.request().is_some();
    let report = if waits {
        purlis_core::dispatchrestart::last_while_waiting(held.root(), &record)
    } else {
        purlis_core::dispatchrestart::report_of(held.root(), &record)
    };
    if let Some(report) = report {
        if reached {
            held.reported_back(from.chat, &report.from);
            if let Some(flag) = report
                .task
                .as_ref()
                .and_then(|task| Flag::of(task, &report.summary))
            {
                held.task_failed(from.chat, named(held, chat, &flag));
            }
        }
        // It was left for its asker already, so there is no file here for a wait to take back.
        if waits {
            crate::dispatched::reported_while_waiting(held, chat, from.chat, report, None);
        } else {
            crate::dispatched::reported_with_its_asker_gone(held, chat, from.chat, report);
        }
    }
    // As one taken here: a report no chat reads is the person's to read, unless its task ends.
    let shown = if !reached && !held.tasks().ledger().ending(chat) {
        Shown::NeedsThePerson
    } else {
        Shown::Reported
    };
    show(held, chat, shown, &from.name);
    held.rows_changed();
    Some(reached.then_some(from.chat))
}

/// **The dispatch of task `chat`, where its session host ended it as unreported** (#2226): its
/// program ended while no window held the project (`dispatchrecord::ended_unwatched`), and this
/// window, which still holds the report as owed, is now told of that same end.
fn settled_by_its_host(held: &Held, chat: u32) -> Option<purlis_core::dispatchrecord::Record> {
    let me = crate::dispatches::chat_ref(held, chat)?;
    purlis_core::dispatchrecord::latest_for(held.root(), &me)
        .filter(purlis_core::taskreport::settled_by_its_host)
}

/// **Task `chat`'s report was left in `left` for the chat that asked**: its ended dispatch owes it
/// no more, and a copy kept for the workspace goes. `was_owed` says the record owed it before it
/// was left: one that owes none now was handed over by another meanwhile, and `left` is taken back
/// ([`purlis_core::dispatchrestart::hand_to`] does the same).
fn owed_no_more(held: &Held, chat: u32, was_owed: bool, left: &std::path::Path) {
    use purlis_core::{dispatchrecord, handback};

    let Some(record) = crate::dispatches::chat_ref(held, chat)
        .and_then(|me| dispatchrecord::latest_for(held.root(), &me))
    else {
        return;
    };
    if !was_owed && record.undelivered.is_none() {
        return;
    }
    match dispatchrecord::delivered_late(held.root(), &record.id) {
        Ok(Some(owed)) => {
            if let Some(name) = owed.kept {
                handback::withdraw(held.root(), &name);
            }
        }
        Ok(None) => handback::took(held.root(), left),
        Err(why) => tracing::warn!("purlis: a report handed over is still marked owed ({why})"),
    }
}

/// **The chat that asked was handed its host's word already**, as it came back
/// ([`crate::restored`]): nothing is left for it a second time. What it waits on, and what the
/// person is shown, move as they do for any task that ended without its report, and **while that
/// word still waits for its next turn it is told so**, as of any report.
fn told_already(
    held: &Held,
    chat: u32,
    from: &HandedFrom,
    settled: &purlis_core::dispatchrecord::Record,
) {
    held.chats().owes(chat, Owed::Failed);
    if let Some(report) = purlis_core::dispatchrestart::report_of(held.root(), settled) {
        let asker = match held.tasks().still_handed_over(&settled.id) {
            // Its file is recorded, so a wait that answers with the report takes it back.
            Some((asker, file)) => {
                crate::dispatched::reported(held, chat, asker, report.clone(), Some(file));
                held.reported_back(asker, &report.from);
                asker
            }
            // A turn read it already: there is no file for a wait to take back, and no news.
            None => {
                let asker = from.chat;
                crate::dispatched::reported_with_its_asker_gone(held, chat, asker, report.clone());
                asker
            }
        };
        if held.chats().recorded_chat(asker).is_some()
            && let Some(flag) = report
                .task
                .as_ref()
                .and_then(|task| Flag::of(task, &report.summary))
        {
            held.task_failed(asker, named(held, chat, &flag));
        }
    }
    held.rows_changed();
}

/// **A report purlis made from its last message** (#1981): task `chat` ended a turn without its
/// report, was asked for it once in purlis's line, and ended the turn that line started without
/// one too. What it last said, `last` (masked and made a report's text already,
/// `handback::last_message_summary`), goes to the chat that asked in its place, under purlis's
/// heading that names it as that and quotes it as data, and the person is shown it on the chat
/// that asked.
///
/// **It settles nothing for good.** The task is left owing one more report (`Owed::Again`,
/// #1768): a report of its own later reaches the chat that asked too, and takes this one's
/// place on its record. Nor is its program ended: a task purlis reported for in its place is
/// not one to end (`dispatched::ends_its_task`).
///
/// Under the lock a report is taken under, so the task's own report and this are one or the
/// other: one that landed first leaves nothing owed here. Not while the person is stopping it
/// or its asking chat is cancelling it: each asks for its report itself.
pub fn made_from_last_message(held: &Held, chat: u32, last: Option<&str>) {
    use purlis_core::handback;

    settled_at_home(held, chat);
    let deciding = held.chats().deciding();
    let Some(from) = held.chats().handed_from(chat) else {
        return;
    };
    let word = Word::LastMessage {
        last,
        // A report of a fix it was told while it waits on its request (#10641).
        of_a_fix: held.tasks().ledger().owes_for_a_fix(chat, &from, true),
    };
    let Ok(Some(comes)) = comes::comes_to(standing(held, chat, &from), word) else {
        return;
    };
    match delivered_and_settled(held, chat, &from, &comes) {
        Ok(delivered) => {
            // purlis ends no task it reported for in its place.
            show(held, chat, comes.shown(false), &delivered.to);
            tracing::info!(
                "purlis: chat {chat} ended its turns without a report, so '{}' is sent {}",
                delivered.to,
                handback::LAST_MESSAGE
            );
        }
        Err(why) => tracing::warn!(
            "purlis: chat {chat} ended its turns without a report, and {} could not be sent \
             yet ({why})",
            handback::LAST_MESSAGE
        ),
    }
    // Typed only once the lock is let go, as a chat's own report is (#1441).
    drop(deciding);
    crate::dispatched::told_or_settled(held, from.chat);
}

/// **The operator stopped chat `chat`**: the one word for it, to the chat that asked, and the
/// one place it is written (D-T59-j3). Stop on the chat or on one above it
/// ([`crate::stopping`]), "Stop them" as the person closes the chat that asked, and the Close
/// of a task that had not reported all end here.
///
/// The chat that asked is told when `tell`, in purlis's own marked word
/// (`purlis_core::handback::Stopped`), which says whether the chat `wrote` a last report,
/// whose task it was and where its session record is. It travels the road a report does
/// ([`deliver`]) and is none: nothing in it is a chat's words. **A task that still owed its
/// report is settled by it**, for good, as one that ended on its own is ([`unreported`]): the
/// close that follows says nothing a second time, and its dispatch's record ends as stopped.
/// Not told (`tell` is false: the chat that asked is ending in the same stop), it is settled
/// all the same, so no word goes on to a workspace for nobody.
///
/// **A task is told of in one of two words** (#1488, V100-6). One that sent the report its
/// stop took (`wrote`) was told of as it reported, as **stopped by the person**, in a word
/// that carries that report ([`report_under`]): nothing is left to say here. One that sent
/// none is **closed by the person**, and that word is written here: Close now, the tab's
/// Close on a task that had not reported, and a stop that got no report in the time it had.
/// `below` names the tasks ended with it, below it. **A task whose report was settled before
/// the person ended it is told of no more**: it had ended by itself, and the chat that asked
/// already knows how.
///
/// Under the caller's hold of the lock a report is taken under.
pub(crate) fn operator_stopped(
    held: &Held,
    chat: u32,
    wrote: bool,
    tell: bool,
    below: Vec<String>,
    _deciding: &Deciding<'_>,
) {
    let Some(from) = held.chats().handed_from(chat) else {
        return;
    };
    // Settled already, there is nothing to say: the core's rule. By its home too, with no window
    // there.
    let from = match taken_over(held, chat) {
        Some(_) => held.chats().handed_from(chat).unwrap_or(from),
        None => from,
    };
    let word = Word::Stopped { wrote, tell, below };
    let Ok(Some(comes)) = comes::comes_to(standing(held, chat, &from), word) else {
        return;
    };
    if let Err(why) = delivered_and_settled(held, chat, &from, &comes) {
        // Still owed where it was: the chat's close tries once more.
        tracing::warn!(
            "purlis: chat {chat} was stopped, and the chat that asked could not be told \
             yet ({why})"
        );
        return;
    }
    // Stopped, it owes nothing more: the chat that asked and every chat above it may have
    // held an end of turn for it (#1491). Read only: this is under the deciding lock.
    crate::dispatched::settle_above(held, from.chat);
}

/// **A persona chat's program ended on its own** (#1443): [`unreported`], called as the
/// operating system says the process is gone. That is
/// the bound on how long an asking chat can wait on a task that died.
///
/// It waits for the deciding lock only while the chat still owes a report. A close holds that
/// lock while it ends the chat's program, and has settled what the chat owed before it does;
/// so the end of a program that a close is ending finds nothing owed and returns at once,
/// and never waits on the close that is waiting on it.
pub fn its_program_ended(held: &Held, chat: u32) {
    ended_owing(held, chat, None);
}

/// **The runner of chat `chat`, whose program ended earlier, went for good** (#4421): the caller
/// knows that itself, and the host that marked it may be let go of by now.
pub fn its_runner_went(held: &Held, chat: u32) {
    ended_owing(
        held,
        chat,
        Some(purlis_core::handback::ENDED_WITH_ITS_RUNNER),
    );
}

/// [`its_runner_went`], **for a runner purlis left behind on another Docker engine** (#8473): the
/// task reports in words that say its conversation is still in that runner's home.
pub fn its_runner_left_behind(held: &Held, chat: u32) {
    ended_owing(held, chat, Some(purlis_core::handback::ENDED_LEFT_BEHIND));
}

/// Reports for chat `chat`, in the words `off_its_runner` gives for its runner, or as its host
/// says.
fn ended_owing(held: &Held, chat: u32, off_its_runner: Option<&'static str>) {
    // **A task being cancelled is reported for by its cancel** (#1459): its program's end ends
    // the cancel's turn, which writes its report as `cancelled` (`stopping::exited`).
    if held.stopping().is_cancelling(chat) {
        return;
    }
    loop {
        if held.chats().owed_task_report(chat).is_none() {
            return;
        }
        if let Some(deciding) = held.chats().try_deciding() {
            let asker = held.chats().owed_task_report(chat).map(|from| from.chat);
            // One its home settled already is owed no more, and nothing is said below.
            let _ = taken_over(held, chat);
            match off_its_runner {
                Some(text) => unreported_as(held, chat, text),
                None => unreported(held, chat, &deciding),
            }
            // Typed only once the lock is let go, as a chat's own report is (#1441).
            drop(deciding);
            if let Some(asker) = asker {
                crate::dispatched::told_or_settled(held, asker);
            }
            // Its asking chat is told it failed, and its row is a finished one from here
            // (#1485): the chat whose program is gone is closed, off this thread.
            crate::dispatched::delivered(held, chat);
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

// ----------------------------------------------------------------------------------------
// a chat's persona chats: where each stands, and what closing their asking chat does (#1443)
// ----------------------------------------------------------------------------------------

/// Where a persona chat stands (`purlis_core::dispatchdecision::Standing`), as the window and
/// a chat's own list of its dispatches are told it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PersonaChatState {
    /// At work, and its report is still to come.
    Running,
    /// Stopped on something only you can answer, in its own tab: a permission prompt or a
    /// question.
    WaitingOnOperator,
    /// It sent its report. Its program is ended once the turn that sent it is over (#1485),
    /// and it is listed from then as a finished task.
    Reported,
    /// Its program ended before it reported, and the chat that asked was told it failed.
    Ended,
}

impl From<dispatchdecision::Standing> for PersonaChatState {
    fn from(standing: dispatchdecision::Standing) -> Self {
        use dispatchdecision::Standing;
        match standing {
            Standing::Running => Self::Running,
            Standing::WaitingOnOperator => Self::WaitingOnOperator,
            Standing::Reported => Self::Reported,
            Standing::Ended => Self::Ended,
        }
    }
}

/// One persona chat a chat dispatched as a task, as that chat sees it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PersonaChat {
    pub session: u32,
    /// The name the person sees it under: its task's name.
    pub name: String,
    /// The persona it runs as.
    pub persona: Option<String>,
    pub state: PersonaChatState,
    /// [`PersonaChatState`] in the words a chat's list of its dispatches says: `running`,
    /// `waiting on the person`, `reported`, `ended without a report`.
    pub said: String,
    /// Whether closing the chat that asked for it closes it too: it has reported, it is not
    /// at work, and its session record is written or can be asked for ([`close_reported`]).
    pub closes_with_its_asker: bool,
}

/// Why chat `asker`'s dispatch named `name` is refused as a task it already has open (#3788,
/// [`dispatchdecision::same_name_open`]), from this app's record of its tasks; or `None`.
///
/// **Decided under the lock a dispatch's slot is reserved under** (#3795): `_under_lock` is
/// never read, and is there to prove the caller holds [`crate::chats::Chats::deciding`]. Read from the records [`crate::chats::Chats::deciding_over`] hands a decision, the
/// chats open and the ones let through and still starting, so two dispatches under one name
/// arriving together cannot both be let past it. A task still starting is running, under the
/// name its slot was reserved with.
///
/// Each is named with its liveness (#3900): a task that came back after a restart is named
/// live, never left to be taken for a dead one. A task still starting has no program to say
/// anything of yet, and is named running alone.
fn same_name_open(
    held: &Held,
    asker: u32,
    name: &str,
    _under_lock: &Deciding<'_>,
) -> Option<String> {
    type Listed = (
        u32,
        String,
        dispatchdecision::Standing,
        Option<purlis_core::dispatchliveness::Liveness>,
    );
    // Read under the store's own locks, then let go of them before the board, the asks and
    // the ledger are read, which take their own.
    // By number, lowest first, as [`crate::chats::Chats::tasks_of`] lists them, so of two
    // under one name the same one is named every time.
    let mut tasks: Vec<(u32, Chat, bool)> = held.chats().deciding_over(|records, starting| {
        records
            .iter()
            .filter(|(number, chat)| crate::chats::task_of(asker, *number, chat).is_some())
            .map(|(number, chat)| (*number, (*chat).clone(), starting(*number)))
            .collect()
    });
    tasks.sort_by_key(|(number, _, _)| *number);
    let tasks: Vec<Listed> = tasks
        .into_iter()
        .filter_map(|(session, chat, starting)| {
            if starting {
                return Some((
                    session,
                    purlis_core::reopen::shown_name(&chat, None),
                    dispatchdecision::Standing::Running,
                    None,
                ));
            }
            let from = chat.from.as_ref()?;
            let named = held.chats().shown_name(session)?;
            Some((
                session,
                named,
                standing_of(held, session, from),
                Some(crate::dispatched::liveness(held, session)),
            ))
        })
        .collect();
    dispatchdecision::same_name_open(
        name,
        tasks.iter().map(|(session, named, standing, live)| {
            (*session, named.as_str(), *standing, live.as_ref())
        }),
    )
}

/// Where chat `chat`, a persona chat with lineage record `from`, stands: read from the app's
/// records of it and nothing it says.
///
/// **Waiting on the operator is the board's own word that it asks mid-turn** (a permission
/// prompt, a question), or a permission ask this app holds open for it. Its asking chat cannot
/// answer either, and reads this to know the wait is not its own to end.
fn standing_of(held: &Held, chat: u32, from: &HandedFrom) -> dispatchdecision::Standing {
    dispatchdecision::standing(from.report, !still_working(held, chat), asks(held, chat))
}

/// Whether chat `chat` is asking the person something mid-turn, or holds a permission ask
/// open: it cannot go on until they answer in its own tab.
fn asks(held: &Held, chat: u32) -> bool {
    held.board().glance(chat).asking || held.asks().asks.iter().any(|ask| ask.session == chat)
}

/// **The persona chats chat `asker` dispatched as tasks, each with where it stands** (#1443):
/// what that chat's own list of its dispatches reads, and what closing it says.
///
/// `asker` is the app's number for a chat it has open. The list is of the chats still open: a
/// persona chat that was closed is not one anybody waits on. A task the person started from
/// that chat's tab is listed too, by name and state, and that is all the list gives a chat of
/// it: who may steer a listed chat is not this function's to say.
pub fn persona_chats(held: &Held, asker: u32) -> Vec<PersonaChat> {
    held.chats()
        .tasks_of(asker)
        .into_iter()
        .map(|(session, from)| {
            let standing = standing_of(held, session, &from);
            PersonaChat {
                session,
                name: held
                    .chats()
                    .shown_name(session)
                    .unwrap_or_else(|| session.to_string()),
                persona: held
                    .chats()
                    .recorded_chat(session)
                    .and_then(|chat| chat.persona),
                state: standing.into(),
                said: standing.word().to_owned(),
                closes_with_its_asker: closes_with(held, session, &from) != ClosesWith::Stays,
            }
        })
        .collect()
}

/// Whether chat `chat`, started by another, is **at work**: what "Stop them" stops, and what
/// closing a chat above it asks about. Its program runs, and either it is a task that has not
/// reported, or it is mid-turn or asking the person something. A chat that reported and sits
/// idle, and a handoff's chat waiting for its next prompt, are not at work: each is a tab the
/// person can see, with nothing running unseen in it.
fn at_work(held: &Held, chat: u32, from: &HandedFrom) -> bool {
    if !still_working(held, chat) {
        return false;
    }
    let owes_a_report = from.mode == Mode::Task && from.report == Owed::Due;
    owes_a_report
        || held.board().glance(chat).state == purlis_core::state::State::Running
        || asks(held, chat)
}

/// Every chat below chat `asker` that is at work ([`at_work`]), deepest first: the tasks it
/// asked for, and the tasks they asked for, through every task on the way whether or not that
/// one is still at work. A chat that reported may have dispatched before it did, and what it
/// started is still below `asker`.
///
/// **Task links only** (#1492, V100-69), as [`crate::stopping`]'s lineage and the window's
/// tree are: a handoff moved the work to a session of its own, which is below no chat. So
/// closing `asker` does not ask about it, "Stop them" does not stop it, and a task that
/// handed off is not held from ending by it.
pub(crate) fn at_work_below(held: &Held, asker: u32) -> Vec<u32> {
    let mut found = Vec::new();
    tasks_below(held, asker, &|_| true, &mut |_, chat, from| {
        if at_work(held, chat, from) {
            found.push(chat);
        }
    });
    found
}

/// **The one walk down task links** (#1491, #1492): every task below chat `top`, at any
/// depth, handed to `each` deepest first with the chat that asked for it. What closing a chat
/// asks about ([`at_work_below`]) and what a chat's end of turn waits on ([`owing_below`])
/// are both this walk, so they cannot come to mean different chats by "below".
///
/// - **Task links only** ([`crate::chats::Chats::tasks_of`]): a handoff's chat is below no
///   chat (V100-69).
/// - **Through every task on the way**, whatever it is doing: a task that reported may have
///   dispatched before it did, and what it started is still below `top`.
/// - `enters` says whether a task and everything below it are walked at all.
/// - Bounded by the ceiling no chain passes, and each chat once: a record that names a loop
///   ends.
fn tasks_below(
    held: &Held,
    top: u32,
    enters: &dyn Fn(&purlis_core::reopen::HandedFrom) -> bool,
    each: &mut dyn FnMut(u32, u32, &purlis_core::reopen::HandedFrom),
) {
    fn below(
        held: &Held,
        asker: u32,
        deeper: u32,
        seen: &mut Vec<u32>,
        enters: &dyn Fn(&purlis_core::reopen::HandedFrom) -> bool,
        each: &mut dyn FnMut(u32, u32, &purlis_core::reopen::HandedFrom),
    ) {
        if deeper == 0 {
            return;
        }
        for (chat, from) in held.chats().tasks_of(asker) {
            if seen.contains(&chat) || !enters(&from) {
                continue;
            }
            seen.push(chat);
            below(held, chat, deeper - 1, seen, enters, each);
            each(asker, chat, &from);
        }
    }
    below(
        held,
        top,
        dispatchdecision::DEEPEST,
        &mut vec![top],
        enters,
        each,
    );
}

/// **The tasks below chat `asker`, at any depth, that still owe their report** (#1491):
/// working, asking, or idle with the report still to come, and their program running. What
/// `asker` waits on when its turn ends, and why that end is no needs-you item
/// ([`crate::dispatched::waits`]).
///
/// **Down task links only**, through every task on the way whether or not that one has
/// reported: a task that reported may have dispatched before it did, and what it started is
/// still below `asker`. A handoff moved the work to a session of its own (V100-69), so what is
/// below a handoff's chat is that chat's and not `asker`'s. A task whose program has ended
/// owes nothing more: purlis reports for it.
///
/// **Not a task the person asked for** from `asker`'s tab, nor anything below one (M4):
/// `asker` asked for nothing there, and a long task of the person's would otherwise hide every
/// end of `asker`'s own turns. It is still counted on the row. **And not a task of `asker`'s
/// own that has a question open with `asker`** (M3): that task waits on `asker`, so `asker`
/// stopping without answering is the person's to see, and neither waits on the other.
pub fn owing_below(held: &Held, asker: u32) -> Vec<u32> {
    let mut found = Vec::new();
    tasks_below(
        held,
        asker,
        // A task the person asked for from this chat's tab is theirs: the chat did not ask
        // for it and waits on nothing of it or below it (M4).
        &|from| !from.by_person,
        &mut |asked_by, chat, from| {
            // A task of the chat's own that has a question open with it is waiting on the
            // chat, not the other way round (M3): the next move is the chat's.
            let asks_it = asked_by == asker && crate::dispatched::asks_its_asker(held, chat);
            if from.report == Owed::Due && still_working(held, chat) && !asks_it {
                found.push(chat);
            }
        },
    );
    found
}

/// The chats at work below chat `asker`, by the names the person sees them under, deepest
/// first: what closing `asker` asks about, keep them running or stop them.
pub fn running_below(held: &Held, asker: u32) -> Vec<String> {
    at_work_below(held, asker)
        .into_iter()
        .map(|chat| {
            held.chats()
                .shown_name(chat)
                .unwrap_or_else(|| chat.to_string())
        })
        .collect()
}

/// **Stops every chat at work below chat `asker`** (#1443): the person's "Stop them", asked
/// once as they close the asking chat.
///
/// **By the stop every chat is stopped by** (`crate::stopping::press_below`, D-T59-j3), and
/// not by a second mechanism: a chat another chat started gets its one short turn, the chat
/// that asked for it is told the operator stopped it, in the one word for that, and from the
/// moment the stop is recorded none of them starts a chat. Under the caller's hold of the
/// deciding lock, which is also what a dispatch is decided under: no chat below can start
/// another between the answer and the stop.
pub fn stop_below(held: &Held, asker: u32, deciding: &Deciding<'_>) {
    crate::stopping::press_below(held, &at_work_below(held, asker), deciding);
}

/// What closing its asking chat does with a persona chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ClosesWith {
    /// It stays open: it has not reported, it is at work or asking the person something, or
    /// its session record is gone.
    Stays,
    /// It closes now, on the session record the app wrote for it.
    OnItsRecord(crate::smartclose::SavedRecord),
    /// It has no session record yet: it is asked for one, and closes when that is saved.
    OnceRecorded,
}

/// What closing its asking chat does with chat `chat`, a persona chat with lineage `from`.
///
/// **Only a chat that reported and is at rest closes with its asker.** One that reported and
/// was then given more to do (the person typed in it, a follow-up arrived) is working, and
/// its work is not ended because the chat that once asked it something has closed. And **one
/// whose saved record is gone is not closed**: the record is what a close leaves of it.
fn closes_with(held: &Held, chat: u32, from: &HandedFrom) -> ClosesWith {
    use purlis_core::state::State;

    if from.mode != Mode::Task || !(from.report.reported() || from.report == Owed::Failed) {
        return ClosesWith::Stays;
    }
    // One that waits on its request ends only once no chat is left to send it a fix, which is
    // looked at after the close (`crate::waitends`, #10649).
    if from.report.request().is_some() {
        return ClosesWith::Stays;
    }
    let glance = held.board().glance(chat);
    // Waiting on work of its own is at work through it (#3878).
    if glance.state == State::Running || glance.own_work || asks(held, chat) {
        return ClosesWith::Stays;
    }
    match held.chats().last_record(chat) {
        Some(path) => {
            match purlis_core::sessionrecord::saved(held.root(), &held.root().join(&path)) {
                Some(listed) => ClosesWith::OnItsRecord(crate::smartclose::SavedRecord {
                    path: listed.shown,
                    title: listed.title,
                }),
                None => ClosesWith::Stays,
            }
        }
        // Asked for its record, which only a chat whose program still runs can write.
        None if matches!(glance.state, State::Done | State::Failed) => ClosesWith::Stays,
        None => ClosesWith::OnceRecorded,
    }
}

/// The persona chats chat `asker` dispatched that close with it, each with how
/// ([`closes_with`]): read before `asker` is closed, and carried out after ([`close_reported`]).
pub fn reported_by(held: &Held, asker: u32) -> Vec<(u32, ClosesWith)> {
    held.chats()
        .tasks_of(asker)
        .into_iter()
        .map(|(chat, from)| (chat, closes_with(held, chat, &from)))
        .filter(|(_, how)| *how != ClosesWith::Stays)
        .collect()
}

/// **Closes the persona chats in `reported`, whose asking chat has just closed, each once its
/// session record is written** (#1443).
///
/// One whose record the app has written closes now, and the window is told as it is told of a
/// Smart close that ended on its record. One with no record yet is smart-closed: it is asked
/// to write its record, and closes when that is saved. **None is closed without its record.**
pub fn close_reported(held: &Arc<Held>, reported: Vec<(u32, ClosesWith)>, deciding: &Deciding<'_>) {
    for (chat, how) in reported {
        match how {
            ClosesWith::Stays => {}
            ClosesWith::OnItsRecord(record) => {
                if let Err(why) = held.close_chat_held(chat, deciding) {
                    tracing::warn!(
                        "purlis: chat {chat}, closed with its asking chat, did not end cleanly \
                         ({why})"
                    );
                }
                held.tell_smart_closed(chat, Some(record));
            }
            ClosesWith::OnceRecorded => match crate::smartclose::begin(held, chat) {
                Ok(_) => tracing::info!(
                    "purlis: chat {chat} reported and its asking chat closed, so it is asked \
                     for its session record and closes on it"
                ),
                Err(why) => tracing::info!(
                    "purlis: chat {chat} reported and its asking chat closed; it stays open \
                     with no session record ({why})"
                ),
            },
        }
    }
}

/// The workspace a chat standing in `cwd` works in: the directory under the plane's
/// `workspaces/` it is in, where it is in one. The ladder's cwd rung, so this and `charter`
/// cannot answer one directory two ways (SI-1).
pub(crate) fn workspace_of(root: &std::path::Path, cwd: &std::path::Path) -> Option<String> {
    purlis_core::active::workspace_of_tree(root, cwd)
}

/// **Where pool `pool`'s link stands, as this window keeps it** ([`Ask::PoolStatus`], #7865).
/// Read from the store this window keeps its pools in ([`crate::chats::Chats::pools_in`]),
/// never one found again here.
fn pool_status_answer(held: &Held, pool: &str) -> Answer {
    let Some(config) = held.chats().pools_in() else {
        return no("this machine has no config home, so it keeps no pool".to_owned());
    };
    match crate::poolstatus::answer(&config, crate::poolstatus::kept(), pool) {
        Ok(standing) => Answer::PoolStatus(Box::new(standing)),
        Err(why) => no(why),
    }
}

/// **Where every pool's link stands, as this window keeps it** ([`Ask::PoolStandings`], #7865),
/// read as [`pool_status_answer`] reads one.
fn pool_standings_answer(held: &Held) -> Answer {
    let Some(config) = held.chats().pools_in() else {
        return no("this machine has no config home, so it keeps no pool".to_owned());
    };
    match crate::poolstatus::standings(&config, crate::poolstatus::kept()) {
        Ok(every) => Answer::PoolStandings(every),
        Err(why) => no(why),
    }
}

fn no(why: String) -> Answer {
    Answer::No { why }
}

/// **Where the open chat `chat` works**, by this app's record of it (#2536): `None` for a chat
/// it does not have open.
fn chat_at(held: &Held, chat: u32) -> Option<crate::specimen::ChatAt> {
    if !is_open(held, chat) {
        return None;
    }
    let record = held
        .chats()
        .drafting()
        .into_iter()
        .find(|one| one.session == chat);
    Some(crate::specimen::ChatAt {
        plane: held.root().to_path_buf(),
        workspace: record.as_ref().and_then(|one| one.workspace.clone()),
        id: record.map(|one| one.id),
    })
}

fn is_open(held: &Held, chat: u32) -> bool {
    held.chats()
        .open_now()
        .iter()
        .any(|open| open.session == chat)
}

/// The size a handed-off chat starts at, the same one a relaunch uses: it has no pane yet to
/// ask, and the pane it lands in tells it the real one when it is first shown.
const STARTING: Size = Size {
    columns: 80,
    rows: 24,
};

/// What a handoff's request says, read and held to its rules before anything is decided.
struct Moving {
    /// The folder the new chat stands in: the workspace's, which exists or is about to.
    dir: std::path::PathBuf,
    /// Where the stamp says the handoff left from, which the new chat's record keeps.
    left_from: Place,
}

/// What the handoff `moved` asks of the project at `root`, for the chat `from`, or why it
/// cannot be opened in a sentence the asker prints.
///
/// The order is `charter/commands_handoff.py`'s after its frame check, and every question
/// here is asked before anything is decided or written: the stamp, the place it left from,
/// the workspace it names. **Nothing is created here**: a handoff that waits on the person
/// creates its workspace when they allow it, and never before ([`dispatch_it`]).
fn moving(root: &std::path::Path, from: u32, moved: &Moved) -> Result<Moving, String> {
    use purlis_core::{handoff, wscmd};

    let Some(stamp) = handoff::stamped(&moved.message).filter(|read| read.chat == from.to_string())
    else {
        return Err(format!(
            "the first message does not open with the stamp of a handoff from chat {from}, \
             and a chat the app opens on request always says where it came from"
        ));
    };
    // A workspace's name, or the plane root (SI-1b): a chat at the root is in no workspace,
    // and its stamp says so rather than naming the one the ladder would have picked.
    let Some(left_from) = stamp.place() else {
        return Err(format!(
            "the stamp names '{}' as the workspace the handoff left from, which cannot be one",
            purlis_core::shown::short(stamp.workspace)
        ));
    };
    let ws = moved.workspace.as_str();
    let dir = wscmd::workspace_dir(root, ws).ok_or_else(|| {
        format!(
            "'{}' cannot name a workspace",
            purlis_core::shown::short(ws)
        )
    })?;
    match moved.create_vision {
        Some(_) if wscmd::workspace_dir_exists(root, ws) => {
            return Err(format!("workspace '{ws}' already exists"));
        }
        None if !dir.is_dir() => {
            return Err(format!(
                "workspace '{ws}' has no directory to open a chat in"
            ));
        }
        _ => {}
    }
    Ok(Moving { dir, left_from })
}

/// Creates the workspace a handoff with `--create` names, with its vision: `create`'s own two
/// calls, in its order. Only once the handoff is allowed to start.
fn create_it(root: &std::path::Path, ws: &str, vision: &str) -> Result<(), String> {
    use purlis_core::wscmd;

    if wscmd::workspace_dir_exists(root, ws) {
        return Err(format!("workspace '{ws}' already exists"));
    }
    wscmd::ensure::ensure(root, ws, jiff::Timestamp::now(), &wscmd::ensure::author())?;
    // The vision is written into the workspace `ensure` just scaffolded.
    let plane_on_disk = purlis_core::workspaces::Plane::open(root);
    if let Ok(workspace) = plane_on_disk.workspace(ws) {
        let _ = workspace.set_vision(vision);
    }
    Ok(())
}

/// What a chat is opened on and filed as, whichever mode opened it.
struct Opening<'a> {
    /// Its first message, as it is sent: the stamp, then the brief.
    message: &'a str,
    /// The brief alone, as the asking chat wrote it: what the dispatch's record keeps.
    brief: &'a str,
    /// The task's name, where it was given one.
    label: Option<String>,
    /// Its lineage, which rides its record.
    from: HandedFrom,
    /// [`Arrived::workspace`].
    workspace: Option<String>,
    /// The number it starts under, where one was dealt already: a task's, dealt as its slot
    /// was reserved. `None` deals one now.
    number: Option<u32>,
    /// Whether the person asked for it, from the asking chat's tab (#1438): what its dispatch
    /// record says of who asked.
    by_person: bool,
    /// The dispatch record's id, where it was minted before the chat started: a worktree
    /// task's folder and branch are named for it (#1453). `None` mints one as the record opens.
    id: Option<String>,
    /// The worktree the app cut for it, where the dispatch gave it one.
    worktree: Option<purlis_core::dispatchrecord::Worktree>,
    /// The level its harness starts at (#3787, [`purlis_core::reopen::Chat::task_level`]).
    task_level: purlis_core::dispatchmode::Level,
    /// Whether it is a short task: a task, not a handoff, and not a long one (#3818).
    short_task: bool,
    /// Where the dispatch asked it to run (#4536), before its workspace's and its project's own.
    runs_on: Option<purlis_core::machine::StartChoice>,
}

/// The project's profiles as one read of them: what a profile is chosen from and the chat is
/// then started from ([`purlis_core::start::ready_read`]).
type LaunchRead<'a> = (
    &'a purlis_core::harness_declaration::Declarations,
    &'a (
        purlis_core::profiles::ProfileSet,
        purlis_core::profiles::IgnoreCheck,
    ),
);

/// Starts a chat on `opening`'s first message and records it, for a handoff and a task alike:
/// a name no chat here has had, the start `start_of` makes under that name, the harness's own
/// way of taking a first message ([`told_first`]), and the record that keeps the lineage.
///
/// **The record keeps the profile's own words and not the brief**: a relaunch resumes the
/// conversation, and sending the brief a second time would be a message nobody sent twice.
fn start_on(
    held: &Held,
    plane: &PlaneId,
    start_of: impl FnOnce(String) -> Result<purlis_core::start::Start, String>,
    opening: &Opening<'_>,
    (declared, launch): LaunchRead<'_>,
    size: Size,
) -> Result<Arrived, String> {
    // Its own name is a number no chat in this plane has had, dealt now so the chat can be
    // started under it: with no task name its tab says `<persona> <N>`, the ordinary default,
    // and four handoffs from one chat are four different tabs (charter-app#258).
    let number = opening
        .number
        .unwrap_or_else(|| held.chats().sessions().deal());
    let name = number.to_string();
    let start = start_of(name.clone())?;
    let ready = held
        .chats()
        .ready_read_where_composed(&start, opening.runs_on.as_ref(), (declared, launch))
        .map_err(|why| crate::asking::start_refused(held, why))
        .and_then(|ready| {
            told_first(
                ready,
                start.profile.as_deref().unwrap_or_default(),
                opening.message,
            )
        })?;
    // Whether it can say when it needs the person, and so whether it is announced (#4759).
    let cant_report_asks = !purlis_core::harness_card::reports_asks(ready.declaration());
    let announced = Chat::announced(&opening.from, opening.by_person, cant_report_asks);
    let chat = Chat {
        program: ready.program.clone(),
        args: Vec::new(),
        cwd: ready.cwd.clone(),
        name: name.clone(),
        resume: ready.session.clone(),
        active: false,
        profile: start.profile.clone(),
        persona: start.persona.clone(),
        show_footer: false,
        pinned: false,
        number: Some(number),
        label: opening.label.clone(),
        from: Some(opening.from.clone()),
        held: start.held.clone(),
        renamed_from: None,
        task_level: opening.task_level,
        runs_on: opening.runs_on.clone(),
        // Its row says "new" until the person has looked at it (#4759).
        unseen: announced,
        // Kept down the chain (#9914), so each later start of it, and of what it asks for, is
        // held to the sandbox as this one is.
        from_a_phone: start.made.came_from_a_phone(),
        ..Default::default()
    };
    // **A dispatch decided and reserved before a stop was recorded does not start**
    // (D-T59-j4, amending D-1443-14): the stop and the decision took the deciding lock one
    // after the other, and the one that came second is asked here, before any program runs.
    let own = !opening.by_person;
    if own && crate::stopping::refuses_a_start(held, opening.from.chat) {
        return Err(crate::stopping::STARTS_NOTHING.to_owned());
    }
    // Its brief is the asking chat's words: marked by its number here, by its id before its program
    // runs (`Chats::open_it`), and by the number it runs under.
    let is_handed = |chat| {
        held.chats().hands_words_to(opening.from.chat, chat, None);
    };
    is_handed(number);
    // No lock is held here: the deciding lock was let go before the start (#4415).
    let starts = || {
        crate::hostedsessions::a_dispatchs_start(|| held.chats().start_ready(&chat, &ready, size))
    };
    let session = if opening.short_task {
        crate::hostedsessions::a_short_task(starts)
    } else {
        starts()
    }?;
    is_handed(session);
    // **The stop may have been pressed while this chat was starting** (#1448). The press reads
    // the lineage and records the stop in one hold, and this asks in the same hold: either the
    // press saw this chat and stops it with the rest, or this sees the stop and ends the chat
    // here, before anything is told of it.
    if own && crate::stopping::sweeps(held, session, opening.from.chat) {
        return Err(crate::stopping::STARTS_NOTHING.to_owned());
    }
    // And the dispatch's own record, in the app's state (#1452): who asked and where from are
    // this app's record of the asking chat, never the stamp or the request.
    record_it(held, session, opening, &chat, &ready);
    Ok(Arrived {
        plane: plane.clone(),
        session,
        name,
        label: opening.label.clone(),
        from: chat
            .from
            .as_ref()
            .map(|from| crate::HandedFromNote::of(from, chat.has_tab())),
        workspace: opening.workspace.clone(),
        persona: start.persona,
        harness: ready.harness.map(|harness| harness.name().to_owned()),
        cant_report_asks,
        announced,
    })
}

/// What became of a dispatch the app was asked for.
enum Dispatched {
    /// The persona chat is running, with what the asking chat is told about how it was
    /// started and where it works ([`Answer::Dispatched`]'s `note` and `works`). Boxed: it is
    /// the whole arrival.
    Started {
        it: Box<Arrived>,
        note: Option<String>,
        works: Option<String>,
    },
    /// Nothing has started yet: the person is being asked for a dispatch grant for this pair,
    /// on the asking chat's tab, and the dispatch is held for their answer
    /// ([`Answer::NeedsGrant`]).
    Held {
        from: Option<String>,
        to: String,
        waiting: Option<String>,
        /// The grants store's number for the held dispatch.
        pending: u32,
    },
    /// Nothing has started yet: every check let it through and its grant stands, and this
    /// machine is short on memory (#1467, [`dispatchdecision::waits`]). The caller holds it
    /// ([`HeldDispatches::wait_on_memory`]) and the asking chat is told it waits
    /// ([`Answer::WaitingOnMemory`]).
    WaitsOnMemory {
        /// The persona it is for, none for the asking chat's own.
        to: Option<String>,
    },
    /// Nothing has started yet: the asking chat runs without the sandbox as the person started
    /// it, the task is for its own persona, and the person is asked once whether such tasks run
    /// without it too (#7612 part 2, [`crate::passon`]). The task is held there, and decided again
    /// on their answer or once the question lapses ([`Answer::HeldForTheSandbox`]).
    WaitsOnThePerson {
        /// The persona it is for.
        to: String,
    },
    /// Nothing has started yet: it was let through, and it waits for the disk its folder would be
    /// cut on (#8208, [`crate::diskwait`]), under the `number` it was dealt. It is held there
    /// already ([`Answer::WaitingForDisk`]).
    WaitsForDisk {
        number: u32,
        persona: Option<String>,
    },
}

/// What a handoff's request says beyond a task's ([`OpenChat`]): where the work moves to, and
/// the message the command stamped.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Moved {
    /// The workspace the work moves to, where the new chat stands for life.
    pub workspace: String,
    /// The vision of that workspace, where this handoff creates it (`--create --vision`).
    pub create_vision: Option<String>,
    /// The whole first message as the command stamped it: the stamp line, a blank line, the
    /// brief. The app checks the stamp and writes the asking chat's shown name into it.
    pub message: String,
}

/// A dispatch the app is asked for, a task ([`DispatchAsk`]) or a handoff ([`OpenChat`]): what
/// the request says, and who says it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Wanted {
    /// The asking chat: the chat whose token the line carried, or whose tab the person is at.
    pub chat: u32,
    /// The persona named, or none for the asking chat's own.
    pub to: Option<String>,
    /// The task's name. A handoff may give none, which is the empty string here.
    pub name: String,
    /// The brief, as it was written: what the Notice for a first grant shows in full, and
    /// what the dispatch's record keeps.
    pub brief: String,
    /// The profile asked for, or none.
    pub profile: Option<String>,
    /// Where the new chat is to work, as it was asked (`--in`, #1453): `here`, `worktree`,
    /// `workspace:<name>`, or none for the persona's own default, else the asking chat's
    /// folder. A word [`purlis_core::dispatchplace::asked`] reads, never a folder or a branch.
    ///
    /// **The seam for "Ask <persona>…"** (#1438): the dialog on a chat's tab offers the same
    /// three places and passes its choice here, with `by` set to the person.
    pub place: Option<String>,
    /// Whether the chat asks, or the person does from its tab (#1438). The limits hold either
    /// way; only a chat's ask needs a grant.
    pub by: dispatchdecision::By,
    /// What a handoff adds, or none for a task: the mode is which of the two this is.
    pub moved: Option<Moved>,
    /// A long-running task (#3905, `--long`): only a chat's own task asks for one.
    pub long: bool,
    /// **Where the new chat runs, as it was asked** (`--pool`, `--this-machine`, #4536): before
    /// the target workspace's and its project's own. `None` follows them. A chat on a pool's
    /// runner that asks for anything, this machine among it, is held for the person first.
    pub runs_on: Option<purlis_core::machine::StartChoice>,
    /// **Its start token** (#8264, [`purlis_core::dispatchstart::token`]), where the command
    /// sent a well-formed one: what a dispatch held or waiting on memory is told apart by, so
    /// a try asked again is not held twice (#8339). `None` for a handoff, a person's ask and
    /// a command older than it.
    pub start: Option<String>,
    /// **Let go by a lapse** (#7612 part 2): it waited on a root's question that nobody answered
    /// within ten minutes, so it starts sandboxed, as its Ask said, whatever is answered before it
    /// starts, through every wait on the way (memory, a grant). False for every other ask.
    pub lapsed: bool,
}

impl Wanted {
    /// What a chat's own ask wants, or why its word for where it runs can't be read: such a
    /// dispatch is refused, never started where the levels say instead.
    fn of(ask: &DispatchAsk) -> Result<Self, String> {
        let runs_on = match ask.runs_on.as_deref() {
            None => None,
            Some(word) => Some(
                purlis_core::machine::StartChoice::read(word).ok_or_else(|| {
                    "purlis could not read where this task was to run, so nothing was started: \
                 name a pool this machine keeps with --pool, or --this-machine."
                        .to_owned()
                })?,
            ),
        };
        Ok(Self {
            chat: ask.chat,
            to: ask.to.clone(),
            name: ask.name.clone(),
            brief: ask.brief.clone(),
            profile: ask.profile.clone(),
            place: ask.place.clone(),
            by: dispatchdecision::By::Chat,
            moved: None,
            long: ask.long,
            runs_on,
            start: ask
                .start
                .clone()
                .filter(|token| purlis_core::dispatchstart::well_formed(token)),
            lapsed: false,
        })
    }

    /// What a chat's handoff wants (#1444): the same dispatch, in handoff mode. The persona is
    /// the one it names, or the asking chat's own, as for a task. The brief is read off the
    /// stamped message; one that is not stamped is refused where it is read ([`moving`]).
    fn moved(open: &OpenChat) -> Self {
        Self {
            chat: open.chat,
            to: open.persona.clone(),
            name: open.name.clone().unwrap_or_default(),
            brief: purlis_core::handoff::stamped(&open.message)
                .map_or(open.message.as_str(), |read| read.brief)
                .to_owned(),
            profile: None,
            // Where a handoff's chat works is the workspace it names ([`Moved`]), never `--in`.
            place: None,
            by: dispatchdecision::By::Chat,
            moved: Some(Moved {
                workspace: open.workspace.clone(),
                create_vision: open.create_vision.clone(),
                message: open.message.clone(),
            }),
            // A handoff's work moved: it owes no report, long or not.
            long: false,
            // A handoff's chat runs where the workspace it moved to runs its chats.
            runs_on: None,
            // A handoff carries no start token.
            start: None,
            lapsed: false,
        }
    }

    /// **Whether this dispatch starts a long-running task** (#3905): a chat's own task that
    /// asked for `--long`. A handoff's work moved and owes nothing, and the person's dialog
    /// asks for none. What its lineage record keeps and its stamp says, read once.
    fn long_task(&self) -> bool {
        self.long && self.moved.is_none() && self.by == dispatchdecision::By::Chat
    }

    /// Which mode this dispatch is.
    fn mode(&self) -> Mode {
        match self.moved {
            Some(_) => Mode::Handoff,
            None => Mode::Task,
        }
    }

    /// What this dispatch is called where purlis names it to its asking chat: the task's
    /// name, or for a handoff that gave none, where the work moved to. `None` for a name
    /// purlis would not draw.
    pub(crate) fn shown(&self) -> Option<String> {
        match &self.moved {
            Some(moved) if self.name.trim().is_empty() => Some(
                purlis_core::handoff::task_name_of_a_handoff(&moved.workspace),
            ),
            _ => dispatchdecision::task_name(&self.name).ok(),
        }
    }
}

/// **The dispatches waiting on the person, as they were asked** (#1437): the grants store
/// holds each as the Notice shows it, with its brief escaped and cut, and that is not what a
/// chat is started on. This keeps the ask itself, by the store's number for it, so an Allow
/// starts exactly the dispatch whose brief the person read.
///
/// In memory only, as the store's own list is: both end with the app.
///
/// **And what the Dispatches tab lists of them** (#1456): each one held, from when it was
/// held, and the last [`KEPT_BLOCKED_LISTED`] the person kept blocked. Neither ever had a
/// dispatch record, and nothing of them is written: they end with the app too.
pub struct HeldDispatches {
    held: std::sync::Mutex<std::collections::HashMap<u32, Wanted>>,
    /// When each held dispatch was held, by the store's number.
    since: std::sync::Mutex<std::collections::HashMap<u32, String>>,
    /// The dispatches the person kept blocked, oldest first, with when.
    kept_blocked: std::sync::Mutex<std::collections::VecDeque<(Wanted, String)>>,
    /// **The dispatches waiting on this machine's memory** (#1467), oldest first. Every check
    /// let each through and its grant stands; [`memory_freed`] decides each again once memory
    /// frees. In memory only, as the rest: a launch starts with none.
    on_memory: std::sync::Mutex<Vec<OnMemory>>,
    /// The numbers [`Self::on_memory`] gives, so a dispatch put back keeps its own.
    on_memory_dealt: std::sync::atomic::AtomicU64,
    /// The dispatches that waited [`dispatchdecision::MEMORY_WAIT`] on memory and started
    /// nothing, oldest first, with when: listed beside the ones the person kept blocked.
    gave_up: std::sync::Mutex<std::collections::VecDeque<(Wanted, String)>>,
    /// This project's reader of the machine's memory, with the seam a test sets
    /// ([`purlis_core::memorypressure::Gauge::stand_in`]).
    memory: purlis_core::memorypressure::Gauge,
}

impl Default for HeldDispatches {
    fn default() -> Self {
        let held = Self {
            held: std::sync::Mutex::default(),
            since: std::sync::Mutex::default(),
            kept_blocked: std::sync::Mutex::default(),
            on_memory: std::sync::Mutex::default(),
            on_memory_dealt: std::sync::atomic::AtomicU64::default(),
            gave_up: std::sync::Mutex::default(),
            memory: purlis_core::memorypressure::Gauge::default(),
        };
        // **A test's project reads no machine** (#1467): memory is enough until the test says
        // otherwise, so no test's dispatch waits on whatever the machine running it is short
        // of, and the project's own timer leaves the looking to the test.
        #[cfg(test)]
        held.memory
            .stand_in(Some(purlis_core::memorypressure::Memory::Enough));
        held
    }
}

/// A dispatch waiting on this machine's memory (#1467).
#[derive(Clone)]
struct OnMemory {
    /// Its number among the ones waiting.
    id: u64,
    wanted: Wanted,
    /// When it began to wait, which the bound is counted from: kept when it is put back.
    since: Instant,
    /// The same, as the Dispatches tab says it.
    at: String,
}

/// How often the dispatches waiting on memory are looked at again ([`memory_freed`]): soon
/// enough that one starts within seconds of memory freeing, and only a read of the machine's
/// memory while any waits.
pub const MEMORY_LOOKED_AT_EVERY: std::time::Duration = std::time::Duration::from_secs(5);

/// **The most dispatches one chat may have waiting on memory at once** (#1467): none of them
/// holds a slot of its limits while it waits, so a chat that asks in a loop while memory is
/// short is refused, and told so, before it fills the list. One chat's running limit by
/// default.
pub const MOST_ON_MEMORY_PER_CHAT: usize = 6;

/// What a chat is told where it already has [`MOST_ON_MEMORY_PER_CHAT`] dispatches waiting on
/// memory.
fn too_many_on_memory() -> String {
    format!(
        "this machine is short on memory, and this chat already has {MOST_ON_MEMORY_PER_CHAT} \
         dispatches waiting for it to free, so nothing was started. Wait until they start, then \
         dispatch again"
    )
}

/// **Holds `wanted` until memory frees** ([`HeldDispatches::wait_on_memory`]), and tells the
/// window the asking chat's row moved: it says how many of its dispatches wait (#1617).
fn waits_on_memory(held: &Held, wanted: &Wanted) -> Result<(), String> {
    held.held_dispatches().wait_on_memory(wanted)?;
    held.rows_changed();
    Ok(())
}

/// What the asking chat is told beside [`purlis_core::handback::Answered::WaitingOnMemory`]
/// (#1617): how long it may wait, and what then.
fn still_short_after_the_wait() -> String {
    format!(
        "if this machine is still short on memory after {} minutes, nothing starts and this \
         chat is told",
        dispatchdecision::MEMORY_WAIT_MINUTES
    )
}

/// How many dispatches the person kept blocked the Dispatches tab lists, newest kept.
pub const KEPT_BLOCKED_LISTED: usize = 50;

/// A time as the dispatch records write one: RFC 3339, in UTC, to the second.
fn now_stamp() -> String {
    jiff::Timestamp::now()
        .strftime("%Y-%m-%dT%H:%M:%SZ")
        .to_string()
}

impl HeldDispatches {
    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<u32, Wanted>> {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    fn since(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<u32, String>> {
        self.since
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Every dispatch held on the person now, in the order they were asked, with when.
    pub(crate) fn listed(&self) -> Vec<(Wanted, Option<String>)> {
        let held = self.lock();
        let since = self.since();
        let mut listed: Vec<(u32, Wanted, Option<String>)> = held
            .iter()
            .map(|(id, wanted)| (*id, wanted.clone(), since.get(id).cloned()))
            .collect();
        listed.sort_by_key(|(id, ..)| *id);
        listed
            .into_iter()
            .map(|(_, wanted, at)| (wanted, at))
            .collect()
    }

    /// The person kept `wanted` blocked: listed, newest last, until the app ends or
    /// [`KEPT_BLOCKED_LISTED`] newer ones push it out.
    pub(crate) fn kept_blocked(&self, wanted: Wanted) {
        let mut kept = self
            .kept_blocked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if kept.len() == KEPT_BLOCKED_LISTED {
            kept.pop_front();
        }
        kept.push_back((wanted, now_stamp()));
    }

    /// The dispatches the person kept blocked, oldest first, with when.
    pub(crate) fn kept_blocked_listed(&self) -> Vec<(Wanted, String)> {
        self.kept_blocked
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }

    /// Keeps `wanted` as held dispatch `pending`, unless one is kept under that number
    /// already: the store answers a second ask across the same pair with the first's number,
    /// and the person saw the first's brief. Answers what the dispatch already kept is called
    /// ([`Wanted::shown`]), where there was one.
    fn keep(&self, pending: u32, wanted: &Wanted) -> Option<String> {
        let mut held = self.lock();
        if let Some(first) = held.get(&pending) {
            return Some(first.shown().unwrap_or_else(|| first.name.clone()));
        }
        held.insert(pending, wanted.clone());
        self.since().insert(pending, now_stamp());
        None
    }

    fn take(&self, pending: u32) -> Option<Wanted> {
        let taken = self.lock().remove(&pending);
        self.since().remove(&pending);
        taken
    }

    /// Chat `session` closed: what it asked for goes with it, as the store's own entry does.
    pub fn forget(&self, session: u32) {
        let mut held = self.lock();
        held.retain(|_, wanted| wanted.chat != session);
        self.since().retain(|id, _| held.contains_key(id));
        drop(held);
        // And what it waits on memory for: nothing would tell it.
        self.on_memory().retain(|one| one.wanted.chat != session);
    }

    /// Takes out everything chat `session` asked for that still waits on the person.
    fn taken_from(&self, session: u32) -> Vec<Wanted> {
        let mut held = self.lock();
        let ids: Vec<u32> = held
            .iter()
            .filter(|(_, wanted)| wanted.chat == session)
            .map(|(id, _)| *id)
            .collect();
        let mut taken: Vec<(u32, Wanted)> = ids
            .into_iter()
            .filter_map(|id| held.remove(&id).map(|wanted| (id, wanted)))
            .collect();
        self.since().retain(|id, _| held.contains_key(id));
        // In the order they were asked.
        taken.sort_by_key(|(id, _)| *id);
        taken.into_iter().map(|(_, wanted)| wanted).collect()
    }

    fn on_memory(&self) -> std::sync::MutexGuard<'_, Vec<OnMemory>> {
        self.on_memory
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// This project's reader of the machine's memory: what a dispatch's last step asks, and
    /// where a test puts its stand-in.
    pub fn memory(&self) -> &purlis_core::memorypressure::Gauge {
        &self.memory
    }

    /// Holds `wanted` until memory frees (#1467), counted from now, or answers why not: its
    /// chat already has [`MOST_ON_MEMORY_PER_CHAT`] waiting. One of the same chat and start
    /// token already waiting is the one that waits.
    fn wait_on_memory(&self, wanted: &Wanted) -> Result<(), String> {
        let mut waiting = self.on_memory();
        // **One wait per start token** (#8339): a try of the same dispatch asked again is the
        // one already waiting, never a second task once memory frees.
        if wanted.start.is_some()
            && waiting
                .iter()
                .any(|one| one.wanted.chat == wanted.chat && one.wanted.start == wanted.start)
        {
            return Ok(());
        }
        let theirs = waiting
            .iter()
            .filter(|one| one.wanted.chat == wanted.chat)
            .count();
        if theirs >= MOST_ON_MEMORY_PER_CHAT {
            return Err(too_many_on_memory());
        }
        let id = self
            .on_memory_dealt
            .fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        waiting.push(OnMemory {
            id,
            wanted: wanted.clone(),
            since: Instant::now(),
            at: now_stamp(),
        });
        Ok(())
    }

    /// Puts `one` back, still waiting, where it was among the others.
    fn put_back(&self, one: OnMemory) {
        let mut waiting = self.on_memory();
        let at = waiting.partition_point(|other| other.id < one.id);
        waiting.insert(at, one);
    }

    /// Every dispatch waiting on memory now, by its number and since when, oldest first.
    fn waiting_on_memory(&self) -> Vec<(u64, Instant)> {
        self.on_memory()
            .iter()
            .map(|one| (one.id, one.since))
            .collect()
    }

    /// Takes out the dispatch waiting on memory as number `id`, where it still waits: whoever
    /// takes it is the one that starts it or gives it up.
    fn take_on_memory(&self, id: u64) -> Option<OnMemory> {
        let mut waiting = self.on_memory();
        let at = waiting.iter().position(|one| one.id == id)?;
        Some(waiting.remove(at))
    }

    /// Takes out everything chat `session` asked for that still waits on memory, oldest first.
    fn on_memory_taken_from(&self, session: u32) -> Vec<Wanted> {
        let mut waiting = self.on_memory();
        let (theirs, others): (Vec<OnMemory>, Vec<OnMemory>) = waiting
            .drain(..)
            .partition(|one| one.wanted.chat == session);
        *waiting = others;
        theirs.into_iter().map(|one| one.wanted).collect()
    }

    /// Every dispatch waiting on memory now, oldest first, with when it began to wait.
    pub(crate) fn on_memory_listed(&self) -> Vec<(Wanted, String)> {
        self.on_memory()
            .iter()
            .map(|one| (one.wanted.clone(), one.at.clone()))
            .collect()
    }

    /// How many dispatches wait on memory now, by the chat that asked for each (#1617): what
    /// that chat's row says. Counted, and nothing of any brief copied.
    pub(crate) fn on_memory_by_chat(&self) -> std::collections::HashMap<u32, u32> {
        let mut by_chat = std::collections::HashMap::new();
        for one in self.on_memory().iter() {
            *by_chat.entry(one.wanted.chat).or_insert(0) += 1;
        }
        by_chat
    }

    /// `wanted` waited on memory past the bound and started nothing: listed, newest last, as
    /// the ones the person kept blocked are.
    fn gave_up(&self, wanted: Wanted) {
        let mut gave_up = self
            .gave_up
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if gave_up.len() == KEPT_BLOCKED_LISTED {
            gave_up.pop_front();
        }
        gave_up.push_back((wanted, now_stamp()));
    }

    /// The dispatches that waited on memory past the bound, oldest first, with when.
    pub(crate) fn gave_up_listed(&self) -> Vec<(Wanted, String)> {
        self.gave_up
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .iter()
            .cloned()
            .collect()
    }
}

/// **What each chat's own harness said of how it runs**: the permission level it reported
/// (#3787), per chat, as [`HeardOfAChat`]: the mode a task it dispatches starts from, and
/// nothing else. Fed by the hook reports the board takes from the chat, never by a line the
/// chat sends. Whether a chat is attended is its attendance fact's, never this
/// ([`crate::chats::Chats::attendance_of`], T1-22, #6413).
#[derive(Default)]
pub struct TaskModes(std::sync::Mutex<std::collections::HashMap<u32, HeardOfAChat>>);

/// What the app heard of one chat's harness.
#[derive(Debug, Clone, Copy, Default)]
struct HeardOfAChat {
    /// The permission mode it last said it runs in ([`purlis_core::dispatchmode::Heard`]),
    /// which a task it dispatches starts from.
    mode: purlis_core::dispatchmode::Heard,
}

impl TaskModes {
    fn lock(&self) -> std::sync::MutexGuard<'_, std::collections::HashMap<u32, HeardOfAChat>> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// A hook of chat `session` reported, saying which mode its own harness runs in, where it
    /// said one its adapter reads ([`heard_mode`] asks whether it was the chat's own).
    pub fn heard_mode(&self, session: u32, mode: Option<purlis_core::dispatchmode::Reported>) {
        if mode.is_some() {
            self.lock().entry(session).or_default().mode.heard(mode);
        }
    }

    /// **The level a task chat `session` dispatches starts at** (#3787): what its harness
    /// last said, capped at auto. A chat whose harness never said starts its tasks asking.
    pub fn task_level(&self, session: u32) -> purlis_core::dispatchmode::Level {
        self.lock()
            .get(&session)
            .map(|heard| heard.mode)
            .unwrap_or_default()
            .for_a_task()
    }

    /// Chat `session` closed. A chat started again in its place is marked afresh.
    pub fn forget(&self, session: u32) {
        self.lock().remove(&session);
    }
}

/// **A hook report of chat `report.chat`, after the board took it** (#3787): the permission
/// mode it names, kept as that chat's only where it is its own harness speaking
/// ([`purlis_core::dispatchmode::of_its_own_harness`]): not a sub-agent's, and about the
/// conversation the board holds for the chat now. A nested harness's report, or one the board
/// refused, leaves the record as it was.
pub fn heard_mode(held: &Held, report: &purlis_core::hookwire::Report) {
    let now = held.board().conversation(report.chat);
    held.task_modes().heard_mode(
        report.chat,
        purlis_core::dispatchmode::of_its_own_harness(report, now.as_deref()),
    );
}

/// **How chat `session` is taken to run** (R-110, #6410; T1-22, #6413): the attendance fact
/// this app holds for it ([`crate::chats::Chats::attendance_of`]), the one A4 reads, and
/// unattended where it holds none ([`purlis_core::attendance::of_held`]). Never a word of the
/// request, and never a hook payload's mode. Every dispatch reader takes it from here: the
/// handoff path, the dispatch grants, the dispatch-away path and [`attended`].
fn attendance(held: &Held, session: u32) -> purlis_core::dispatchunattended::Attendance {
    purlis_core::attendance::of_held(held.chats().attendance_of(session))
}

/// **Whether a person is at chat `session`** (#1501): judged as a dispatch from it is, by
/// [`attendance`], so the window says nothing on the tab of a chat that runs with its prompts
/// off and the two can never disagree. A chat this app does not have open is nobody's.
pub fn attended(held: &Held, session: u32) -> bool {
    held.chats().recorded_chat(session).is_some()
        && attendance(held, session) == purlis_core::dispatchunattended::Attendance::Attended
}

/// The profiles a launch in `root` offers, with `declared` already read: what a dispatch
/// chooses its profile from.
fn launch_profiles(
    root: &std::path::Path,
    declared: &purlis_core::harness_declaration::Declarations,
) -> (
    purlis_core::profiles::ProfileSet,
    purlis_core::profiles::IgnoreCheck,
) {
    purlis_core::profiles::for_launch_in(root, declared)
}

/// Dispatches what `wanted` describes, a task or a handoff, or says why not in a sentence the
/// asking chat reads (#1436, #1444).
///
/// **The asker is this app's record of the chat whose token the line carried, never the
/// request.** Its persona, its profile, its folder, the name the new chat is told it came
/// from, where it stands in its lineage, whether anybody answers its prompts: each is read
/// here. The request says which persona, what the task is called, which of the project's
/// profiles and the brief; a handoff's says the workspace the work moves to as well
/// ([`Moved`]). Nothing else it says is read.
///
/// **This is where the parts meet**, in the decision's order
/// ([`dispatchdecision::asked_by_a_chat`]): the persona; this machine's policy; the profile
/// ([`purlis_core::personaprofile::for_dispatch`]); the limits in force for the asking chat's
/// workspace and persona, against the lineage as it stands
/// ([`purlis_core::dispatchlimits`]); then the grant. A limit is said before the person is
/// asked for anything.
///
/// **The grant is asked of the one place that gives one**
/// ([`crate::dispatchunattended::request_dispatch`]): covered, and the chat starts holding
/// its own persona's grants and nothing of the asking chat's; not covered, and a chat a person
/// is at has the dispatch held and a Notice raised on its tab, while a chat nobody is at is
/// refused. The person dispatching from a tab needs none.
///
/// **A handoff is the same dispatch** (#1444): one decision, one grant, one start. What it
/// adds is where the chat stands (the workspace it names, created here when the handoff says
/// so and only once it may start), whether a report is owed, and its row in the project's
/// dispatch log. It holds none of the asking chat's grants: the hold a handoff used to carry
/// (D-1362-5) is retired with the prompt it stood beside, and a chat that still holds
/// another's is refused a handoff as it is refused a task.
///
/// **Decided and reserved under one lock** ([`crate::chats::Chats::deciding`]), so asks in
/// flight on other threads cannot each be let past a limit the other is about to fill. The
/// lock is not held while the chat starts.
///
/// **Where it works is one word of the request, resolved here** (#1453,
/// [`dispatchplace::ground`]): another workspace is looked up among the project's own and
/// reached through no link, and a worktree is cut from the repo this app records the asking
/// chat as standing in. Both are asked before the decision, which then holds the dispatch to
/// the limits of the workspace the chat will work in as well as the asking chat's. The
/// worktree itself is cut only once the dispatch is let through and its grant stands, by the
/// brokered route ([`dispatchplace::cut`]), and is taken back where the chat does not start.
fn dispatch_it(
    held: &Held,
    plane: &PlaneId,
    wanted: &Wanted,
    size: Size,
) -> Result<Dispatched, String> {
    dispatch_noting(held, plane, wanted, size).map_err(|not| not.why)
}

/// **Whether the crossing rule stands aside for a chat nobody is at** (#1543): it was started
/// with no sandbox and asks for a persona other than the one it runs with (`runs_with`, as
/// `dispatchgrants::asking_from` read it), so the no-sandbox refusal answers instead
/// ([`purlis_core::dispatchunattended::answer_of`]). The same comparison that refusal makes,
/// so the rule never stands aside for a dispatch the refusal would let through.
///
/// **Only where no seal keeps a grant out of the chat's reach** (ticket T1.1-73): where one
/// does (`dispatchunattended::sealed_here`), a sealed grant covers such a chat, so the
/// refusal does not answer and the crossing rule holds as for a sandboxed chat.
fn crossing_stands_aside(to: Option<&str>, runs_with: Option<&str>, sandboxed: bool) -> bool {
    !sandboxed
        && !purlis_core::dispatchunattended::sealed_here()
        && to.is_some_and(|to| runs_with != Some(to))
}

/// Why a dispatch started nothing ([`dispatch_noting`]).
struct NotDispatched {
    /// The sentence for whoever is on the line for it.
    why: String,
    /// The number of a task that was let through and then did not start (#1497), where its
    /// failed row is written (`crate::unstarted::recorded`). None for every refusal before a
    /// start was tried, for a handoff, and for a start the person's stop refused.
    row: Option<u32>,
}

impl From<String> for NotDispatched {
    /// A refusal before a start was tried: a sentence, and no row.
    fn from(why: String) -> Self {
        Self { why, row: None }
    }
}

/// [`dispatch_it`], saying beside a refusal whether a task that was let through did not start
/// and has its failed row (#1497, [`NotDispatched::row`]). The answer is the same either
/// way: whoever is on the line for it is told why, once.
fn dispatch_noting(
    held: &Held,
    plane: &PlaneId,
    wanted: &Wanted,
    size: Size,
) -> Result<Dispatched, NotDispatched> {
    dispatch_telling(held, plane, wanted, size, &|_, _| {})
}

/// [`dispatch_noting`], **telling `let_through` once the dispatch is let through**, with the number
/// its chat will run under and its persona: every check passed and its slot is reserved, and only
/// its folder and its start are left (#10245).
fn dispatch_telling(
    held: &Held,
    plane: &PlaneId,
    wanted: &Wanted,
    size: Size,
    let_through: &dyn Fn(u32, Option<&str>),
) -> Result<Dispatched, NotDispatched> {
    use crate::dispatchgrants::Requested;
    use purlis_core::dispatchdecision::{By, Decision, Moment};
    use purlis_core::dispatchplace::{self, Ground};
    use purlis_core::dispatchunattended::{self, Attendance};
    use purlis_core::{dispatchgrant, dispatchrecord, handoff, start};

    let root = held.root();
    let from = wanted.chat;
    let not_open = || format!("chat {from} is not one this app has open");
    let asking = held.chats().recorded_chat(from).ok_or_else(not_open)?;
    // What a handoff's request says, held to its rules before anything else is asked.
    let moving = wanted
        .moved
        .as_ref()
        .map(|moved| moving(root, from, moved))
        .transpose()?;
    // The asking chat as the person sees it, which is what the new chat is told (never its
    // number), and a copy, so the note still reads once that chat is closed.
    let asker = held.chats().shown_name(from).ok_or_else(not_open)?;
    // Held to its own rule. The command asked already; asked again because the request is
    // what arrived here, and this name is drawn in a tree and on purlis's own lines. A task
    // needs one; a handoff may go without, and its chat is then called by its number.
    let label = match &wanted.moved {
        None => Some(dispatchdecision::task_name(&wanted.name)?),
        Some(_) => purlis_core::reopen::label(&wanted.name)?,
    };
    // Where the asking chat works, from this app's record of it: what the stamp says, and
    // where the report goes when that chat is gone.
    let workspace = asking
        .cwd
        .as_deref()
        .and_then(|cwd| workspace_of(root, cwd));
    let place = workspace.clone().map_or(Place::PlaneRoot, Place::Workspace);
    // The persona a new chat adopts by default, which a chat that names none runs as.
    let default = start::persona_for_a_new_chat(root);
    let pair = dispatchdecision::pair_of(&asking, wanted.to.as_deref(), default.as_deref());
    // **Where it works** (#1453): the word the dispatch gave, else the persona's own default,
    // against this app's record of where the asking chat stands. Every question that needs no
    // git, asked before anything is decided.
    // A refused place is said to whoever asked, in their words: a chat reads of `--in`, the
    // person of the choice they made in the dialog.
    let said_of_place = |refused: dispatchplace::Refused| match wanted.by {
        By::Chat => refused.say(),
        By::Person => refused.in_window(),
    };
    //
    // **A handoff's workspace is the one it names** (D-T61-2): where its work moves is its own
    // word, checked by [`moving`], and it is given no `--in`. Its persona's default worktree
    // is cut there (#1472). The rule for a chat nobody is at that crosses workspaces is a
    // task's (D-1453-16): a handoff's own is ruling V99f's.
    let ground = match &wanted.moved {
        Some(moved) => dispatchplace::ground_of_a_handoff(
            root,
            &moved.workspace,
            pair.to.as_deref(),
            asking.cwd.as_deref(),
        ),
        None => dispatchplace::asked(wanted.place.as_deref())
            .and_then(|asked| {
                dispatchplace::ground(root, asked, pair.to.as_deref(), asking.cwd.as_deref())
            })
            .map_err(said_of_place)?,
    };
    // A worktree's folder and branch are named for the dispatch, so its record's id is minted
    // now and the record is opened under it once the chat has started.
    // A task has a name; a handoff may give none, and its branch is then called `handoff`.
    let named_for = match &ground {
        Ground::Worktree(repo) => {
            let id = dispatchrecord::mint();
            let task = label.clone().unwrap_or_else(|| "handoff".to_owned());
            let piece = dispatchplace::piece_name(&task, &id);
            Some((id, repo.clone(), piece, task))
        }
        _ => None,
    };
    // **A handoff is held to the limits of the workspace it moves into, as a task sent into
    // one is** (D-T61-7, D-1453-17): they are the project's own configuration, and a handoff
    // has always named a workspace. By the name the folder itself has, where it is there, so
    // a spelling that differs only in case reads the same limits; one a handoff is about to
    // create is read by the name it gives.
    let moves_into = wanted.moved.as_ref().map(|moved| {
        dispatchplace::workspace_folder(root, &moved.workspace)
            .map_or_else(|_| moved.workspace.clone(), |(name, _)| name)
    });
    // **The profile**: the one the dispatch names, else the persona's own, else the asking
    // chat's (#1445). Chosen before the decision, which refuses where there is none, and kept
    // with the read it was chosen from, which is the read the chat is then started from.
    let on = profile_for(
        root,
        asking.profile.as_deref(),
        pair.to.as_deref(),
        wanted.profile.as_deref(),
    );
    // Where the persona's own profile is not offered on this machine, the chat runs on the
    // asking chat's: it is told so under its stamp, and the asking chat in the answer.
    let note = on.chosen.as_ref().ok().and_then(|chosen| chosen.note());
    // And a chat given a worktree is told the branch it is on and that only the person merges
    // it, in purlis's own line under its stamp. **Where it starts sandboxed it is told it cannot
    // commit there** (#1055): a worktree's git data is outside the folder it may write. Read
    // only for a worktree task, which is the one it changes anything for.
    let sandboxed = named_for.is_some() && dispatchplace::starts_sandboxed(root);
    let mut on_a_branch: Vec<String> = named_for
        .iter()
        .map(|(_, repo, piece, _)| match (&wanted.moved, &repo.on) {
            (None, Some(branch)) => dispatchplace::told_on_a_branch(&repo.repo, branch, sandboxed),
            (None, None) => dispatchplace::told_the_chat(&repo.repo, piece, sandboxed),
            (Some(_), _) => dispatchplace::told_the_handed_off_chat(&repo.repo, piece, sandboxed),
        })
        .collect();
    // And one started in another workspace than its asker's is told which is its own: the
    // stamp names the asking chat's (D-1453-28).
    if wanted.moved.is_none()
        && let Some(name) = ground.workspace()
        && workspace.as_deref() != Some(name)
    {
        on_a_branch.push(dispatchplace::told_of_its_workspace(
            name,
            workspace.as_deref(),
        ));
    }
    // A long-running task is told what is different about its report (#3905), in purlis's
    // own line under its stamp.
    if wanted.long_task() {
        on_a_branch.push(handoff::LONG_RUNNING_NOTE.to_owned());
    }
    // Who asked is the one thing the first message says differently on the roads: a chat's
    // brief is a request from that chat, and the person's is what they typed (#1438). A
    // handoff's is the command's own stamp, with the asking chat named the way the person
    // sees it; where it works is the workspace that stamp's command named, so it has no line
    // of `on_a_branch` (D-T61-2).
    let when = jiff::Zoned::now().datetime();
    let message = match (&wanted.moved, wanted.by) {
        (Some(moved), _) => on_a_branch.iter().fold(
            handoff::delivered_noting(&moved.message, &asker, note.as_deref())
                .expect("the stamp was read a moment ago"),
            |message, line| dispatchplace::under_the_stamp(&message, line),
        ),
        (None, By::Chat) => handoff::task_message_telling(
            &asker,
            &place,
            when,
            &wanted.brief,
            note.as_deref(),
            &on_a_branch,
        ),
        (None, By::Person) => handoff::person_task_message_telling(
            &asker,
            &place,
            when,
            &wanted.brief,
            note.as_deref(),
            &on_a_branch,
        ),
    };
    // The command measured this already, with a name standing in for the one written here;
    // measured again because these bytes are about to become a harness's argv.
    if let Some(bad) = handoff::bad_message(&message) {
        return Err(bad.say().into());
    }
    // **A brief is not dispatched a second time across a restart** (#1513): a chat started
    // again since it dispatched a task, which sends the same brief to the same persona while
    // that task still works, is told it is running.
    if wanted.by == By::Chat && wanted.moved.is_none() {
        crate::restored::refuse_twice(held, from, &asking, pair.to.as_deref(), &wanted.brief)?;
    }
    let attended = attendance(held, from);
    // **A chat nobody is at makes no workspace** (D-1444-13): its handoff goes into one that
    // exists. Said before anything is decided, and nothing is created.
    if matches!(attended, Attendance::Unattended)
        && wanted
            .moved
            .as_ref()
            .is_some_and(|moved| moved.create_vision.is_some())
    {
        return Err(dispatchunattended::NO_WORKSPACE_IS_MADE.to_owned().into());
    }
    let asking_as = crate::dispatchgrants::asking_from(&asking, from, asker.clone(), root);
    // **Where the task works** (#1505): the workspace a handoff moves into, else the one the
    // dispatch names or cuts its worktree in, else the asking chat's own; none at the
    // project's root. Each from this app's own record, and it is where the chat is then
    // started, so a grant limited to one workspace is judged against where the work runs.
    let works_in = purlis_core::dispatchwithin::works_in(
        moves_into.as_deref(),
        ground.workspace(),
        workspace.as_deref(),
    )
    .map(str::to_owned);
    // **Before the lock the dispatch is decided under** (#1506): this machine's acceptances
    // of the project's grants are settled against git's history here, where a slow history
    // holds nothing else. Under the lock the grants in force are read by this settling's
    // verdict, and no git runs. One settling per project at a time: asks that arrive
    // together share one.
    purlis_core::dispatcharrival::settle(root);
    // **A chat nobody is at crosses into another workspace only under a grant that already
    // stands** (D-1453-16): the person's on this machine or the project's acknowledged one,
    // read here with no grant of one chat. Its own persona's rule does not carry it across:
    // with nobody to see it, a chat confined to one workspace is not let into another on that
    // rule alone. The person dispatching from its tab is at it.
    //
    // **A handoff that moves the work into another workspace as another persona crosses
    // too**, under the same rule (ADR 0090 items 4 and 13): "any persona" carries a handoff no
    // further than it carries a task. A handoff to the chat's own persona keeps its own rule
    // (it goes into a workspace that exists). Refused, the crossing is kept for the person to
    // read afterwards, as a refusal for lack of a grant is.
    let to_another = pair.to.is_some() && pair.to != pair.asking;
    let crosses_into = match (&wanted.moved, &ground) {
        (None, Ground::Workspace { name, .. }) => Some(name.as_str()),
        // A branch cut in another workspace is a crossing too (#1472).
        (None, Ground::Worktree(repo)) => Some(repo.workspace.as_str()),
        (Some(_), _) if to_another => moves_into.as_deref(),
        _ => None,
    };
    // **A chat this app started with no sandbox is told that first** (#1543): it dispatches
    // to no other persona whatever the grants say (`dispatchunattended`, said in the decision
    // below), so the crossing's sentence, which says a grant naming the pair would carry it,
    // would send it after a grant that carries nothing. The crossing rule still answers for
    // its own persona, which needs no sandbox.
    //
    // **"Another persona" is what that refusal itself compares** (`dispatchunattended`'s
    // `answer_of`): the target against the persona the asking chat runs with, as
    // `asking_as` read it. Never a second read of the project's default persona, which
    // could differ from the one the refusal goes by and let a dispatch the refusal reads as
    // to its own persona past the crossing rule.
    let unsandboxed_to_another = crossing_stands_aside(
        pair.to.as_deref(),
        asking_as.persona.as_deref(),
        held.chats().runs_sandboxed(from),
    );
    if let (Attendance::Unattended, By::Chat, Some(name)) = (attended, wanted.by, crosses_into)
        && workspace.as_deref() != Some(name)
        && !unsandboxed_to_another
    {
        let standing = dispatchgrant::InForce::read(root, Vec::new());
        if let Some(refused) = dispatchplace::nobody_to_ask(
            pair.asking.as_deref(),
            pair.to.as_deref(),
            &standing,
            name,
        ) {
            let road = match wanted.mode() {
                Mode::Task => purlis_core::dispatchaway::Road::Task,
                Mode::Handoff => purlis_core::dispatchaway::Road::Handoff,
            };
            return Err(crate::dispatchaway::refused_crossing(
                held,
                &asking_as,
                pair.to.as_deref(),
                refused.say(),
                (name, road),
            )
            .into());
        }
    }

    // **What the asking chat passes on of its start without the sandbox** (#7612 part 2): where
    // it stands, read here, outside the lock, as the project's policy is; decided below, once the
    // grant stands.
    let pass_on = held.chats().pass_on();
    let standing = pass_on.standing(from);
    let runs_unsandboxed = held.chats().started_unsandboxed(from);
    // A chat that came from a phone passes none on: each of its tasks starts in the sandbox, and
    // nobody is asked about it (#9914).
    let may_pass_on = !asking.from_a_phone
        && standing != purlis_core::sandbox::passon::Standing::Neither
        && runs_unsandboxed;
    let held_by_policy = may_pass_on
        && purlis_core::sandbox::passon::held_by_policy(
            root,
            &purlis_core::sandbox::policy::Locks::of(root),
        )
        .is_some();
    // A policy seen forgets every answer, so lifting it asks again (#9842).
    if held_by_policy {
        pass_on.policy_holds();
    }
    let on_a_pool = may_pass_on && runs_on_a_pool(held, wanted, works_in.as_deref());
    // The root whose answer starts it without the sandbox, where one does.
    let mut passed: Option<u32> = None;

    // **Decided, and its slot reserved, under one lock.** Asks arrive a thread each, and a
    // start takes seconds: two dispatches that each read the counts before either chat was
    // open would both be let past a limit. So the decision and the slot that makes it count
    // are one step, and the lock is let go before anything starts.
    let (to, profile, its, lineage_of_it, number, slot) = {
        let deciding = held.chats().deciding();
        // **Nor under the name of a task of this chat's still open** (#3788): a parent that
        // lost track of a task it unblocked is told the task's number and state, and what to do
        // with it. Under this lock (#3795), so a task let through and still starting counts.
        if let (By::Chat, None, Some(name)) = (wanted.by, &wanted.moved, label.as_deref())
            && let Some(why) = same_name_open(held, from, name, &deciding)
        {
            return Err(why.into());
        }
        // A chat the person is stopping, or one below it, starts no chat (#1448). Under the
        // lock the decision is made under, so it is part of that decision.
        // **A chat's own ask.** The person asking from that chat's tab is not that chat
        // starting one, and may still ask (D-T59-j4).
        if wanted.by == By::Chat && crate::stopping::refuses_a_start(held, from) {
            return Err(crate::stopping::STARTS_NOTHING.to_owned().into());
        }
        // What the decision reads of grants only orders its answer: a limit before a question
        // to the person. A chat nobody is at has no grant of one chat read for it.
        let grants = match attended {
            Attendance::Attended => {
                held.dispatch_grants()
                    .in_force_for(root, &asking_as, works_in.as_deref())
            }
            Attendance::Unattended => {
                dispatchgrant::InForce::read(root, Vec::new()).for_task_in(works_in.as_deref())
            }
        };
        let at_work = crate::dispatched::at_work(held);
        let asked = held.chats().deciding_over(|open, starting| {
            dispatchdecision::asked_by_a_chat(
                root,
                from,
                wanted.to.as_deref(),
                &Moment {
                    open,
                    working: &|chat| starting(chat) || at_work(chat),
                    default: default.as_deref(),
                    grants: &grants,
                    profile: on.chosen.as_ref().err(),
                    by: wanted.by,
                    mode: wanted.mode(),
                    // For a chat nobody is at, a handoff counts toward its running-per-chat
                    // limit as a task does (D-1444-13): nothing else bounds what it opens.
                    counted: match attended {
                        Attendance::Attended => dispatchdecision::Counted::Tasks,
                        Attendance::Unattended => dispatchdecision::Counted::HandoffsToo,
                    },
                    works_in: moves_into.as_deref().or(ground.workspace()),
                    // Read only where a token limit is set, from where no sandboxed chat can
                    // write (#1457).
                    session_tokens: &|| crate::overlimit::session_tokens_now(root, open, from),
                },
            )
        });
        if let Decision::Refused(why) = &asked.decision {
            // **No sandbox is said before a limit** (#1543 l3): a chat nobody is at, started
            // with no sandbox, that asks for another persona is refused that whatever the
            // limits say, so a limit's sentence (wait for a slot) would send it after a slot
            // that carries nothing. Only where the grants' own answer is that refusal: a lock,
            // the person's never and an unread list of nevers keep their places, and a
            // refusal of the policy file is policy's. It refuses the same calls; only the
            // sentence moves.
            if let (dispatchdecision::Refused::Limit(limit), Attendance::Unattended, By::Chat) =
                (why, attended, wanted.by)
                && unsandboxed_to_another
                && !matches!(
                    limit,
                    purlis_core::dispatchlimits::Refused::Off {
                        by: purlis_core::dispatchlimits::Source::PolicyRefused,
                        ..
                    }
                )
                && let Some(to) = asked.to.as_deref()
                && let Some(unsandboxed @ dispatchunattended::Refusal::Unsandboxed(_)) =
                    crate::dispatchunattended::refusal_of(
                        root,
                        &purlis_core::sandbox::policy::Locks::of(root),
                        &asking_as,
                        crate::dispatchunattended::Runs {
                            holds_anothers: asking_as.held,
                            sandboxed: false,
                        },
                        to,
                        works_in.as_deref(),
                    )
            {
                return Err(unsandboxed.say().into());
            }
            // A limit a slot frees is said on the asking chat's row too, until one does
            // (#1498): the person sees why a chat they are not reading dispatched nothing.
            let counted = match attended {
                Attendance::Attended => dispatchdecision::Counted::Tasks,
                Attendance::Unattended => dispatchdecision::Counted::HandoffsToo,
            };
            let works_in = moves_into.as_deref().or(ground.workspace());
            if held.at_limits().refused(
                from,
                (asked.to.clone(), works_in.map(str::to_owned)),
                counted,
                why,
            ) {
                held.rows_changed();
            }
            // Said to whoever asked: a chat reads what to do instead, and the person
            // reading the dialog is not that chat.
            return Err(match (wanted.by, why, &wanted.moved) {
                (By::Person, _, _) => said_to_the_person(why),
                // A handoff names no profile, so a profile the project does not list for
                // the persona is said in a handoff's own words (#1509).
                (By::Chat, dispatchdecision::Refused::Profile(profile), Some(_)) => {
                    profile.said_on(purlis_core::personaprofile::Road::Handoff)
                }
                (By::Chat, _, _) => why.say(),
            }
            .into());
        }
        // Let past every limit: a slot is free for it, and a line its last refusal put on its
        // row goes (#1498).
        held.at_limits().clear(from);
        // The decision refused where no profile was chosen.
        let chosen = on.chosen.as_ref().map_err(|refused| refused.say())?;
        // **No chat is started for another chat on a profile whose own command switches the
        // harness's prompts off**, whoever named it: the dispatch, the persona's definition
        // (which a chat can write), or nobody, where it is the asking chat's own. Said now,
        // before the person is asked for anything.
        if let Some(refused) = asks_nobody(root, &on, chosen, asked.to.as_deref()) {
            return Err(refused.into());
        }
        // **The grant**, where a chat asks for a persona. The person needs none, and a chat
        // on no persona dispatching to none has no pair to grant.
        let its = match (wanted.by, asked.to.as_deref()) {
            (By::Chat, Some(to)) => {
                // As `asking_as` read the chat: the crossing rule above was decided by the
                // same read (#1543).
                match crate::dispatchunattended::request_dispatch_as(
                    held,
                    asking_as.clone(),
                    attended,
                    (to, &wanted.brief),
                    works_in.as_deref(),
                    // What the grant Notice names besides the pair (#1456): the task's name
                    // as the chat gave it, and the profile chosen for it here.
                    // The name is the one checked above, never the request's own.
                    crate::dispatchgrants::Task {
                        name: label.clone(),
                        profile: Some(chosen.profile.clone()),
                        asking_profile: asking.profile.clone(),
                        named_profile: wanted.profile.clone(),
                        handoff: wanted.mode() == Mode::Handoff,
                        runs_on: wanted.runs_on.as_ref().map(|choice| match choice {
                            purlis_core::machine::StartChoice::ThisMachine => {
                                "this machine".to_owned()
                            }
                            purlis_core::machine::StartChoice::Pool(pool) => format!("pool {pool}"),
                        }),
                    },
                ) {
                    Requested::Covered(its) => Some(*its),
                    Requested::NeedsGrant { pending } => {
                        return Ok(Dispatched::Held {
                            from: pair.asking.clone(),
                            to: to.to_owned(),
                            waiting: held.held_dispatches().keep(pending, wanted),
                            pending,
                        });
                    }
                    Requested::Locked(why) => {
                        return Err(dispatchdecision::Refused::Locked(why).say().into());
                    }
                    // Refused for lack of a grant with nobody there: kept for the person
                    // to read afterwards, and the chat is told they will (#1507). **Kept
                    // with the workspace the task would have worked in** (#1505), which is
                    // what the refusal was judged for and what an Allow on the item is then
                    // limited to; never the asking chat's own, where the two differ.
                    Requested::Refused(why) => {
                        return Err(crate::dispatchaway::refused(
                            held,
                            attended,
                            &asking_as,
                            to,
                            why,
                            works_in.as_deref(),
                        )
                        .into());
                    }
                }
            }
            (By::Person, Some(to)) => Some(dispatchgrant::grants_for_a_dispatched_chat(to)),
            (_, None) => None,
        };
        // **A start without the sandbox, passed on** (#7612 part 2): only down an unbroken chain
        // of one persona, by its root's answer. Asked once of the person where nobody has
        // answered yet, and held meanwhile; never asked on a pool or under a policy that holds
        // the sandbox, where it starts sandboxed.
        if may_pass_on {
            use purlis_core::sandbox::passon::{self, Standing, Verdict};
            let root_of = match standing {
                Standing::Root => Some(from),
                Standing::Inherited { root } => Some(root),
                Standing::Neither => None,
            };
            let now = pass_on.now();
            let root_persona = root_of.and_then(|root| pass_on.root_persona(root));
            // Let go by a lapse: it starts sandboxed, as its Ask said, whatever was answered
            // since.
            let lapsed = wanted.lapsed;
            let verdict = passon::verdict(
                &passon::Dispatch {
                    asker: from,
                    by_a_chat: wanted.by == By::Chat,
                    task: wanted.mode() == Mode::Task,
                    runs_unsandboxed,
                    standing,
                    asking_as: asking_as.persona.as_deref(),
                    to: asked.to.as_deref(),
                    root_persona: root_persona.as_deref(),
                    on_a_pool,
                    held_by_policy,
                },
                root_of.and_then(|root| pass_on.question(root)),
                now,
            );
            match verdict {
                Verdict::Waits { root } => {
                    let name = label.as_deref().unwrap_or(&wanted.name);
                    // Its root's run may have ended since: then it is no question, and the task
                    // starts sandboxed.
                    if pass_on.wait(root, wanted, name, now) {
                        held.rows_changed();
                        // Asks counts it (#9839).
                        held.chats().asks_may_have_moved();
                        return Ok(Dispatched::WaitsOnThePerson {
                            to: asked.to.clone().unwrap_or_default(),
                        });
                    }
                }
                Verdict::Unsandboxed { root } if !lapsed => passed = Some(root),
                Verdict::Unsandboxed { .. } | Verdict::Sandboxed(_) => {}
            }
        }
        // **The last step: memory** (#1467, [`dispatchdecision::waits`]). Every check let it
        // through and its grant stands; while this machine is short on memory it waits, and is
        // decided again once memory frees. Nothing is reserved or created for it meanwhile.
        if let Some(dispatchdecision::Waits::Memory) =
            dispatchdecision::waits(wanted.by, held.held_dispatches().memory().read())
        {
            return Ok(Dispatched::WaitsOnMemory { to: asked.to });
        }
        let its_lineage = HandedFrom {
            // The asking chat's id, from this app's record of it (#872): the link that holds
            // once its number is dealt again or the record is read elsewhere.
            id: asked.asker,
            chat: from,
            name: asker,
            // A task is filed where the asking chat works, by this app's record of it. A
            // handoff says where it left from in its stamp, which was read and held above.
            workspace: moving
                .as_ref()
                .map_or(place, |moving| moving.left_from.clone()),
            // A handoff owes nothing: one that asked for a report was dispatched as a task
            // (#1519).
            report: match &wanted.moved {
                Some(_) => Owed::Nothing,
                None => Owed::Due,
            },
            mode: wanted.mode(),
            depth: asked.depth,
            root: asked.root,
            // Who is above it, from this app's record of the asking chat (#1521).
            above: asked.above,
            by_person: wanted.by == By::Person,
            // A chat's own task, as it asked (#3905).
            long: wanted.long_task(),
            // Never looser than the chat that asked (Q308a, Q308b): its policy, as the decision
            // read it from this app's record of it.
            policy: asked.policy,
        };
        // Its number is dealt here, so the slot is the chat it is about to be.
        let number = held.chats().sessions().deal();
        let slot = held.chats().reserve(
            number,
            Chat {
                name: number.to_string(),
                // Its task's name, so a dispatch under the same name while it starts is
                // refused as one it already has open (#3795).
                label: label.clone(),
                profile: Some(chosen.profile.clone()),
                persona: asked.to.clone(),
                from: Some(its_lineage.clone()),
                ..Default::default()
            },
        );
        (
            asked.to,
            chosen.profile.clone(),
            its,
            its_lineage,
            number,
            slot,
        )
    };
    let through = LetThrough {
        asking,
        workspace,
        moving,
        ground,
        named_for,
        label,
        message,
        note,
        sandboxed,
        declared: on.declared,
        launch: on.launch,
        to,
        profile,
        its,
        lineage_of_it,
        number,
        passed,
        // **A task starts in its asking chat's mode, capped at auto** (#3787): as the app heard it
        // from that chat's own harness, never as the dispatch says. A handoff's chat is the
        // person's to read, and starts in its harness's default.
        task_level: match wanted.mode() {
            Mode::Task => held.task_modes().task_level(from),
            Mode::Handoff => purlis_core::dispatchmode::Level::Asks,
        },
    };
    // **The disk its folder would be cut on** (#8208, design §5.5): below its floor a chat's task
    // waits, whole and let through, and nothing is created for it. A handoff and the person's own
    // ask are never held.
    let waits = through.to_wait(held, wanted, &asking_as);
    let _slot = match crate::diskwait::gate(held, waits, slot)? {
        Some(slot) => slot,
        None => {
            return Ok(Dispatched::WaitsForDisk {
                number: through.number,
                persona: through.to,
            });
        }
    };
    let_through(through.number, through.to.as_deref());
    from_the_cut(held, plane, wanted, through, size)
}

/// **A dispatch that was let through**, with its number dealt and its slot held: everything its
/// cut and its start need. Made by [`dispatch_telling`], or put together again for a task that
/// waited for disk ([`start_waiting`]).
struct LetThrough {
    /// This app's record of the asking chat.
    asking: Chat,
    /// The workspace the asking chat works in.
    workspace: Option<String>,
    moving: Option<Moving>,
    ground: purlis_core::dispatchplace::Ground,
    /// For a folder of its own: the dispatch's id, the clone, the folder's name and the task's.
    named_for: Option<(String, purlis_core::dispatchplace::Repo, String, String)>,
    label: Option<String>,
    message: String,
    note: Option<String>,
    sandboxed: bool,
    declared: purlis_core::harness_declaration::Declarations,
    launch: (
        purlis_core::profiles::ProfileSet,
        purlis_core::profiles::IgnoreCheck,
    ),
    to: Option<String>,
    profile: String,
    its: Option<purlis_core::dispatchgrant::Dispatched>,
    lineage_of_it: HandedFrom,
    number: u32,
    /// The root whose answer starts it without the sandbox, where one does.
    passed: Option<u32>,
    task_level: purlis_core::dispatchmode::Level,
}

impl LetThrough {
    /// **It as a task that waits for disk** (#8208), where it is one that may: a chat's own task,
    /// given a folder of its own, and tasks wait at all. `None` for every other dispatch, which no
    /// disk holds. `asking_as` is who asked, as the decision read it.
    fn to_wait(
        &self,
        held: &Held,
        wanted: &Wanted,
        asking_as: &crate::dispatchgrants::Asking,
    ) -> Option<purlis_core::diskwait::Waiting> {
        let (id, repo, _, task) = self.named_for.as_ref()?;
        if wanted.by != dispatchdecision::By::Chat
            || wanted.moved.is_some()
            || !purlis_core::sweep::tasks_wait_for_disk()
        {
            return None;
        }
        let let_by = match self.to.as_deref() {
            Some(to) => crate::dispatchgrants::let_by(held, asking_as, to, Some(&repo.workspace)),
            None => purlis_core::diskwait::LetBy::Standing,
        };
        Some(purlis_core::diskwait::Waiting {
            chat: Chat {
                name: self.number.to_string(),
                number: Some(self.number),
                label: Some(task.clone()),
                profile: Some(self.profile.clone()),
                persona: self.to.clone(),
                from: Some(self.lineage_of_it.clone()),
                runs_on: wanted.runs_on.clone(),
                task_level: self.task_level,
                from_a_phone: self.asking.from_a_phone,
                ..Default::default()
            },
            id: id.clone(),
            brief: wanted.brief.clone(),
            message: self.message.clone(),
            repo: repo.clone(),
            start: wanted.start.clone(),
            passed: self.passed,
            asking_as: asking_as.persona.clone(),
            let_by,
            pool: crate::restored::ran_on_a_pool(held, &self.asking),
            since: jiff::Timestamp::now(),
        })
    }

    /// **Task `task`, which waited for disk, let through as it was**, and what its ask wanted.
    /// `None` where its record names no asking chat or no profile, which this app never writes.
    fn waited(held: &Held, task: purlis_core::diskwait::Waiting) -> Option<(Wanted, LetThrough)> {
        use purlis_core::dispatchplace;

        let root = held.root();
        let number = task.number();
        let name = task.name().to_owned();
        let chat = task.chat;
        let lineage_of_it = chat.from?;
        let profile = chat.profile?;
        let wanted = Wanted {
            chat: lineage_of_it.chat,
            to: chat.persona.clone(),
            name: name.clone(),
            brief: task.brief,
            profile: Some(profile.clone()),
            place: None,
            by: dispatchdecision::By::Chat,
            moved: None,
            long: lineage_of_it.long,
            runs_on: chat.runs_on,
            start: task.start,
            lapsed: false,
        };
        // As the asking chat runs now, where it is still open.
        let task_level = match held.chats().recorded_chat(wanted.chat) {
            Some(_) => held.task_modes().task_level(wanted.chat),
            None => chat.task_level,
        };
        // A start without the sandbox is passed on only while it still may be (#7612 part 2): the
        // root's answer ends with its run, and no policy holds the sandbox since.
        let pass_on = held.chats().pass_on();
        let passed = task.passed.filter(|root_chat| {
            pass_on.question(*root_chat).is_some_and(|question| {
                question.answer == Some(purlis_core::sandbox::passon::Answer::Run)
            }) && pass_on.root_persona(*root_chat).is_some()
                && pass_on.root_persona(*root_chat) == chat.persona
                && purlis_core::sandbox::passon::held_by_policy(
                    root,
                    &purlis_core::sandbox::policy::Locks::of(root),
                )
                .is_none()
                && !runs_on_a_pool(held, &wanted, Some(&task.repo.workspace))
        });
        let declared = purlis_core::harness_declaration::read(root);
        let launch = launch_profiles(root, &declared);
        let piece = dispatchplace::piece_name(&name, &task.id);
        let through = LetThrough {
            asking: Chat {
                from_a_phone: chat.from_a_phone,
                ..Default::default()
            },
            workspace: workspace_named(&lineage_of_it.workspace),
            moving: None,
            ground: dispatchplace::Ground::Worktree(task.repo.clone()),
            named_for: Some((task.id, task.repo, piece, name.clone())),
            label: Some(name),
            message: task.message,
            note: None,
            sandboxed: dispatchplace::starts_sandboxed(root),
            declared,
            launch,
            its: chat
                .persona
                .as_deref()
                .map(purlis_core::dispatchgrant::grants_for_a_dispatched_chat),
            to: chat.persona,
            profile,
            lineage_of_it,
            number,
            passed,
            task_level,
        };
        Some((wanted, through))
    }
}

/// The workspace `place` names; none at the project's root.
fn workspace_named(place: &Place) -> Option<String> {
    match place {
        Place::Workspace(name) => Some(name.clone()),
        Place::PlaneRoot => None,
    }
}

/// **Cuts and starts a dispatch that was let through** (`through`): its workspace where a handoff
/// makes one, its record, its folder and its chat. What [`dispatch_telling`] ends with, and where
/// a task that waited for disk goes on from ([`start_waiting`]).
fn from_the_cut(
    held: &Held,
    plane: &PlaneId,
    wanted: &Wanted,
    through: LetThrough,
    size: Size,
) -> Result<Dispatched, NotDispatched> {
    use purlis_core::dispatchdecision::By;
    use purlis_core::dispatchplace::{self, Ground};
    use purlis_core::dispatchunattended::{self, Inherited};
    use purlis_core::{dispatchrecord, start};
    use purlis_session_protocol::steps;

    let root = held.root();
    let from = wanted.chat;
    let LetThrough {
        asking,
        workspace,
        moving,
        ground,
        named_for,
        label,
        message,
        note,
        sandboxed,
        declared,
        launch,
        to,
        profile,
        its,
        lineage_of_it,
        number,
        passed,
        task_level,
    } = through;
    // A refused place is said to whoever asked, in their words.
    let said_of_place = |refused: dispatchplace::Refused| match wanted.by {
        By::Chat => refused.say(),
        By::Person => refused.in_window(),
    };
    // **Now, and only now, a handoff's workspace is made** where the handoff says to make it:
    // it may start, so a handoff that was refused or waits on the person has created nothing.
    let created = match &wanted.moved {
        Some(Moved {
            workspace: ws,
            create_vision: Some(vision),
            ..
        }) => {
            create_it(root, ws, vision)?;
            true
        }
        _ => false,
    };
    // **From here the dispatch was let through, and a task that starts no chat is a failed
    // row under the chat that asked** (#1497): what it was, kept for the two places below
    // where a start can still be refused. A chat's own task only. The person's is answered in
    // the dialog they asked from, with what they typed still in it, and a handoff is not a
    // task.
    let unstarted = (wanted.moved.is_none() && wanted.by == By::Chat)
        .then(|| label.clone())
        .flatten()
        .map(|name| crate::unstarted::Unstarted {
            asker: from,
            number,
            name,
            persona: to.clone(),
            profile: Some(profile.clone()),
            by_person: false,
            brief: wanted.brief.clone(),
            workspace: ground.workspace().map(str::to_owned).or(workspace.clone()),
            folder: None,
            id: named_for.as_ref().map(|(id, _, _, _)| id.clone()),
            worktree: None,
            was: None,
        });
    // **Its record, before the cut** (#1472): opened now, under the id its worktree is named
    // for, so an app that quits between the cut and the start leaves a worktree a dispatch
    // lists. The chat it will be has its number and no id yet. Written over once it starts,
    // or by the record of a start that did not happen; taken back where neither is written.
    if let Some((id, repo, piece, task)) = &named_for {
        let recorded = early_record(
            held,
            (id, &lineage_of_it, number),
            to.as_ref(),
            (task, repo, piece),
            &EarlyFacts {
                profile: &profile,
                workspace: ground.workspace().map(str::to_owned).or(workspace.clone()),
                brief: &wanted.brief,
                by_person: wanted.by == By::Person,
                handoff: wanted.moved.as_ref().map(|_| label.clone()),
            },
        );
        // A task that waited for disk is its dispatch's record's from now (#8208). Where none was
        // written, it is still kept as one that waits until its start ends.
        if recorded {
            held.chats().waits_for_disk_no_more(number);
        }
    }
    // **The worktree, cut now and by the app** (#1453): the dispatch is let through and its
    // grant stands, so this is the first moment anything is written for it. By the brokered
    // route, under purlis's own name for it, used exactly or refused.
    let (cut, isolation) = match &named_for {
        Some((id, repo, _, task)) => {
            // Read only where git is about to run: it asks git for the operator's identity.
            let isolation = crate::gitbroker::isolation();
            // Timed, and named to whoever watches the start (#10245).
            let step = steps::begin(steps::Name::WorktreeCut);
            let cut = dispatchplace::cut(root, repo, task, id, &isolation)
                .map_err(said_of_place)
                // A worktree that could not be cut is a start that did not happen.
                .map_err(|why| {
                    let row = unstarted
                        .as_ref()
                        .and_then(|task| crate::unstarted::recorded(held, task, &why))
                        .map(|_| number);
                    if row.is_none() {
                        crate::dispatches::withdrawn(held, id);
                    }
                    NotDispatched { row, why }
                })?;
            step.done();
            (Some(cut), Some(isolation))
        }
        None => (None, None),
    };
    // Where the chat starts: its worktree, the workspace named, or the asking chat's folder.
    // A handoff's chat stands in the workspace the work moved to, not beside the asking chat.
    let cwd = match (&cut, &ground, &moving) {
        (Some(cut), _, _) => Some(cut.path.clone()),
        (None, Ground::Workspace { folder, .. }, _) => Some(folder.clone()),
        (None, Ground::Asker { .. } | Ground::Worktree(_), Some(moving)) => {
            Some(moving.dir.clone())
        }
        (None, Ground::Asker { .. } | Ground::Worktree(_), None) => asking.cwd.clone(),
    };
    // The folder is settled now: a row for a start refused from here on says where.
    let unstarted = unstarted.map(|task| crate::unstarted::Unstarted {
        folder: cwd.clone(),
        ..task
    });
    // What the chat starts on, for the one function every persona chat's start goes through.
    let its_profile = launch.0.get(&profile).cloned();
    // The slot is let go when this returns: the chat is open by then and counts for itself,
    // or its start was refused and nothing does.
    // The chain above the new chat as its record keeps it: what its first start reads, as
    // every later one does (#2071, `chats::made_of`).
    let chain_above = lineage_of_it.above.clone();
    // **Passed its root's start without the sandbox** (#7612 part 2): said before it starts, so
    // its start is read as a task that inherited it and never as a root, and audited as the
    // person's opt-out with where it came from.
    if let Some(root) = passed {
        held.chats().pass_on().inherits(number, root);
    }
    let passed_on = passed.map(|root| purlis_core::sandbox::OptOut {
        reason: Some(crate::passon::passed_on_reason(root, from)),
    });
    let started = start_on(
        held,
        plane,
        |name| {
            // **Its sandbox is what the project compiles for its own persona in that folder**
            // (`start::ready`), as for any chat of that persona started there: nothing of the
            // asking chat's is carried, and no folder but its own is added for it (#1453).
            // How it is made (#2071), as its record will say at every later start: the
            // person's, asked for from a tab; else asked for by `asking`, as a handoff or a
            // dispatch, through the chain above it.
            let made = if wanted.by == By::Person {
                purlis_core::sandbox::Made::Window
            } else {
                purlis_core::sandbox::Made::Asked {
                    how: if wanted.mode() == Mode::Handoff {
                        purlis_core::sandbox::Asking::Handoff
                    } else {
                        purlis_core::sandbox::Asking::Dispatch
                    },
                    above: chain_above,
                    from_a_phone: asking.from_a_phone,
                }
            };
            let start = start::Start {
                cwd,
                ..dispatchdecision::start_for(&asking, its, profile, name, made)
            };
            match to.as_deref() {
                // **The joined start** (#1446): whatever the start held of the asking chat's
                // is dropped here, and a profile that asks nobody is refused here too.
                // Asked as `[policy] mode` runs (Q308b).
                Some(target) => dispatchunattended::start_of_a_persona_chat_in(
                    root,
                    None,
                    start,
                    target,
                    its_profile.as_ref().map(|profile| Inherited {
                        profile: &profile.name,
                        command: &profile.command,
                    }),
                ),
                // A chat on no persona dispatching to none: nothing of a persona to hold.
                None => Ok(start),
            }
            // Its root's answer, put on after the joined start dropped every opt-out of the
            // asking chat's (#7612 part 2).
            .map(|start| match &passed_on {
                Some(opt_out) => start::Start {
                    without_sandbox: Some(opt_out.clone()),
                    ..start
                },
                None => start,
            })
        },
        &Opening {
            message: &message,
            brief: &wanted.brief,
            label,
            from: lineage_of_it,
            // The workspace it works in, which is where it is filed and what its record says:
            // the one a handoff moved the work to, or the one a task's place names.
            workspace: match &wanted.moved {
                // By the folder's own name where its branch was cut there.
                Some(moved) => ground
                    .workspace()
                    .map(str::to_owned)
                    .or_else(|| Some(moved.workspace.clone())),
                None => ground.workspace().map(str::to_owned).or(workspace.clone()),
            },
            number: Some(number),
            by_person: wanted.by == By::Person,
            runs_on: wanted.runs_on.clone(),
            id: named_for.as_ref().map(|(id, _, _, _)| id.clone()),
            worktree: cut.as_ref().map(|cut| dispatchrecord::Worktree {
                repo: cut.repo.clone(),
                piece: cut.piece.clone(),
                branch: Some(cut.branch.clone()),
                there_before: cut.was.there_before(),
                removed: None,
                kept: Vec::new(),
                rest: purlis_core::unknownkeys::Unknown::default(),
            }),
            task_level,
            short_task: wanted.mode() == Mode::Task && !wanted.long_task(),
        },
        (&declared, &launch),
        size,
    )
    .map_err(|why| match &wanted.moved {
        // A handoff that half-happened says so, the way Python's `NOTHING_ELSE` does.
        Some(moved) if created => format!(
            "{why} The workspace '{}' was created and stays; no chat was opened.",
            moved.workspace
        ),
        _ => why,
    });
    // What is still on the disk of a worktree that could not be taken back whole (#1497): the
    // record of a task that did not start names it, so the person can find it.
    let mut left_behind = None;
    let still_there = |cut: &purlis_core::chatpiece::Cut| dispatchrecord::Worktree {
        repo: cut.repo.clone(),
        piece: cut.piece.clone(),
        branch: Some(cut.branch.clone()),
        there_before: cut.was.there_before(),
        removed: None,
        kept: Vec::new(),
        rest: purlis_core::unknownkeys::Unknown::default(),
    };
    let started = match (started, &cut, &isolation) {
        (Ok(arrived), _, _) => Ok(arrived),
        // **A start that did not happen takes its worktree back**: nothing has written to it,
        // so git's safe removal takes the folder and the branch, and what could not be taken
        // back is said after the start's own sentence.
        (Err(refused), Some(cut), Some(isolation)) => {
            use purlis_core::chatpiece::Undone;
            // Timed, and never named to who watches the start: the stage it stopped at is the
            // one before this (#10245).
            let step = steps::current()
                .without_start()
                .run(|| steps::begin(steps::Name::WorktreeTakeBack));
            let undone = dispatchplace::take_back(root, cut, isolation);
            if undone.is_ok() {
                step.done();
            }
            Err(match undone {
                Ok(Undone::Gone) => refused,
                Ok(Undone::BranchKept) => {
                    left_behind = Some(still_there(cut));
                    format!(
                        "{refused} Its folder was taken back, and git kept the branch {} in {}.",
                        cut.branch, cut.repo
                    )
                }
                Err(kept) => {
                    left_behind = Some(still_there(cut));
                    format!(
                        "{refused} The branch {} cut for it in {} could not be taken back: {kept}",
                        cut.branch, cut.repo
                    )
                }
            })
        }
        (Err(refused), _, _) => Err(refused),
    };
    let arrived = match started {
        Ok(arrived) => arrived,
        // **And a task that did not start is a failed row under the chat that asked**
        // (#1497), with the whole of why. The deciding lock was let go before the start.
        //
        // **A start the person's stop refused is not a failed start** (D-T59-j4, #1448): the
        // stop says what happened to the chats below it, and one of the two places that
        // answer it had started a program and ended it. No row is written for it.
        Err(why) => {
            // It is no task that inherited anything: it did not start (#7612 part 2).
            held.chats().pass_on().ended(number);
            let stopped = why.starts_with(crate::stopping::STARTS_NOTHING);
            let row = unstarted
                .filter(|_| !stopped)
                .map(|task| crate::unstarted::Unstarted {
                    worktree: left_behind,
                    ..task
                })
                .and_then(|task| crate::unstarted::recorded(held, &task, &why))
                .map(|_| number);
            // No record of a start that did not happen was written over the one before the
            // cut: it is taken back, as its worktree was (#1472).
            if row.is_none()
                && let Some((id, ..)) = &named_for
            {
                crate::dispatches::withdrawn(held, id);
            }
            return Err(NotDispatched { why, row });
        }
    };
    debug_assert_eq!(arrived.persona, to);
    if let Some(cut) = &cut {
        // Logged `claimed` once its chat has started, as a writing chat's branch is, and
        // credited to that chat by this app's number for it.
        let who = purlis_core::pieces::Who::here(
            held.config(),
            Some(arrived.session.to_string()),
            arrived.persona.clone(),
        )
        // By its stable id too: what its branch folder's one live writer is named by (#3901).
        .for_chat(held.chats().id_of(arrived.session));
        if purlis_core::chatpiece::claim(root, cut, &who, jiff::Timestamp::now()).is_none() {
            tracing::warn!("purlis: a dispatch's worktree was not logged as claimed");
        }
    }
    // What the asking chat is told beside the start: a profile that fell back, a persona's
    // default worktree that gave way, and what the cut found (a dirty clone's changes stay
    // behind).
    let fell_back = match (&ground, to.as_deref()) {
        (
            Ground::Asker {
                gave_way: Some(why),
            },
            Some(persona),
        ) => Some(match &wanted.moved {
            None => dispatchplace::fell_back_note(persona, why),
            Some(moved) => dispatchplace::handoff_fell_back_note(persona, &moved.workspace),
        }),
        _ => None,
    };
    // A second task in the same folder, with no branch of its own, is named beside the first
    // (#1511, V100-68), whichever chat asked for it (#1534): there are no file locks. The
    // person who chose the place in the window read it in the dialog, and reads it on the
    // asking chat's tab.
    let sharing = match (&wanted.moved, wanted.by) {
        (None, By::Chat) => crate::taskchanges::shares_a_folder(held, arrived.session, false),
        _ => None,
    };
    // A branch folder another live chat holds (#3901): the task is told who, before its first
    // commit there is refused.
    let claimed = match (&wanted.moved, &cut) {
        (None, None) => held_by_another(held, arrived.session),
        _ => None,
    };
    let cant_report = cant_report_note(&arrived);
    let noted: Vec<String> = note
        .into_iter()
        .chain(fell_back)
        .chain(sharing)
        .chain(claimed)
        .chain(cant_report)
        // A handoff's answer has no line of its own for where the chat works: its note says
        // the branch (#1472).
        .chain(
            cut.iter()
                .filter(|_| wanted.moved.is_some())
                .map(|cut| format!("it works {}", dispatchplace::said_of_a_handoffs_branch(cut))),
        )
        .chain(cut.iter().flat_map(|cut| {
            cut.notes
                .iter()
                .map(purlis_core::worktree::Note::in_window)
                .map(|note| note.trim_end_matches('.').to_owned())
        }))
        .collect();
    // Said only where it is not simply the asking chat's folder.
    let works = match (&ground, &cut) {
        _ if wanted.moved.is_some() => None,
        (Ground::Asker { .. }, None) => None,
        (Ground::Worktree(repo), _) if workspace.as_deref() != Some(repo.workspace.as_str()) => {
            Some(format!(
                "in workspace '{}', {}",
                repo.workspace,
                dispatchplace::said_to_the_asker(&ground, cut.as_ref(), sandboxed)
            ))
        }
        _ => Some(dispatchplace::said_to_the_asker(
            &ground,
            cut.as_ref(),
            sandboxed,
        )),
    };
    // No row in the project's dispatch log (#1457): the handoff's record is this app's.
    Ok(Dispatched::Started {
        it: Box::new(arrived),
        note: (!noted.is_empty()).then(|| noted.join("; ")),
        works,
    })
}

/// **Where chat `task` was started in a branch folder another live chat holds** (#3901), what
/// the dispatch warns of, naming the holder: purlis will refuse the task's commit, update and
/// push there until that chat hands it over. `None` anywhere else.
fn held_by_another(held: &Held, task: u32) -> Option<String> {
    let at = held.chats().chat_at(task)?;
    let cwd = at.cwd?;
    let piece = purlis_core::worktree::locate(held.root(), &cwd)?;
    let live = crate::gitbroker::live_chats(held);
    match purlis_core::piececlaim::writer(
        held.root(),
        &piece,
        at.id.as_deref(),
        Some(&live),
        purlis_core::piececlaim::Act::Write,
    ) {
        purlis_core::piececlaim::Writer::Refused(why) => Some(format!(
            "the folder it works in is held by another chat, so its writes there will be \
             refused: {}",
            why.trim_end_matches(". Nothing was done")
        )),
        _ => None,
    }
}

/// The todo a handoff the person allowed records in the workspace it moved to (#1471), as the
/// command records one for a handoff that opened at once (`purlis_core::handoff::todo_text`):
/// the brief's title and where it came from, read off the stamp this app checked, never the
/// brief itself. One already open about the same work is not written twice. Answers what went
/// wrong, in a sentence for the asking chat, or nothing.
fn held_handoff_todo(held: &Held, moved: &Moved) -> Option<String> {
    let read = purlis_core::handoff::stamped(&moved.message)?;
    let source = read.place()?;
    let text = purlis_core::handoff::todo_text(read.brief, read.chat, &source);
    let target = match purlis_core::workspaces::Plane::open(held.root()).workspace(&moved.workspace)
    {
        Ok(target) => target,
        Err(why) => {
            return Some(format!(
                "its todo could not be recorded ({})",
                purlis_core::personas::one_line(&why.to_string())
            ));
        }
    };
    if target.todo_for_the_same_work(&text).is_some() {
        return None;
    }
    target
        .add_todo(&text, jiff::Zoned::now().datetime())
        .err()
        .map(|why| {
            format!(
                "its todo could not be recorded in '{}' ({})",
                moved.workspace,
                purlis_core::rewrite::os_words(&why)
            )
        })
}

/// **The person answered a dispatch that waited on them** (#1437): the grants store hands
/// each answer here ([`crate::dispatchgrants::Store::answers_with`]).
///
/// Allowed: the dispatch that was held is asked for again, as it was first asked, and is
/// decided again at this moment, under the lock, against the limits and the chats as they
/// stand now. Kept blocked: nothing starts. Either way the asking chat's command returned
/// long ago, so it is told on its next turn, as it is told a report
/// ([`purlis_core::handback::Answered`]), and nothing is typed into it. **But a task that was
/// allowed and did not start** is told as a task's failed report is (#1497,
/// `crate::unstarted::allowed`): that one may be typed the line a landed report types.
///
/// **Only what was held starts.** The brief is the one this app kept under the store's own
/// number when the Notice was raised, never the store's shown copy and never a later ask's.
pub fn answered(
    held: &Held,
    plane: &PlaneId,
    answer: &crate::dispatchgrants::Answered,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) {
    use purlis_core::handback::Answered;

    let Some(wanted) = held.held_dispatches().take(answer.pending.id) else {
        return;
    };
    if answer.asker_closed {
        went_with_its_asker(held, &wanted, &answer.pending);
        return;
    }
    let pair = format!(
        "{} to {}",
        answer
            .pending
            .asking
            .persona
            .as_deref()
            .unwrap_or("this chat"),
        answer.pending.target
    );
    // Where the start itself was refused, its failed row is written already (#1497).
    let mut row = None;
    let (how, detail) = if answer.allowed.is_none() {
        // Listed on the Dispatches tab, which has no record of it (#1456).
        held.held_dispatches().kept_blocked(wanted.clone());
        its_token_decided_afresh(held, &wanted);
        (Answered::KeptBlocked, pair)
    } else {
        match dispatch_noting(held, plane, &wanted, STARTING) {
            Ok(Dispatched::Started { it, note, works }) => {
                let detail = started_after_holding(held, &wanted, &it, (note, works));
                crate::dispatched::started(held, it.session);
                arrived(*it);
                (Answered::Started, detail)
            }
            // Allowed a moment ago and not covered now: the pair changed in between (the grant
            // was taken back, or the chat no longer asks as the persona it was allowed for).
            // Deciding it again raised a new question for the person; that one is taken back
            // out, so the chat is not told "not started" while a Notice that would start it
            // waits on its tab.
            Ok(Dispatched::Held { pending, .. }) => {
                held.held_dispatches().take(pending);
                held.dispatch_grants().withdraw(pending);
                (
                    Answered::NotStarted,
                    format!(
                        "the grant for {pair} no longer covers this dispatch. Dispatch it \
                         again, and the person is asked"
                    ),
                )
            }
            // **Allowed, and the machine is short on memory** (#1467): it waits, as one let
            // through at once does, and is decided again once memory frees, its grant asked
            // again with the rest (D-1467-6): a grant the person kept still covers it, and
            // one they took back meanwhile is not gone round. The chat is told now that it
            // waits (#1617), and again when it starts or gives up, as it would have been.
            Ok(Dispatched::WaitsOnMemory { .. }) => match waits_on_memory(held, &wanted) {
                Ok(()) => {
                    held.dispatch_grants().end_once(answer.pending.id);
                    tell_the_asker(
                        held,
                        &wanted,
                        Answered::WaitingOnMemory,
                        &still_short_after_the_wait(),
                    );
                    return;
                }
                Err(why) => (Answered::NotStarted, why),
            },
            // **Allowed, and it now waits on the person's answer on the sandbox** (#7612 part
            // 2): held there, and started on that answer, which tells the chat then.
            Ok(Dispatched::WaitsOnThePerson { .. }) => {
                held.dispatch_grants().end_once(answer.pending.id);
                return;
            }
            Ok(Dispatched::WaitsForDisk { number, persona }) => {
                held.dispatch_grants().end_once(answer.pending.id);
                waits_for_disk_late(held, &wanted, number, persona);
                return;
            }
            Err(not) => {
                row = not.row;
                (Answered::NotStarted, not.why)
            }
        }
    };
    // **Whatever one start the person's answer carried ends here**, on every arm: started,
    // held again, or refused before it reached the grant store. It was for this dispatch as
    // they read it, so nothing of it is left for a later ask with another brief.
    held.dispatch_grants().end_once(answer.pending.id);
    if how == Answered::NotStarted {
        not_started_after_holding(
            held,
            &wanted,
            Some(answer.pending.target.clone()),
            row,
            &detail,
        );
        return;
    }
    // A handoff is told in the app's word on a held dispatch, and that is all: it is no task,
    // so nothing here says a task failed (a task took the road above, `unstarted::allowed`,
    // which flags the chat that asked by the task's own record).
    tell_the_asker(held, &wanted, how, &detail);
}

/// **A dispatch heard from a pool, which the person approved** (`crate::runnerdispatches`):
/// decided now as the dispatch of a chat of this machine is, against the limits, grants and
/// chats as they stand, so one to another persona still waits on its grant. The asking chat is
/// told what became of it on its next turn; what the window says of it is answered.
pub(crate) fn start_approved(
    held: &Held,
    plane: &PlaneId,
    (wanted, to): (&Wanted, Option<String>),
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> String {
    let ended = dispatch_noting(held, plane, wanted, STARTING);
    settled(held, (wanted, to, None), ended, arrived)
}

/// **What became of a dispatch whose command returned before it was `ended`** ([`start_approved`],
/// [`behind`]): the asking chat is told on its next turn, its start token keeps the outcome, and
/// what the window says of it is answered. `told` is the number that command was answered with,
/// where it was: a task that did not start is a failed row under it.
fn settled(
    held: &Held,
    (wanted, to, told): (&Wanted, Option<String>, Option<u32>),
    ended: Result<Dispatched, NotDispatched>,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) -> String {
    use purlis_core::handback::Answered;
    match ended {
        Ok(Dispatched::Started { it, note, works }) => {
            let detail = started_after_holding(held, wanted, &it, (note, works));
            crate::dispatched::started(held, it.session);
            let said = format!("Started chat {}.", it.session);
            arrived(*it);
            tell_the_asker(held, wanted, Answered::Started, &detail);
            said
        }
        // Its grant is asked for in the Inbox now, as for any dispatch: that answer
        // starts it, or tells the chat it was kept blocked.
        Ok(Dispatched::Held { waiting: None, .. }) => {
            "It now waits on a dispatch grant, asked in the Inbox.".to_owned()
        }
        // Not kept: the person is asked about the pair for an earlier task already, so nothing
        // of this one will start, and its chat is told so.
        Ok(Dispatched::Held {
            waiting: Some(first),
            ..
        }) => {
            let why = format!(
                "the person is already asked about this pair for '{first}', so it was not \
                 started; dispatch it again once that is answered"
            );
            not_started_as(held, wanted, to, (None, told), &why);
            why
        }
        Ok(Dispatched::WaitsOnMemory { .. }) => match waits_on_memory(held, wanted) {
            Ok(()) => {
                tell_the_asker(
                    held,
                    wanted,
                    Answered::WaitingOnMemory,
                    &still_short_after_the_wait(),
                );
                "It waits on this machine's memory, and starts once memory frees.".to_owned()
            }
            Err(why) => {
                not_started_as(held, wanted, to, (None, told), &why);
                why
            }
        },
        // The asking chat runs without the sandbox (#7612 part 2): its question is on that chat's
        // pane and in Asks, and its answer starts it.
        Ok(Dispatched::WaitsOnThePerson { .. }) => {
            "It now waits on your answer about the sandbox, on the asking chat's pane.".to_owned()
        }
        Ok(Dispatched::WaitsForDisk { number, persona }) => {
            waits_for_disk_late(held, wanted, number, persona);
            "It waits for disk, and starts once its disk has room.".to_owned()
        }
        Err(not) => {
            not_started_as(held, wanted, to, (not.row, told), &not.why);
            not.why
        }
    }
}

/// **A start the stop of its asking chat refused, after its command was answered** ([`behind`]):
/// told as one refused at once is (D-T59-j4), so no stage follows, its start token keeps nothing,
/// and it is no failed task.
fn stopped_with_its_asker(held: &Held, wanted: &Wanted) {
    let (chat, task) = start_key(wanted);
    let start = purlis_session_protocol::steps::start_id();
    crate::startnotes::ended(start.as_ref(), chat, &task);
    its_token_decided_afresh(held, wanted);
}

/// What a task whose grant was taken back while it waited for disk did not start for.
const ITS_GRANT_WAS_TAKEN_BACK: &str = "the grant it was let through on was taken back while it \
     waited for disk. Dispatch it again, and the person is asked";

/// **Whether `task`, which waited for disk, may still start** (#8208): the wait has no end of its
/// own, so what the person or a policy took back meanwhile is read now. Why not, where it may not.
/// Nobody is asked: the chat that asked is told, and may dispatch it again.
pub(crate) fn still_let_through(
    held: &Held,
    task: &purlis_core::diskwait::Waiting,
) -> Result<(), String> {
    use purlis_core::diskwait::LetBy;
    use purlis_core::dispatchgrant::{self, Covers};

    let locks = purlis_core::sandbox::policy::Locks::of(held.root());
    let Some(to) = task.chat.persona.as_deref() else {
        return if locks.forbids_dispatch() {
            Err(dispatchdecision::Refused::Locked(locks.locked_by()).say())
        } else {
            Ok(())
        };
    };
    let Some(from) = &task.chat.from else {
        return Ok(());
    };
    let asking = crate::dispatchgrants::Asking {
        session: from.chat,
        id: from.id.clone(),
        name: from.name.clone(),
        persona: task.asking_as.clone(),
        held: false,
        above: purlis_core::dispatchchain::Above::of(&task.chat),
        policy: purlis_core::reopen::chain_floor(task.chat.from.as_ref()).map(str::to_owned),
    };
    let works_in = Some(task.repo.workspace.as_str());
    match crate::dispatchgrants::covers_now(held, &asking, to, works_in) {
        Covers::Covered => Ok(()),
        Covers::Locked(why) => Err(dispatchdecision::Refused::Locked(why).say()),
        Covers::Never => Err(dispatchgrant::never_said(
            task.asking_as.as_deref().unwrap_or_default(),
            to,
        )),
        Covers::NeverAbove(above) => Err(dispatchgrant::never_above_said(&above, to)),
        Covers::NeversUnaccepted => Err(dispatchgrant::unread_unaccepted_said(to)),
        Covers::Denied(deny) => Err(dispatchgrant::denied_said(to, deny)),
        Covers::NeedsGrant | Covers::Unread => match task.let_by {
            LetBy::Once => Ok(()),
            // It ended as its chat closed: nobody took it back.
            LetBy::Chat if held.chats().recorded_chat(from.chat).is_none() => Ok(()),
            LetBy::Chat | LetBy::Standing => Err(ITS_GRANT_WAS_TAKEN_BACK.to_owned()),
        },
    }
}

/// The dispatch record of `task`, which waited for disk and never started, as it is opened: under
/// the chat that asked, open or not, with the number the task was dealt and no id, since no chat
/// ever was it.
fn never_started(
    held: &Held,
    task: &purlis_core::diskwait::Waiting,
) -> Option<purlis_core::dispatchrecord::Opening> {
    use purlis_core::dispatchrecord::{self, Asker, ChatRef, Place as Worked, Worker};
    use purlis_core::unknownkeys::Unknown;

    let (mut asker, asked_from) = asked_by(held, task.chat.from.as_ref()?);
    if asker.persona.is_none() {
        asker.persona.clone_from(&task.asking_as);
    }
    Some(dispatchrecord::Opening {
        mode: dispatchrecord::Mode::Task,
        asker: Asker {
            chat: asker,
            workspace: asked_from,
            by_person: false,
            session_record: None,
            rest: Unknown::default(),
        },
        persona: task.chat.persona.clone(),
        worker: Worker {
            chat: ChatRef {
                chat: task.number(),
                id: None,
                name: task.name().to_owned(),
                persona: task.chat.persona.clone(),
            },
            harness: None,
            profile: task.chat.profile.clone(),
            session_record: None,
            rest: Unknown::default(),
        },
        task: Some(task.name().to_owned()),
        place: Worked {
            workspace: Some(task.repo.workspace.clone()),
            folder: None,
            worktree: None,
            rest: Unknown::default(),
        },
        brief: task.brief.clone(),
        report_owed: true,
    })
}

/// **Writes that `task`, which waited for disk, was cancelled** for `why` (#8208): its asking chat's
/// wait and list read an ended task, and a launch does not put it back.
pub(crate) fn cancelled_waiting(held: &Held, task: &purlis_core::diskwait::Waiting, why: &str) {
    let Some(opening) = never_started(held, task) else {
        return;
    };
    if let Err(kept) = purlis_core::dispatchrecord::cancelled_before_its_start(
        held.root(),
        task.id.clone(),
        opening,
        why,
        jiff::Timestamp::now(),
    ) {
        tracing::warn!(
            "purlis: task {} was cancelled, and its record was not written ({kept})",
            task.number()
        );
    }
}

/// **`task` waited for disk and did not start**, for `why`: it is the asking chat's failed task, as
/// any is. Where that chat has closed there is no one to tell, and the record alone says it.
/// `row` is the number of a row its start wrote already.
fn waited_and_did_not_start(
    held: &Held,
    wanted: &Wanted,
    task: &purlis_core::diskwait::Waiting,
    row: Option<u32>,
    why: &str,
) {
    if held.chats().recorded_chat(wanted.chat).is_some() {
        let persona = task.chat.persona.clone();
        not_started_as(held, wanted, persona, (row, Some(task.number())), why);
        return;
    }
    let written = never_started(held, task).map(|opening| {
        purlis_core::didnotstart::record(
            held.root(),
            Some(task.id.clone()),
            opening,
            why,
            jiff::Timestamp::now(),
        )
    });
    if let Some(Err(kept)) = written {
        tracing::warn!(
            "purlis: task {} did not start ({why}), and its record was not written ({kept})",
            task.number()
        );
    }
    held.rows_changed();
}

/// How long the start of a task that waited for disk waits for its command's own answer to be kept
/// under its start token, where it is let go of as it begins to wait.
const ITS_ANSWER_IS_KEPT_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// **Cuts and starts `task`, which waited for disk and was taken out of its queue** (#8208, R-263):
/// from the cut, as it was let through, under the number its slot has held all along. Its asking
/// chat is sent nothing of it (R-264) until it reports, or until it did not start: then it is that
/// chat's failed task, as any is.
pub(crate) fn start_waiting(held: &Held, task: purlis_core::diskwait::Waiting) {
    use purlis_session_protocol::steps;

    let number = task.number();
    let _slot = held.chats().slot_of(number);
    let Some((wanted, through)) = LetThrough::waited(held, task.clone()) else {
        tracing::warn!("purlis: task {number} waited for disk with no asking chat or no profile");
        held.chats().waits_for_disk_no_more(number);
        return;
    };
    // The person's stop of the chat that asked takes what it still waits for (#1448).
    if crate::stopping::refuses_a_start(held, wanted.chat) {
        held.chats().waits_for_disk_no_more(number);
        stopped_with_its_asker(held, &wanted);
        return;
    }
    // What was taken back while it waited holds, whoever starts it.
    if let Err(why) = still_let_through(held, &task) {
        waited_and_did_not_start(held, &wanted, &task, None, &why);
        held.chats().waits_for_disk_no_more(number);
        return;
    }
    let _named = steps::starting(steps::StartId::mint());
    let ((), _) = purlis_core::poollimits::attempt(|| {
        let ended = crate::hostedsessions::waits_on_a_busy_runner(|| {
            from_the_cut(held, held.plane_id(), &wanted, through, STARTING)
        });
        held.chats().waits_for_disk_no_more(number);
        if let Some(token) = &wanted.start {
            drop(
                held.starts()
                    .begin(wanted.chat, token, ITS_ANSWER_IS_KEPT_WITHIN),
            );
        }
        match ended {
            Ok(Dispatched::Started { it, note, works }) => {
                started_after_holding(held, &wanted, &it, (note, works));
                crate::dispatched::started(held, it.session);
                held.arrived(*it);
            }
            // Decided already: from the cut it starts, or it does not.
            Ok(_) => {}
            Err(not)
                if not.row.is_none() && not.why.starts_with(crate::stopping::STARTS_NOTHING) =>
            {
                stopped_with_its_asker(held, &wanted);
            }
            Err(not) => waited_and_did_not_start(held, &wanted, &task, not.row, &not.why),
        }
    });
}

/// **`task`, which waited for disk, was cancelled** (#8208): its start token is answered nothing of
/// it, so the same dispatch run again is decided afresh.
pub(crate) fn no_longer_waits(held: &Held, task: &purlis_core::diskwait::Waiting) {
    if let (Some(token), Some(asker)) = (&task.start, task.asker()) {
        held.starts().forget(asker, token, |answer| {
            matches!(answer, Answer::Dispatched { .. })
        });
    }
}

/// **What Approve on a held dispatch from a pool would start, as it stands now**, read as
/// [`dispatch_noting`] reads it: the persona by [`dispatchdecision::pair_of`], where it works
/// by [`purlis_core::dispatchplace::ground`] (a persona's own worktree included), and the
/// profile by [`profile_for`]. What its tab shows, so what the person reads is what starts. A
/// place or a handoff's workspace that would be refused is refused here, before it is held.
pub(crate) struct WouldStart {
    /// The persona the chat would run as, none for a chat on no persona.
    pub to: Option<String>,
    /// The profile it would start on, none where none is offered.
    pub profile: Option<String>,
    /// Where it would work, in words.
    pub works: String,
    /// The workspace it would work in, none at the project's root (#4536): what its levels
    /// of where it runs are read for.
    pub workspace: Option<String>,
    /// Whether a branch folder of its own is cut for it, which takes a while in a large repo.
    pub cuts: bool,
}

/// **Whether the pool `wanted` names, where it names one, is one this machine keeps** (#4965):
/// a start refuses any other, so a dispatch naming one is refused before anyone is asked. A
/// machine with no pools kept, or whose pools can't be read, keeps none it could start on.
fn names_a_pool_kept(held: &Held, wanted: &Wanted) -> Result<(), String> {
    let Some(purlis_core::machine::StartChoice::Pool(pool)) = &wanted.runs_on else {
        return Ok(());
    };
    let kept = match held.chats().pools_in() {
        Some(config) => purlis_core::runners::pool_names(&config).map_err(|why| {
            format!(
                "purlis could not read the pools this machine keeps, so it can't run on pool \
                 {pool}: {why}. Nothing was started."
            )
        })?,
        None => Vec::new(),
    };
    if kept.iter().any(|one| one == pool) {
        return Ok(());
    }
    Err(format!(
        "pool {pool} isn't one this machine keeps, so this task can't run there. Nothing was \
         started: name a pool this machine keeps, or leave out --pool."
    ))
}

/// **Whether `wanted` moves work** (#4536): it names a place to run other than where its target
/// workspace's own levels put it now. Where the target can't be found it does, and the person is
/// asked rather than the chat's word taken. Where no pool is kept here, or the store can't be
/// read, the levels say this machine: a pool named moves work, and this machine named doesn't.
pub(crate) fn moves_work(held: &Held, wanted: &Wanted) -> bool {
    use purlis_core::machine::StartChoice;
    let Some(asked) = &wanted.runs_on else {
        return false;
    };
    let Ok(would) = would_start(held, wanted) else {
        return true;
    };
    // Where the levels put it: this machine at the project's root, or with no pools here.
    let levels = match (held.chats().pools_in(), would.workspace.as_deref()) {
        (Some(config), Some(workspace)) => {
            purlis_core::machine::read(&config)
                .store
                .chat_place(held.root(), workspace, None)
                .pool
        }
        _ => None,
    };
    match asked {
        StartChoice::ThisMachine => levels.is_some(),
        StartChoice::Pool(pool) => levels.as_ref() != Some(pool),
    }
}

/// [`WouldStart`] of `wanted`, in project `held`, or why it would be refused.
pub(crate) fn would_start(held: &Held, wanted: &Wanted) -> Result<WouldStart, String> {
    use purlis_core::dispatchplace::{self, Ground};
    let root = held.root();
    let asking = held
        .chats()
        .recorded_chat(wanted.chat)
        .ok_or_else(|| format!("chat {} is not one this app has open", wanted.chat))?;
    let default = purlis_core::start::persona_for_a_new_chat(root);
    let pair = dispatchdecision::pair_of(&asking, wanted.to.as_deref(), default.as_deref());
    let at_the_asker = asking
        .cwd
        .as_deref()
        .and_then(|cwd| workspace_of(root, cwd));
    let mut cuts = false;
    let (works, workspace) = match &wanted.moved {
        Some(moved) => {
            moving(root, wanted.chat, moved)?;
            let works = match moved.create_vision {
                Some(_) => format!("workspace {}, which it creates", moved.workspace),
                None => match dispatchplace::ground_of_a_handoff(
                    root,
                    &moved.workspace,
                    pair.to.as_deref(),
                    asking.cwd.as_deref(),
                ) {
                    Ground::Worktree(repo) => format!(
                        "workspace {}, on a new branch of {}",
                        moved.workspace, repo.repo
                    ),
                    _ => format!("workspace {}", moved.workspace),
                },
            };
            (works, Some(moved.workspace.clone()))
        }
        None => match dispatchplace::asked(wanted.place.as_deref())
            .and_then(|asked| {
                dispatchplace::ground(root, asked, pair.to.as_deref(), asking.cwd.as_deref())
            })
            .map_err(|refused| refused.say())?
        {
            Ground::Asker { gave_way: None } => {
                ("the asking chat's folder".to_owned(), at_the_asker)
            }
            Ground::Asker { gave_way: Some(_) } => (
                "the asking chat's folder (the persona's own worktree gives way)".to_owned(),
                at_the_asker,
            ),
            Ground::Workspace { name, .. } => (format!("workspace {name}"), Some(name)),
            Ground::Worktree(repo) => {
                cuts = true;
                let what = match &repo.on {
                    Some(branch) => format!(
                        "a new worktree of {} on its branch {}",
                        repo.repo,
                        purlis_core::shown::short(branch)
                    ),
                    None => format!("a new worktree and branch of {}", repo.repo),
                };
                let works = if at_the_asker.as_deref() == Some(repo.workspace.as_str()) {
                    what
                } else {
                    format!("{what} in workspace {}", repo.workspace)
                };
                (works, Some(repo.workspace))
            }
        },
    };
    let profile = profile_for(
        root,
        asking.profile.as_deref(),
        pair.to.as_deref(),
        wanted.profile.as_deref(),
    )
    .chosen
    .ok()
    .map(|chosen| chosen.profile);
    Ok(WouldStart {
        to: pair.to,
        profile,
        works,
        workspace,
        cuts,
    })
}

/// **Where a dispatch's start has got to, told to the chat that asked** (#9928): purlis's word
/// that it is starting, which a later word takes the place of while it is unread.
pub(crate) fn tell_starting(held: &Held, wanted: &Wanted, detail: &str) {
    tell_the_asker(
        held,
        wanted,
        purlis_core::handback::Answered::Starting,
        detail,
    );
}

/// **What a dispatch's start is told under** (#9928): its asking chat and the name its words
/// give it ([`Wanted::shown`]), so its stages and its last word are one start's.
pub(crate) fn start_key(wanted: &Wanted) -> (u32, String) {
    (wanted.chat, wanted.shown().unwrap_or_default())
}

/// **A dispatch heard from a pool, which the person refused**: its asking chat is told `why`
/// on its next turn, as a dispatch kept blocked is told.
pub(crate) fn tell_refused(held: &Held, wanted: &Wanted, why: &str) {
    tell_the_asker(
        held,
        wanted,
        purlis_core::handback::Answered::KeptBlocked,
        why,
    );
}

/// Why a held dispatch whose asking chat closed did not start (#1464): the reason its record
/// gives, after "it did not start: ".
pub(crate) const ASKER_CLOSED: &str =
    "the chat that asked for it closed before the person answered whether it could start";

/// **A held dispatch whose asking chat closed before the person answered** (#1464): nothing
/// starts and there is no chat left to tell, so it is not dropped in silence. Its dispatch
/// record is written as one that did not start ([`crate::unstarted::recorded_as`]): ended,
/// failed, marked `did_not_start`, saying its chat closed ([`ASKER_CLOSED`]). That is the
/// vocabulary every other dispatch that never ran is recorded in (#1497); no new state.
///
/// Called on the thread closing the chat, before it is taken off the app's record, so the
/// record names the chat that asked; the close then clears that chat's finished rows, this one
/// with them (V100-10). Past tasks still reads it.
fn went_with_its_asker(held: &Held, wanted: &Wanted, pending: &crate::dispatchgrants::Pending) {
    let (name, mode) = match wanted.mode() {
        Mode::Task => (
            dispatchdecision::task_name(&wanted.name).ok(),
            purlis_core::dispatchrecord::Mode::Task,
        ),
        Mode::Handoff => (wanted.shown(), purlis_core::dispatchrecord::Mode::Handoff),
    };
    let Some(name) = name else {
        tracing::info!("purlis: a held dispatch went with its chat ({ASKER_CLOSED})");
        return;
    };
    let unstarted = crate::unstarted::Unstarted {
        asker: wanted.chat,
        number: held.chats().sessions().deal(),
        name,
        persona: Some(pending.target.clone()),
        profile: wanted.profile.clone(),
        by_person: false,
        brief: wanted.brief.clone(),
        workspace: pending.works_in.clone(),
        folder: None,
        id: None,
        worktree: None,
        was: None,
    };
    crate::unstarted::recorded_as(held, &unstarted, mode, ASKER_CLOSED);
}

/// **What the asking chat is told of a dispatch that was held and has now started**: on the
/// person's Allow ([`answered`]) or once memory freed ([`memory_freed`]). Its command returned
/// long ago, so this is said on its next turn.
///
/// **A held handoff leaves what one that opened at once leaves** (#1471): its todo in the
/// workspace it moved to, which the command writes only after an open it saw. What could not
/// be written is said here, to the asking chat.
fn started_after_holding(
    held: &Held,
    wanted: &Wanted,
    it: &Arrived,
    (note, works): (Option<String>, Option<String>),
) -> String {
    // **Kept under its start token as any start is** (#8412): the same dispatch run again
    // finds this task, rather than a hold or a wait on memory long since over.
    if let Some(token) = &wanted.start {
        let answer = Answer::Dispatched {
            chat: it.session,
            name: it.label.clone().unwrap_or_else(|| it.name.clone()),
            persona: it.persona.clone(),
            note: note.clone(),
            works: works.clone(),
        };
        let kept_for = kept_for_its_token(&answer);
        held.starts().record(wanted.chat, token, answer, kept_for);
    }
    let running = match &it.persona {
        Some(persona) => format!("running as {persona}"),
        None => "running".to_owned(),
    };
    let todo = wanted
        .moved
        .as_ref()
        .and_then(|moved| held_handoff_todo(held, moved));
    // Where it works, where that is not the asking chat's folder (#1453): the branch purlis
    // cut is in it.
    [
        Some(running),
        works.map(|works| format!("it works {works}")),
        note,
        todo,
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join("; ")
}

/// **A dispatch that was held, and then did not start**, for `why`: the person allowed it and
/// its start was refused ([`answered`]), or it was decided again once memory freed and refused,
/// or it waited on memory past the bound ([`memory_freed`]). `row` is the number its failed row
/// was written under, where its start itself was refused.
///
/// **A task is a failed row under the chat that asked, and that chat's report** (#1497): told
/// once, as a task's report is, and not also as the app's word on a held dispatch. A handoff
/// is not a task, and keeps that word.
fn not_started_after_holding(
    held: &Held,
    wanted: &Wanted,
    persona: Option<String>,
    row: Option<u32>,
    why: &str,
) {
    not_started_as(held, wanted, persona, (row, None), why);
}

/// [`not_started_after_holding`], where the asking chat may have been `told` the task's number
/// already: a row written here is written under that one.
fn not_started_as(
    held: &Held,
    wanted: &Wanted,
    persona: Option<String>,
    (row, told): (Option<u32>, Option<u32>),
    why: &str,
) {
    // **A start that stopped says where, why and what to change** (#9928): the stage its watch
    // saw last, and the pool limits it was refused on, as data. Its last word: no stage after.
    let (chat, task) = start_key(wanted);
    let start = purlis_session_protocol::steps::start_id();
    let why = &crate::startnotes::stopped_said(
        crate::startnotes::stage_of(start.as_ref(), chat, &task).as_deref(),
        why,
        purlis_core::poollimits::refused_so_far().as_ref(),
    );
    crate::startnotes::ended(start.as_ref(), chat, &task);
    its_token_decided_afresh(held, wanted);
    let number = row.or(told);
    if wanted.moved.is_none()
        && let Ok(name) = dispatchdecision::task_name(&wanted.name)
    {
        let task = crate::unstarted::Unstarted {
            asker: wanted.chat,
            // The number its start was dealt; one dealt now for a dispatch refused before a
            // start was tried, so the chat that asked has a number to wait on and list it by.
            number: number.unwrap_or_else(|| held.chats().sessions().deal()),
            name,
            persona,
            profile: wanted.profile.clone(),
            by_person: false,
            brief: wanted.brief.clone(),
            workspace: workspace_of_chat(held, wanted.chat),
            folder: None,
            id: None,
            worktree: None,
            was: None,
        };
        crate::unstarted::allowed(held, &task, row.is_some(), why);
        return;
    }
    tell_the_asker(
        held,
        wanted,
        purlis_core::handback::Answered::NotStarted,
        why,
    );
}

/// **The dispatches waiting on this machine's memory are looked at again** (#1467), every
/// [`MEMORY_LOOKED_AT_EVERY`] from the project's own thread (`planes.rs`). Nothing is read
/// while none waits.
///
/// - **Still short**: each keeps waiting; one that has waited [`dispatchdecision::MEMORY_WAIT`]
///   starts nothing, is listed as given up, and the asking chat is told on its next turn
///   ([`dispatchdecision::gave_up_on_memory`]).
/// - **Memory has freed**: each is decided again, oldest first, **as it was first asked and
///   against the limits, grants and chats as they stand now** ([`dispatch_noting`]). It starts,
///   or is refused and the asking chat is told why, or waits on the person for a grant that no
///   longer stands, or, where memory is short again by the time it is decided, waits on.
///
/// `now` is the moment the bound is counted to.
pub fn memory_freed(
    held: &Held,
    plane: &PlaneId,
    now: Instant,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) {
    let waiting = held.held_dispatches().waiting_on_memory();
    if waiting.is_empty() {
        return;
    }
    let short = held.held_dispatches().memory().read().is_short();
    let before = held.held_dispatches().on_memory_by_chat();
    for (id, since) in waiting {
        if short && now.saturating_duration_since(since) < dispatchdecision::MEMORY_WAIT {
            continue;
        }
        // Taken out by whoever starts it or gives it up, so it is never both.
        let Some(one) = held.held_dispatches().take_on_memory(id) else {
            continue;
        };
        let persona = one
            .wanted
            .to
            .clone()
            .or_else(|| runs_as(held, one.wanted.chat));
        if short {
            held.held_dispatches().gave_up(one.wanted.clone());
            not_started_after_holding(
                held,
                &one.wanted,
                persona,
                None,
                &dispatchdecision::gave_up_on_memory(),
            );
            continue;
        }
        match dispatch_noting(held, plane, &one.wanted, STARTING) {
            Ok(Dispatched::Started { it, note, works }) => {
                let detail = started_after_holding(held, &one.wanted, &it, (note, works));
                crate::dispatched::started(held, it.session);
                arrived(*it);
                tell_the_asker(
                    held,
                    &one.wanted,
                    purlis_core::handback::Answered::Started,
                    &detail,
                );
            }
            // Short again by the moment it was decided: it waits on, from when it first did.
            Ok(Dispatched::WaitsOnMemory { .. }) => held.held_dispatches().put_back(one),
            // The grant it was let through on no longer stands: the person is asked now, on
            // the asking chat's tab, and their answer starts it or tells the chat ([`answered`]).
            Ok(Dispatched::Held { .. }) => {}
            // Held for the person's answer on the sandbox now (#7612 part 2): it starts on it.
            Ok(Dispatched::WaitsOnThePerson { .. }) => {}
            Ok(Dispatched::WaitsForDisk { number, persona }) => {
                waits_for_disk_late(held, &one.wanted, number, persona);
            }
            Err(not) => not_started_after_holding(held, &one.wanted, persona, not.row, &not.why),
        }
    }
    // What the asking chats' rows say of what waits (#1617) moved: the window reads them again.
    if held.held_dispatches().on_memory_by_chat() != before {
        held.rows_changed();
    }
}

/// **Whether `wanted` would start on a pool**, whose runner sandboxes every chat (#7612 part 2):
/// as its start reads it ([`crate::chats::Chats::starts_on_a_runner`]), in the workspace
/// `works_in` it works in. A task on one is never passed a start without the sandbox, nor asked
/// about it.
fn runs_on_a_pool(held: &Held, wanted: &Wanted, works_in: Option<&str>) -> bool {
    held.chats()
        .starts_on_a_runner(works_in, wanted.runs_on.as_ref())
}

/// **A task that waited on the person's answer about the sandbox is decided again** (#7612 part
/// 2, [`crate::passon::settle`]): its question was answered or lapsed, or its root's run ended.
/// As it was first asked, against the chats, grants and limits as they stand now: it starts, and
/// the asking chat is told on its next turn, or it waits on memory or a grant, or it is refused
/// and the chat is told why.
pub(crate) fn decided_again(
    held: &Held,
    plane: &PlaneId,
    wanted: &Wanted,
    arrived: &(dyn Fn(Arrived) + Send + Sync),
) {
    use purlis_core::handback::Answered;
    let persona = wanted.to.clone().or_else(|| runs_as(held, wanted.chat));
    match dispatch_noting(held, plane, wanted, STARTING) {
        Ok(Dispatched::Started { it, note, works }) => {
            let detail = started_after_holding(held, wanted, &it, (note, works));
            crate::dispatched::started(held, it.session);
            arrived(*it);
            tell_the_asker(held, wanted, Answered::Started, &detail);
        }
        Ok(Dispatched::WaitsOnMemory { .. }) => {
            if let Err(why) = waits_on_memory(held, wanted) {
                not_started_after_holding(held, wanted, persona, None, &why);
            }
        }
        // A grant is asked for now, or the question again: either answer starts it.
        Ok(Dispatched::Held { .. } | Dispatched::WaitsOnThePerson { .. }) => {}
        Ok(Dispatched::WaitsForDisk { number, persona }) => {
            waits_for_disk_late(held, wanted, number, persona);
        }
        Err(not) => not_started_after_holding(held, wanted, persona, not.row, &not.why),
    }
}

/// The workspace chat `chat` works in, by this app's record of it; none at the project's root.
fn workspace_of_chat(held: &Held, chat: u32) -> Option<String> {
    held.chats()
        .recorded_chat(chat)
        .and_then(|asking| asking.cwd)
        .and_then(|cwd| workspace_of(held.root(), &cwd))
}

/// **Chat `session` was started again as `started` while dispatches of its own waited on the
/// person** (a restart for a grant, Restart chat, Start fresh). The Notice was the old
/// session's and goes with it, so nothing would ever start them: the chat, which was told it
/// would hear, is told on its next turn that each was not started, and to dispatch it again.
pub fn started_again(held: &Held, session: u32, started: u32) {
    for wanted in held.held_dispatches().taken_from(session) {
        tell_the_asker(
            held,
            &Wanted {
                chat: started,
                ..wanted
            },
            purlis_core::handback::Answered::NotStarted,
            "this chat was started again before the person answered, and the question went \
             with the old run. Dispatch it again, and the person is asked",
        );
    }
    // And what waited on memory (#1467): it was the old run's to start.
    for wanted in held.held_dispatches().on_memory_taken_from(session) {
        tell_the_asker(
            held,
            &Wanted {
                chat: started,
                ..wanted
            },
            purlis_core::handback::Answered::NotStarted,
            "this chat was started again while it waited on memory, and what it asked for went \
             with the old run. Dispatch it again",
        );
    }
}

/// Leaves the asking chat of `wanted` the app's word on its held dispatch, for its next turn.
/// A chat that has closed is told nothing: nothing will prompt it again.
fn tell_the_asker(
    held: &Held,
    wanted: &Wanted,
    how: purlis_core::handback::Answered,
    detail: &str,
) {
    // Its last word, whatever it is: no stage of its start is told after it (#9928).
    if how != purlis_core::handback::Answered::Starting {
        let (chat, task) = start_key(wanted);
        let start = purlis_session_protocol::steps::start_id();
        crate::startnotes::ended(start.as_ref(), chat, &task);
    }
    let Some(task) = wanted.shown() else {
        return;
    };
    tell_chat(held, wanted.chat, task, how, detail);
}

/// **A dispatch the last run held for the person, or was starting, told to its chat as lost**
/// (#9928, `crate::dispatchlost`): `chat` is its number now, `task` the name purlis's words gave
/// it, and `detail` where it was when purlis closed.
pub(crate) fn tell_lost(held: &Held, chat: u32, task: String, detail: &str) {
    tell_chat(
        held,
        chat,
        task,
        purlis_core::handback::Answered::Lost,
        detail,
    );
}

/// [`tell_the_asker`]'s word, to chat `chat` of its task `task`; and purlis's word to a task's
/// asking chat that it pushed the task's branch from here (`crate::homepush`, #10175).
pub(crate) fn tell_chat(
    held: &Held,
    chat: u32,
    task: String,
    how: purlis_core::handback::Answered,
    detail: &str,
) {
    use purlis_core::handback::{self, For, Handback};

    let root = held.root();
    let Some(asking) = held.chats().recorded_chat(chat) else {
        return;
    };
    let place = asking
        .cwd
        .as_deref()
        .and_then(|cwd| workspace_of(root, cwd))
        .map_or(Place::PlaneRoot, Place::Workspace);
    let word = Handback {
        from: task,
        from_workspace: place.clone(),
        to: held
            .chats()
            .shown_name(chat)
            .unwrap_or_else(|| asking.name.clone()),
        to_workspace: place,
        // One line, within a report's bound: it is read back by the rule a report is.
        summary: purlis_core::shown::one_line(detail, purlis_core::handoff::MOST_REPORT_BYTES / 2),
        task: None,
        answered: Some(how),
        stopped: None,
    };
    if let Err(why) = handback::leave(root, For::Chat(chat), &word) {
        tracing::warn!("purlis: a chat was not told what became of its dispatch ({why})");
    }
}

/// **Why no chat is started on the profile `chosen`**, where its own command switches the
/// harness's permission prompts off (`purlis_core::dispatchunattended::bypass_refusal`), in
/// the words for whoever named it. `persona` is the persona the new chat runs as. A handoff
/// and a task are held to it alike, as `[policy] mode` runs for the project at `root` (Q308b).
fn asks_nobody(
    root: &std::path::Path,
    on: &On,
    chosen: &purlis_core::personaprofile::Chosen,
    persona: Option<&str>,
) -> Option<String> {
    use purlis_core::dispatchunattended::{NamedBy, bypass_refusal_in};
    use purlis_core::personaprofile::Who;
    let profile = on.launch.0.get(&chosen.profile)?;
    let by = match chosen.by {
        Who::Asker => NamedBy::TheDispatch,
        Who::Persona | Who::PersonaModel => NamedBy::ThePersona(persona.unwrap_or_default()),
        Who::AskingChat => NamedBy::TheAskingChat,
    };
    bypass_refusal_in(root, None, &profile.name, &profile.command, by)
}

/// Whether chat `chat`'s program still runs, by the board: one that has ended, with or
/// without a report, owes no more work and is not counted against a limit (D-1436-18).
pub(crate) fn still_working(held: &Held, chat: u32) -> bool {
    !matches!(
        held.board().glance(chat).state,
        purlis_core::state::State::Done | purlis_core::state::State::Failed
    )
}

/// The profile a dispatched chat starts on, or why none, with the one read of the project's
/// profiles it was chosen from, which is the read the chat is then started from.
struct On {
    chosen: Result<purlis_core::personaprofile::Chosen, purlis_core::personaprofile::Refused>,
    declared: purlis_core::harness_declaration::Declarations,
    launch: (
        purlis_core::profiles::ProfileSet,
        purlis_core::profiles::IgnoreCheck,
    ),
}

/// **The profile a chat dispatched to `persona` starts on**, a handoff or a task (#1445): the
/// one the asking chat `named` in its dispatch, else the persona's own where its definition
/// names one, else `asking`, the profile of the chat that asked as this app recorded it. Held
/// to the profiles the project offers on this machine, approved
/// (`purlis_core::personaprofile::for_dispatch`). A persona's own profile this machine does
/// not offer falls back to `asking`, and the answer says so (D-1445-8).
fn profile_for(
    root: &std::path::Path,
    asking: Option<&str>,
    persona: Option<&str>,
    named: Option<&str>,
) -> On {
    use purlis_core::personaprofile;
    let declared = purlis_core::harness_declaration::read(root);
    let launch = launch_profiles(root, &declared);
    let chosen = personaprofile::for_dispatch(
        &persona
            .map(|who| personaprofile::named_by(root, who))
            .unwrap_or_default(),
        asking,
        named.map(str::trim).filter(|named| !named.is_empty()),
        &personaprofile::offers_of(root, &launch.0, &declared),
    );
    On {
        chosen,
        declared,
        launch,
    }
}

/// **The profile a dispatch to `target` would start its chat on now** ([`profile_for`]), or
/// none where none would be chosen: what an Allow holds the profile its Notice named to
/// (#1456).
pub(crate) fn profile_now(
    root: &std::path::Path,
    asking: Option<&str>,
    target: &str,
    named: Option<&str>,
) -> Option<String> {
    profile_for(root, asking, Some(target), named)
        .chosen
        .ok()
        .map(|chosen| chosen.profile)
}

/// **The profile a chat a paired phone starts runs on** (#9914): `persona`'s own, else the
/// project's default, by the rules a dispatched chat's is held to ([`profile_for`]), or why there
/// is none.
pub(crate) fn profile_for_a_phones_chat(
    root: &std::path::Path,
    persona: Option<&str>,
) -> Result<String, String> {
    use purlis_core::personaprofile::Refused;
    let default = crate::curation::default_profile(root, "nothing was started");
    let of_the_project = default.as_ref().ok().map(|(name, _)| name.as_str());
    match profile_for(root, of_the_project, persona, None).chosen {
        Ok(chosen) => Ok(chosen.profile),
        Err(Refused::NoProfile) => Err(default
            .err()
            .unwrap_or_else(|| "this project has no harness profile".to_owned())),
        // No chat asked, so none is named in the reason.
        Err(Refused::NotApproved { profile, .. }) => Err(format!(
            "the harness profile '{}' is not approved on your computer. Start a chat on it there \
             once to approve it",
            purlis_core::shown::short(&profile)
        )),
        Err(refused) => Err(refused.say()),
    }
}

/// `ready` with `message` as the chat's first message, **by the route the harness it runs
/// takes one** ([`purlis_core::start::Ready::told`]): the harness is the one `profile`
/// names, whatever the asking chat runs, so nothing here knows which harness asked.
///
/// Last on the line: a positional prompt is what nothing may come after, and the app's own
/// hook arguments go in FRONT of these (`Chats::open_it`).
pub(crate) fn told_first(
    ready: purlis_core::start::Ready,
    profile: &str,
    message: &str,
) -> Result<purlis_core::start::Ready, String> {
    ready.told(message).map_err(|_| {
        format!(
            "profile '{profile}' runs a harness purlis has not measured the first message of, \
             so it cannot be started on the brief."
        )
    })
}

/// What a worktree task's record before its cut says besides who and where (#1472).
struct EarlyFacts<'a> {
    profile: &'a str,
    /// The workspace it works in.
    workspace: Option<String>,
    brief: &'a str,
    by_person: bool,
    /// Set for a handoff (#1472), with the name it gave, where it gave one.
    handoff: Option<Option<String>>,
}

/// The chat that asked for a dispatch and the workspace it works in, as the dispatch's record names
/// them: by this app's record of it, or by the new chat's lineage `from` once it has closed, as it
/// may while its task waits for disk (#8208).
fn asked_by(
    held: &Held,
    from: &HandedFrom,
) -> (purlis_core::dispatchrecord::ChatRef, Option<String>) {
    match crate::dispatches::chat_ref(held, from.chat) {
        Some(asker) => (asker, workspace_of_chat(held, from.chat)),
        None => (
            purlis_core::dispatchrecord::ChatRef {
                chat: from.chat,
                id: from.id.clone(),
                name: from.name.clone(),
                persona: None,
            },
            workspace_named(&from.workspace),
        ),
    }
}

/// **Opens the record of a worktree task before its worktree is cut** (#1472): `ids` are the
/// dispatch's id, the asking chat's number and the number the new chat was dealt; `cut` is
/// the task's name, the repo and the worktree it is about to be given. The asking chat is
/// this app's record of it, and the chat it will be has its number and no id. Every fact is
/// the app's, as [`record_it`]'s are. Whether it was written.
fn early_record(
    held: &Held,
    ids: (&str, &HandedFrom, u32),
    to: Option<&String>,
    cut: (&str, &purlis_core::dispatchplace::Repo, &str),
    facts: &EarlyFacts<'_>,
) -> bool {
    use purlis_core::dispatchrecord::{self, Asker, ChatRef, Place as Worked, Worker};

    let (id, from, number) = ids;
    let (task, repo, piece) = cut;
    let (asker, asked_from) = asked_by(held, from);
    crate::dispatches::before_the_cut(
        held,
        id,
        dispatchrecord::Opening {
            mode: match facts.handoff {
                Some(_) => dispatchrecord::Mode::Handoff,
                None => dispatchrecord::Mode::Task,
            },
            asker: Asker {
                chat: asker,
                workspace: asked_from,
                by_person: facts.by_person,
                session_record: None,
                rest: purlis_core::unknownkeys::Unknown::default(),
            },
            persona: to.cloned(),
            worker: Worker {
                chat: ChatRef {
                    chat: number,
                    id: None,
                    name: task.to_owned(),
                    persona: to.cloned(),
                },
                harness: None,
                profile: Some(facts.profile.to_owned()),
                session_record: None,
                rest: purlis_core::unknownkeys::Unknown::default(),
            },
            task: match &facts.handoff {
                Some(named) => named.clone(),
                None => Some(task.to_owned()),
            },
            place: Worked {
                workspace: facts.workspace.clone(),
                folder: None,
                worktree: Some(dispatchrecord::Worktree {
                    repo: repo.repo.clone(),
                    piece: piece.to_owned(),
                    branch: Some(repo.on.clone().unwrap_or_else(|| piece.to_owned())),
                    there_before: repo.on.is_some(),
                    removed: None,
                    kept: Vec::new(),
                    rest: purlis_core::unknownkeys::Unknown::default(),
                }),
                rest: purlis_core::unknownkeys::Unknown::default(),
            },
            brief: facts.brief.to_owned(),
            report_owed: facts.handoff.is_none(),
        },
    )
}

/// Opens the dispatch record of the dispatch that started `session`, a handoff or a task
/// (#1452).
///
/// **Every fact but the brief is the app's.** The asking chat, its persona and its workspace
/// are the app's record of chat `from`; the persona, the profile, the folder and the worktree
/// are what the app started the new chat with, and cut for it. The brief is the one the asking
/// chat wrote, as the new chat was given it; the task name is the one the app held to a tab
/// name's rule.
fn record_it(
    held: &Held,
    session: u32,
    opening: &Opening<'_>,
    chat: &Chat,
    ready: &purlis_core::start::Ready,
) {
    use purlis_core::dispatchrecord::{self, Asker, Place as Worked, Worker};

    let root = held.root();
    let Some(worker) = crate::dispatches::chat_ref(held, session) else {
        return;
    };
    let (asker, asked_from) = asked_by(held, &opening.from);
    crate::dispatches::opened(
        held,
        opening.id.clone(),
        dispatchrecord::Opening {
            mode: match opening.from.mode {
                Mode::Handoff => dispatchrecord::Mode::Handoff,
                Mode::Task => dispatchrecord::Mode::Task,
            },
            asker: Asker {
                chat: asker,
                workspace: asked_from,
                by_person: opening.by_person,
                session_record: None,
                rest: purlis_core::unknownkeys::Unknown::default(),
            },
            persona: chat.persona.clone(),
            worker: Worker {
                chat: worker,
                harness: ready.harness.map(|harness| harness.name().to_owned()),
                profile: chat.profile.clone(),
                session_record: None,
                rest: purlis_core::unknownkeys::Unknown::default(),
            },
            task: chat.label.clone(),
            place: Worked {
                workspace: opening.workspace.clone(),
                folder: ready
                    .cwd
                    .as_deref()
                    .map(|cwd| crate::dispatches::folder(root, cwd)),
                worktree: opening.worktree.clone(),
                rest: purlis_core::unknownkeys::Unknown::default(),
            },
            brief: opening.brief.to_owned(),
            report_owed: opening.from.report == Owed::Due,
        },
    );
}

// ----------------------------------------------------------------------------------------
// the person's own dispatch, from a chat's tab (#1438)
// ----------------------------------------------------------------------------------------

/// What "Ask <persona>…" offers on the chats of one project (#1438): the personas it can ask,
/// or why it offers none, and the asks policy takes off one chat's tab.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AskOffer {
    /// Every persona the project defines that is finished, by name, in order. A draft runs no
    /// chat (`purlis_core::dispatchdecision::Refused::Draft`), so it is not offered one.
    pub personas: Vec<String>,
    /// Why nothing is offered, where an administrator's policy locks all dispatch: what is
    /// locked, and who set it. The action is then absent, and the palette says this.
    pub locked: Option<String>,
    /// The asks policy locks for one chat: a pair of personas no chat dispatches across,
    /// where that chat runs as the first and the ask is to the second. That ask is not on
    /// that chat's tab, and the palette's row says why.
    pub locked_for: Vec<AskLocked>,
}

/// One ask policy takes off one chat's tab ([`AskOffer::locked_for`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct AskLocked {
    /// The chat whose tab it is.
    pub session: u32,
    /// The persona that chat's tab does not ask.
    pub persona: String,
    /// What policy forbids, and who set it.
    pub why: String,
}

/// What "Ask <persona>…" offers in the project at `root`, under `locks`, on `chats`: each
/// open chat by number, with the persona it runs as.
///
/// **Policy binds the person here as it does everywhere else** (D-1438-9). A lock on all
/// dispatch takes the action away. A locked pair takes "Ask B…" off the tabs of chats running
/// as A: what the ask does that a chat opened from the picker does not is send B's report into
/// A's next turn, and that pairing is what the lock is for. The person still starts a chat as
/// B from the picker, where nothing flows to A.
pub fn ask_offer(
    root: &std::path::Path,
    locks: &purlis_core::sandbox::policy::Locks,
    chats: &[(u32, Option<String>)],
) -> AskOffer {
    if locks.forbids_dispatch() {
        return AskOffer {
            personas: Vec::new(),
            locked: locks.dispatch_refused(None, ""),
            locked_for: Vec::new(),
        };
    }
    let personas: Vec<String> = purlis_core::workspaces::Plane::open(root)
        .personas()
        .unwrap_or_default()
        .into_iter()
        .filter(|name| !purlis_core::personaverbs::is_draft(root, name))
        .collect();
    let locked_for = chats
        .iter()
        .flat_map(|(session, runs_as)| {
            personas.iter().filter_map(|persona| {
                Some(AskLocked {
                    session: *session,
                    persona: persona.clone(),
                    why: locks.dispatch_refused(runs_as.as_deref(), persona)?,
                })
            })
        })
        .collect();
    AskOffer {
        personas,
        locked: None,
        locked_for,
    }
}

/// What the person typed into "Ask <persona>…" on a chat's tab.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PersonAsk {
    /// The chat whose tab it was: the new chat starts under it, and reports to it.
    pub chat: u32,
    /// The persona to ask.
    pub persona: String,
    /// What the task is called.
    pub name: String,
    /// What to ask.
    pub ask: String,
    /// Where the new chat works, as the dialog's choice spells it (#1453): `here` for that
    /// chat's folder (#9733), `worktree[:<repo>]`, or `workspace:<name>[:worktree[:<repo>]]`.
    /// None is the persona's own default, else that chat's folder.
    pub place: Option<String>,
    /// Where it runs, as the person picked it (#9727): none is as the workspace it works in
    /// has it.
    pub runs_on: Option<purlis_core::machine::StartChoice>,
    /// The pool the dialog said that workspace's default comes to, none for this machine. An
    /// ask left on a default that has changed since starts nothing.
    pub default_shown: Option<String>,
}

/// Where a person's ask runs (#9727): their pick, and the default the dialog showed them.
#[derive(Debug, Clone, serde::Deserialize, specta::Type)]
pub(crate) struct AskRunsOn {
    /// What they picked, or `null` for the default of where it works.
    picked: Option<crate::RunsOnPick>,
    /// The pool the dialog said that default comes to, or `null` for this machine.
    shown: Option<String>,
}

/// **The person dispatches to a persona from a chat's tab** (#1438): a persona chat starts
/// under chat `asked.chat`, running as `asked.persona`, on what the person typed.
///
/// **A window command, and only that.** [`answer`], which is everything a hook line can reach,
/// has no arm that comes here: [`Ask`] has no variant for the person's dispatch, so a chat
/// cannot name the person as its asker however it writes its line. That is the whole of why no
/// grant is needed. The person is the one a grant is asked of, and the press is theirs.
///
/// **It starts as that persona and holds nothing of the chat it was launched from**
/// ([`dispatchdecision::start_for`]): the project's sandbox for that persona, its hosts and
/// its vaults. So "Ask devops…" on a steward chat's tab starts a chat a brokered `secret exec`
/// answers as devops, with no Notice and no handoff brief.
///
/// The limits in force and every other check of [`dispatchdecision::decide`] hold for the
/// person too, and so does policy: where `locks` forbid all dispatch, or the pair from the
/// persona that chat runs as to the one asked ([`ask_offer`]), nothing starts, whatever the
/// window drew. A refusal is said to the person, in the window's words ([`said_to_the_person`]).
pub fn ask_persona(
    held: &Held,
    plane: &PlaneId,
    asked: &PersonAsk,
    locks: &purlis_core::sandbox::policy::Locks,
    size: Size,
) -> Result<Arrived, String> {
    let persona = asked.persona.trim();
    if persona.is_empty() {
        return Err("Choose the persona to ask.".to_owned());
    }
    let runs_as = runs_as(held, asked.chat);
    if let Some(why) = locks.dispatch_refused(runs_as.as_deref(), persona) {
        return Err(why);
    }
    if asked.ask.trim().is_empty() {
        return Err("Write what to ask, so the new chat has something to start on.".to_owned());
    }
    let wanted = Wanted {
        chat: asked.chat,
        to: Some(persona.to_owned()),
        name: asked.name.clone(),
        brief: asked.ask.clone(),
        // The persona's own profile, else that chat's: the person's ask names none.
        profile: None,
        // Where the dialog said, held to the same words a chat's ask is.
        place: asked.place.clone(),
        by: dispatchdecision::By::Person,
        // The person asks for a task; a handoff is a chat's own to make.
        moved: None,
        long: false,
        // Theirs, so it is asked of nobody (#4536): only a chat's own pick waits for them.
        runs_on: asked.runs_on.clone(),
        // The person's ask is answered in the window, never asked again by a command.
        start: None,
        lapsed: false,
    };
    crate::askplaces::can_run_there(held, &wanted)?;
    crate::askplaces::default_as_shown(held, &wanted, asked.default_shown.as_deref())?;
    match dispatch_it(held, plane, &wanted, size)? {
        Dispatched::Started { it, .. } => Ok(*it),
        // The decision never asks the person for a grant of their own dispatch.
        Dispatched::Held { .. } => {
            Err("purlis did not start the chat: it asked for a grant you do not need.".to_owned())
        }
        // Nor waits theirs on memory (D-1467-4).
        Dispatched::WaitsOnMemory { .. } => Err(
            "purlis did not start the chat: it waited on memory, which your own ask does not."
                .to_owned(),
        ),
        // Nor on a question about the sandbox, which only a chat's own task is asked.
        Dispatched::WaitsOnThePerson { .. } => Err(
            "purlis did not start the chat: it waited on a question about the sandbox, which your \
             own ask is never asked."
                .to_owned(),
        ),
        // Nor on disk, which holds only a chat's own task (#8208).
        Dispatched::WaitsForDisk { .. } => Err(
            "purlis did not start the chat: it waited for disk, which your own ask does not."
                .to_owned(),
        ),
    }
}

/// The persona chat `chat` runs as, by the app's record of it: its own, else the one a new
/// chat adopts by default. `None` for a chat on none, or one not open.
fn runs_as(held: &Held, chat: u32) -> Option<String> {
    held.chats()
        .recorded_chat(chat)?
        .persona
        .or_else(|| purlis_core::start::persona_for_a_new_chat(held.root()))
}

/// Why the person's ask starts nothing, **said to the person**. [`Refused::say`] is written
/// for the chat that asked ("say in your report what is left", "wait for one to report, then
/// dispatch again"), and the person reading the dialog is not that chat: each refusal says
/// what is true of the chat whose tab they asked from, and what they can do.
///
/// [`Refused::say`]: dispatchdecision::Refused::say
pub(crate) fn said_to_the_person(why: &dispatchdecision::Refused) -> String {
    use dispatchdecision::Refused;
    use purlis_core::dispatchlimits::{ASK_THE_PERSON, Refused as Limit};
    use purlis_core::personaprofile::Refused as Profile;
    use purlis_core::shown::short;
    const IN_SETTINGS: &str = "in Settings › Project › Dispatch";
    match why {
        Refused::Profile(Profile::NoProfile) => "This chat is not on a harness profile, so there \
             is no harness to start the new chat on. Ask from a chat that was started on a \
             profile."
            .to_owned(),
        // The person's ask names no profile, so what they can do about one the project does
        // not list for the persona is theirs: ask from another chat, or change the list or
        // the persona (#1509).
        Refused::Profile(unlisted @ Profile::NotListed { .. }) => {
            sentence(&unlisted.said_on(purlis_core::personaprofile::Road::Person))
        }
        // Written for a chat or a person alike (`personaprofile::Refused::say`).
        Refused::Profile(other) => sentence(&other.say()),
        Refused::NoPersona(name) => {
            format!("This project has no persona '{}' that loads.", short(name))
        }
        Refused::Draft(name) => format!(
            "Persona '{}' is still a draft, and a draft persona runs no chat. Finish its \
             definition first.",
            short(name)
        ),
        // The policy's own sentence, which names who set it, without what a chat is told to
        // do about it.
        Refused::Locked(why) => why.clone(),
        Refused::Limit(Limit::Loop(name)) => format!(
            "Persona '{}' is already above this chat in its own chain of chats, and a chain \
             never goes back to a persona above it. Ask from a chat that persona did not start.",
            short(name)
        ),
        // This chat's chain began under an older version, which kept no record of it, and a
        // chat above it has closed (#1521): which personas are above it is not known.
        Refused::Limit(Limit::ChainUnread(name)) => format!(
            "This chat's chain began under an older version of purlis, which kept no record \
             of the chats above it, and one of them has closed, so persona '{}' may already be \
             above it. \
             A chain never goes back to a persona above it. Ask from a chat you started.",
            short(name)
        ),
        // What is off and which level set it are the core's words; what to do about it is
        // the person's own to do.
        Refused::Limit(off @ Limit::Off { .. }) => sentence(
            &off.say()
                .replace(ASK_THE_PERSON, &format!("You can change it {IN_SETTINGS}.")),
        ),
        Refused::Limit(Limit::TooDeep { limit, .. }) => format!(
            "This chat is {limit} chats below the one you started, which is as deep as a \
             chain goes here. Ask from a chat higher up, or raise the depth {IN_SETTINGS}."
        ),
        Refused::Limit(Limit::TooManyRunning { limit, .. }) => format!(
            "This chat already has {limit} tasks that have not reported, which is as many as it \
             may have at once. Close one or wait for one to report, or raise the \
             limit {IN_SETTINGS}."
        ),
        Refused::Limit(Limit::LineageFull { limit, .. }) => format!(
            "This chat's chain already holds {limit} chats that have not reported, which is \
             as many as it may hold. Close one or wait for one to report, or raise the limit \
             {IN_SETTINGS}."
        ),
        Refused::Limit(Limit::PersonaDispatches { persona, limit, .. }) => format!(
            "Chats running as {} already have as many tasks running between them as they may, \
             which is {limit}. Wait for one to finish, or raise the limit \
             {IN_SETTINGS}.",
            short(persona)
        ),
        Refused::Limit(Limit::SessionTokens { limit, used, by }) => format!(
            "This chat's session has used {} tokens, its own chat and its tasks together as \
             their harnesses reported them, which is as many as a session may use here ({}). \
             {}",
            purlis_core::dispatchlimits::spelled(*used),
            purlis_core::dispatchlimits::spelled(u64::from(*limit)),
            if matches!(
                by,
                purlis_core::dispatchlimits::Source::Policy
                    | purlis_core::dispatchlimits::Source::PolicyRefused
            ) {
                purlis_core::dispatchlimits::ASK_AN_ADMINISTRATOR.to_owned()
            } else {
                format!("Raise the limit {IN_SETTINGS}, or start a new chat.")
            },
        ),
        Refused::Limit(Limit::PersonaFull { persona, limit, .. }) => format!(
            "As many chats already run as {} as may at once, which is {limit}. Wait for one to \
             finish, or raise the limit {IN_SETTINGS}.",
            short(persona)
        ),
        // The chat whose tab it was closed while the ask was decided (#1521).
        Refused::NotOpen(_) => format!("{}.", sentence(&why.say())),
        // Never the person's: a helper is not a tab, a held chat's tab may ask, the person's
        // ask always names a persona, it sends no message between chats, and their own
        // dispatch is not held to their never. Said as the chat is told, should one arise.
        Refused::Helper
        | Refused::Held
        | Refused::NoPersonaNamed
        | Refused::Never(_)
        | Refused::Denied(_)
        | Refused::Limit(Limit::TooManyMessages { .. }) => why.say(),
    }
}

/// `said`, opening with a capital: a refusal the core writes to follow "nothing was
/// dispatched:", read on its own in the window.
fn sentence(said: &str) -> String {
    let mut letters = said.chars();
    letters
        .next()
        .map(|first| first.to_uppercase().chain(letters).collect())
        .unwrap_or_default()
}

/// What "Ask <persona>…" offers on this project's chats: its finished personas, or why it
/// offers none, and the asks policy takes off one chat's tab.
// Its plane is a `PlaneId` the registry vouches for. On a blocking thread: it reads each
// persona's definition (SC-2).
#[tauri::command]
#[specta::specta]
pub async fn ask_persona_offer(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
) -> Result<AskOffer, String> {
    let held = planes.held(&plane)?;
    tauri::async_runtime::spawn_blocking(move || {
        let default = purlis_core::start::persona_for_a_new_chat(held.root());
        let chats: Vec<(u32, Option<String>)> = held
            .chats()
            .open_now()
            .into_iter()
            .map(|open| (open.session, open.persona.or_else(|| default.clone())))
            .collect();
        ask_offer(
            held.root(),
            &purlis_core::sandbox::policy::Locks::of(held.root()),
            &chats,
        )
    })
    .await
    .map_err(|err| format!("purlis could not read this project's personas: {err}"))
}

/// Ask `persona` from chat `session`'s tab: starts a chat as that persona, under that chat, on
/// what you typed. Its report goes to that chat, marked as started by you. Answers the new
/// chat's number; the window is told of it as it is told of any chat another chat started.
///
/// `place` is where it works (#1453): `here` for that chat's folder, `worktree` for a branch of
/// its own cut from the repo that chat works in (`worktree:<repo>` names one of several), or
/// `workspace:<name>` for another workspace, with `:worktree[:<repo>]` after it for a branch of
/// its own there (#9727).
///
/// `runs_on` is where it runs, as you picked it, with the default the dialog showed you: left
/// on a default that has changed since, it starts nothing and says so. You are not asked about
/// it again.
// On a blocking thread, as `start_chat` is: a chat on a profile resolves its launch.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn ask_persona_chat(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    session: u32,
    persona: String,
    name: String,
    ask: String,
    place: Option<String>,
    runs_on: AskRunsOn,
    columns: u16,
    rows: u16,
) -> Result<u32, String> {
    let held = planes.held(&plane)?;
    let asked = PersonAsk {
        chat: session,
        persona,
        name,
        ask,
        place,
        runs_on: runs_on.picked.map(crate::RunsOnPick::choice).transpose()?,
        default_shown: runs_on.shown,
    };
    let arrived = tauri::async_runtime::spawn_blocking(move || {
        asked_from_a_tab(&held, &plane, &asked, Size { columns, rows })
    })
    .await
    .map_err(|err| format!("purlis could not start the chat: {err}"))??;
    let started = arrived.session;
    planes.arrived(arrived);
    Ok(started)
}

/// [`ask_persona_chat`]'s work, off the window: the person's ask from a tab starts a chat of
/// theirs, so it waits while a prerequisite of the project is open (ADR 0130 §5), before the
/// policy's locks or anything else is read, so it is judged on what is there once they answer.
/// A chat's own dispatch or handoff never waits.
pub(crate) fn asked_from_a_tab(
    held: &Held,
    plane: &PlaneId,
    asked: &PersonAsk,
    size: Size,
) -> Result<Arrived, String> {
    crate::prerequisites::hold_a_start(held, &purlis_core::sandbox::Made::Window)?;
    let locks = purlis_core::sandbox::policy::Locks::of(held.root());
    ask_persona(held, plane, asked, &locks, size)
}

/// What closing chat `session` would do with the chats below it: what the close dialog says
/// before it is answered.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ClosingChat {
    /// The persona chats it dispatched as tasks, each with where it stands.
    pub tasks: Vec<PersonaChat>,
    /// Every chat below it that is at work, by name, deepest first: its tasks that have not
    /// reported, the chats it handed work to that are mid-turn, and the same below those. With
    /// any, the close asks once: keep them running, or stop them.
    pub running: Vec<String>,
    /// How many tasks that wait on their requests end with it (#10654): those no chat is left
    /// above to send a fix. One a chat further up can still wake waits on, and is not counted.
    pub waiting: u32,
    /// The same, where the chats of `running` are stopped with it.
    pub waiting_if_stopped: u32,
}

/// What closing chat `session` would do with the chats below it: its persona chats, each with
/// where it stands and whether it closes too, and every chat below it that is at work.
// Its plane is a `PlaneId` the registry vouches for. Off the window's thread: in a project with a
// task that waits on its request it reads dispatch records.
#[tauri::command]
#[specta::specta]
pub async fn persona_chats_of(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    session: u32,
) -> Result<ClosingChat, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "persona_chats_of",
        "reading what closing a chat does",
        move || Ok(closing_chat_of(&held, session)),
    )
    .await
}

/// [`ClosingChat`] for chat `session` of `held`.
pub(crate) fn closing_chat_of(held: &Held, session: u32) -> ClosingChat {
    let tasks = persona_chats(held, session);
    // Its reported tasks that close with it are gone for one that waits below them too.
    let mut gone = vec![session];
    gone.extend(
        tasks
            .iter()
            .filter(|task| task.closes_with_its_asker)
            .map(|task| task.session),
    );
    let mut stopped = gone.clone();
    stopped.extend(at_work_below(held, session));
    let [waiting, waiting_if_stopped] = crate::waitends::ending_with_each(held, [&gone, &stopped]);
    ClosingChat {
        running: running_below(held, session),
        waiting,
        waiting_if_stopped,
        tasks,
    }
}

/// What a close that stops the chats below does next with the chat itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum ThenClose {
    /// Close it now.
    Close,
    /// Smart close it: it is asked for its session record, and closes when that is saved.
    SmartClose,
}

/// **Stop them**, your answer to what closing chat `session` asks: every chat at work below
/// it is stopped, and then it is closed (`then: close`), in one step, so it
/// cannot start another in between. For a Smart close (`then: smart_close`) the chats below
/// are stopped now, and any it starts while it writes its record are stopped as it closes.
/// Each chat below gets one short turn to write what it did, as any stopped chat does, and
/// the chat that asked for it is told the operator stopped it. Answers the chats this closed
/// at once: the chat itself, where it was closed.
// On a blocking thread: ending a program waits for it to go.
#[tauri::command]
#[specta::specta]
pub async fn close_chat_stopping(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    session: u32,
    then: ThenClose,
) -> Result<Vec<u32>, String> {
    let held = planes.held(&plane)?;
    tauri::async_runtime::spawn_blocking(move || {
        held.close_chat_stopping(session, then == ThenClose::Close)
    })
    .await
    .map_err(|err| format!("purlis could not stop those chats: {err}"))
}

#[cfg(test)]
mod tests;

/// The answer to a hook's ask for a remote's ref tips ([`Ask::RemoteRefs`], #7302).
#[cfg(feature = "forge-wiring")]
fn remote_refs_answer(held: &Held, chat: u32, url: &str) -> Answer {
    let session = crate::forgeroute::ChatSession::new(held.root(), chat);
    match crate::forgeroute::remote_refs(&session, url) {
        Ok(tips) => Answer::RemoteRefs { tips },
        Err(why) => Answer::No { why },
    }
}

#[cfg(not(feature = "forge-wiring"))]
fn remote_refs_answer(_: &Held, _chat: u32, _url: &str) -> Answer {
    Answer::No {
        why: "this chat has no forge route".to_owned(),
    }
}

/// The answer to a chat's vouch for a request's head ([`Ask::Vouch`], #10645).
#[cfg(feature = "forge-wiring")]
fn vouch_answer(held: &Held, asked: &purlis_core::hookwire::VouchAsk) -> Answer {
    use purlis_core::repocmd::Say;
    use purlis_core::tui::Markup;
    // A chat on a pool's runner or a native host, by the link its line came over or the app's own
    // record of where it runs.
    if crate::runnerdispatches::heard_from_a_pool(held, asked.chat).is_some() {
        return no(crate::forgeroute::vouching::NotVouched::Elsewhere.to_string());
    }
    let session = crate::forgeroute::ChatSession::new(held.root(), asked.chat);
    let open = held.chats().record().chats;
    match crate::forgeroute::vouching::vouch(&session, &open, asked) {
        Ok(said) => Answer::Said {
            lines: vec![Say::Plain(Markup::new().text(said))],
            code: 0,
        },
        Err(why) => no(why),
    }
}

#[cfg(not(feature = "forge-wiring"))]
fn vouch_answer(_: &Held, _: &purlis_core::hookwire::VouchAsk) -> Answer {
    no("this chat has no forge route".to_owned())
}
