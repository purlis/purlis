// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's start on a pool's runner whose answer was lost** (#10845): the pool is untrusted
//! until the runner's host says what the start did, and then only where it did harm, or where
//! nobody can say.

use purlis_core::runnertaint::{self, Cause, Standing};
use purlis_host::{Compose, ToCompose};
use purlis_session_protocol::session::RunSandbox;

use super::draining::keep_runners;
use super::*;

const POOL: &str = "builds";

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
    /// A host before 1.134, which knows neither command.
    older: bool,
    /// How often it was asked for its programs once a start was sent to it.
    listed: Arc<std::sync::atomic::AtomicUsize>,
    sent: Arc<std::sync::atomic::AtomicBool>,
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
        command: Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        let asks = matches!(command, Command::StartCameTo { .. });
        if self.older && (asks || matches!(command, Command::WhichHost)) {
            return Err(refused(session::UNKNOWN_COMMAND));
        }
        if asks && !self.says.load(Ordering::SeqCst) {
            return Err(refused(session::NOT_LINKED));
        }
        if matches!(command, Command::ProgramsOf { .. }) && self.sent.load(Ordering::SeqCst) {
            self.listed.fetch_add(1, Ordering::SeqCst);
        }
        if let Command::StartProgram(_) = &command {
            self.sent.store(true, Ordering::SeqCst);
            if self.loses == Loses::TheAnswer {
                self.now().call(command, peer).await.expect("it starts");
            }
            return Err(refused(session::NOT_ANSWERED));
        }
        self.now().call(command, peer).await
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
                listed: Arc::default(),
                sent: Arc::default(),
            },
        }
    }

    fn window(&self) -> Arc<Connection> {
        let window = in_memory_with_a_runner(
            Hosting::running_with(ComposesNothing, StandIns::default()),
            self.runner.clone(),
            &self.runtime,
        );
        window.runners_in(self.config.path().to_path_buf());
        window
    }

    /// Starts a chat there from `window`, whose answer is lost.
    fn starts_a_chat(&self, window: &Arc<Connection>) -> HostedSessions {
        let sessions = HostedSessions::on_a_runner(window.to_a_pool(POOL), &self.root);
        let chat = Opening {
            run: Some(purlis_core::reopen::mint()),
            ..a_shell("true")
        };
        sessions
            .open(Some(12), &chat, &|_| {})
            .expect_err("its answer is lost");
        sessions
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
    assert!(window.untrusts(POOL));
}

/// The runner's host was started again since: it holds no such chat, and that says nothing.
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

/// A runner not updated yet lists the chat with its sandbox, which says as much.
#[test]
fn a_lost_start_an_older_runner_lists_in_the_sandbox_leaves_its_pool_trusted() {
    let mut lost = Lost::on(landlock(), Loses::TheAnswer);
    lost.runner.older = true;
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    lost.is_checked();
    assert_eq!(lost.standing(), None);
}

/// One it does not list may have run and been closed, or may still come.
#[test]
fn a_lost_start_an_older_runner_does_not_list_leaves_its_pool_untrusted() {
    let mut lost = Lost::on(landlock(), Loses::TheStart);
    lost.runner.older = true;
    let window = lost.window();
    let _sessions = lost.starts_a_chat(&window);
    // Asked twice: what the first answer came to is settled by then.
    until("the runner is asked", || {
        lost.runner.listed.load(Ordering::SeqCst) > 1
    });
    assert!(matches!(lost.standing(), Some(Standing::Checking(_))));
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
    let start = runnertaint::LostStart::now(run, project, elsewhere, 12, None);
    runnertaint::mark_lost_start(lost.config.path(), POOL, &start).unwrap();

    let window = lost.window();
    let sessions = HostedSessions::on_a_runner(window.to_a_pool(POOL), &lost.root);
    sessions.hold().expect("this clone is held there");
    let pool = window.to_a_pool(POOL);
    assert_eq!(pool.lost_starts_in(&lost.root), Some(Vec::new()));
    assert_eq!(pool.lost_starts_in(elsewhere), Some(vec![start.clone()]));
    assert_eq!(lost.standing(), Some(Standing::Checking(start)));
}
