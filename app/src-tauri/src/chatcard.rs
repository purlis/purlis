// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat looked up by its number, and a closed one's card** (#6214, parent #5820): the
//! window's half of `purlis_core::chatlookup`. The palette's finished row and, later, a pane's
//! `chat 641` link (#6217) ask [`chat_by_number`]. It answers whether the chat is open, open
//! again under another number, or ended, and an ended one comes with what its card shows. The
//! card's *Read it* asks [`chat_screen`] for the task's kept last screen
//! (`purlis_core::chatscreens`), and its *Reopen* is the finished row's
//! (`reopen_finished_task`).
//!
//! Both commands are the window's alone (ADR 0052), and answer only what the app's own records
//! say: the dispatch records, the closed chats' records (#6304, `purlis_core::chatrecords`) and
//! the screens the app kept. Nothing a chat says reaches either.

use purlis_core::chatlookup::{self, Found};
use purlis_core::dispatchrecord;

use crate::finished::FinishedTask;
use crate::planes::{Held, PlaneId, Planes};

/// What a number names, as the window is sent it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "is", rename_all = "snake_case")]
pub(crate) enum ChatLookup {
    /// An open chat answers to it: the window shows that chat.
    Open { number: u32 },
    /// The chat it was is open now under `now`: started again, or reopened.
    Restarted { now: u32 },
    /// The chat has ended: its card, boxed as it is the one large answer.
    Ended { card: Box<ChatCard> },
    /// No chat had it, or none purlis kept a record of.
    NoChat,
}

/// **A closed or finished chat's card** (#6214, the prototype's S6): "#641 · <title>", how and
/// when it ended, who started it, where it ran, its report, and whether *Read it* and *Reopen*
/// can do anything.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct ChatCard {
    /// The number it was looked up by: the chat's when it worked.
    pub number: u32,
    /// Its ULID: what *Read it* asks for its screen by.
    pub chat: String,
    /// What it is called: its task's name, or an ordinary chat's title as its tab said it.
    pub title: String,
    /// When it ended (UTC, RFC 3339), where its record keeps an end.
    pub ended: Option<String>,
    /// Where it ran: its workspace's name, or `project root`.
    pub place: String,
    /// Its task as its finished row has it: how it ended, its report (masked) and whether it
    /// reopens. `id` is its dispatch record's, which *Reopen* names. **None for a chat no
    /// dispatch started** (#6304): it has no report and no Reopen, and the card says Closed.
    pub task: Option<FinishedTask>,
    /// Who started it: "you" where the person started or dispatched it, else the chat that
    /// asked or handed off, by its name as the person saw it then.
    pub started_by: String,
    /// Whether its last screen was kept: *Read it* is disabled where it was not.
    pub screen_kept: bool,
    /// **Whether *Reopen* starts a card drawn from its chat's record again** (#6485), and why
    /// not where it cannot. `None` for a card drawn from its task, whose Reopen is its finished
    /// row's (`task.reopens`).
    pub chat_reopen: Option<ChatReopen>,
    /// **The number it was found by, where that is one it had before a restart** (#6685): the
    /// card is titled by the number it closed under, and says this one too
    /// ([`purlis_core::chatrecords::ChatRecord::found_by`]). `None` where it was found by that
    /// number, by its ULID, and for a card drawn from its task.
    pub found_by: Option<u32>,
}

impl ChatCard {
    /// **What the card is called**: `#731 · Tidy the changelog`, with `(was #702)` after it
    /// where it was found by a number it had before a restart (#6685), as the window's
    /// `cardTitle` says it.
    pub(crate) fn shown(&self) -> String {
        let named = format!("#{} · {}", self.number, self.title);
        match self.found_by {
            Some(was) => format!("{named} (was #{was})"),
            None => named,
        }
    }
}

/// **What *Reopen* does on a card drawn from its chat's record** (#6485): a chat the person
/// started, a handoff, or a task that ended owing no report.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ChatReopen {
    /// It starts again on its conversation (`reopen_closed_chat`).
    Reopens,
    /// It closed before purlis kept what a reopen needs.
    NotKept,
    /// Its harness named no conversation to resume.
    NoConversation,
}

impl ChatReopen {
    fn of(chat: &purlis_core::chatrecords::ChatRecord) -> Self {
        use purlis_core::chatrecords::CannotReopen;
        match chat.cannot_reopen() {
            None => Self::Reopens,
            Some(CannotReopen::NotKept) => Self::NotKept,
            Some(CannotReopen::NoConversation) => Self::NoConversation,
        }
    }
}

/// What a card says of a task the person dispatched themselves.
const STARTED_BY_YOU: &str = "you";

/// **How the window asked for a chat** (#7125): what decides the number its card is titled by
/// and the one it says it was found by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Asked {
    /// By a number: the palette's query, or a pane's `chat 702` link.
    Number(u32),
    /// By its ULID: a closed chat's row in the Chats list's filter, with the number typed there
    /// where one was. The number only labels the card; the ULID finds it.
    Id { typed: Option<u32> },
}

impl Asked {
    /// The number a card was asked for by, where it was asked for by a number rather than its
    /// ULID.
    fn asked_by_number(self) -> Option<u32> {
        match self {
            Self::Number(number) => Some(number),
            Self::Id { .. } => None,
        }
    }

    /// The number the person gave, where they gave one.
    fn number(self) -> Option<u32> {
        match self {
            Self::Number(number) => Some(number),
            Self::Id { typed } => typed,
        }
    }

    /// **The number `chat`'s card says it was found by** (#6685), where it is one it had before
    /// a restart: [`purlis_core::chatrecords::ChatRecord::found_by`], the rule's one home.
    fn found_by(self, chat: &purlis_core::chatrecords::ChatRecord) -> Option<u32> {
        self.number().and_then(|number| chat.found_by(number))
    }
}

/// **What `number` names in `held`'s project**: the one entry point the palette and a pane's
/// links call.
pub(crate) fn lookup(held: &Held, number: u32) -> ChatLookup {
    let open = open_chats(held);
    let found = chatlookup::by_number_in(held.root(), number, &open);
    answer(held, found, Asked::Number(number), &open)
}

/// **What the chat whose ULID is `id` is now** (#6685's review): what a row of the Chats list's
/// filter opens, by the chat's own identity rather than a number more than one record may
/// answer to (#6740). `typed`, the number typed in the filter where one was, decides only what
/// its card says it was found by (#7125).
pub(crate) fn lookup_by_id(held: &Held, id: &str, typed: Option<u32>) -> ChatLookup {
    let open = open_chats(held);
    let found = chatlookup::by_id_in(held.root(), id, &open);
    answer(held, found, Asked::Id { typed }, &open)
}

/// `found` as the window is answered, asked for as `asked` says.
fn answer(held: &Held, found: Found, asked: Asked, open: &[chatlookup::OpenChat]) -> ChatLookup {
    match found {
        Found::Open { number } => ChatLookup::Open { number },
        Found::Restarted { now } => ChatLookup::Restarted { now },
        Found::NoChat => ChatLookup::NoChat,
        Found::Closed(chat) => ChatLookup::Ended {
            card: Box::new(card_of_chat(held.root(), asked, &chat)),
        },
        Found::Ended(ended) => {
            card_of_ended(held, asked, &ended, open).map_or(ChatLookup::NoChat, |card| {
                ChatLookup::Ended {
                    card: Box::new(card),
                }
            })
        }
    }
}

