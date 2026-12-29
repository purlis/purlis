// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's start on a pool's runner whose answer was lost** (#10845): the pool is untrusted
//! until the host that was asked before the start says that it did no harm.

use purlis_core::runnertaint::{self, Cause, Standing};
use purlis_host::{Compose, ToCompose};
use purlis_session_protocol::session::RunSandbox;

use super::draining::{LEAST_ANSWER_WAIT, answers_awaited_for, keep_runners, write_private};
use super::*;

const POOL: &str = "builds";

/// What the tests' links report they reach: the runner [`keep_runners`] keeps for the pool.
const REACHED: &str = "builds/builds";

/// A runner's host whose programs all run in `sandbox`, as it says.
struct SandboxedBy(RunSandbox);

impl Compose for SandboxedBy {
    fn compose(&self, starting: &ToCompose<'_>) -> Result<purlis_core::session::Spec, String> {
        Ok(purlis_core::session::Spec::new("/bin/true", starting.size))
    }

    fn sandbox_of(&self, _spec: &purlis_core::session::Spec, _confined: bool) -> RunSandbox {
        self.0.clone()
    }
}

/// What becomes of a start on its way to the runner, and of its answer.
#[derive(Clone, Copy, PartialEq)]
enum Loses {
    /// The runner is sent it, and its answer is lost.
    TheAnswer,
    /// It never reaches the runner.
    TheStart,
    /// The runner is sent it, and answers only once the window has given up on it.
    ItsTime,
}

/// **A runner's host behind a link that loses a start or its answer**, as its relay then says
/// (`not_answered`), and that says what a start came to only once `says` is set.
#[derive(Clone)]
struct Losing {
    /// The host there now, which a test may put another in place of.
    host: Arc<Mutex<Hosting>>,
    loses: Loses,
    /// Whether it answers what a start came to: until then the link is down.
    says: Arc<std::sync::atomic::AtomicBool>,
    /// A host before 1.135, which knows neither command.
    older: bool,
    /// It never says which host it is.
    silent: bool,
    /// Whether it was asked which host it is.
    asked: Arc<std::sync::atomic::AtomicBool>,
    /// Whether a start was sent to it.
    sent: Arc<std::sync::atomic::AtomicBool>,
    /// Whether it was told to close a program.
    closed: Arc<std::sync::atomic::AtomicBool>,
}

impl Losing {
    fn now(&self) -> Hosting {
        self.host.lock().unwrap().clone()
    }
}

fn refused(code: &str) -> session::Refusal {
    session::Refusal {
        code: code.into(),
        why: "said by the link".into(),
        data: None,
    }
}

impl session::Host for Losing {
    async fn call(
        &self,
        mut command: Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        let asks = matches!(command, Command::StartCameTo { .. });
        if self.older && (asks || matches!(command, Command::WhichHost)) {
            return Err(refused(session::UNKNOWN_COMMAND));
        }
        if matches!(command, Command::WhichHost) {
            self.asked.store(true, Ordering::SeqCst);
            if self.silent {
                std::future::pending::<()>().await;
            }
        }
        if asks && !self.says.load(Ordering::SeqCst) {
            return Err(refused(session::NOT_LINKED));
        }
        if let Command::StartProgram(start) = &mut command {
            self.sent.store(true, Ordering::SeqCst);
            // The host here holds no such confinement: `sandbox` says how its programs run.
            if let Some(launch) = &mut start.launch {
                launch.confinement = None;
            }
            if self.loses == Loses::ItsTime {
                let answered = self.now().call(command, peer).await;
                tokio::time::sleep(Duration::from_secs(LEAST_ANSWER_WAIT + 2)).await;
                return answered;
            }
            if self.loses == Loses::TheAnswer {
                self.now().call(command, peer).await.expect("it starts");
            }
            return Err(refused(session::NOT_ANSWERED));
        }
        let closes = matches!(command, Command::Close { .. });
        let answered = self.now().call(command, peer).await;
        if closes {
            self.closed.store(true, Ordering::SeqCst);
        }
        answered
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.now().link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.now().subscribe(since, peer).await
    }
}

/// A window on pool `builds`, kept in a config home of its own, whose runner is `Losing`.
struct Lost {
    runtime: tokio::runtime::Runtime,
    config: tempfile::TempDir,
    _project: tempfile::TempDir,
    root: PathBuf,
    runner: Losing,
}

