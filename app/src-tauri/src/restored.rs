// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The app's half of tasks across a restart, and of a task whose asking chat has gone (#1513,
//! V100-63, V100-64). The rules are `purlis_core::dispatchrestart`'s; this module feeds them
//! what only the app has (which chats it opened, which wait to start, which it is about to
//! start) and does what they answer.
//!
//! # At a launch
//!
//! [`begin`] reads the dispatch store once and says, of the record of open chats, which
//! tasks still owing a report are told to carry on as they start, and which cannot be told so
//! and are left out: those have ended by itself, and the chat that asked is told, once.
//!
//! **A refused start is not an end.** A task whose start the launch refused (every agent was
//! stopped, a profile wants approving again, a folder moved) waits in the list of chats that
//! did not start, its dispatch still running, drawn under the chat that asked (#1497). **Try
//! to start again** on that row starts it told to carry on, while that dispatch still runs
//! ([`retrying`], for every chat its project is short of: the project's one Retry, #5324);
//! **End task** on it ends it and tells the chat that asked
//! (`crate::unstarted::end`). Forget, for a chat listed across the window, does the same
//! ([`forgetting`]).
//!
//! A dispatch whose chat neither came back nor waits to has ended, **where the record was read
//! or the person chose to start fresh**: a record that could not be read says nothing about
//! which chats are gone, and ends nothing.
//!
//! **Nothing is dispatched a second time**: a task comes back on its conversation, told one
//! fixed sentence, never its brief; and a brief its asking chat sends again after its run
//! began anew, while the task it started before is still at work, is refused
//! ([`refuse_twice`]).
//!
//! # A report whose asking chat has gone
//!
//! A task's report kept for its workspace because the chat that asked had gone, or left for
//! that chat and unread when it closed, is marked on the task's dispatch record
//! ([`kept_for_its_asker`], [`unread_at_close`]). When that chat comes back (a launch, Retry
//! now on a chat that did not start, Resume from one of its session records, Reopen on its
//! finished row where it was a task), every such report is taken back from the workspace
//! before the chat starts and handed to it once it has: **its record says it is owed until
//! then**, so a start the app dies in leaves it owed and not lost. **A report that lands after the chat came back** goes to it at once: the chat that
//! resumed one of its session records knows whose they were
//! (`purlis_core::reopen::Identity::resumed_from`).
//!
//! Every hand-over runs under `Chats::deciding()`, the lock a report is delivered under, so a
//! report that lands while an asking chat starts goes either to it or onto its record, and is
//! taken from there.

use std::path::Path;

use purlis_core::dispatchrecord::{self, ChatRef};
use purlis_core::dispatchrestart::{self, AtLaunch, NotBack, Owing};
use purlis_core::reopen::{Chat, Record};

use crate::planes::Held;

/// A launch's put-back between its two halves: what [`begin`] read and registered, for
/// [`finish`] to start.
pub(crate) struct Begun {
    records: Vec<dispatchrecord::Record>,
    launch: AtLaunch,
    coming: AskerComing,
    /// The chats the session host still ran from before this window, by number: reattached,
    /// so their programs kept running across the restart (#3900). Read before they are.
    kept: Vec<u32>,
    /// The chats held for the person to start ([`held_for_the_person`]), by id.
    aside: Vec<String>,
}