/// **The card of a task that ended, as `asked` found it** (#7145): what the palette's row, a
/// pane's `chat 702` link and a closed chat's row in the filter all show. Titled by the number
/// its chat closed under, from the record the lookup found with it (`chatlookup::Ended`, never
/// read again), saying the number asked where it is one it had before a restart. Where no close
/// was kept, or where it does not answer to the number asked, by the number asked, or by its
/// ULID the one it was dispatched under.
pub(crate) fn card_of_ended(
    held: &Held,
    asked: Asked,
    ended: &chatlookup::Ended,
    open: &[chatlookup::OpenChat],
) -> Option<ChatCard> {
    // A close that does not answer to the number asked would title the card by a number the
    // person never gave, with nothing saying why (its earlier numbers capped, say).
    let closed = ended.closed.as_ref().filter(|chat| {
        asked
            .asked_by_number()
            .is_none_or(|number| chat.answers_to(number))
    });
    let (number, found_by) = match closed {
        Some(chat) => (chat.number, asked.found_by(chat)),
        None => (
            asked
                .asked_by_number()
                .unwrap_or(ended.record.worker.chat.chat),
            None,
        ),
    };
    card_of(held, number, &ended.record, open).map(|card| ChatCard { found_by, ..card })
}

/// The open chats of `held`'s project, as the core's lookup is handed them.
pub(crate) fn open_chats(held: &Held) -> Vec<chatlookup::OpenChat> {
    crate::dispatches::open_chats(held)
        .into_iter()
        .map(|one| chatlookup::OpenChat {
            number: one.session,
            id: one.id,
            // The numbers it had before a restart answer to it too (#6486).
            earlier: held
                .chats()
                .recorded_chat(one.session)
                .map(|chat| chat.earlier)
                .unwrap_or_default(),
        })
        .collect()
}

/// **The card of chat `number`, ended with `record`**, given the chats open now
/// ([`card_of_ended`]). None where the record makes no card (`chatlookup::makes_a_card`): a
/// handoff's, or a task's chat with no id.
fn card_of(
    held: &Held,
    number: u32,
    record: &dispatchrecord::Record,
    open: &[chatlookup::OpenChat],
) -> Option<ChatCard> {
    let asker = open
        .iter()
        .find(|one| chatlookup::is(&record.asker.chat, one))
        .map_or(0, |one| one.number);
    if !chatlookup::makes_a_card(record) {
        return None;
    }
    let chat = record.worker.chat.id.clone()?;
    let task = crate::finished::card_row(held, record, asker)?;
    Some(ChatCard {
        number,
        screen_kept: purlis_core::chatscreens::is_kept(held.root(), &chat),
        chat,
        title: task.name.clone(),
        ended: task.ended.clone(),
        place: task.place.clone(),
        task: Some(task),
        started_by: if record.asker.by_person {
            STARTED_BY_YOU.to_owned()
        } else {
            record.asker.chat.name.clone()
        },
        chat_reopen: None,
        found_by: None,
    })
}

/// **The card of a chat no dispatch started** (#6304), from the record the app kept as it
/// closed: its title, when it closed, who started it and where it ran. No task, so no report;
/// *Reopen* starts it again on its conversation where one was kept (#6485); and its screen was
/// never kept (the person's ruling keeps a task's only), so *Read it* is disabled with "Its
/// screen was not kept." Asked for by a number it had before a restart, typed in the filter or
/// followed from a link, it says that one too (#6685, #7125).
pub(crate) fn card_of_chat(
    root: &std::path::Path,
    asked: Asked,
    chat: &purlis_core::chatrecords::ChatRecord,
) -> ChatCard {
    ChatCard {
        number: chat.number,
        found_by: asked.found_by(chat),
        // A task's screen is kept by its ULID; an ordinary chat's never is.
        screen_kept: purlis_core::chatscreens::is_kept(root, &chat.id),
        chat: chat.id.clone(),
        title: chat.title.clone(),
        ended: Some(chat.ended.clone()),
        place: chat.place.clone(),
        task: None,
        started_by: match &chat.started_by {
            purlis_core::chatrecords::StartedBy::Person => STARTED_BY_YOU.to_owned(),
            purlis_core::chatrecords::StartedBy::Chat { name } => name.clone(),
        },
        chat_reopen: Some(ChatReopen::of(chat)),
    }
}

/// **Keeps chat `session`'s last screen as it closes for good**, where it is a dispatched task
/// (a dispatch record names chat `id` as its worker) and this machine keeps task screens
/// (`purlis_core::chatscreens::keeps`). Read from the session host while the session is still
/// there, as a grade's chat is (`skillgrade::screen_of`). A screen that could not be read or
/// kept is said in the log, and the card's *Read it* says it was not kept.
pub(crate) fn keep_screen_on_close(
    root: &std::path::Path,
    host: &dyn crate::host::SessionHost,
    session: u32,
    id: &str,
) {
    let me = dispatchrecord::ChatRef {
        chat: session,
        id: Some(id.to_owned()),
        ..Default::default()
    };
    keep_screen(root, &me, || crate::skillgrade::screen_of(host, session));
}

/// [`keep_screen_on_close`], the screen read by `read`: of a session this window runs, or of
/// one left in the session host from before it (#6504).
fn keep_screen(
    root: &std::path::Path,
    me: &dispatchrecord::ChatRef,
    read: impl FnOnce() -> Option<String>,
) {
    let (session, Some(id)) = (me.chat, me.id.as_deref()) else {
        return;
    };
    // Where this machine keeps none, nothing is kept, and what was kept goes now.
    if !purlis_core::chatscreens::keeps(root) {
        if let Err(why) = purlis_core::chatscreens::forget_all(root) {
            tracing::info!("purlis: keeping task screens is off, and {why}");
        }
        return;
    }
    if dispatchrecord::ledger(root).latest_for(root, me).is_none() {
        return;
    }
    let Some(screen) = read() else {
        tracing::info!("purlis: task chat {session}'s screen could not be read as it closed");
        return;
    };
    // Never one of purlis's own secrets (#6309): what the chat was handed is masked first, and
    // a screen whose secrets could not be known is not kept.
    let Some(screen) = purlis_core::secrets::handedto::masked_for(root, session, id, &screen)
    else {
        tracing::info!(
            "purlis: task chat {session}'s screen was not kept: what it was handed could not be \
             known to mask"
        );
        return;
    };
    if let Err(why) = purlis_core::chatscreens::keep(root, id, &screen) {
        tracing::info!("purlis: task chat {session}'s screen was not kept ({why})");
    }
}

/// **The finished task chats among those the session host left, each proven by its run**
/// (#6737): what a launch whose record of what was open was refused keeps the screens of. The
/// host says only a number and a run for each chat it left; the run's own start in the event
/// log at `events` names the chat it is a run of, by its id, and that chat's dispatch record
/// says it was a task that had finished ([`crate::finished::is_finished`]), **by that id**: a
/// record that names its worker by number alone proves nothing, as a number alone may be a
/// person's own chat's, and a kept screen is never one of those.
/// None where this machine keeps no event log, or it cannot be read.
pub(crate) fn finished_tasks_left_by_run(
    root: &std::path::Path,
    host: &dyn crate::host::SessionHost,
    events: Option<&std::path::Path>,
) -> Vec<dispatchrecord::ChatRef> {
    let left = host.runs_left();
    let Some(events) = events.filter(|_| !left.is_empty()) else {
        return Vec::new();
    };
    let runs: Vec<&str> = left.iter().map(|(_, run)| run.as_str()).collect();
    let chats = match purlis_core::eventlog::chats_of_runs(events, &runs) {
        Ok(chats) => chats,
        Err(why) => {
            tracing::info!(
                "purlis: the event log could not be read, so no finished task's screen the \
                 session host left is kept ({why})"
            );
            return Vec::new();
        }
    };
    left.iter()
        .filter_map(|(number, run)| {
            let id = chats.get(run)?;
            let me = dispatchrecord::ChatRef {
                chat: *number,
                id: Some(id.clone()),
                ..Default::default()
            };
            dispatchrecord::latest_for(root, &me)
                .filter(|record| record.worker.chat.id.as_deref() == Some(id.as_str()))
                .is_some_and(|record| crate::finished::is_finished(&record))
                .then_some(me)
        })
        .collect()
}