impl Lost {
    fn on(sandbox: RunSandbox, loses: Loses) -> Lost {
        let runtime = a_runtime();
        let config = tempfile::tempdir().unwrap();
        keep_runners(config.path(), false);
        let (project, root) = a_project();
        let hosting = Hosting::running_with(SandboxedBy(sandbox), StandIns::default());
        Lost {
            runtime,
            config,
            _project: project,
            root,
            runner: Losing {
                host: Arc::new(Mutex::new(hosting)),
                loses,
                says: Arc::default(),
                older: false,
                silent: false,
                asked: Arc::default(),
                sent: Arc::default(),
                closed: Arc::default(),
            },
        }
    }

    fn window(&self) -> Arc<Connection> {
        let hosting = Hosting::running_with(ComposesNothing, StandIns::default());
        let link = Arc::new(
            self.runtime
                .block_on(a_link_to(hosting.clone(), || {}))
                .expect("the window speaks to the host"),
        );
        let handle = self.runtime.handle().clone();
        let dial: Dial = Arc::new({
            let handle = handle.clone();
            move |within, naming| {
                open_within(&handle, within, a_named_link_to(hosting.clone(), naming))
            }
        });
        let relayed: RelayedDial = Arc::new({
            let (runner, config) = (self.runner.clone(), self.config.path().to_path_buf());
            move |within, naming, _pool: &str| {
                let (runner, config) = (runner.clone(), config.clone());
                open_within(&handle, within, async move {
                    let mut link = a_named_link_to(runner, naming).await?;
                    link.pool = Some(POOL.to_owned());
                    link.pools_in = Some(config);
                    link.reached = Some(REACHED.to_owned());
                    Ok(link)
                })
            }
        });
        let window = Arc::new(Connection::default());
        window.ready_relaying(link, dial, relayed);
        window.runners_in(self.config.path().to_path_buf());
        window
    }

    /// Starts a chat there from `window`, whose answer is lost.
    fn starts_a_chat(&self, window: &Arc<Connection>) -> HostedSessions {
        let (sessions, said) = self.starts(window, &a_chat_in_the_sandbox());
        said.expect_err("its answer is lost");
        sessions
    }

    fn starts(
        &self,
        window: &Arc<Connection>,
        chat: &Opening,
    ) -> (HostedSessions, Result<u32, String>) {
        let sessions = HostedSessions::on_a_runner(window.to_a_pool(POOL), &self.root);
        let said = sessions.open(Some(12), chat, &|_| {});
        (sessions, said)
    }

    fn standing(&self) -> Option<Standing> {
        runnertaint::standing(self.config.path(), POOL)
    }

    fn answers(&self) {
        self.runner.says.store(true, Ordering::SeqCst);
    }

    fn is_checked(&self) {
        until("the start is known of", || {
            !matches!(self.standing(), Some(Standing::Checking(_)))
        });
    }
}

/// A chat that asks for the sandbox, as every chat a window starts on a runner does.
fn a_chat_in_the_sandbox() -> Opening {
    Opening {
        run: Some(purlis_core::reopen::mint()),
        confinement: Some("the-sandbox".to_owned()),
        ..a_shell("true")
    }
}

fn container(of: char) -> purlis_core::dockerpool::ContainerId {
    purlis_core::dockerpool::ContainerId::new(&of.to_string().repeat(64)).unwrap()
}

fn landlock() -> RunSandbox {
    RunSandbox::By("landlock".into())
}

#[test]
fn a_lost_start_that_ran_in_the_sandbox_leaves_its_pool_trusted_once_the_runner_says_so() {
    let lost = Lost::on(landlock(), Loses::TheAnswer);
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);

    let Some(Standing::Checking(start)) = lost.standing() else {
        panic!("untrusted while it is not known: {:?}", lost.standing());
    };
    assert_eq!(start.chat, 12);
    assert!(window.untrusts(POOL));

    lost.answers();
    lost.is_checked();
    assert_eq!(lost.standing(), None);
    until("the window trusts it too", || !window.untrusts(POOL));
}

#[test]
fn a_lost_start_that_never_reached_its_runner_leaves_its_pool_trusted_once_it_says_so() {
    let lost = Lost::on(RunSandbox::Off, Loses::TheStart);
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    assert!(matches!(lost.standing(), Some(Standing::Checking(_))));

    lost.answers();
    lost.is_checked();
    assert_eq!(lost.standing(), None);
}

#[test]
fn a_lost_start_that_ran_without_the_sandbox_marks_its_pool_for_good() {
    let lost = Lost::on(RunSandbox::Off, Loses::TheAnswer);
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    lost.answers();
    lost.is_checked();

    let Some(Standing::Marked(Some(marked))) = lost.standing() else {
        panic!("{:?}", lost.standing());
    };
    assert_eq!((marked.cause, marked.chat), (Cause::Ran, Some(12)));
}