/// **Puts back `record` at a launch** (#1513), as `Chats::put_back_telling` does, with what is
/// said above. In two halves, so a launch can do the second behind the window
/// (`crate::restoring`): this one, then [`finish`].
///
/// The first half reads the dispatch store once, decides what each chat is told, takes the
/// reports kept for the chats coming back, and **registers** those chats
/// (`Chats::begin_put_back`). It starts nothing, so it is quick however many there are.
pub(crate) fn begin(held: &Held, record: &Record) -> Begun {
    let records = dispatchrecord::list(held.root());
    // A task the session host still runs from before this window is reattached, at work, and
    // never ended for what it could be resumed by (#2006). One whose pool's runner went while
    // its project was not held ends with that runner (#4528): its conversation went with it. One
    // whose runner was left behind on another engine meanwhile ends saying so (#8473).
    let pools_in = held.chats().pools_in();
    let runner_of = |chat: &Chat| {
        pools_in
            .as_deref()
            .zip(chat.number)
            .and_then(|(config, number)| {
                purlis_core::pools::where_chat_s_runner_is(config, held.root(), number)
            })
    };
    let launch = dispatchrestart::at_launch_where(
        held.root(),
        record,
        &records,
        &|chat| held.chats().left_running(chat),
        &runner_of,
        // A home `purlis pool left-behind --remove` removed holds no conversation (#8531), nor
        // one a runner made since under a freed name holds (#8581). Where nothing says, the mark
        // stands.
        &|home, container| crate::hostlost::still_left_behind(pools_in.as_deref(), home, container),
    );
    for chat in &launch.not_resumed {
        tracing::info!(
            "purlis: task chat '{}' could not be told to carry on; it has ended, and the chat \
             that asked is told",
            chat.label.as_deref().unwrap_or(&chat.name)
        );
    }
    // Each ends for good here, and keeps its card (#6487).
    crate::chatcard::keep_closed_records(
        held.root(),
        &launch.not_resumed,
        "that could not carry on at a launch",
    );
    crate::chatcard::keep_closed_records(
        held.root(),
        &launch.waits_ended,
        "that waited on a request and could not be brought back",
    );
    let coming = coming_back(held, &launch);
    let kept = launch
        .back
        .chats
        .iter()
        .filter(|chat| held.chats().left_running(chat))
        .filter_map(|chat| chat.number)
        .collect();
    // **A task a chat on a pool's runner asked for waits for the person** (ADR 0078): it is
    // held aside as a chat that did not start, under the chat that asked, and starts only on
    // their Try to start again. Registered once the rest are, so a record written meanwhile
    // holds every chat.
    let (mut starting, waiting) = held_for_the_person(held, &launch);
    // A task that waited for disk and whose dispatch has a record was being cut as the app ended
    // (#8208): the record is its end, and it does not wait again.
    starting
        .waiting_for_disk
        .retain(|task| records.iter().all(|record| record.id != task.id));
    let ended_with_their_runners =
        held.chats()
            .begin_put_back(&starting, &|chat| launch.told(chat), &|chat| {
                launch.ended_with_its_runner(chat)
            });
    for chat in &ended_with_their_runners {
        ended_with_its_runner(held, chat);
    }
    let aside = waiting
        .iter()
        .filter_map(|one| one.chat.identity.id.clone())
        .collect();
    for one in waiting {
        held.chats().keep_waiting(one);
    }
    Begun {
        records,
        launch,
        coming,
        kept,
        aside,
    }
}

/// **Chat `chat`, put back unstarted, ended with its runner** (#8471): its pool's runner went
/// while its project was not held, and its conversation with it. Said as the window says a chat
/// whose program ended with a runner gone for good (#4350): its run ended, and its pane says it
/// ended with its runner, with no Resume. One whose runner was left behind on another engine
/// (#8473) says that instead, naming that runner's home, as its record's mark does (#8509).
fn ended_with_its_runner(held: &Held, chat: &Chat) {
    let Some(session) = chat.number else {
        return;
    };
    if chat.left_behind_in.is_some() {
        tracing::info!(
            "purlis: chat '{}' is put back ended: its pool's runner was left behind on another \
             Docker engine, with its conversation",
            chat.label.as_deref().unwrap_or(&chat.name)
        );
    } else {
        tracing::info!(
            "purlis: chat '{}' is put back ended: its pool's runner is gone, and its \
             conversation went with it",
            chat.label.as_deref().unwrap_or(&chat.name)
        );
    }
    {
        let board = held.hooks().shared_board();
        let mut board = crate::hooks::held_board(&board);
        board.opened_as(
            session,
            chat.harness(),
            chat.resume.as_ref().map(ToString::to_string),
            chat.graded,
        );
        board.exited(session, None);
    }
    held.lost_with_the_host().note(
        session,
        crate::hostlost::LostRun {
            left_in: crate::hostlost::LeftIn::Failed,
            resumable: false,
            // One whose runner was left behind on another engine is put back so too, unstarted
            // (#8473), and its record's mark names that runner's home, where its conversation
            // still is (#8509): it is said to be left behind, as at runtime, and not gone.
            with_the_runner: chat.left_behind_in.is_none(),
            pool_forgotten: false,
            left_behind_in: chat.left_behind_in.clone(),
        },
    );
}

