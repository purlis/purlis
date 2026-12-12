// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Who is open, where a project's chats run in the session host** (H1.1, #8141, R-630): the
//! sweeper asks the host, through [`crate::sweeper::HostSide`], and judges the finished folders
//! once it has answered. Until it answers, after its restart, over a lost link, past
//! `Limits.host_answer_within` and from a host too old to know the call, who is open is not known,
//! with its cause, and every folder is kept; none of those stops the sweeper's thread.
//!
//! The host is a stand-in: the host's own code, its programs stand-ins, over in-memory links
//! (no socket), with its answer to `open_chats_of` set by the test. Nothing here sleeps or reads
//! the real clock (R-606): the bound is reached by moving the test's clock.

use std::path::PathBuf;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};

use purlis_core::dispatchplace::{HostUnknown, OpenChats};
use purlis_core::forge::budget::{Time, VirtualClock};
use purlis_core::sweep::sweeper::WhoIsOpen;
use purlis_core::sweep::{Folder, Kept, Limits, Removal, Swept, Trigger};
use purlis_host::Hosting;
use purlis_host::standin::StandIns;
use purlis_session_protocol::session::{self, Answer, OpenChat};

use super::{Project, a_clock, a_project, a_scope, every_folder, on_base, sweeping};
use crate::chats::NoProgram;
use crate::hostedsessions::{Connection, Dial, HostedSessions, open_within};
use crate::planes::Held;

/// What the stand-in host does when asked who is open.
#[derive(Clone)]
enum Answers {
    /// It answers these chats.
    Chats(Vec<OpenChat>),
    /// It never answers.
    Never,
    /// It is older than the call: it refuses it as a command it does not know.
    TooOld,
}

/// **A stand-in session host**: the host's own code, answering `open_chats_of` as the test says,
/// and telling the test each time it is asked.
#[derive(Clone)]
struct StandInHost {
    real: Hosting,
    answers: Arc<Mutex<Answers>>,
    asked: Arc<Mutex<mpsc::Sender<()>>>,
    /// Where set, `hold_project` is never answered, and the test is told when it is asked.
    hold_hangs: Arc<Mutex<Option<mpsc::Sender<()>>>>,
}

impl session::Host for StandInHost {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        let hangs = self.hold_hangs.lock().unwrap().clone();
        if let (session::Command::HoldProject { .. }, Some(told)) = (&command, hangs) {
            let _ = told.send(());
            return std::future::pending().await;
        }
        if let session::Command::OpenChatsOf { .. } = command {
            let answers = self.answers.lock().unwrap().clone();
            let _ = self.asked.lock().unwrap().send(());
            return match answers {
                Answers::Chats(chats) => Ok(Answer::OpenChats(chats)),
                Answers::Never => std::future::pending().await,
                Answers::TooOld => Err(session::Refusal {
                    code: session::UNKNOWN_COMMAND.into(),
                    why: "open_chats_of is not a command this host knows".into(),
                    data: None,
                }),
            };
        }
        self.real.call(command, peer).await
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.real.subscribe(since, peer).await
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.real.link_ended(peer).await;
    }
}

/// The project's chats in the stand-in host, and the sweeper's side of who is open over them.
struct InTheHost {
    connection: Arc<Connection>,
    sessions: Arc<HostedSessions>,
    host: StandInHost,
    serving: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
    asked: mpsc::Receiver<()>,
    runtime: tokio::runtime::Runtime,
}

/// The project at `project` in a stand-in host that answers `answers`, not held there yet.
fn in_the_host(project: &Project, answers: Answers) -> InTheHost {
    let (told, asked) = mpsc::channel();
    let host = StandInHost {
        real: Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        ),
        answers: Arc::new(Mutex::new(answers)),
        asked: Arc::new(Mutex::new(told)),
        hold_hangs: Arc::default(),
    };
    let connection = Arc::new(Connection::default());
    let in_the_host = InTheHost {
        sessions: Arc::new(HostedSessions::new(Arc::clone(&connection), &project.root)),
        connection,
        host,
        serving: Arc::default(),
        asked,
        runtime: crate::hostedsessions::tests::a_runtime(),
    };
    in_the_host.up();
    in_the_host
}

