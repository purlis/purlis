// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::Path;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use super::*;

#[test]
fn the_window_starts_its_own_binary_as_its_session_host_holding_its_input() {
    let command = command(Path::new(
        "/Applications/purlis.app/Contents/MacOS/purlis-app",
    ));
    assert_eq!(
        command.get_program(),
        "/Applications/purlis.app/Contents/MacOS/purlis-app"
    );
    let args: Vec<_> = command.get_args().collect();
    assert_eq!(args, ["purlis-serve-for-the-window"]);
}

#[test]
fn a_host_that_found_another_serving_leaves_the_window_to_reattach_to_that_one() {
    assert_eq!(not_ready(Some(3)), NotReady::AnotherServes);
    for code in [None, Some(0), Some(1)] {
        assert_eq!(
            not_ready(code),
            NotReady::Gone("the session host ended before it was ready"),
            "{code:?}"
        );
    }
}

// ----- the supervisor and its breaker (#2007) ---------------------------------------------

/// A host that ends at once, as one that crashes on its way up does, writing a line to its
/// log and a line to `started` each time it is started.
fn a_host_that_crashes_as_it_starts(
    started: &Path,
) -> impl Fn() -> Result<Command, String> + Send + Sync + use<> {
    let started = started.to_path_buf();
    move || {
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("echo once >> \"$1\"; echo 'purlisd: it went wrong' >&2; exit 1")
            .arg("sh")
            .arg(&started)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok(command)
    }
}

/// A place of a host's own, in `home`.
fn a_place(home: &Path) -> purlis_host::Place {
    let run = home.join("run");
    std::fs::create_dir_all(&run).unwrap();
    std::fs::set_permissions(&run, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    purlis_host::Place::at(run.join("purlisd.sock"), home.join("credentials"))
}

fn starts_in(started: &Path) -> usize {
    std::fs::read_to_string(started)
        .map(|said| said.lines().count())
        .unwrap_or(0)
}

fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + Duration::from_secs(20);
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(Duration::from_millis(20));
    }
}

#[test]
fn a_host_that_keeps_ending_is_started_again_until_three_exits_trip_the_breaker() {
    let home = tempfile::tempdir().unwrap();
    let started = home.path().join("started");
    let host = SessionHost::default();
    let failing = host.failing();

    host.start_at(
        a_place(home.path()),
        a_host_that_crashes_as_it_starts(&started),
    );

    until("the breaker trips", || failing.now().is_some());
    assert_eq!(
        starts_in(&started),
        breaker::EXITS,
        "started once more after each exit"
    );
    let said = failing.now().unwrap();
    assert_eq!((said.exits, said.within_minutes), (3, 5));
    assert!(
        said.said
            .iter()
            .any(|line| line == "purlisd: it went wrong"),
        "{:?}",
        said.said
    );
    let refused = host
        .connection()
        .wait(Duration::ZERO)
        .err()
        .unwrap_or_default();
    assert!(refused.contains("stopped starting it again"), "{refused}");
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(
        starts_in(&started),
        breaker::EXITS,
        "started after the breaker tripped"
    );
    host.end();
}

#[test]
fn try_again_starts_a_failing_host_once_more_with_the_count_started_over() {
    let home = tempfile::tempdir().unwrap();
    let started = home.path().join("started");
    let host = SessionHost::default();
    let failing = host.failing();
    host.start_at(
        a_place(home.path()),
        a_host_that_crashes_as_it_starts(&started),
    );
    until("the breaker trips", || failing.now().is_some());

    failing.try_again().expect("tried again");

    until("it trips again", || {
        starts_in(&started) == 2 * breaker::EXITS && failing.now().is_some()
    });
    host.end();
}

#[test]
fn a_host_the_window_ends_is_never_started_again() {
    let home = tempfile::tempdir().unwrap();
    let started = home.path().join("started");
    let host = SessionHost::default();
    host.end();

    host.start_at(
        a_place(home.path()),
        a_host_that_crashes_as_it_starts(&started),
    );
    std::thread::sleep(Duration::from_millis(500));

    assert_eq!(starts_in(&started), 0);
}