/// **What a launch starts, and the tasks it holds for the person**: `launch`'s record without
/// each task still owing its report whose asking chat ran on a pool's runner
/// ([`ran_on_a_pool`]), and those tasks, each to wait as a chat that did not start. Nothing
/// starts a task a runner chat asked for without the person, a launch included: the chat that
/// asked would have had its dispatch held for their Approve (`crate::runnerdispatches`). A task
/// the session host still runs is no start, and comes back as it is.
fn held_for_the_person(held: &Held, launch: &AtLaunch) -> (Record, Vec<crate::chats::WaitingChat>) {
    let back = &launch.back;
    let mut starting = Vec::new();
    let mut waiting = Vec::new();
    for chat in &back.chats {
        let pool = chat
            .identity
            .id
            .as_deref()
            .filter(|id| launch.is_a_listed_task(id))
            .filter(|_| !held.chats().left_running(chat))
            .and(chat.from.as_ref())
            .and_then(|from| {
                back.chats.iter().find(|asker| {
                    asker.number == Some(from.chat)
                        || (from.id.is_some() && asker.identity.id == from.id)
                })
            })
            .and_then(|asker| ran_on_a_pool(held, asker));
        match pool {
            Some(pool) => waiting.push(crate::chats::WaitingChat {
                chat: chat.clone(),
                why: format!(
                    "the chat that asked for it runs on pool {pool}'s runner, so it starts \
                     again only when you start it: Try to start again, or End task"
                ),
                approval: None,
                told: launch.told(chat),
            }),
            None => starting.push(chat.clone()),
        }
    }
    // The numbers the held tasks keep are never dealt to another chat.
    let dealt = waiting
        .iter()
        .filter_map(|one| one.chat.number)
        .fold(back.dealt, u32::max);
    (
        Record {
            chats: starting,
            dealt,
            ..back.clone()
        },
        waiting,
    )
}

/// **The pool chat `asker` ran on**, by its record: the pool its start chose, else the pool this
/// machine kept it on (`chatsOnPools`), else the pool its workspace or project runs its chats
/// on now, which is where it starts again. `None` for a chat of this machine.
pub(crate) fn ran_on_a_pool(held: &Held, asker: &Chat) -> Option<String> {
    use purlis_core::machine::StartChoice;
    match &asker.runs_on {
        Some(StartChoice::Pool(pool)) => return Some(pool.clone()),
        Some(StartChoice::ThisMachine) => return None,
        None => {}
    }
    let config = held.chats().pools_in()?;
    if let Some(kept) = asker
        .number
        .and_then(|number| purlis_core::pools::chat_on_pool(&config, held.root(), number))
    {
        return Some(kept.pool);
    }
    let workspace = asker
        .cwd
        .as_deref()
        .and_then(|cwd| purlis_core::active::workspace_of_tree(held.root(), cwd))?;
    purlis_core::machine::read(&config)
        .store
        .chat_place(held.root(), &workspace, None)
        .pool
}