impl InTheHost {
    /// The host is up: the window's link to it, and a way to dial one for each project root.
    fn up(&self) {
        let link = Arc::new(
            self.runtime
                .block_on(crate::hostedsessions::tests::a_served_link(
                    self.host.clone(),
                    Arc::clone(&self.serving),
                ))
                .expect("the window speaks to the host"),
        );
        let dial: Dial = {
            let (handle, host, serving) = (
                self.runtime.handle().clone(),
                self.host.clone(),
                Arc::clone(&self.serving),
            );
            Arc::new(move |within, _naming| {
                open_within(
                    &handle,
                    within,
                    crate::hostedsessions::tests::a_served_link(host.clone(), Arc::clone(&serving)),
                )
            })
        };
        self.connection.ready(link, dial);
    }

    /// The window holds the project in the host, as putting its chats back does.
    fn holds(&self) {
        self.sessions
            .hold()
            .expect("the project is held in the host");
    }

    /// Every link to the host ends, as a host killed outright.
    fn killed(&self) {
        for serving in self.serving.lock().unwrap().drain(..) {
            serving.abort();
        }
    }

    /// The host is killed and started again: nothing is held in the new one yet.
    fn restarted(&self) {
        self.killed();
        self.connection.restarting();
        self.up();
    }

    /// From now on the host never answers a hold: told on the receiver each time it is asked.
    fn hold_hangs(&self) -> mpsc::Receiver<()> {
        let (told, asked) = mpsc::channel();
        *self.host.hold_hangs.lock().unwrap() = Some(told);
        asked
    }

    fn answers(&self, answers: Answers) {
        *self.host.answers.lock().unwrap() = answers;
    }

    /// The sweeper's side of who is open over these chats, on `clock`.
    fn who_is_open(&self, clock: &Arc<VirtualClock>) -> Arc<crate::sweeper::HostSide> {
        Arc::new(crate::sweeper::HostSide::over(
            Arc::clone(&self.sessions) as _,
            Arc::clone(clock) as _,
            Limits::default().host_answer_within,
        ))
    }

    /// The same, the window holding what `asleep` holds as its chats no program runs for
    /// (#8926): `None` where it does not know its chats yet.
    fn who_is_open_holding(
        &self,
        clock: &Arc<VirtualClock>,
        asleep: &Arc<Mutex<Option<Vec<NoProgram>>>>,
    ) -> Arc<crate::sweeper::HostSide> {
        let asleep = Arc::clone(asleep);
        Arc::new(
            crate::sweeper::HostSide::over(
                Arc::clone(&self.sessions) as _,
                Arc::clone(clock) as _,
                Limits::default().host_answer_within,
            )
            .holding(move || asleep.lock().unwrap().clone()),
        )
    }

    /// A chat the window composes, its start naming no id of its own, under `wanted` where
    /// given: its number.
    fn composes(&self, wanted: Option<u32>) -> u32 {
        use crate::host::SessionHost as _;
        self.sessions
            .open(
                wanted,
                &crate::host::Opening {
                    program: Some("/bin/sh".to_owned()),
                    args: vec!["-c".to_owned(), "sleep 30".to_owned()],
                    ..crate::host::Opening::default()
                },
                &|_| {},
            )
            .expect("the chat starts in the host")
    }
}

/// A second finished folder, `second`, cut from the project's base: where it is on disk.
fn a_second_folder(project: &Project) -> PathBuf {
    let code = purlis_core::piececmd::add(
        &project.root,
        "alpha",
        "api",
        "second",
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &purlis_core::pieces::Who::here(None, None, None),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "the folder was cut");
    let at = purlis_core::worktree::path_for(&project.root, "alpha", "api", "second").unwrap();
    std::fs::canonicalize(at).unwrap()
}

fn second() -> Folder {
    Folder {
        piece: "second".to_owned(),
        ..on_base()
    }
}

/// Both finished folders kept, as not known, for `host`'s cause (R-630).
fn both_held(host: HostUnknown) -> Vec<(Folder, Kept)> {
    let unknown = || Kept::HeldNotKnown {
        why: "purlis does not know yet which chats are open".to_owned(),
        host: Some(host),
    };
    vec![(on_base(), unknown()), (second(), unknown())]
}