/// Another host answers in the place of the one that was asked before the start: it says that
/// nothing started there, and only the host that was asked is believed.
#[test]
fn a_lost_start_its_runners_new_host_cannot_speak_for_marks_its_pool_for_good() {
    let lost = Lost::on(landlock(), Loses::TheStart);
    let window = lost.window();
    let sessions = lost.starts_a_chat(&window);
    let again = Hosting::running_with(SandboxedBy(landlock()), StandIns::default());
    *lost.runner.host.lock().unwrap() = again;
    lost.runtime.block_on(async {
        let link = window.to_a_pool(POOL).held_link_of(&lost.root).unwrap();
        let project = purlis_core::scaffold::planefile::id_to_hold_by(&lost.root).unwrap();
        link.client
            .hold_project(&project, lost.root.to_str().unwrap())
            .await
            .expect("the new host holds it");
    });
    lost.answers();
    lost.is_checked();

    let Some(Standing::Marked(Some(marked))) = lost.standing() else {
        panic!("{:?}", lost.standing());
    };
    assert_eq!((marked.cause, marked.chat), (Cause::StartLost, Some(12)));
    drop(sessions);
}

/// What was lost is kept, so a window that was closed before the runner answered still asks.
#[test]
fn a_window_started_again_asks_of_the_start_the_last_one_lost() {
    let lost = Lost::on(landlock(), Loses::TheAnswer);
    let before = lost.window();
    drop(lost.starts_a_chat(&before));
    drop(before);
    assert!(matches!(lost.standing(), Some(Standing::Checking(_))));

    lost.answers();
    let window = lost.window();
    let sessions = HostedSessions::on_a_runner(window.to_a_pool(POOL), &lost.root);
    sessions.hold().expect("the project is held there again");
    lost.is_checked();
    assert_eq!(lost.standing(), None);
}

/// A runner not updated yet cannot say which host it is, so nothing it says later is asked for.
#[test]
fn a_lost_start_on_a_runner_that_names_no_host_marks_it_at_once() {
    let mut lost = Lost::on(landlock(), Loses::TheAnswer);
    lost.runner.older = true;
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    let Some(Standing::Marked(Some(marked))) = lost.standing() else {
        panic!("{:?}", lost.standing());
    };
    assert_eq!((marked.cause, marked.chat), (Cause::StartLost, Some(12)));
}

/// A start sent without the sandbox is not asked of: the runner is marked as its answer is lost.
#[test]
fn a_lost_start_sent_without_the_sandbox_marks_its_runner_at_once() {
    let lost = Lost::on(landlock(), Loses::TheStart);
    lost.answers();
    let window = lost.window();
    let chat = Opening {
        confinement: None,
        ..a_chat_in_the_sandbox()
    };
    let (_sessions, said) = lost.starts(&window, &chat);
    said.expect_err("its answer is lost");
    let Some(Standing::Marked(Some(marked))) = lost.standing() else {
        panic!("{:?}", lost.standing());
    };
    assert_eq!((marked.cause, marked.chat), (Cause::StartLost, Some(12)));
}

/// Keeps a second runner for the pool under `config`, of container `b`: the record's file, and what
/// it holds.
fn two_runners(config: &Path) -> (PathBuf, serde_json::Value) {
    keep_runners(config, true);
    let kept = purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE);
    let mut runners: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&kept).unwrap()).unwrap();
    runners["runners"][1]["container"] = "b".repeat(64).into();
    write_private(&kept, &runners.to_string());
    (kept, runners)
}

/// The runner is too busy to answer within the pool's answer wait: the pool is untrusted, and
/// trusted again once the runner shows that the chat started in its sandbox. Waits that long, for
/// real.
#[test]
fn a_start_given_up_on_at_the_answer_wait_leaves_its_pool_trusted_once_shown_sandboxed() {
    let lost = Lost::on(landlock(), Loses::ItsTime);
    answers_awaited_for(lost.config.path(), LEAST_ANSWER_WAIT);
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    assert!(matches!(lost.standing(), Some(Standing::Checking(_))));
    lost.answers();
    until("the pool is trusted again", || lost.standing().is_none());
    until("the late answer's chat is closed", || {
        lost.runner.closed.load(Ordering::SeqCst)
    });
    assert_eq!(lost.standing(), None, "the late answer changes nothing");
}

/// The late answer itself says that the chat ran without the sandbox: only the runner that gave it
/// is marked. Waits the pool's answer wait, for real.
#[test]
fn a_late_answer_marks_the_runner_that_gave_it_and_no_other_of_its_pool() {
    let lost = Lost::on(RunSandbox::Off, Loses::ItsTime);
    let config = lost.config.path();
    two_runners(config);
    answers_awaited_for(config, LEAST_ANSWER_WAIT);
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    // The runner is never asked what the start did: its late answer alone says it.
    until("the late answer's chat is closed", || {
        lost.runner.closed.load(Ordering::SeqCst)
    });
    assert!(runnertaint::ran_unsandboxed(config, &container('a')));
    assert!(!runnertaint::ran_unsandboxed(config, &container('b')));
}

