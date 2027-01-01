// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The window's side of a chat in the session host, over an in-memory link to a real host whose
//! programs are stand-ins, so none of this needs a terminal: what the window hands the host for
//! a start, and how it draws, drives, hears the end of and closes what the host runs. The same
//! over real terminals is the behaviour suite (`crate::behaviour`), on CI.

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use purlis_core::engine::Size;
use purlis_host::standin::{Savers, StandIns};
use purlis_host::{ComposesNothing, Hosting};
use purlis_session_protocol::session::{self, Exit};

use super::*;

#[cfg(unix)]
mod browsers_back;
#[cfg(unix)]
mod draining;
#[cfg(unix)]
mod lost_starts;
mod makingroom;
mod movingcode;
mod pooldisk;
mod prompts;
mod upgrading;

/// The window's connection to the host `hosting` serves as, over in-memory links, run on
/// `runtime`: its own link, ready, and one more opened for each project root, as the window's
/// are over the host's socket.
pub(crate) fn in_memory<H: session::Host + Clone>(
    hosting: H,
    runtime: &tokio::runtime::Runtime,
) -> (Arc<Connection>, Arc<HostLink>) {
    let link = Arc::new(
        runtime
            .block_on(a_link_to(hosting.clone(), || {}))
            .expect("the window speaks to the host"),
    );
    let handle = runtime.handle().clone();
    let dial: Dial = Arc::new(move |within, naming| {
        open_within(&handle, within, a_named_link_to(hosting.clone(), naming))
    });
    let connection = Arc::new(Connection::default());
    connection.ready(Arc::clone(&link), dial);
    (connection, link)
}

/// **[`in_memory`], through a host that answers as `speaks`, on a runtime the test does not own**
/// (#9344): the window's own link and each project link it dials, a relay of an older version
/// among them, each project link made through `made` before the window holds it. `runtime` may
/// be a test's own, its clock paused, whose links this opens from a blocking thread.
pub(crate) fn in_memory_through<H: session::Host + Clone>(
    hosting: H,
    speaks: purlis_session_protocol::version::Speaks,
    made: impl Fn(HostLink) -> HostLink + Send + Sync + 'static,
    pool: Option<&'static str>,
    runtime: &tokio::runtime::Handle,
) -> Arc<Connection> {
    let link = Arc::new(
        runtime
            .block_on({
                let (hosting, speaks) = (hosting.clone(), speaks.clone());
                async move {
                    let client = a_bare_link_answered_as(hosting, speaks).await?;
                    HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
                }
            })
            .expect("the window speaks to the host")
            .reaching(pool),
    );
    let handle = runtime.clone();
    let made = Arc::new(made);
    let dial: Dial = Arc::new(move |within, naming| {
        let (hosting, speaks, made) = (hosting.clone(), speaks.clone(), Arc::clone(&made));
        open_within(&handle, within, async move {
            let client = a_bare_link_answered_as(hosting, speaks).await?;
            let link =
                HostLink::over_named(client, tokio::runtime::Handle::current(), || {}, naming)
                    .await?;
            Ok(made(link.reaching(pool)))
        })
    });
    let connection = Arc::new(Connection::default());
    connection.ready(link, dial);
    connection
}

/// The link [`in_memory_through`] speaks over: the window speaking this build's versions, the
/// host answering as `speaks`.
async fn a_bare_link_answered_as<H: session::Host>(
    hosting: H,
    speaks: purlis_session_protocol::version::Speaks,
) -> Result<Link, String> {
    let (windows_end, hosts_end) = tokio::io::duplex(1 << 20);
    a_bare_link_speaking(
        windows_end,
        hosts_end,
        hosting,
        || {},
        session::speaks(),
        speaks,
    )
    .await
}

/// [`in_memory`], whose links to a pool's runner reach `runner` (#2050): as a window whose host
/// relays them, seen apart from the relay, which `purlis-host`'s tests hold to its rules.
pub(crate) fn in_memory_with_a_runner<H: session::Host + Clone, R: session::Host + Clone>(
    hosting: H,
    runner: R,
    runtime: &tokio::runtime::Runtime,
) -> Arc<Connection> {
    let link = Arc::new(
        runtime
            .block_on(a_link_to(hosting.clone(), || {}))
            .expect("the window speaks to the host"),
    );
    let handle = runtime.handle().clone();
    let dial: Dial = Arc::new({
        let handle = handle.clone();
        move |within, naming| open_within(&handle, within, a_named_link_to(hosting.clone(), naming))
    });
    let relayed: RelayedDial = Arc::new(move |within, naming, _pool: &str| {
        open_within(&handle, within, a_named_link_to(runner.clone(), naming))
    });
    let connection = Arc::new(Connection::default());
    connection.ready_relaying(link, dial, relayed);
    connection
}

/// **Removing a pool ends the window's links to its runner**: each chat on them is told, the host
/// sees the link close, a pool of another name keeps its own, and the next link is dialled anew.
#[test]
fn removing_a_pool_ends_its_links_and_the_next_is_dialled_anew() {
    let runtime = a_runtime();
    let hosting = Hosting::running_with(ComposesNothing, StandIns::default());
    let window = Arc::new(
        runtime
            .block_on(a_link_to(hosting.clone(), || {}))
            .expect("the window speaks to the host"),
    );
    let handle = runtime.handle().clone();
    let dial: Dial = Arc::new({
        let (handle, hosting) = (handle.clone(), hosting.clone());
        move |within, naming| open_within(&handle, within, a_named_link_to(hosting.clone(), naming))
    });
    let dials = Arc::new(Mutex::new(Vec::<String>::new()));
    let closed = Arc::new(Mutex::new(Vec::<String>::new()));
    let relayed: RelayedDial = Arc::new({
        let (dials, closed) = (Arc::clone(&dials), Arc::clone(&closed));
        move |within, _naming, pool: &str| {
            dials.lock().unwrap().push(pool.to_owned());
            let (hosting, closed, pool) = (hosting.clone(), Arc::clone(&closed), pool.to_owned());
            open_within(&handle, within, async move {
                let link =
                    a_bare_link_to(hosting, move || closed.lock().unwrap().push(pool)).await?;
                HostLink::over(link, tokio::runtime::Handle::current(), || {}).await
            })
        }
    });
    let connection = Arc::new(Connection::default());
    connection.ready_relaying(window, dial, relayed);
    let (builds, other) = (
        connection.to_a_pool("builds"),
        connection.to_a_pool("other"),
    );
    let root = Path::new("/planes/a");
    let link = builds.of_project(root, Duration::from_secs(5)).unwrap();
    let kept = other.of_project(root, Duration::from_secs(5)).unwrap();
    let (told, heard) = std::sync::mpsc::channel();
    link.when_it_ends(
        "chat",
        Box::new(move |ending| {
            let _ = told.send(matches!(ending, Ending::WithTheHost));
        }),
    );

    connection.pool_removed("builds", false);

    assert_eq!(
        heard.recv_timeout(Duration::from_secs(5)),
        Ok(true),
        "the chat is told it ended with its host"
    );
    assert!(
        builds.of_project(root, Duration::ZERO).is_err(),
        "the window holds no link to its runner"
    );
    // What a chat's tab holds does not keep it open: the host sees it close while `link` is held.
    let deadline = Instant::now() + Duration::from_secs(5);
    while closed.lock().unwrap().is_empty() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(*closed.lock().unwrap(), ["builds"], "the host saw it close");
    assert!(
        link.call(session::Command::List).is_err(),
        "nothing more goes"
    );
    assert!(
        Arc::ptr_eq(&kept, &other.of_project(root, Duration::ZERO).unwrap()),
        "another pool's stays"
    );
    builds.of_project(root, Duration::from_secs(5)).unwrap();
    assert_eq!(*dials.lock().unwrap(), ["builds", "other", "builds"]);
}

/// **A link only the window's connection holds is told too**: its end is not undone as it is let
/// go of.
#[test]
fn a_chat_on_a_link_nothing_else_holds_is_told_as_its_pool_is_removed() {
    let runtime = a_runtime();
    let connection = in_memory_with_a_runner(
        Hosting::running_with(ComposesNothing, StandIns::default()),
        Hosting::running_with(ComposesNothing, StandIns::default()),
        &runtime,
    );
    let builds = connection.to_a_pool("builds");
    let root = Path::new("/planes/a");
    let (told, heard) = std::sync::mpsc::channel();
    let link = builds.of_project(root, Duration::from_secs(5)).unwrap();
    link.when_it_ends(
        "chat",
        Box::new(move |ending| {
            let _ = told.send(matches!(ending, Ending::WithTheHost));
        }),
    );
    drop(link);
    connection.pool_removed("builds", false);
    assert_eq!(heard.recv_timeout(Duration::from_secs(5)), Ok(true));
}

/// **A pool removed takes what the window held against its name**: one added under it is new.
#[test]
fn a_pool_removed_is_no_longer_held_untrusted_by_its_name() {
    let window = Arc::new(Connection::default());
    let pool = window.to_a_pool("builds");
    let _ = pool.ran_unsandboxed(&not_said());
    assert!(window.untrusts("builds"));
    window.pool_removed("builds", false);
    assert!(!window.untrusts("builds"));
}

/// **A link dialled across its pool's removal is not kept.**
#[test]
fn a_link_dialled_while_its_pool_is_removed_is_not_kept() {
    let runtime = a_runtime();
    let hosting = Hosting::running_with(ComposesNothing, StandIns::default());
    let window = Arc::new(
        runtime
            .block_on(a_link_to(hosting.clone(), || {}))
            .expect("the window speaks to the host"),
    );
    let handle = runtime.handle().clone();
    let dial: Dial = Arc::new({
        let (handle, hosting) = (handle.clone(), hosting.clone());
        move |within, naming| open_within(&handle, within, a_named_link_to(hosting.clone(), naming))
    });
    let connection = Arc::new(Connection::default());
    let removing = Arc::downgrade(&connection);
    let relayed: RelayedDial = Arc::new(move |within, naming, pool: &str| {
        removing.upgrade().unwrap().pool_removed(pool, false);
        open_within(&handle, within, a_named_link_to(hosting.clone(), naming))
    });
    connection.ready_relaying(window, dial, relayed);
    let builds = connection.to_a_pool("builds");
    let root = Path::new("/planes/a");
    let refused = builds
        .of_project(root, Duration::from_secs(5))
        .err()
        .unwrap();
    assert!(refused.contains("was removed"), "{refused}");
    assert!(builds.of_project(root, Duration::ZERO).is_err());
}

/// A `local-ui` link to `hosting` over an in-memory stream; `closed` is called once the host's
/// end of it ends.
async fn a_link_to<H: session::Host>(
    hosting: H,
    closed: impl FnOnce() + Send + 'static,
) -> Result<HostLink, String> {
    let client = a_bare_link_to(hosting, closed).await?;
    HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
}

/// [`a_link_to`], the window naming itself on it first by `naming` (#2623), as the window's
/// binary dials each project root's link.
async fn a_named_link_to<H: session::Host>(
    hosting: H,
    naming: Option<purlis_session_protocol::browsing::Secret>,
) -> Result<HostLink, String> {
    let client = a_bare_link_to(hosting, || {}).await?;
    HostLink::over_named(client, tokio::runtime::Handle::current(), || {}, naming).await
}

/// The link [`a_link_to`] speaks over, bare: for a test that speaks the protocol itself.
pub(crate) async fn a_bare_link_to<H: session::Host>(
    hosting: H,
    closed: impl FnOnce() + Send + 'static,
) -> Result<Link, String> {
    let (a, b) = tokio::io::duplex(1 << 20);
    a_bare_link_over_then(a, b, hosting, closed).await
}

/// [`a_bare_link_to`], the window speaking over `windows_end` and the host over `hosts_end`:
/// two ends a test joins as it likes, a line it can cut among them.
pub(crate) async fn a_bare_link_over<H: session::Host>(
    windows_end: tokio::io::DuplexStream,
    hosts_end: tokio::io::DuplexStream,
    hosting: H,
) -> Result<Link, String> {
    a_bare_link_over_then(windows_end, hosts_end, hosting, || {}).await
}

async fn a_bare_link_over_then<H: session::Host>(
    windows_end: tokio::io::DuplexStream,
    hosts_end: tokio::io::DuplexStream,
    hosting: H,
    closed: impl FnOnce() + Send + 'static,
) -> Result<Link, String> {
    a_bare_link_speaking(
        windows_end,
        hosts_end,
        hosting,
        closed,
        session::speaks(),
        session::speaks(),
    )
    .await
}

/// [`a_bare_link_over_then`], the window speaking `speaks` and the host answering as `answers`:
/// an older window's link, or one to an older host.
async fn a_bare_link_speaking<H: session::Host>(
    windows_end: tokio::io::DuplexStream,
    hosts_end: tokio::io::DuplexStream,
    hosting: H,
    closed: impl FnOnce() + Send + 'static,
    speaks: purlis_session_protocol::version::Speaks,
    answers: purlis_session_protocol::version::Speaks,
) -> Result<Link, String> {
    use purlis_session_protocol::auth::{Credentials, Scope};
    use purlis_session_protocol::link;

    static HELD: std::sync::LazyLock<Credentials> =
        std::sync::LazyLock::new(|| Credentials::mint().expect("credentials"));

    let (client, served) = tokio::join!(
        link::connect(windows_end, speaks, Scope::LocalUi, HELD.of(Scope::LocalUi)),
        link::serve_any(hosts_end, answers, &HELD)
    );
    let served = served.map_err(|why| why.to_string())?;
    tokio::spawn(async move {
        let _ = session::serve(served, hosting, None).await;
        closed();
    });
    client.map_err(|why| why.to_string())
}

const SIZE: Size = Size {
    columns: 100,
    rows: 30,
};
const PATIENCE: Duration = Duration::from_secs(10);

struct Hosted {
    sessions: HostedSessions,
    link: Arc<HostLink>,
    runs: StandIns,
    savers: Savers,
    root: std::path::PathBuf,
    _dir: tempfile::TempDir,
    _runtime: tokio::runtime::Runtime,
}

fn a_project() -> (tempfile::TempDir, std::path::PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    (dir, root)
}

/// A project's chats in a session host whose programs are stand-ins, over an in-memory link.
fn hosted() -> Hosted {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    hosted_on(runtime)
}

/// [`hosted`], its link run on `runtime`.
fn hosted_on(runtime: tokio::runtime::Runtime) -> Hosted {
    let runs = StandIns::default();
    let savers = Savers::default();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    )
    .saving_with(savers.clone());
    let (connection, link) = in_memory(hosting, &runtime);
    let (dir, root) = a_project();
    Hosted {
        sessions: HostedSessions::new(connection, &root),
        link,
        runs,
        savers,
        root,
        _dir: dir,
        _runtime: runtime,
    }
}

fn a_shell(script: &str) -> Opening {
    Opening {
        program: Some("/bin/sh".to_owned()),
        args: vec!["-c".to_owned(), script.to_owned()],
        cwd: Some("/tmp".to_owned()),
        size: SIZE,
        env: vec![("PURLIS_ROOT".to_owned(), "/home/me/project".to_owned())],
        ..Opening::default()
    }
}

fn value(spec: &purlis_core::session::Spec, name: &str) -> Option<String> {
    spec.env
        .iter()
        .rev()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.to_string_lossy().into_owned())
}

fn until(what: &str, done: impl Fn() -> bool) {
    let deadline = Instant::now() + PATIENCE;
    while !done() {
        assert!(Instant::now() < deadline, "{what} never happened");
        std::thread::sleep(Duration::from_millis(5));
    }
}

/// What a pane is sent, as it is sent.
fn a_pane() -> (Sink, Arc<Mutex<String>>) {
    let seen = Arc::new(Mutex::new(String::new()));
    let sink = {
        let seen = Arc::clone(&seen);
        Box::new(move |bytes: Vec<u8>| {
            seen.lock()
                .unwrap()
                .push_str(&String::from_utf8_lossy(&bytes));
        }) as Sink
    };
    (sink, seen)
}

#[test]
fn two_clones_of_one_project_in_one_window_both_start_chats() {
    // #2178: one project id, two folders, one window's connection to its host.
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let runs = StandIns::default();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    );
    let (connection, _window) = in_memory(hosting, &runtime);
    let clone = || {
        let (dir, root) = a_project();
        std::fs::write(
            root.join(purlis_core::plane::MANIFEST),
            "[project]\nid = \"01J9PRJCT00000000000000000\"\n",
        )
        .unwrap();
        (dir, root)
    };
    let ((_one, first), (_two, second)) = (clone(), clone());
    let first = HostedSessions::new(Arc::clone(&connection), &first);
    let second = HostedSessions::new(connection, &second);

    let started = (
        first.open(None, &a_shell("true"), &|_| {}),
        second.open(None, &a_shell("true"), &|_| {}),
    );

    assert_eq!(started, (Ok(1), Ok(1)), "each clone deals its own numbers");
    assert_eq!(runs.ran().len(), 2);
    drop((first, second));
    drop(runtime);
}

#[test]
fn a_chat_its_profile_hands_credentials_is_never_started_in_the_host() {
    // #2036: what a profile hands its chat is set on a program the window starts, and never
    // goes over the link.
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(Arc::new(Connection::default()), &root);
    let announced = Mutex::new(Vec::new());
    let handed = Opening {
        handed: purlis_core::profilesignin::Handed::of(vec![(
            "AWS_REGION".to_owned(),
            purlis_core::secrets::handedto::Entry::new("team", "aws-region"),
            "a-region-for-this-test".to_owned(),
        )]),
        ..a_shell("true")
    };

    let refused = sessions
        .open(None, &handed, &|id| announced.lock().unwrap().push(id))
        .unwrap_err();

    assert_eq!(refused, crate::hostedsessions::NOT_HANDED_IN_THE_HOST);
    assert!(announced.lock().unwrap().is_empty());
}

#[test]
fn with_no_host_a_chat_is_refused_with_why_and_never_announced() {
    let (_dir, root) = a_project();
    let connection = Arc::new(Connection::default());
    connection.gone("another session host already serves this user on this device");
    let sessions = HostedSessions::new(connection, &root);
    let announced = Mutex::new(Vec::new());

    let refused = sessions
        .open(None, &a_shell("true"), &|id| {
            announced.lock().unwrap().push(id)
        })
        .unwrap_err();

    assert!(
        refused.contains("it is not running: another session host already serves"),
        "{refused}"
    );
    assert!(announced.lock().unwrap().is_empty());
    assert!(sessions.running().is_empty());
}

#[test]
fn a_start_hands_the_host_what_the_window_composed_and_the_host_composes_it_as_the_window_would() {
    let hosted = hosted();
    let announced = Mutex::new(Vec::new());

    let id = hosted
        .sessions
        .open(None, &a_shell("echo hi"), &|id| {
            announced.lock().unwrap().push(id)
        })
        .expect("it starts");

    assert_eq!(id, 1);
    assert_eq!(*announced.lock().unwrap(), [1]);
    let (spec, _) = &hosted.runs.ran()[0];
    assert_eq!(spec.program, "/bin/sh");
    assert_eq!(spec.args, ["-c", "echo hi"]);
    assert_eq!(spec.cwd.as_deref(), Some(std::path::Path::new("/tmp")));
    assert_eq!(spec.size, SIZE);
    assert!(spec.env_clear);
    assert_eq!(value(spec, "PURLIS_SESSION_ID").as_deref(), Some("1"));
    assert_eq!(
        value(spec, "PURLIS_ROOT").as_deref(),
        Some("/home/me/project")
    );
    let in_the_window = purlis_core::chatspec::spec(
        std::env::vars_os(),
        &purlis_core::chatspec::Terminal {
            program: "/bin/sh",
            args: &["-c".to_owned(), "echo hi".to_owned()],
            cwd: Some("/tmp"),
            size: SIZE,
            starting: purlis_core::chatenv::Starting {
                harness: None,
                operator: &[],
                strip: &[],
                set: &[("PURLIS_ROOT".to_owned(), "/home/me/project".to_owned())],
                git_hooks: None,
                declared: &[],
            },
            number: 1,
            reporting: None,
            prompt_key: None,
        },
    );
    assert_eq!(spec.env, in_the_window.env, "the same environment and PATH");
    assert_eq!(
        purlis_core::scaffold::planefile::project_id(&hosted.root),
        None,
        "holding the project wrote no id into it (#2004)"
    );
}

#[test]
fn a_start_carries_the_run_it_begins_and_the_host_lists_it_and_names_it_as_it_ends() {
    // #2172: the run the window minted for this start (ADR 0066) is the host's too, so a
    // window that comes back finds each chat by the run it is in (#2006).
    let runtime = a_runtime();
    let runs = StandIns::default();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    );
    let (connection, _window) = in_memory(hosting.clone(), &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    let (watcher, mut told) = runtime.block_on(async {
        let link = a_bare_link_to(hosting, || {}).await.expect("a second link");
        let (client, _views, events) = Client::new(link);
        client
            .subscribe(session::Since::new())
            .await
            .expect("it subscribes");
        (client, events)
    });
    let run = "01JA2172RVN00000000000000A".to_owned();

    sessions
        .open(
            None,
            &Opening {
                run: Some(run.clone()),
                ..a_shell("true")
            },
            &|_| {},
        )
        .expect("it starts");

    let listed = runtime.block_on(watcher.list()).expect("the host lists");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0].run.as_deref(), Some(run.as_str()));
    runs.last().ends(Exit::Code(0));
    let ended = runtime.block_on(async {
        loop {
            match tokio::time::timeout(PATIENCE, told.recv()).await {
                Ok(Some(Told::Pushed(Pushed::Ended { run, .. }))) => break run,
                Ok(Some(_)) => {}
                other => panic!("the end was never told: {other:?}"),
            }
        }
    });
    assert_eq!(ended.as_deref(), Some(run.as_str()));
    drop(sessions);
    drop(runtime);
}

/// #3274: a grade's chat ends with its window. The start says so to the host (1.42), and once
/// the window's links end without a quit the host ends that chat at once, while every other
/// waits for the window to come back.
#[test]
fn a_chat_that_ends_with_its_window_is_ended_by_the_host_once_the_window_goes() {
    let runtime = a_runtime();
    let runs = StandIns::default();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    );
    let (connection, window) = in_memory(hosting, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("it starts");
    let kept = runs.last();
    sessions
        .open(
            None,
            &Opening {
                ends_with_its_window: true,
                ..a_shell("true")
            },
            &|_| {},
        )
        .expect("it starts");
    let graded = runs.last();
    assert!(!graded.seen().stopped, "it runs while the window is there");

    drop(sessions);
    drop(window);

    let deadline = Instant::now() + PATIENCE;
    while !graded.seen().stopped {
        assert!(Instant::now() < deadline, "the host never ended it");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(!kept.seen().stopped, "the other waits for its window");
    drop(runtime);
}

#[test]
fn a_chat_keeps_the_number_it_already_answers_to_and_numbers_are_dealt_past_it() {
    let hosted = hosted();

    let kept = hosted
        .sessions
        .open(Some(7), &a_shell("true"), &|_| {})
        .unwrap();
    let next = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();

    assert_eq!((kept, next), (7, 8));
    assert_eq!(hosted.sessions.running(), [7, 8]);
    assert_eq!(hosted.sessions.dealt(), 8);
    assert_eq!(hosted.sessions.process_id(7), Some(4242));
}

/// #10618: the host a window asks may not be the project's home, so what that home dealt since the
/// window opened is read before each deal.
#[test]
fn a_window_deals_past_what_the_projects_home_dealt_since_it_opened() {
    let hosted = hosted();
    assert_eq!(hosted.sessions.deal(), 1);

    purlis_core::homenumbers::keep(&hosted.root, 9, None).unwrap();

    assert_eq!(hosted.sessions.deal(), 10);
}

#[test]
fn a_pane_draws_the_screen_then_what_follows_and_is_told_when_the_program_ends() {
    let hosted = hosted();
    let ends = Arc::new(Mutex::new(Vec::new()));
    hosted.sessions.when_one_ends({
        let ends = Arc::clone(&ends);
        Arc::new(move |id, exit| ends.lock().unwrap().push((id, exit)))
    });
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    let program = hosted.runs.last();
    program.writes(b"ready> ");
    let (sink, seen) = a_pane();

    let watching = hosted.sessions.watch(id, sink).expect("a view opens");
    assert_eq!(watching.size, SIZE);
    until("the screen is drawn", || {
        seen.lock().unwrap().contains("ready> ")
    });
    hosted.sessions.input(id, b"hello").unwrap();
    until("the typing is drawn", || {
        seen.lock().unwrap().ends_with("ready> hello")
    });
    assert_eq!(program.seen().typed, b"hello");

    program.ends(Exit::Code(3));

    until("the pane is told", || seen.lock().unwrap().ends_with(ENDED));
    until("whoever asked is told", || !ends.lock().unwrap().is_empty());
    assert_eq!(
        *ends.lock().unwrap(),
        [(id, purlis_core::session::Exit::Code(3))]
    );
    assert_eq!(hosted.sessions.process_id(id), None);
    assert_eq!(hosted.sessions.running(), [id], "the tab stays");
}

/// The program [`EndsBeforeItAnswers`] says ended, behind each view's end it tells early.
const TOLD_AFTER_THE_END: &str = "told-after-the-end";

/// **A host whose view ends before it answers the attach** (#8535): the view is opened (and,
/// where `closes`, its stream closed), then the window is told it ended and, behind that, that
/// [`TOLD_AFTER_THE_END`] ended, and only once the window has heard that, so the view's end too,
/// is the attach answered. A view it closed is never told ended by the host itself: it was asked
/// to close it.
#[derive(Clone)]
struct EndsBeforeItAnswers<H> {
    inner: H,
    /// Whether the view's stream is closed before its end is told; otherwise it carries on.
    closes: bool,
    /// Where the window's link subscribed last is told what the host pushes.
    pushing: Arc<Mutex<Option<tokio::sync::mpsc::Sender<session::Pushed>>>>,
    /// Raised once the window heard [`TOLD_AFTER_THE_END`] end.
    heard: Arc<tokio::sync::Notify>,
}

impl<H: session::Host + Clone + Send + Sync + 'static> session::Host for EndsBeforeItAnswers<H> {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        let session::Command::AttachView { program, .. } = &command else {
            return self.inner.call(command, peer).await;
        };
        let program = program.clone();
        let answer = self.inner.call(command, peer).await?;
        let Answer::Attached(attached) = &answer else {
            return Ok(answer);
        };
        let view = attached.view;
        if self.closes {
            self.inner
                .call(session::Command::DetachView { program, view }, peer)
                .await?;
        }
        let pushing = lock(&self.pushing).clone().expect("the window subscribed");
        let heard = self.heard.notified();
        for pushed in [
            session::Pushed::ViewEnded {
                view,
                why: session::ViewEnd::ProgramEnded,
            },
            session::Pushed::Ended {
                program: TOLD_AFTER_THE_END.to_owned(),
                run: None,
                exit: Exit::Code(0),
            },
        ] {
            pushing.send(pushed).await.expect("the window reads");
        }
        heard.await;
        Ok(answer)
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.inner.link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        let mut inner = self.inner.subscribe(since, peer).await?;
        let (pushing, pushed) = tokio::sync::mpsc::channel(64);
        *lock(&self.pushing) = Some(pushing.clone());
        tokio::spawn(async move {
            while let Some(one) = inner.recv().await {
                if pushing.send(one).await.is_err() {
                    return;
                }
            }
        });
        Ok(pushed)
    }
}