/// The second half of a launch's put-back: starts the chats [`begin`] registered
/// (`Chats::finish_put_back`), and then settles what the launch owes its tasks. It answers,
/// with the chats that came back, when every chat has been tried, so a launch calls it off
/// the window's thread. `settles` says the record was read, or the person chose to start
/// fresh: only then is a dispatch nothing brings back ended.
pub(crate) fn finish(
    held: &Held,
    begun: Begun,
    size: purlis_core::engine::Size,
    settles: bool,
) -> Vec<crate::chats::Open> {
    let Begun {
        records,
        launch,
        coming,
        kept,
        aside,
    } = begun;
    let opened = held.chats().finish_put_back(size);
    // **A quit, or the project's close, that began while the chats were starting cut the
    // launch short.** The chats that had not started are in the record it wrote, for the next
    // launch, so nothing is settled against them here: a task among them has not ended. The
    // reports taken for the chats coming back go back where they were.
    if held.chats().ending() {
        let _deciding = held.chats().deciding();
        coming.back_to_open(held);
        return opened;
    }
    // Only the chats that started: one waiting to start is marked if it starts (`retrying`).
    for open in &opened {
        // As old as its dispatch's record says, which the ledger did not see (#1463).
        // And how it came back across the restart (#3900).
        let ran_on = kept.contains(&open.session);
        crate::dispatched::brought_back(held, open.session, &records, Some(ran_on));
    }
    crate::waitback::back(held, &launch, &records, &aside);
    // The chats of the project's home that this window did not take back are not gone either
    // (#10618): where which they are cannot be told, nothing is ended for not having come back.
    let read = settles;
    let at_home = purlis_core::homechats::open_at_home(held.root());
    let settles = read && at_home.is_ok();
    let at_home = at_home.unwrap_or_default();
    // A question of a task that did not come back ended with it (#4553), where this launch
    // knows that. And each chat asked one it never saw is told.
    if settles {
        let back: Vec<String> = launch
            .back
            .chats
            .iter()
            .filter_map(|chat| chat.identity.id.clone())
            .chain(at_home.iter().map(|chat| chat.id.clone()))
            .collect();
        crate::dispatched::only_these_came_back(held, &back);
        // And an earlier chat's branch names the forge no longer lists are freed (#9196).
        held.chats().free_ended_names();
        // And a chat purlis no longer has any record of keeps no browser answer (#7190): not
        // one that merely closed, which may be resumed, and never another window's live chat.
        let open_here = |id: &str| held.chats().id_is_open(id);
        match crate::chatbrowsers::chats_that_exist(held.root(), &back, &open_here) {
            Some(exists) => held.browsers().prune_answers(
                &exists,
                crate::chatbrowsers::answers_spared_since(held.root()),
            ),
            None => tracing::warn!(
                "purlis: a chat record did not read, so no kept browser answer was dropped"
            ),
        }
        // And a chat that did not come back waits on no Secret ask kept for it (#5079).
        let numbers: Vec<u32> = launch
            .back
            .chats
            .iter()
            .filter_map(|chat| chat.number)
            .chain(at_home.iter().map(|chat| chat.number))
            .collect();
        held.secret_asks().only_these_came_back(&numbers);
    } else if !read {
        // With no record read, this launch deals chat numbers afresh: a kept ask's numbers would
        // name chats that are not the ones that asked, so none of them waits on it (#5079). An
        // ask only they waited on goes, and is asked again by a chat that misses its key.
        held.secret_asks().only_these_came_back(&[]);
    }
    crate::dispatched::askers_told_again(held);
    after_put_back(held, &launch, coming, settles, &at_home);
    if settles {
        let unsaid = crate::waitback::ended_unsaid(&launch, &records);
        crate::waitback::tell_what_ended(held, unsaid);
    }
    // What the chats queued while the app was away is delivered now that their tasks are back
    // (#3902), with nobody acting.
    crate::dispatched::deliver_all_queued(held);
    // Last, with every chat that comes back known: a waiting task no chat is left to wake ends.
    crate::waitends::put_back_settled(held, settles);
    opened
}

/// The reports kept for chats `launch` brings back, taken from their workspaces before any of
/// those chats starts: handed to each once it has ([`after_put_back`]). One that comes back
/// ended with its runner starts nothing (#8471), so what is kept for it stays where it is.
fn coming_back(held: &Held, launch: &AtLaunch) -> AskerComing {
    let chats: Vec<Known> = launch
        .back
        .chats
        .iter()
        .filter(|chat| !launch.ended_with_its_runner(chat))
        .map(Known::of)
        .collect();
    AskerComing::take(held, move |dispatch| {
        chats.iter().any(|chat| chat.asked(dispatch))
    })
}

/// A chat as the reports kept for it are matched to it: its id, and the chat it resumed.
struct Known {
    id: Option<String>,
    resumed_from: Option<String>,
}

impl Known {
    fn of(chat: &Chat) -> Self {
        Self {
            id: chat.identity.id.clone(),
            resumed_from: chat.identity.resumed_from.clone(),
        }
    }

    /// Whether `dispatch` was asked for by this chat, or by the chat it resumed.
    fn asked(&self, dispatch: &dispatchrecord::Record) -> bool {
        let asker = dispatch.asker.chat.id.as_ref();
        asker.is_some() && (asker == self.id.as_ref() || asker == self.resumed_from.as_ref())
    }
}

/// **After the launch's put-back** (#1513): what could not be told to carry on has ended by
/// itself and its asking chat is told; where `settles`, what neither came back nor waits, nor is
/// one of `at_home`, has ended; the reports kept for chats that came back are handed to them.
fn after_put_back(
    held: &Held,
    launch: &AtLaunch,
    coming: AskerComing,
    settles: bool,
    at_home: &[purlis_core::homechats::HomeChat],
) {
    let root = held.root();
    let now = jiff::Timestamp::now();
    let deciding = held.chats().deciding();
    let mut told = Vec::new();
    for chat in &launch.not_resumed {
        told.extend(end_it(held, chat, launch.why_not_back(chat), now));
    }
    if settles {
        let waiting: Vec<String> = held
            .chats()
            .would_not_start()
            .into_iter()
            .map(|one| one.id)
            .collect();
        let live = |worker: &ChatRef| {
            worker.id.as_ref().is_some_and(|id| {
                waiting.contains(id)
                    || held.chats().id_is_open(id)
                    || at_home.iter().any(|chat| &chat.id == id)
            })
        };
        // A task's asking chat is back where it is, or where an open chat or one waiting to
        // start resumed it: that chat is handed the report below (#1556).
        let resumers: Vec<Known> = held
            .chats()
            .waiting_to_start()
            .iter()
            .map(|one| Known::of(&one.chat))
            .collect();
        let asker_back = |dispatch: &dispatchrecord::Record| {
            live(&dispatch.asker.chat)
                || asked_by_an_open_chat(held, dispatch)
                || resumers.iter().any(|chat| chat.asked(dispatch))
        };
        dispatchrestart::settle_after_launch(root, live, asker_back, now);
    }
    // What was kept for a chat that is open now is handed to it: taken before the put-back,
    // and what a settle above kept for one.
    let settled = AskerComing::take_under(held, |dispatch| asked_by_an_open_chat(held, dispatch));
    coming.back_to_open(held);
    settled.back_to_open(held);
    drop(deciding);
    tell_the_ledger(held, told);
    held.rows_changed();
}