fn bound() -> u64 {
    u64::try_from(Limits::default().host_answer_within.as_millis()).unwrap()
}

/// **The sweeper's `runs`th run, once it is done** and its thread waits for its next due: no
/// wait under way is a call to the host's, which waits no longer than the bound.
fn until_run(clock: &VirtualClock, held: &Held, runs: usize) -> Swept {
    loop {
        let begun = clock.waits_begun();
        let seen = held.sweeper_seen().unwrap_or_default();
        let waiting = clock.waiting_for();
        let now = clock.monotonic();
        if seen.runs >= runs && !waiting.is_empty() && waiting.iter().all(|at| *at > now + bound())
        {
            return seen.swept.expect("it ran");
        }
        clock.until_waiting(begun + 1);
    }
}

fn kept_sorted(swept: &Swept) -> Vec<(Folder, Kept)> {
    let mut kept = swept.kept.clone();
    kept.sort_by(|a, b| a.0.piece.cmp(&b.0.piece));
    kept
}

fn proposed(swept: &Swept) -> Vec<Folder> {
    let mut proposed: Vec<Folder> = swept.proposed.iter().map(|(at, _)| at.clone()).collect();
    proposed.sort_by(|a, b| a.piece.cmp(&b.piece));
    proposed
}

#[test]
fn a_session_host_project_s_open_chats_are_known() {
    let project = a_project();
    let stands_in = a_second_folder(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    let open = host.who_is_open(&clock);
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));

    // Opened, and not held in the host yet: the host has not answered.
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    assert!(swept.proposed.is_empty(), "{swept:?}");
    assert_eq!(kept_sorted(&swept), both_held(HostUnknown::NotAnswered));
    let before = open.open_chats();
    assert!(before.unknown);
    assert_eq!(
        before.unknown_why,
        Some(HostUnknown::NotAnswered),
        "not held there yet: the host has not answered, and no link was lost"
    );

    // Held, and the host answers one chat standing in the second folder.
    host.answers(Answers::Chats(vec![OpenChat {
        chat: Some("01J9CHAT0000000000000000001".into()),
        number: 1,
        cwd: Some(stands_in.display().to_string()),
        ended: false,
    }]));
    host.holds();
    let known = open.open_chats();
    assert!(!known.unknown, "{known:?}");
    assert_eq!(known.unknown_why, None);
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 2);
    // The second is listed as held by the chat standing in it, never as one that may go
    // (F1.1, D28.6): only the first is judged as finished and free.
    assert_eq!(proposed(&swept), [on_base(), second()]);
    let second_stands = swept
        .proposed
        .iter()
        .find(|(at, _)| *at == second())
        .map(|(_, removal)| removal.clone());
    assert_eq!(
        second_stands,
        Some(Removal::Held {
            by: "a chat".to_owned()
        }),
        "the second folder is held by the chat standing in it"
    );
    assert!(swept.kept.is_empty(), "{swept:?}");

    // The host restarts: not known again until the project is held there and it answers.
    host.restarted();
    let restarted = open.open_chats();
    assert!(restarted.unknown);
    assert_eq!(restarted.unknown_why, Some(HostUnknown::LinkLost));
    host.holds();
    assert!(!open.open_chats().unknown);
    drop(project.dir);
}

#[test]
fn a_lost_link_to_the_session_host_reads_unknown() {
    let project = a_project();
    a_second_folder(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Never);
    host.holds();
    let open = host.who_is_open(&clock);

    // The host's link is cut while it is asked.
    let reading = std::thread::spawn({
        let open = Arc::clone(&open);
        move || open.open_chats()
    });
    host.asked.recv().expect("the host is asked");
    host.killed();
    let lost = reading.join().unwrap();
    assert!(lost.unknown);
    assert_eq!(lost.unknown_why, Some(HostUnknown::LinkLost));

    // Every finished folder is kept while the link is gone.
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    assert!(swept.proposed.is_empty(), "{swept:?}");
    assert_eq!(kept_sorted(&swept), both_held(HostUnknown::LinkLost));

    // The host back, the next run judges them.
    host.answers(Answers::Chats(Vec::new()));
    host.restarted();
    host.holds();
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 2);
    assert_eq!(proposed(&swept), [on_base(), second()]);
    assert!(swept.kept.is_empty(), "{swept:?}");
    drop(project.dir);
}