/// **A view that ends before its attach is answered is told it ended once it is drawn**
/// (#8535): the window keeps an end it hears for a view it has no pane for yet, so the pane is
/// told its program ended after the last of what its stream carried, as it is for a view ended
/// later. It once dropped such an end, and the pane waited for one that had come.
#[test]
fn a_view_ended_before_its_attach_is_answered_tells_its_pane_once_drawn() {
    let ended_early = EndedEarly::on(true);
    ended_early.program.writes(b"the last screen");
    let (sink, seen) = a_pane();

    ended_early
        .sessions
        .watch(ended_early.id, sink)
        .expect("a view opens");

    until("the pane is told its view ended", || {
        seen.lock().unwrap().ends_with(ENDED)
    });
    assert!(
        seen.lock().unwrap().contains("the last screen"),
        "what the stream carried is drawn first"
    );
}

/// **A view ended before its attach is answered still draws what its stream carries after**
/// (#8535, #8488): an end the window heard before the view's last byte (whichever came first on
/// the link) tells the pane only once its stream has ended, never before what it carries.
#[test]
fn a_view_ended_before_its_last_byte_tells_its_pane_only_after_it() {
    let ended_early = EndedEarly::on(false);
    ended_early.program.writes(b"ready> ");
    let (sink, seen) = a_pane();

    ended_early
        .sessions
        .watch(ended_early.id, sink)
        .expect("a view opens");
    until("the screen is drawn", || {
        seen.lock().unwrap().contains("ready> ")
    });
    ended_early.program.writes(b"after its end was told");
    until("what follows is drawn", || {
        seen.lock().unwrap().ends_with("after its end was told")
    });
    ended_early.program.ends(Exit::Code(0));

    until("the pane is told its view ended", || {
        seen.lock().unwrap().ends_with(ENDED)
    });
}

/// A chat whose host ends each view before it answers its attach ([`EndsBeforeItAnswers`]).
struct EndedEarly {
    sessions: HostedSessions,
    id: u32,
    program: purlis_host::standin::StandIn,
    _dir: tempfile::TempDir,
    _runtime: tokio::runtime::Runtime,
}

impl EndedEarly {
    /// Each view's stream closed before its end is told where `closes`.
    fn on(closes: bool) -> EndedEarly {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let runs = StandIns::default();
        let hosting = EndsBeforeItAnswers {
            inner: Hosting::running_with(
                crate::sessionhost::Composes::as_the_tests_ship(),
                runs.clone(),
            ),
            closes,
            pushing: Arc::default(),
            heard: Arc::default(),
        };
        let heard = Arc::clone(&hosting.heard);
        let (connection, _) = in_memory(hosting, &runtime);
        let (dir, root) = a_project();
        let sessions = HostedSessions::new(connection, &root);
        let id = sessions.open(None, &a_shell("true"), &|_| {}).unwrap();
        // The project's own link, the one its views are attached over, subscribed last.
        let (link, _) = sessions.link().expect("the project's link");
        link.when_it_ends(TOLD_AFTER_THE_END, Box::new(move |_| heard.notify_one()));
        EndedEarly {
            sessions,
            id,
            program: runs.last(),
            _dir: dir,
            _runtime: runtime,
        }
    }
}

/// **A view is told its snapshot is whole once every piece of it is handed over** (SC-4b, #7631):
/// a screen many chunks long, as a slow link carries it, is taken only once it has all come, so
/// a hibernated chat's kept screen is never a look cut short.
#[test]
fn a_view_is_told_whole_once_every_piece_of_its_snapshot_is_handed_over() {
    let hosted = hosted();
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    let program = hosted.runs.last();
    // Many times the most a view's stream carries in one chunk.
    let screen = "a line of the screen\r\n".repeat(10_000);
    program.writes(screen.as_bytes());
    let (sink, seen) = a_pane();
    let when_whole = Arc::new(Mutex::new(None));
    let whole = {
        let (seen, when_whole) = (Arc::clone(&seen), Arc::clone(&when_whole));
        Box::new(move || *when_whole.lock().unwrap() = Some(seen.lock().unwrap().clone()))
    };

    hosted
        .sessions
        .watch_whole(id, sink, u32::MAX, whole)
        .expect("a view opens");

    until("it is told whole", || when_whole.lock().unwrap().is_some());
    assert!(
        when_whole.lock().unwrap().as_deref() == Some(screen.as_str()),
        "told whole with every byte of the snapshot handed over, and nothing more"
    );
}

/// What a pane that reports its drawing is handed, one piece at a time.
fn a_pane_of_pieces() -> (Sink, Arc<Mutex<Vec<String>>>) {
    let pieces = Arc::new(Mutex::new(Vec::new()));
    let sink = {
        let pieces = Arc::clone(&pieces);
        Box::new(move |bytes: Vec<u8>| {
            pieces
                .lock()
                .unwrap()
                .push(String::from_utf8_lossy(&bytes).into_owned());
        }) as Sink
    };
    (sink, pieces)
}

/// What a pane that reports its drawing is handed, each piece as the bytes it is.
fn a_pane_of_bytes() -> (Sink, Arc<Mutex<Vec<Vec<u8>>>>) {
    let pieces = Arc::new(Mutex::new(Vec::new()));
    let sink = {
        let pieces = Arc::clone(&pieces);
        Box::new(move |bytes: Vec<u8>| pieces.lock().unwrap().push(bytes)) as Sink
    };
    (sink, pieces)
}