/// How long a quit waits, over every project together, for the screens of the tasks that had
/// finished (#6305): as long as it gives every plane's saving to stop. A launch after a crash
/// gives a project's the same (#6504).
pub(crate) const SCREENS_KEPT_WITHIN: std::time::Duration = crate::autosave::QUIT_STOPS_WITHIN;

/// [`SCREENS_KEPT_WITHIN`] from now: the deadline a quit's or a launch's task screens are given.
pub(crate) fn screens_by_from_now() -> std::time::Instant {
    std::time::Instant::now() + SCREENS_KEPT_WITHIN
}

/// **Starts keeping the last screens of the task chats `chats` as the app quits** (#6305), by
/// number and id: the ones the next launch leaves out of its put back, having finished
/// (`finished::left_out`), which never close through `Chats::close_as`. Read while their
/// sessions are still there, before every program is ended, each on a thread of its own.
///
/// **It returns at once**, and [`ScreensComing::wait_until`] waits for them: a quit starts every
/// project's reads before it waits for any (#6508's review), so one project's ending never eats
/// another's time. Nothing joins the threads: one still reading when the wait gives up is left
/// to finish or to end with the app, and the screen it would have kept is not kept (a write cut
/// off leaves only a temporary file, which the store sweeps).
pub(crate) fn start_keeping_screens_at_quit(
    root: &std::path::Path,
    host: &std::sync::Arc<dyn crate::host::SessionHost>,
    chats: &[dispatchrecord::ChatRef],
) -> ScreensComing {
    start_keeping_screens(
        root,
        host,
        chats,
        crate::skillgrade::screen_of,
        "as purlis quit",
    )
}

/// **Starts keeping the last screens of the task chats `chats` as a launch puts its record
/// back** (#6504), by number and id: the ones that had finished when the window went without
/// quitting, so nothing kept their screens then, and the session host still runs them. The
/// launch leaves each out of its put back, and its sweep
/// (`Chats::close_what_was_not_reattached`) would close each unread: it waits for these first,
/// as a quit does ([`ScreensComing::wait_until`]).
pub(crate) fn start_keeping_screens_left(
    root: &std::path::Path,
    host: &std::sync::Arc<dyn crate::host::SessionHost>,
    chats: &[dispatchrecord::ChatRef],
) -> ScreensComing {
    start_keeping_screens(
        root,
        host,
        chats,
        crate::skillgrade::screen_left_of,
        "as purlis opened the project after a crash",
    )
}

/// Each of `chats` kept on a thread of its own, its screen read by `read`; `when` says in the log
/// when that was, if the wait gives up.
fn start_keeping_screens(
    root: &std::path::Path,
    host: &std::sync::Arc<dyn crate::host::SessionHost>,
    chats: &[dispatchrecord::ChatRef],
    read: fn(&dyn crate::host::SessionHost, u32) -> Option<String>,
    when: &'static str,
) -> ScreensComing {
    let (done, finished) = std::sync::mpsc::channel();
    let mut left = 0;
    for chat in chats {
        let (root, host, chat, done) = (
            root.to_path_buf(),
            std::sync::Arc::clone(host),
            chat.clone(),
            done.clone(),
        );
        let session = chat.chat;
        let spawned = std::thread::Builder::new()
            .name("keeping a task's screen".to_owned())
            .spawn(move || {
                keep_screen(&root, &chat, || read(&*host, session));
                let _ = done.send(());
            });
        match spawned {
            Ok(_) => left += 1,
            Err(why) => tracing::info!("purlis: task chat {session}'s screen was not kept ({why})"),
        }
    }
    ScreensComing {
        finished,
        left,
        when,
    }
}

/// The task screens a quit or a launch is keeping, until [`Self::wait_until`] has waited for them.
#[must_use = "the screens being kept are waited for before their sessions end"]
pub(crate) struct ScreensComing {
    finished: std::sync::mpsc::Receiver<()>,
    left: usize,
    /// When they were being kept, as the log says it: as purlis quit, or opened a project.
    when: &'static str,
}

impl ScreensComing {
    /// **Waits for every screen to be kept, and no later than `by`** (#6451's review): a view
    /// can wait out a link's and an answer's wait, or a pool's answer wait of minutes, and a
    /// quit is not held for one.
    pub(crate) fn wait_until(mut self, by: std::time::Instant) {
        while self.left > 0 {
            let wait = by.saturating_duration_since(std::time::Instant::now());
            match self.finished.recv_timeout(wait) {
                Ok(()) => self.left -= 1,
                Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => break,
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => {
                    tracing::info!(
                        "purlis: {} did not come in time {}, and {} not kept",
                        purlis_core::counts::counted(self.left, "task screen", "task screens"),
                        self.when,
                        purlis_core::counts::plural(self.left, "was", "were")
                    );
                    break;
                }
            }
        }
    }
}

/// **A closed chat as the Chats list's filter finds it** (#6484): its number and the ones it had
/// before a restart, what its tab said, where it ran and when it closed, and the number it was
/// found by where that is one it had before a restart (#7125). Choosing it opens its card
/// (`chat_by_id`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct ClosedChat {
    pub number: u32,
    /// Its ULID: what choosing its row opens it by (`chat_by_id`), as more than one record may
    /// answer to a number (#6740).
    pub id: String,
    pub earlier: Vec<u32>,
    /// **The number typed that found it, where it is one it had before a restart** (#6685): its
    /// row says `(was #702)` beside `#731`, by
    /// [`purlis_core::chatrecords::ChatRecord::found_by`], the rule's one home (#7125).
    pub found_by: Option<u32>,
    pub title: String,
    pub place: String,
    /// When it closed, UTC, RFC 3339.
    pub ended: String,
}

/// The chats of `held`'s project that closed and are not open again, newest close first
/// (`chatlookup::closed_now`).
pub(crate) fn closed_chats_of(held: &Held, typed: Option<u32>) -> Vec<ClosedChat> {
    // Asked as a row then opens its card: by the number typed, which only labels it (#7125).
    let asked = Asked::Id { typed };
    let chats = purlis_core::chatrecords::every(held.root());
    chatlookup::closed_now(&chats, &open_chats(held))
        .into_iter()
        .filter(|chat| asked.number().is_none_or(|number| chat.answers_to(number)))
        .map(|chat| ClosedChat {
            number: chat.number,
            id: chat.id.clone(),
            earlier: chat.earlier.clone(),
            found_by: asked.found_by(chat),
            title: chat.title.clone(),
            place: chat.place.clone(),
            ended: chat.ended.clone(),
        })
        .collect()
}

/// **The closed chats the Chats list's filter looks among** (#6484): read as the filter asks,
/// on a blocking thread. With `typed`, the number typed in the filter, only those that answer to
/// it, each saying whether it was found by a number it had before a restart (#7125); without,
/// every one, for the filter to look among by its words. The window's alone, as the card's
/// lookup is (ADR 0052).
#[tauri::command]
#[specta::specta]
pub(crate) async fn closed_chats(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    typed: Option<u32>,
) -> Result<Vec<ClosedChat>, String> {
    let held = planes.held(&plane)?;
    tauri::async_runtime::spawn_blocking(move || closed_chats_of(&held, typed))
        .await
        .map_err(|err| format!("reading the closed chats did not finish: {err}"))
}

/// **A closed chat reopened** (#6485): the number it closed under and the chat it runs as now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Reopened {
    pub closed_as: u32,
    pub now: u32,
}