/// The pool's other runner, which that start never reached, is not marked for it, and the pool is
/// trusted again once the one it was sent to has gone.
#[test]
fn a_lost_start_marks_the_runner_it_was_sent_to_and_no_other_of_its_pool() {
    let lost = Lost::on(RunSandbox::Off, Loses::TheAnswer);
    let config = lost.config.path();
    let (kept, mut runners) = two_runners(config);
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    lost.answers();
    lost.is_checked();

    assert!(runnertaint::ran_unsandboxed(config, &container('a')));
    assert!(!runnertaint::ran_unsandboxed(config, &container('b')));
    until("the window holds no more than what is kept", || {
        !window.untrusts(POOL)
    });
    runners["runners"].as_array_mut().unwrap().remove(0);
    runners["runners"][0].as_object_mut().unwrap().remove("of");
    runners["runners"][0]["name"] = POOL.into();
    write_private(&kept, &runners.to_string());
    assert_eq!(lost.standing(), None);
}

/// The runner never says which host it is: Cancel ends that wait as it ends a start's, and the
/// start, which was never sent, marks nothing.
#[test]
fn a_cancel_ends_the_wait_for_a_runner_to_name_its_host_and_marks_nothing() {
    let mut lost = Lost::on(landlock(), Loses::TheStart);
    lost.runner.silent = true;
    let window = lost.window();
    let cancel = a_cancellable_start(&lost.root);
    let cancelling = std::thread::spawn({
        let (root, asked) = (lost.root.clone(), Arc::clone(&lost.runner.asked));
        move || {
            until("it is asked which host it is", || {
                asked.load(Ordering::SeqCst)
            });
            cancel_starts(&root);
            Instant::now()
        }
    });
    let (_sessions, said) = cancelled_by(cancel, || lost.starts(&window, &a_chat_in_the_sandbox()));
    let ended = Instant::now();
    let cancelled = cancelling.join().unwrap();
    assert!(
        ended.duration_since(cancelled) < Duration::from_secs(4),
        "it waited on for {:?}",
        ended.duration_since(cancelled)
    );
    assert_eq!(said.expect_err("it was cancelled"), START_CANCELLED);
    assert!(!lost.runner.sent.load(Ordering::SeqCst), "never sent");
    assert_eq!(lost.standing(), None);
    assert!(!window.untrusts(POOL));
}

/// Nobody can cancel this one, so its pool's answer wait ends it. Waits that long, for real.
#[test]
fn a_start_whose_runner_never_names_its_host_is_never_sent_and_marks_nothing() {
    let mut lost = Lost::on(landlock(), Loses::TheStart);
    lost.runner.silent = true;
    answers_awaited_for(lost.config.path(), LEAST_ANSWER_WAIT);
    let window = lost.window();
    let (_sessions, said) = lost.starts(&window, &a_chat_in_the_sandbox());
    let said = said.expect_err("it is not sent");
    assert!(
        said.starts_with("the runner did not answer in time"),
        "{said}"
    );
    assert!(!lost.runner.sent.load(Ordering::SeqCst), "never sent");
    assert_eq!(lost.standing(), None);
    assert!(!window.untrusts(POOL));
}

/// Two clones of one project have one id, and the runner answers each for its own starts alone:
/// asked by the other clone it cannot say, which is no word against the start.
#[test]
fn a_start_another_clone_of_the_project_lost_is_not_asked_of_for_this_one() {
    let lost = Lost::on(landlock(), Loses::TheStart);
    lost.answers();
    let project = purlis_core::scaffold::planefile::id_to_hold_by(&lost.root).unwrap();
    let elsewhere = Path::new("/home/me/another-clone");
    let run = purlis_core::reopen::mint();
    let asked = runnertaint::instance_of("a host");
    let start = runnertaint::LostStart::now(run, project, elsewhere, 12, None, asked);
    runnertaint::mark_lost_start(lost.config.path(), POOL, &start).unwrap();

    let window = lost.window();
    let sessions = HostedSessions::on_a_runner(window.to_a_pool(POOL), &lost.root);
    sessions.hold().expect("this clone is held there");
    let pool = window.to_a_pool(POOL);
    assert_eq!(pool.lost_starts_in(&lost.root), Some(Vec::new()));
    assert_eq!(pool.lost_starts_in(elsewhere), Some(vec![start.clone()]));
    assert_eq!(lost.standing(), Some(Standing::Checking(start)));
}