#[test]
fn a_hung_session_host_reads_unknown_at_its_bound() {
    let project = a_project();
    a_second_folder(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Never);
    host.holds();
    let open = host.who_is_open(&clock);
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));

    // The open sweep asks, and the host never answers: past the bound, the run goes on. Were
    // the bound dropped, the run would wait for ever, and the test's own deadline turns it red.
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    host.asked.recv().expect("the host is asked");
    clock.advance(bound());
    let swept = until_run(&clock, &held, 1);
    assert!(swept.proposed.is_empty(), "{swept:?}");
    assert_eq!(kept_sorted(&swept), both_held(HostUnknown::NotAnswered));
    let hung = open.open_chats();
    assert!(hung.unknown);
    assert_eq!(hung.unknown_why, Some(HostUnknown::NotAnswered));

    // The sweeper's thread is free: its next run runs, and keeps every folder again.
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 2);
    assert_eq!(held.sweeper_seen().unwrap().runs, 2);
    assert_eq!(kept_sorted(&swept), both_held(HostUnknown::NotAnswered));
    drop(project.dir);
}

#[test]
fn a_hold_the_host_never_answers_keeps_no_read_of_who_is_open_waiting() {
    let project = a_project();
    a_second_folder(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    let open = host.who_is_open(&clock);

    // The window holds the project, and the host never answers the hold.
    let holding = host.hold_hangs();
    let (hold_ended, hold_said) = mpsc::channel();
    std::thread::spawn({
        let sessions = Arc::clone(&host.sessions);
        move || hold_ended.send(sessions.hold().err())
    });
    holding
        .recv()
        .expect("the host is asked to hold the project");

    // The sweeper's run is not kept by the hold: who is open reads not answered, every folder
    // is kept, and the run ends while the hold is still under way. Were the read to wait on the
    // hold, the run would end only once the window gave the hold up, at its own wait's end.
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    assert!(swept.proposed.is_empty(), "{swept:?}");
    assert_eq!(kept_sorted(&swept), both_held(HostUnknown::NotAnswered));
    let holds = open.open_chats();
    assert!(holds.unknown);
    assert_eq!(
        holds.unknown_why,
        Some(HostUnknown::NotAnswered),
        "a hold under way has not been answered, and no link was lost"
    );
    assert!(
        hold_said.try_recv().is_err(),
        "the run ended while the hold was under way, not once it was given up"
    );
    host.killed();
    drop(project.dir);
}

#[test]
fn an_older_session_host_reads_unknown() {
    let project = a_project();
    a_second_folder(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::TooOld);
    host.holds();
    let open = host.who_is_open(&clock);

    let older: OpenChats = open.open_chats();
    assert!(older.unknown);
    assert_eq!(older.unknown_why, Some(HostUnknown::HostTooOld));

    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    assert!(swept.proposed.is_empty(), "{swept:?}");
    assert_eq!(kept_sorted(&swept), both_held(HostUnknown::HostTooOld));
    drop(project.dir);
}

/// The window's id for the chat it starts in [`a_chat_the_window_composed_is_known_by_its_id`].
const WINDOW_CHAT: &str = "01J9WINDOWCHAT000000000000";

/// The task chat that claims the second folder ([`claimed_by_an_ended_task`]).
const ENDED_TASK: &str = "01J9ENDEDTASK0000000000000";

/// The second folder, claimed by a task chat that has ended: open by its id nowhere.
fn claimed_by_an_ended_task(project: &Project) {
    purlis_core::piececlaim::take(
        &project.root,
        &purlis_core::worktree::Located {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: "second".to_owned(),
        },
        &purlis_core::pieces::Who {
            chat: Some(ENDED_TASK.to_owned()),
            ..purlis_core::pieces::Who::here(None, None, None)
        },
        None,
        purlis_core::piececlaim::Act::Update,
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
    )
    .expect("the task chat claims it");
}

/// **A chat the window composed, which the host runs unnamed, is known by the window's id**
/// (#8926): its start names no id, so the host answers it with none, and the window names it by
/// its own. An ended task chat's claim then holds its folder no longer, as no open chat may be
/// that one; a chat that neither names still keeps it (#8867).
#[test]
fn a_chat_the_window_composed_is_known_by_its_id() {
    use crate::host::SessionHost as _;
    let project = a_project();
    a_second_folder(&project);
    claimed_by_an_ended_task(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let open = host.who_is_open(&clock);

    // A chat the window composes: its start names no id of its own.
    let number = host
        .sessions
        .open(
            None,
            &crate::host::Opening {
                program: Some("/bin/sh".to_owned()),
                args: vec!["-c".to_owned(), "sleep 30".to_owned()],
                ..crate::host::Opening::default()
            },
            &|_| {},
        )
        .expect("the chat starts in the host");
    host.answers(Answers::Chats(vec![unnamed_to_the_host(number)]));
    host.sessions.known_as(number, WINDOW_CHAT);

    let known = open.open_chats();
    assert!(!known.unknown, "{known:?}");
    assert_eq!(
        known
            .live
            .as_deref()
            .unwrap_or_default()
            .iter()
            .map(|live| (live.id.as_str(), live.chat))
            .collect::<Vec<_>>(),
        [(WINDOW_CHAT, Some(number))],
        "the host's unnamed chat is the window's, by its id"
    );
    assert!(!known.unnamed, "no open chat is without an id: {known:?}");

    // The ended task's claim holds nothing: both folders may go.
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    assert_eq!(proposed(&swept), [on_base(), second()], "{swept:?}");
    assert!(
        !swept
            .proposed
            .iter()
            .any(|(_, removal)| matches!(removal, Removal::Held { .. })),
        "the ended task's claim holds its folder no longer: {swept:?}"
    );

    // A chat the window does not know by that number stays unnamed, and keeps the folder.
    host.answers(Answers::Chats(vec![
        unnamed_to_the_host(number),
        unnamed_to_the_host(number + 1),
    ]));
    let not_all_known = open.open_chats();
    assert!(not_all_known.unnamed, "{not_all_known:?}");
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 2);
    assert_eq!(proposed(&swept), [on_base()], "{swept:?}");
    drop(project.dir);
}

/// A chat the host leaves unnamed, running under `number`.
fn unnamed_to_the_host(number: u32) -> OpenChat {
    OpenChat {
        chat: None,
        number,
        cwd: None,
        ended: false,
    }
}

/// The ids who is open names its live chats by, with their numbers.
fn live_of(open: &OpenChats) -> Vec<(String, Option<u32>)> {
    open.live
        .as_deref()
        .unwrap_or_default()
        .iter()
        .map(|live| (live.id.clone(), live.chat))
        .collect()
}

/// Whether the second folder is proposed for removal with nothing holding it.
fn second_is_free(swept: &Swept) -> bool {
    swept
        .proposed
        .iter()
        .any(|(at, removal)| *at == second() && !matches!(removal, Removal::Held { .. }))
}

/// **A hibernated chat's claimed folder is kept** (#8926): the host forgets a program it
/// hibernated, so its answer names the chat neither as live nor as standing anywhere. The window
/// still holds it, and tells who is open so: its claim holds, and so does a folder it stands in.
/// Where the window does not know its chats yet, a claim of a chat not open by its id is kept.
#[test]
fn a_hibernated_chat_s_claimed_folder_is_kept() {
    let project = a_project();
    let second_at = a_second_folder(&project);
    claimed_by_an_ended_task(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    // The task chat is hibernated: open in the window, with no program in the host.
    let asleep = Arc::new(Mutex::new(Some(vec![NoProgram {
        id: Some(ENDED_TASK.to_owned()),
        number: Some(7),
        cwd: None,
    }])));
    let open = host.who_is_open_holding(&clock, &asleep);

    let known = open.open_chats();
    assert_eq!(
        live_of(&known),
        [(ENDED_TASK.to_owned(), Some(7))],
        "{known:?}"
    );
    assert!(!known.unnamed && !known.unknown, "{known:?}");
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    assert!(
        !second_is_free(&swept),
        "the hibernated task's claim keeps its folder: {swept:?}"
    );

    // One with no id, standing in the folder, keeps it by its stand.
    *asleep.lock().unwrap() = Some(vec![NoProgram {
        id: None,
        number: Some(8),
        cwd: Some(second_at),
    }]);
    let stands = open.open_chats();
    assert!(stands.unnamed, "{stands:?}");
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 2);
    assert!(!second_is_free(&swept), "{swept:?}");

    // The window does not know its chats yet: any claim of a chat not open by its id holds.
    *asleep.lock().unwrap() = None;
    let not_yet = open.open_chats();
    assert!(not_yet.unnamed && !not_yet.unknown, "{not_yet:?}");
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 3);
    assert!(!second_is_free(&swept), "{swept:?}");

    // None asleep: the ended task's claim holds nothing, and both may go.
    *asleep.lock().unwrap() = Some(Vec::new());
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 4);
    assert!(second_is_free(&swept), "{swept:?}");
    drop(project.dir);
}