#[test]
fn a_pane_is_handed_the_bytes_its_program_wrote_and_acknowledges_every_one_it_drew() {
    let hosted = hosted();
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    let program = hosted.runs.last();
    let (sink, pieces) = a_pane_of_bytes();
    let watching = hosted
        .sessions
        .watch_drawn(id, sink, u32::MAX)
        .expect("a view opens");
    // A character cut between two writes, and a byte that is no character at all: the pane's
    // terminal decodes them, not the core (#4745).
    let wrote: [&[u8]; 2] = [b"caf\xc3", b"\xa9 \xff\x1b[0m done\r\n"];
    let mut reported = 0;
    for write in wrote {
        program.writes(write);
        until("the write reaches the pane", || {
            pieces.lock().unwrap().concat().ends_with(write)
        });
        // Each piece is drawn as it is handed, so every byte of it is acknowledged.
        let handed = pieces.lock().unwrap().len();
        hosted
            .sessions
            .drawn(id, watching.view, u32::try_from(handed - reported).unwrap())
            .expect("the pane reports");
        reported = handed;
    }

    assert_eq!(pieces.lock().unwrap().concat(), wrote.concat());
    // What it drew of those pieces is acknowledged as the bytes they carry, and a burst past the
    // host's high watermark (64 KiB) reaches the pane whole: pieces that acknowledged nothing
    // would stall it there.
    let last = line(1_999);
    let writing = std::thread::spawn(move || {
        for piece in (0..2_000).collect::<Vec<_>>().chunks(200) {
            let text: String = piece.iter().map(|n| line(*n)).collect();
            program.writes(text.as_bytes());
        }
    });
    let deadline = Instant::now() + PATIENCE;
    while !String::from_utf8_lossy(&pieces.lock().unwrap().concat()).contains(&last) {
        assert!(
            Instant::now() < deadline,
            "the burst never reached the pane"
        );
        let handed = pieces.lock().unwrap().len();
        if handed > reported {
            hosted
                .sessions
                .drawn(id, watching.view, u32::try_from(handed - reported).unwrap())
                .expect("the pane reports");
            reported = handed;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    writing.join().unwrap();
}

/// Line `n` of a program that writes numbered lines, one of a burst.
fn line(n: usize) -> String {
    format!("line {n:06} {}\r\n", "x".repeat(64))
}

/// A burst well past what a view may queue ([`purlis_session_protocol::view::Limits`]), written
/// a piece at a time, as a harness streams it, from line `from`.
fn a_burst_from(program: &purlis_host::standin::StandIn, from: usize) {
    for piece in (from..from + 24_000).collect::<Vec<_>>().chunks(200) {
        let text: String = piece.iter().map(|n| line(*n)).collect();
        program.writes(text.as_bytes());
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_pane_that_stops_reporting_what_it_drew_is_dropped_and_opened_again_from_a_fresh_snapshot() {
    let hosted = hosted();
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    let program = hosted.runs.last();
    program.writes(line(0).as_bytes());
    let (sink, pieces) = a_pane_of_pieces();
    let watching = hosted
        .sessions
        .watch_drawn(id, sink, u32::MAX)
        .expect("a view opens");
    until("the screen is drawn", || {
        pieces.lock().unwrap().concat().contains(&line(0))
    });
    // It draws the screen, and nothing after it.
    hosted
        .sessions
        .drawn(id, watching.view, 1)
        .expect("the pane reports");

    a_burst_from(&program, 1);

    until("the pane is started over", || {
        pieces
            .lock()
            .unwrap()
            .iter()
            .any(|piece| piece.contains(RESET))
    });
    let seen = pieces.lock().unwrap().concat();
    let (before, after) = seen.split_once(RESET).unwrap();
    assert!(
        before.len() < 1 << 20,
        "a pane that stopped drawing was handed {} bytes before it was started over",
        before.len()
    );
    assert!(
        after.starts_with(&line(0)),
        "what follows is the program's whole screen again, from its first line"
    );
}

#[test]
fn a_pane_that_reports_what_it_drew_is_sent_the_whole_burst_and_never_started_over() {
    let hosted = hosted();
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    let program = hosted.runs.last();
    let (sink, pieces) = a_pane_of_pieces();
    let watching = hosted
        .sessions
        .watch_drawn(id, sink, u32::MAX)
        .expect("a view opens");
    let last = line(200 * 8 - 1);
    let writing = std::thread::spawn(move || {
        for piece in (0..200 * 8).collect::<Vec<_>>().chunks(200) {
            let text: String = piece.iter().map(|n| line(*n)).collect();
            program.writes(text.as_bytes());
        }
    });

    let deadline = Instant::now() + PATIENCE;
    let mut reported = 0;
    while !pieces.lock().unwrap().concat().contains(&last) {
        assert!(
            Instant::now() < deadline,
            "the burst never reached the pane"
        );
        let handed = pieces.lock().unwrap().len();
        if handed > reported {
            hosted
                .sessions
                .drawn(id, watching.view, u32::try_from(handed - reported).unwrap())
                .expect("the pane reports");
            reported = handed;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
    writing.join().unwrap();

    let seen = pieces.lock().unwrap().concat();
    assert!(
        !seen.contains(RESET),
        "a pane that keeps up is never started over"
    );
    assert!(seen.starts_with(&line(0)));
}

#[test]
fn a_pane_opened_on_a_page_of_history_draws_the_newest_lines_and_is_told_how_many_are_older() {
    let hosted = hosted();
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    hosted.runs.last().writes(b"1\n2\n3\n4\n");
    let (sink, seen) = a_pane();

    let watching = hosted
        .sessions
        .watch_within(id, sink, 1)
        .expect("a view opens");

    assert_eq!(watching.older, 3);
    until("the page is drawn", || seen.lock().unwrap().contains("4\n"));
    assert!(
        !seen.lock().unwrap().contains('3'),
        "the older lines are left to be asked for: {:?}",
        seen.lock().unwrap()
    );
}

#[test]
fn a_resize_and_readiness_go_to_the_host() {
    let hosted = hosted();
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();

    hosted
        .sessions
        .resize(
            id,
            Size {
                columns: 120,
                rows: 40,
            },
        )
        .unwrap();
    let readiness = hosted.sessions.readiness(id).unwrap();

    assert_eq!(
        hosted.runs.last().seen().sizes,
        [Size {
            columns: 120,
            rows: 40
        }]
    );
    assert_eq!(
        readiness,
        Readiness {
            edits_lines: Some(false),
            quiet_for: Duration::from_millis(1500),
        }
    );
}

#[test]
fn a_closed_chat_is_ended_in_the_host_and_forgotten() {
    let hosted = hosted();
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();

    hosted.sessions.close(id).unwrap();

    assert!(hosted.sessions.running().is_empty());
    let program = hosted.runs.last();
    until("the host ends it", || program.seen().stopped);
    assert!(hosted.sessions.input(id, b"x").is_err());
}

#[test]
fn stopping_every_program_stops_each_in_the_host_and_keeps_its_tab() {
    let hosted = hosted();
    for _ in 0..3 {
        hosted
            .sessions
            .open(None, &a_shell("true"), &|_| {})
            .unwrap();
    }

    let asked = hosted.sessions.stop_every_program();

    assert_eq!(asked, 3);
    assert!(hosted.runs.ran().iter().all(|(_, run)| run.seen().stopped));
    assert_eq!(hosted.sessions.running(), [1, 2, 3]);
}

#[test]
fn ending_every_chat_closes_each_in_the_host() {
    let hosted = hosted();
    for _ in 0..2 {
        hosted
            .sessions
            .open(None, &a_shell("true"), &|_| {})
            .unwrap();
    }

    hosted.sessions.end_all();

    assert!(hosted.sessions.running().is_empty());
    assert!(hosted.runs.ran().iter().all(|(_, run)| run.seen().stopped));
}

#[test]
fn a_closed_chats_end_does_not_end_the_chat_put_back_under_its_number() {
    let hosted = hosted();
    let ends = Arc::new(Mutex::new(Vec::new()));
    hosted.sessions.when_one_ends({
        let ends = Arc::clone(&ends);
        Arc::new(move |id, exit| ends.lock().unwrap().push((id, exit)))
    });
    hosted.runs.hold_on();
    hosted
        .sessions
        .open(Some(5), &a_shell("true"), &|_| {})
        .unwrap();
    let closed = hosted.runs.last();
    hosted.sessions.close(5).unwrap();

    let again = hosted
        .sessions
        .open(Some(5), &a_shell("true"), &|_| {})
        .unwrap();
    closed.ends(Exit::Code(0));
    std::thread::sleep(Duration::from_millis(200));

    assert_eq!(again, 5);
    assert_eq!(
        hosted.sessions.process_id(5),
        Some(4242),
        "the new one runs on"
    );
    assert!(
        ends.lock().unwrap().is_empty(),
        "{:?}",
        ends.lock().unwrap()
    );
}

#[test]
fn a_start_the_host_numbers_otherwise_fails_and_is_closed() {
    let hosted = hosted();
    let (link, project) = hosted.sessions.link().unwrap();
    // A program of the project's that the window does not know already has number 5.
    link.call(Command::StartProgram(Box::new(StartProgram {
        number: Some(5),
        launch: Some(launch_of(&a_shell("true"), "/bin/sh".to_owned())),
        ..StartProgram::of(project, ProgramKind::Shell)
    })))
    .unwrap();

    let refused = hosted
        .sessions
        .open(Some(5), &a_shell("true"), &|_| {})
        .unwrap_err();

    assert!(refused.contains("not 5"), "{refused}");
    assert!(hosted.sessions.running().is_empty());
    let started = hosted.runs.last();
    until("the host closes it", || started.seen().stopped);
    drop(hosted.link);
}

/// A project's hook channel standing in for the host's (#2000): what it hands on goes over the
/// link exactly as the real one's does, and a test hears as its listener would through
/// [`HooksHeard::hearing`], each line taken as admitted.
#[derive(Clone, Default)]
struct HooksHeard {
    relaying: Arc<Mutex<Option<Arc<purlis_core::hookwire::relay::Relaying>>>>,
    issued: Arc<Mutex<Vec<u32>>>,
    /// Each reply the window sent to a line the host handed on, as it came over the link.
    replies: Arc<Mutex<Vec<serde_json::Value>>>,
    /// The project's board, kept as the window's binary keeps it in the host (#2194).
    board: purlis_core::hookchannel::KeptBoard,
    /// What hands a line on to the window as it crosses the link, whatever it holds.
    raw: Arc<Mutex<Option<purlis_host::HandOn>>>,
    /// The project's home, where the host was given what makes one (#10619).
    home: TheHome,
}

type TheHome = Arc<std::sync::OnceLock<Arc<dyn purlis_host::Decider>>>;

impl HooksHeard {
    /// What the project's listener would hear an admitted line with.
    fn hearing(&self) -> purlis_core::hookwire::Hearing {
        self.relaying
            .lock()
            .unwrap()
            .clone()
            .expect("the project is held")
            .hearing(Arc::new(purlis_core::hookwire::ChatTokens::default()))
    }
}

impl purlis_host::Hear for HooksHeard {
    fn open(
        &self,
        _project: &str,
        path: &std::path::Path,
        hand_on: purlis_host::HandOn,
    ) -> Result<Option<Arc<dyn purlis_host::Channel>>, String> {
        *self.raw.lock().unwrap() = Some(hand_on.clone());
        let relaying = purlis_core::hookwire::relay::Relaying::new(self.board.handing_on(hand_on));
        // As the host's own channel is told where it holds the project (#3400).
        relaying.of_project_at(path);
        // As the host's own channel tells its home (#10619).
        relaying.telling_of_values_untaken({
            let home = Arc::clone(&self.home);
            Box::new(move |chat, value| {
                if let Some(home) = home.get() {
                    home.no_window_took_the_value(chat, value);
                }
            })
        });
        *self.relaying.lock().unwrap() = Some(Arc::clone(&relaying));
        Ok(Some(Arc::new(StandInChannel {
            relaying,
            issued: Arc::clone(&self.issued),
            replies: Arc::clone(&self.replies),
            board: self.board.clone(),
            home: Arc::clone(&self.home),
        })))
    }
}

struct StandInChannel {
    relaying: Arc<purlis_core::hookwire::relay::Relaying>,
    issued: Arc<Mutex<Vec<u32>>>,
    replies: Arc<Mutex<Vec<serde_json::Value>>>,
    board: purlis_core::hookchannel::KeptBoard,
    home: TheHome,
}

impl StandInChannel {
    fn at_home<T>(
        &self,
        told: impl FnOnce(&dyn purlis_host::Decider) -> Result<T, String>,
    ) -> Result<T, String> {
        told(&**self.home.get().ok_or("this host decides nothing")?)
    }
}

impl purlis_host::Channel for StandInChannel {
    fn decides_with(&self, decider: Arc<dyn purlis_host::Decider>) {
        let _ = self.home.set(decider);
    }

    fn home_told(&self, link: u64, facts: serde_json::Value) -> Result<serde_json::Value, String> {
        if self.home.get().is_none() {
            return Ok(serde_json::Value::Null);
        }
        self.at_home(|home| home.told(link, facts))
    }

    fn home_takes_masks(&self, link: u64, part: &str) -> Result<(), String> {
        self.at_home(|home| home.takes_masks(link, part))
    }

    fn home_gives_masks(&self, link: u64, list: &str, at: usize) -> Result<String, String> {
        self.at_home(|home| home.gives_masks(link, list, at))
    }

    fn link_takes(&self, link: u64) {
        if let Some(home) = self.home.get() {
            home.held_by(link);
        }
    }

    fn link_leaves(&self, link: u64) {
        if let Some(home) = self.home.get() {
            home.let_go_by(link);
        }
    }

    fn report_to(&self, number: u32) -> Result<session::Reporting, String> {
        self.issued.lock().unwrap().push(number);
        Ok(session::Reporting {
            socket: "/the/project/hooks.sock".into(),
            token: format!("issued-by-the-host-{number}"),
        })
    }

    fn bind(&self, _number: u32, _pid: u32) {}

    fn ended(&self, _number: u32, _pid: u32) {}

    fn forget(&self, _number: u32) {}

    fn replied(&self, id: u64, reply: serde_json::Value) {
        self.replies.lock().unwrap().push(reply.clone());
        self.relaying
            .replied(id, serde_json::from_value(reply).expect("a reply"));
    }

    fn moved(&self, number: u32, moved: serde_json::Value) {
        self.board.moved(number, moved);
    }

    fn board(&self) -> Result<serde_json::Value, String> {
        self.board.whole()
    }

    fn ended_with_no_window(&self, number: u32, exit: &session::Exit) {
        self.board.ended(number, exit);
    }
}

/// A project's chats in a session host that owns its hook channel, heard by the window's own
/// hooks: what each chat's board says, as the window is told.
struct Heard {
    hosted: Hosted,
    hooks: crate::hooks::Hooks,
    channel: HooksHeard,
    moved: Arc<Mutex<Vec<crate::hooks::Moved>>>,
    hosting: Hosting,
}

fn heard_in_the_window() -> Heard {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let runs = StandIns::default();
    let channel = HooksHeard::default();
    let hosting = Hosting::hearing_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
        channel.clone(),
    );
    let (dir, root) = a_project();
    let (link, hooks, sessions, moved) = a_window_of(&hosting, &root, &runtime);
    Heard {
        hosted: Hosted {
            sessions,
            link,
            runs,
            savers: Savers::default(),
            root,
            _dir: dir,
            _runtime: runtime,
        },
        hooks,
        channel,
        moved,
        hosting,
    }
}

/// A window on `hosting`, over a link of its own, whose hooks for the project at `root` hear
/// what the host hands on.
fn a_window_of<H: session::Host + Clone>(
    hosting: &H,
    root: &std::path::Path,
    runtime: &tokio::runtime::Runtime,
) -> (
    Arc<HostLink>,
    crate::hooks::Hooks,
    HostedSessions,
    Arc<Mutex<Vec<crate::hooks::Moved>>>,
) {
    let (connection, link) = in_memory(hosting.clone(), runtime);
    let moved: Arc<Mutex<Vec<crate::hooks::Moved>>> = Arc::default();
    let plane: crate::planes::PlaneId =
        serde_json::from_str(&serde_json::to_string(root).unwrap()).unwrap();
    let hooks = crate::hooks::Hooks::relayed(
        plane,
        &crate::hooks::socket_for(Some(root)),
        {
            let moved = Arc::clone(&moved);
            Arc::new(move |what| moved.lock().unwrap().push(what))
        },
        Arc::new(|_| {}),
    );
    let sessions = HostedSessions::new(connection, root);
    sessions.hear_through(hooks.relayed_from_the_host().expect("relayed"));
    (link, hooks, sessions, moved)
}

/// Input that never ends while its sender is held: an asker that is still there.
struct StillThere(std::sync::mpsc::Receiver<()>);

impl std::io::Read for StillThere {
    fn read(&mut self, _buf: &mut [u8]) -> std::io::Result<usize> {
        let _ = self.0.recv();
        Ok(0)
    }
}

/// What a command's asker is written, as it comes.
#[derive(Clone, Default)]
struct Written(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Written {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Written {
    fn says(&self, text: &str) -> bool {
        String::from_utf8_lossy(&self.0.lock().unwrap()).contains(text)
    }
}

/// #3408: a host this window's link reaches through a relay, which says the link to it went
/// down, let go of every line it had handed on: a `secret exec` of it that waits here ends its
/// input, whose asker is still there on that host's side, so whatever waits on it here hears it
/// went.
#[test]
fn a_secret_exec_of_a_host_the_relay_lost_ends_here() {
    use std::io::{BufRead, Write};
    let runtime = a_runtime();
    let runs = StandIns::default();
    let channel = HooksHeard::default();
    let hosting = Hosting::hearing_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
        channel.clone(),
    );
    let between = Between::new(hosting.clone(), false);
    let pushes = between.pushes.clone();
    let (dir, root) = a_project();
    let (link, hooks, sessions, _moved) = a_window_of(&between, &root, &runtime);
    hooks.exec_secrets_with(Arc::new(|_ask, reader, mut writer, _told| {
        let _ = writeln!(writer, "began");
        for _ in reader.lines() {}
        let _ = writeln!(writer, "its input ended");
    }));
    let chat = sessions
        .open(None, &a_shell("true"), &|id| {
            hooks.board().opened(id, None, None)
        })
        .expect("it starts");
    let (_asker, still_there) = std::sync::mpsc::channel::<()>();
    let written = Written::default();
    std::thread::spawn({
        let (hearing, written) = (channel.hearing(), written.clone());
        move || {
            (hearing.secret_exec)(
                purlis_core::secrets::brokered::Ask {
                    chat,
                    ..Default::default()
                },
                Box::new(std::io::BufReader::new(StillThere(still_there))),
                Box::new(written),
            );
        }
    });
    until("the command begins in the window", || written.says("began"));

    pushes
        .send(session::Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();

    until("its input ends in the window", || {
        written.says("its input ended")
    });
    drop((link, dir));
}

impl Heard {
    /// A chat started in the host, announced to the window's board as the window does.
    fn a_chat(&self) -> u32 {
        self.hosted
            .sessions
            .open(None, &a_shell("true"), &|id| {
                self.hooks.board().opened(id, None, None);
            })
            .expect("it starts")
    }
}

fn reported(chat: u32, event: purlis_core::state::Event) -> purlis_core::hookwire::Report {
    purlis_core::hookwire::Report {
        chat,
        event,
        conversation: purlis_core::hookwire::Conversation::Unknown,
        pid: None,
        agent: None,
        detail: purlis_core::state::Detail::default(),
    }
}

#[test]
fn the_windows_launch_never_says_where_a_chat_reports() {
    let launch = launch_of(&a_shell("true"), "/bin/sh".to_owned());

    assert_eq!(launch.reporting, None);
}

#[test]
fn the_host_issues_a_chat_its_token_and_the_window_never_holds_one() {
    let heard = heard_in_the_window();

    let id = heard.a_chat();

    assert_eq!(*heard.channel.issued.lock().unwrap(), [id]);
    let (spec, _) = &heard.hosted.runs.ran()[0];
    assert_eq!(
        value(spec, purlis_core::hookwire::TOKEN_ENV).as_deref(),
        Some(format!("issued-by-the-host-{id}").as_str())
    );
    assert_eq!(
        value(spec, purlis_core::hookwire::SOCKET_ENV).as_deref(),
        Some("/the/project/hooks.sock")
    );
    assert_eq!(
        heard.hosted.sessions.reports_to(),
        Some(crate::hooks::socket_for(Some(&heard.hosted.root)).socket),
        "the chat's sandbox lets it reach the socket the host binds"
    );
}

#[test]
fn a_report_the_host_hears_moves_the_windows_board_and_its_needs_you() {
    let heard = heard_in_the_window();
    let id = heard.a_chat();

    let taken = (heard.channel.hearing().each)(reported(id, purlis_core::state::Event::Stop));

    assert!(taken.is_ok(), "{taken:?}");
    let moved = heard.moved.lock().unwrap().clone();
    let last = moved.last().expect("the window is told");
    assert_eq!((last.session, last.needs_you), (id, true));
    assert_eq!(last.queue, [id]);
}

/// **A host may say a kind of line this window does not know** (#9796): a newer one's, as a
/// commit's is to a window from before it. The window drops it and hears the lines after it, so a
/// new kind needs no new version of the protocol.
#[test]
fn a_line_of_a_kind_this_window_does_not_know_is_dropped_and_the_next_is_heard() {
    let heard = heard_in_the_window();
    let id = heard.a_chat();
    let raw = heard.channel.raw.lock().unwrap().clone().expect("held");

    assert!(raw(
        900_001,
        serde_json::json!({"of_a_later_version": {"chat": id, "what": "new"}})
    ));
    let taken = (heard.channel.hearing().each)(reported(id, purlis_core::state::Event::Stop));

    assert!(taken.is_ok(), "{taken:?}");
    let moved = heard.moved.lock().unwrap().clone();
    let last = moved.last().expect("the window is told");
    assert_eq!((last.session, last.needs_you), (id, true));
}

#[test]
fn a_hook_lines_record_goes_back_naming_no_path_to_a_host_that_said_it_uses_none() {
    // The host's push of the line says it records it under the project as it holds it (1.40,
    // #3400): the record the window's hearing sends back with its reply names no project path.
    let heard = heard_in_the_window();
    let id = heard.a_chat();

    let taken = (heard.channel.hearing().each)(reported(id, purlis_core::state::Event::Stop));

    assert!(taken.is_ok(), "{taken:?}");
    let replies = heard.channel.replies.lock().unwrap().clone();
    let records: Vec<String> = replies
        .iter()
        .filter(|reply| reply.get("line").is_some() || reply.get("record").is_some())
        .map(serde_json::Value::to_string)
        .collect();
    assert_eq!(records.len(), 1, "{replies:?}");
    assert!(records[0].starts_with(r#"{"line":"#), "{}", records[0]);
    assert!(!records[0].contains("plane"), "{}", records[0]);
    let root = heard.hosted.root.display().to_string();
    assert!(!records[0].contains(&root), "{}", records[0]);
}

#[test]
fn a_permission_ask_the_host_hears_is_held_in_the_window_and_answered_there() {
    let heard = heard_in_the_window();
    let id = heard.a_chat();

    let waiting = (heard.channel.hearing().permission)(purlis_core::hookwire::PermissionAsked {
        chat: id,
        permission_request: purlis_core::harness::hooked::Source::ClaudeCode,
        payload: serde_json::json!({"tool_name": "Bash",
            "tool_input": {"command": "npm test"}}),
        ran_for_ms: None,
        speaker: Default::default(),
    })
    .expect("the window holds it");
    let held = heard.hooks.asks().pending(Instant::now());
    let ask = held.first().expect("the window lists it");
    let allow = ask
        .ask
        .options
        .iter()
        .find(|option| option.kind == purlis_core::harness::model::ChoiceKind::Allow)
        .expect("an option to allow it")
        .clone();
    heard
        .hooks
        .answer(
            id,
            &ask.id.to_string(),
            &allow.id,
            crate::asking::the_window(),
        )
        .expect("answered in the window");

    assert_eq!(
        waiting
            .answered
            .recv_timeout(PATIENCE)
            .map(|chosen| chosen.id),
        Ok(allow.id)
    );
}

fn told_nothing() -> crate::autosave::Told {
    Arc::new(|_| {})
}

#[test]
fn the_project_is_saved_in_the_host_and_the_window_answers_who_is_mid_turn_from_its_board() {
    let hosted = hosted();
    let saving = hosted.sessions.keep_saving(&hosted.root, told_nothing());
    until("the host saves the project", || {
        hosted.savers.running() == 1
    });
    saving.asks_mid_turn_of(Arc::new(|workspace: &str| vec![format!("{workspace} 1")]));

    assert_eq!(
        hosted.savers.asks_the_window("alpha"),
        Some(vec!["alpha 1".to_owned()]),
        "the host did not hear the window's board"
    );
    assert_eq!(hosted.savers.started()[0].1, hosted.root);
}

#[test]
fn a_quit_that_the_host_does_not_answer_gives_up_on_it_by_the_deadline() {
    let hosted = hosted();
    let saving = hosted.sessions.keep_saving(&hosted.root, told_nothing());
    until("the host saves the project", || {
        hosted.savers.running() == 1
    });
    // Its save never lets go: the host never answers the stop.
    hosted.savers.mid_save();

    let started = Instant::now();
    let stopped = saving.stop_by(started + Duration::from_millis(500));

    assert!(!stopped, "a stop the host never answered was taken as done");
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "the quit waited {:?} for a host that does not answer",
        started.elapsed()
    );
    hosted.savers.finish_saving();
}

/// The board the host keeps, as a window takes it.
fn the_hosts_board(heard: &Heard) -> purlis_core::state::Board {
    let mut taken = purlis_core::state::Board::new();
    taken.keep(
        serde_json::from_value(
            heard
                .channel
                .board
                .whole()
                .expect("a board within an answer"),
        )
        .expect("a whole board"),
    );
    taken
}

#[test]
fn each_move_the_window_makes_on_its_board_is_made_on_the_hosts() {
    use crate::host::ChatBoard;
    use purlis_core::state::{Event, State};
    let heard = heard_in_the_window();
    let id = heard.a_chat();
    let other = heard.a_chat();

    (heard.channel.hearing().each)(reported(id, Event::Stop)).expect("taken");
    (heard.channel.hearing().each)(reported(other, Event::Stop)).expect("taken");
    heard.hooks.ignored(other);
    heard.hooks.task_failed(
        id,
        purlis_core::state::FailedTask::new(
            "task-1",
            "the task",
            purlis_core::state::HowFailed::Failed,
            "it broke",
        ),
    );

    until("the host's board follows the window's", || {
        the_hosts_board(&heard).failed_tasks(id).len() == 1
    });
    let host = the_hosts_board(&heard);
    assert_eq!(host.needs_you(), [id]);
    assert_eq!(host.needs_you(), heard.hooks.board().needs_you());
    assert_eq!(host.state(other), State::Waiting);

    heard.hooks.closed(other);
    until("the close reaches the host's board", || {
        the_hosts_board(&heard).chats().count() == 1
    });
}

#[test]
fn a_window_that_holds_the_project_again_reads_every_chat_as_the_host_kept_it() {
    use purlis_core::state::{Event, State};
    let heard = heard_in_the_window();
    let id = heard.a_chat();
    (heard.channel.hearing().each)(reported(id, Event::Stop)).expect("taken");
    until("the host's board has the chat's end of turn", || {
        the_hosts_board(&heard).needs_you() == [id]
    });

    let (_link, hooks, sessions, moved) =
        a_window_of(&heard.hosting, &heard.hosted.root, &heard.hosted._runtime);
    sessions.hold().expect("it holds the project");

    assert_eq!(hooks.board().state(id), State::Waiting);
    assert_eq!(hooks.board().needs_you(), [id]);
    let told = moved.lock().unwrap().clone();
    let told = told.last().expect("the window is told the chat");
    assert_eq!((told.session, told.needs_you), (id, true));
    assert_eq!(told.queue, [id]);
}

#[test]
fn a_host_before_held_trust_events_is_sent_the_trust_event_first_and_no_start_taken_back() {
    // #2252: a window and a host one version apart still record the sandbox coming back on,
    // before the start's program runs, as every start's was.
    use purlis_core::eventlog::{Attributes, Began, Entry, HeldTrust};
    use purlis_session_protocol::version::Version;
    let trust = HeldTrust::of(
        &purlis_core::sandbox::Change::On,
        Some(purlis_core::harness::Harness::ClaudeCode),
        None,
    );
    let begin = |trust: Option<HeldTrust>| Entry::Begin {
        plane: "/planes/one".into(),
        number: 3,
        chat: "01K6E8ZK6V4Q9T0N3M2B1C5D7E".into(),
        run: "01K6E8ZK6V4Q9T0N3M2B1C5D7F".into(),
        cause: Began::Start,
        attributes: Attributes::default(),
        held: true,
        trust: trust.map(Box::new),
    };
    let taken_back = Entry::TakenBack {
        plane: "/planes/one".into(),
        number: 3,
    };
    let older = Version { major: 1, minor: 8 };

    assert_eq!(
        as_the_host_reads(&begin(Some(trust.clone())), older),
        [
            Entry::Trust {
                chat: "01K6E8ZK6V4Q9T0N3M2B1C5D7E".into(),
                run: "01K6E8ZK6V4Q9T0N3M2B1C5D7F".into(),
                kind: "trust.sandbox.on".into(),
                body: trust.body().clone(),
            },
            begin(None),
        ]
    );
    assert!(as_the_host_reads(&taken_back, older).is_empty());
    assert_eq!(
        as_the_host_reads(&begin(Some(trust.clone())), session::VERSION),
        [begin(Some(trust))]
    );
    assert_eq!(
        as_the_host_reads(&taken_back, session::VERSION),
        [taken_back]
    );
}

// ----- a host killed outright, and the one that replaces it (#2007) --------------------------

/// One session host on in-memory links, whose serving of every link can be ended as a kill
/// ends it.
struct OneHost {
    link: Arc<HostLink>,
    dial: Dial,
    hosting: Hosting,
    runs: StandIns,
    savers: Savers,
    serving: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
}

impl OneHost {
    /// The host is killed outright: it serves nothing more, and its end of every link is gone.
    fn killed(&self) {
        for serving in self.serving.lock().unwrap().drain(..) {
            serving.abort();
        }
    }
}

/// A `local-ui` link to `hosting` over an in-memory stream, whose serving is kept in `serving`:
/// a test ends the link as a killed host would by aborting it.
pub(crate) async fn a_served_link<H: session::Host>(
    hosting: H,
    serving: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
) -> Result<HostLink, String> {
    use purlis_session_protocol::auth::{Credentials, Scope};
    use purlis_session_protocol::link;
    static HELD: std::sync::LazyLock<Credentials> =
        std::sync::LazyLock::new(|| Credentials::mint().expect("credentials"));
    let (a, b) = tokio::io::duplex(256 * 1024);
    let (client, served) = tokio::join!(
        link::connect(
            a,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(b, session::speaks(), &HELD)
    );
    let served = served.map_err(|why| why.to_string())?;
    let task = tokio::spawn(async move {
        let _ = session::serve(served, hosting, None).await;
    });
    serving.lock().unwrap().push(task.abort_handle());
    let client = client.map_err(|why| why.to_string())?;
    HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
}

/// A host started on `runtime`, as the window's supervisor starts one: the window's link to
/// it, and one more for each project root.
fn a_host_on(runtime: &tokio::runtime::Runtime) -> OneHost {
    let runs = StandIns::default();
    let savers = Savers::default();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    )
    .saving_with(savers.clone());
    let serving: Arc<Mutex<Vec<tokio::task::AbortHandle>>> = Arc::default();
    let link = Arc::new(
        runtime
            .block_on(a_served_link(hosting.clone(), Arc::clone(&serving)))
            .unwrap(),
    );
    let dial: Dial = {
        let (handle, serving) = (runtime.handle().clone(), Arc::clone(&serving));
        let hosting = hosting.clone();
        Arc::new(move |within, _naming| {
            open_within(
                &handle,
                within,
                a_served_link(hosting.clone(), Arc::clone(&serving)),
            )
        })
    };
    OneHost {
        link,
        dial,
        hosting,
        runs,
        savers,
        serving,
    }
}

/// A project's chats in a host that is killed and replaced as the test says.
struct Supervised {
    sessions: HostedSessions,
    connection: Arc<Connection>,
    first: OneHost,
    root: std::path::PathBuf,
    runtime: tokio::runtime::Runtime,
    _dir: tempfile::TempDir,
}

impl Supervised {
    /// The host that replaces the first, once the window has seen it go.
    fn replaced(&self) -> OneHost {
        let next = a_host_on(&self.runtime);
        self.connection
            .ready(Arc::clone(&next.link), Arc::clone(&next.dial));
        next
    }
}

fn supervised() -> Supervised {
    let runtime = a_runtime();
    let first = a_host_on(&runtime);
    let connection = Arc::new(Connection::default());
    connection.ready(Arc::clone(&first.link), Arc::clone(&first.dial));
    let (dir, root) = a_project();
    Supervised {
        sessions: HostedSessions::new(Arc::clone(&connection), &root),
        connection,
        first,
        root,
        runtime,
        _dir: dir,
    }
}

#[test]
fn every_chat_in_a_host_killed_outright_ends_with_it_and_says_so() {
    let host = supervised();
    let ends = Arc::new(Mutex::new(Vec::new()));
    host.sessions.when_one_ends({
        let ends = Arc::clone(&ends);
        Arc::new(move |id, _exit| ends.lock().unwrap().push(id))
    });
    let chats: Vec<u32> = (0..20)
        .map(|_| {
            host.sessions
                .open(None, &a_shell("true"), &|_| {})
                .expect("it starts")
        })
        .collect();
    let (sink, pane) = a_pane();
    host.sessions.watch(chats[0], sink).expect("a view opens");
    let killed = Instant::now();

    host.first.killed();

    until("every chat is told it ended", || {
        ends.lock().unwrap().len() == chats.len()
    });
    assert!(killed.elapsed() < Duration::from_secs(30));
    let mut ended = ends.lock().unwrap().clone();
    ended.sort_unstable();
    assert_eq!(ended, chats, "each chat once");
    for chat in &chats {
        assert!(
            host.sessions.lost_with_its_host(*chat),
            "chat {chat} did not end with its host"
        );
        assert_eq!(host.sessions.process_id(*chat), None);
    }
    until("its pane says it ended", || {
        pane.lock().unwrap().ends_with(ENDED)
    });
    assert_eq!(host.sessions.running(), chats, "every tab stays");
}

#[test]
fn a_chat_that_ended_by_itself_did_not_end_with_its_host() {
    let host = supervised();
    let id = host
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("it starts");
    host.first.runs.last().ends(Exit::Code(0));
    until("its end is heard", || {
        host.sessions.process_id(id).is_none()
    });

    host.first.killed();
    std::thread::sleep(Duration::from_millis(100));

    assert!(!host.sessions.lost_with_its_host(id));
}

#[test]
fn a_chat_lost_with_its_host_starts_again_in_the_host_that_replaces_it() {
    let host = supervised();
    let id = host
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("it starts");
    host.first.killed();
    until("it ended with its host", || {
        host.sessions.lost_with_its_host(id)
    });
    host.connection.restarting();
    let next = host.replaced();

    // As Resume does: a new run of the chat starts, and then the one that was lost closes.
    let again = host
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("it starts again");
    host.sessions.close(id).expect("the lost one closes");

    assert_eq!(next.runs.ran().len(), 1, "in the new host");
    assert_eq!(host.sessions.running(), [again]);
    assert!(!host.sessions.lost_with_its_host(again));
    assert!(!host.sessions.lost_with_its_host(id), "kept past its close");
    assert_eq!(host.sessions.process_id(again), Some(4242));
}

#[test]
fn a_start_while_the_host_is_started_again_waits_for_the_new_one() {
    let host = supervised();
    host.first.killed();
    host.connection.restarting();

    let starting = std::thread::scope(|scope| {
        let starting = scope.spawn(|| host.sessions.open(None, &a_shell("true"), &|_| {}));
        std::thread::sleep(Duration::from_millis(200));
        let next = host.replaced();
        (starting.join().unwrap(), next)
    });

    let (started, next) = starting;
    assert!(started.is_ok(), "{started:?}");
    assert_eq!(next.runs.ran().len(), 1);
}

#[test]
fn a_project_the_host_saved_is_saved_by_the_host_that_replaces_it() {
    let host = supervised();
    let _saving = host.sessions.keep_saving(&host.root, told_nothing());
    until("the first host saves the project", || {
        host.first.savers.running() == 1
    });

    host.first.killed();
    host.connection.restarting();
    let next = host.replaced();

    until("the new host saves the project", || {
        next.savers.running() == 1
    });
    assert_eq!(next.savers.started()[0].1, host.root);
}

/// A window that shows one ask.
struct ShowsOneAsk;

impl crate::hostedasks::AsksHere for ShowsOneAsk {
    fn shown(&self) -> Option<Vec<purlis_session_protocol::asks::AskShown>> {
        Some(vec![purlis_session_protocol::asks::AskShown {
            ask: "A".into(),
            chat: 3,
            chain: Vec::new(),
            says: "Run a command: ls".into(),
            choices: Vec::new(),
            risk: None,
            since: None,
            expires: None,
            timed_out: None,
            elicits_a_secret: false,
        }])
    }

    fn carry(
        &self,
        _answer: &purlis_session_protocol::asks::AnswerToCarry,
    ) -> purlis_session_protocol::asks::AskOutcome {
        purlis_session_protocol::asks::AskOutcome::Done {}
    }
}

/// The asks `host` holds, as a client that follows them is sent them.
async fn asks_held_in(host: &OneHost) -> Vec<String> {
    let link = a_bare_link_to(host.hosting.clone(), || {})
        .await
        .expect("a link to it");
    let (client, _views, mut events) = Client::new(link);
    client
        .subscribe(session::Since::new())
        .await
        .expect("subscribed");
    client.follow_asks(None).await.expect("it follows");
    loop {
        match events.recv().await {
            Some(Told::Pushed(Pushed::Asks(snapshot))) => {
                return snapshot
                    .asks
                    .into_iter()
                    .map(|held| held.shown.ask)
                    .collect();
            }
            Some(_) => {}
            None => return Vec::new(),
        }
    }
}

#[test]
fn the_host_that_replaces_one_is_given_the_open_asks_with_nothing_asked_of_the_window() {
    let host = supervised();
    host.sessions.keeps_asks_of(Arc::new(ShowsOneAsk));
    host.sessions.asks_moved();
    until("the first host holds the ask", || {
        host.runtime.block_on(asks_held_in(&host.first)) == ["A"]
    });

    host.first.killed();
    host.connection.restarting();
    let next = host.replaced();

    until("the new host holds it", || {
        host.runtime.block_on(asks_held_in(&next)) == ["A"]
    });
}

pub(crate) fn a_runtime() -> tokio::runtime::Runtime {
    tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap()
}

#[test]
fn a_call_that_cannot_wait_never_waits_behind_another_roots_link_being_opened() {
    let runtime = a_runtime();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    );
    let (connection, window) = in_memory(hosting, &runtime);
    let ((_one, open), (_two, opening)) = (a_project(), a_project());
    connection
        .of_project(&open, PATIENCE)
        .expect("the first root's link opens");
    // From now on another link opens only once it is let go.
    let (entered, dialed) = std::sync::mpsc::channel();
    let (let_go, go) = std::sync::mpsc::channel::<()>();
    let go = Mutex::new(go);
    connection.ready(
        window,
        Arc::new(move |within, _naming| {
            let _ = entered.send(());
            let _ = go.lock().unwrap().recv_timeout(within);
            Err("held up".to_owned())
        }),
    );
    let dialer = {
        let (connection, opening) = (Arc::clone(&connection), opening.clone());
        std::thread::spawn(move || connection.of_project(&opening, PATIENCE).map(|_| ()))
    };
    dialed
        .recv_timeout(PATIENCE)
        .expect("the second root's link is being opened");

    let asked = Instant::now();
    let already = connection.of_project(&open, Duration::ZERO);
    let not_yet = connection.of_project(&opening, Duration::ZERO);
    let waited = asked.elapsed();

    let _ = let_go.send(());
    assert!(dialer.join().unwrap().is_err());
    assert!(already.is_ok(), "the open link was not answered");
    assert!(not_yet.is_err(), "a link still opening was answered");
    assert!(
        waited < Duration::from_secs(1),
        "it waited {waited:?} behind another root's link"
    );
}

#[test]
fn a_link_that_opens_after_nobody_waits_for_it_is_closed() {
    let runtime = a_runtime();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    );
    let (closed, ends) = std::sync::mpsc::channel();

    let opened = open_within(runtime.handle(), Duration::from_millis(50), async move {
        tokio::time::sleep(Duration::from_millis(300)).await;
        a_link_to(hosting, move || {
            let _ = closed.send(());
        })
        .await
    });

    assert!(opened.is_err(), "the link opened in time");
    ends.recv_timeout(PATIENCE)
        .expect("the link that opened late is still open");
}

// ---------------------------------------------------------------------------------------
// a window that comes back to a host that outlived it (#2006)
// ---------------------------------------------------------------------------------------

/// One host whose programs and confinements are stand-ins, and windows that come and go on it,
/// each over a link a test cuts as a crash of the window would.
struct Comeback {
    hosting: Hosting,
    runs: StandIns,
    /// Its browsers (#2025).
    browsers: purlis_host::standin::StandInBrowsers,
    confines: purlis_host::standin::StandInConfines,
    root: std::path::PathBuf,
    runtime: tokio::runtime::Runtime,
    _dir: tempfile::TempDir,
    _store: tempfile::TempDir,
}

/// A window on [`Comeback`]'s host: its chats, its browsers, and what cuts each of its links.
struct AWindow {
    sessions: HostedSessions,
    connection: Arc<Connection>,
    cuts: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
}

impl Comeback {
    fn new() -> Comeback {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        let runs = StandIns::default();
        let confines = purlis_host::standin::StandInConfines::default();
        let (dir, root) = a_project();
        let store = tempfile::tempdir().unwrap();
        let browsers =
            purlis_host::standin::StandInBrowsers::in_folder(store.path().join("browsers"));
        Comeback {
            hosting: Hosting::confining(
                crate::sessionhost::Composes::as_the_tests_ship(),
                confines.clone(),
                runs.clone(),
            )
            .with_browsers(browsers.clone()),
            runs,
            browsers,
            confines,
            root,
            runtime,
            _dir: dir,
            _store: store,
        }
    }

    fn window(&self) -> AWindow {
        let cuts: Arc<Mutex<Vec<tokio::task::AbortHandle>>> = Arc::default();
        let link = self
            .runtime
            .block_on(crate::behaviour::a_cuttable_link(
                self.hosting.clone(),
                Arc::clone(&cuts),
            ))
            .unwrap();
        let dial: Dial = {
            let (hosting, cuts, handle) = (
                self.hosting.clone(),
                Arc::clone(&cuts),
                self.runtime.handle().clone(),
            );
            Arc::new(move |within, _naming| {
                open_within(
                    &handle,
                    within,
                    crate::behaviour::a_cuttable_link(hosting.clone(), Arc::clone(&cuts)),
                )
            })
        };
        let connection = Arc::new(Connection::default());
        connection.ready(Arc::new(link), dial);
        AWindow {
            sessions: HostedSessions::new(Arc::clone(&connection), &self.root),
            connection,
            cuts,
        }
    }
}

impl AWindow {
    /// The window crashes: every link of its is cut, and nothing of it says goodbye.
    fn crashes(self) {
        for cut in self.cuts.lock().unwrap().iter() {
            cut.abort();
        }
        std::mem::forget(self.sessions);
    }
}

#[test]
fn a_chat_left_running_is_reattached_under_its_number_and_drawn_as_it_is_now() {
    let host = Comeback::new();
    let first = host.window();
    first
        .sessions
        .open(Some(3), &a_shell("true"), &|_| {})
        .unwrap();
    let program = host.runs.last();
    program.writes(b"before. ");
    first.crashes();
    program.writes(b"while away. ");

    let back = host.window();
    assert!(back.sessions.left_running(3));
    assert!(!back.sessions.left_running(4));
    let announced = Mutex::new(Vec::new());
    let id = back
        .sessions
        .reattach(3, &|id| announced.lock().unwrap().push(id))
        .expect("it is reattached");

    assert_eq!(id, 3);
    assert_eq!(*announced.lock().unwrap(), [3]);
    assert_eq!(back.sessions.running(), [3]);
    assert_eq!(back.sessions.process_id(3), Some(4242));
    assert!(!back.sessions.left_running(3), "reattached once");
    let (sink, seen) = a_pane();
    back.sessions.watch(3, sink).expect("a view opens");
    until("the screen as it is now is drawn", || {
        seen.lock().unwrap().contains("before. while away. ")
    });
    back.sessions.input(3, b"typed").unwrap();
    until("the typing reaches it", || program.seen().typed == b"typed");
    assert_eq!(host.runs.ran().len(), 1, "nothing was started again");
}

#[test]
fn a_chat_that_ended_with_no_window_there_is_reattached_and_told_ended() {
    let host = Comeback::new();
    let first = host.window();
    first
        .sessions
        .open(Some(2), &a_shell("true"), &|_| {})
        .unwrap();
    let program = host.runs.last();
    first.crashes();
    program.ends(Exit::Code(3));

    let back = host.window();
    let ends = Arc::new(Mutex::new(Vec::new()));
    back.sessions.when_one_ends({
        let ends = Arc::clone(&ends);
        Arc::new(move |id, exit| ends.lock().unwrap().push((id, exit)))
    });
    assert!(back.sessions.left_running(2));
    back.sessions
        .reattach(2, &|_| {})
        .expect("it is reattached");

    until("it is told ended", || !ends.lock().unwrap().is_empty());
    assert_eq!(
        *ends.lock().unwrap(),
        [(2, purlis_core::session::Exit::Code(3))]
    );
    assert_eq!(back.sessions.process_id(2), None);
    assert_eq!(back.sessions.running(), [2], "its tab stays");
}

/// #10230: whether a reattached chat's program still runs is its host's word now: yes while it
/// runs, no once it has ended, and nothing for a chat this window does not have, or once no link
/// reaches the host.
#[test]
fn whether_a_reattached_chat_still_runs_is_its_hosts_word_and_none_with_no_link() {
    let host = Comeback::new();
    let first = host.window();
    for number in [3, 4] {
        first
            .sessions
            .open(Some(number), &a_shell("true"), &|_| {})
            .unwrap();
    }
    let ends = host.runs.ran()[0].1.clone();
    first.crashes();
    let back = host.window();
    for number in [3, 4] {
        back.sessions
            .reattach(number, &|_| {})
            .expect("it is reattached");
    }

    assert_eq!(back.sessions.still_runs(3), Some(true));
    assert_eq!(back.sessions.still_runs(9), None, "no chat of this window");

    ends.ends(Exit::Code(0));
    until("the host says its program ended", || {
        back.sessions.still_runs(3) == Some(false)
    });
    assert_eq!(back.sessions.still_runs(4), Some(true), "the other runs on");

    back.connection.gone("the host is gone");
    for cut in back.cuts.lock().unwrap().iter() {
        cut.abort();
    }
    until("no link says anything of it", || {
        back.sessions.still_runs(4).is_none()
    });
}

/// #10230: a host that refuses to list its programs has not said whether a chat's runs, and this
/// machine's own host, which lists all it holds, says one it leaves out does not.
#[test]
fn a_host_that_refuses_its_list_has_not_said_whether_a_chat_runs() {
    let runtime = a_runtime();
    let host = Says::listing(
        Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        ),
        Listing::AsItsHost,
    );
    let listing = Arc::clone(&host.listing);
    let (connection, _link) = in_memory(host, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    sessions
        .open(Some(3), &a_shell("true"), &|_| {})
        .expect("it starts");
    assert_eq!(sessions.still_runs(3), Some(true));

    *listing.lock().unwrap() = Listing::Refused;
    assert_eq!(sessions.still_runs(3), None);

    *listing.lock().unwrap() = Listing::These(Vec::new());
    assert_eq!(sessions.still_runs(3), Some(false));
}

/// **A chat left in the host is read through a view of its own, never reattached, and the view
/// closes after the sweep took the chat** (#6504): what a launch keeps a finished task's screen
/// from.
#[test]
fn a_chat_left_in_the_host_is_read_without_a_reattach_and_its_view_closes_after_the_sweep() {
    let host = Comeback::new();
    let first = host.window();
    first
        .sessions
        .open(Some(3), &a_shell("true"), &|_| {})
        .unwrap();
    let program = host.runs.last();
    program.writes(b"check prod: all green");
    first.crashes();

    let back = host.window();
    let (sink, seen) = a_pane();
    let view = back
        .sessions
        .watch_left(3, sink, Box::new(|| {}))
        .expect("a view opens");
    until("its screen is drawn", || {
        seen.lock().unwrap().contains("check prod: all green")
    });
    back.sessions.close_what_was_not_reattached();
    back.sessions.unwatch_left(3, view.view);

    until("the sweep ended it", || program.seen().stopped);
    assert!(back.sessions.running().is_empty(), "never a running chat");
    assert!(
        back.sessions
            .watch_left(3, a_pane().0, Box::new(|| {}))
            .is_err(),
        "nothing left to read once it is closed"
    );
}

#[test]
fn what_no_put_back_reattached_is_closed_and_what_it_did_runs_on() {
    let host = Comeback::new();
    let first = host.window();
    for number in [1, 2] {
        first
            .sessions
            .open(Some(number), &a_shell("true"), &|_| {})
            .unwrap();
    }
    let (kept, left) = (host.runs.ran()[0].1.clone(), host.runs.ran()[1].1.clone());
    first.crashes();

    let back = host.window();
    back.sessions
        .reattach(1, &|_| {})
        .expect("it is reattached");
    back.sessions.close_what_was_not_reattached();

    until("the one nothing reattached is ended", || {
        left.seen().stopped
    });
    assert!(!kept.seen().stopped);
    assert!(!back.sessions.left_running(2));
    assert_eq!(back.sessions.running(), [1]);
}

/// #10618: a chat the project's home started is never ended for having no tab here, and where which
/// those are cannot be read, none is.
#[test]
fn what_the_projects_home_started_is_never_ended_for_having_no_tab() {
    use purlis_core::homechats;
    for unreadable in [false, true] {
        let host = Comeback::new();
        let first = host.window();
        for number in [1, 2] {
            first
                .sessions
                .open(Some(number), &a_shell("true"), &|_| {})
                .unwrap();
        }
        let (homes, left) = (host.runs.ran()[0].1.clone(), host.runs.ran()[1].1.clone());
        let id = lock(&first.sessions.running)[&1].id.clone();
        first.crashes();
        let entry = serde_json::json!({
            "v": if unreadable { 99 } else { 1 },
            "chats": [{"id": id, "number": 1, "began": true, "sandbox": "on"}],
        });
        let file = homechats::path(&host.root);
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(file, entry.to_string()).unwrap();

        let back = host.window();
        assert!(back.sessions.left_running(1), "the premise");
        back.sessions.close_what_was_not_reattached();

        if !unreadable {
            until("the one nobody knows is ended", || left.seen().stopped);
        }
        assert!(!homes.seen().stopped);
        assert_eq!(back.sessions.left_running(2), unreadable);
        assert!(back.sessions.left_running(1), "to be taken back later");
    }
}

#[test]
fn a_chats_confinement_is_reattached_and_its_proxy_heard_by_the_window_that_came_back() {
    use purlis_core::sandbox::egress::{PLAIN_PORTS, Refusals, TUNNEL_PORTS};
    use purlis_core::sandbox::plan::{Beside, Hearing, Plan};
    use purlis_core::sandbox::reach::Reach;
    let refused_by = |heard: &Arc<Mutex<Vec<String>>>| Hearing {
        network: None,
        refusals: Refusals::telling({
            let heard = Arc::clone(heard);
            Arc::new(move |host: &str, port: u16| {
                heard.lock().unwrap().push(format!("{host}:{port}"));
            })
        }),
        more: None,
        reached: None,
        asks: None,
    };
    let plan = Plan {
        reach: Reach::of(Vec::new()).written(),
        tunnel_ports: TUNNEL_PORTS.to_vec(),
        plain_ports: PLAIN_PORTS.to_vec(),
        any_port: false,
        beside: Beside::Wrapped,
        given: Vec::new(),
        forge: None,
    };
    let host = Comeback::new();
    let first = host.window();
    let heard_first = Arc::new(Mutex::new(Vec::new()));
    let confined = first
        .sessions
        .confine(&plan, refused_by(&heard_first))
        .expect("confined");
    let id = confined.held_as().expect("held in the host").to_owned();
    first
        .sessions
        .open(
            Some(4),
            &Opening {
                confinement: Some(id.clone()),
                ..a_shell("true")
            },
            &|_| {},
        )
        .unwrap();
    std::mem::forget(confined);
    first.crashes();

    let back = host.window();
    let heard_back = Arc::new(Mutex::new(Vec::new()));
    let again = back
        .sessions
        .confined_again(4, refused_by(&heard_back))
        .expect("it runs in one")
        .expect("it is reattached");
    host.confines.proxy_did(
        &id,
        purlis_session_protocol::session::SandboxTold::Refused {
            host: "tracker.example.com".into(),
            port: 443,
        },
    );

    assert_eq!(again.held_as(), Some(id.as_str()));
    until("the window that came back hears its proxy", || {
        !heard_back.lock().unwrap().is_empty()
    });
    assert_eq!(*heard_back.lock().unwrap(), ["tracker.example.com:443"]);
    assert!(!host.confines.ended(&id), "it runs on");
    assert!(
        back.sessions
            .confined_again(5, refused_by(&heard_back))
            .is_none()
    );
}

/// **What of the pools a chat's sandbox held as it started comes back with it**: the window that
/// started it says it in its launch, the host keeps it with the program, and a window that comes
/// back reads it for that chat. A chat with a proxy beside it and one with none alike; a start
/// with no sandbox says none.
#[test]
fn what_a_chats_sandbox_held_of_the_pools_comes_back_with_it_to_a_window_that_came_back() {
    use purlis_core::sandbox::egress::{PLAIN_PORTS, TUNNEL_PORTS};
    use purlis_core::sandbox::plan::{Beside, Hearing, Plan};
    use purlis_core::sandbox::reach::Reach;
    let plan = Plan {
        reach: Reach::of(Vec::new()).written(),
        tunnel_ports: TUNNEL_PORTS.to_vec(),
        plain_ports: PLAIN_PORTS.to_vec(),
        any_port: false,
        beside: Beside::Wrapped,
        given: Vec::new(),
        forge: None,
    };
    let held = vec![
        std::path::PathBuf::from("/home/op/.docker/ca.pem"),
        std::path::PathBuf::from("/home/op/.docker/key.pem"),
    ];
    let host = Comeback::new();
    let first = host.window();
    let confined = first
        .sessions
        .confine(&plan, Hearing::default())
        .expect("confined");
    let id = confined.held_as().expect("held in the host").to_owned();
    // Behind a proxy, as Codex runs.
    first
        .sessions
        .open(
            Some(4),
            &Opening {
                confinement: Some(id),
                pools_held: Some(held.clone()),
                ..a_shell("true")
            },
            &|_| {},
        )
        .unwrap();
    // With no proxy beside it, as Claude Code on its own sandbox runs; holding nothing yet.
    first
        .sessions
        .open(
            Some(5),
            &Opening {
                pools_held: Some(Vec::new()),
                ..a_shell("true")
            },
            &|_| {},
        )
        .unwrap();
    // With no sandbox.
    first
        .sessions
        .open(Some(6), &a_shell("true"), &|_| {})
        .unwrap();
    std::mem::forget(confined);
    first.crashes();

    let back = host.window();
    assert!(back.sessions.left_running(4));
    assert_eq!(back.sessions.pools_held_left(4), Some(held));
    assert_eq!(back.sessions.pools_held_left(5), Some(Vec::new()));
    assert_eq!(back.sessions.pools_held_left(6), None, "it said none");
}

/// A window that comes back puts its record back as a launch does (#2006): each chat the host
/// still runs is reattached under its number and none is started again, a chat the host no
/// longer has is started, and what the host runs that the record does not name is closed.
#[test]
fn a_record_put_back_reattaches_what_the_host_still_runs_and_starts_the_rest() {
    let host = Comeback::new();
    let first = host.window();
    for number in [1, 2] {
        first
            .sessions
            .open(Some(number), &a_shell("true"), &|_| {})
            .unwrap();
    }
    let (kept, left) = (host.runs.ran()[0].1.clone(), host.runs.ran()[1].1.clone());
    first.crashes();
    let back = host.window();
    let chats =
        crate::chats::Chats::on_host(Box::new(|_| {}), Box::new(back.sessions), host.root.clone());
    let chat = |number: u32| purlis_core::reopen::Chat {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), "true".to_owned()],
        name: format!("chat {number}"),
        number: Some(number),
        identity: purlis_core::reopen::Identity {
            id: Some(format!("01K6E8ZK6V4Q9T0N3M2B1C5D{number:02}")),
            ..Default::default()
        },
        ..Default::default()
    };
    let record = purlis_core::reopen::Record {
        chats: vec![chat(1), chat(3)],
        ..Default::default()
    };

    let open = chats.put_back(&record, SIZE);
    chats.close_what_was_not_reattached();

    let mut sessions: Vec<u32> = open.iter().map(|one| one.session).collect();
    sessions.sort_unstable();
    assert_eq!(sessions, [1, 3]);
    assert_eq!(host.runs.ran().len(), 3, "only chat 3 was started");
    until("the one the record does not name is ended", || {
        left.seen().stopped
    });
    assert!(!kept.seen().stopped, "the reattached one runs on");
}

/// Composes a start with no launch as a host's binary does, in a confinement it asks the host
/// for, and runs a stand-in (#2171).
struct ComposesConfined;

impl purlis_host::Compose for ComposesConfined {
    fn compose(
        &self,
        starting: &purlis_host::ToCompose<'_>,
    ) -> Result<purlis_core::session::Spec, String> {
        starting.beside.confine(&session::ConfinePlan {
            listed: Vec::new(),
            never: Vec::new(),
            withdrawn: Vec::new(),
            anything: false,
            tunnel_ports: vec![443],
            plain_ports: vec![80],
            any_port: false,
            beside: session::Beside::Wrapped,
            given: vec![5432],
            forge: None,
        })?;
        Ok(purlis_core::session::Spec::new("/bin/true", starting.size))
    }
}

pub(crate) fn by_its_names() -> Named {
    Named {
        forge: None,
        runner: None,
        its_code_is_there: false,
        folder: None,
        asked_to_run: crate::host::AskedToRun::default(),
        tools_allowed: None,
        tools_allowed_lines: None,
        plane_skills: false,
        chat: None,
        run: None,
        profile: Some("work".to_owned()),
        profile_held: None,
        persona: Some("steward".to_owned()),
        workspace: None,
        resume: None,
        first_message: None,
        without_sandbox: false,
        runs_on: None,
        alone: Vec::new(),
        size: SIZE,
    }
}

/// **A chat the host composes by its names is heard by the window, and its asks answered from
/// it** (#2407): what its proxy refused and asks about reaches the window's hearing, the
/// window's answer and a port withdrawn reach its confinement, and closing it lets the host end
/// it, as for a confinement the window planned.
#[test]
fn a_chat_the_host_composes_by_its_names_is_heard_by_the_window_and_answered_from_it() {
    use purlis_core::sandbox::asks::Heard;
    use purlis_core::sandbox::egress::Refusals;
    use purlis_core::sandbox::hosts::Host;
    use purlis_core::sandbox::plan::{Asking, Hearing};
    use purlis_core::sandbox::reach::By;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let confines = purlis_host::standin::StandInConfines::default();
    let hosting = Hosting::confining(ComposesConfined, confines.clone(), StandIns::default());
    let (connection, _link) = in_memory(hosting, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    let refused = Arc::new(Mutex::new(Vec::new()));
    let asked = Arc::new(Mutex::new(Vec::new()));
    let hearing = Hearing {
        network: None,
        refusals: Refusals::telling({
            let refused = Arc::clone(&refused);
            Arc::new(move |host: &str, port: u16| {
                refused.lock().unwrap().push(format!("{host}:{port}"));
            })
        }),
        more: None,
        reached: None,
        asks: Some(Asking {
            answered: None,
            tell: {
                let asked = Arc::clone(&asked);
                Arc::new(move |heard: Heard| {
                    if let Heard::Asked(targets) = heard {
                        asked.lock().unwrap().extend(targets);
                    }
                })
            },
            askable: Arc::new(|| true),
            known: Arc::new(|_| None),
        }),
    };

    let crate::host::Composed {
        confinement, ran, ..
    } = sessions
        .open_named(None, &by_its_names(), hearing, &|_| {})
        .expect("composed in the host");
    // How the host applied the sandbox to the run it composed, as its start answered (#2692).
    assert_eq!(ran, Some(session::RunSandbox::By("proxy".to_owned())));
    let confinement = confinement.expect("named to the window");
    let id = confinement.held_as().expect("held in the host").to_owned();
    confines.proxy_did(
        &id,
        session::SandboxTold::Refused {
            host: "tracker.example.com".into(),
            port: 443,
        },
    );
    confines.proxy_did(
        &id,
        session::SandboxTold::Asked {
            targets: vec!["pypi.example.com:443".into()],
        },
    );
    until("the window hears its proxy", || {
        !refused.lock().unwrap().is_empty() && !asked.lock().unwrap().is_empty()
    });
    confinement
        .asks()
        .expect("its asks are answered from the window")
        .allow(&Host::parse("pypi.example.com").unwrap(), By::Chat);
    confinement
        .withdraw_port(5432)
        .expect("withdrawn in the host");

    assert_eq!(*refused.lock().unwrap(), ["tracker.example.com:443"]);
    assert_eq!(*asked.lock().unwrap(), ["pypi.example.com:443"]);
    assert_eq!(
        confines.seen()[0].changes,
        [
            session::ReachChange::Allow {
                host: "pypi.example.com".into(),
                layer: session::Layer::Chat,
            },
            session::ReachChange::WithdrawPort { port: 5432 },
        ]
    );
    drop(confinement);
    until("the host ends it", || confines.ended(&id));
}

/// A chat started by its names whose hearing asks nobody has its confinement named to no link:
/// the window holds none of it (#2407).
#[test]
fn a_chat_started_by_its_names_with_a_hearing_that_asks_nobody_names_nothing_to_the_window() {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let confines = purlis_host::standin::StandInConfines::default();
    let hosting = Hosting::confining(ComposesConfined, confines.clone(), StandIns::default());
    let (connection, _link) = in_memory(hosting, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);

    let crate::host::Composed { confinement, .. } = sessions
        .open_named(
            None,
            &by_its_names(),
            purlis_core::sandbox::plan::Hearing::default(),
            &|_| {},
        )
        .expect("composed in the host");

    assert!(confinement.is_none());
    assert!(!confines.seen()[0].confine.asks);
}

/// **A chat started by its names tells the host the services the person allowed it alone**
/// (#2590), where the host's confinement asks this window about each it leaves out; and none
/// where nobody would be asked.
#[test]
fn a_chat_started_by_its_names_tells_the_host_what_was_allowed_it_alone_where_it_asks_the_window() {
    use purlis_core::sandbox::plan::{Asking, Hearing};
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let confines = purlis_host::standin::StandInConfines::default();
    let hosting = Hosting::confining(ComposesConfined, confines.clone(), StandIns::default());
    let (connection, _link) = in_memory(hosting, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    let alone = Named {
        runner: None,
        its_code_is_there: false,
        asked_to_run: crate::host::AskedToRun::default(),
        alone: vec![6379],
        ..by_its_names()
    };
    let asking = || Hearing {
        asks: Some(Asking {
            answered: None,
            tell: Arc::new(|_| {}),
            askable: Arc::new(|| true),
            known: Arc::new(|_| None),
        }),
        ..Hearing::default()
    };

    let crate::host::Composed { confinement, .. } = sessions
        .open_named(None, &alone, asking(), &|_| {})
        .expect("composed in the host");
    let crate::host::Composed {
        confinement: unasked,
        ..
    } = sessions
        .open_named(None, &alone, Hearing::default(), &|_| {})
        .expect("composed in the host");

    assert!(confinement.is_some());
    assert!(unasked.is_none());
    let seen = confines.seen();
    assert_eq!(seen[0].planned, purlis_host::Planned::Composed);
    assert_eq!(seen[0].alone, [6379]);
    assert!(seen[1].alone.is_empty(), "nobody would be asked about it");
}

/// A `local-ui` link to `hosting` over a line `lines` can cut.
async fn a_cuttable_link_to<H: session::Host>(
    hosting: H,
    lines: purlis_host::standin::Lines,
) -> Result<Link, String> {
    use purlis_session_protocol::auth::{Credentials, Scope};
    use purlis_session_protocol::link;

    static HELD: std::sync::LazyLock<Credentials> =
        std::sync::LazyLock::new(|| Credentials::mint().expect("credentials"));

    let (ours, theirs) = lines.line();
    let (client, served) = tokio::join!(
        link::connect(
            ours,
            session::speaks(),
            Scope::LocalUi,
            HELD.of(Scope::LocalUi)
        ),
        link::serve_any(theirs, session::speaks(), &HELD)
    );
    let served = served.map_err(|why| why.to_string())?;
    tokio::spawn(session::serve(served, hosting, None));
    client.map_err(|why| why.to_string())
}

/// A host between the window and `inner`, which says what `inner` pushes, and what the test
/// pushes through `pushes`, and leaves out a `link_back` where it is told to: a window that
/// missed one. It keeps which of its subscriptions, numbered from 0 as they were made, the
/// window let go of.
#[derive(Clone)]
pub(crate) struct Between<H> {
    inner: H,
    drops_link_back: bool,
    pub(crate) pushes: tokio::sync::broadcast::Sender<session::Pushed>,
    subscriptions: Arc<Mutex<(usize, std::collections::BTreeSet<usize>)>>,
}

impl<H> Between<H> {
    pub(crate) fn new(inner: H, drops_link_back: bool) -> Self {
        Between {
            inner,
            drops_link_back,
            pushes: tokio::sync::broadcast::channel(4096).0,
            subscriptions: Arc::default(),
        }
    }

    /// Whether the window let go of subscription `number`.
    fn let_go(&self, number: usize) -> bool {
        self.subscriptions.lock().unwrap().1.contains(&number)
    }
}

impl<H: session::Host + Clone + Send + Sync + 'static> session::Host for Between<H> {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        self.inner.call(command, peer).await
    }

    async fn elicits_a_secret(&self, chat: &str, ask: &str) -> bool {
        self.inner.elicits_a_secret(chat, ask).await
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.inner.link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        let mut from = self.inner.subscribe(since, peer).await?;
        let mut pushed_here = self.pushes.subscribe();
        let drops_link_back = self.drops_link_back;
        let subscriptions = Arc::clone(&self.subscriptions);
        let number = {
            let mut subscriptions = subscriptions.lock().unwrap();
            subscriptions.0 += 1;
            subscriptions.0 - 1
        };
        let (tell, told) = tokio::sync::mpsc::channel(8192);
        tokio::spawn(async move {
            loop {
                let pushed = tokio::select! {
                    () = tell.closed() => break,
                    pushed = from.recv() => pushed,
                    pushed = pushed_here.recv() => pushed.ok(),
                };
                let Some(pushed) = pushed else { return };
                if drops_link_back && pushed == (session::Pushed::LinkBack {}) {
                    continue;
                }
                if tell.send(pushed).await.is_err() {
                    break;
                }
            }
            subscriptions.lock().unwrap().1.insert(number);
        });
        Ok(told)
    }
}

/// A runner whose programs are stand-ins, `runs`, reached through this machine's host, which
/// relays to it (#2042): each link the relay dials runs over a line `lines` cuts.
fn a_relay_to_a_runner(runs: &StandIns, lines: &purlis_host::standin::Lines) -> purlis_host::Relay {
    let runner = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    );
    let lines = lines.clone();
    purlis_host::Relay::new(Arc::new(move || {
        Box::pin(a_cuttable_link_to(runner.clone(), lines.clone()))
    }))
}

/// A project's chats in `host`, whose programs are `runs`, over in-memory links.
fn hosted_in<H: session::Host + Clone>(host: H, runs: StandIns) -> Hosted {
    let runtime = a_runtime();
    let (connection, link) = in_memory(host, &runtime);
    let (dir, root) = a_project();
    Hosted {
        sessions: HostedSessions::new(connection, &root),
        link,
        runs,
        savers: Savers::default(),
        root,
        _dir: dir,
        _runtime: runtime,
    }
}

/// Which chats the window was told are reconnecting or reconnected, in the order it was told.
type Reconnects = Arc<Mutex<Vec<(Vec<u32>, Reconnection)>>>;

fn told_of_reconnecting(hosted: &Hosted) -> Reconnects {
    let told: Reconnects = Arc::default();
    hosted.sessions.when_reconnecting({
        let told = Arc::clone(&told);
        Arc::new(move |chats, reconnection| told.lock().unwrap().push((chats, reconnection)))
    });
    told
}

/// Every chat the window was told is reconnected, whichever word said it.
fn reconnected(told: &Reconnects) -> std::collections::BTreeSet<u32> {
    told.lock()
        .unwrap()
        .iter()
        .filter(|(_, reconnection)| *reconnection == Reconnection::Reconnected)
        .flat_map(|(chats, _)| chats.iter().copied())
        .collect()
}

/// A chat whose pane is drawn, its program having written `ready> `.
fn a_drawn_chat(hosted: &Hosted) -> (u32, Arc<Mutex<String>>) {
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    hosted.runs.last().writes(b"ready> ");
    let (sink, seen) = a_pane();
    hosted.sessions.watch(id, sink).expect("a view opens");
    until("the screen is drawn", || {
        seen.lock().unwrap().contains("ready> ")
    });
    (id, seen)
}

#[test]
fn every_chat_on_a_runner_is_reconnecting_while_its_link_is_down_and_each_is_reconnected_after() {
    let (runs, lines) = (StandIns::default(), purlis_host::standin::Lines::default());
    let hosted = hosted_in(a_relay_to_a_runner(&runs, &lines), runs);
    let told = told_of_reconnecting(&hosted);
    let (typed_in, seen) = a_drawn_chat(&hosted);
    let ends = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    let ending = hosted.runs.last();

    lines.cut();
    until(
        "every chat of the project is said to be reconnecting",
        || *told.lock().unwrap() == [(vec![typed_in, ends], Reconnection::Reconnecting)],
    );
    // A pane drawn now starts dimmed.
    assert_eq!(hosted.sessions.reconnecting(), [typed_in, ends]);
    // One chat's program ends while the link is down.
    ending.ends(Exit::Code(0));

    // What the window sends next links again, and the chat draws again from its snapshot.
    until("the runner is linked again", || {
        hosted.sessions.input(typed_in, b"typed").is_ok()
    });
    until("each chat is said to be reconnected", || {
        reconnected(&told) == [typed_in, ends].into()
    });
    assert!(hosted.sessions.reconnecting().is_empty());
    until("the screen is drawn again", || {
        seen.lock().unwrap().ends_with("ready> typed")
    });
}

#[test]
fn a_chat_whose_link_back_went_missing_is_reconnected_once_it_draws_again() {
    let (runs, lines) = (StandIns::default(), purlis_host::standin::Lines::default());
    let hosted = hosted_in(Between::new(a_relay_to_a_runner(&runs, &lines), true), runs);
    let told = told_of_reconnecting(&hosted);
    let (id, _seen) = a_drawn_chat(&hosted);

    lines.cut();
    until("the chat is said to be reconnecting", || {
        *told.lock().unwrap() == [(vec![id], Reconnection::Reconnecting)]
    });
    until("the runner is linked again", || {
        hosted.sessions.input(id, b"typed").is_ok()
    });

    until(
        "the chat is said to be reconnected as it draws again",
        || reconnected(&told) == [id].into(),
    );
    assert!(hosted.sessions.reconnecting().is_empty());
}

#[test]
fn a_chat_with_no_pane_while_its_link_was_down_is_reconnected_once_a_pane_draws_it() {
    let (runs, lines) = (StandIns::default(), purlis_host::standin::Lines::default());
    let hosted = hosted_in(Between::new(a_relay_to_a_runner(&runs, &lines), true), runs);
    let told = told_of_reconnecting(&hosted);
    let id = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .unwrap();
    hosted.runs.last().writes(b"ready> ");

    lines.cut();
    until("the chat is said to be reconnecting", || {
        *told.lock().unwrap() == [(vec![id], Reconnection::Reconnecting)]
    });
    until("the runner is linked again", || {
        hosted.sessions.input(id, b"typed").is_ok()
    });
    // Its link_back went missing, and no view of it drew: it is still dimmed.
    assert_eq!(hosted.sessions.reconnecting(), [id]);

    let (sink, seen) = a_pane();
    hosted.sessions.watch(id, sink).expect("a view opens");
    until("the screen is drawn", || {
        seen.lock().unwrap().contains("ready> ")
    });
    until("the chat is said to be reconnected", || {
        reconnected(&told) == [id].into()
    });
    assert!(hosted.sessions.reconnecting().is_empty());
}

#[test]
fn a_window_that_fell_behind_its_host_leaves_no_chat_reconnecting() {
    let runs = StandIns::default();
    let host = Between::new(
        Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            runs.clone(),
        ),
        false,
    );
    let (pushes, between) = (host.pushes.clone(), host.clone());
    let hosted = hosted_in(host, runs);
    // The window takes its time over being told the link is down: meanwhile its host pushes
    // more than it holds, so it falls behind and subscribes again from now.
    let (go_on, held) = std::sync::mpsc::channel::<()>();
    let held = Mutex::new(held);
    let told: Reconnects = Arc::default();
    hosted.sessions.when_reconnecting({
        let told = Arc::clone(&told);
        Arc::new(move |chats, reconnection| {
            if reconnection == Reconnection::Reconnecting {
                // Off the worker it holds, so the link goes on reading meanwhile.
                tokio::task::block_in_place(|| {
                    let _ = held.lock().unwrap().recv_timeout(PATIENCE);
                });
            }
            told.lock().unwrap().push((chats, reconnection));
        })
    });
    let (id, _seen) = a_drawn_chat(&hosted);

    pushes
        .send(session::Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    for seq in 1..=3000 {
        let _ = pushes.send(session::Pushed::Missed {
            device: "01J9ZZDEVICE0000000000000".into(),
            after: seq,
            resumes_at: seq + 1,
        });
    }
    // The project's link, the window's second, has let go of its subscription: it fell behind.
    until("the window falls behind", || between.let_go(1));
    go_on.send(()).unwrap();

    until("the chat is said to be reconnected", || {
        reconnected(&told) == [id].into()
    });
    assert!(hosted.sessions.reconnecting().is_empty());
}

/// A runner whose link stays down says why (#7134): the last reason its host told, which a try
/// to link again that failed changes, from when the link first went, and nothing once it is back.
#[test]
fn a_runner_link_that_stays_down_says_the_last_reason_told_until_it_is_back() {
    let runs = StandIns::default();
    let host = Between::new(
        Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            runs.clone(),
        ),
        false,
    );
    let pushes = host.pushes.clone();
    let hosted = hosted_in(host, runs);
    let (_id, _seen) = a_drawn_chat(&hosted);
    assert_eq!(hosted.sessions.link_down(), None);

    pushes
        .send(session::Pushed::LinkDown {
            why: "the link to it ended".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the link is said to be down", || {
        hosted
            .sessions
            .link_down()
            .is_some_and(|down| down.why == "the link to it ended")
    });
    let since = hosted.sessions.link_down().expect("it is down").since;
    pushes
        .send(session::Pushed::LinkDown {
            why: "the connector did not connect: Docker didn't answer".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the link is said to be down for the new reason", || {
        hosted
            .sessions
            .link_down()
            .is_some_and(|down| down.why.contains("Docker didn't answer"))
    });
    assert_eq!(
        hosted.sessions.link_down().expect("still down").since,
        since
    );

    pushes.send(session::Pushed::LinkBack {}).unwrap();
    until("the link is no longer said to be down", || {
        hosted.sessions.link_down().is_none()
    });
}

/// A runner that answered the relay with another key than the one pinned for it (#2752): its
/// chats are dimmed as for any outage, and the window is told the key changed, so it says why.
#[test]
fn a_runner_whose_key_changed_leaves_its_chats_dimmed_and_says_so() {
    let runs = StandIns::default();
    let host = Between::new(
        Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            runs.clone(),
        ),
        false,
    );
    let pushes = host.pushes.clone();
    let hosted = hosted_in(host, runs);
    let told = told_of_reconnecting(&hosted);
    let (id, _seen) = a_drawn_chat(&hosted);

    pushes
        .send(session::Pushed::LinkDown {
            why: "the runner answered with another key".into(),
            key_changed: true,
            gone: false,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the window is told the runner's key changed", || {
        *told.lock().unwrap()
            == [
                (vec![id], Reconnection::Reconnecting),
                (vec![id], Reconnection::KeyChanged),
            ]
    });
    assert_eq!(hosted.sessions.reconnecting(), [id]);
}

/// A runner removed outside purlis (#4149, #7187 Runner gone): the window is told it is gone, so
/// it offers Start again on this pool, and its chats end, not dimmed.
#[test]
fn a_runner_removed_outside_purlis_ends_its_chats_and_says_so() {
    let runs = StandIns::default();
    let host = Between::new(
        Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            runs.clone(),
        ),
        false,
    );
    let pushes = host.pushes.clone();
    let hosted = hosted_in(host, runs);
    let told = told_of_reconnecting(&hosted);
    let (id, _seen) = a_drawn_chat(&hosted);

    pushes
        .send(session::Pushed::LinkDown {
            why: "pool first's runner first was removed outside purlis".into(),
            key_changed: false,
            gone: true,
            refused: false,
            host_key_changed: false,
        })
        .unwrap();
    until("the window is told the runner is gone", || {
        *told.lock().unwrap()
            == [
                (vec![id], Reconnection::Reconnecting),
                (vec![id], Reconnection::RunnerGone),
            ]
    });
    assert!(hosted.sessions.reconnecting().is_empty());
}