/// What the window is told where the chat `reopened` started ended before it could be drawn:
/// the chat by the number its card has, and the one it started as (#7145). A function of the
/// module, not a method, so the copy check follows `reopen_closed_chat`'s call to it.
pub(crate) fn ended_as_it_started(reopened: Reopened) -> String {
    format!(
        "chat {} was reopened as chat {}, which ended as it started. Reopen it again from its \
         card, or start a new chat in its place.",
        reopened.closed_as, reopened.now
    )
}

/// **Reopens the closed chat whose ULID is `id`, from the record the app kept of it** (#6485):
/// *Reopen* on a card drawn from its chat's record. By its ULID, never its number, as more
/// than one record may answer to a number (#6740, #7123). It starts again on its conversation
/// as the same chat (`Chats::reopen_closed`); a card drawn from a task reopens through its
/// finished row (`reopen_finished_task`) instead.
///
/// A record swept since the card was drawn is refused as "this chat": nothing the app keeps
/// names it any more, and the refusal is said on the card that does (#7145).
pub(crate) fn reopen_closed(
    held: &Held,
    id: &str,
    size: purlis_core::engine::Size,
) -> Result<Reopened, String> {
    let chats = purlis_core::chatrecords::every(held.root());
    let record = purlis_core::chatrecords::of_id(&chats, id).ok_or_else(|| {
        "purlis did not reopen this chat: it keeps no record of it as it closed, as it closed \
         more than 30 days ago or before purlis kept one. Start a new chat in its place."
            .to_owned()
    })?;
    Ok(Reopened {
        closed_as: record.number,
        now: held.chats().reopen_closed(record, size)?,
    })
}

/// **What `number` names** (#6214): an open chat, one open again under another number, a
/// closed one's card, or no chat. On a blocking thread, as it reads the dispatch records.
#[tauri::command]
#[specta::specta]
pub(crate) async fn chat_by_number(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    number: u32,
) -> Result<ChatLookup, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "chat_by_number",
        "looking a chat up by its number",
        move || Ok(lookup(&held, number)),
    )
    .await
}

/// **What the chat whose ULID is `id` is now** (#6685's review): what a closed chat's row in the
/// Chats list's filter opens, `typed` the number typed there, where one was, which its card says
/// it was found by where it is one it had before a restart (#7125). On a blocking thread, as it
/// reads the dispatch records.
#[tauri::command]
#[specta::specta]
pub(crate) async fn chat_by_id(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    id: String,
    typed: Option<u32>,
) -> Result<ChatLookup, String> {
    let held = planes.held(&plane)?;
    crate::answer("chat_by_id", "looking a chat up by its ULID", move || {
        Ok(lookup_by_id(&held, &id, typed))
    })
    .await
}

/// **What chat `chat` showed as it closed** (#6214), where this machine kept it: what *Read it*
/// draws read-only. Null where nothing was kept.
#[tauri::command]
#[specta::specta]
pub(crate) async fn chat_screen(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    chat: String,
) -> Result<Option<String>, String> {
    let held = planes.held(&plane)?;
    crate::answer("chat_screen", "reading a chat's kept screen", move || {
        Ok(purlis_core::chatscreens::kept(held.root(), &chat))
    })
    .await
}

/// **Whether this machine keeps a task's last screen in a project, and how many it holds**
/// (#6306): what the row Settings › Project › Dispatch › Keep task screens draws.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
pub(crate) struct TaskScreens {
    /// `[task_screens] keep` in the project's local file, `true` where it is not set.
    pub keep: bool,
    /// How many screens are kept now. Where `keep` is off, the ones a delete left (#6451's
    /// review): a screen that could not be deleted is still counted.
    pub kept: u32,
}

/// The project at `root`'s [`TaskScreens`], deleting every kept screen where keeping is off and
/// counting the ones that stayed.
pub(crate) fn task_screens_at(root: &std::path::Path) -> TaskScreens {
    let (kept, _) = purlis_core::chatscreens::held(root);
    TaskScreens {
        keep: purlis_core::chatscreens::keeps(root),
        kept: u32::try_from(kept).unwrap_or(u32::MAX),
    }
}

/// Sets keeping in the project at `root`, which off deletes every kept screen at once
/// (`purlis_core::chatscreens::set_keep`), and answers what is in force then.
pub(crate) fn set_task_screens_at(
    root: &std::path::Path,
    keep: bool,
) -> Result<TaskScreens, String> {
    purlis_core::chatscreens::set_keep(root, keep)?;
    Ok(task_screens_at(root))
}

/// **Whether tasks' screens are kept in project `plane`, and how many are** (#6306).
#[tauri::command]
#[specta::specta]
pub(crate) async fn task_screens(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<TaskScreens, String> {
    let held = planes.held(&plane)?;
    crate::answer(
        "task_screens",
        "reading whether task screens are kept",
        move || Ok(task_screens_at(held.root())),
    )
    .await
}

/// **Turns keeping tasks' screens on or off in project `plane`** (#6306), in its local file
/// alone; off deletes every kept screen. The window asks the person before it turns it off.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub(crate) async fn set_task_screens(
    window: tauri::Window,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    keep: bool,
) -> Result<TaskScreens, String> {
    crate::settings::written_from(&window, &plane)?;
    let held = planes.held(&plane)?;
    crate::answer(
        "set_task_screens",
        "setting whether task screens are kept",
        move || set_task_screens_at(held.root(), keep),
    )
    .await
}

/// **The record chat `session` (ULID `id`) leaves as it closes for good** (#6304): what its card
/// shows once its number is looked up, dispatched or not. Its title as its tab said it, when it
/// started (its ULID's time: when it was first minted), `now` as its end, who started it (the
/// person, or the chat that handed off to it) and the workspace it ran in. None for an id that
/// is not a ULID.
pub(crate) fn closed_record(
    session: u32,
    id: &str,
    chat: &purlis_core::reopen::Chat,
    harness: Option<purlis_core::harness::Harness>,
    workspace: Option<&str>,
    now: jiff::Timestamp,
) -> Option<purlis_core::chatrecords::ChatRecord> {
    use purlis_core::chatrecords::{ChatRecord, StartedBy};
    let minted = purlis_core::eventlog::written_at_ms(id)?;
    let started = jiff::Timestamp::from_millisecond(i64::try_from(minted).ok()?).ok()?;
    let stamp = |at: jiff::Timestamp| at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string();
    Some(ChatRecord {
        number: session,
        id: id.to_owned(),
        title: purlis_core::reopen::shown_name(
            chat,
            harness.map(purlis_core::harness::Harness::name),
        ),
        started: stamp(started),
        ended: stamp(now),
        // A chat the person started from another chat's tab is theirs, as its report says.
        started_by: match chat.from.as_ref() {
            Some(from) if !from.by_person => StartedBy::Chat {
                name: from.name.clone(),
            },
            _ => StartedBy::Person,
        },
        place: workspace.map_or_else(|| PROJECT_ROOT.to_owned(), str::to_owned),
        earlier: chat.earlier.clone(),
        // What its Reopen starts again (#6485).
        chat: Some(chat.clone()),
    })
}

/// **Keeps the closed records of `chats`, recorded chats that end for good at once** (#6487):
/// the ones a fresh start drops, the ones a launch leaves out of its put back, and one let go
/// with Forget this chat after a launch could not start it, which never close through
/// `Chats::close_as`. Each by its number and ULID as its record has them, its
/// workspace by where it ran; a chat its record names no number or ULID for has none, as a
/// close keeps none for it. `why` says which path in the log where the write fails.
pub(crate) fn keep_closed_records<'c>(
    root: &std::path::Path,
    chats: impl IntoIterator<Item = &'c purlis_core::reopen::Chat>,
    why: &str,
) {
    let now = jiff::Timestamp::now();
    let records: Vec<_> = chats
        .into_iter()
        .filter_map(|chat| {
            closed_record(
                chat.number?,
                chat.identity.id.as_deref()?,
                chat,
                chat.harness(),
                crate::chats::workspace_at_start(Some(root), chat.cwd.as_deref()).as_deref(),
                now,
            )
        })
        .collect();
    if let Err(error) = purlis_core::chatrecords::keep_all(root, &records) {
        tracing::info!("purlis: the records of the chats {why} were not kept ({error})");
    }
}