/// **A program that ended is no longer named by its chat's id** (#8926): a host started again
/// may deal its number to another chat's program, which it answers unnamed, and that is not this
/// chat.
#[test]
fn a_program_that_ended_is_no_longer_named_by_its_chat_s_id() {
    use crate::host::SessionHost as _;
    let project = a_project();
    let clock = a_clock();
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let open = host.who_is_open(&clock);
    let (ended, ends) = mpsc::channel();
    let ended = Mutex::new(ended);
    host.sessions.when_one_ends(Arc::new(move |number, _| {
        let _ = ended.lock().unwrap().send(number);
    }));
    let number = host.composes(None);
    host.sessions.known_as(number, WINDOW_CHAT);
    host.answers(Answers::Chats(vec![unnamed_to_the_host(number)]));
    assert_eq!(
        live_of(&open.open_chats()),
        [(WINDOW_CHAT.to_owned(), Some(number))]
    );

    assert_eq!(host.sessions.stop_every_program(), 1);
    // Waited for as the host's other answers here are (R-606): a program that never ends hangs
    // the test, which the runner's own bound ends.
    assert_eq!(ends.recv(), Ok(number), "its program ends");

    let after = open.open_chats();
    assert!(after.unnamed, "{after:?}");
    assert_eq!(live_of(&after), [], "{after:?}");
    drop(project.dir);
}