/// A runner's machine that answers and refuses (#7187): its chats are dimmed as for any outage,
/// the window is told it refused, and what it says of the link is Refused, so it offers Check
/// pool and no Try now.
#[test]
fn a_runner_whose_machine_refuses_leaves_its_chats_dimmed_and_says_so() {
    let runs = StandIns::default();
    let host = Between::new(
        Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            runs.clone(),
        ),
        false,
    );
    let pushes = host.pushes.clone();
    let hosted = hosted_in(host, runs);
    let told = told_of_reconnecting(&hosted);
    let (id, _seen) = a_drawn_chat(&hosted);

    pushes
        .send(session::Pushed::LinkDown {
            why: "pool first's machine refused the sign-in".into(),
            key_changed: false,
            gone: false,
            refused: true,
            host_key_changed: false,
        })
        .unwrap();
    until("the window is told the machine refused", || {
        *told.lock().unwrap()
            == [
                (vec![id], Reconnection::Reconnecting),
                (vec![id], Reconnection::Refused),
            ]
    });
    assert_eq!(hosted.sessions.reconnecting(), [id]);
    let down = hosted.sessions.link_down().expect("the link is down");
    assert_eq!(down.state, crate::reconnecting::LinkState::Refused);
    assert!(down.why.contains("refused the sign-in"), "{}", down.why);
}