/// Whether an open chat asked for `dispatch`, or resumed the chat that did.
pub(crate) fn asked_by_an_open_chat(held: &Held, dispatch: &dispatchrecord::Record) -> bool {
    held.chats()
        .open_now()
        .iter()
        .filter_map(|open| held.chats().recorded_chat(open.session))
        .any(|chat| Known::of(&chat).asked(dispatch))
}

/// [`dispatchrestart::end_at_launch`] for `chat`, with what to tell the ledger where it told
/// the chat that asked. The open chat under the number the entry names is passed by its id,
/// and the core tells it only where it is the chat the dispatch was asked by.
fn end_it(
    held: &Held,
    chat: &Chat,
    why: NotBack,
    now: jiff::Timestamp,
) -> Option<(u32, dispatchrestart::Ended)> {
    let asker = chat
        .from
        .as_ref()
        .and_then(|from| held.chats().chat_at(from.chat))
        .and_then(|at| at.id);
    match dispatchrestart::end_at_launch(held.root(), chat, asker.as_deref(), why, now) {
        Ok(Some(ended)) if ended.file.is_some() => Some((ended.asker, ended)),
        Ok(_) => None,
        Err(why) => {
            tracing::warn!("purlis: a task that did not come back was not settled ({why})");
            None
        }
    }
}

/// What waits in an asking chat's folder is a closed task's report: a wait on it reads it, and
/// the asking chat is told a report landed, as for any closed task. Never under the lock.
fn tell_the_ledger(held: &Held, told: Vec<(u32, dispatchrestart::Ended)>) {
    for (asker, ended) in told {
        if let Some(task) = ended.task {
            let mut ledger = held.tasks().ledger();
            ledger.reported(task, asker, ended.report, ended.file);
            ledger.forget(task, Some((asker, &ended.name)));
        }
        crate::dispatched::told_or_settled(held, asker);
    }
}

/// Chat `chat`, which a launch could not start, is let go: no chat waits for it to start any more,
/// so the tasks waiting on their requests below it are looked at (#10649).
pub(crate) fn let_go(held: &Held, chat: &Chat) {
    let ended = chat.identity.id.clone().map(|id| crate::waitends::Ended {
        id,
        name: purlis_core::reopen::shown_name(chat, None),
    });
    crate::waitends::chats_ended(held, ended.into_iter().collect());
}

/// **Forget on a chat a launch could not start** (#1513): `forget` lets it go, and where it was
/// a task still owing its report, it has ended by itself and the chat that asked is told,
/// once. One that waited on its request had reported, and ends with that report. Anything else is
/// forgotten as it always was. Either keeps its closed record (#6487).
pub(crate) fn forgetting(
    held: &Held,
    id: &str,
    forget: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    let chat = held.chats().waiting_chat(id);
    forget()?;
    let Some(chat) = chat else {
        return Ok(());
    };
    // And its push asks go with it (#10508).
    crate::chatpush::lost_as_let_go(held, &chat);
    // It ends for good here, and keeps its card (#6487).
    crate::chatcard::keep_closed_records(
        held.root(),
        std::iter::once(&chat),
        "forgotten after it did not start",
    );
    held.chat_left(chat.cwd.as_deref());
    if !crate::waitback::let_go_unopened(held, &chat) {
        let told = {
            let _deciding = held.chats().deciding();
            end_it(held, &chat, NotBack::LetGo, jiff::Timestamp::now())
        };
        tell_the_ledger(held, told.into_iter().collect());
    }
    held.rows_changed();
    let_go(held, &chat);
    Ok(())
}