/// **A chat closed and started again under its number is unnamed until it is told again**
/// (#8926): the name was the program's, and the new program is another.
#[test]
fn a_chat_started_again_under_its_number_is_unnamed_until_it_is_known_again() {
    use crate::host::SessionHost as _;
    let project = a_project();
    let clock = a_clock();
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let open = host.who_is_open(&clock);
    let number = host.composes(None);
    host.sessions.known_as(number, WINDOW_CHAT);
    host.sessions.close(number).expect("it closes");

    assert_eq!(host.composes(Some(number)), number, "under the same number");
    host.answers(Answers::Chats(vec![unnamed_to_the_host(number)]));
    let again = open.open_chats();
    assert!(again.unnamed, "{again:?}");
    assert_eq!(live_of(&again), [], "{again:?}");

    const ANOTHER: &str = "01J9ANOTHERCHAT00000000000";
    host.sessions.known_as(number, ANOTHER);
    let known = open.open_chats();
    assert!(!known.unnamed, "{known:?}");
    assert_eq!(live_of(&known), [(ANOTHER.to_owned(), Some(number))]);
    drop(project.dir);
}

/// **A name told for a number that runs nothing is kept nowhere** (#8926): a program started
/// under that number later is unnamed.
#[test]
fn a_name_told_for_a_number_that_runs_nothing_is_kept_nowhere() {
    use crate::host::SessionHost as _;
    let project = a_project();
    let clock = a_clock();
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let open = host.who_is_open(&clock);
    host.sessions.known_as(41, WINDOW_CHAT);

    let number = host.composes(Some(41));
    assert_eq!(number, 41);
    host.answers(Answers::Chats(vec![unnamed_to_the_host(number)]));
    let later = open.open_chats();
    assert!(later.unnamed, "{later:?}");
    assert_eq!(live_of(&later), [], "{later:?}");
    drop(project.dir);
}