/// A runner's machine that presents another host key (#7187): its own state, not Refused. Its
/// chats are dimmed, the window is told, and the link's state is Host key changed.
#[test]
fn a_runner_whose_machine_presents_another_key_leaves_its_chats_dimmed_as_its_own_state() {
    let runs = StandIns::default();
    let host = Between::new(
        Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            runs.clone(),
        ),
        false,
    );
    let pushes = host.pushes.clone();
    let hosted = hosted_in(host, runs);
    let told = told_of_reconnecting(&hosted);
    let (id, _seen) = a_drawn_chat(&hosted);

    pushes
        .send(session::Pushed::LinkDown {
            why: "pool first's machine presented another host key".into(),
            key_changed: false,
            gone: false,
            refused: false,
            host_key_changed: true,
        })
        .unwrap();
    until("the window is told the key changed", || {
        *told.lock().unwrap()
            == [
                (vec![id], Reconnection::Reconnecting),
                (vec![id], Reconnection::HostKeyChanged),
            ]
    });
    assert_eq!(hosted.sessions.reconnecting(), [id]);
    let down = hosted.sessions.link_down().expect("the link is down");
    assert_eq!(down.state, crate::reconnecting::LinkState::HostKeyChanged);
}

/// The window's link to its own host, which relays it to a runner whose host composes each
/// harness chat in a confinement of its own (#2446): the window's sessions there, the runner's
/// confinements, and what the runner ran.
fn on_a_runner() -> (
    HostedSessions,
    purlis_host::standin::StandInConfines,
    StandIns,
    tempfile::TempDir,
    tokio::runtime::Runtime,
) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let confines = purlis_host::standin::StandInConfines::default();
    let runs = StandIns::default();
    let runner = Hosting::confining(ComposesConfined, confines.clone(), runs.clone());
    let relay = runtime.block_on(async move {
        purlis_host::Relay::new(Arc::new(move || {
            let runner = runner.clone();
            Box::pin(async move { Ok(crate::behaviour::linked_to(runner).await) })
        }))
    });
    let (connection, _link) = in_memory(relay, &runtime);
    let (dir, root) = a_project();
    let sessions = HostedSessions::on_a_runner(connection, &root);
    (sessions, confines, runs, dir, runtime)
}

/// **A chat in the window's own host can be hibernated; one on a runner cannot** (#7877): a
/// runner refuses `hibernate` from the `remote-link` link it is reached by, which lacks
/// `Power::Reattach`, so its chat is never offered the act.
#[test]
fn a_chat_here_can_be_hibernated_and_one_on_a_runner_cannot() {
    let here = hosted();
    let id = here
        .sessions
        .open(None, &a_shell("read line"), &|_| {})
        .expect("it starts here");
    assert!(here.sessions.can_hibernate(id));

    let (sessions, _confines, _runs, _dir, _runtime) = on_a_runner();
    let id = sessions
        .open(None, &a_shell("read line"), &|_| {})
        .expect("it starts on the runner");
    assert!(!sessions.can_hibernate(id));
}

/// **A harness chat on a runner is started there by its names, and its proxy's asks reach the
/// window** (#2446): the runner composes it and names its confinement to the window, through
/// the link its host relays; the window's answer and a port withdrawn reach it there, and
/// closing the chat lets the runner end it. The window's own launch of a harness is not sent to
/// a runner; a shell still starts from it.
#[test]
fn a_harness_chat_on_a_runner_is_started_there_by_its_names_and_its_asks_reach_the_window() {
    use purlis_core::sandbox::asks::Heard;
    use purlis_core::sandbox::hosts::Host;
    use purlis_core::sandbox::plan::{Asking, Hearing};
    use purlis_core::sandbox::reach::By;
    let (sessions, confines, runs, _dir, _runtime) = on_a_runner();
    let asked = Arc::new(Mutex::new(Vec::new()));
    let hearing = Hearing {
        network: None,
        asks: Some(Asking {
            answered: None,
            tell: {
                let asked = Arc::clone(&asked);
                Arc::new(move |heard: Heard| {
                    if let Heard::Asked(targets) = heard {
                        asked.lock().unwrap().extend(targets);
                    }
                })
            },
            askable: Arc::new(|| true),
            known: Arc::new(|_| None),
        }),
        ..Hearing::default()
    };
    assert!(sessions.composes_its_harness_chats());

    let crate::host::Composed {
        number: id,
        confinement,
        ..
    } = sessions
        .open_named(None, &by_its_names(), hearing, &|_| {})
        .expect("composed on the runner");
    let confinement = confinement.expect("named to the window");
    let held = confinement
        .held_as()
        .expect("held on the runner")
        .to_owned();
    confines.proxy_did(
        &held,
        session::SandboxTold::Asked {
            targets: vec!["pypi.example.com:443".into()],
        },
    );
    until("the window is asked", || !asked.lock().unwrap().is_empty());
    confinement
        .asks()
        .expect("its asks are answered from the window")
        .allow(&Host::parse("pypi.example.com").unwrap(), By::Chat);
    confinement
        .withdraw_port(5432)
        .expect("withdrawn on the runner");
    until("the runner hears the window", || {
        confines.seen()[0].changes.len() == 2
    });

    assert_eq!(*asked.lock().unwrap(), ["pypi.example.com:443"]);
    assert_eq!(
        confines.seen()[0].changes,
        [
            session::ReachChange::Allow {
                host: "pypi.example.com".into(),
                layer: session::Layer::Chat,
            },
            session::ReachChange::WithdrawPort { port: 5432 },
        ]
    );
    drop(confinement);
    sessions.close(id).expect("it closes");
    until("the runner ends it", || confines.ended(&held));

    let opted_out = Named {
        runner: None,
        its_code_is_there: false,
        without_sandbox: true,
        ..by_its_names()
    };
    let refused = sessions.open_named(None, &opted_out, Default::default(), &|_| {});
    assert_eq!(refused.err().as_deref(), Some(SANDBOXED_ON_A_RUNNER));
    let mut harness = a_shell("true");
    harness.harness = Some(purlis_core::harness::Harness::ClaudeCode);
    let refused = sessions.open(None, &harness, &|_| {});
    assert_eq!(refused, Err(COMPOSED_ON_THE_RUNNER.to_owned()));
    let ran = runs.ran().len();
    sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("a shell starts from the window's launch");
    until("the runner runs the shell", || runs.ran().len() == ran + 1);
}

/// A host between the window and `inner` that counts the holds the window sends, and refuses
/// each, in a runner's words, while the test says so.
#[derive(Clone)]
struct Holds<H> {
    inner: H,
    tried: Arc<Mutex<usize>>,
    refusing: Arc<std::sync::atomic::AtomicBool>,
}

/// What the runner says as it refuses a hold.
const NOT_THERE: &str = "that folder is not there";

impl<H> Holds<H> {
    fn new(inner: H) -> Self {
        Holds {
            inner,
            tried: Arc::default(),
            refusing: Arc::default(),
        }
    }

    fn tried(&self) -> usize {
        *self.tried.lock().unwrap()
    }
}

impl<H: session::Host + Clone + Send + Sync + 'static> session::Host for Holds<H> {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        if let session::Command::HoldProject { .. } = command {
            *self.tried.lock().unwrap() += 1;
            if self.refusing.load(Ordering::Relaxed) {
                return Err(session::Refusal {
                    code: session::NOT_ALLOWED.into(),
                    why: NOT_THERE.into(),
                    data: None,
                });
            }
        }
        self.inner.call(command, peer).await
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.inner.link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.inner.subscribe(since, peer).await
    }
}

/// A project's chats whose host says what the test pushes, through `holds`, which counts the
/// window's holds: and the project's id, as its host knows it.
fn hosted_holding() -> (Hosted, Holds<Hosting>, Between<Holds<Hosting>>, String) {
    let runs = StandIns::default();
    let holds = Holds::new(Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    ));
    let between = Between::new(holds.clone(), false);
    let hosted = hosted_in(between.clone(), runs);
    let project = purlis_core::scaffold::planefile::id_to_hold_by(&hosted.root).unwrap();
    (hosted, holds, between, project)
}

#[test]
fn a_project_a_re_link_could_not_hold_is_held_again_by_the_window() {
    let (hosted, holds, between, project) = hosted_holding();
    let (id, _seen) = a_drawn_chat(&hosted);
    let held = holds.tried();
    assert!(held > 0);

    between
        .pushes
        .send(session::Pushed::NotHeld {
            project: project.clone(),
            why: NOT_THERE.into(),
        })
        .unwrap();

    until("the window holds the project again", || {
        holds.tried() > held
    });
    // Its chats carry on, and a new one starts.
    hosted.sessions.input(id, b"typed").unwrap();
    hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("a chat starts in the project held again");
}

#[test]
fn a_project_the_runner_will_not_hold_again_is_said_to_be_not_held_in_the_runners_words() {
    let (hosted, holds, between, project) = hosted_holding();
    a_drawn_chat(&hosted);
    let held = holds.tried();
    holds.refusing.store(true, Ordering::Relaxed);

    between
        .pushes
        .send(session::Pushed::NotHeld {
            project,
            why: NOT_THERE.into(),
        })
        .unwrap();
    until("the window tries to hold the project again", || {
        holds.tried() > held
    });

    let refused = hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect_err("no chat starts in a project the runner does not hold");
    assert!(refused.starts_with(NOT_HELD), "{refused}");
    assert!(refused.contains(NOT_THERE), "{refused}");
}

/// **A project the runner would not hold again is marked until a hold of it is taken** (#2846):
/// the Pools group draws the mark, in the runner's words.
#[test]
fn a_project_the_runner_will_not_hold_again_is_marked_until_it_is_held() {
    let _marks = crate::notheld::rechecking();
    let (hosted, holds, between, project) = hosted_holding();
    a_drawn_chat(&hosted);
    let held = holds.tried();
    holds.refusing.store(true, Ordering::Relaxed);
    let marked = || {
        crate::notheld::now(None)
            .into_iter()
            .find(|one| std::path::Path::new(&one.root) == hosted.root)
    };
    assert_eq!(marked(), None);

    between
        .pushes
        .send(session::Pushed::NotHeld {
            project,
            why: NOT_THERE.into(),
        })
        .unwrap();
    until("the window tries to hold the project again", || {
        holds.tried() > held
    });
    until("the project is marked not held", || marked().is_some());
    let mark = marked().unwrap();
    assert!(mark.why.contains(NOT_THERE), "{mark:?}");
    assert!(
        !mark.why.starts_with(NOT_HELD),
        "the runner's words alone: {mark:?}"
    );

    // The runner holds it again: a chat starts, and the mark goes.
    holds.refusing.store(false, Ordering::Relaxed);
    hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("a chat starts in the project held again");
    assert_eq!(marked(), None);
}

#[test]
fn a_project_another_project_was_not_held_for_is_left_held() {
    let (hosted, holds, between, _project) = hosted_holding();
    a_drawn_chat(&hosted);
    let held = holds.tried();

    between
        .pushes
        .send(session::Pushed::NotHeld {
            project: "01J9PRJCTANOTHER0000000000".into(),
            why: NOT_THERE.into(),
        })
        .unwrap();
    std::thread::sleep(Duration::from_millis(300));
    hosted
        .sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("a chat starts");
    assert_eq!(holds.tried(), held);
}

/// Each command's word a host was told, in the order they came, with the name of each
/// `name_window`.
type HostTold = Arc<Mutex<Vec<(&'static str, Option<String>)>>>;

/// A host between the window and `inner` that keeps each name the window names itself by, and
/// the word of each command, in the order they came.
#[derive(Clone)]
struct Names<H> {
    inner: H,
    told: HostTold,
}

impl<H: session::Host + Clone + Send + Sync + 'static> session::Host for Names<H> {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        let name = match &command {
            session::Command::NameWindow { name } => Some(name.expose().to_owned()),
            _ => None,
        };
        self.told.lock().unwrap().push((command.word(), name));
        self.inner.call(command, peer).await
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.inner.link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.inner.subscribe(since, peer).await
    }
}

/// A window naming its links in `config`, on a host that keeps what it was told: its project's
/// chats, and what the host was told.
fn named_in(config: &Path, root: &Path) -> (HostedSessions, HostTold, tokio::runtime::Runtime) {
    let runtime = a_runtime();
    let host = Names {
        inner: Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        ),
        told: Arc::default(),
    };
    let told = Arc::clone(&host.told);
    let (connection, _link) = in_memory(host, &runtime);
    connection.naming_in(config.to_path_buf());
    (HostedSessions::new(connection, root), told, runtime)
}

/// Try now (#7134): the window asks the host that relays the project's link to link to its
/// runner again now, on the project's own link.
#[test]
fn try_now_asks_the_host_on_the_projects_link_to_link_again_now() {
    let config = tempfile::tempdir().unwrap();
    let (_dir, root) = a_project();
    let (sessions, told, _runtime) = named_in(config.path(), &root);
    sessions.hold().unwrap();

    sessions.link_now();

    until("the host is asked to link again now", || {
        told.lock()
            .unwrap()
            .iter()
            .any(|(word, _)| *word == "link_now")
    });
}

#[test]
fn the_window_names_each_projects_link_first_by_the_name_it_keeps_across_restarts() {
    let config = tempfile::tempdir().unwrap();
    let (_dir, root) = a_project();
    let (sessions, told, _runtime) = named_in(config.path(), &root);
    sessions.hold().unwrap();
    let first = told.lock().unwrap().clone();
    let Some(("name_window", Some(name))) = first.first().cloned() else {
        panic!("the link's first command names the window: {first:?}");
    };
    assert_eq!(name.len(), 32);
    drop(sessions);

    // The window restarts: its new link names it the same way.
    let (sessions, told, _runtime) = named_in(config.path(), &root);
    sessions.hold().unwrap();
    assert_eq!(
        told.lock().unwrap().first().cloned(),
        Some(("name_window", Some(name.clone())))
    );

    // A window that keeps its names elsewhere names itself otherwise.
    let elsewhere = tempfile::tempdir().unwrap();
    let (sessions, told, _runtime) = named_in(elsewhere.path(), &root);
    sessions.hold().unwrap();
    let other = told.lock().unwrap().first().cloned();
    assert!(
        matches!(&other, Some(("name_window", Some(other))) if *other != name),
        "{other:?}"
    );
}

/// Everything logged while it is the thread's subscriber, as text.
#[derive(Clone, Default)]
struct Logged(Arc<Mutex<String>>);

impl tracing::field::Visit for Logged {
    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0
            .lock()
            .unwrap()
            .push_str(&format!("{}={value:?}\n", field.name()));
    }
}

impl tracing::Subscriber for Logged {
    fn enabled(&self, _metadata: &tracing::Metadata<'_>) -> bool {
        true
    }

    fn new_span(&self, span: &tracing::span::Attributes<'_>) -> tracing::span::Id {
        span.record(&mut self.clone());
        tracing::span::Id::from_u64(1)
    }

    fn record(&self, _span: &tracing::span::Id, values: &tracing::span::Record<'_>) {
        values.record(&mut self.clone());
    }

    fn record_follows_from(&self, _span: &tracing::span::Id, _follows: &tracing::span::Id) {}

    fn event(&self, event: &tracing::Event<'_>) {
        event.record(&mut self.clone());
    }

    fn enter(&self, _span: &tracing::span::Id) {}

    fn exit(&self, _span: &tracing::span::Id) {}
}

/// A host that refuses the window's name, as one that holds it for another link would.
#[derive(Clone)]
struct RefusesNames(Hosting);

impl session::Host for RefusesNames {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        if let session::Command::NameWindow { .. } = command {
            return Err(session::Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "another window's link holds this name now".into(),
                data: None,
            });
        }
        self.0.call(command, peer).await
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.0.subscribe(since, peer).await
    }
}

#[test]
fn the_name_the_window_keeps_is_never_logged() {
    let config = tempfile::tempdir().unwrap();
    let (_dir, root) = a_project();
    let runtime = a_runtime();
    let (connection, _link) = in_memory(
        RefusesNames(Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        )),
        &runtime,
    );
    connection.naming_in(config.path().to_path_buf());
    let sessions = HostedSessions::new(connection, &root);

    let logged = Logged::default();
    tracing::subscriber::with_default(logged.clone(), || {
        sessions
            .hold()
            .expect("a refused name leaves the link as it was");
    });

    let name = purlis_core::windownames::name_for(config.path(), &root, &[]).unwrap();
    let logged = logged.0.lock().unwrap().clone();
    assert!(
        logged.contains("did not take the window's name"),
        "{logged}"
    );
    assert!(!logged.contains(name.expose()), "{logged}");
}

/// **A window that comes back takes back its runner chat** (#2623), over its own host's relay
/// as the window's binary links: each project root's link names the window first, before it
/// subscribes. The window that comes back names itself the same way on its new link, and acts on
/// its chat's confinement on the runner again; a window that names itself nowhere does not.
#[test]
fn a_window_that_comes_back_acts_on_its_runner_chats_confinement_again() {
    const CONFINEMENT: &str = "01J9CNFNMNT00000000000000W1";
    let runtime = a_runtime();
    let runner = Hosting::confining(
        ComposesConfined,
        purlis_host::standin::StandInConfines::default(),
        StandIns::default(),
    );
    let relay = runtime.block_on(async move {
        purlis_host::Relay::new(Arc::new(move || {
            let runner = runner.clone();
            Box::pin(async move { Ok(crate::behaviour::linked_to(runner).await) })
        }))
    });
    let config = tempfile::tempdir().unwrap();
    let (_dir, root) = a_project();
    let project = purlis_core::scaffold::planefile::id_to_hold_by(&root).unwrap();
    let hold = || session::Command::HoldProject {
        project: project.clone(),
        project_path: root.display().to_string(),
    };
    let reach = || session::Command::ReachOf {
        confinement: CONFINEMENT.into(),
    };
    // A window, naming its links or not, and its project root's link.
    let window = |named: bool| {
        let (connection, _link) = in_memory(relay.clone(), &runtime);
        if named {
            connection.naming_in(config.path().to_path_buf());
        }
        let link = connection.of_project(&root, PATIENCE).unwrap();
        link.call(hold()).expect("the runner holds the project");
        (connection, link)
    };

    let (first, link) = window(true);
    link.call(session::Command::StartProgram(Box::new(
        session::StartProgram {
            confinement: Some(CONFINEMENT.into()),
            ..session::StartProgram::of(&project, ProgramKind::Harness)
        },
    )))
    .expect("composed on the runner");
    link.call(reach())
        .expect("the window acts on its chat's confinement");
    // The window goes, and its links with it.
    drop((first, link));

    let (_unnamed, other) = window(false);
    assert!(
        other.call(reach()).is_err(),
        "a window that names itself nowhere takes nothing back"
    );
    let deadline = Instant::now() + PATIENCE;
    loop {
        // Until the host has let go of the link of the window that went, its name is held.
        let (_again, link) = window(true);
        if link.call(reach()).is_ok() {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "the window that came back never took its chat back"
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// A key's private half, kept so an identity can be made again for each link to the runner.
struct KeptKey {
    device: &'static str,
    private: purlis_session_protocol::hostlink::Zeroizing<[u8; 32]>,
}

impl KeptKey {
    fn new(device: &'static str) -> KeptKey {
        KeptKey {
            device,
            private: purlis_session_protocol::hostlink::LinkKey::generate()
                .unwrap()
                .private_half()
                .unwrap(),
        }
    }

    fn identity(&self) -> purlis_session_protocol::hostlink::Identity {
        purlis_session_protocol::hostlink::Identity {
            device: self.device.into(),
            key: purlis_session_protocol::hostlink::LinkKey::from_private(self.private.clone())
                .unwrap(),
        }
    }

    fn pinned(&self) -> purlis_session_protocol::hostlink::Pinned {
        let identity = self.identity();
        purlis_session_protocol::hostlink::Pinned {
            device: identity.device,
            key: identity.key.public(),
        }
    }
}

/// The runner's connector, in memory: each connection is answered by the runner's host.
#[derive(Clone)]
struct ToTheRunner<H = Hosting> {
    runner_host: H,
    runner: Arc<KeptKey>,
    desktop: purlis_session_protocol::hostlink::Pinned,
}

impl<H: session::Host + Clone + Send + Sync + 'static> purlis_session_protocol::hostlink::Connector
    for ToTheRunner<H>
{
    type Io = tokio::io::DuplexStream;

    fn connect(
        &self,
    ) -> std::pin::Pin<
        Box<dyn std::future::Future<Output = std::io::Result<Self::Io>> + Send + 'static>,
    > {
        let this = self.clone();
        Box::pin(async move {
            let (a, b) = tokio::io::duplex(256 * 1024);
            tokio::spawn(async move {
                if let Ok(answered) = purlis_session_protocol::hostlink::answer(
                    b,
                    purlis_session_protocol::hostlink::Handshake::THIS_BUILD,
                    &this.runner.identity(),
                    &this.desktop,
                    purlis_session_protocol::hostlink::Liveness::default(),
                )
                .await
                {
                    let _ = session::serve(answered.link, this.runner_host.clone(), None).await;
                }
            });
            Ok(a)
        })
    }
}

/// The desktop's host, relaying to `runner_host` as the runner it keeps as `builds`.
pub(crate) fn a_desktop_relaying_to(runner_host: Hosting) -> Hosting {
    let (desktop, runner) = (
        Arc::new(KeptKey::new("01JA0DESKT0P00000000000000")),
        Arc::new(KeptKey::new("01JB0RUNNER0000000000000000")),
    );
    let pinned = runner.pinned();
    let connector = ToTheRunner {
        runner_host,
        runner,
        desktop: desktop.pinned(),
    };
    let relays: purlis_host::RelaysTo = Arc::new(move |name: &str| {
        if name != "builds" {
            return Err(format!("no runner named {name} is kept on this machine"));
        }
        let (connector, desktop, pinned) =
            (connector.clone(), Arc::clone(&desktop), pinned.clone());
        Ok((
            Arc::new(move || {
                purlis_session_protocol::hostlink::keep_linked(
                    connector.clone(),
                    purlis_session_protocol::hostlink::Handshake::THIS_BUILD,
                    desktop.identity(),
                    pinned.clone(),
                    purlis_session_protocol::hostlink::Liveness::default(),
                )
            }) as purlis_host::Keep,
            format!("{name}/{name}"),
        ))
    });
    Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .relaying_with(relays)
}

/// **A window that restarts before its host has let go of its old link is relayed on a second
/// try** (#2744), through the desktop's host as it serves each link (`Routed`): the old link
/// still holds the window's name, so the first `relay_to` is refused; the window sends it once
/// more a moment later, once the old link has ended, and takes its runner chat back on that
/// link.
#[test]
fn a_window_that_restarts_quickly_is_relayed_with_its_name_on_a_second_try() {
    const CONFINEMENT: &str = "01J9CNFNMNT00000000000000W2";
    let runtime = a_runtime();
    let runner = Hosting::confining(
        ComposesConfined,
        purlis_host::standin::StandInConfines::default(),
        StandIns::default(),
    );
    let desktop = runtime.block_on(async move { a_desktop_relaying_to(runner) });
    let config = tempfile::tempdir().unwrap();
    let (_dir, root) = a_project();
    let project = purlis_core::scaffold::planefile::id_to_hold_by(&root).unwrap();
    let name = purlis_core::windownames::name_for(config.path(), &root, &[]).unwrap();
    let naming = || {
        Some(purlis_session_protocol::browsing::Secret::new(
            name.expose().to_owned(),
        ))
    };
    let hold = || session::Command::HoldProject {
        project: project.clone(),
        project_path: root.display().to_string(),
    };
    let reach = || session::Command::ReachOf {
        confinement: CONFINEMENT.into(),
    };
    let relayed = |naming| {
        let desktop = desktop.clone();
        runtime.block_on(async move {
            let link = a_bare_link_to(purlis_host::Routed::new(desktop), || {}).await?;
            HostLink::over_relayed(
                link,
                tokio::runtime::Handle::current(),
                || {},
                naming,
                Some("builds"),
            )
            .await
        })
    };

    let first = relayed(naming()).expect("the window's link is relayed");
    first.call(hold()).expect("the runner holds the project");
    first
        .call(session::Command::StartProgram(Box::new(
            session::StartProgram {
                confinement: Some(CONFINEMENT.into()),
                ..session::StartProgram::of(&project, ProgramKind::Harness)
            },
        )))
        .expect("composed on the runner");

    // The window restarts: its old link ends a moment after the new one is first refused.
    let going = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(100));
        drop(first);
    });
    let again = relayed(naming()).expect("relayed on the second try");
    going.join().unwrap();
    again.call(hold()).expect("the runner holds the project");
    again
        .call(reach())
        .expect("the window that came back takes its chat back");
}