/// A host that finds another serving leaves the window to reattach to that one (#2006), never
/// to be started again while its link holds. One that cannot be reached counts as an
/// unexpected end, so a host that is never reached trips the breaker rather than looping.
#[test]
fn a_host_that_found_another_serving_is_reattached_to_and_one_never_reached_trips_the_breaker() {
    let home = tempfile::tempdir().unwrap();
    let started = home.path().join("started");
    let host = SessionHost::default();
    let failing = host.failing();
    let another_serves = {
        let started = started.clone();
        move || {
            let mut command = Command::new("/bin/sh");
            command
                .arg("-c")
                .arg("echo once >> \"$1\"; exit 3")
                .arg("sh")
                .arg(&started)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            Ok(command)
        }
    };

    host.start_at(a_place(home.path()), another_serves);
    until("the breaker trips", || failing.now().is_some());

    assert_eq!(starts_in(&started), breaker::EXITS);
    host.end();
}

#[test]
fn a_host_started_as_the_window_ends_it_is_ended_and_not_left_running() {
    // The window's end lands after the supervisor looked and before the host it is starting is
    // held: the end finds nothing to end, so the start must end it.
    let home = tempfile::tempdir().unwrap();
    let pids = home.path().join("pids");
    let host = SessionHost::default();
    let ender = host.ender();
    let starts = {
        let pids = pids.clone();
        move || {
            ender();
            let mut command = Command::new("/bin/sh");
            command
                .arg("-c")
                .arg("echo $$ >> \"$1\"; echo ready; exec cat")
                .arg("sh")
                .arg(&pids)
                .stdin(Stdio::piped())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped());
            Ok(command)
        }
    };

    host.start_at(a_place(home.path()), starts);

    until("the host is started", || starts_in(&pids) == 1);
    let pid: u32 = std::fs::read_to_string(&pids)
        .unwrap()
        .trim()
        .parse()
        .unwrap();
    until("the host it started is ended", || {
        !purlis_core::process::alive(pid)
    });
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(
        starts_in(&pids),
        1,
        "started again after the window ended it"
    );
}

// ----- the service manager runs the host (FD-17, #655) ------------------------------------

/// A service manager that runs nothing: what the window asked of it, and whether its own limit
/// tripped.
#[derive(Default)]
struct AManager {
    asked: Mutex<Vec<&'static str>>,
    tripped: std::sync::atomic::AtomicBool,
    /// Install fails.
    refuses: bool,
}

impl AManager {
    /// A manager whose install fails, as launchd's does with purlis's background item
    /// switched off in System Settings.
    fn refusing() -> AManager {
        AManager {
            refuses: true,
            ..AManager::default()
        }
    }

    fn asked(&self) -> Vec<&'static str> {
        self.asked.lock().unwrap().clone()
    }

    fn ask(&self, what: &'static str) -> Result<(), String> {
        self.asked.lock().unwrap().push(what);
        Ok(())
    }
}

impl purlis_core::loginitem::Manager for AManager {
    fn install(&self) -> Result<(), String> {
        self.ask("install")?;
        if self.refuses {
            return Err("`launchctl bootstrap gui/501 …` failed: Input/output error".into());
        }
        Ok(())
    }
    fn start(&self) -> Result<(), String> {
        self.ask("start")
    }
    fn hold(&self) -> Result<(), String> {
        self.ask("hold")
    }
    fn tripped(&self) -> bool {
        self.tripped.load(std::sync::atomic::Ordering::SeqCst)
    }
    fn try_again(&self) -> Result<(), String> {
        self.ask("try again")
    }
    fn remove(&self) -> Result<(), String> {
        self.ask("remove")
    }
}

/// The window's own start of a host, which a test of the manager's host never reaches.
fn a_host_the_window_must_not_start() -> impl Fn() -> Result<Command, String> + Send + Sync + use<>
{
    || Err("the window started a host of its own".into())
}

/// How long the window waits for a manager's host to answer, here: none ever does.
const NEVER_ANSWERS_WITHIN: Duration = Duration::from_millis(50);

#[test]
fn a_host_the_service_manager_runs_is_started_by_the_manager_and_never_by_the_window() {
    let home = tempfile::tempdir().unwrap();
    let manager = Arc::new(AManager::default());
    let host = SessionHost::default();
    let failing = host.failing();

    host.start_managed_at(
        a_place(home.path()),
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        None,
        NEVER_ANSWERS_WITHIN,
        a_host_the_window_must_not_start(),
    );

    until("the window's breaker trips", || failing.now().is_some());
    assert_eq!(
        failing.now().unwrap().stopped_by,
        crate::hostfailing::StoppedBy::Purlis
    );
    assert!(host.is_managed());
    assert!(
        host.held.lock().unwrap().is_none(),
        "the window started no host"
    );
    assert_eq!(
        manager.asked(),
        [
            "install", "start", "install", "start", "install", "start", "hold"
        ],
        "asked to start it after each end, and to stop once three tripped the breaker"
    );
    host.end();
}

