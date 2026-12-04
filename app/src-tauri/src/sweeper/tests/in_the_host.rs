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

/// Both finished folders kept, as not known.
fn both_held() -> Vec<(Folder, Kept)> {
    let unknown = || Kept::Held("purlis does not know yet which chats are open".to_owned());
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
    assert_eq!(kept_sorted(&swept), both_held());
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
    assert_eq!(kept_sorted(&swept), both_held());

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
    assert_eq!(kept_sorted(&swept), both_held());
    let hung = open.open_chats();
    assert!(hung.unknown);
    assert_eq!(hung.unknown_why, Some(HostUnknown::NotAnswered));

    // The sweeper's thread is free: its next run runs, and keeps every folder again.
    held.hand_to_sweeper(Trigger::ProjectOpened, every_folder());
    let swept = until_run(&clock, &held, 2);
    assert_eq!(held.sweeper_seen().unwrap().runs, 2);
    assert_eq!(kept_sorted(&swept), both_held());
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
    assert_eq!(kept_sorted(&swept), both_held());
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
    assert_eq!(kept_sorted(&swept), both_held());
    drop(project.dir);
}

/// The window's id for the chat it starts in [`a_chat_the_window_composed_is_known_by_its_id`].
const WINDOW_CHAT: &str = "01J9WINDOWCHAT000000000000";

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
            chat: Some("01J9ENDEDTASK0000000000000".to_owned()),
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
    let unnamed_to_the_host = |number| OpenChat {
        chat: None,
        number,
        cwd: None,
        ended: false,
    };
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