#[test]
fn a_hosts_origin_is_taken_only_as_an_origin_and_anything_else_is_none() {
    // #2300: a runner's host could send any text; the chip is purlis's own words.
    use super::an_origin;
    let one = |said: &str| an_origin(Some(said.to_owned()));
    assert_eq!(
        one("http://localhost:5173").as_deref(),
        Some("http://localhost:5173")
    );
    assert_eq!(
        one("https://[::1]:8443").as_deref(),
        Some("https://[::1]:8443")
    );
    for forged in [
        "https://a.test on this Mac",
        "https://bank.example\u{202e}",
        "https://a.test/login?token=s3cret",
        "https://ada@a.test",
        "HTTPS://A.TEST",
        "javascript:alert(1)",
        "",
    ] {
        assert_eq!(one(forged), None, "{forged:?}");
    }
    let long = format!("https://{}.test", "a".repeat(300));
    assert_eq!(one(&long), None, "an origin too long for any page");
    assert_eq!(an_origin(None), None);
}

/// A JPEG header saying `width` by `height`, and nothing more.
fn a_jpeg_of(width: u16, height: u16) -> Vec<u8> {
    let mut jpeg = vec![0xff, 0xd8, 0xff, 0xc0, 0x00, 0x11, 0x08];
    jpeg.extend_from_slice(&height.to_be_bytes());
    jpeg.extend_from_slice(&width.to_be_bytes());
    jpeg
}

/// #3297: a pool's own limits move the window's hold with them: a wider frame and a quicker
/// pace where the pool sets them.
#[test]
fn the_window_holds_a_runner_browsers_frames_to_its_pools_own_limits() {
    let mut held = HeldFrames::to(purlis_session_protocol::browsing::LinkFrames {
        frames: 30,
        width: 1920,
    });
    let start = Instant::now();
    assert!(held.draws(&a_jpeg_of(1920, 1080), start));
    assert!(
        held.draws(&a_jpeg_of(1920, 1080), start + Duration::from_millis(30)),
        "at 30 a second, 25 ms apart is drawn"
    );
    assert!(
        !held.draws(&a_jpeg_of(1921, 1080), start + Duration::from_millis(200)),
        "wider than the pool's widest"
    );
    assert_eq!(HeldFrames::default().at_least(), Duration::from_millis(50));
}

#[test]
fn the_window_draws_a_runner_browsers_frames_only_within_the_links_caps() {
    let mut held = HeldFrames::default();
    let start = Instant::now();

    assert!(
        held.draws(&a_jpeg_of(1280, 800), start),
        "a frame within the caps"
    );
    assert!(
        !held.draws(&a_jpeg_of(1280, 800), start + Duration::from_millis(10)),
        "one sooner than the link's rate"
    );
    let later = start + Duration::from_millis(200);
    assert!(
        !held.draws(&a_jpeg_of(1920, 1080), later),
        "wider than the link's widest"
    );
    assert!(
        !held.draws(&a_jpeg_of(1280, 60_000), later),
        "higher than drawn at most"
    );
    assert!(
        !held.draws(b"not a jpeg", later),
        "no image the window can read the size of"
    );
    let mut huge = a_jpeg_of(1280, 800);
    huge.resize(MOST_HELD_FRAME_BYTES + 1, 0);
    assert!(!held.draws(&huge, later), "larger than drawn at most");
    assert!(
        held.draws(&a_jpeg_of(390, 844), later),
        "and the next within them"
    );
}

/// **A pool a chat ran on, or may have run on, without the sandbox is held untrusted by the
/// window whatever its record answers** (D-2050-27, #3702): a record of runners that cannot be
/// read is said, and the pool is still untrusted. A connection to this machine's host has no
/// pool to untrust.
#[test]
fn a_pool_a_chat_ran_on_without_the_sandbox_is_untrusted_though_its_record_cannot_be_written() {
    let config = tempfile::tempdir().unwrap();
    let folder = purlis_core::machine::dir(config.path());
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join(purlis_core::machine::RUNNERS_FILE), "not json").unwrap();
    let window = Arc::new(Connection::default());
    window.runners_in(config.path().to_path_buf());
    let ended = Arc::new(Mutex::new(Vec::<String>::new()));
    window.ending_browsers_with({
        let ended = Arc::clone(&ended);
        Arc::new(move |pool: &str| ended.lock().unwrap().push(pool.to_owned()))
    });

    assert!(window.ran_unsandboxed(&not_said()).is_ok(), "no pool");
    assert!(ended.lock().unwrap().is_empty());

    let pool = window.to_a_pool("builds");
    assert!(
        pool.ran_unsandboxed(&not_said()).is_err(),
        "its record cannot be read"
    );
    assert!(window.untrusts("builds") && pool.untrusts("builds"));
    assert!(!window.untrusts("other"));
    assert_eq!(*ended.lock().unwrap(), ["builds"]);
}

/// A runner's event log, as a stand-in keeps it: the lines a test writes into it (#3084).
#[derive(Clone, Default)]
struct RunnersLog(
    Arc<Mutex<Vec<session::Event>>>,
    /// How many of its first lines it let go of.
    Arc<std::sync::atomic::AtomicU64>,
);

const RUNNERS_DEVICE: &str = "01JB0RUNNER0000000000000000";

impl RunnersLog {
    fn write(&self, kind: &str, body: serde_json::Value) {
        let mut lines = self.0.lock().unwrap();
        let seq = lines.len() as u64 + 1;
        lines.push(session::Event {
            v: 1,
            device_id: RUNNERS_DEVICE.into(),
            seq,
            ulid: purlis_core::reopen::mint(),
            chat: Some("01K6W0RKER000000000000000B".into()),
            run: Some("01K6CHATRUN000000000000000".into()),
            parent_run: None,
            kind: kind.into(),
            body,
        });
    }
}

/// Reads a [`RunnersLog`] on from its cursor.
struct RunnersLogFrom {
    log: RunnersLog,
    after: u64,
}

impl purlis_host::ReadsLog for RunnersLogFrom {
    fn read(&mut self) -> Result<Vec<session::Pushed>, String> {
        let gone = self.log.1.load(Ordering::SeqCst);
        if self.after < gone {
            let after = std::mem::replace(&mut self.after, gone);
            return Ok(vec![session::Pushed::Missed {
                device: RUNNERS_DEVICE.into(),
                after,
                resumes_at: gone + 1,
            }]);
        }
        let lines: Vec<session::Event> = self
            .log
            .0
            .lock()
            .unwrap()
            .iter()
            .filter(|line| line.seq > self.after)
            .cloned()
            .collect();
        if let Some(last) = lines.last() {
            self.after = last.seq;
        }
        Ok(lines.into_iter().map(session::Pushed::Event).collect())
    }
}

impl purlis_host::Record for RunnersLog {
    fn record(&self, _entry: serde_json::Value) -> Result<(), String> {
        Ok(())
    }

    fn ended(&self, _ended: &purlis_host::Ended<'_>) {}

    fn log_end(&self) -> Result<(String, u64), String> {
        Ok((RUNNERS_DEVICE.into(), self.0.lock().unwrap().len() as u64))
    }

    fn read_log(&self, after: u64) -> Result<Box<dyn purlis_host::ReadsLog>, String> {
        Ok(Box::new(RunnersLogFrom {
            log: self.clone(),
            after,
        }))
    }
}

use purlis_core::runnerlines::RunnerLine;

/// The skill run `line` is.
fn the_skill_run(line: &RunnerLine) -> purlis_core::skilluse::relayed::Relayed {
    match line {
        RunnerLine::SkillRun(run) => run.clone(),
        other => panic!("no skill run: {other:?}"),
    }
}

/// **#10542: what a runner's look found while no window was linked is told once one links again**,
/// once, from the runner's own log.
#[test]
fn what_a_runners_look_found_while_no_window_was_linked_is_told_once_one_links_again() {
    const PROJECT: &str = "01J9PRJCT00000000000000000";
    let runtime = a_runtime();
    let log = RunnersLog::default();
    let runner = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .recording_with(log.clone());
    let desktop = runtime.block_on(async move { a_desktop_relaying_to(runner) });
    let config = tempfile::tempdir().expect("this machine's config home");
    let linked = |desktop: purlis_host::Hosting| {
        let config = config.path().to_path_buf();
        runtime
            .block_on(async move {
                let link = a_bare_link_to(purlis_host::Routed::new(desktop), || {}).await?;
                HostLink::over_relayed_keeping(
                    link,
                    tokio::runtime::Handle::current(),
                    || {},
                    None,
                    Some("builds"),
                    Some(&config),
                )
                .await
            })
            .expect("the window's link is relayed")
    };
    let hearing = |link: &HostLink| {
        let told: Arc<Mutex<Vec<String>>> = Arc::default();
        link.hear_runner_lines(PROJECT, {
            let told = Arc::clone(&told);
            Arc::new(move |_pool, line| match line {
                RunnerLine::Arrived(found) => {
                    assert_eq!(found.project, PROJECT);
                    told.lock().unwrap().extend(found.paths.clone());
                    Ok(())
                }
                other => panic!("no finding: {other:?}"),
            })
        });
        told
    };
    let found = |name: &str| {
        log.write(
            purlis_core::sandbox::arrived::AUDITED,
            serde_json::json!({
                "project": PROJECT,
                "root": "/data/projects/p",
                "paths": [format!("/data/projects/p/{name}")],
                "unread": [],
                "cut_short": false,
            }),
        );
    };

    let first = linked(desktop.clone());
    let told = hearing(&first);
    found(".envrc");
    until("the first is told", || !told.lock().unwrap().is_empty());
    until("how far it was told is kept", || {
        purlis_core::runnercursors::logged_up_to(config.path(), RUNNERS_DEVICE, PROJECT) == Some(1)
    });
    drop(first);
    found(".mcp.json");

    let again = linked(desktop);
    let told = hearing(&again);

    until("the one found meanwhile is told", || {
        !told.lock().unwrap().is_empty()
    });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(*told.lock().unwrap(), [".mcp.json"]);
    drop(again);
}

/// **A pool runner's chats' skill runs reach the window from the runner's own log** (SK-20b,
/// #3084): through the desktop's host, which relays the window's link to the runner, each
/// `skill.started` and `skill.ended` the runner writes is told once to whoever logs the runs of
/// the project held there, and no other line is. Seen red: the window read only a run's end.
#[test]
fn a_runners_skill_runs_are_told_once_each_from_its_log_over_the_relayed_link() {
    use purlis_core::skilluse::relayed::{Line, Relayed};
    let runtime = a_runtime();
    let log = RunnersLog::default();
    let runner = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .recording_with(log.clone());
    let desktop = runtime.block_on(async move { a_desktop_relaying_to(runner) });
    let link = runtime
        .block_on(async move {
            let link = a_bare_link_to(purlis_host::Routed::new(desktop), || {}).await?;
            HostLink::over_relayed(
                link,
                tokio::runtime::Handle::current(),
                || {},
                None,
                Some("builds"),
            )
            .await
        })
        .expect("the window's link is relayed");
    let told: Arc<Mutex<Vec<Relayed>>> = Arc::default();
    link.hear_runner_lines("01J9PRJCT00000000000000000", {
        let told = Arc::clone(&told);
        Arc::new(move |pool, line| {
            assert_eq!(pool, None, "a link knows no pool: its router says which");
            told.lock().unwrap().push(the_skill_run(line));
            Ok(())
        })
    });

    let run = "01K6SKILLRUN00000000000000";
    log.write(
        "skill.started",
        serde_json::json!({ "started_by": "skill-tool", "skill": "review", "skill_run": run }),
    );
    log.write(
        "hook.stop",
        serde_json::json!({ "skill": "review", "skill_run": run }),
    );
    log.write(
        "skill.ended",
        serde_json::json!({ "skill": "review", "skill_run": run, "ended": "turn", "ms": 5 }),
    );

    until("the run's start and end are told", || {
        told.lock().unwrap().len() >= 2
    });
    std::thread::sleep(Duration::from_millis(200));
    let told = told.lock().unwrap().clone();
    assert_eq!(told.len(), 2, "each once, and no other line: {told:?}");
    // Each is logged off the runtime as it comes, in whichever order: the log reads a run's
    // rows by its id.
    assert!(
        told.iter()
            .any(|one| matches!(one.line, Line::Started { .. })),
        "{told:?}"
    );
    assert!(
        told.iter()
            .any(|one| matches!(one.line, Line::Ended { .. })),
        "{told:?}"
    );
    assert!(told.iter().all(|one| one.run == run));
    drop(link);
}

/// **A start its runner was asked for counts as one that may have run there, however it then
/// fails** (#4781): its program may have begun and written work before the window heard, so a
/// fresh runner it made goes only on proof. One refused before it was asked ran nothing.
#[test]
fn a_start_the_runner_was_asked_for_counts_as_one_that_may_have_run_however_it_fails() {
    let (sessions, _confines, _runs, _dir, _runtime) = on_a_runner();
    let opted_out = Named {
        without_sandbox: true,
        ..by_its_names()
    };
    assert!(
        sessions
            .open_named(None, &opted_out, Default::default(), &|_| {})
            .is_err()
    );
    assert!(!opted_out.asked_to_run.was(), "refused before it was asked");

    // A program of the project's the window does not know already has number 5.
    let (link, project) = sessions.link().unwrap();
    link.call(Command::StartProgram(Box::new(StartProgram {
        number: Some(5),
        launch: Some(launch_of(&a_shell("true"), "/bin/sh".to_owned())),
        ..StartProgram::of(project, ProgramKind::Shell)
    })))
    .unwrap();
    let clashes = by_its_names();
    let failed = sessions.open_named(Some(5), &clashes, Default::default(), &|_| {});

    assert!(failed.is_err(), "{failed:?}");
    assert!(clashes.asked_to_run.was(), "asked, so it may have run");
}

/// **#4219: a runner chat's skill runs made while no window read the runner's log reach the
/// studio once a window links again**, and none it told before is told again: the link keeps, per
/// runner and project, how far it logged, and the next link reads on from there.
#[test]
fn a_runners_skill_runs_made_while_no_window_read_its_log_are_told_once_the_window_links_again() {
    use purlis_core::skilluse::relayed::Relayed;
    const PROJECT: &str = "01J9PRJCT00000000000000000";
    let runtime = a_runtime();
    let log = RunnersLog::default();
    let runner = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .recording_with(log.clone());
    let desktop = runtime.block_on(async move { a_desktop_relaying_to(runner) });
    let config = tempfile::tempdir().expect("this machine's config home");
    let linked = |desktop: purlis_host::Hosting| {
        let config = config.path().to_path_buf();
        runtime
            .block_on(async move {
                let link = a_bare_link_to(purlis_host::Routed::new(desktop), || {}).await?;
                HostLink::over_relayed_keeping(
                    link,
                    tokio::runtime::Handle::current(),
                    || {},
                    None,
                    Some("builds"),
                    Some(&config),
                )
                .await
            })
            .expect("the window's link is relayed")
    };
    let hearing = |link: &HostLink| {
        let told: Arc<Mutex<Vec<Relayed>>> = Arc::default();
        link.hear_runner_lines(PROJECT, {
            let told = Arc::clone(&told);
            Arc::new(move |_pool, line| {
                told.lock().unwrap().push(the_skill_run(line));
                Ok(())
            })
        });
        told
    };
    let ran = |run: &str| {
        log.write(
            "skill.started",
            serde_json::json!({ "started_by": "skill-tool", "skill": "review", "skill_run": run }),
        );
        log.write(
            "skill.ended",
            serde_json::json!({ "skill": "review", "skill_run": run, "ended": "turn", "ms": 5 }),
        );
    };
    let runs = |told: &Arc<Mutex<Vec<Relayed>>>| -> Vec<String> {
        told.lock()
            .unwrap()
            .iter()
            .map(|one| one.run.clone())
            .collect()
    };

    let first = linked(desktop.clone());
    let told = hearing(&first);
    ran("01K6SKILLRUNA0000000000000");
    until("the first run is told", || told.lock().unwrap().len() >= 2);
    until("how far it was logged is kept", || {
        purlis_core::runnercursors::logged_up_to(config.path(), RUNNERS_DEVICE, PROJECT) == Some(2)
    });
    drop(first);
    // The window is closed while its runner chat runs a skill.
    ran("01K6SKILLRUNB0000000000000");

    let again = linked(desktop);
    let told = hearing(&again);

    until("the run made while no window read the log is told", || {
        told.lock().unwrap().len() >= 2
    });
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(
        runs(&told),
        ["01K6SKILLRUNB0000000000000", "01K6SKILLRUNB0000000000000"],
        "the second run's start and end, and nothing of the first again"
    );
    drop(again);
}

/// **#4219: what a link let go of before a project was held on it is said, never skipped in
/// silence**, and a project held before its runner said where its log ends is told the lines
/// that come after.
#[test]
fn a_projects_hand_off_says_the_lines_let_go_past_its_cursor_and_hears_on_without_a_device() {
    use purlis_core::skilluse::relayed::{Line, Relayed};
    let run = |n: u64| Relayed {
        chat: "01K6W0RKER000000000000000B".into(),
        run: format!("01K6RUN{n:019}"),
        at_ms: 1_793_440_800_000,
        line: Line::Started {
            skill: "review".into(),
            started_by: purlis_core::skills::runs::StartedBy::SkillTool,
            level: None,
            tree: None,
        },
    };
    let telling = || {
        let told: Arc<Mutex<Vec<String>>> = Arc::default();
        let tell: crate::host::RunnerLinesHeard = {
            let told = Arc::clone(&told);
            Arc::new(move |_, line| {
                told.lock().unwrap().push(the_skill_run(line).run);
                Ok(())
            })
        };
        (told, tell)
    };

    let shared = Shared::default();
    lock(&shared.runner_log).starts_at(RUNNERS_DEVICE.into(), 0, None);
    for seq in 1..=(MOST_SKILL_LINES_HELD as u64 + 3) {
        shared.skill_line(seq, RunnerLine::SkillRun(run(seq)));
    }
    assert!(!lock(&shared.runner_log).now().missed);
    let (told, tell) = telling();
    shared.hand_off("01J9PRJCT00000000000000000", tell);
    until("the lines held are told", || {
        told.lock().unwrap().len() == MOST_SKILL_LINES_HELD
    });
    assert!(
        lock(&shared.runner_log).now().missed,
        "the three let go are said"
    );

    let unsaid = Shared::default();
    let (told, tell) = telling();
    unsaid.hand_off("01J9PRJCT00000000000000000", tell);
    lock(&unsaid.runner_log).starts_at(RUNNERS_DEVICE.into(), 0, None);
    unsaid.skill_line(1, RunnerLine::SkillRun(run(1)));
    until("a line after its device was said is told", || {
        told.lock().unwrap().len() == 1
    });
}

/// #10542: lines the runner's log let go of before this window read them may have held a finding, so
/// each project held on the link is told of the gap, where its cursor is before it.
#[test]
fn a_gap_in_a_runners_log_is_told_to_a_project_that_had_not_read_it() {
    const PROJECT: &str = "01J9PRJCT00000000000000000";
    let runtime = a_runtime();
    let log = RunnersLog::default();
    for _ in 0..3 {
        log.write("hook.stop", serde_json::json!({}));
    }
    log.1.store(2, Ordering::SeqCst);
    let config = tempfile::tempdir().expect("this machine's config home");
    purlis_core::runnercursors::keep(config.path(), RUNNERS_DEVICE, PROJECT, 1).unwrap();
    let runner = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .recording_with(log);
    let desktop = runtime.block_on(async move { a_desktop_relaying_to(runner) });
    let kept_in = config.path().to_path_buf();
    let link = runtime
        .block_on(async move {
            let link = a_bare_link_to(purlis_host::Routed::new(desktop), || {}).await?;
            HostLink::over_relayed_keeping(
                link,
                tokio::runtime::Handle::current(),
                || {},
                None,
                Some("builds"),
                Some(&kept_in),
            )
            .await
        })
        .expect("the window's link is relayed");
    let (told, tell) = told_as_words(|_| true);
    link.hear_runner_lines(PROJECT, tell);

    until("the gap is told", || !told.lock().unwrap().is_empty());
    assert_eq!(*told.lock().unwrap(), ["a gap"]);
    drop(link);
}

/// A finding of a chat's in a runner's log, naming `name`.
fn a_finding(name: &str) -> RunnerLine {
    RunnerLine::Arrived(purlis_core::sandbox::arrived::relayed::Relayed {
        chat: "01K6W0RKER000000000000000B".into(),
        project: "01J9PRJCT00000000000000000".into(),
        at: 1_793_440_800,
        paths: vec![name.into()],
        unread: Vec::new(),
        cut_short: false,
    })
}

/// What a project held on a link was told, and what tells it: each line as a word, kept where
/// `keeps` says so.
fn told_as_words(
    keeps: impl Fn(&str) -> bool + Send + Sync + 'static,
) -> (Arc<Mutex<Vec<String>>>, crate::host::RunnerLinesHeard) {
    let told: Arc<Mutex<Vec<String>>> = Arc::default();
    let tell: crate::host::RunnerLinesHeard = {
        let told = Arc::clone(&told);
        Arc::new(move |_, line| {
            let word = match line {
                RunnerLine::SkillRun(_) => "a skill run".to_owned(),
                RunnerLine::Arrived(found) => found.paths.concat(),
                RunnerLine::Missed => "a gap".to_owned(),
            };
            let kept = keeps(&word);
            told.lock().unwrap().push(word);
            kept.then_some(()).ok_or_else(|| "not now".to_owned())
        })
    };
    (told, tell)
}

/// #10542: how far a project was told its runner's log never moves past a line it did not keep: the
/// project is told from that line on again at its next hold, on this link or on a later one.
#[test]
fn a_finding_a_project_did_not_keep_is_told_again_at_its_next_hold() {
    use purlis_core::runnercursors::logged_up_to;
    const PROJECT: &str = "01J9PRJCT00000000000000000";
    let config = tempfile::tempdir().expect("this machine's config home");
    let shared = Shared::default();
    *lock(&shared.cursors) = Some(config.path().to_path_buf());
    lock(&shared.runner_log).starts_at(RUNNERS_DEVICE.into(), 0, None);
    let up_to = || logged_up_to(config.path(), RUNNERS_DEVICE, PROJECT);

    let (told, tell) = told_as_words(|word| word != ".envrc");
    shared.hand_off(PROJECT, tell);
    for (seq, name) in [(1, ".mcp.json"), (2, ".envrc"), (3, ".vscode")] {
        shared.skill_line(seq, a_finding(name));
    }
    until("each is told", || told.lock().unwrap().len() == 3);
    std::thread::sleep(Duration::from_millis(200));
    assert_eq!(up_to(), Some(1), "before the one not kept");

    let (told, tell) = told_as_words(|_| true);
    shared.hand_off(PROJECT, tell);
    until("it is told from there again", || up_to() == Some(3));
    assert_eq!(*told.lock().unwrap(), [".envrc", ".vscode"]);
    // Held once more, with nothing owed, it is told nothing twice.
    let (told, tell) = told_as_words(|_| true);
    shared.hand_off(PROJECT, tell);
    shared.skill_line(4, a_finding(".idea"));
    until("the next is told", || !told.lock().unwrap().is_empty());
    assert_eq!(*told.lock().unwrap(), [".idea"]);
}

/// #10542: no number of skill runs lets go of a finding that waits for its project's hold, and
/// findings that were let go of are told as a gap, before those still held.
#[test]
fn a_finding_is_held_apart_from_skill_runs_and_one_let_go_of_is_told_as_a_gap() {
    const PROJECT: &str = "01J9PRJCT00000000000000000";
    let run = RunnerLine::SkillRun(purlis_core::skilluse::relayed::Relayed {
        chat: "01K6W0RKER000000000000000B".into(),
        run: "01K6RUN0000000000000000000".into(),
        at_ms: 1_793_440_800_000,
        line: purlis_core::skilluse::relayed::Line::Started {
            skill: "review".into(),
            started_by: purlis_core::skills::runs::StartedBy::SkillTool,
            level: None,
            tree: None,
        },
    });
    let shared = Shared::default();
    lock(&shared.runner_log).starts_at(RUNNERS_DEVICE.into(), 0, None);
    shared.skill_line(1, a_finding(".envrc"));
    for seq in 2..=(MOST_SKILL_LINES_HELD as u64 + 3) {
        shared.skill_line(seq, run.clone());
    }
    let (told, tell) = told_as_words(|_| true);
    shared.hand_off(PROJECT, tell);
    until("the lines held are told", || {
        told.lock().unwrap().len() >= MOST_SKILL_LINES_HELD
    });
    assert_eq!(told.lock().unwrap()[0], ".envrc");

    let shared = Shared::default();
    lock(&shared.runner_log).starts_at(RUNNERS_DEVICE.into(), 0, None);
    for seq in 1..=(MOST_FINDINGS_HELD as u64 + 1) {
        shared.skill_line(seq, a_finding(&format!("{seq}/.envrc")));
    }
    let (told, tell) = told_as_words(|_| true);
    shared.hand_off(PROJECT, tell);
    until("the findings held are told", || {
        told.lock().unwrap().len() > MOST_FINDINGS_HELD
    });
    assert_eq!(told.lock().unwrap()[..2], ["a gap", "2/.envrc"]);
}

/// A hold is a runner's use as much as a skill line is: past the most cursors, an idle runner
/// still held goes after a runner gone since, which nothing holds (#5657).
#[test]
fn a_projects_hold_keeps_its_runners_cursors_from_going_before_a_gone_runners() {
    use purlis_core::runnercursors::{MOST_CURSORS, keep, logged_up_to};
    const PROJECT: &str = "01J9PRJCT00000000000000000";
    const GONE: &str = "01JB0GONE000000000000000000";
    let config = tempfile::tempdir().expect("this machine's config home");
    keep(config.path(), RUNNERS_DEVICE, PROJECT, 5).unwrap();
    for n in 0..MOST_CURSORS - 1 {
        keep(config.path(), GONE, &format!("P{n:04}"), 9_000 + n as u64).unwrap();
    }
    let shared = Shared::default();
    *lock(&shared.cursors) = Some(config.path().to_path_buf());
    lock(&shared.runner_log).starts_at(RUNNERS_DEVICE.into(), 40, Some(5));

    shared.hand_off(PROJECT, Arc::new(|_, _| Ok(())));
    let logged = Arc::new(std::sync::atomic::AtomicBool::new(false));
    shared.log(vec![SkillLogged {
        again: None,
        tell: Some((
            {
                let logged = Arc::clone(&logged);
                Arc::new(move |_, _| {
                    logged.store(true, Ordering::SeqCst);
                    Ok(())
                })
            },
            RunnerLine::SkillRun(purlis_core::skilluse::relayed::Relayed {
                chat: "01K6W0RKER000000000000000B".into(),
                run: "01K6RUN0000000000000000000".into(),
                at_ms: 1_793_440_800_000,
                line: purlis_core::skilluse::relayed::Line::Started {
                    skill: "review".into(),
                    started_by: purlis_core::skills::runs::StartedBy::SkillTool,
                    level: None,
                    tree: None,
                },
            }),
        )),
        keep: None,
    }]);
    until("the hold's keep is done", || logged.load(Ordering::SeqCst));
    keep(config.path(), "01JB1MADEAGAIN0000000000000", PROJECT, 1).unwrap();

    assert_eq!(
        logged_up_to(config.path(), RUNNERS_DEVICE, PROJECT),
        Some(5),
        "the held runner's cursor stays"
    );
    assert_eq!(logged_up_to(config.path(), GONE, "P0000"), None);
}

/// Composes a chat as a runner whose harness lacks a skill its persona names: its composition
/// tells its host so, as the core's does (#2977).
struct ComposesLacking;

impl purlis_host::Compose for ComposesLacking {
    fn compose(
        &self,
        starting: &purlis_host::ToCompose<'_>,
    ) -> Result<purlis_core::session::Spec, String> {
        starting.beside.not_there(lacking());
        Ok(purlis_core::session::Spec::new("/bin/true", starting.size))
    }
}

fn lacking() -> session::SkillsNotThere {
    session::SkillsNotThere {
        missing: vec!["superpowers:test-driven-development".into()],
        broken: vec![session::SkillNotLoaded {
            name: "half-made".into(),
            level: "project".into(),
            local: false,
            why: "it has no frontmatter".into(),
        }],
        ..Default::default()
    }
}

/// **#2977 (SK-5d): a chat a pool's runner composes comes back with the skills its persona names
/// that the runner lacks, and the runner named by its pool**, over the protocol (1.81), the same
/// for a local runner's, a Docker pool's and a k8s pool's: the window's link to each kind of
/// pool's runner is one path. A runner that lacks nothing says nothing.
#[test]
fn a_chat_a_pools_runner_composes_says_what_its_persona_names_that_the_runner_lacks() {
    for pool in ["local", "docker", "k8s"] {
        let runtime = a_runtime();
        let connection = in_memory_with_a_runner(
            Hosting::running_with(ComposesNothing, StandIns::default()),
            Hosting::running_with(ComposesLacking, StandIns::default()),
            &runtime,
        );
        let (_dir, root) = a_project();
        let sessions = HostedSessions::on_a_runner(connection.to_a_pool(pool), &root);

        let composed = sessions
            .open_named(None, &by_its_names(), Default::default(), &|_| {})
            .expect("composed on the pool's runner");

        assert_eq!(composed.skills_not_there, Some(lacking()), "{pool}");
        assert_eq!(composed.runner.as_deref(), Some(pool));
    }

    let runtime = a_runtime();
    let connection = in_memory_with_a_runner(
        Hosting::running_with(ComposesNothing, StandIns::default()),
        Hosting::confining(
            ComposesConfined,
            purlis_host::standin::StandInConfines::default(),
            StandIns::default(),
        ),
        &runtime,
    );
    let (_dir, root) = a_project();
    let sessions = HostedSessions::on_a_runner(connection.to_a_pool("builds"), &root);
    let composed = sessions
        .open_named(None, &by_its_names(), Default::default(), &|_| {})
        .expect("composed on the pool's runner");
    assert_eq!(composed.skills_not_there, None, "it lacks nothing");
}

/// **#6078: a chat's tab names a pool's runner as the window does elsewhere**: a Docker pool's
/// runner its host named as `<pool>/<runner>` (as Devices says *Runner builds-1 of pool
/// builds*); a runner its host does not name by its pool; and a cluster pool's runner by its pool
/// alone, whether the pool's shared runner (which its host names after the pool) or a chat's
/// own runner (whose name is an id made from the chat's), since the window shows neither name
/// anywhere.
#[test]
fn a_pools_runner_is_named_on_a_chats_tab_as_the_window_names_it_elsewhere() {
    assert_eq!(runner_shown("builds", Some("builds-1")), "builds/builds-1");
    assert_eq!(runner_shown("builds", None), "builds");
    assert_eq!(runner_shown("cluster", Some("cluster")), "cluster");
    assert_eq!(
        runner_shown("cluster", Some("fresh-0123456789abcdef")),
        "cluster"
    );
}

/// **#6078: a window that comes back to a runner's chat says again what it started without
/// there**, as the runner's host keeps it with the chat and answers it in `programs` (1.83),
/// for a `local`, `docker` and `k8s` pool's runner alike, named as at its start; a chat whose
/// start said none has none.
#[test]
fn a_window_that_comes_back_to_a_runners_chat_hears_what_it_started_without_there() {
    for pool in ["local", "docker", "k8s"] {
        let runtime = a_runtime();
        let runner = Hosting::running_with(ComposesLacking, StandIns::default());
        let connection = in_memory_with_a_runner(
            Hosting::running_with(ComposesNothing, StandIns::default()),
            runner.clone(),
            &runtime,
        );
        let (_dir, root) = a_project();
        let sessions = HostedSessions::on_a_runner(connection.to_a_pool(pool), &root);
        let composed = sessions
            .open_named(None, &by_its_names(), Default::default(), &|_| {})
            .expect("composed on the pool's runner");
        // The window goes, saying nothing: its chat runs on there.
        std::mem::forget(sessions);

        let connection = in_memory_with_a_runner(
            Hosting::running_with(ComposesNothing, StandIns::default()),
            runner,
            &runtime,
        );
        let back = HostedSessions::on_a_runner(connection.to_a_pool(pool), &root);
        assert!(back.left_running(composed.number), "{pool}");
        assert_eq!(
            back.skills_not_there_left(composed.number),
            Some(crate::host::RunnersLack {
                skills_not_there: lacking(),
                runner: Some(pool.to_owned()),
            }),
            "{pool}"
        );
    }
}

/// #7187 (steward ruling): a runner gone ends its chats, as a forgotten pool does, instead of
/// dimming them as a changed key does. The window is told once, and the chats are no longer held
/// dimmed.
#[test]
fn a_runner_gone_ends_its_chats_where_a_changed_key_leaves_them_dimmed() {
    let told: Reconnects = Arc::default();
    let tell: Reconnecting = {
        let told = Arc::clone(&told);
        Arc::new(move |chats, said| told.lock().unwrap().push((chats, said)))
    };
    let running: Arc<Mutex<HashMap<u32, Program>>> = Arc::default();
    for chat in [3, 5] {
        running.lock().unwrap().insert(
            chat,
            Program {
                id: format!("p{chat}"),
                process: None,
                views: Vec::new(),
                chat: None,
            },
        );
    }
    let dimmed = Arc::new(Mutex::new(Dimmed {
        tell: Some(tell),
        ..Dimmed::default()
    }));
    let heard = reconnects_of(&running, &dimmed);
    heard(Reconnect::Started("it went away".into()));
    heard(Reconnect::Gone);
    assert!(
        dimmed.lock().unwrap().chats.is_empty(),
        "no chat stays dimmed"
    );
    assert_eq!(
        told.lock().unwrap().last().cloned(),
        Some((vec![3, 5], crate::reconnecting::Reconnection::RunnerGone))
    );
    // A changed key still leaves them dimmed.
    heard(Reconnect::Started("again".into()));
    heard(Reconnect::KeyChanged);
    assert_eq!(dimmed.lock().unwrap().chats.len(), 2);
}

/// What a start came to, what each try named and whether it was the first, and the keeps taken.
type BegunOnARunner = (Result<u32, NotBegun>, Vec<(Option<String>, bool)>, usize);

/// A start [`begun_as_kept`] is given, and a runner that answers it as `answers` says in turn:
/// what each try named, and how many keeps it took.
fn begun_on_a_runner(
    held: Option<&str>,
    keep: Result<(), String>,
    mut answers: Vec<Result<u32, NotBegun>>,
) -> BegunOnARunner {
    let keeps = Arc::new(Mutex::new(0));
    let held = held.map(|digest| {
        let keeps = Arc::clone(&keeps);
        crate::host::ProfileHeld::new(digest.to_owned(), move || {
            *keeps.lock().unwrap() += 1;
            keep.clone()
        })
    });
    let mut tries = Vec::new();
    answers.reverse();
    let begun = begun_as_kept(
        StartProgram::of("/p", ProgramKind::Harness),
        held.as_ref(),
        |start, first| {
            tries.push((start.profile_held, first));
            answers.pop().expect("no more tries than answers")
        },
    );
    let keeps = *keeps.lock().unwrap();
    (begun, tries, keeps)
}

fn refused_as_changed() -> NotBegun {
    NotBegun {
        why: "the runner no longer holds the profile as kept".to_owned(),
        profile_changed: true,
    }
}

#[test]
fn a_start_on_a_runner_still_holding_the_profile_as_kept_starts_once_and_keeps_nothing() {
    let (begun, tries, keeps) = begun_on_a_runner(Some("as-kept"), Ok(()), vec![Ok(7)]);
    assert_eq!(begun.ok(), Some(7));
    assert_eq!(tries, vec![(Some("as-kept".to_owned()), true)]);
    assert_eq!(keeps, 0);
}

#[test]
fn a_start_refused_as_its_settings_changed_on_the_runner_keeps_the_profile_again_then_starts() {
    let (begun, tries, keeps) = begun_on_a_runner(
        Some("as-kept"),
        Ok(()),
        vec![Err(refused_as_changed()), Ok(7)],
    );
    assert_eq!(begun.ok(), Some(7));
    assert_eq!(
        tries,
        vec![(Some("as-kept".to_owned()), true), (None, false)],
        "the second try names nothing: the keep just put the settings back",
    );
    assert_eq!(keeps, 1);
}

#[test]
fn a_keep_again_that_fails_starts_nothing() {
    let (begun, tries, keeps) = begun_on_a_runner(
        Some("as-kept"),
        Err("the runner went away".to_owned()),
        vec![Err(refused_as_changed())],
    );
    assert_eq!(
        begun.err().map(String::from).as_deref(),
        Some("the runner went away")
    );
    assert_eq!(tries.len(), 1);
    assert_eq!(keeps, 1);
}

#[test]
fn a_start_naming_nothing_held_is_tried_once_whatever_the_runner_says() {
    let (begun, tries, keeps) = begun_on_a_runner(None, Ok(()), vec![Err(refused_as_changed())]);
    assert!(begun.is_err());
    assert_eq!(tries, vec![(None, true)]);
    assert_eq!(keeps, 0);
}

#[test]
fn a_start_asked_of_a_host_names_the_start_this_window_made() {
    // #7864: the runner's `harness_spawn` names the window's Start, so the logs join up.
    use purlis_session_protocol::steps::{StartId, starting};
    let id = StartId::parse("01JD3Q4M0R8W2ZK7A6F1B9CXYE").unwrap();
    let _held = starting(id);
    let asked = with_this_threads_start(StartProgram::of(
        "01J9PRJCT00000000000000000",
        session::ProgramKind::Harness,
    ));
    assert_eq!(asked.start.as_deref(), Some("01JD3Q4M0R8W2ZK7A6F1B9CXYE"));
}

/// A runtime whose threads log to `logged`, as this thread does while the guard is held: what a
/// test that reads `purlis::step`'s lines runs its links on.
fn logging_to(logged: &Logged) -> (tokio::runtime::Runtime, tracing::subscriber::DefaultGuard) {
    let runtime = {
        let logged = logged.clone();
        tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .on_thread_start(move || {
                // Held for the thread's life: the runtime's threads log to this test alone.
                std::mem::forget(tracing::subscriber::set_default(logged.clone()));
            })
            .build()
            .unwrap()
    };
    (runtime, tracing::subscriber::set_default(logged.clone()))
}

/// The `view_first_frame` line `logged` holds, once it holds one.
fn first_frame_in(logged: &Logged) -> String {
    let first_frame = || {
        logged
            .0
            .lock()
            .unwrap()
            .lines()
            .find(|line| line.contains("step view_first_frame"))
            .map(str::to_owned)
    };
    until("the first frame is logged", || first_frame().is_some());
    first_frame().unwrap()
}

#[test]
fn a_view_drawn_after_its_start_has_returned_names_that_start() {
    // #7864: a pane attaches once the start that made its chat has returned, so its
    // `view_first_frame` is told the Start by the link, not by the thread.
    use purlis_session_protocol::steps::{StartId, starting};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let hosted = hosted_on(runtime);
    let start = StartId::mint();
    let id = {
        let _held = starting(start.clone());
        hosted
            .sessions
            .open(None, &a_shell("true"), &|_| {})
            .unwrap()
    };
    hosted.runs.last().writes(b"ready> ");
    let (sink, seen) = a_pane();

    hosted.sessions.watch(id, sink).expect("a view opens");

    until("the screen is drawn", || {
        seen.lock().unwrap().contains("ready> ")
    });
    let line = first_frame_in(&logged);
    assert!(line.contains(&format!("start: {start}")), "{line}");
}

/// A connection to `hosting` as [`in_memory`]'s, each project link it dials saying on `gone` once
/// it has ended and told its programs so.
fn in_memory_telling_ends<H: session::Host + Clone>(
    hosting: H,
    runtime: &tokio::runtime::Runtime,
) -> (Arc<Connection>, std::sync::mpsc::Receiver<()>) {
    let window = Arc::new(
        runtime
            .block_on(a_link_to(hosting.clone(), || {}))
            .expect("the window speaks to the host"),
    );
    let (told, gone) = std::sync::mpsc::channel();
    let handle = runtime.handle().clone();
    let dial: Dial = Arc::new(move |within, naming| {
        let (hosting, told) = (hosting.clone(), told.clone());
        open_within(&handle, within, async move {
            let link = a_bare_link_to(hosting, || {}).await?;
            HostLink::over_named(
                link,
                tokio::runtime::Handle::current(),
                move || {
                    let _ = told.send(());
                },
                naming,
            )
            .await
        })
    });
    let connection = Arc::new(Connection::default());
    connection.ready(window, dial);
    (connection, gone)
}

/// The window's link to `hosting` made again on `connection`, its project links dialled anew.
fn link_again<H: session::Host + Clone>(
    connection: &Connection,
    hosting: H,
    runtime: &tokio::runtime::Runtime,
) {
    let again = Arc::new(
        runtime
            .block_on(a_link_to(hosting.clone(), || {}))
            .expect("the window speaks to the host again"),
    );
    let handle = runtime.handle().clone();
    let dial: Dial = Arc::new(move |within, naming| {
        open_within(&handle, within, a_named_link_to(hosting.clone(), naming))
    });
    connection.ready(again, dial);
}

#[test]
fn a_view_first_drawn_on_a_link_made_again_names_the_start_that_made_its_chat() {
    // #7927: the window's link to its host is made again between a chat's start and its pane's
    // first attach, so the project is held on a link of its own anew; the host still runs the
    // chat, and its `view_first_frame` still names the Start that made it.
    use purlis_session_protocol::steps::{StartId, starting};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let runs = StandIns::default();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    );
    let (connection, _gone) = in_memory_telling_ends(hosting.clone(), &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(Arc::clone(&connection), &root);
    let start = StartId::mint();
    let id = {
        let _held = starting(start.clone());
        sessions.open(None, &a_shell("true"), &|_| {}).unwrap()
    };
    runs.last().writes(b"ready> ");
    let started_on = connection.of_project(&root, PATIENCE).unwrap().id();

    link_again(&connection, hosting, &runtime);
    let (sink, seen) = a_pane();
    sessions.watch(id, sink).expect("a view opens");

    assert_ne!(
        connection.of_project(&root, PATIENCE).unwrap().id(),
        started_on,
        "the project is held on a link made again"
    );
    until("the screen is drawn", || {
        seen.lock().unwrap().contains("ready> ")
    });
    let line = first_frame_in(&logged);
    assert!(line.contains(&format!("start: {start}")), "{line}");
}

#[test]
fn a_view_first_drawn_after_the_link_its_chat_started_on_ended_names_the_start_that_made_it() {
    // #7927: as the link is made again, the one the chat was started over ends, and tells its
    // programs they ended with it before the pane attaches over the new one; the host still
    // runs the chat, and its `view_first_frame` still names the Start that made it.
    use purlis_session_protocol::steps::{StartId, starting};
    let logged = Logged::default();
    let (runtime, _logs_here) = logging_to(&logged);
    let runs = StandIns::default();
    let hosting = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        runs.clone(),
    );
    let (connection, gone) = in_memory_telling_ends(hosting.clone(), &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(Arc::clone(&connection), &root);
    let start = StartId::mint();
    let id = {
        let _held = starting(start.clone());
        sessions.open(None, &a_shell("true"), &|_| {}).unwrap()
    };
    runs.last().writes(b"ready> ");
    let started_on = connection.of_project(&root, PATIENCE).unwrap();

    link_again(&connection, hosting, &runtime);
    started_on.end();
    gone.recv_timeout(PATIENCE)
        .expect("the link the chat started on ends");
    drop(started_on);
    let (sink, seen) = a_pane();
    sessions.watch(id, sink).expect("a view opens");

    until("the screen is drawn", || {
        seen.lock().unwrap().contains("ready> ")
    });
    let line = first_frame_in(&logged);
    assert!(line.contains(&format!("start: {start}")), "{line}");
}

#[test]
fn a_start_outside_any_start_names_none() {
    let asked = with_this_threads_start(StartProgram::of(
        "01J9PRJCT00000000000000000",
        session::ProgramKind::Harness,
    ));
    assert_eq!(asked.start, None);
}

/// The outcome the start's step ends on, for `answer`.
fn start_step_said(answer: Result<Answer, session::Refusal>) -> &'static str {
    use purlis_session_protocol::steps::{Name, Times, begin};
    let times = Times::default();
    let _ = start_step_ends(begin(Name::StartProgramCall).timed(&times), answer);
    let taken = times.taken();
    assert_eq!(taken.len(), 1, "{taken:?}");
    taken[0].outcome
}