#[test]
fn a_service_managers_own_tripped_limit_raises_the_failing_notice_at_once() {
    let home = tempfile::tempdir().unwrap();
    let manager = Arc::new(AManager::default());
    manager
        .tripped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let host = SessionHost::default();
    let failing = host.failing();

    host.start_managed_at(
        a_place(home.path()),
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        None,
        NEVER_ANSWERS_WITHIN,
        a_host_the_window_must_not_start(),
    );

    until("the notice is raised", || failing.now().is_some());
    assert_eq!(manager.asked(), ["install", "start", "hold"]);
    let said = failing.now().unwrap();
    assert_eq!((said.exits, said.within_minutes), (3, 5));
    assert_eq!(
        said.stopped_by,
        crate::hostfailing::StoppedBy::System,
        "the Notice says the system stopped starting it, not purlis"
    );
    host.end();
}

#[test]
fn try_again_lets_the_manager_go_of_its_hold_and_starts_the_host_once_more() {
    let home = tempfile::tempdir().unwrap();
    let manager = Arc::new(AManager::default());
    manager
        .tripped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let host = SessionHost::default();
    let failing = host.failing();
    host.start_managed_at(
        a_place(home.path()),
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        None,
        NEVER_ANSWERS_WITHIN,
        a_host_the_window_must_not_start(),
    );
    until("the notice is raised", || failing.now().is_some());

    failing.try_again().expect("tried again");

    until("it is started once more", || {
        manager
            .asked()
            .iter()
            .filter(|asked| **asked == "start")
            .count()
            == 2
    });
    assert!(manager.asked().contains(&"try again"));
    host.end();
}

#[test]
fn the_failing_notice_shows_the_last_lines_the_managers_host_wrote_to_its_log() {
    let home = tempfile::tempdir().unwrap();
    let log = home.path().join("session-host.log");
    let lines: Vec<String> = (0..30).map(|n| format!("purlisd: line {n}")).collect();
    std::fs::write(&log, lines.join("\n") + "\n").unwrap();
    let manager = Arc::new(AManager::default());
    manager
        .tripped
        .store(true, std::sync::atomic::Ordering::SeqCst);
    let host = SessionHost::default();
    let failing = host.failing();

    host.start_managed_at(
        a_place(home.path()),
        manager as Arc<dyn purlis_core::loginitem::Manager>,
        Some(log),
        NEVER_ANSWERS_WITHIN,
        a_host_the_window_must_not_start(),
    );

    until("the notice is raised", || failing.now().is_some());
    assert_eq!(failing.now().unwrap().said, lines[10..].to_vec());
    host.end();
}

#[test]
fn a_host_the_window_ends_is_never_asked_of_its_manager_again() {
    let home = tempfile::tempdir().unwrap();
    let manager = Arc::new(AManager::default());
    let host = SessionHost::default();
    host.end();

    host.start_managed_at(
        a_place(home.path()),
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        None,
        NEVER_ANSWERS_WITHIN,
        a_host_the_window_must_not_start(),
    );
    std::thread::sleep(Duration::from_millis(300));

    assert_eq!(manager.asked(), Vec::<&str>::new());
}

#[test]
fn the_login_items_are_kept_while_something_keeps_the_host_and_forgotten_once_nothing_does() {
    let manager = Arc::new(AManager::default());
    let host = SessionHost::default();
    host.with_manager(
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        false,
    );
    assert!(!host.is_managed(), "the window runs the host this launch");

    host.keep_login_items();
    host.forget_login_items();

    assert_eq!(manager.asked(), ["install", "remove"]);
}

#[test]
fn a_manager_that_cannot_run_the_host_hands_it_back_to_the_window_and_the_window_says_why() {
    let home = tempfile::tempdir().unwrap();
    let started = home.path().join("started");
    let manager = Arc::new(AManager::refusing());
    let host = SessionHost::default();
    let failing = host.failing();

    host.start_managed_at(
        a_place(home.path()),
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        None,
        NEVER_ANSWERS_WITHIN,
        a_host_that_crashes_as_it_starts(&started),
    );

    until("the window starts a host of its own", || {
        starts_in(&started) > 0
    });
    assert!(!host.is_managed(), "the window supervises its host now");
    let why = failing
        .not_in_the_background()
        .expect("the window says why the host is not run in the background");
    assert!(why.why.contains("Input/output error"), "{why:?}");
    until("the window's own breaker trips", || failing.now().is_some());
    assert_eq!(
        manager.asked(),
        ["install"],
        "asked once, never in a loop into the breaker"
    );
    host.end();
}