/// The sweeper's side of who is open over `host`'s chats, the window answering its `n`th
/// reading of its chats without a program with `readings[n]` (the last one from then on).
fn reading_in_turn(
    host: &InTheHost,
    clock: &Arc<VirtualClock>,
    readings: Vec<Option<Vec<NoProgram>>>,
) -> crate::sweeper::HostSide {
    let read = std::sync::atomic::AtomicUsize::new(0);
    crate::sweeper::HostSide::over(
        Arc::clone(&host.sessions) as _,
        Arc::clone(clock) as _,
        Limits::default().host_answer_within,
    )
    .holding(move || {
        let n = read.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        readings[n.min(readings.len() - 1)].clone()
    })
}

/// **A chat woken while the host answers keeps what it claimed** (#8926's review): the host
/// answers before the wake's new program exists, and the wake ends before the window is read
/// again, its hibernated entry gone. The chat is in neither the host's answer nor that reading,
/// but it is in the window's reading from before the host was asked: its claim holds. A put back
/// or a Retry's start has the same shape.
#[test]
fn a_chat_woken_while_the_host_answers_keeps_what_it_claimed() {
    let project = a_project();
    let clock = a_clock();
    // The host answers without the woken chat's program: it does not exist yet.
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let hibernated = NoProgram {
        id: Some(ENDED_TASK.to_owned()),
        number: Some(7),
        cwd: None,
    };
    // Asleep when first read, gone from the window's list by its reading after the answer.
    let open = reading_in_turn(
        &host,
        &clock,
        vec![Some(vec![hibernated]), Some(Vec::new())],
    );

    let known = open.open_chats();

    assert!(!known.unknown && !known.unnamed, "{known:?}");
    assert_eq!(
        live_of(&known),
        [(ENDED_TASK.to_owned(), Some(7))],
        "the woken chat is open by its id"
    );
    drop(project.dir);
}

/// **A chat in both of the window's readings is named once** (#8926's review): the readings are
/// joined, not added up.
#[test]
fn a_chat_in_both_readings_of_the_window_is_named_once() {
    let project = a_project();
    let clock = a_clock();
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let asleep = NoProgram {
        id: Some(ENDED_TASK.to_owned()),
        number: Some(7),
        cwd: None,
    };
    let open = reading_in_turn(
        &host,
        &clock,
        vec![Some(vec![asleep.clone()]), Some(vec![asleep])],
    );

    assert_eq!(
        live_of(&open.open_chats()),
        [(ENDED_TASK.to_owned(), Some(7))]
    );
    drop(project.dir);
}

/// **Where either of the window's readings does not know its chats, a claim of a chat not open
/// by its id is kept** (#8926): the reading that knows is not trusted alone.
#[test]
fn a_reading_of_the_window_that_does_not_know_its_chats_leaves_who_is_open_unnamed() {
    let project = a_project();
    let clock = a_clock();
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    for readings in [vec![None, Some(Vec::new())], vec![Some(Vec::new()), None]] {
        let known = reading_in_turn(&host, &clock, readings.clone()).open_chats();
        assert!(known.unnamed && !known.unknown, "{readings:?}: {known:?}");
    }
    drop(project.dir);
}

/// **A reading of the window that does not know its chats still passes on the one that does**
/// (#8965): the launch sweep straddles the start of the put back, so the window does not know
/// its chats before the host is asked and does after. A chat put back hibernated stands in the
/// second folder, which no claim names: the stand still counts, and the second folder is held by
/// it, never one that may go.
#[test]
fn a_stand_in_the_reading_that_knows_holds_its_folder_where_the_other_does_not_know() {
    let project = a_project();
    let stands_in = a_second_folder(&project);
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let hibernated = NoProgram {
        id: Some(ENDED_TASK.to_owned()),
        number: Some(7),
        cwd: Some(stands_in.clone()),
    };
    // Every reading of who is open straddles it: the window does not know its chats before the
    // host is asked, and does after. The sweep reads who is open for each folder, on several
    // threads at once (#9078), so each thread counts its own two readings: one shared count
    // would hand a reading's two turns to two threads, and it would see the window not know its
    // chats twice.
    let read = Mutex::new(std::collections::HashMap::<std::thread::ThreadId, usize>::new());
    let open = Arc::new(
        crate::sweeper::HostSide::over(
            Arc::clone(&host.sessions) as _,
            Arc::clone(&clock) as _,
            Limits::default().host_answer_within,
        )
        .holding(move || {
            let mut read = read.lock().unwrap();
            let n = read.entry(std::thread::current().id()).or_default();
            *n += 1;
            (*n).is_multiple_of(2).then(|| vec![hibernated.clone()])
        }),
    );
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));

    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);

    let second_stands = swept
        .proposed
        .iter()
        .find(|(at, _)| *at == second())
        .map(|(_, removal)| removal.clone());
    assert_eq!(
        second_stands,
        Some(Removal::Held {
            by: "a chat".to_owned()
        }),
        "the second folder is held by the hibernated chat standing in it: {swept:?}"
    );
    let known = open.open_chats();
    assert!(known.unnamed && !known.unknown, "{known:?}");
    assert_eq!(known.stand_at, [stands_in], "{known:?}");
    assert_eq!(live_of(&known), [(ENDED_TASK.to_owned(), Some(7))]);
    drop(project.dir);
}