fn refused_as(code: &str) -> Result<Answer, session::Refusal> {
    Err(session::Refusal {
        code: code.into(),
        why: "said".into(),
        data: None,
    })
}

/// **A start its host's relay had no answer to ends `gave_up`, never `refused`** (#3833, in line
/// with #7236): the relay sent it on, so the runner may have started it, and a start that worked
/// is never logged as refused. A runner's own refusal, `not_started` among them, stays `refused`.
#[test]
fn a_start_the_relay_had_no_answer_to_ends_as_given_up_and_a_refused_one_as_refused() {
    assert_eq!(
        start_step_said(refused_as(session::NOT_ANSWERED)),
        "gave_up"
    );
    assert_eq!(start_step_said(refused_as(session::NOT_STARTED)), "refused");
    assert_eq!(start_step_said(Ok(Answer::Done)), "done");
}

/// **A start refused as not answered may have run** (#3833): it is not among the refusals that
/// say nothing started, so its runner counts as one a chat may have run on without the sandbox
/// (D-2050-27) and its start stays asked to run (#4781). `not_started` keeps its one meaning.
#[test]
fn a_start_refused_as_not_answered_may_have_run_and_one_refused_not_started_did_not() {
    assert!(!says_nothing_started(session::NOT_ANSWERED));
    assert!(says_nothing_started(session::NOT_STARTED));
}

#[test]
fn an_early_end_past_the_most_kept_lets_the_oldest_go_and_keeps_the_newest() {
    let mut views = Views::default();
    let most = u32::try_from(MOST_EARLY_VIEW_ENDS).expect("the most fits a view's number");
    for view in 0..=most {
        views.keep_early_end(view);
    }
    assert_eq!(views.ended_early.len(), MOST_EARLY_VIEW_ENDS);
    assert!(!views.ended_early.contains(&0), "the oldest end is let go");
    assert!(
        views.ended_early.contains(&(most - 1)) && views.ended_early.contains(&most),
        "an end whose attach's answer may still be on its way is kept"
    );
}

/// **Past [`MOST_UNCLAIMED_ENDS`] only the oldest end nobody waits for is let go of** (#8733):
/// an end heard a moment before its follower asks is still told it, as the follower of a browser
/// left for want of a driver asks only once the put back is over.
#[test]
fn past_the_most_unclaimed_ends_only_the_oldest_is_let_go_of() {
    let mut unclaimed = UnclaimedEnds::default();
    for program in 0..=MOST_UNCLAIMED_ENDS {
        unclaimed.keep(program.to_string(), Exit::Code(0));
    }

    assert!(!unclaimed.holds("0"), "the oldest is let go of");
    assert!(unclaimed.holds("1"), "the next oldest is kept");
    assert_eq!(
        unclaimed.take(&MOST_UNCLAIMED_ENDS.to_string()),
        Some(Exit::Code(0)),
        "the newest is told to its follower"
    );
    assert_eq!(unclaimed.take("1"), Some(Exit::Code(0)));
    assert_eq!(unclaimed.take("1"), None, "an end is told once");
}

/// **The ends a link hears pushed and those a window hears as it comes back are bounded as one**
/// (#8733, #8805): past [`MOST_UNCLAIMED_ENDS`] ends heard with nobody waiting, through `hear`,
/// one more heard as the window comes back (`HostLink::ended_before`) lets the oldest go, and the
/// newest is still told to a follower who asks.
#[test]
fn ends_heard_pushed_and_as_the_window_comes_back_let_the_oldest_go_past_the_most_kept() {
    let runtime = a_runtime();
    let link = runtime
        .block_on(a_link_to(
            Says::ending(
                Hosting::running_with(ComposesNothing, StandIns::default()),
                MOST_UNCLAIMED_ENDS,
            ),
            || {},
        ))
        .expect("the window speaks to the host");
    let newest_pushed = (MOST_UNCLAIMED_ENDS - 1).to_string();
    until("every end pushed is kept", || {
        lock(&link.shared.unclaimed_ends).holds(&newest_pushed)
    });
    assert!(lock(&link.shared.unclaimed_ends).holds("0"));

    link.ended_before("came-back", Exit::Code(0));

    let mut unclaimed = lock(&link.shared.unclaimed_ends);
    assert!(!unclaimed.holds("0"), "the oldest is let go of");
    assert!(unclaimed.holds("1"), "the next oldest is kept");
    assert_eq!(unclaimed.take("came-back"), Some(Exit::Code(0)));
}

/// What a [`Says`] host answers a look at a project's programs with.
#[derive(Clone)]
enum Listing {
    /// As the host it stands in front of answers.
    AsItsHost,
    /// These: as a host answers a link it does not know the window of (nothing), or an older
    /// window (no browsers), or a host that started again (nothing).
    These(Vec<session::HeldProgram>),
    /// Refused, as a runner that does not say its programs refuses it.
    Refused,
}

/// **A host that says what a test sets** (#8805, #8851): it answers each look at a project's
/// programs as `listing` holds now, and tells, as the window subscribes, that programs `0` to
/// `ends - 1` ended, in that order, with nobody waiting for any, then whatever `pushes` sends.
#[derive(Clone)]
struct Says<H> {
    inner: H,
    listing: Arc<Mutex<Listing>>,
    /// How many times a project's programs were asked for.
    asked: Arc<AtomicU32>,
    ends: usize,
    pushes: tokio::sync::broadcast::Sender<session::Pushed>,
}

impl<H> Says<H> {
    fn listing(inner: H, listing: Listing) -> Self {
        Says {
            inner,
            listing: Arc::new(Mutex::new(listing)),
            asked: Arc::default(),
            ends: 0,
            pushes: tokio::sync::broadcast::channel(16).0,
        }
    }

    fn ending(inner: H, ends: usize) -> Self {
        Says {
            ends,
            ..Says::listing(inner, Listing::AsItsHost)
        }
    }
}

impl<H: session::Host + Clone + Send + Sync + 'static> session::Host for Says<H> {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        let listing = self.listing.lock().unwrap().clone();
        if matches!(command, session::Command::ProgramsOf { .. }) {
            self.asked.fetch_add(1, Ordering::SeqCst);
        }
        match (command, listing) {
            (session::Command::ProgramsOf { .. }, Listing::These(listed)) => {
                Ok(Answer::Programs(listed))
            }
            (session::Command::ProgramsOf { .. }, Listing::Refused) => Err(session::Refusal {
                code: "unknown".into(),
                why: "this host does not say".into(),
                data: None,
            }),
            (command, _) => self.inner.call(command, peer).await,
        }
    }

    async fn link_ended(&self, peer: &session::Peer) {
        self.inner.link_ended(peer).await;
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        let _inner = self.inner.subscribe(since, peer).await?;
        let (pushing, pushed) = tokio::sync::mpsc::channel(self.ends.max(1));
        for program in 0..self.ends {
            pushing
                .send(session::Pushed::Ended {
                    program: program.to_string(),
                    run: None,
                    exit: Exit::Code(0),
                })
                .await
                .expect("the window reads");
        }
        let mut pushes = self.pushes.subscribe();
        tokio::spawn(async move {
            // Kept open while the link is, as a host's pushes are.
            while let Ok(pushed) = pushes.recv().await {
                if pushing.send(pushed).await.is_err() {
                    return;
                }
            }
            std::future::pending::<()>().await;
        });
        Ok(pushed)
    }
}

/// A browser program `program` as a host lists it, `exit` where it ended.
fn a_listed_browser(program: &str, exit: Option<Exit>) -> session::HeldProgram {
    session::HeldProgram {
        program: program.into(),
        kind: session::ProgramKind::Browser,
        number: 0,
        process: exit.is_none().then_some(4343),
        run: None,
        exit,
        confined: None,
        plan: None,
        sandbox: None,
        cols: 1280,
        rows: 800,
        driver: None,
        note: None,
        logins: Vec::new(),
        prompt_key: None,
        armed_skills: None,
        skills_not_there: None,
        pools_held: None,
        start_policy: None,
    }
}

/// **A program its host does not list is told ended only where the host lists all it holds**
/// (#8805): a host closes, hibernates or forgets as it quits or starts again a program it no
/// longer lists, but lists nothing to a link it does not know the window of and no browser to an
/// older window, so there a browser it leaves out may still run. One listed is as it is listed.
#[test]
fn a_program_its_host_leaves_out_has_ended_only_where_it_lists_all_it_holds() {
    use purlis_session_protocol::version::Version;
    let older = Version {
        major: 1,
        minor: 38,
    };
    let now = session::KNOWS_BROWSERS_TAKEN_BACK;
    assert!(lists_all_it_holds(now, false, false), "this machine's host");
    assert!(
        lists_all_it_holds(now, true, true),
        "a runner the window named itself to"
    );
    assert!(
        !lists_all_it_holds(now, true, false),
        "a runner it is unnamed to"
    );
    assert!(!lists_all_it_holds(older, false, false), "an older host");

    let listed = [
        a_listed_browser("runs", None),
        a_listed_browser("ended", Some(Exit::Code(0))),
    ];
    for lists_all in [true, false] {
        assert!(!listed_as_ended(&listed, "runs", lists_all));
        assert!(listed_as_ended(&listed, "ended", lists_all));
        assert_eq!(listed_as_running(&listed, "runs", lists_all), Some(true));
        assert_eq!(listed_as_running(&listed, "ended", lists_all), Some(false));
    }
    assert_eq!(listed_as_running(&listed, "left-out", true), Some(false));
    assert_eq!(
        listed_as_running(&listed, "left-out", false),
        None,
        "nor is it said to run"
    );
    assert!(listed_as_ended(&listed, "left-out", true));
    assert!(
        !listed_as_ended(&listed, "left-out", false),
        "unknown is never ended"
    );
}

/// **A program a host that started again no longer lists is told ended** (#8805): it forgot
/// every program as it quit, and tells no new link of their ends.
#[test]
fn a_program_a_host_that_started_again_lists_no_more_is_told_ended() {
    let runtime = a_runtime();
    let link = runtime
        .block_on(a_link_to(
            Says::listing(
                Hosting::running_with(ComposesNothing, StandIns::default()),
                Listing::These(Vec::new()),
            ),
            || {},
        ))
        .expect("the window speaks to the host");
    assert!(link.lists_all_it_holds);
    link.now_holds("project");
    let told = Arc::new(AtomicBool::new(false));

    link.told_if_it_ended(
        "project".to_owned(),
        "forgotten".to_owned(),
        TellOnce::new(Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        })),
    );

    until("the follower is told the browser ended", || {
        told.load(Ordering::SeqCst)
    });
}