/// Where a chat ran that ran in no workspace, as a finished task's row says it.
const PROJECT_ROOT: &str = "project root";

/// **What the app's tests share of a closed chat** (#7125).
#[cfg(test)]
pub(crate) mod fixtures {
    use purlis_core::chatrecords::{ChatRecord, StartedBy};

    /// The ULID of [`tidy_the_changelog`]'s chat.
    pub(crate) const TIDY_THE_CHANGELOG: &str = "01K6CHATS0000000000000000C";

    /// **`minutes` before the wall clock's now**, in RFC 3339 (UTC, whole seconds). A closed
    /// chat's times are read against the real clock: the sweep at launch takes away a record
    /// that ended `retention::KEEP_FOR` or more ago, so a fixed date ages out.
    pub(crate) fn minutes_ago(minutes: i64) -> String {
        let at = jiff::Timestamp::now()
            .checked_sub(jiff::SignedDuration::from_mins(minutes))
            .expect("a time in range");
        at.strftime("%Y-%m-%dT%H:%M:%SZ").to_string()
    }

    /// **Closed chat 731, `Tidy the changelog`**, which the person started and which ran in the
    /// project root, with `earlier` the numbers it had before a restart. It ended two hours
    /// ago, an hour after it started, so no sweep ever takes it away.
    pub(crate) fn tidy_the_changelog(earlier: Vec<u32>) -> ChatRecord {
        ChatRecord {
            number: 731,
            id: TIDY_THE_CHANGELOG.to_owned(),
            title: "Tidy the changelog".to_owned(),
            started: minutes_ago(180),
            ended: minutes_ago(120),
            started_by: StartedBy::Person,
            place: "project root".to_owned(),
            earlier,
            chat: None,
        }
    }

    /// Task chat `number` (ULID `id`), dispatched by the person, done and reported.
    pub(crate) fn a_finished_task(root: &std::path::Path, number: u32, id: &str) {
        use purlis_core::dispatchrecord::{
            self, Asker, Changed, ChatRef, Ending, Mode, Opening, Outcome, Place, Report, Worker,
        };
        let opening = Opening {
            mode: Mode::Task,
            asker: Asker {
                chat: ChatRef {
                    chat: 4,
                    id: Some("01K6ASKER0000000000000000A".to_owned()),
                    name: "steward 4".to_owned(),
                    persona: Some("steward".to_owned()),
                },
                workspace: None,
                by_person: true,
                session_record: None,
                rest: Default::default(),
            },
            persona: Some("steward".to_owned()),
            worker: Worker {
                chat: ChatRef {
                    chat: number,
                    id: Some(id.to_owned()),
                    name: "Tidy the changelog".to_owned(),
                    persona: Some("steward".to_owned()),
                },
                harness: Some("claude".to_owned()),
                profile: None,
                session_record: None,
                rest: Default::default(),
            },
            task: Some("Tidy the changelog".to_owned()),
            place: Place::default(),
            brief: "Tidy the changelog.".to_owned(),
            report_owed: true,
        };
        let now = jiff::Timestamp::now();
        let opened = dispatchrecord::open(root, opening, now).expect("opened");
        let report = Ending {
            report: Some(Report {
                outcome: Outcome::Done,
                text: "Tidied.".to_owned(),
                changed: Changed::default(),
                rest: Default::default(),
            }),
            usage: None,
        };
        dispatchrecord::close(root, &opened.id, report, now).expect("closed");
    }
}

/// A chat found by its ULID, from the Chats list's filter (#7125).
#[cfg(test)]
mod found_by_id_tests {
    use purlis_core::chatrecords::ChatRecord;

    use super::fixtures::{TIDY_THE_CHANGELOG, a_finished_task, minutes_ago, tidy_the_changelog};
    use super::*;
    use crate::planes::fixtures::a_project;

    fn card(lookup: ChatLookup) -> ChatCard {
        match lookup {
            ChatLookup::Ended { card } => *card,
            other => panic!("no card: {other:?}"),
        }
    }

    #[test]
    fn a_task_s_card_found_by_its_ulid_is_numbered_as_its_chat_closed_not_as_it_was_dispatched() {
        // #7125: dispatched as 702, renumbered 731 by a restart, and then it finished. Its row
        // in the filter says #731, and so does the card it opens.
        let (_dir, _planes, held) = a_project();
        a_finished_task(held.root(), 702, TIDY_THE_CHANGELOG);
        purlis_core::chatrecords::keep(held.root(), &tidy_the_changelog(vec![702]))
            .expect("its close is kept");

        let by_earlier = card(lookup_by_id(&held, TIDY_THE_CHANGELOG, Some(702)));
        let by_last = card(lookup_by_id(&held, TIDY_THE_CHANGELOG, Some(731)));
        let by_words = card(lookup_by_id(&held, TIDY_THE_CHANGELOG, None));

        assert_eq!((by_earlier.number, by_earlier.found_by), (731, Some(702)));
        assert_eq!((by_last.number, by_last.found_by), (731, None));
        assert_eq!((by_words.number, by_words.found_by), (731, None));
        assert!(
            by_earlier.task.is_some(),
            "drawn from its task, report and all"
        );
    }

    #[test]
    fn a_renumbered_task_s_card_asked_by_a_number_is_numbered_as_its_chat_closed_and_says_which() {
        // #7145: the palette's row and a pane's `chat 702` link ask by a number. Dispatched as
        // 702, renumbered 731 by a restart, and then it finished: asked by either, its card is
        // the task's, titled #731, and says (was #702) where 702 was asked.
        let (_dir, _planes, held) = a_project();
        a_finished_task(held.root(), 702, TIDY_THE_CHANGELOG);
        purlis_core::chatrecords::keep(held.root(), &tidy_the_changelog(vec![702]))
            .expect("its close is kept");

        let by_earlier = card(lookup(&held, 702));
        let by_last = card(lookup(&held, 731));

        assert_eq!((by_earlier.number, by_earlier.found_by), (731, Some(702)));
        assert_eq!((by_last.number, by_last.found_by), (731, None));
        assert!(by_earlier.task.is_some(), "drawn from its task");
        assert!(by_last.task.is_some(), "drawn from its task, not bare");
    }

    #[test]
    fn a_task_s_card_asked_by_a_number_its_close_does_not_answer_to_is_numbered_as_asked() {
        // #7145's review: its close kept no word of 702 (its earlier numbers capped, say), so a
        // card titled #812 would not say why it answers 702.
        let (_dir, _planes, held) = a_project();
        a_finished_task(held.root(), 702, TIDY_THE_CHANGELOG);
        let closed = ChatRecord {
            number: 812,
            ..tidy_the_changelog(Vec::new())
        };
        purlis_core::chatrecords::keep(held.root(), &closed).expect("its close is kept");

        let found = card(lookup(&held, 702));

        assert_eq!((found.number, found.found_by), (702, None));
    }

    #[test]
    fn a_task_s_card_found_by_its_ulid_with_no_closed_record_is_numbered_as_it_was_dispatched() {
        let (_dir, _planes, held) = a_project();
        a_finished_task(held.root(), 702, TIDY_THE_CHANGELOG);

        let found = card(lookup_by_id(&held, TIDY_THE_CHANGELOG, Some(702)));

        assert_eq!((found.number, found.found_by), (702, None));
    }