/// **A brief its asking chat already dispatched before its current run is refused** (#1513):
/// the chat `asker`, whose run began after it dispatched the task (purlis restarted it, or it
/// was started again or cleared), sends `brief` to `persona` again while that task still works.
/// A chat in the run that dispatched it is asking for a second task on purpose, and gets one.
pub(crate) fn refuse_twice(
    held: &Held,
    asker: u32,
    asking: &Chat,
    persona: Option<&str>,
    brief: &str,
) -> Result<(), String> {
    let (Some(id), Some(run)) = (
        asking.identity.id.as_deref(),
        asking.identity.run.as_deref(),
    ) else {
        return Ok(());
    };
    let me = ChatRef {
        chat: asker,
        id: Some(id.to_owned()),
        ..ChatRef::default()
    };
    let restored =
        dispatchrestart::made_before_its_run(dispatchrecord::list(held.root()), &me, run);
    let Some(before) = dispatchrestart::dispatched_before(&restored, persona, brief) else {
        return Ok(());
    };
    // By its number now: a task brought back keeps its id, and its number is its own.
    let number = held.chats().open_now().into_iter().find(|one| {
        held.chats().chat_at(one.session).and_then(|at| at.id) == before.worker.chat.id
    });
    match number {
        Some(open) => Err(dispatchrestart::not_again(
            before.task.as_deref().unwrap_or(&before.worker.chat.name),
            open.session,
        )),
        // Its chat is not open: nothing of it is at work, and a new task is a new task.
        None => Ok(()),
    }
}

/// **The session record chat `chat` wrote**, by its project-relative path: the one the app noted
/// in this launch, else the newest its dispatch record's chat wrote (#1456, #1513,
/// [`dispatchrecord::worker_last_record`]: the record's own key names its first, #9641). The
/// app's note is kept in memory and is gone after a relaunch; the record is not.
pub(crate) fn its_session_record(held: &Held, chat: u32) -> Option<String> {
    held.chats().last_record(chat).or_else(|| {
        let me = crate::dispatches::chat_ref(held, chat)?;
        let record = dispatchrecord::latest_for(held.root(), &me)?;
        dispatchrecord::worker_last_record(held.root(), &record)
    })
}

/// **A task's report was kept for its workspace, at `file`, because the chat that asked had
/// gone** (#1513): its dispatch record says so, and names the file, so that chat is handed it
/// if the person reopens it ([`to_a_resumed_asker`] hands it at once to one already reopened).
/// `chat` is the task's chat, still open. Under the lock a report is delivered under. `again`
/// says it is a task's later report (#1768), which the record names in place of the one before.
pub(crate) fn kept_for_its_asker(held: &Held, chat: u32, file: &Path, again: bool) {
    let Some(me) = crate::dispatches::chat_ref(held, chat) else {
        return;
    };
    let Some(record) = dispatchrecord::latest_for(held.root(), &me) else {
        return;
    };
    let kept = purlis_core::handback::kept_name(held.root(), file);
    let marked = if again {
        dispatchrecord::kept_undelivered_again(held.root(), &record.id, kept.as_deref())
    } else {
        dispatchrecord::kept_undelivered(held.root(), &record.id, kept.as_deref())
    };
    if let Err(why) = marked {
        tracing::warn!(
            "purlis: a report kept for a workspace was not marked for its asker ({why})"
        );
    }
}

/// **Task chat `chat`'s dispatch has just ended, and its report reached no chat** (#1513):
/// where an open chat resumed the chat that asked (`Identity::resumed_from`), the report is
/// handed to that chat now, once, and taken back from the workspace. Called as the record is
/// closed, under the lock a report is delivered under: only an ended record is handed over.
pub(crate) fn to_a_resumed_asker(held: &Held, chat: u32) {
    let Some(me) = crate::dispatches::chat_ref(held, chat) else {
        return;
    };
    let Some(record) = dispatchrecord::latest_for(held.root(), &me) else {
        return;
    };
    let (Some(_), Some(asker)) = (record.undelivered.as_ref(), record.asker.chat.id.as_deref())
    else {
        return;
    };
    let resumed = held.chats().open_now().into_iter().find(|open| {
        held.chats()
            .recorded_chat(open.session)
            .is_some_and(|one| one.identity.resumed_from.as_deref() == Some(asker))
    });
    if let Some(resumed) = resumed {
        let owing = dispatchrestart::take_back(held.root(), |one| one.id == record.id);
        dispatchrestart::hand_to(held.root(), &owing, resumed.session);
    }
}