/// **A host that refused to list a project's programs is asked again as the link comes back**
/// (#8851): before, a refusal left the follower waiting until the window quit.
#[test]
fn a_host_that_refused_to_list_is_asked_again_as_the_link_comes_back() {
    let runtime = a_runtime();
    let host = Says::listing(
        Hosting::running_with(ComposesNothing, StandIns::default()),
        Listing::Refused,
    );
    let (listing, asked, pushes) = (
        Arc::clone(&host.listing),
        Arc::clone(&host.asked),
        host.pushes.clone(),
    );
    let link = runtime
        .block_on(a_link_to(host, || {}))
        .expect("the window speaks to the host");
    link.now_holds("project");
    let told = Arc::new(AtomicBool::new(false));
    link.told_if_it_ended(
        "project".to_owned(),
        "forgotten".to_owned(),
        TellOnce::new(Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        })),
    );
    until("the host is asked, and refuses", || {
        asked.load(Ordering::SeqCst) == 1
    });
    *listing.lock().unwrap() = Listing::These(Vec::new());

    pushes.send(session::Pushed::LinkBack {}).unwrap();

    until("the follower is told the browser ended", || {
        told.load(Ordering::SeqCst)
    });
    assert_eq!(
        asked.load(Ordering::SeqCst),
        2,
        "told by the ask as the link came back, the refusal having said nothing"
    );
}

/// **A followed end is asked of the host again as its project is held anew after NotHeld**
/// (#8851, D-8851-1): the runner that started again forgot the browser.
#[test]
fn a_followed_end_is_asked_again_as_its_project_is_held_anew_after_not_held() {
    let runtime = a_runtime();
    let host = Says::listing(
        Hosting::running_with(ComposesNothing, StandIns::default()),
        Listing::These(vec![a_listed_browser("browser", None)]),
    );
    let (listing, asked, pushes) = (
        Arc::clone(&host.listing),
        Arc::clone(&host.asked),
        host.pushes.clone(),
    );
    let link = runtime
        .block_on(a_link_to(host, || {}))
        .expect("the window speaks to the host");
    link.now_holds("project");
    let told = Arc::new(AtomicBool::new(false));
    link.told_if_it_ended(
        "project".to_owned(),
        "browser".to_owned(),
        TellOnce::new(Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        })),
    );
    until("the host is asked, and lists it running", || {
        asked.load(Ordering::SeqCst) == 1
    });
    pushes
        .send(session::Pushed::NotHeld {
            project: "project".into(),
            why: "the runner started again".into(),
        })
        .unwrap();
    until("the project is held no more", || {
        !lock(&link.shared.held).projects.contains("project")
    });
    *listing.lock().unwrap() = Listing::These(Vec::new());

    link.now_holds("project");

    until("the follower is told the browser ended", || {
        told.load(Ordering::SeqCst)
    });
    assert_eq!(asked.load(Ordering::SeqCst), 2);
}

/// **A follower whose connection has gone is told its program ended** (#8851): no link of that
/// connection will be opened again, so before, it waited until the window quit.
#[test]
fn a_followed_end_whose_connection_has_gone_is_told() {
    let told = Arc::new(AtomicBool::new(false));
    FollowedEnd {
        connection: std::sync::Weak::new(),
        root: PathBuf::from("/nowhere"),
        stays_on: std::sync::Weak::new(),
        project: None,
        program: "browser".to_owned(),
        runner: None,
        tell: TellOnce::new(Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        })),
    }
    .over_the_link_open_now();

    assert!(told.load(Ordering::SeqCst));
}

/// **A project is held on a link no more once its host says it is not, or the link ends**
/// (#8805): an end followed over it is asked of the host only once the project is held again.
#[test]
fn a_project_is_held_on_a_link_no_more_once_not_held_or_once_the_link_ends() {
    let runtime = a_runtime();
    let host = Says::listing(
        Hosting::running_with(ComposesNothing, StandIns::default()),
        Listing::These(Vec::new()),
    );
    let pushes = host.pushes.clone();
    let link = runtime
        .block_on(a_link_to(host, || {}))
        .expect("the window speaks to the host");
    link.now_holds("project");
    assert!(lock(&link.shared.held).projects.contains("project"));

    pushes
        .send(session::Pushed::NotHeld {
            project: "project".into(),
            why: "the runner started again".into(),
        })
        .unwrap();
    until("the project is held no more", || {
        !lock(&link.shared.held).projects.contains("project")
    });

    link.now_holds("project");
    link.end();
    until("nothing is held on a link that ended", || {
        lock(&link.shared.held).projects.is_empty()
    });
}

/// **A link to a host older than 1.39 is no link its host lists every browser to** (#8805, #2025):
/// a browser it leaves out is not told ended.
#[test]
fn a_link_to_an_older_host_lists_not_all_it_holds() {
    let runtime = a_runtime();
    let link = runtime
        .block_on(async {
            let older = purlis_session_protocol::version::Speaks::new([
                purlis_session_protocol::version::Version {
                    major: 1,
                    minor: 38,
                },
            ]);
            let (a, b) = tokio::io::duplex(1 << 20);
            let client = a_bare_link_speaking(
                a,
                b,
                Hosting::running_with(ComposesNothing, StandIns::default()),
                || {},
                older,
                session::speaks(),
            )
            .await?;
            HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
        })
        .expect("the window speaks to the host");

    assert_eq!(link.version().minor, 38);
    assert!(!link.lists_all_it_holds);
}

/// #10619: this machine's own host of a version that knows them, and no runner's, whatever it says.
#[test]
fn what_this_window_masks_is_for_this_machines_own_host_alone() {
    let knows = session::KNOWS_MASKS;
    let older = purlis_session_protocol::version::Version {
        minor: knows.minor - 1,
        ..knows
    };
    assert!(may_be_given_masks(knows, false));
    assert!(!may_be_given_masks(older, false));
    for version in [older, knows] {
        assert!(!may_be_given_masks(version, true), "a runner's");
    }
}

/// #2226: by the id of the run, so one started since goes on.
#[test]
fn a_run_ended_by_its_id_ends_at_the_host_and_no_other_does() {
    let hosted = hosted();
    let open = || {
        let id = hosted.sessions.open(None, &a_shell("true"), &|_| {});
        (id.expect("a chat starts"), hosted.runs.last())
    };
    let (first, ends) = open();
    let (second, goes_on) = open();
    let run = hosted.sessions.program_of(first).expect("its run");
    assert_ne!(hosted.sessions.program_of(second), Some(run.clone()));

    hosted.sessions.ends_program(&run);

    until("the host ends that run", || ends.seen().stopped);
    // And again, once it has ended: nothing else is ended for it.
    hosted.sessions.ends_program(&run);
    let (_third, started_since) = open();
    assert!(!goes_on.seen().stopped);
    assert!(!started_since.seen().stopped);
}

/// #2226: the host says that what a project's home holds moved, and the window asks it what.
#[test]
fn a_home_that_moved_is_asked_what_it_holds_and_another_project_s_is_not() {
    let runtime = a_runtime();
    let hosting = Hosting::hearing_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
        HooksHeard::default(),
    );
    let between = Between::new(hosting, false);
    let (_dir, root) = a_project();
    let (_link, hooks, sessions, _moved) = a_window_of(&between, &root, &runtime);
    sessions
        .open(None, &a_shell("true"), &|_| {})
        .expect("a chat starts in the held project");
    let relayed = hooks.relayed_from_the_host().expect("relayed");
    let woken = relayed.home().wakes_for_tests();
    let moves = |project: String| {
        let moved = session::Pushed::HomeMoved { project };
        between.pushes.send(moved).expect("the window listens");
    };

    moves("01J9PRJCTANOTHER0000000000".to_owned());
    assert!(woken.recv_timeout(Duration::from_millis(300)).is_err());
    assert!(!relayed.home().is_to_ask_what_moved());

    moves(purlis_core::scaffold::planefile::id_to_hold_by(&root).unwrap());
    woken
        .recv_timeout(PATIENCE)
        .expect("the home is asked what it holds");
    // Asked though this window has nothing new to tell it.
    assert!(relayed.home().is_to_ask_what_moved());
}

/// A host that answers each telling as one that takes masks does, and keeps whether it was given any.
#[derive(Clone)]
struct TakesMasks {
    host: Hosting,
    given: Arc<Mutex<Vec<bool>>>,
}

impl session::Host for TakesMasks {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        if let session::Command::TellHome { masks, .. } = &command {
            self.given.lock().unwrap().push(masks.is_some());
            let holds = purlis_core::decider::HomeHolds {
                lines_ended: Some(4),
                since: Some(9),
                ..Default::default()
            };
            return Ok(Answer::HomeHolds(serde_json::to_value(holds).unwrap()));
        }
        self.host.call(command, peer).await
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.host.subscribe(since, peer).await
    }
}

/// #10619: what a runner's host says of the masks it takes is not heard, and it is given none; this
/// machine's own is heard, and given them.
#[test]
fn a_runners_host_that_says_it_takes_masks_is_given_none_and_not_heard_to_say_so() {
    let runtime = a_runtime();
    for on_a_pool in [false, true] {
        let given = Arc::<Mutex<Vec<bool>>>::default();
        let host = TakesMasks {
            host: Hosting::running_with(ComposesNothing, StandIns::default()),
            given: Arc::clone(&given),
        };
        let mut link = runtime
            .block_on(async {
                let (a, b) = tokio::io::duplex(1 << 20);
                let speaks = session::speaks;
                let client = a_bare_link_speaking(a, b, host, || {}, speaks(), speaks()).await?;
                HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
            })
            .expect("the window speaks to the host");
        link.pool = on_a_pool.then(|| "a-pool".to_owned());
        let link = Arc::new(link);
        let tells = home_teller(&link, "project");

        let holds = tells(purlis_core::decider::Telling::default(), None).expect("it is told");

        let heard = (holds.lines_ended, holds.since);
        let list = purlis_core::secrets::seen::given::Masks::default().as_a_list(None);
        let taken = tells(
            purlis_core::decider::Telling::default(),
            Some(&list.parts[0]),
        );
        if on_a_pool {
            assert_eq!(heard, (None, None));
            assert!(taken.is_err());
            assert_eq!(*given.lock().unwrap(), [false]);
        } else {
            assert_eq!(heard, (Some(4), Some(9)));
            assert!(taken.is_ok());
            assert_eq!(*given.lock().unwrap(), [false, true]);
        }
    }
}

/// A host that gives the part it is asked for of whatever list it is asked of, and keeps what it was
/// asked.
#[derive(Clone)]
struct GivesMasks {
    host: Hosting,
    asked: Arc<Mutex<Vec<(String, usize)>>>,
}

impl session::Host for GivesMasks {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        if let session::Command::HomeMasks { list, at, .. } = &command {
            self.asked.lock().unwrap().push((list.clone(), *at));
            let list = purlis_core::secrets::seen::given::Masks::default().as_a_list(None);
            let part = serde_json::to_string(&list.parts[0]).unwrap();
            return Ok(Answer::HomeMasks(session::GivenMasks::new(part)));
        }
        self.host.call(command, peer).await
    }

    async fn subscribe(
        &self,
        since: session::Since,
        peer: &session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<session::Pushed>, session::Refusal> {
        self.host.subscribe(since, peer).await
    }
}

/// #10619: a window takes what a host masks from this machine's own alone, of a version that gives it,
/// and asks no other.
#[test]
fn only_this_machines_own_host_of_a_version_that_gives_them_is_asked_for_what_it_masks() {
    let runtime = a_runtime();
    let gives = session::GIVES_MASKS;
    for (minor, on_a_pool, is_asked) in [
        (gives.minor, false, true),
        (gives.minor - 1, false, false),
        (gives.minor, true, false),
    ] {
        let asked = Arc::<Mutex<Vec<(String, usize)>>>::default();
        let host = GivesMasks {
            host: Hosting::running_with(ComposesNothing, StandIns::default()),
            asked: Arc::clone(&asked),
        };
        let answers = purlis_session_protocol::version::Speaks::new([
            purlis_session_protocol::version::Version { minor, ..gives },
        ]);
        let mut link = runtime
            .block_on(async {
                let (a, b) = tokio::io::duplex(1 << 20);
                let client =
                    a_bare_link_speaking(a, b, host, || {}, session::speaks(), answers).await?;
                HostLink::over(client, tokio::runtime::Handle::current(), || {}).await
            })
            .expect("the window speaks to the host");
        link.pool = on_a_pool.then(|| "a-pool".to_owned());
        assert_eq!(link.version().minor, minor);
        let link = Arc::new(link);
        let asks_for = home_asker(&link, "project");

        let key = purlis_core::decider::alone::THE_KEY;
        let part = asks_for(key, 2);

        assert_eq!(part.is_ok(), is_asked, "{minor} {on_a_pool}");
        let once = is_asked.then(|| (key.to_owned(), 2));
        assert_eq!(*asked.lock().unwrap(), Vec::from_iter(once));
    }
}

/// #10619: a home on this machine, over a link as the window's own is: a chat reads a value that the
/// window does not take. The window hears of it over the link, and then takes from that home what the
/// value is looked for by.
#[test]
fn a_window_is_told_of_a_value_it_did_not_take_and_then_masks_it_as_its_home_does() {
    use purlis_core::secrets::seen;
    if !purlis_core::testrun::has_the_process_to_itself() {
        return;
    }
    let remembered = tempfile::tempdir().expect("a folder");
    let stops_and_starts = || seen::starts_again_for_tests(Some(remembered.path().to_path_buf()));
    stops_and_starts();
    let (_dir, _planes, held) = crate::planes::fixtures::a_project();
    let chat = purlis_core::reopen::Chat {
        program: "/bin/sh".to_owned(),
        args: vec!["-c".to_owned(), "sleep 30".to_owned()],
        name: "sh".to_owned(),
        ..Default::default()
    };
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    let session = held.chats().start(&chat, size).expect("it runs");
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let channel = HooksHeard::default();
    let hosting = Hosting::hearing_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
        channel.clone(),
    )
    .deciding_with(purlis_core::decider::Decides::as_the_app(|| {}));
    let (_project, root) = a_project();
    let (_link, hooks, sessions, _moved) = a_window_of(&hosting, &root, &runtime);
    let named = Arc::<Mutex<Vec<(u32, bool)>>>::default();
    hooks.when_a_value_is_untaken(Arc::new({
        let (held, named) = (Arc::clone(&held), Arc::clone(&named));
        move |untaken| {
            held.chats().is_named_by_its_host(untaken.chat);
            let is_kept = held.chats().may_repeat_one_not_masked(untaken.chat);
            named.lock().unwrap().push((untaken.chat, is_kept));
        }
    }));
    hooks.home().follows(Arc::downgrade(&held));
    hooks.home().is_awaited();
    sessions
        .open(Some(session), &a_shell("true"), &|id| {
            hooks.board().opened(id, None, None);
        })
        .expect("the host starts it, and so holds the project");
    until("the home answered the window", || {
        !held.chats().may_repeat_one_not_masked(session)
    });
    let value = "read-as-no-window-took-it-Qq1";
    let is_masked = || !seen::found_for_a_phone(&format!("run {value} now")).is_empty();
    assert!(!is_masked());

    // Nothing in this window answers a chat's asks, so it does not say that it took the value.
    let read = purlis_core::hookwire::VaultValueReadAsk {
        chat: session,
        value: value.to_owned(),
        kept_at_home: None,
    };
    let answer = (channel.hearing().answer)(1, purlis_core::hookwire::Ask::VaultValueRead(read));

    assert!(
        matches!(answer, purlis_core::hookwire::Answer::No { .. }),
        "{answer:?}"
    );
    until("the window was told of the chat", || {
        !named.lock().unwrap().is_empty()
    });
    assert_eq!(*named.lock().unwrap(), [(session, true)]);
    until("the window took what its home masks", is_masked);
    until("a phone reads the chat again", || {
        !held.chats().may_repeat_one_not_masked(session)
    });
    let id = held.chats().id_of(session).expect("it has an id");
    assert!(!seen::is_marked(&id), "and is not kept from it for good");
    // Nothing but this window keeps what it took, so the next one starts with the chat marked.
    stops_and_starts();
    assert!(seen::is_marked(&id));
    held.chats().end_all();
}

/// **Past [`MOST_STARTS_KEPT`] only the oldest Start kept is let go of** (#8805), as past
/// [`MOST_UNCLAIMED_ENDS`]: a chat started a moment ago still draws its first view as part of its
/// Start, where every Start kept was once let go of at once.
#[test]
fn past_the_most_starts_kept_only_the_oldest_is_let_go_of() {
    use purlis_session_protocol::steps::StartId;
    let mut kept = StartsKept::default();
    let newest = StartId::mint();
    for program in 0..MOST_STARTS_KEPT {
        kept.keep(program.to_string(), StartId::mint());
    }

    kept.keep("newest".to_owned(), newest.clone());

    assert!(!kept.holds("0"), "the oldest is let go of");
    assert!(kept.holds("1"), "the next oldest is kept");
    assert_eq!(kept.take("newest"), Some(newest));
}

/// **A runner chat's forge route goes unread by a host before 1.107** (#8734): the route made for
/// it serves nothing, and the window lets it go. A start with no route, or a host that reads it,
/// lets go of nothing.
#[test]
fn a_start_carrying_a_forge_route_to_a_host_before_1_107_is_told_unread() {
    use purlis_session_protocol::version::Version;
    let older = Version {
        major: 1,
        minor: 106,
    };
    let now = session::VERSION;

    assert!(ignores_its_forge_route(older, true));
    assert!(!ignores_its_forge_route(older, false), "nothing carried");
    assert!(!ignores_its_forge_route(now, true));
}

// ---- a Probe on a pool's runner (#8288, PR 2) ----

/// Composes each start by recording it and running a stand-in, or refuses it with `refuses`.
struct RecordsStarts {
    starts: Arc<Mutex<Vec<session::StartProgram>>>,
    refuses: Option<String>,
}

impl purlis_host::Compose for RecordsStarts {
    fn compose(
        &self,
        starting: &purlis_host::ToCompose<'_>,
    ) -> Result<purlis_core::session::Spec, String> {
        self.starts.lock().unwrap().push(starting.start.clone());
        match &self.refuses {
            Some(why) => Err(why.clone()),
            None => Ok(purlis_core::session::Spec::new("/bin/true", starting.size)),
        }
    }
}

/// A window's project in a host whose Probes are stand-ins.
struct ProbeWorld {
    sessions: HostedSessions,
    runs: StandIns,
    starts: Arc<Mutex<Vec<session::StartProgram>>>,
    _runtime: tokio::runtime::Runtime,
    _dir: tempfile::TempDir,
}

fn a_probe_world(refuses: Option<&str>) -> ProbeWorld {
    let starts = Arc::new(Mutex::new(Vec::new()));
    a_probe_world_composing(
        RecordsStarts {
            starts: Arc::clone(&starts),
            refuses: refuses.map(str::to_owned),
        },
        starts,
    )
}

fn a_probe_world_composing(
    composes: impl purlis_host::Compose + 'static,
    starts: Arc<Mutex<Vec<session::StartProgram>>>,
) -> ProbeWorld {
    let runtime = a_runtime();
    let runs = StandIns::default();
    let hosting = Hosting::running_with(composes, runs.clone());
    let (connection, _link) = in_memory(hosting, &runtime);
    let (dir, root) = a_project();
    ProbeWorld {
        sessions: HostedSessions::new(connection, &root),
        runs,
        starts,
        _runtime: runtime,
        _dir: dir,
    }
}

fn a_probe_to_run() -> crate::host::ProbeRun {
    crate::host::ProbeRun {
        pool: "dev-box".to_owned(),
        workspace: "work".to_owned(),
        clone: "purlis".to_owned(),
        profile: "claude".to_owned(),
        chat: "01J9CHAT0000000000000000001".to_owned(),
        run: "01J9RUN00000000000000000001".to_owned(),
        forge: purlis_session_protocol::forge::Forwarded {
            sentinel: "sentinel".to_owned(),
            ca: "PEM".to_owned(),
            hosts: vec!["github.com".to_owned()],
            repos: vec![purlis_session_protocol::forge::Repo {
                host: "github.com".to_owned(),
                owner: "purlis".to_owned(),
                name: "purlis".to_owned(),
                kind: purlis_session_protocol::forge::RepoKind::GitHub,
            }],
        },
    }
}

/// Runs `probe` on `world`, and ends the program it starts with `exit` once it is running.
fn run_a_probe_that_ends(
    world: &ProbeWorld,
    probe: &crate::host::ProbeRun,
    exit: Exit,
) -> Result<crate::host::ProbeOutcome, String> {
    std::thread::scope(|scope| {
        let running = scope.spawn(|| world.sessions.run_probe(probe, &Arc::default()));
        until("the probe starts", || !world.runs.ran().is_empty());
        world.runs.last().ends(exit);
        running.join().expect("it ran")
    })
}

/// **A Probe is started by its names and read by its exit alone** (#8288, PR 2): the runner is
/// sent its profile, its workspace, its clone and the route for the one repository, and what the
/// window reads is how it ended, never anything it printed.
#[test]
fn a_probe_is_started_by_its_names_and_read_by_its_exit() {
    use crate::host::ProbeOutcome::Ended;
    use purlis_session_protocol::probe::Reading::{
        DidNotFinish, GhFailed, NotSetUp, Passed, PushFailed,
    };
    for (exit, reading) in [
        (Exit::Code(0), Passed),
        (Exit::Code(10), GhFailed),
        (Exit::Code(20), PushFailed),
        (Exit::Code(30), NotSetUp),
        (Exit::Code(137), DidNotFinish),
        (Exit::Signal("SIGKILL".to_owned()), DidNotFinish),
    ] {
        let world = a_probe_world(None);
        let probe = a_probe_to_run();

        let outcome = run_a_probe_that_ends(&world, &probe, exit.clone());

        assert_eq!(outcome, Ok(Ended(reading)), "{exit:?}");
        let starts = world.starts.lock().unwrap();
        assert_eq!(starts.len(), 1);
        let start = &starts[0];
        assert_eq!(start.kind, session::ProgramKind::Probe);
        assert_eq!(start.probe_clone.as_deref(), Some("purlis"));
        assert_eq!(start.profile.as_deref(), Some("claude"));
        assert_eq!(start.workspace.as_deref(), Some("work"));
        assert_eq!(start.program.as_deref(), Some(probe.chat.as_str()));
        assert_eq!(start.run.as_deref(), Some(probe.run.as_str()));
        assert_eq!(start.forge.as_ref(), Some(&probe.forge));
        assert!(!start.without_sandbox, "never without the sandbox");
    }
}

/// **A start the runner refuses is said in its words, and nothing runs** (#8288, PR 2).
#[test]
fn a_probe_the_runner_refuses_says_why_and_nothing_runs() {
    let world = a_probe_world(Some(
        "a forge check proves the forge sign-in of the desktop",
    ));

    let outcome = world.sessions.run_probe(&a_probe_to_run(), &Arc::default());

    let why = outcome.expect_err("refused");
    assert!(why.contains("proves the forge sign-in"), "{why}");
    assert!(world.runs.ran().is_empty(), "nothing started");
}

/// **A cancel stops the Probe's program and is no failure** (#8288, PR 2).
#[test]
fn a_cancel_stops_a_running_probe_and_reads_as_cancelled() {
    let world = a_probe_world(None);
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let outcome = std::thread::scope(|scope| {
        let running = scope.spawn(|| world.sessions.run_probe(&a_probe_to_run(), &cancel));
        until("the probe starts", || !world.runs.ran().is_empty());
        cancel.store(true, Ordering::SeqCst);
        running.join().expect("it ran")
    });

    assert_eq!(outcome, Ok(crate::host::ProbeOutcome::Cancelled));
    until("its program is stopped", || {
        world.runs.last().seen().stopped
    });
}

/// **A Probe is sent only to a host that reads one** (#8288, PR 2): a host before 1.108 cannot
/// read its kind.
#[test]
fn a_probe_is_sent_only_to_a_host_of_1_108_or_later() {
    use purlis_session_protocol::version::Version;
    let before = Version {
        major: 1,
        minor: 107,
    };

    assert!(!takes_a_probe(before));
    assert!(takes_a_probe(purlis_session_protocol::probe::PROBES_FORGE));
    assert!(takes_a_probe(session::VERSION));
}

/// Composes a start only once it is let go, as a runner that keeps its link and answers late.
struct StallsStarts {
    asked: Arc<std::sync::atomic::AtomicBool>,
    let_go: Mutex<std::sync::mpsc::Receiver<()>>,
}

impl purlis_host::Compose for StallsStarts {
    fn compose(
        &self,
        starting: &purlis_host::ToCompose<'_>,
    ) -> Result<purlis_core::session::Spec, String> {
        self.asked.store(true, Ordering::SeqCst);
        let _ = self.let_go.lock().unwrap().recv();
        Ok(purlis_core::session::Spec::new("/bin/true", starting.size))
    }
}

/// **Cancel ends a Probe's start the runner has not answered** (#8288, PR 2): the wait for the
/// runner ends at once as a chat's does, and a Probe that comes up after is stopped.
#[test]
fn a_cancel_ends_the_wait_for_a_probe_the_runner_has_not_started() {
    let asked = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (let_go, waits) = std::sync::mpsc::channel();
    let world = a_probe_world_composing(
        StallsStarts {
            asked: Arc::clone(&asked),
            let_go: Mutex::new(waits),
        },
        Arc::new(Mutex::new(Vec::new())),
    );
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let began = Instant::now();
    let outcome = std::thread::scope(|scope| {
        let running = scope.spawn(|| world.sessions.run_probe(&a_probe_to_run(), &cancel));
        until("the runner is asked to start it", || {
            asked.load(Ordering::SeqCst)
        });
        cancel.store(true, Ordering::SeqCst);
        running.join().expect("it ran")
    });

    assert_eq!(outcome, Ok(crate::host::ProbeOutcome::Cancelled));
    assert!(
        began.elapsed() < Duration::from_secs(20),
        "it waited for the runner"
    );
    // The runner answers after: what came up is stopped, and no chat holds it.
    drop(let_go);
    until("its program is stopped", || {
        !world.runs.ran().is_empty() && world.runs.last().seen().stopped
    });
}

/// **A Probe that ended is closed on the runner** (#8288, PR 2): it is no chat, so nothing else
/// takes it off the runner, and its record and its number would stay.
#[test]
fn a_probe_that_ended_is_closed_on_the_runner() {
    let world = a_probe_world(None);

    let outcome = run_a_probe_that_ends(&world, &a_probe_to_run(), Exit::Code(0));

    assert_eq!(
        outcome,
        Ok(crate::host::ProbeOutcome::Ended(
            purlis_session_protocol::probe::Reading::Passed
        ))
    );
    until("it is closed on the runner", || {
        world.runs.last().seen().stopped
    });
}

/// **A Probe that runs past its limit is stopped and read as not finished** (#8288, PR 2).
#[test]
fn a_probe_that_runs_past_its_limit_is_stopped_and_did_not_finish() {
    let world = a_probe_world(None);
    let cancel = Arc::new(std::sync::atomic::AtomicBool::new(false));

    let outcome =
        world
            .sessions
            .a_probe_run(&a_probe_to_run(), &cancel, Duration::from_millis(300));

    assert_eq!(
        outcome,
        Ok(crate::host::ProbeOutcome::Ended(
            purlis_session_protocol::probe::Reading::DidNotFinish
        ))
    );
    until("its program is stopped", || {
        world.runs.last().seen().stopped
    });
}