    #[test]
    fn a_task_s_card_is_numbered_by_the_close_its_lookup_found_never_by_a_second_read() {
        // #7145: a sweep between two reads of the closed chats gave row #731 and card #702. The
        // card is drawn from what the lookup found, whatever the records say by then.
        let (_dir, _planes, held) = a_project();
        a_finished_task(held.root(), 702, TIDY_THE_CHANGELOG);
        let record = purlis_core::dispatchrecord::list(held.root()).remove(0);
        let found = Found::Ended(Box::new(chatlookup::Ended {
            record,
            closed: Some(tidy_the_changelog(vec![702])),
        }));

        let shown = card(answer(&held, found, Asked::Id { typed: Some(702) }, &[]));

        assert_eq!((shown.number, shown.found_by), (731, Some(702)));
    }

    #[test]
    fn the_closed_chats_a_number_finds_are_those_that_answer_to_it_each_saying_how() {
        // #7125: the app (`closed_chats_of`, by `ChatRecord::found_by`) decides what was found and
        // by which number, not the window.
        let (_dir, _planes, held) = a_project();
        let dealt_again = ChatRecord {
            number: 702,
            id: "01K6CHATS0000000000000000D".to_owned(),
            // After the fixture's own end.
            ended: minutes_ago(60),
            ..tidy_the_changelog(Vec::new())
        };
        purlis_core::chatrecords::keep_all(
            held.root(),
            &[dealt_again, tidy_the_changelog(vec![702])],
        )
        .expect("kept");
        let found = |typed| {
            closed_chats_of(&held, typed)
                .into_iter()
                .map(|chat| (chat.number, chat.found_by))
                .collect::<Vec<_>>()
        };

        assert_eq!(found(Some(702)), [(702, None), (731, Some(702))]);
        assert_eq!(found(Some(731)), [(731, None)]);
        assert_eq!(found(Some(5)), []);
        assert_eq!(found(None), [(702, None), (731, None)]);
    }
}

/// *Reopen* on a closed chat's card (#7123).
#[cfg(test)]
mod reopen_tests {
    use purlis_core::chatrecords::ChatRecord;

    use super::fixtures::{minutes_ago, tidy_the_changelog};
    use super::*;
    use crate::planes::fixtures::a_project;

    const SIZE: purlis_core::engine::Size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };

    #[test]
    fn reopen_on_a_card_starts_the_chat_clicked_where_a_newer_record_answers_to_its_number() {
        // #7123: 702 was dealt twice (#6740). Each record's Reopen is refused for a reason of its
        // own, so which record a press reaches is what it says.
        let (_dir, _planes, held) = a_project();
        // Closed before purlis kept what a reopen needs.
        let older = ChatRecord {
            number: 702,
            id: "01K6CHATS0000000000000000D".to_owned(),
            // Between the fixture's start and its end.
            ended: minutes_ago(150),
            ..tidy_the_changelog(Vec::new())
        };
        // Kept, but its harness named no conversation.
        let newer = ChatRecord {
            number: 702,
            id: "01K6CHATS0000000000000000E".to_owned(),
            chat: Some(purlis_core::reopen::Chat {
                program: "claude".to_owned(),
                ..Default::default()
            }),
            ..tidy_the_changelog(Vec::new())
        };
        purlis_core::chatrecords::keep_all(held.root(), &[newer.clone(), older.clone()])
            .expect("kept");

        let pressed_older = reopen_closed(&held, &older.id, SIZE).unwrap_err();
        let pressed_newer = reopen_closed(&held, &newer.id, SIZE).unwrap_err();

        assert!(
            pressed_older.contains("before purlis kept what a reopen needs"),
            "{pressed_older}"
        );
        assert!(
            pressed_newer.contains("no conversation to resume"),
            "{pressed_newer}"
        );
    }

    #[test]
    fn a_reopened_chat_that_ended_as_it_started_is_named_by_its_card_s_number_and_its_new_one() {
        // #7145: by its ULID, the window sends no number, so the app names it.
        let said = ended_as_it_started(Reopened {
            closed_as: 731,
            now: 812,
        });

        assert!(
            said.starts_with("chat 731 was reopened as chat 812,"),
            "{said}"
        );
    }

    #[test]
    fn reopen_on_a_card_whose_record_was_swept_says_so() {
        let (_dir, _planes, held) = a_project();

        let refused = reopen_closed(&held, "01K6CHATS0000000000000000D", SIZE).unwrap_err();

        assert!(refused.contains("keeps no record of it"), "{refused}");
    }
}

#[cfg(test)]
mod closed_record_tests {
    use super::*;

    const ID: &str = "01K6CHATS0000000000000000C";

    fn now() -> jiff::Timestamp {
        str::parse::<jiff::Timestamp>("2026-11-12T09:40:00Z").unwrap()
    }

    fn chat() -> purlis_core::reopen::Chat {
        purlis_core::reopen::Chat {
            program: "claude".to_owned(),
            name: "steward 702".to_owned(),
            label: Some("Tidy the changelog".to_owned()),
            ..Default::default()
        }
    }

    #[test]
    fn a_chat_the_person_started_is_recorded_with_its_title_times_and_place() {
        let record = closed_record(702, ID, &chat(), None, Some("smart-ide"), now()).unwrap();
        assert_eq!(record.number, 702);
        assert_eq!(record.id, ID);
        assert_eq!(record.title, "Tidy the changelog");
        assert_eq!(record.ended, "2026-11-12T09:40:00Z");
        assert_eq!(
            record.started,
            jiff::Timestamp::from_millisecond(
                ulid::Ulid::from_string(ID).unwrap().timestamp_ms() as i64
            )
            .unwrap()
            .strftime("%Y-%m-%dT%H:%M:%SZ")
            .to_string()
        );
        assert_eq!(
            record.started_by,
            purlis_core::chatrecords::StartedBy::Person
        );
        assert_eq!(record.place, "smart-ide");
    }

    #[test]
    fn a_chat_with_no_workspace_ran_in_the_project_root() {
        let record = closed_record(702, ID, &chat(), None, None, now()).unwrap();
        assert_eq!(record.place, "project root");
    }

    #[test]
    fn an_id_that_is_no_ulid_leaves_no_record() {
        assert!(closed_record(702, "702", &chat(), None, None, now()).is_none());
    }

    #[test]
    fn a_closed_chat_s_card_found_by_a_number_it_had_before_a_restart_says_that_number() {
        // #6685: titled by the number it closed under, the card also says the one it was
        // found by, so a person following an old link knows it for the chat they asked for.
        let dir = tempfile::tempdir().expect("a folder");
        let record = purlis_core::chatrecords::ChatRecord {
            earlier: vec![702],
            ..closed_record(731, ID, &chat(), None, None, now()).unwrap()
        };

        let by_earlier = card_of_chat(dir.path(), Asked::Number(702), &record);
        let by_last = card_of_chat(dir.path(), Asked::Number(731), &record);
        let by_id = card_of_chat(dir.path(), Asked::Id { typed: None }, &record);
        let by_id_typed = card_of_chat(dir.path(), Asked::Id { typed: Some(702) }, &record);

        assert_eq!((by_earlier.number, by_earlier.found_by), (731, Some(702)));
        assert_eq!((by_last.number, by_last.found_by), (731, None));
        assert_eq!((by_id.number, by_id.found_by), (731, None));
        assert_eq!((by_id_typed.number, by_id_typed.found_by), (731, Some(702)));
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::{Duration, Instant};

    use purlis_core::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker};

    use super::*;
    use crate::host::SessionHost;
    use crate::host::pretend::Pretend;

    const TASK: &str = "01K6W0RKER000000000000000B";