/// **Chat `session` is closing** (#1513): `asker` is it, as a record names it, read while it
/// was open. The task reports that waited for its next turn were moved to its workspace
/// (`moved`), and their records say so. A chat started again in its place carries them on, so
/// nothing is marked for it. `resumed_from` is the chat it resumed, read while it was open:
/// what it was handed was asked for by that chat (#1546).
pub(crate) fn unread_at_close(
    held: &Held,
    session: u32,
    asker: Option<&ChatRef>,
    resumed_from: Option<&str>,
    moved: &[(purlis_core::handback::Handback, Option<std::path::PathBuf>)],
) {
    let Some(asker) = asker else {
        return;
    };
    if moved.is_empty() || crate::dispatches::carried_on(held, session, asker) {
        return;
    }
    dispatchrestart::unread_at_close(held.root(), asker, resumed_from, moved);
}

/// **Resume from the session record at `path`** (#1513, V100-64): `chat` is the chat that
/// resumes it, which `start` starts.
///
/// The chat that wrote the record is known by the dispatches it asked for, which name the
/// record as its first, or whose newest it is (`dispatchrecord::askers`, #8558),
/// and the new chat is started as having resumed it (`Identity::resumed_from`): a report of
/// one of its tasks that lands later reaches the new chat ([`kept_for_its_asker`]). The reports
/// kept for it already are taken from the workspace before the start and left for the new
/// chat's next turn once it has started. What `start` answers is answered.
///
/// **It carries the lineage root of the chat that wrote the record** (#10640), and that chat is
/// the one the app's own records name. A session record is a file a chat may write, so where
/// only the record says whose it is, or says another chat than the app does, the root is unknown.
pub(crate) fn resuming(
    held: &Held,
    path: &str,
    mut chat: Chat,
    start: impl FnOnce(&Chat) -> Result<u32, String>,
) -> Result<u32, String> {
    let named = |record: &dispatchrecord::Record| {
        record.asker.session_record.as_deref() == Some(path)
            || record.asker_last_record.as_deref() == Some(path)
    };
    // The chat's newest record is kept once, by its ULID, and no longer on every record it
    // asked for (#8558): a record names it only as an older build wrote it.
    let wrote = dispatchrecord::list(held.root())
        .into_iter()
        .find(|record| named(record) && record.asker.chat.id.is_some())
        .and_then(|record| record.asker.chat.id)
        .or_else(|| dispatchrecord::askers::wrote(held.root(), path));
    if chat.identity.resumed_from.is_none() {
        // One that cannot be named is said to be one, so the chat never reads as having resumed none.
        chat.identity.resumed_from = wrote
            .clone()
            .or_else(|| Some(purlis_core::reopen::A_CHAT_NOT_NAMED.to_owned()));
    }
    let source = wrote
        .as_deref()
        .filter(|_| chat.identity.resumed_from == wrote);
    chat.identity.root = Some(root_carried_from(held, source));
    let coming = AskerComing::take(held, |record| {
        named(record) || (wrote.is_some() && record.asker.chat.id == wrote)
    });
    let started = start(&chat);
    coming.back(held, started.as_ref().copied());
    if let (Ok(session), Some(wrote)) = (&started, &wrote) {
        crate::waitback::resumed(held, *session, wrote);
    }
    started
}

/// The lineage root a chat started from chat `source` carries (#10640), by the app's records of
/// it ([`purlis_core::lineageroot::read`]): unknown where they do not say, or name no chat.
pub(crate) fn root_carried_from(
    held: &Held,
    source: Option<&str>,
) -> purlis_core::reopen::CarriedRoot {
    purlis_core::reopen::CarriedRoot::read(source.and_then(|id| {
        purlis_core::lineageroot::read(held.root(), &held.chats().record().chats, id)
    }))
}