#[test]
fn a_managed_host_the_quit_never_reached_is_held_by_its_manager() {
    let home = tempfile::tempdir().unwrap();
    let manager = Arc::new(AManager::default());
    let host = SessionHost::default();
    host.start_managed_at(
        a_place(home.path()),
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        None,
        Duration::from_secs(60),
        a_host_the_window_must_not_start(),
    );
    until("the manager is asked to start it", || {
        manager.asked().contains(&"start")
    });

    host.end();

    assert_eq!(
        manager.asked(),
        ["install", "start", "hold"],
        "with no link to tell it to quit, its manager stops it, so no chat outlives the quit"
    );
}

// ----- a window and a host of two builds (#10478, ADR 0068 §2) ----------------------------

use purlis_host::standin::StandIns;
use purlis_session_protocol::session::{Client, ProgramKind, StartProgram};

const PROJECT: &str = "01J9PRJCT00000000000000000";

fn a_build(version: &str) -> Build {
    Build::of(version, Some("2fd6bb42533c1ad9c36aa90ab29b34dabb0ed9b5"))
}

/// Runs each chat as a stand-in, whatever it is given.
struct Echo;

impl purlis_host::Compose for Echo {
    fn compose(
        &self,
        starting: &purlis_host::ToCompose<'_>,
    ) -> Result<purlis_core::session::Spec, String> {
        Ok(purlis_core::session::Spec::new("/bin/echo", starting.size))
    }
}

/// A session host an earlier window left serving at a place, in this process: the real one, of
/// the build it is given, its programs stand-ins.
struct AnEarlierHost {
    runs: StandIns,
    serving: std::thread::JoinHandle<()>,
    _stop: tokio::sync::oneshot::Sender<()>,
}

impl AnEarlierHost {
    /// One of `build`, or, with none, one too old to say its build.
    fn serving(place: &purlis_host::Place, build: Option<Build>) -> AnEarlierHost {
        let runs = StandIns::default();
        let hosting = purlis_host::Hosting::running_with(Echo, runs.clone());
        let hosting = match build {
            Some(build) => hosting.built_as(build).making_way(),
            None => hosting,
        };
        let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
        let (ready, is_ready) = std::sync::mpsc::channel();
        let place = place.clone();
        let serving = std::thread::spawn(move || {
            a_runtime().block_on(async move {
                let served = purlis_host::serve(
                    &place,
                    None,
                    hosting,
                    move || {
                        let _ = ready.send(());
                    },
                    async move {
                        let _ = stopped.await;
                    },
                )
                .await;
                served.expect("it served");
            });
        });
        is_ready
            .recv_timeout(Duration::from_secs(20))
            .expect("the earlier host serves");
        AnEarlierHost {
            runs,
            serving,
            _stop: stop,
        }
    }

    /// Starts a chat in it as its own window did, which is gone once this returns.
    fn runs_a_chat(&self, place: &purlis_host::Place, project: &Path) {
        a_runtime().block_on(async {
            let credential = Credential::read(&place.credentials, Scope::LocalUi).unwrap();
            let stream = tokio::net::UnixStream::connect(&place.socket)
                .await
                .unwrap();
            let link = link::connect(stream, session::speaks(), Scope::LocalUi, &credential)
                .await
                .unwrap();
            let (window, _views, _events) = Client::new(link);
            window
                .hold_project(PROJECT, project.to_str().unwrap())
                .await
                .unwrap();
            window
                .start_program(StartProgram::of(PROJECT, ProgramKind::Harness))
                .await
                .unwrap();
        });
    }
}

fn a_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap()
}

/// What the window starts as its host: one that says, as the real one does, that another
/// already serves (exit code 3), for as long as `socket` is answered, and once nothing answers
/// there, one that crashes. Each start writes a line to `started`.
fn another_serves(
    started: &Path,
    socket: &Path,
) -> impl Fn() -> Result<Command, String> + Send + Sync + use<> {
    let (started, socket) = (started.to_path_buf(), socket.to_path_buf());
    move || {
        let code = if purlis_host::answers(&socket) {
            "3"
        } else {
            "1"
        };
        let mut command = Command::new("/bin/sh");
        command
            .arg("-c")
            .arg("echo $2 >> \"$1\"; exit $2")
            .arg("sh")
            .arg(&started)
            .arg(code)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        Ok(command)
    }
}

/// The window's link to the earlier host, once it goes on with it.
fn linked_to(host: &SessionHost) -> Arc<HostLink> {
    host.connection()
        .wait(Duration::from_secs(20))
        .expect("the window goes on with the earlier host")
}