    /// A project whose task chat 7 (`TASK`) has a dispatch record, running on `host` and
    /// showing a screen of its own.
    fn a_task_on(host: &Pretend) -> (tempfile::TempDir, std::path::PathBuf) {
        let task = a_task();
        host.open(Some(7), &crate::host::Opening::default(), &|_| {})
            .expect("running");
        host.shows(7, "check prod: all green\r\n");
        task
    }

    /// [`a_task_on`], left running in `host` from before this window and not reattached
    /// (#6504): a window that crashed after the task reported.
    fn a_task_left_on(host: &Pretend) -> (tempfile::TempDir, std::path::PathBuf) {
        let task = a_task();
        host.leaves_running(7, None);
        host.shows(7, "check prod: all green\r\n");
        task
    }

    /// Task chat 7, `TASK`, as a dispatch record names it.
    fn a_task_s_ref() -> ChatRef {
        ChatRef {
            chat: 7,
            id: Some(TASK.to_owned()),
            ..Default::default()
        }
    }

    /// A project whose task chat 7 (`TASK`) has a dispatch record.
    fn a_task() -> (tempfile::TempDir, std::path::PathBuf) {
        let dir = tempfile::tempdir().expect("a folder");
        let root = std::fs::canonicalize(dir.path()).expect("canonical");
        let worker = ChatRef {
            chat: 7,
            id: Some(TASK.to_owned()),
            name: "devops 7".to_owned(),
            persona: Some("devops".to_owned()),
        };
        dispatchrecord::open(
            &root,
            Opening {
                mode: Mode::Task,
                asker: Asker {
                    chat: ChatRef {
                        chat: 4,
                        id: Some("01K6ASKER0000000000000000A".to_owned()),
                        name: "steward 4".to_owned(),
                        persona: Some("steward".to_owned()),
                    },
                    workspace: None,
                    by_person: false,
                    session_record: None,
                    rest: Default::default(),
                },
                persona: Some("devops".to_owned()),
                worker: Worker {
                    chat: worker,
                    harness: Some("claude".to_owned()),
                    profile: None,
                    session_record: None,
                    rest: Default::default(),
                },
                task: Some("check prod".to_owned()),
                place: Place::default(),
                brief: "check prod".to_owned(),
                report_owed: true,
            },
            jiff::Timestamp::now(),
        )
        .expect("recorded");
        (dir, root)
    }

    #[test]
    fn a_task_screen_is_kept_at_a_quit_that_has_time_for_it() {
        let host = Pretend::default();
        let (_dir, root) = a_task_on(&host);
        let shared: Arc<dyn SessionHost> = Arc::new(host);

        start_keeping_screens_at_quit(&root, &shared, &[a_task_s_ref()])
            .wait_until(Instant::now() + SCREENS_KEPT_WITHIN);

        assert_eq!(
            purlis_core::chatscreens::kept(&root, TASK).as_deref(),
            Some("check prod: all green\r\n")
        );
    }

    #[test]
    fn a_vault_value_a_task_was_handed_and_printed_is_masked_in_its_kept_screen() {
        // An obvious fake: no credential is or was this.
        let host = Pretend::default();
        let (_dir, root) = a_task();
        host.open(Some(7), &crate::host::Opening::default(), &|_| {})
            .expect("running");
        host.shows(7, "token: FAKE-VAULT-VALUE-6309\r\n");
        purlis_core::secrets::handedto::remember(
            &root,
            7,
            Some(TASK),
            &purlis_core::secrets::handedto::Entry::new("team", "github-token"),
            "FAKE-VAULT-VALUE-6309",
        )
        .expect("named");

        keep_screen_on_close(&root, &host, 7, TASK);

        assert_eq!(
            purlis_core::chatscreens::kept(&root, TASK).as_deref(),
            Some("token: ‹secret: github-token›\r\n")
        );
    }

    #[test]
    fn a_task_left_in_the_host_by_a_window_that_crashed_has_its_screen_kept() {
        let host = Pretend::default();
        let (_dir, root) = a_task_left_on(&host);
        let shared: Arc<dyn SessionHost> = Arc::new(host.clone());

        start_keeping_screens_left(&root, &shared, &[a_task_s_ref()])
            .wait_until(Instant::now() + SCREENS_KEPT_WITHIN);

        assert_eq!(
            purlis_core::chatscreens::kept(&root, TASK).as_deref(),
            Some("check prod: all green\r\n")
        );
        assert_eq!(
            host.terminal(),
            ["watched left 7", "unwatched left 7 1"],
            "read through a view of what the host left, and the view closed"
        );
    }