/// **Retry now** (or a task row's **Try to start again**) on the chat with id `id` that a
/// launch could not start (#1513): as [`resuming`], for the reports kept while it was not open,
/// by its id.
///
/// **A task is told to carry on only while its dispatch is at work** (#1546): one whose record
/// another hand ended while it waited is not told to carry on (`dispatchrestart::still_at_work`).
/// What the restart ended of its own work is still told (#5752).
pub(crate) fn retrying(
    held: &Held,
    id: &str,
    start: impl FnOnce() -> Result<u32, String>,
) -> Result<u32, String> {
    let ended = held.chats().waiting_to_start().into_iter().any(|one| {
        one.chat.identity.id.as_deref() == Some(id)
            && one.told.is_some()
            && !dispatchrestart::still_at_work(
                held.root(),
                &dispatchrecord::list(held.root()),
                &one.chat,
            )
    });
    if ended {
        held.chats().tell_no_carry_on(id);
    }
    let started = coming_back_as(held, id, start);
    if let Ok(task) = &started {
        // Its push asks, set aside while it waited to start, are listed again (#10508).
        purlis_core::windowonly::came_back(held.root(), id, *task);
        crate::dispatched::question_brought_back(held, *task);
        crate::dispatched::askers_told_again(held);
        crate::waitback::words_back(held, *task);
        crate::waitback::tell_what_ended(held, held.tasks().take_unsaid());
    }
    started
}

/// **Reopen on a finished task's row** (#1546): the task chat with id `id` comes back as a chat
/// of its own, and is handed the reports of the tasks it had asked for that were kept because
/// it had gone, as [`resuming`] hands them. One that lands later reaches it through
/// `Identity::resumed_from` ([`to_a_resumed_asker`]).
pub(crate) fn reopening(
    held: &Held,
    id: &str,
    start: impl FnOnce() -> Result<u32, String>,
) -> Result<u32, String> {
    let started = coming_back_as(held, id, start);
    if let Ok(session) = &started {
        crate::waitback::resumed(held, *session, id);
    }
    started
}

/// The chat with id `id` starts: the reports kept for it are taken from the workspace before,
/// and handed to it once it has.
fn coming_back_as(
    held: &Held,
    id: &str,
    start: impl FnOnce() -> Result<u32, String>,
) -> Result<u32, String> {
    let coming = AskerComing::take(held, |record| record.asker.chat.id.as_deref() == Some(id));
    let started = start();
    coming.back(held, started.as_ref().copied());
    started
}

/// The reports kept for a chat that is about to come back, taken from where they wait.
#[must_use = "what was taken goes to the chat once it starts, or back where it was"]
struct AskerComing(Vec<Owing>);

impl AskerComing {
    /// Takes the reports kept for the chat `asked` answers for, under the lock a report is
    /// delivered under.
    fn take(held: &Held, asked: impl Fn(&dispatchrecord::Record) -> bool) -> Self {
        let _deciding = held.chats().deciding();
        Self::take_under(held, asked)
    }

    /// [`Self::take`], under the caller's hold of that lock.
    fn take_under(held: &Held, asked: impl Fn(&dispatchrecord::Record) -> bool) -> Self {
        Self(dispatchrestart::take_back(held.root(), asked))
    }

    /// The chat came back as `session`, or did not start: each report is left for its next
    /// turn, or put back where it was.
    fn back(self, held: &Held, started: Result<u32, &String>) {
        let _deciding = held.chats().deciding();
        match started {
            Ok(session) => Self::hand_over(held, &self.0, session),
            Err(_) => dispatchrestart::give_back(held.root(), &self.0),
        }
    }

    /// Each of `owing` is left for chat `session`'s next turn. Which file it waits in is kept: a
    /// task's end this window is told of later is recorded with it (#2226).
    fn hand_over(held: &Held, owing: &[Owing], session: u32) {
        for one in dispatchrestart::hand_to(held.root(), owing, session) {
            held.tasks().handed_over(one.id, session, one.file);
        }
    }

    /// Each report to the open chat its record names, by id, or that resumed that chat; the
    /// rest put back where they were. Under the caller's hold of the lock.
    fn back_to_open(self, held: &Held) {
        let open: Vec<(u32, Known)> = held
            .chats()
            .open_now()
            .into_iter()
            .filter_map(|one| {
                let chat = held.chats().recorded_chat(one.session)?;
                Some((one.session, Known::of(&chat)))
            })
            .collect();
        let mut not_open = Vec::new();
        for one in self.0 {
            let own = |known: &Known| one.asker.id.is_some() && known.id == one.asker.id;
            let resumed =
                |known: &Known| one.asker.id.is_some() && known.resumed_from == one.asker.id;
            let to = open
                .iter()
                .find(|(_, known)| own(known))
                .or_else(|| open.iter().find(|(_, known)| resumed(known)));
            match to {
                Some((session, _)) => {
                    Self::hand_over(held, std::slice::from_ref(&one), *session);
                }
                None => not_open.push(one),
            }
        }
        dispatchrestart::give_back(held.root(), &not_open);
    }
}