/// The sweeper's side of who is open over `host`'s chats, the window not knowing its chats yet,
/// as before a put back is asked, and the record of what was open read from `project`.
fn before_the_put_back(
    host: &InTheHost,
    clock: &Arc<VirtualClock>,
    project: &Project,
) -> Arc<crate::sweeper::HostSide> {
    Arc::new(reading_in_turn(host, clock, vec![None]).reading_the_record_of(&project.root))
}

/// **A sleeping chat's stand holds its folder before its put back is asked** (#8974): the window
/// does not know its chats yet and the host runs no program for a hibernated one, so only the
/// record of what was open says where it stands. No claim names the second folder: the record's
/// stand holds it, never one that may go.
#[test]
fn a_hibernated_chat_s_recorded_stand_holds_its_folder_before_the_put_back() {
    let project = a_project();
    let stands_in = a_second_folder(&project);
    let record = purlis_core::reopen::Record {
        chats: vec![purlis_core::reopen::Chat {
            program: "/bin/sh".to_owned(),
            name: "asleep".to_owned(),
            cwd: Some(stands_in.clone()),
            number: Some(7),
            hibernated: Some(purlis_core::reopen::Hibernation {
                by: purlis_core::reopen::HibernatedBy::Idle,
                at: 1_764_000_000,
            }),
            ..purlis_core::reopen::Chat::default()
        }],
        ..purlis_core::reopen::Record::default()
    };
    purlis_core::reopen::write(&project.root, &record).expect("the record is written");
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let open = before_the_put_back(&host, &clock, &project);

    let known = open.open_chats();
    assert!(known.unnamed && !known.unknown, "{known:?}");
    assert_eq!(known.stand_at, [stands_in], "{known:?}");
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    let second_stands = swept
        .proposed
        .iter()
        .find(|(at, _)| *at == second())
        .map(|(_, removal)| removal.clone());
    assert_eq!(
        second_stands,
        Some(Removal::Held {
            by: "a chat".to_owned()
        }),
        "the second folder is held by the hibernated chat its record stands in it: {swept:?}"
    );
    drop(project.dir);
}

/// **A record of what was open that cannot be read keeps every folder** (#8974): it may name
/// any folder as one a sleeping chat stands in, so who is open is not known until the window
/// knows its chats.
#[test]
fn an_unreadable_record_keeps_every_folder_before_the_put_back() {
    let project = a_project();
    a_second_folder(&project);
    let file = purlis_core::reopen::path(&project.root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"{ \"version\": ").unwrap();
    let (clock, scope) = (a_clock(), a_scope());
    let host = in_the_host(&project, Answers::Chats(Vec::new()));
    host.holds();
    let open = before_the_put_back(&host, &clock, &project);

    assert!(open.open_chats().unknown);
    let planes = sweeping(&clock, &scope, &project, Some(Arc::clone(&open) as _));
    let plane = planes.open(&project.root);
    let held = planes.held(&plane).expect("held");
    let swept = until_run(&clock, &held, 1);
    assert!(swept.proposed.is_empty(), "{swept:?}");
    assert_eq!(kept_sorted(&swept), both_held(HostUnknown::NotAnswered));
    drop(project.dir);
}