    /// What the window that crashed named on disk for task chat 7: one entry of vault `team`,
    /// handed as `value` (an obvious fake), with `provider` the vault's: a launch reads none of
    /// it again (#6907).
    fn handed_before_the_crash(root: &std::path::Path, value: &str, provider: &str) {
        use purlis_core::secrets::handedto::{Entry, Named};
        let named = purlis_core::secrets::handedto::dir(root);
        std::fs::create_dir_all(&named).expect("made");
        let line =
            Named::of(root, TASK, Entry::new("team", "github-token"), value).expect("sealed");
        std::fs::write(
            named.join("7.names"),
            format!("{}\n", serde_json::to_string(&line).expect("a line")),
        )
        .expect("named");
        std::fs::write(
            root.join("vaults.json"),
            format!(r#"{{"vaults": {{"team": {{"provider": "{provider}", "config": {{}}}}}}}}"#),
        )
        .expect("registered");
    }

    /// [`a_task`], ended with its report: a task that had finished (#6737).
    fn a_finished_task() -> (tempfile::TempDir, std::path::PathBuf) {
        let (dir, root) = a_task();
        let record = dispatchrecord::latest_for(&root, &a_task_s_ref()).expect("recorded");
        let report = dispatchrecord::Report {
            outcome: dispatchrecord::Outcome::Done,
            text: "prod is green".to_owned(),
            changed: dispatchrecord::Changed::default(),
            rest: Default::default(),
        };
        dispatchrecord::close(
            &root,
            &record.id,
            dispatchrecord::Ending {
                report: Some(report),
                usage: None,
            },
            jiff::Timestamp::now(),
        )
        .expect("ended");
        (dir, root)
    }

    /// An event log holding the start of run `run` of chat `chat` (#6737).
    fn a_log_where(chat: &str, run: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a folder");
        let mut log = purlis_core::eventlog::Log::open(dir.path(), "01K6DEVICE00000000000000DV")
            .expect("opened");
        log.append(
            Some(chat),
            Some(run),
            None,
            "run.started",
            serde_json::json!({}),
        )
        .expect("written");
        dir
    }

    #[test]
    fn a_finished_task_the_host_left_is_proven_by_its_run_where_no_record_says_so() {
        let host = Pretend::default();
        let (_dir, root) = a_finished_task();
        host.leaves_running(7, None);
        host.left_in_run(7, "01K6RUN0000000000000000007");
        let log = a_log_where(TASK, "01K6RUN0000000000000000007");

        assert_eq!(
            finished_tasks_left_by_run(&root, &host, Some(log.path())),
            vec![a_task_s_ref()]
        );
    }

    #[test]
    fn a_chat_left_under_a_finished_task_s_number_but_another_chat_s_run_is_not_a_task() {
        // A person's own chat dealt number 7 after the task's: its screen is never kept.
        let host = Pretend::default();
        let (_dir, root) = a_finished_task();
        host.leaves_running(7, None);
        host.left_in_run(7, "01K6RUN000000000000000000P");
        let log = a_log_where("01K6PERSONSCHAT0000000000P", "01K6RUN000000000000000000P");

        assert_eq!(
            finished_tasks_left_by_run(&root, &host, Some(log.path())),
            vec![]
        );
    }

    #[test]
    fn a_chat_left_whose_run_the_log_never_started_or_with_no_log_proves_nothing() {
        let host = Pretend::default();
        let (_dir, root) = a_finished_task();
        host.leaves_running(7, None);
        host.left_in_run(7, "01K6RUN0000000000000000007");
        let empty = tempfile::tempdir().expect("a folder");

        assert_eq!(
            finished_tasks_left_by_run(&root, &host, Some(empty.path())),
            vec![]
        );
        assert_eq!(finished_tasks_left_by_run(&root, &host, None), vec![]);
    }

    #[test]
    fn a_finished_task_whose_record_names_its_chat_by_number_alone_is_not_proven_by_a_run() {
        // An older record with no id matches any chat dealt its number: a person's own chat
        // left under number 7, whose run proves only its own id, is never taken for it.
        let host = Pretend::default();
        let dir = tempfile::tempdir().expect("a folder");
        let root = std::fs::canonicalize(dir.path()).expect("canonical");
        let record = dispatchrecord::open(
            &root,
            Opening {
                mode: Mode::Task,
                asker: Asker {
                    chat: ChatRef {
                        chat: 4,
                        id: Some("01K6ASKER0000000000000000A".to_owned()),
                        name: "steward 4".to_owned(),
                        persona: None,
                    },
                    workspace: None,
                    by_person: false,
                    session_record: None,
                    rest: Default::default(),
                },
                persona: Some("devops".to_owned()),
                worker: Worker {
                    chat: ChatRef {
                        chat: 7,
                        id: None,
                        name: "devops 7".to_owned(),
                        persona: Some("devops".to_owned()),
                    },
                    harness: None,
                    profile: None,
                    session_record: None,
                    rest: Default::default(),
                },
                task: Some("check prod".to_owned()),
                place: Place::default(),
                brief: "check prod".to_owned(),
                report_owed: true,
            },
            jiff::Timestamp::now(),
        )
        .expect("recorded");
        dispatchrecord::close(
            &root,
            &record.id,
            dispatchrecord::Ending {
                report: Some(dispatchrecord::Report {
                    outcome: dispatchrecord::Outcome::Done,
                    text: "prod is green".to_owned(),
                    changed: dispatchrecord::Changed::default(),
                    rest: Default::default(),
                }),
                usage: None,
            },
            jiff::Timestamp::now(),
        )
        .expect("ended");
        host.leaves_running(7, None);
        host.left_in_run(7, "01K6RUN000000000000000000P");
        let log = a_log_where("01K6PERSONSCHAT0000000000P", "01K6RUN000000000000000000P");

        assert_eq!(
            finished_tasks_left_by_run(&root, &host, Some(log.path())),
            vec![]
        );
    }

    #[test]
    fn a_task_still_working_the_host_left_is_not_proven_finished() {
        let host = Pretend::default();
        let (_dir, root) = a_task();
        host.leaves_running(7, None);
        host.left_in_run(7, "01K6RUN0000000000000000007");
        let log = a_log_where(TASK, "01K6RUN0000000000000000007");

        assert_eq!(
            finished_tasks_left_by_run(&root, &host, Some(log.path())),
            vec![]
        );
    }

    #[test]
    fn a_task_left_by_a_crashed_window_has_what_it_was_handed_before_masked() {
        let host = Pretend::default();
        let (_dir, root) = a_task();
        host.leaves_running(7, None);
        host.shows(7, "token: FAKE-VAULT-VALUE-6680\r\n");
        handed_before_the_crash(&root, "FAKE-VAULT-VALUE-6680", "plain-file");
        let shared: Arc<dyn SessionHost> = Arc::new(host);

        start_keeping_screens_left(&root, &shared, &[a_task_s_ref()])
            .wait_until(Instant::now() + SCREENS_KEPT_WITHIN);

        assert_eq!(
            purlis_core::chatscreens::kept(&root, TASK).as_deref(),
            Some("token: ‹secret: github-token›\r\n")
        );
    }

    #[test]
    fn a_task_left_by_a_crashed_window_whose_vault_may_ask_the_person_keeps_its_screen_masked() {
        // #6907: a 1Password vault's value is read through `op`, which may ask the person. The
        // launch reads nothing of it, and keeps the screen masked all the same.
        let host = Pretend::default();
        let (_dir, root) = a_task();
        host.leaves_running(7, None);
        host.shows(7, "token: FAKE-VAULT-VALUE-6907\r\n");
        handed_before_the_crash(&root, "FAKE-VAULT-VALUE-6907", "1password");
        let shared: Arc<dyn SessionHost> = Arc::new(host);

        start_keeping_screens_left(&root, &shared, &[a_task_s_ref()])
            .wait_until(Instant::now() + SCREENS_KEPT_WITHIN);

        assert_eq!(
            purlis_core::chatscreens::kept(&root, TASK).as_deref(),
            Some("token: ‹secret: github-token›\r\n")
        );
    }

    #[test]
    fn a_task_left_by_a_crashed_window_keeps_no_screen_where_its_names_are_not_purlis_s() {
        let host = Pretend::default();
        let (_dir, root) = a_task();
        host.leaves_running(7, None);
        host.shows(7, "token: FAKE-VAULT-VALUE-6681\r\n");
        let named = purlis_core::secrets::handedto::dir(&root);
        std::fs::create_dir_all(&named).expect("made");
        std::fs::write(
            named.join("7.names"),
            format!(
                "{{\"vault\":\"team\",\"key\":\"k\",\"shown\":[],\"seal\":\"{}\"}}\n",
                "0".repeat(64)
            ),
        )
        .expect("named");
        let shared: Arc<dyn SessionHost> = Arc::new(host);

        start_keeping_screens_left(&root, &shared, &[a_task_s_ref()])
            .wait_until(Instant::now() + SCREENS_KEPT_WITHIN);

        assert_eq!(purlis_core::chatscreens::kept(&root, TASK), None);
    }

    #[test]
    fn a_task_left_in_the_host_keeps_no_screen_where_this_machine_keeps_none() {
        let host = Pretend::default();
        let (_dir, root) = a_task_left_on(&host);
        std::fs::write(
            root.join(purlis_core::settings::Which::Local.file_at(&root)),
            "[task_screens]\nkeep = false\n",
        )
        .expect("written");
        let shared: Arc<dyn SessionHost> = Arc::new(host.clone());

        start_keeping_screens_left(&root, &shared, &[a_task_s_ref()])
            .wait_until(Instant::now() + SCREENS_KEPT_WITHIN);

        assert_eq!(purlis_core::chatscreens::kept(&root, TASK), None);
        assert!(host.terminal().is_empty(), "not even read");
    }

    #[test]
    fn a_quit_waits_for_a_task_screen_no_longer_than_its_deadline() {
        // #6451's review: a view a host never answers (a pool's runner on a half-open link)
        // holds the quit only until the deadline every project shares.
        let host = Pretend::default();
        let (_dir, root) = a_task_on(&host);
        host.terminal_takes(Duration::from_secs(30));
        let shared: Arc<dyn SessionHost> = Arc::new(host.clone());
        let began = Instant::now();

        start_keeping_screens_at_quit(&root, &shared, &[a_task_s_ref()])
            .wait_until(began + Duration::from_millis(300));

        let waited = began.elapsed();
        // The read left behind finishes now, into this test's folder while it is still there,
        // and not 30 s on into one already deleted (#6508's review).
        host.terminal_answers();
        while purlis_core::chatscreens::kept(&root, TASK).is_none() {
            assert!(
                began.elapsed() < Duration::from_secs(10),
                "the read never finished"
            );
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(
            waited < Duration::from_secs(2),
            "the quit waited {waited:?}"
        );
    }
}