#[test]
fn an_idle_host_of_another_build_makes_way_for_one_the_window_starts() {
    let home = tempfile::tempdir().unwrap();
    let place = a_place(home.path());
    let started = home.path().join("started");
    let earlier = AnEarlierHost::serving(&place, Some(a_build("0.5.2")));
    let host = SessionHost::of_build(a_build("0.5.3"));
    let failing = host.failing();

    host.start_at(place.clone(), another_serves(&started, &place.socket));

    until("the earlier host stops", || earlier.serving.is_finished());
    until("the window's own starts are given up on", || {
        failing.now().is_some()
    });
    let codes = std::fs::read_to_string(&started).unwrap();
    assert_eq!(
        codes.lines().collect::<Vec<_>>(),
        ["3", "1", "1", "1"],
        "a host of the window's own was started in its place, and making way counted as no crash"
    );
    assert_eq!(failing.another_build(), None, "nothing to say of it");
    host.end();
}

#[test]
fn a_host_of_another_build_with_a_chat_in_it_is_gone_on_with_and_the_window_says_so() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let place = a_place(home.path());
    let started = home.path().join("started");
    let earlier = AnEarlierHost::serving(&place, Some(a_build("0.5.2")));
    earlier.runs_a_chat(&place, project.path());
    let host = SessionHost::of_build(a_build("0.5.3"));

    host.start_at(place.clone(), another_serves(&started, &place.socket));

    let link = linked_to(&host);
    assert_eq!(link.build(), Some(&a_build("0.5.2")));
    assert_eq!(
        host.failing().another_build(),
        Some(crate::hostfailing::AnotherBuild {
            window: "0.5.3 (2fd6bb4253)".into(),
            host: Some("0.5.2 (2fd6bb4253)".into()),
        })
    );
    assert!(!earlier.runs.last().seen().stopped, "its chat runs on");
    assert!(!earlier.serving.is_finished());
    assert_eq!(starts_in(&started), 1);
    host.end();
}

#[test]
fn a_host_too_old_to_say_its_build_is_gone_on_with_and_told_apart_when_it_is_needed() {
    let home = tempfile::tempdir().unwrap();
    let project = tempfile::tempdir().unwrap();
    let place = a_place(home.path());
    let started = home.path().join("started");
    let earlier = AnEarlierHost::serving(&place, None);
    earlier.runs_a_chat(&place, project.path());
    let host = SessionHost::of_build(a_build("0.5.3"));

    host.start_at(place.clone(), another_serves(&started, &place.socket));

    assert_eq!(linked_to(&host).build(), None);
    assert_eq!(
        host.failing().another_build(),
        Some(crate::hostfailing::AnotherBuild {
            window: "0.5.3 (2fd6bb4253)".into(),
            host: None,
        })
    );
    assert!(!earlier.runs.last().seen().stopped, "its chat runs on");
    host.end();
}

#[test]
fn a_host_of_the_windows_own_build_is_gone_on_with_and_nothing_is_said() {
    let home = tempfile::tempdir().unwrap();
    let place = a_place(home.path());
    let started = home.path().join("started");
    let earlier = AnEarlierHost::serving(&place, Some(a_build("0.5.3")));
    let host = SessionHost::of_build(a_build("0.5.3"));

    host.start_at(place.clone(), another_serves(&started, &place.socket));

    assert_eq!(linked_to(&host).build(), Some(&a_build("0.5.3")));
    assert_eq!(host.failing().another_build(), None);
    assert!(!earlier.serving.is_finished(), "never asked to make way");
    host.end();
}

#[test]
fn an_idle_host_the_service_manager_runs_makes_way_and_its_manager_starts_the_next() {
    let home = tempfile::tempdir().unwrap();
    let place = a_place(home.path());
    let earlier = AnEarlierHost::serving(&place, Some(a_build("0.5.2")));
    let manager = Arc::new(AManager::default());
    let host = SessionHost::of_build(a_build("0.5.3"));
    let failing = host.failing();

    host.start_managed_at(
        place,
        Arc::clone(&manager) as Arc<dyn purlis_core::loginitem::Manager>,
        None,
        NEVER_ANSWERS_WITHIN,
        a_host_the_window_must_not_start(),
    );

    until("the earlier host stops", || earlier.serving.is_finished());
    until("the window's breaker trips", || failing.now().is_some());
    assert_eq!(
        manager.asked(),
        [
            "install", "start", "install", "start", "install", "start", "install", "start", "hold"
        ],
        "started once for the host that made way, and then until three that never answer trip \
         the breaker"
    );
    host.end();
}
