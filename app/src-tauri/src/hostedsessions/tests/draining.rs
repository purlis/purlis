// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A start while a pool's runner drains, and a start on a slow host** (#4248, #4264), through
//! the desktop's host as it serves each link (`Routed`).

use purlis_host::standin::{StandInBrowsers, StandInConfines};

use super::*;

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
const OLD: &str = "builds";
const NEW: &str = "builds-01234567";
/// The home volume of the runner [`OLD`], as `runners-left.json` keeps it once it is left behind.
const HOME_LEFT: &str = "purlis-runner-builds-home";

/// `runners.json` under `config`: pool `builds`, its runner `builds`, and once it `followed`, that
/// one draining beside a runner of the pool's image.
fn keep_runners(config: &Path, followed: bool) {
    let row = |name: &str, extra: serde_json::Value| {
        let mut row = serde_json::json!({
            "name": name,
            "pool": "docker",
            "container": "a".repeat(64),
            "image": IMAGE,
            "user": "10001:10001",
            "home": "/home/purlis",
            "device": "01JB0RUNNER0000000000000000",
            "key": "12".repeat(32),
            "paired": 1,
        });
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        row
    };
    let runners = if followed {
        vec![
            row(OLD, serde_json::json!({ "draining": true })),
            row(NEW, serde_json::json!({ "of": OLD })),
        ]
    } else {
        vec![row(OLD, serde_json::json!({}))]
    };
    let path = purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    write_private(
        &path,
        &serde_json::json!({
            "version": 1,
            "pools": [{ "name": OLD, "kind": "docker", "image": IMAGE }],
            "runners": runners,
        })
        .to_string(),
    );
}

/// `text` at `path`, as this machine keeps its runners: readable by this user alone.
fn write_private(path: &Path, text: &str) {
    use std::os::unix::fs::PermissionsExt as _;
    std::fs::write(path, text).unwrap();
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600)).unwrap();
}

/// A window whose host relays pool `builds` to one of two runner hosts: the old until `followed`
/// says so, as `purlis_core::runners::reachable` answers, and then the old drains.
struct Pool {
    connection: Arc<Connection>,
    old: StandIns,
    new: StandIns,
    /// The browsers the old runner, then the draining one, runs (#8484).
    old_browsers: StandInBrowsers,
    browsers_in: tempfile::TempDir,
    followed: Arc<std::sync::atomic::AtomicBool>,
    config: tempfile::TempDir,
    relays: Arc<Mutex<Vec<String>>>,
    /// The runners' link key, as a relayed link's name carries it (#8734).
    runner_key: String,
    desktop_host: Hosting,
    handle: tokio::runtime::Handle,
    /// The old runner's host, which can start again behind the relay (#8851).
    old_runner: Restarting<SlowToStart<Hosting>>,
    /// Where the old runner keeps its projects, which outlive its host starting again.
    projects_in: PathBuf,
}

impl Pool {
    fn on(runtime: &tokio::runtime::Runtime) -> Pool {
        Pool::whose_old_runner_starts_after(Duration::ZERO, runtime)
    }

    /// [`Pool::on`], its old runner answering a start only after `after`: a runner older than
    /// the desktop that holds a start relayed to it (#4988).
    fn whose_old_runner_starts_after(after: Duration, runtime: &tokio::runtime::Runtime) -> Pool {
        let pool = Pool::of([OLD.to_owned(), NEW.to_owned()], after, runtime);
        keep_runners(pool.config.path(), false);
        pool
    }

    /// The same, where the pool's runner is called the first of `names`, and the one that follows it
    /// the second. The caller keeps them.
    fn of(names: [String; 2], after: Duration, runtime: &tokio::runtime::Runtime) -> Pool {
        let (old, new) = (StandIns::default(), StandIns::default());
        let browsers_in = tempfile::tempdir().unwrap();
        let old_browsers = StandInBrowsers::in_folder(browsers_in.path().join("old"));
        let new_browsers = StandInBrowsers::in_folder(browsers_in.path().join("new"));
        let projects_in = browsers_in.path().join("projects");
        let host_of = |stand_ins: &StandIns, browsers: &StandInBrowsers, after: Duration| {
            a_runner_host(stand_ins, browsers, &projects_in, after)
        };
        let (old_host, new_host) = runtime.block_on(async {
            (
                host_of(&old, &old_browsers, after),
                host_of(&new, &new_browsers, Duration::ZERO),
            )
        });
        let followed = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let relays = Arc::<Mutex<Vec<String>>>::default();
        let (desktop, runner) = (
            Arc::new(KeptKey::new("01JA0DESKT0P00000000000000")),
            Arc::new(KeptKey::new("01JB0RUNNER0000000000000000")),
        );
        let pinned = runner.pinned();
        let runner_key: String = pinned
            .key
            .as_bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let to_old = Restarting {
            host: Arc::new(Mutex::new(old_host)),
            serving: Arc::default(),
            runner: Arc::clone(&runner),
            desktop: desktop.pinned(),
        };
        let old_runner = to_old.clone();
        let to_new = Restarting {
            host: Arc::new(Mutex::new(new_host)),
            serving: Arc::default(),
            runner,
            desktop: desktop.pinned(),
        };
        let [old_name, new_name] = names;
        let the_old_one = format!("{OLD}/{old_name}");
        let looks: purlis_host::RelaysTo = Arc::new({
            let (followed, relays) = (Arc::clone(&followed), Arc::clone(&relays));
            let key = runner_key.clone();
            move |name: &str| {
                relays.lock().unwrap().push(name.to_owned());
                // A draining runner is reached by its own name, whatever the pool's runner is.
                let now = followed.load(Ordering::SeqCst) && !name.contains('/');
                let (connector, runner) = if now {
                    (to_new.clone(), &new_name)
                } else {
                    (to_old.clone(), &old_name)
                };
                let (desktop, pinned) = (Arc::clone(&desktop), pinned.clone());
                let key = key.clone();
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
                    // As `runnerlinks::relaying` names it: with the key its link is pinned to.
                    format!("{OLD}/{runner}@{key}"),
                ))
            }
        });
        let drains: purlis_host::DrainsTo = Arc::new({
            let followed = Arc::clone(&followed);
            move |name: &str| name == the_old_one && followed.load(Ordering::SeqCst)
        });
        let desktop_host = runtime.block_on(async {
            Hosting::running_with(
                crate::sessionhost::Composes::as_the_tests_ship(),
                StandIns::default(),
            )
            .relaying_with(looks)
            .draining_with(drains)
        });
        let handle = runtime.handle().clone();
        let config = tempfile::tempdir().unwrap();
        let connection = a_window(&desktop_host, &handle, config.path(), runtime);
        Pool {
            connection,
            old,
            new,
            old_browsers,
            browsers_in,
            followed,
            config,
            relays,
            runner_key,
            desktop_host,
            handle,
            old_runner,
            projects_in,
        }
    }

    /// **The old runner's host starts again** (#8851), as its container does: a host that holds
    /// nothing yet takes its place, keeping its projects where they were, and every link the one
    /// before served is cut. The relay keeps the window's link up and links to the new one.
    fn old_runner_starts_again(&self) {
        let fresh = StandInBrowsers::in_folder(self.browsers_in.path().join("old-again"));
        let host = self.handle.block_on(async {
            a_runner_host(
                &StandIns::default(),
                &fresh,
                &self.projects_in,
                Duration::ZERO,
            )
        });
        self.old_runner.starts_again(host);
    }

    /// How many times the old runner's host now was asked for a project's programs.
    fn old_runner_listed(&self) -> u32 {
        self.old_runner
            .host
            .lock()
            .unwrap()
            .listed
            .load(Ordering::SeqCst)
    }

    /// The window starts again: a connection of its own, on the host that kept running, by the
    /// names it keeps. Its old links end.
    fn window_restarts(&self, runtime: &tokio::runtime::Runtime) -> Arc<Connection> {
        self.connection.links_to_pool_end("builds");
        a_window(
            &self.desktop_host,
            &self.handle,
            self.config.path(),
            runtime,
        )
    }

    /// An update is followed: a new runner takes the pool's new chats, and the old one drains.
    fn follows(&self) {
        keep_runners(self.config.path(), true);
        self.followed.store(true, Ordering::SeqCst);
    }
}

/// A runner's host, its programs run by `stand_ins` and its browsers by `browsers`, keeping its
/// projects in `projects_in`, answering a start only after `after`.
fn a_runner_host(
    stand_ins: &StandIns,
    browsers: &StandInBrowsers,
    projects_in: &Path,
    after: Duration,
) -> SlowToStart<Hosting> {
    SlowToStart {
        inner: Hosting::confining(
            ComposesConfined,
            StandInConfines::default(),
            stand_ins.clone(),
        )
        .with_browsers(browsers.clone())
        .keeping_projects_in(projects_in.to_path_buf()),
        after,
        closed: Arc::default(),
        close_takes: Arc::default(),
        next_hold_takes: Arc::default(),
        holds: Arc::default(),
        code_taken: Arc::default(),
        listed: Arc::default(),
    }
}

/// **The links to a runner's host, which can start again** (#8851): each is served by the host
/// there now, and [`Restarting::starts_again`] puts another in its place and cuts every link the
/// one before served, as a runner's container started again does.
#[derive(Clone)]
struct Restarting<H> {
    host: Arc<Mutex<H>>,
    serving: Arc<Mutex<Vec<tokio::task::AbortHandle>>>,
    runner: Arc<KeptKey>,
    desktop: purlis_session_protocol::hostlink::Pinned,
}

impl<H> Restarting<H> {
    fn starts_again(&self, host: H) {
        *self.host.lock().unwrap() = host;
        for serving in self.serving.lock().unwrap().drain(..) {
            serving.abort();
        }
    }
}

impl<H: session::Host + Clone + Send + Sync + 'static> purlis_session_protocol::hostlink::Connector
    for Restarting<H>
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
            let host = this.host.lock().unwrap().clone();
            let cut = Arc::clone(&this.serving);
            let serving = tokio::spawn(async move {
                if let Ok(answered) = purlis_session_protocol::hostlink::answer(
                    b,
                    purlis_session_protocol::hostlink::Handshake::THIS_BUILD,
                    &this.runner.identity(),
                    &this.desktop,
                    purlis_session_protocol::hostlink::Liveness::default(),
                )
                .await
                {
                    let _ = session::serve(answered.link, host, None).await;
                }
            });
            cut.lock().unwrap().push(serving.abort_handle());
            Ok(a)
        })
    }
}

/// A window on `desktop_host`, keeping its runners and link names in `config`.
struct RefusesItsPrograms<H> {
    inner: H,
    /// The code `programs_of` is refused with, where it is.
    refused: Option<&'static str>,
}

impl<H: session::Host> session::Host for RefusesItsPrograms<H> {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        if let Some(code) = self.refused
            && matches!(command, session::Command::ProgramsOf { .. })
        {
            return Err(session::Refusal {
                code: code.into(),
                why: "this runner does not say".into(),
                data: None,
            });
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

fn a_window(
    desktop_host: &Hosting,
    handle: &tokio::runtime::Handle,
    config: &Path,
    runtime: &tokio::runtime::Runtime,
) -> Arc<Connection> {
    a_window_told(desktop_host, handle, config, runtime, None)
}

/// [`a_window`], its relayed links refused `programs_of` with the code `refused` names, as a runner
/// that does not say its programs refuses it, or as a relay answers for one it does not ask.
fn a_window_told(
    desktop_host: &Hosting,
    handle: &tokio::runtime::Handle,
    config: &Path,
    runtime: &tokio::runtime::Runtime,
    refused: Option<&'static str>,
) -> Arc<Connection> {
    let window = Arc::new(
        runtime
            .block_on(a_link_to(desktop_host.clone(), || {}))
            .expect("the window speaks to its host"),
    );
    let dial: Dial = Arc::new({
        let (handle, host) = (handle.clone(), desktop_host.clone());
        move |within, naming| open_within(&handle, within, a_named_link_to(host.clone(), naming))
    });
    let relayed: RelayedDial = Arc::new({
        let (handle, host) = (handle.clone(), desktop_host.clone());
        move |within, naming, pool: &str| {
            let (host, pool) = (host.clone(), pool.to_owned());
            open_within(&handle, within, async move {
                let host = RefusesItsPrograms {
                    inner: purlis_host::Routed::new(host),
                    refused,
                };
                let link = a_bare_link_to(host, || {}).await?;
                HostLink::over_relayed(
                    link,
                    tokio::runtime::Handle::current(),
                    || {},
                    naming,
                    Some(&pool),
                )
                .await
            })
        }
    });
    let connection = Arc::new(Connection::default());
    connection.runners_in(config.to_path_buf());
    connection.naming_in(config.to_path_buf());
    connection.ready_relaying(window, dial, relayed);
    connection
}

fn started(sessions: &dyn SessionHost) -> Result<u32, String> {
    sessions
        .open_named(None, &by_its_names(), Default::default(), &|_| {})
        .map(|composed| composed.number)
}

/// The project's chats, every start on pool `builds`, as the window routes them.
fn routed(pool: &Pool, root: &Path) -> crate::routedsessions::RoutedSessions {
    routed_on(&pool.connection, root)
}

fn routed_on(window: &Arc<Connection>, root: &Path) -> crate::routedsessions::RoutedSessions {
    let connection = Arc::clone(window);
    let place = root.to_path_buf();
    crate::routedsessions::RoutedSessions::new(
        root,
        Box::new(HostedSessions::new(Arc::clone(window), root)),
        Arc::new(|_, _| Ok(Some("builds".to_owned()))),
        Arc::new(Default::default),
        Arc::new(move |name| {
            Ok(Box::new(HostedSessions::on_a_runner(
                connection.to_a_pool(name),
                &place,
            )) as Box<dyn SessionHost>)
        }),
    )
    .every_start_on("builds")
}

/// **A start while the pool's runner drains just works** (#4248): it runs on the pool's runner now,
/// under the window's one name for the link, and the chat that stayed on the old runner is typed
/// into, resized and closed over the link it was started on. Its end comes to the window once.
#[test]
fn a_start_during_a_drain_runs_on_the_pools_runner_and_the_old_chat_stays_reachable() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = routed(&pool, &root);

    let stayed = started(&sessions).expect("it starts on the runner");
    until("the runner runs it", || pool.old.ran().len() == 1);

    pool.follows();
    let moved_on = started(&sessions)
        .unwrap_or_else(|why| panic!("a start during a drain just works, and it said: {why}"));
    assert_ne!(stayed, moved_on, "one numbering across both runners");
    until("the pool's runner now runs it", || {
        pool.new.ran().len() == 1
    });
    assert_eq!(
        pool.old.ran().len(),
        1,
        "the draining runner starts no chat"
    );
    assert_eq!(*pool.relays.lock().unwrap(), ["builds", "builds"]);

    sessions
        .input(stayed, b"still there\n")
        .expect("typed into");
    sessions
        .resize(
            stayed,
            Size {
                columns: 90,
                rows: 30,
            },
        )
        .expect("resized");
    sessions.input(moved_on, b"here\n").expect("typed into");
    assert_eq!(sessions.stop_every_program(), 2, "both are reached");
    sessions.close(stayed).expect("it closes on the old runner");
    sessions.close(moved_on).expect("it closes on the new one");
}

/// The purlis of `version` on the native SSH host [`OLD`] (#10269).
fn a_version(version: &str) -> purlis_core::runners::HostKept {
    purlis_core::runners::HostKept {
        name: OLD.to_owned(),
        version: version.to_owned(),
        binary: format!("/home/ada/.config/purlis/server/{version}/purlis"),
        pinned: KeptKey::new("01JB0RUNNER0000000000000000").pinned(),
        paired: 1,
        landlock: None,
    }
}

/// **After a native SSH host's update a project's next chat runs on the new version, and the one on
/// the older version stays reachable** (#10269). Once that version is let go of its link ends, and
/// no chat is told it ended with its runner: the machine, with its code and conversations, is still
/// the pool's.
#[test]
fn a_native_hosts_older_version_keeps_its_chat_until_it_is_let_go_of() {
    use purlis_core::runners::{HostPool, lock as pools_lock, sshhost};

    let runtime = a_runtime();
    let was = a_version("1.2.3");
    // An update keeps the machine's key: another one is refused as another machine.
    let now = purlis_core::runners::HostKept {
        pinned: was.pinned.clone(),
        ..a_version("1.2.4")
    };
    let names = [was.runner_name(), now.runner_name()];
    let pool = Pool::of(names, Duration::ZERO, &runtime);
    let config = pool.config.path();
    let on_it = HostPool::new(
        OLD,
        purlis_core::sshroute::Route::parse("ssh://ada@build-box").unwrap(),
        purlis_core::sshroute::HostKey::parse(
            "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIK0wmN/Cr3JXqmLW7u+g9pTh+wyqDHpSQEIQczXkVx9q",
        )
        .unwrap(),
    )
    .unwrap();
    let ours = KeptKey::new("01JA0DESKT0P00000000000000").pinned();
    sshhost::keep_host_locked(config, &on_it, &was, &ours, &pools_lock(config)).unwrap();
    let (_dir, root) = a_project();
    let to_it = pool.connection.to_a_pool(OLD);
    let sessions = routed(&pool, &root);

    let stayed = started(&sessions).expect("it starts on the machine");
    started(&sessions).expect("and so does the next");
    assert_eq!(pool.old.ran().len(), 2, "no update yet, so on one version");

    sshhost::move_host_locked(config, &was, &now, &pools_lock(config)).unwrap();
    pool.followed.store(true, Ordering::SeqCst);
    let moved_on = started(&sessions).unwrap_or_else(|why| panic!("it just works: {why}"));
    until("the new version runs it", || pool.new.ran().len() == 1);
    assert_eq!(pool.old.ran().len(), 2, "the older version starts no chat");
    sessions
        .input(stayed, b"still there\n")
        .expect("typed into");
    pool.connection.links_to_let_go_hosts_end(config);
    assert_eq!(to_it.links_of(&root).len(), 2, "both are kept");

    sshhost::forget_drained_host(config, &was).unwrap();
    pool.connection.links_to_let_go_hosts_end(config);
    assert_eq!(to_it.links_of(&root).len(), 1, "only the new version's");
    sessions.input(moved_on, b"here\n").expect("typed into");
    assert!(!sessions.lost_with_its_runner(stayed));
}

/// **A window that restarts during a drain takes back the chat on the draining runner** (#4271),
/// on a link of its own under the name it always kept, and the one on the pool's runner as before.
/// Each is reached where it runs, and no new chat goes to the draining runner.
#[test]
fn a_window_that_restarts_during_a_drain_takes_back_both_runners_chats() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let before = routed(&pool, &root);
    let stayed = started(&before).expect("it starts on the runner");
    pool.follows();
    let moved_on = started(&before).expect("it starts on the pool's runner");
    until("both run", || {
        pool.old.ran().len() == 1 && pool.new.ran().len() == 1
    });

    let window = pool.window_restarts(&runtime);
    let sessions = routed_on(&window, &root)
        .every_start_on("builds")
        .taking_back_from(Arc::new(|_| vec![Ok::<_, String>(format!("{OLD}/{OLD}"))]));
    until("the pool's runner gives its chat back", || {
        sessions.left_running_in(moved_on, None)
    });
    until("the draining runner gives its chat back", || {
        sessions.left_running_in(stayed, None)
    });
    assert!(
        pool.relays
            .lock()
            .unwrap()
            .iter()
            .any(|name| name == "builds/builds")
    );
    assert!(
        !sessions.left_running_in(stayed + moved_on + 7, None),
        "neither has a chat it did not start"
    );

    sessions.reattach(stayed, &|_| {}).expect("taken back");
    sessions.reattach(moved_on, &|_| {}).expect("taken back");
    sessions
        .input(stayed, b"still there\n")
        .expect("typed into");
    sessions.input(moved_on, b"here\n").expect("typed into");
    assert_eq!(pool.old.ran().len(), 1, "no chat started again");
    assert_eq!(pool.new.ran().len(), 1, "no chat started again");

    started(&sessions).expect("a new chat starts on the pool's runner");
    until("it runs there", || pool.new.ran().len() == 2);
    assert_eq!(
        pool.old.ran().len(),
        1,
        "the draining runner starts no chat"
    );
    assert_eq!(sessions.pool_of(stayed).as_deref(), Some(OLD));
}

/// A browser of the project at `root` that a window on `window` starts on pool `builds`'s runner
/// now, and leaves running as the window goes with no goodbye.
fn a_runner_browser(window: &Arc<Connection>, root: &Path) -> String {
    use crate::chatbrowsers::Driver as _;
    let browsers = crate::browsers::WindowBrowsers::new(Arc::clone(window));
    let program = browsers
        .start(
            root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .expect("it starts on the runner");
    std::mem::forget(browsers);
    program
}

/// The project's chats on `window`, every start on pool `builds`, each pool's held where its runner
/// keeps its projects, as the app routes them (`RoutedSessions::of_the_project`): where a runner's
/// browser is held too.
fn routed_as_the_app(
    window: &Arc<Connection>,
    root: &Path,
) -> crate::routedsessions::RoutedSessions {
    let connection = Arc::clone(window);
    let place = root.to_path_buf();
    crate::routedsessions::RoutedSessions::new(
        root,
        Box::new(HostedSessions::new(Arc::clone(window), root)),
        Arc::new(|_, _| Ok(Some("builds".to_owned()))),
        Arc::new(Default::default),
        Arc::new(move |name| {
            Ok(Box::new(HostedSessions::on_a_pools_runner(
                connection.to_a_pool(name),
                &place,
            )) as Box<dyn SessionHost>)
        }),
    )
    .every_start_on("builds")
}

/// [`routed_as_the_app`], as a restarted `window` routes the chats, asking each runner `pool` keeps
/// as draining for what it left there (#4271), read from its `runners.json` as
/// [`crate::runnerlinks::draining_to_ask`] reads it. Before the pool follows none drains, so none is
/// asked: naming the pool's own runner as draining would reach it on two links at once, and which
/// one holds the project first would name its browsers (#8513).
fn restarted(
    pool: &Pool,
    window: &Arc<Connection>,
    root: &Path,
) -> crate::routedsessions::RoutedSessions {
    let config = pool.config.path().to_path_buf();
    routed_as_the_app(window, root).taking_back_from(Arc::new(move |of| {
        purlis_core::runners::draining(&config)
            .unwrap()
            .into_iter()
            .filter(|kept| kept.pool() == of)
            .map(|kept| Ok::<_, String>(format!("{of}/{}", kept.name())))
            .collect()
    }))
}

/// Each browser left, as the pool and the draining runner it is taken back or ended on.
fn placed(left: &[crate::host::LeftBrowser]) -> Vec<(Option<&str>, Option<&str>, &str)> {
    left.iter()
        .map(|left| {
            (
                left.pool.as_deref(),
                left.runner
                    .as_ref()
                    .map(crate::host::DrainingRunner::as_str),
                left.browser.program.as_str(),
            )
        })
        .collect()
}

/// What a restarted window has of a browser a window before it left on a draining runner.
struct LeftThere {
    window: Arc<Connection>,
    /// The project's chats, routed as the app routes them, held as long as the window holds them.
    _sessions: crate::routedsessions::RoutedSessions,
    program: String,
    left: Vec<crate::host::LeftBrowser>,
}

/// A window before this one started a browser on pool `builds`'s runner, beside the person's shell
/// where `beside_a_shell`, and the runner began to drain: after a restart, the put back is handed
/// what that draining runner left, whether its shell came back (#8484) or no chat did (#8485).
fn a_browser_left_on_a_draining_runner(
    pool: &Pool,
    root: &Path,
    runtime: &tokio::runtime::Runtime,
    beside_a_shell: bool,
) -> LeftThere {
    let program = a_runner_browser(&pool.connection, root);
    // The person's own shell, which leaves the runner trusted with a browser: a chat that may run
    // without the sandbox would not (D-2050-27).
    let their_shell = Opening {
        size: SIZE,
        ..Opening::default()
    };
    let stayed = beside_a_shell.then(|| {
        routed_as_the_app(&pool.connection, root)
            .open(None, &their_shell, &|_| {})
            .expect("it starts on the runner")
    });
    pool.follows();

    let window = pool.window_restarts(runtime);
    let sessions = restarted(pool, &window, root);
    if let Some(stayed) = stayed {
        until("the draining runner gives its chat back", || {
            sessions.left_running_in(stayed, None)
        });
        sessions.reattach(stayed, &|_| {}).expect("taken back");
    }
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    LeftThere {
        window,
        _sessions: sessions,
        program,
        left,
    }
}

/// **A browser left on a draining runner reaches a restarted window's put back** (#8484), named by
/// that runner, so it is taken back or ended where it runs, not on the pool's runner now.
#[test]
fn a_browser_left_on_a_draining_runner_reaches_the_put_back_named_by_its_runner() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();

    let there = a_browser_left_on_a_draining_runner(&pool, &root, &runtime, true);

    assert_eq!(
        placed(&there.left),
        [(
            Some("builds"),
            Some("builds/builds"),
            there.program.as_str()
        )]
    );
}

/// **A chat put back from a draining runner names the runner its link reached** (#8734, C): the
/// draining one it runs on, never the pool's runner now, so the forge route made for it is for
/// the runner its forge streams come from. A chat this window holds no link for names none.
#[test]
fn a_chat_put_back_from_a_draining_runner_names_the_runner_its_link_reached() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let their_shell = Opening {
        size: SIZE,
        ..Opening::default()
    };
    let started = routed_as_the_app(&pool.connection, &root);
    let stayed = started
        .open(None, &their_shell, &|_| {})
        .expect("it starts on the runner");
    let key = &pool.runner_key;
    assert_eq!(
        started.runner_reached_by(stayed),
        Some(format!("builds/builds@{key}"))
    );
    drop(started);
    pool.follows();

    let window = pool.window_restarts(&runtime);
    let sessions = restarted(&pool, &window, &root);
    until("the draining runner gives its chat back", || {
        sessions.left_running_in(stayed, None)
    });
    sessions.reattach(stayed, &|_| {}).expect("taken back");

    assert_eq!(
        sessions.runner_reached_by(stayed),
        Some(format!("{OLD}/{OLD}@{key}"))
    );
    assert_eq!(sessions.runner_reached_by(stayed + 1000), None);
}

/// **Whether a chat put back on a pool's runner still runs is its runner's word, over the relayed
/// link** (#10230): the draining runner's for the chat on it, the pool's runner now's for its own.
/// A forge route is kept for each on it.
#[test]
fn whether_a_chat_put_back_on_a_runner_still_runs_is_its_own_runners_word() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let before = routed(&pool, &root);
    let stayed = started(&before).expect("it starts on the runner");
    pool.follows();
    let moved_on = started(&before).expect("it starts on the pool's runner");
    until("both run", || {
        pool.old.ran().len() == 1 && pool.new.ran().len() == 1
    });

    let window = pool.window_restarts(&runtime);
    let sessions = routed_on(&window, &root)
        .every_start_on("builds")
        .taking_back_from(Arc::new(|_| vec![Ok::<_, String>(format!("{OLD}/{OLD}"))]));
    for chat in [stayed, moved_on] {
        until("its runner gives the chat back", || {
            sessions.left_running_in(chat, None)
        });
        sessions.reattach(chat, &|_| {}).expect("taken back");
        assert_eq!(sessions.still_runs(chat), Some(true));
    }

    pool.old.ran()[0].1.ends(Exit::Code(0));

    until("the draining runner says its program ended", || {
        sessions.still_runs(stayed) == Some(false)
    });
    assert_eq!(sessions.still_runs(moved_on), Some(true));
}

/// **A browser left on a draining runner that nothing takes back is ended there** (#8484), over
/// that runner's own link, whether a chat came back there or none did (#8485): none runs on with
/// no row or tab.
#[test]
fn a_browser_left_on_a_draining_runner_that_nothing_takes_back_is_ended_there() {
    use crate::chatbrowsers::{AsPersona, Back, ChatBrowsers, Driver};
    let runtime = a_runtime();
    for beside_a_shell in [true, false] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let there = a_browser_left_on_a_draining_runner(&pool, &root, &runtime, beside_a_shell);
        let driver: Arc<dyn Driver> = Arc::new(crate::browsers::WindowBrowsers::new(Arc::clone(
            &there.window,
        )));
        assert!(
            !pool.old_browsers.started()[0].shown().stopped,
            "it runs on the draining runner until the put back"
        );

        crate::chatbrowsers::take_back_from(
            there.left,
            &Back {
                open: &|_| None,
                as_persona: &|_| AsPersona::default(),
                may_log_in: &|_, _| Ok(()),
            },
            &ChatBrowsers::default(),
            Some(&driver),
            &root,
        );

        until(
            &format!("it is ended on the draining runner, beside a shell {beside_a_shell}"),
            || pool.old_browsers.started()[0].shown().stopped,
        );
    }
}

/// **A browser left on a draining runner is taken back there** (#8484), whether a chat came back
/// there or none did (#8485): driven over that runner's own link, its chip still naming its pool.
#[test]
fn a_browser_left_on_a_draining_runner_is_taken_back_and_driven_there() {
    use crate::chatbrowsers::Driver as _;
    let runtime = a_runtime();
    for beside_a_shell in [true, false] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let there = a_browser_left_on_a_draining_runner(&pool, &root, &runtime, beside_a_shell);
        let browsers = crate::browsers::WindowBrowsers::new(Arc::clone(&there.window));
        let [left] = there.left.as_slice() else {
            panic!(
                "one browser is left beside a shell {beside_a_shell}: {:?}",
                there.left
            );
        };

        browsers.taken_back(
            &root,
            left.pool.as_deref(),
            left.runner
                .as_ref()
                .map(crate::host::DrainingRunner::as_str),
            &left.browser.program,
        );
        let browsed = browsers.act(
            &there.program,
            "c-2",
            purlis_session_protocol::browsing::Act::Pages,
            purlis_session_protocol::browsing::BrowserReach::default(),
        );

        assert_eq!(browsers.pool_of(&there.program).as_deref(), Some("builds"));
        assert!(
            browsed
                .expect("its act reaches it on the draining runner")
                .settled,
            "beside a shell {beside_a_shell}"
        );
        assert_eq!(pool.old_browsers.started()[0].shown().acts.len(), 1);
    }
}

/// **A browser on a draining runner whose chat is open again is kept under it** (#8484): the note
/// the window kept of it through its host's relay takes it back through the put back's own path,
/// and it is driven over that runner's own link.
#[test]
fn a_browser_on_a_draining_runner_whose_chat_is_open_again_is_kept_under_it() {
    use crate::chatbrowsers::{AsPersona, Back, ChatBrowsers, Driver, Note, Owner};
    const CHAT: &str = "01JA0CHT300000000000000000";
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let first = crate::browsers::WindowBrowsers::new(Arc::clone(&pool.connection));
    let program = first
        .start(
            &root,
            Some("builds"),
            purlis_session_protocol::browsing::BrowserReach::default(),
            None,
        )
        .expect("it starts on the runner");
    first.note(
        &root,
        &program,
        &Note::of(Owner::Chat {
            chat: 3,
            id: Some(CHAT.into()),
            name: "b1".into(),
            open_web: false,
            rests_on: None,
            pinned: false,
        }),
    );
    let project = purlis_core::scaffold::planefile::id_to_hold_by(&root).unwrap();
    let link = pool
        .connection
        .to_a_pool("builds")
        .of_project(&root, Duration::from_secs(5))
        .unwrap();
    until("the window's host keeps the note", || {
        matches!(
            link.call(session::Command::ProgramsOf { project: project.clone() }),
            Ok(Answer::Programs(programs)) if programs.iter().any(|one| one.note.is_some())
        )
    });
    std::mem::forget(first);
    pool.follows();
    let window = pool.window_restarts(&runtime);
    let sessions = routed_as_the_app(&window, &root)
        .taking_back_from(Arc::new(|_| vec![Ok::<_, String>(format!("{OLD}/{OLD}"))]));
    sessions.close_what_was_not_reattached();
    let back = Arc::new(crate::browsers::WindowBrowsers::new(Arc::clone(&window)));
    let driver: Arc<dyn Driver> = back.clone();
    let chats = ChatBrowsers::default();

    crate::chatbrowsers::take_back_from(
        sessions.browsers_left(),
        &Back {
            open: &|session| (session == 3).then(|| Some(CHAT.to_owned())),
            as_persona: &|_| AsPersona::default(),
            may_log_in: &|_, _| Ok(()),
        },
        &chats,
        Some(&driver),
        &root,
    );
    let browsed = back.act(
        &program,
        "c-2",
        purlis_session_protocol::browsing::Act::Pages,
        purlis_session_protocol::browsing::BrowserReach::default(),
    );

    assert!(
        !pool.old_browsers.started()[0].shown().stopped,
        "kept running"
    );
    assert_eq!(back.pool_of(&program).as_deref(), Some("builds"));
    assert!(browsed.expect("driven on the draining runner").settled);
}

/// **A pool no chat comes back on is still asked for its browsers** (#8485): a restarted window
/// hands the put back the browser left on the pool's runner, so it is taken back or ended there.
#[test]
fn a_browser_left_on_a_pool_no_chat_comes_back_on_reaches_the_put_back() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);

    let window = pool.window_restarts(&runtime);
    let sessions = restarted(&pool, &window, &root);
    sessions.close_what_was_not_reattached();

    assert_eq!(
        placed(&sessions.browsers_left()),
        [(Some("builds"), None, program.as_str())]
    );
}

/// **A draining runner no chat comes back on is still asked for its browsers** (#8485, #8484):
/// the browser left there reaches the put back named by that runner.
#[test]
fn a_browser_left_on_a_draining_runner_no_chat_comes_back_on_reaches_the_put_back() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    pool.follows();

    let window = pool.window_restarts(&runtime);
    let sessions = restarted(&pool, &window, &root);
    sessions.close_what_was_not_reattached();

    assert_eq!(
        placed(&sessions.browsers_left()),
        [(Some("builds"), Some("builds/builds"), program.as_str())]
    );
}

/// A window before this one started a browser on pool `builds`'s runner, and the restarted window
/// holds the project there: through the person's shell it takes back where `beside_a_shell`, else
/// as it asks the pool what it left (#8485). Then the runner begins to drain and a chat starts
/// during the put back, so routing moves the project's next chats to the pool's runner now, and
/// the host it held stays on the draining runner, its link under the pool's name (#8506).
fn a_browser_left_as_its_runner_began_to_drain(
    pool: &Pool,
    root: &Path,
    runtime: &tokio::runtime::Runtime,
    beside_a_shell: bool,
) -> LeftThere {
    let program = a_runner_browser(&pool.connection, root);
    let their_shell = Opening {
        size: SIZE,
        ..Opening::default()
    };
    let stayed = beside_a_shell.then(|| {
        routed_as_the_app(&pool.connection, root)
            .open(None, &their_shell, &|_| {})
            .expect("it starts on the runner")
    });
    let window = pool.window_restarts(runtime);
    let sessions = restarted(pool, &window, root);
    match stayed {
        Some(stayed) => {
            until("the runner gives its chat back", || {
                sessions.left_running_in(stayed, None)
            });
            sessions.reattach(stayed, &|_| {}).expect("taken back");
        }
        None => sessions.close_what_was_not_reattached(),
    }

    pool.follows();
    let moved_on = sessions
        .open(None, &their_shell, &|_| {})
        .expect("a start during the put back runs on the pool's runner now");
    until("the pool's runner now runs it", || {
        pool.new.ran().len() == 1
    });
    assert_eq!(sessions.pool_of(moved_on).as_deref(), Some(OLD));
    if beside_a_shell {
        sessions.close_what_was_not_reattached();
    }
    let left = sessions.browsers_left();
    LeftThere {
        window,
        _sessions: sessions,
        program,
        left,
    }
}

/// **A browser on a runner that began to drain during the put back reaches it named by that
/// runner** (#8506): the host routing moved off it holds its link under the pool's name, and the
/// browser is handed over by the runner it runs on, not left out, nor named by the pool's runner
/// now.
#[test]
fn a_browser_on_a_runner_that_began_to_drain_during_the_put_back_reaches_it_named_by_that_runner() {
    let runtime = a_runtime();
    for beside_a_shell in [true, false] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();

        let there =
            a_browser_left_as_its_runner_began_to_drain(&pool, &root, &runtime, beside_a_shell);

        assert_eq!(
            placed(&there.left),
            [(
                Some("builds"),
                Some("builds/builds"),
                there.program.as_str()
            )],
            "beside a shell {beside_a_shell}"
        );
    }
}

/// **A browser on a runner that began to drain during the put back, which nothing takes back, is
/// ended there** (#8506): over the link the host routing moved off it already holds, since a link
/// of the runner's own name would be refused.
#[test]
fn a_browser_on_a_runner_that_began_to_drain_during_the_put_back_is_ended_there() {
    use crate::chatbrowsers::{AsPersona, Back, ChatBrowsers, Driver};
    let runtime = a_runtime();
    for beside_a_shell in [true, false] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let there =
            a_browser_left_as_its_runner_began_to_drain(&pool, &root, &runtime, beside_a_shell);
        let driver: Arc<dyn Driver> = Arc::new(crate::browsers::WindowBrowsers::new(Arc::clone(
            &there.window,
        )));
        assert!(
            !pool.old_browsers.started()[0].shown().stopped,
            "it runs on the draining runner until the put back"
        );

        crate::chatbrowsers::take_back_from(
            there.left,
            &Back {
                open: &|_| None,
                as_persona: &|_| AsPersona::default(),
                may_log_in: &|_, _| Ok(()),
            },
            &ChatBrowsers::default(),
            Some(&driver),
            &root,
        );

        until(
            &format!("it is ended on the draining runner, beside a shell {beside_a_shell}"),
            || pool.old_browsers.started()[0].shown().stopped,
        );
    }
}

/// **A browser on a runner that began to drain during the put back is taken back there** (#8506):
/// driven over the link the host routing moved off it holds, its chip still naming its pool.
#[test]
fn a_browser_on_a_runner_that_began_to_drain_during_the_put_back_is_taken_back_and_driven_there() {
    use crate::chatbrowsers::Driver as _;
    let runtime = a_runtime();
    for beside_a_shell in [true, false] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let there =
            a_browser_left_as_its_runner_began_to_drain(&pool, &root, &runtime, beside_a_shell);
        let browsers = crate::browsers::WindowBrowsers::new(Arc::clone(&there.window));
        let [left] = there.left.as_slice() else {
            panic!(
                "one browser is left beside a shell {beside_a_shell}: {:?}",
                there.left
            );
        };

        browsers.taken_back(
            &root,
            left.pool.as_deref(),
            left.runner
                .as_ref()
                .map(crate::host::DrainingRunner::as_str),
            &left.browser.program,
        );
        let browsed = browsers.act(
            &there.program,
            "c-2",
            purlis_session_protocol::browsing::Act::Pages,
            purlis_session_protocol::browsing::BrowserReach::default(),
        );

        assert_eq!(browsers.pool_of(&there.program).as_deref(), Some("builds"));
        assert!(
            browsed
                .expect("its act reaches it on the draining runner")
                .settled,
            "beside a shell {beside_a_shell}"
        );
        assert_eq!(pool.old_browsers.started()[0].shown().acts.len(), 1);
    }
}

/// **A link that ended with the window's earlier host is never answered as open** (#8506, #2007):
/// after that host started again, a browser on a draining runner is not driven or ended over a
/// link that leads nowhere, which the window's browsers would otherwise take before dialling. One
/// whose host ran on is open still (#10915).
#[test]
fn a_link_that_ended_with_the_windows_earlier_host_is_not_answered_as_open() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let to_it = pool.connection.to_a_pool("builds");
    let link = to_it
        .of_project(&root, Duration::from_secs(5))
        .expect("the pool's runner is reached");

    the_windows_link_is_made_again(&pool, &runtime);
    let open: Vec<u64> = to_it.links_open(&root).iter().map(|one| one.id).collect();
    assert_eq!(open, [link.id], "its host ran on");

    link.client.end_link();
    until("the link has ended", || link.has_ended());
    the_windows_link_is_made_again(&pool, &runtime);
    assert_eq!(to_it.links_open(&root).len(), 0, "it ended with its host");
}

/// The project's chats on a restarted `window`, as the app routes them once every workspace moved
/// off pool `builds` (#8507): no setting runs a chat there, and the pools the window named a link
/// of the project to are asked, as the app reads them.
fn moved_off(
    pool: &Pool,
    window: &Arc<Connection>,
    root: &Path,
) -> crate::routedsessions::RoutedSessions {
    moved_off_routing(pool, window, root, Arc::new(|_, _| Ok(None)))
}

/// [`moved_off`], each chat routed by `runs_on`.
fn moved_off_routing(
    pool: &Pool,
    window: &Arc<Connection>,
    root: &Path,
    runs_on: crate::routedsessions::RunsOn,
) -> crate::routedsessions::RoutedSessions {
    moved_off_routing_on(pool, window, root, runs_on, Arc::new(Default::default))
}

/// [`moved_off_routing`], the pools workspaces run on as `on_pools` says.
fn moved_off_routing_on(
    pool: &Pool,
    window: &Arc<Connection>,
    root: &Path,
    runs_on: crate::routedsessions::RunsOn,
    on_pools: crate::routedsessions::OnPools,
) -> crate::routedsessions::RoutedSessions {
    let connection = Arc::clone(window);
    let place = root.to_path_buf();
    let config = pool.config.path().to_path_buf();
    crate::routedsessions::RoutedSessions::new(
        root,
        Box::new(HostedSessions::new(Arc::clone(window), root)),
        runs_on,
        on_pools,
        Arc::new(move |name| {
            Ok(Box::new(HostedSessions::on_a_pools_runner(
                connection.to_a_pool(name),
                &place,
            )) as Box<dyn SessionHost>)
        }),
    )
    .taking_back_from(Arc::new({
        let config = config.clone();
        move |of| {
            purlis_core::runners::draining(&config)
                .unwrap()
                .into_iter()
                .filter(|kept| kept.pool() == of)
                .map(|kept| Ok::<_, String>(format!("{of}/{}", kept.name())))
                .collect()
        }
    }))
    .asking_each_pool_linked_to(crate::routedsessions::pools_linked_to(
        window, &config, root,
    ))
}

/// **A pool no workspace runs on any more is still asked for the browsers it left** (#8507): the
/// window named a link of the project to it, so a restart hands the put back what its runner
/// still runs, and what its draining runner does, named by that runner.
#[test]
fn a_browser_left_on_a_pool_no_workspace_runs_on_any_more_reaches_the_put_back() {
    let runtime = a_runtime();
    for drains in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let program = a_runner_browser(&pool.connection, &root);
        if drains {
            pool.follows();
        }

        let window = pool.window_restarts(&runtime);
        let sessions = moved_off(&pool, &window, &root);
        sessions.close_what_was_not_reattached();

        let runner = drains.then_some("builds/builds");
        assert_eq!(
            placed(&sessions.browsers_left()),
            [(Some("builds"), runner, program.as_str())],
            "its runner drains {drains}"
        );
    }
}

/// **A browser left on a pool no workspace runs on any more, which nothing takes back, is ended
/// there** (#8507): none runs on with no row or tab.
#[test]
fn a_browser_left_on_a_pool_no_workspace_runs_on_any_more_is_ended_there() {
    use crate::chatbrowsers::{AsPersona, Back, ChatBrowsers, Driver};
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root);
    sessions.close_what_was_not_reattached();
    let driver: Arc<dyn Driver> =
        Arc::new(crate::browsers::WindowBrowsers::new(Arc::clone(&window)));

    crate::chatbrowsers::take_back_from(
        sessions.browsers_left(),
        &Back {
            open: &|_| None,
            as_persona: &|_| AsPersona::default(),
            may_log_in: &|_, _| Ok(()),
        },
        &ChatBrowsers::default(),
        Some(&driver),
        &root,
    );

    until("it is ended on the pool's runner", || {
        pool.old_browsers.started()[0].shown().stopped
    });
}

/// **A restart never wakes the runner of a pool no workspace runs on any more** (#8507, #2051):
/// one that does not run now is not asked, so no link to it is made.
#[test]
fn a_restart_makes_no_link_to_a_pool_no_workspace_runs_on_whose_runner_does_not_run_now() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let linked_before = pool.relays.lock().unwrap().len();
    let sessions = moved_off(&pool, &window, &root)
        .asking_only_where_it_runs(Arc::new(|pool| pool != "builds"));

    sessions.close_what_was_not_reattached();

    assert_eq!(placed(&sessions.browsers_left()), []);
    assert_eq!(
        pool.relays.lock().unwrap()[linked_before..],
        [] as [String; 0],
        "no link was made to the runner that does not run"
    );
}

/// **A restart asks no pool the window never named a link of the project to** (#8507): another
/// project's pool, or one this one never ran on, holds nothing of it.
#[test]
fn a_restart_asks_no_pool_the_project_was_never_linked_to() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let (_elsewhere, another) = a_project();
    a_runner_browser(&pool.connection, &another);
    let window = pool.window_restarts(&runtime);
    let linked_before = pool.relays.lock().unwrap().len();
    let sessions = moved_off(&pool, &window, &root);

    sessions.close_what_was_not_reattached();

    assert_eq!(placed(&sessions.browsers_left()), []);
    assert_eq!(
        pool.relays.lock().unwrap()[linked_before..],
        [] as [String; 0],
        "no link was made for a project never linked there"
    );
}

/// **A pool no workspace runs on any more that left nothing is let go of** (#8507): the put back
/// keeps no link to it open, which would keep its runner from suspending.
#[test]
fn a_pool_no_workspace_runs_on_that_left_nothing_keeps_no_link_open() {
    let runtime = a_runtime();
    for drains in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        // Linked to under the window's name for the project there, and nothing started.
        pool.connection
            .to_a_pool("builds")
            .of_project(&root, Duration::from_secs(5))
            .expect("the pool's runner is reached");
        if drains {
            pool.follows();
        }
        let window = pool.window_restarts(&runtime);
        let sessions = moved_off(&pool, &window, &root);
        sessions.close_what_was_not_reattached();

        assert_eq!(placed(&sessions.browsers_left()), []);
        for named in ["builds", "builds/builds"] {
            assert_eq!(
                window.to_a_pool(named).links_of(&root).len(),
                0,
                "no link to {named} is kept open, its runner draining {drains}"
            );
        }
    }
}

/// **A chat taken back on a draining runner of a pool no workspace runs on keeps its link**
/// (#8507): the runner is asked for its browsers through the host the chat came back on, and
/// though it left none, the link the chat runs over is not let go of.
#[test]
fn a_chat_taken_back_on_a_moved_off_pools_draining_runner_keeps_its_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let config = pool.config.path().to_path_buf();
    purlis_core::machine::update(&config, |store| store.remember(&root, 1)).unwrap();
    let their_shell = Opening {
        size: SIZE,
        ..Opening::default()
    };
    let stayed = routed_as_the_app(&pool.connection, &root)
        .every_start_in("w")
        .keeping_chats_on_this_machine(config.clone(), root.clone())
        .open(None, &their_shell, &|_| {})
        .expect("it starts on the runner");
    until("its record is kept", || {
        purlis_core::machine::read(&config)
            .store
            .recent(&root)
            .is_some_and(|entry| entry.chats_on_pools.contains_key(&stayed))
    });
    pool.follows();

    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root)
        .keeping_chats_on_this_machine(config.clone(), root.clone());
    until("the draining runner gives its chat back", || {
        sessions.left_running_in(stayed, Some("w"))
    });
    sessions.reattach(stayed, &|_| {}).expect("taken back");
    let ids = || -> Vec<u64> {
        window
            .to_a_pool("builds/builds")
            .links_of(&root)
            .iter()
            .map(|link| link.id())
            .collect()
    };
    let before = ids();
    assert_eq!(before.len(), 1, "the chat came back over one link");

    sessions.close_what_was_not_reattached();

    assert_eq!(placed(&sessions.browsers_left()), []);
    assert_eq!(
        ids(),
        before,
        "the link the chat runs over is kept, not dialled again"
    );
    sessions
        .input(stayed, b"still there\n")
        .expect("typed into on the draining runner");
}

/// The put back of a restarted `window`, with no chat open to take a browser back: every browser
/// `sessions` left is ended where it runs, and the routing is told none was taken back (#8533).
fn a_put_back_that_ends_every_browser(
    sessions: &crate::routedsessions::RoutedSessions,
    window: &Arc<Connection>,
    root: &Path,
) {
    use crate::chatbrowsers::{AsPersona, Back, ChatBrowsers, Driver};
    let driver: Arc<dyn Driver> =
        Arc::new(crate::browsers::WindowBrowsers::new(Arc::clone(window)));
    let kept = crate::chatbrowsers::take_back_from(
        sessions.browsers_left(),
        &Back {
            open: &|_| None,
            as_persona: &|_| AsPersona::default(),
            may_log_in: &|_, _| Ok(()),
        },
        &ChatBrowsers::default(),
        Some(&driver),
        root,
    );
    assert_eq!(placed(&kept), [], "nothing is taken back");
    sessions.browsers_put_back(&kept);
    sessions.let_go_has_run();
}

/// The ids of the links `window` holds the project at `root` on to `named`'s runner.
fn link_ids(window: &Arc<Connection>, named: &str, root: &Path) -> Vec<u64> {
    window
        .to_a_pool(named)
        .links_of(root)
        .iter()
        .map(|link| link.id())
        .collect()
}

/// **A pool no workspace runs on any more, whose one browser the put back ended, is let go of**
/// (#8533), as one that left nothing is: no link to its runner is kept open, which would keep it
/// from suspending until the window quits. Its runner draining or not.
#[test]
fn a_moved_off_pool_whose_one_browser_the_put_back_ended_keeps_no_link_open() {
    let runtime = a_runtime();
    for drains in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        a_runner_browser(&pool.connection, &root);
        if drains {
            pool.follows();
        }
        let window = pool.window_restarts(&runtime);
        let sessions = moved_off(&pool, &window, &root);
        sessions.close_what_was_not_reattached();
        let reached = if drains { "builds/builds" } else { "builds" };
        assert_eq!(
            link_ids(&window, reached, &root).len(),
            1,
            "the browser's runner is reached as the put back reads it, draining {drains}"
        );

        a_put_back_that_ends_every_browser(&sessions, &window, &root);

        until("it is ended on the pool's runner", || {
            pool.old_browsers.started()[0].shown().stopped
        });
        for named in ["builds", "builds/builds"] {
            assert_eq!(
                link_ids(&window, named, &root),
                [] as [u64; 0],
                "no link to {named} is kept open, its runner draining {drains}"
            );
        }
    }
}

/// **A pool no workspace runs on any more keeps the link a browser the put back took back goes
/// on over** (#8533, #8507): only one whose every browser was ended is let go of.
#[test]
fn a_moved_off_pool_whose_browser_the_put_back_took_back_keeps_its_link() {
    let runtime = a_runtime();
    for drains in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        a_runner_browser(&pool.connection, &root);
        if drains {
            pool.follows();
        }
        let window = pool.window_restarts(&runtime);
        let sessions = moved_off(&pool, &window, &root);
        sessions.close_what_was_not_reattached();
        let reached = if drains { "builds/builds" } else { "builds" };
        let before = link_ids(&window, reached, &root);
        assert_eq!(before.len(), 1, "draining {drains}");

        let left = sessions.browsers_left();
        sessions.browsers_put_back(&left);
        sessions.let_go_has_run();

        assert_eq!(
            link_ids(&window, reached, &root),
            before,
            "the link it goes on over is kept, its runner draining {drains}"
        );
    }
}

/// **A pool no workspace runs on any more whose runner a live chat came back on keeps its link**
/// (#8533, #8524's review), though the put back ended the browser left beside it: that link is
/// the one the chat runs over.
#[test]
fn a_moved_off_pool_whose_runner_a_live_chat_came_back_on_keeps_its_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let config = pool.config.path().to_path_buf();
    purlis_core::machine::update(&config, |store| store.remember(&root, 1)).unwrap();
    let their_shell = Opening {
        size: SIZE,
        ..Opening::default()
    };
    let came_back = routed_as_the_app(&pool.connection, &root)
        .every_start_in("w")
        .keeping_chats_on_this_machine(config.clone(), root.clone())
        .open(None, &their_shell, &|_| {})
        .expect("it starts on the runner");
    until("its record is kept", || {
        purlis_core::machine::read(&config)
            .store
            .recent(&root)
            .is_some_and(|entry| entry.chats_on_pools.contains_key(&came_back))
    });
    a_runner_browser(&pool.connection, &root);

    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root)
        .keeping_chats_on_this_machine(config.clone(), root.clone());
    until("the pool's runner gives its chat back", || {
        sessions.left_running_in(came_back, Some("w"))
    });
    sessions.reattach(came_back, &|_| {}).expect("taken back");
    let before = link_ids(&window, "builds", &root);
    assert_eq!(before.len(), 1, "the chat came back over one link");
    sessions.close_what_was_not_reattached();

    a_put_back_that_ends_every_browser(&sessions, &window, &root);

    until("the browser is ended on the pool's runner", || {
        pool.old_browsers.started()[0].shown().stopped
    });
    assert_eq!(
        link_ids(&window, "builds", &root),
        before,
        "the link the chat runs over is kept"
    );
    sessions
        .input(came_back, b"still there\n")
        .expect("typed into on the pool's runner");
}

/// A chat of workspace `w` started on pool `builds`'s runner and kept in this machine's store, as
/// a window before a restart left it.
fn a_kept_chat_on_builds(pool: &Pool, root: &Path) -> u32 {
    let config = pool.config.path().to_path_buf();
    purlis_core::machine::update(&config, |store| store.remember(root, 1)).unwrap();
    let their_shell = Opening {
        size: SIZE,
        ..Opening::default()
    };
    let chat = routed_as_the_app(&pool.connection, root)
        .every_start_in("w")
        .keeping_chats_on_this_machine(config.clone(), root.to_path_buf())
        .open(None, &their_shell, &|_| {})
        .expect("it starts on the runner");
    until("its record is kept", || {
        purlis_core::machine::read(&config)
            .store
            .recent(root)
            .is_some_and(|entry| entry.chats_on_pools.contains_key(&chat))
    });
    chat
}

/// **A workspace moved off a pool where it had a chat: once the put back has settled that chat
/// and ended the browser left beside it, no link to the pool's runner is kept** (#8533, #4590):
/// the host the put back made to settle the chat is let go of as one that left nothing is.
#[test]
fn a_moved_off_pool_whose_kept_chat_was_settled_and_browser_ended_keeps_no_link_open() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let config = pool.config.path().to_path_buf();
    let settled = a_kept_chat_on_builds(&pool, &root);
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root)
        .keeping_chats_on_this_machine(config.clone(), root.clone());

    sessions.close_what_was_not_reattached();
    a_put_back_that_ends_every_browser(&sessions, &window, &root);

    assert!(
        purlis_core::machine::read(&config)
            .store
            .recent(&root)
            .is_none_or(|entry| !entry.chats_on_pools.contains_key(&settled)),
        "the chat kept there is settled"
    );
    until("the browser is ended on the pool's runner", || {
        pool.old_browsers.started()[0].shown().stopped
    });
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link to the pool's runner is kept open"
    );
}

/// **A chat that stayed on a moved-off pool's draining runner keeps the link it runs over, and
/// the pool's runner now, which the put back reached to look for it, is let go of** (#8533): a
/// chat holds only the link of the host it is held on.
#[test]
fn a_chat_on_a_moved_off_pools_draining_runner_keeps_its_link_and_the_pools_runner_now_is_let_go_of()
 {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let config = pool.config.path().to_path_buf();
    let stayed = a_kept_chat_on_builds(&pool, &root);
    pool.follows();
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root)
        .keeping_chats_on_this_machine(config.clone(), root.clone());
    until("the draining runner gives its chat back", || {
        sessions.left_running_in(stayed, Some("w"))
    });
    sessions.reattach(stayed, &|_| {}).expect("taken back");
    let before = link_ids(&window, "builds/builds", &root);
    assert_eq!(before.len(), 1, "the chat came back over one link");
    sessions.close_what_was_not_reattached();

    a_put_back_that_ends_every_browser(&sessions, &window, &root);

    assert_eq!(
        link_ids(&window, "builds/builds", &root),
        before,
        "the link the chat runs over is kept"
    );
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "the pool's runner now holds nothing of the window's"
    );
    sessions
        .input(stayed, b"still there\n")
        .expect("typed into on the draining runner");
}

/// **A pool no workspace runs on any more that a chat was started on during the put back keeps
/// its link** (#8533): the pool's runner was read for its browser alone, but by the time the put
/// back has ended it, the chat runs over that same link.
#[test]
fn a_moved_off_pool_a_chat_started_on_during_the_put_back_keeps_its_link() {
    use purlis_core::machine::StartChoice;
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off_routing(
        &pool,
        &window,
        &root,
        Arc::new(|_, start| match start {
            Some(StartChoice::Pool(pool)) => Ok(Some(pool.clone())),
            _ => Ok(None),
        }),
    );
    sessions.close_what_was_not_reattached();
    let before = link_ids(&window, "builds", &root);
    assert_eq!(before.len(), 1, "the put back reads the pool's runner");
    let started = sessions
        .open_named(
            None,
            &Named {
                runs_on: Some(StartChoice::Pool("builds".to_owned())),
                ..by_its_names()
            },
            Default::default(),
            &|_| {},
        )
        .expect("it starts on the pool it chose")
        .number;

    a_put_back_that_ends_every_browser(&sessions, &window, &root);

    until("the browser is ended on the pool's runner", || {
        pool.old_browsers.started()[0].shown().stopped
    });
    assert_eq!(
        link_ids(&window, "builds", &root),
        before,
        "the link the chat started over is kept"
    );
    sessions
        .input(started, b"still there\n")
        .expect("typed into on the pool's runner");
}

/// Whether `config`'s store owes workspace `w`'s branches from pool `builds` for the project at
/// `root` (#4590): what a fetch after the put back brings back from a pool no workspace runs on.
fn owes_w_from_builds(config: &Path, root: &Path) -> bool {
    purlis_core::pools::branches_to_fetch(config, root)
        .get("builds")
        .is_some_and(|workspaces| workspaces.contains("w"))
}

/// **A fetch after the put back from a pool no workspace runs on any more lets go of the link it
/// made** (#8549, #8533): once the put back has settled the chat kept there and let go of the
/// pool's runner, the branches that chat still owes are fetched over a link of their own, and no
/// link to that runner is kept once they have come back. The runner may suspend again.
#[test]
fn a_fetch_from_a_moved_off_pool_after_the_put_back_keeps_no_link_open() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let config = pool.config.path().to_path_buf();
    a_kept_chat_on_builds(&pool, &root);
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root)
        .keeping_chats_on_this_machine(config.clone(), root.clone());
    sessions.close_what_was_not_reattached();
    a_put_back_that_ends_every_browser(&sessions, &window, &root);
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "the put back let go of the pool's runner"
    );
    sessions.chats_kept_settled();
    assert!(
        owes_w_from_builds(&config, &root),
        "the settled chat's branches are owed from the pool"
    );

    let _ = sessions.fetches_back_what_is_owed();

    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link to the pool's runner is kept once the fetch is done"
    );
}

/// **A fetch from a pool no workspace runs on any more keeps the link a live chat runs over**
/// (#8549, D-8533-2): only a link nothing of the window's runs on is let go of.
#[test]
fn a_fetch_from_a_moved_off_pool_a_live_chat_came_back_on_keeps_its_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let config = pool.config.path().to_path_buf();
    let came_back = a_kept_chat_on_builds(&pool, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root)
        .keeping_chats_on_this_machine(config.clone(), root.clone());
    until("the pool's runner gives its chat back", || {
        sessions.left_running_in(came_back, Some("w"))
    });
    sessions.reattach(came_back, &|_| {}).expect("taken back");
    sessions.close_what_was_not_reattached();
    a_put_back_that_ends_every_browser(&sessions, &window, &root);
    let before = link_ids(&window, "builds", &root);
    assert_eq!(before.len(), 1, "the chat came back over one link");

    let _ = sessions.fetches_back_what_is_owed();

    assert_eq!(
        link_ids(&window, "builds", &root),
        before,
        "the link the chat runs over is kept"
    );
    sessions
        .input(came_back, b"still there\n")
        .expect("typed into on the pool's runner");
}

/// **A fetch from a pool no workspace runs on any more, whose chat stayed on a draining runner,
/// lets go of the link it made to the pool's runner now and keeps the one the chat runs over**
/// (#8549, D-8533-2): the guard is per link.
#[test]
fn a_fetch_from_a_moved_off_pool_lets_go_of_the_pools_runner_now_and_keeps_a_draining_chats_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let config = pool.config.path().to_path_buf();
    let stayed = a_kept_chat_on_builds(&pool, &root);
    pool.follows();
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root)
        .keeping_chats_on_this_machine(config.clone(), root.clone());
    until("the draining runner gives its chat back", || {
        sessions.left_running_in(stayed, Some("w"))
    });
    sessions.reattach(stayed, &|_| {}).expect("taken back");
    sessions.close_what_was_not_reattached();
    a_put_back_that_ends_every_browser(&sessions, &window, &root);
    let before = link_ids(&window, "builds/builds", &root);
    assert_eq!(before.len(), 1, "the chat came back over one link");
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "the put back let go of the pool's runner now"
    );

    let _ = sessions.fetches_back_what_is_owed();

    assert_eq!(
        link_ids(&window, "builds/builds", &root),
        before,
        "the link the chat runs over is kept"
    );
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "the link the fetch made to the pool's runner now is let go of"
    );
    sessions
        .input(stayed, b"still there\n")
        .expect("typed into on the draining runner");
}

/// **A fetch from a pool no workspace runs on any more that runs across a restart's put back
/// keeps the link a browser was taken back over** (#8549's review): the fetch made the pool's host
/// before the restart asked the pool, so the restart reads that host's browsers, and the put back
/// takes one back over its link. Every link of such a pool counts as used from the restart's ask
/// until the put back says what it took back, and one a browser was taken back over after that.
#[test]
fn a_fetch_across_a_put_back_that_takes_a_browser_back_keeps_that_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root);
    let held_before = sessions.hosts_of("builds");
    let _ = sessions.fetches_back_from("builds", "w");
    let made = link_ids(&window, "builds", &root);
    assert_eq!(made.len(), 1, "the fetch reached the pool's runner");

    sessions.close_what_was_not_reattached();
    sessions.a_fetch_ends("builds", &held_before);
    assert_eq!(
        link_ids(&window, "builds", &root),
        made,
        "kept while the put back has not said what it took back"
    );

    let left = sessions.browsers_left();
    assert_eq!(
        placed(&left),
        [(Some("builds"), None, program.as_str())],
        "the restart read the browser over the fetch's host"
    );
    sessions.browsers_put_back(&left);
    sessions.let_go_has_run();
    sessions.a_fetch_ends("builds", &held_before);

    assert_eq!(
        link_ids(&window, "builds", &root),
        made,
        "the link the browser was taken back over is kept"
    );
}

/// **A restart asks a pool no workspace runs on any more itself where a fetch lets go of the host
/// it made there meanwhile** (#8549's re-review): the restart reads whether the pool has a host
/// under the pool's lock, which the fetch's let-go holds, so it never counts on a host about to go.
/// The browser left there reaches the put back.
#[test]
fn a_restart_asks_a_moved_off_pool_whose_fetch_host_goes_as_it_asks() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root);
    let _ = sessions.fetches_back_from("builds", "w");
    assert_eq!(
        link_ids(&window, "builds", &root).len(),
        1,
        "the fetch made the pool's host"
    );

    let pools_lock = sessions.pools_lock("builds");
    std::thread::scope(|scope| {
        let letting_go = pools_lock.lock().expect("the pool's lock");
        let restart = scope.spawn(|| sessions.close_what_was_not_reattached());
        until("the put back is under way", || sessions.is_putting_back());
        // Time for a restart that reads the pool's hosts without its lock to have read them.
        std::thread::sleep(std::time::Duration::from_millis(300));
        sessions.a_fetch_lets_go_of_the_pools_host("builds");
        drop(letting_go);
        restart.join().expect("the restart asks");
    });

    assert_eq!(
        placed(&sessions.browsers_left()),
        [(Some("builds"), None, program.as_str())],
        "the browser left there reaches the put back"
    );
}

/// **A host a fetch made of a pool no workspace runs on any more, whose fetch ended during the
/// put back, is let go of once the put back is over** (#8549's re-review): it is handed to the
/// put back, which lets it go as one it made when no browser was taken back over it.
#[test]
fn a_fetch_that_ends_during_the_put_back_hands_its_host_to_the_put_back() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root);
    let held_before = sessions.hosts_of("builds");
    let _ = sessions.fetches_back_from("builds", "w");
    let made = link_ids(&window, "builds", &root);
    assert_eq!(made.len(), 1, "the fetch reached the pool's runner");
    sessions.close_what_was_not_reattached();
    sessions.a_fetch_ends("builds", &held_before);
    assert_eq!(
        link_ids(&window, "builds", &root),
        made,
        "kept while the put back is under way"
    );

    a_put_back_that_ends_every_browser(&sessions, &window, &root);

    until("the browser is ended on the pool's runner", || {
        pool.old_browsers.started()[0].shown().stopped
    });
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link to the pool's runner is kept once the put back is over"
    );
}

/// **A host a fetch made of a pool no workspace runs on any more is kept while a chat started there
/// runs over it** (#8549's review, D-8533-2): the start took the host the fetch made, so the fetch's
/// end lets go of nothing.
#[test]
fn the_end_of_a_fetch_keeps_the_host_it_made_that_a_chat_started_on() {
    use purlis_core::machine::StartChoice;
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off_routing(
        &pool,
        &window,
        &root,
        Arc::new(|_, start| match start {
            Some(StartChoice::Pool(pool)) => Ok(Some(pool.clone())),
            _ => Ok(None),
        }),
    );
    sessions.close_what_was_not_reattached();
    a_put_back_that_ends_every_browser(&sessions, &window, &root);
    let held_before = sessions.hosts_of("builds");
    let started = sessions
        .open_named(
            None,
            &Named {
                runs_on: Some(StartChoice::Pool("builds".to_owned())),
                ..by_its_names()
            },
            Default::default(),
            &|_| {},
        )
        .expect("it starts on the pool it chose")
        .number;
    let before = link_ids(&window, "builds", &root);
    assert_eq!(before.len(), 1, "the chat started over one link");

    sessions.a_fetch_ends("builds", &held_before);

    assert_eq!(
        link_ids(&window, "builds", &root),
        before,
        "the link the chat started over is kept"
    );
    sessions
        .input(started, b"still there\n")
        .expect("typed into on the pool's runner");
}

/// **A pool no workspace runs on any more lets go of the link a browser was taken back over once
/// that browser ends** (#8630 a): nothing else holds the link, so its runner may suspend before the
/// window quits. Its runner draining or not.
#[test]
fn a_moved_off_pools_link_a_browser_was_taken_back_over_is_let_go_of_as_that_browser_ends() {
    let runtime = a_runtime();
    for drains in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let program = a_runner_browser(&pool.connection, &root);
        if drains {
            pool.follows();
        }
        let window = pool.window_restarts(&runtime);
        let sessions = moved_off(&pool, &window, &root);
        sessions.close_what_was_not_reattached();
        let reached = if drains { "builds/builds" } else { "builds" };
        let left = sessions.browsers_left();
        sessions.browsers_put_back(&left);
        sessions.let_go_has_run();
        assert_eq!(
            link_ids(&window, reached, &root).len(),
            1,
            "kept while the browser runs, draining {drains}"
        );

        sessions.a_browser_ended(&program);
        sessions.let_go_has_run();

        assert_eq!(
            link_ids(&window, reached, &root),
            [] as [u64; 0],
            "no link to {reached} is kept once its browser ended, draining {drains}"
        );
    }
}

/// **A moved-off pool's link two browsers were taken back over is kept until both end** (#8630 a):
/// the end of one leaves the other running over it.
#[test]
fn a_moved_off_pools_link_two_browsers_were_taken_back_over_is_kept_until_both_end() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let first = a_runner_browser(&pool.connection, &root);
    let second = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root);
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    assert_eq!(left.len(), 2, "both browsers reach the put back");
    sessions.browsers_put_back(&left);
    sessions.let_go_has_run();
    let before = link_ids(&window, "builds", &root);
    assert_eq!(before.len(), 1);

    sessions.a_browser_ended(&first);
    sessions.let_go_has_run();
    assert_eq!(
        link_ids(&window, "builds", &root),
        before,
        "kept while the second browser runs over it"
    );

    sessions.a_browser_ended(&second);
    sessions.let_go_has_run();
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "let go of once both have ended"
    );
}

/// **A moved-off pool's link a browser was taken back over is let go of as the window hears that
/// browser's engine end** (#8630 a): the end reaches the routing the way the window tells it
/// (`chatbrowsers::engine_ended`, through the project's chats), not by a call on the routing.
#[test]
fn a_moved_off_pools_link_is_let_go_of_as_the_window_hears_its_browsers_engine_end() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let routing = moved_off(&pool, &window, &root);
    let let_go = routing.let_go_waits();
    let routing = std::sync::Mutex::new(Some(Box::new(routing) as Box<dyn SessionHost>));
    let planes = crate::planes::Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .running_sessions_on(Arc::new(move |_, _| {
            lock(&routing).take().expect("one project is held")
        }));
    let held = planes.held(&planes.open(&root)).expect("held");
    let sessions = held.chats().sessions();
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    sessions.browsers_put_back(&left);
    let_go.have_run();
    assert_eq!(
        link_ids(&window, "builds", &root).len(),
        1,
        "kept while the browser runs"
    );

    crate::chatbrowsers::engine_ended(&[Arc::clone(&held)], &program);
    let_go.have_run();

    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link is kept once the window heard the browser end"
    );
}

/// **A moved-off pool's link a browser was left running over for want of a driver is let go of as
/// that browser's engine ends on the runner** (#8680): no window follows it, so the routing hears
/// its end over the link itself, as a taken-back browser's is heard. Its runner draining or not.
#[test]
fn a_moved_off_pools_link_a_browser_runs_on_over_for_want_of_a_driver_is_let_go_of_as_it_ends() {
    let runtime = a_runtime();
    for drains in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        a_runner_browser(&pool.connection, &root);
        if drains {
            pool.follows();
        }
        let window = pool.window_restarts(&runtime);
        let (_planes, let_go) = put_back_with_no_driver(&pool, &window, &root);
        let reached = if drains { "builds/builds" } else { "builds" };
        assert_eq!(
            link_ids(&window, reached, &root).len(),
            1,
            "kept while the browser runs, draining {drains}"
        );

        pool.old_browsers.started()[0].ends(Exit::Code(0));

        until(
            &format!("the link to {reached} is let go of, draining {drains}"),
            || {
                let_go.have_run();
                link_ids(&window, reached, &root).is_empty()
            },
        );
    }
}

/// **A moved-off pool's link two browsers run on over for want of a driver is kept until both end**
/// (#8680): the end of one, heard over the link, leaves the other running over it.
#[test]
fn a_moved_off_pools_link_two_browsers_run_on_over_for_want_of_a_driver_is_kept_until_both_end() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let (_planes, let_go) = put_back_with_no_driver(&pool, &window, &root);
    let before = link_ids(&window, "builds", &root);
    assert_eq!(before.len(), 1, "kept while both browsers run");

    pool.old_browsers.started()[0].ends(Exit::Code(0));
    // The end reaches the routing on the link's own thread: time for it to have, and for any
    // let-go pass it began to have run.
    std::thread::sleep(Duration::from_millis(300));
    let_go.have_run();
    assert_eq!(
        link_ids(&window, "builds", &root),
        before,
        "kept while the second browser runs over it"
    );

    pool.old_browsers.started()[1].ends(Exit::Code(0));
    until(
        "the link to builds is let go of once both have ended",
        || {
            let_go.have_run();
            link_ids(&window, "builds", &root).is_empty()
        },
    );
}

/// **A browser whose engine ended before the window came back holds no link, though no driver
/// takes it back** (#8680): no end is heard of it again, so the link would be held until the
/// window quits.
#[test]
fn a_moved_off_pools_browser_that_ended_before_the_window_came_back_holds_no_link_with_no_driver() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    pool.old_browsers.started()[0].ends(Exit::Code(0));
    let window = pool.window_restarts(&runtime);

    let (_planes, let_go) = put_back_with_no_driver(&pool, &window, &root);

    until("the link to builds is let go of", || {
        let_go.have_run();
        link_ids(&window, "builds", &root).is_empty()
    });
}

/// The project at `root` held as the app holds it on `window`, its routing moved off pool
/// `builds`, with no browser driver (as where the window drives no browser), and its put back
/// over: what it left is neither taken back nor ended. Answers the planes, which hold it, and what
/// waits on its let-go pass.
fn put_back_with_no_driver(
    pool: &Pool,
    window: &Arc<Connection>,
    root: &Path,
) -> (crate::planes::Planes, crate::routedsessions::LetGoWaits) {
    let routing = moved_off(pool, window, root);
    let let_go = routing.let_go_waits();
    let routing = std::sync::Mutex::new(Some(Box::new(routing) as Box<dyn SessionHost>));
    let planes = crate::planes::Planes::telling(Arc::new(|_| {}), crate::Shipped::default(), None)
        .running_sessions_on(Arc::new(move |_, _| {
            lock(&routing).take().expect("one project is held")
        }));
    let held = planes.held(&planes.open(root)).expect("held");
    held.chats().sessions().close_what_was_not_reattached();
    crate::chatbrowsers::take_back(&held);
    let_go.have_run();
    (planes, let_go)
}

/// **A browser left running for want of a driver on a pool a workspace still runs on holds its
/// link only until it ends** (#8733): the routing holds no host for that browser alone there, so
/// it follows its end over the pool's own. Once the workspace moves off, a host a fetch makes over
/// that link is let go of, as over a link no browser goes on over.
#[test]
fn a_routed_pools_link_a_browser_ran_on_over_for_want_of_a_driver_is_let_go_of_once_the_workspace_moves_off()
 {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let moved = Arc::new(AtomicBool::new(false));
    let sessions = routed_until_moved_off(&pool, &window, &root, Arc::clone(&moved));
    sessions.close_what_was_not_reattached();
    // As the put back with no driver does: nothing is taken back or ended, and each end is
    // followed where it runs.
    let left = sessions.browsers_left();
    assert_eq!(left.len(), 1, "the browser reaches the put back");
    sessions.browsers_put_back(&left);
    sessions.follow_the_ends_of(&left);
    sessions.let_go_has_run();

    pool.old_browsers.started()[0].ends(Exit::Code(0));
    // The end reaches the routing on the link's own thread.
    until("the routing hears the browser end", || {
        sessions.let_go_has_run();
        !sessions.a_browser_goes_over("builds")
    });
    moved.store(true, Ordering::SeqCst);
    // The pool's own host goes, as a let-go drops it, and a fetch makes another.
    {
        let replacing = sessions.pools_lock("builds");
        let _held = lock(&replacing);
        sessions.a_fetch_lets_go_of_the_pools_host("builds");
    }
    let held_before = sessions.hosts_of("builds");
    let _ = sessions.fetches_back_from("builds", "w");
    sessions.a_fetch_ends("builds", &held_before);
    sessions.let_go_has_run();

    assert!(
        !sessions.hosts_of("builds").has_its_own(),
        "the routing holds no host the fetch made"
    );
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link to the pool's runner is kept"
    );
}

/// **A driverless browser's end is heard as its runner's host starts again behind the relay**
/// (#8851): the relay keeps the window's link up across the runner's going and coming back, so
/// no link's end tells it, and the host that came back no longer lists the browser. The routing
/// asks it again as the link comes back, and holds the link no longer for that browser.
#[test]
fn a_driverless_browsers_end_is_heard_as_its_runner_starts_again_behind_the_relay() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = routed_until_moved_off(&pool, &window, &root, Arc::new(AtomicBool::new(false)));
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    assert_eq!(left.len(), 1, "the browser reaches the put back");
    sessions.browsers_put_back(&left);
    let listed = pool.old_runner_listed();
    sessions.follow_the_ends_of(&left);
    sessions.let_go_has_run();
    let linked = link_ids(&window, "builds", &root);
    assert_eq!(linked.len(), 1, "one link to the pool's runner");
    // The follower's first look at the host's list is answered by the host before it starts
    // again, which lists the browser running: only the look as the link comes back can end it.
    until("the follower asks the host before it starts again", || {
        pool.old_runner_listed() > listed
    });
    sessions.let_go_has_run();
    assert!(sessions.a_browser_goes_over("builds"), "it runs on");

    pool.old_runner_starts_again();

    until("the routing hears the browser end", || {
        sessions.let_go_has_run();
        !sessions.a_browser_goes_over("builds")
    });
    assert_eq!(
        link_ids(&window, "builds", &root),
        linked,
        "the relay kept the window's link up"
    );
}

/// [`moved_off_routing`], but workspace `w` runs on pool `builds` until `moved` is set: then no
/// workspace does.
fn routed_until_moved_off(
    pool: &Pool,
    window: &Arc<Connection>,
    root: &Path,
    moved: Arc<AtomicBool>,
) -> crate::routedsessions::RoutedSessions {
    moved_off_routing_on(
        pool,
        window,
        root,
        Arc::new(|_, _| Ok(None)),
        Arc::new(move || {
            if moved.load(Ordering::SeqCst) {
                BTreeMap::new()
            } else {
                BTreeMap::from([("builds".to_owned(), vec!["w".to_owned()])])
            }
        }),
    )
}

/// **A driverless browser's end, followed while no link of its pool is open, is followed over the
/// link made next** (#8805): the link was between its drop and its remaking as the put back
/// asked. Once the browser ends over the new link, the routing holds that link no longer for it,
/// and a host a fetch makes over it once the workspace moves off is let go of.
#[test]
fn a_driverless_browsers_end_followed_while_its_link_is_down_is_heard_over_the_link_made_next() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let moved = Arc::new(AtomicBool::new(false));
    let sessions = routed_until_moved_off(&pool, &window, &root, Arc::clone(&moved));
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    assert_eq!(left.len(), 1, "the browser reaches the put back");
    sessions.browsers_put_back(&left);
    sessions.let_go_has_run();
    // The link drops before the put back follows the browser's end.
    window.links_to_pool_end("builds");
    assert_eq!(link_ids(&window, "builds", &root), [] as [u64; 0]);

    sessions.follow_the_ends_of(&left);
    // The link is made again, as a fetch holds the project.
    let _ = sessions.fetches_back_from("builds", "w");
    assert_eq!(
        link_ids(&window, "builds", &root).len(),
        1,
        "the link is made again"
    );
    pool.old_browsers.started()[0].ends(Exit::Code(0));

    until(
        "the routing holds no link for the browser that ended",
        || {
            sessions.let_go_has_run();
            !sessions.a_browser_goes_over("builds")
        },
    );
}

/// **A driverless browser's end, followed before any link of its pool was open, is told as the
/// runner the put back listed it on goes** (#8875): no link reaches that runner again, so the
/// routing holds no link for the browser after it.
#[test]
fn a_driverless_browsers_end_followed_with_no_link_ever_open_is_told_as_its_runner_goes() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = routed_until_moved_off(&pool, &window, &root, Arc::default());
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    sessions.browsers_put_back(&left);
    sessions.let_go_has_run();
    window.links_to_pool_end("builds");
    sessions.follow_the_ends_of(&left);
    assert!(
        window.to_a_pool("builds").waits_for_a_link(&root),
        "its end waits for the next link, having followed over none"
    );
    pool.follows();

    the_runner_leaves_the_list(&pool, OLD);
    window.links_to_gone_runners_end(pool.config.path());

    until(
        "the routing holds no link for the browser whose runner went",
        || {
            sessions.let_go_has_run();
            !sessions.a_browser_goes_over("builds")
        },
    );
    assert!(!window.to_a_pool("builds").waits_for_a_link(&root));
}

/// **A driverless browser's end, followed with no link open after the runner it was listed on
/// already went, is told at once** (#8906's review): no sweep of the runners gone comes again for
/// that runner, so the follower is not left waiting for one.
#[test]
fn a_driverless_browsers_end_followed_after_its_runner_went_is_told_at_once() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = routed_until_moved_off(&pool, &window, &root, Arc::default());
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    sessions.browsers_put_back(&left);
    sessions.let_go_has_run();
    window.links_to_pool_end("builds");
    pool.follows();
    the_runner_leaves_the_list(&pool, OLD);

    sessions.follow_the_ends_of(&left);

    until(
        "the routing holds no link for the browser whose runner went",
        || {
            sessions.let_go_has_run();
            !sessions.a_browser_goes_over("builds")
        },
    );
    assert!(!window.to_a_pool("builds").waits_for_a_link(&root));
}

/// **A host a fetch made after the put back, over a link a browser was taken back over, is let go
/// of as that browser ends** (#8630 a): the fetch's end keeps it for the browser, and the routing
/// does not hold it on once the browser has ended.
#[test]
fn a_fetchs_host_over_a_link_a_browser_was_taken_back_over_goes_as_that_browser_ends() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root);
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    sessions.browsers_put_back(&left);
    sessions.let_go_has_run();
    let held_before = sessions.hosts_of("builds");
    let _ = sessions.fetches_back_from("builds", "w");
    sessions.a_fetch_ends("builds", &held_before);
    let before = link_ids(&window, "builds", &root);
    assert_eq!(before.len(), 1, "kept while the browser runs over it");

    sessions.a_browser_ended(&program);
    sessions.let_go_has_run();

    // The link goes without the fix too, since the put back's own host shares it and is let go
    // of; only the routing still holding the fetch's host tells the fix from no fix.
    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link is kept once the browser ended"
    );
    assert!(
        !sessions.hosts_of("builds").has_its_own(),
        "the routing no longer holds the host the fetch made"
    );
}

/// **A browser taken back that ends before the put back says what it took back holds no link**
/// (#8630 a): its end is heard while the put back is under way, and the link is let go of with
/// the rest the put back made.
#[test]
fn a_browser_that_ends_before_the_put_back_is_over_holds_no_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = moved_off(&pool, &window, &root);
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();

    sessions.a_browser_ended(&program);
    sessions.browsers_put_back(&left);
    sessions.let_go_has_run();

    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link is kept for a browser that has ended"
    );
}

/// **The put back is handed each browser of a pool no workspace runs on any more once, though a
/// fetch reached that runner again after the restart read it** (#8630 b): the restart's host and
/// the fetch's reach one runner, and the browser would be taken back or ended twice. Its runner
/// draining or not.
#[test]
fn a_moved_off_pools_browser_is_handed_to_the_put_back_once_beside_a_fetchs_host() {
    let runtime = a_runtime();
    for drains in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let program = a_runner_browser(&pool.connection, &root);
        if drains {
            pool.follows();
        }
        let window = pool.window_restarts(&runtime);
        let sessions = moved_off(&pool, &window, &root);
        sessions.close_what_was_not_reattached();

        let _ = sessions.fetches_back_from("builds", "w");

        let runner = drains.then_some("builds/builds");
        // The check that fails without the fix: the browser is listed twice, once through each
        // host.
        assert_eq!(
            placed(&sessions.browsers_left()),
            [(Some("builds"), runner, program.as_str())],
            "listed once, draining {drains}"
        );
    }
}

/// **A host a fetch asked of a moved-off pool's draining runner during the put back is let go of
/// once the put back is over** (#8630 c), whether the fetch ends before the put back reads what was
/// left or after: it is handed to the put back, as the pool's own host is.
#[test]
fn a_fetch_that_asks_a_draining_runner_during_the_put_back_lets_go_of_it_once_that_is_over() {
    let runtime = a_runtime();
    for ends_before_the_read in [true, false] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        pool.follows();
        let window = pool.window_restarts(&runtime);
        let sessions = moved_off(&pool, &window, &root);
        sessions.close_what_was_not_reattached();
        let held_before = sessions.hosts_of("builds");
        let _ = sessions.fetches_back_from("builds", "w");
        let made = link_ids(&window, "builds/builds", &root);
        assert_eq!(made.len(), 1, "the fetch asked the draining runner");

        if ends_before_the_read {
            sessions.a_fetch_ends("builds", &held_before);
        }
        let left = sessions.browsers_left();
        if !ends_before_the_read {
            sessions.a_fetch_ends("builds", &held_before);
        }
        assert_eq!(
            link_ids(&window, "builds/builds", &root),
            made,
            "kept while the put back is under way, ending before the read {ends_before_the_read}"
        );
        assert_eq!(placed(&left), [], "nothing was left there");
        sessions.browsers_put_back(&left);
        sessions.let_go_has_run();

        // The check that fails without the fix: the link to builds/builds is kept.
        for named in ["builds", "builds/builds"] {
            assert_eq!(
                link_ids(&window, named, &root),
                [] as [u64; 0],
                "no link to {named} is kept once the put back is over, ending before the read \
                 {ends_before_the_read}"
            );
        }
    }
}

/// **A restart never wakes a pool's runner that does not run now** (#8485, #2051): one no chat came
/// back on is not asked what it left, so no link to it is made, which would start a suspended
/// runner and keep it from suspending again. What it runs stays for a window that finds it running.
#[test]
fn a_restart_makes_no_link_to_a_pools_runner_that_does_not_run_now() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let linked_before = pool.relays.lock().unwrap().len();
    let sessions = routed_as_the_app(&window, &root)
        .asking_only_where_it_runs(Arc::new(|pool| pool != "builds"));

    sessions.close_what_was_not_reattached();

    assert_eq!(placed(&sessions.browsers_left()), []);
    assert_eq!(
        pool.relays.lock().unwrap()[linked_before..],
        [] as [String; 0],
        "no link was made to the runner that does not run"
    );
}

/// **A restart does not wait on a pool's runner that does not run now** (#8485): an idle runner,
/// whose link would wait for it, is not asked, so the put back's end is not held up by it.
#[test]
fn a_restart_does_not_wait_on_a_pools_runner_that_does_not_run_now() {
    let (_dir, root) = a_project();
    let sessions = crate::routedsessions::RoutedSessions::new(
        &root,
        Box::new(crate::host::NoHost::default()),
        Arc::new(|_, _| Ok(Some("builds".to_owned()))),
        Arc::new(Default::default),
        // A link to it waits as one to an idle runner does.
        Arc::new(|_| {
            std::thread::sleep(Duration::from_secs(3));
            Err("the runner is idle".to_owned())
        }),
    )
    .every_start_on("builds")
    .asking_only_where_it_runs(Arc::new(|_| false));
    let began = Instant::now();

    sessions.close_what_was_not_reattached();

    assert!(
        began.elapsed() < Duration::from_secs(1),
        "the put back waited {:?} on a runner that does not run",
        began.elapsed()
    );
}

/// **A restart's check of whether a cluster runner runs is held to its time** (#8508): a cluster
/// whose API never answers counts as a runner that does not run, so it is not asked, and the put
/// back ends once the check's time is up, not when kubectl gives up.
#[test]
fn a_restart_does_not_wait_past_its_time_on_a_cluster_that_never_answers() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (_dir, root) = a_project();
    let bin = tempfile::tempdir().unwrap();
    // A cluster API that never answers: kubectl waits far past the check's time.
    let program = stand_in::program(bin.path(), "kubectl", "#!/bin/sh\nexec sleep 120\n");
    let kubectl = purlis_core::clusterpool::Kubectl::at(&program);
    let answered = Arc::new(Mutex::new(Vec::new()));
    let linked = Arc::new(AtomicBool::new(false));
    let sessions = crate::routedsessions::RoutedSessions::new(
        &root,
        Box::new(crate::host::NoHost::default()),
        Arc::new(|_, _| Ok(Some("builds".to_owned()))),
        Arc::new(Default::default),
        Arc::new({
            let linked = Arc::clone(&linked);
            move |_| {
                linked.store(true, Ordering::SeqCst);
                Err("not linked".to_owned())
            }
        }),
    )
    .every_start_on("builds")
    .asking_only_where_it_runs(Arc::new({
        let answered = Arc::clone(&answered);
        move |_| {
            let runs =
                crate::runnerlinks::a_cluster_runner_runs(&kubectl, "purlis-runners", "builds");
            answered.lock().unwrap().push(runs);
            runs
        }
    }));
    let began = Instant::now();

    sessions.close_what_was_not_reattached();

    let waited = began.elapsed();
    assert!(
        waited < purlis_core::pools::VOUCHED_NOW_WITHIN + Duration::from_secs(5),
        "the put back waited {waited:?} on a cluster that never answers"
    );
    assert_eq!(
        *answered.lock().unwrap(),
        [false],
        "it counts as not running"
    );
    assert!(
        !linked.load(Ordering::SeqCst),
        "a runner that does not run is not asked"
    );
}

/// **A restart's check of whether a remote Docker runner runs is held to its time** (#8519): a
/// pool whose machine never answers through its forward counts as a runner that does not run, so
/// it is not asked, and the put back ends once the check's time is up, not when the forward does.
#[test]
fn a_restart_does_not_wait_past_its_time_on_a_remote_docker_engine_that_never_answers() {
    use std::sync::atomic::{AtomicBool, Ordering};

    let (_dir, root) = a_project();
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path(), false);
    let made = purlis_core::runners::runner_for(config.path(), OLD)
        .unwrap()
        .made;
    let (_kept_open, never) = std::sync::mpsc::channel::<()>();
    let never = Arc::new(Mutex::new(never));
    let answered = Arc::new(Mutex::new(Vec::new()));
    let linked = Arc::new(AtomicBool::new(false));
    let sessions = crate::routedsessions::RoutedSessions::new(
        &root,
        Box::new(crate::host::NoHost::default()),
        Arc::new(|_, _| Ok(Some("builds".to_owned()))),
        Arc::new(Default::default),
        Arc::new({
            let linked = Arc::clone(&linked);
            move |_| {
                linked.store(true, Ordering::SeqCst);
                Err("not linked".to_owned())
            }
        }),
    )
    .every_start_on("builds")
    .asking_only_where_it_runs(Arc::new({
        let answered = Arc::clone(&answered);
        move |_| {
            // A forward to a machine that never answers: the reach waits far past the check's
            // time, or until the test has ended.
            let never = Arc::clone(&never);
            let runs = crate::runnerlinks::a_remote_docker_runner_runs(
                move || {
                    let _ = never.lock().unwrap().recv_timeout(Duration::from_secs(60));
                    Err("the forward ended".to_owned())
                },
                made.clone(),
            );
            answered.lock().unwrap().push(runs);
            runs
        }
    }));
    let began = Instant::now();

    sessions.close_what_was_not_reattached();

    let waited = began.elapsed();
    assert!(
        waited < purlis_core::pools::VOUCHED_NOW_WITHIN + Duration::from_secs(5),
        "the put back waited {waited:?} on an engine that never answers"
    );
    assert_eq!(
        *answered.lock().unwrap(),
        [false],
        "it counts as not running"
    );
    assert!(
        !linked.load(Ordering::SeqCst),
        "a runner that does not run is not asked"
    );
}

/// **A draining runner's log is read beside the pool's runner's** (#4271), said once for the pool.
#[test]
fn a_pools_log_is_read_from_each_link_still_open() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = routed(&pool, &root);
    started(&sessions).expect("it starts");
    pool.follows();
    started(&sessions).expect("it starts");

    let logs = sessions.runner_logs();

    assert_eq!(logs.len(), 1, "one line for the pool: {logs:?}");
    assert_eq!(logs[0].0, OLD);
    assert!(!logs[0].1.down, "{logs:?}");

    // Only the draining runner's link is said to be down, so only reading it says so.
    let links = pool.connection.to_a_pool("builds").links_of(&root);
    let draining = links
        .iter()
        .find(|link| link.reached_runner() == Some(OLD))
        .expect("its link is kept");
    lock(&draining.shared.runner_log).link(true);
    assert!(sessions.runner_logs()[0].1.down);
}

/// **The window keeps one name for a pool** (#4271): a link to a draining runner takes back only
/// what it started under the pool's name, and a name of its own would take back nothing.
#[test]
fn a_draining_runner_is_linked_to_under_its_pools_name() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let names = |of: &str| {
        purlis_core::windownames::name_for(
            pool.config.path(),
            &root.join(RELAYED_NAMES).join(of),
            &[],
        )
        .unwrap()
        .expose()
        .to_owned()
    };
    let named = pool
        .connection
        .to_a_pool("builds/builds")
        .name_for(&root)
        .expect("it names its links");
    assert_eq!(named.expose(), names("builds"));
}

/// **A chat on a draining runner taken back counts against its pool** (#4271): the window's mark
/// that a chat ran without the sandbox is the pool's, never a name of `<pool>/<runner>`.
#[test]
fn a_draining_runners_link_marks_its_pool_untrusted() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    keep_runners(pool.config.path(), true);
    let to_it = pool.connection.to_a_pool("builds/builds");

    to_it.ran_unsandboxed().unwrap();

    assert!(pool.connection.untrusts("builds"));
    assert!(purlis_core::runnertaint::pool_ran_unsandboxed(
        pool.config.path(),
        "builds"
    ));
}

/// **A runner of this protocol that does not say its programs marks its pool** (#4271): a refusal
/// says nothing of what runs there. An older runner is not asked (the relay's own test).
#[test]
fn a_runner_that_does_not_say_its_programs_marks_its_pool() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let window = a_window_told(
        &pool.desktop_host,
        &pool.handle,
        pool.config.path(),
        &runtime,
        Some(session::NOT_ALLOWED),
    );
    let (_project, root) = a_project();

    let _ = started(&routed_on(&window, &root));

    assert!(purlis_core::runnertaint::pool_ran_unsandboxed(
        pool.config.path(),
        "builds"
    ));
}

/// **A runner too old to be asked its programs leaves them unknown** (#4684): its relay says it
/// was not asked, so no chat a window kept there is settled as gone, and its pool is marked no
/// more than it was when such a runner was answered for with none.
#[test]
fn a_runner_its_relay_did_not_ask_leaves_its_programs_unknown_and_its_pool_unmarked() {
    let runtime = a_runtime();
    for (refused, known) in [
        (None, Some(false)),
        (Some(session::PROGRAMS_NOT_KNOWN), None),
    ] {
        let pool = Pool::on(&runtime);
        let (_project, root) = a_project();
        let window = a_window_told(
            &pool.desktop_host,
            &pool.handle,
            pool.config.path(),
            &runtime,
            refused,
        );
        let sessions = HostedSessions::on_a_runner(window.to_a_pool("builds"), &root);
        sessions.hold().expect("held on the runner");
        assert_eq!(sessions.left_known(7), known, "refused {refused:?}");
        assert!(
            !purlis_core::runnertaint::pool_ran_unsandboxed(pool.config.path(), "builds"),
            "refused {refused:?}"
        );
    }
}

/// **A pool's removal ends a draining runner's links too** (#4271), and a link to a runner kept no
/// more ends as it goes.
#[test]
fn a_link_taken_back_ends_with_its_runner_and_with_its_pool() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let before = routed(&pool, &root);
    started(&before).expect("it starts");
    pool.follows();
    let window = pool.window_restarts(&runtime);
    let to_it = window.to_a_pool("builds/builds");
    let held = until_held(&to_it, &root);
    assert_eq!(held.reached_runner(), Some(OLD));

    window.links_to_gone_runners_end(pool.config.path());
    assert_eq!(to_it.links_of(&root).len(), 1, "it is still kept");

    let path =
        purlis_core::machine::dir(pool.config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"].as_array_mut().unwrap().remove(0);
    write_private(&path, &kept.to_string());
    window.links_to_gone_runners_end(pool.config.path());
    assert_eq!(to_it.links_of(&root).len(), 0, "it went with its runner");

    keep_runners(pool.config.path(), true);
    until_held(&to_it, &root);
    window.links_to_pool_end("builds");
    assert_eq!(to_it.links_of(&root).len(), 0, "it went with its pool");
}

/// The link `to_it` holds `root` on, once a window's old one has let go of its name.
fn until_held(to_it: &Arc<Connection>, root: &Path) -> Arc<HostLink> {
    let held = Mutex::new(None);
    until("the runner is linked to", || {
        *held.lock().unwrap() = to_it.of_project(root, Duration::from_secs(5)).ok();
        held.lock().unwrap().is_some()
    });
    held.into_inner().unwrap().expect("it is held")
}

/// **While a runner of the pool drains no fetch removes what only the other has** (#4271): after a
/// restart the pool's runner has a link of its own and nothing else to say so.
#[test]
fn a_pool_drains_as_its_runners_are_kept() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let to_it = pool.connection.to_a_pool("builds");
    assert!(!to_it.pool_drains());
    keep_runners(pool.config.path(), true);
    assert!(to_it.pool_drains());
    assert!(pool.connection.to_a_pool("builds/builds").pool_drains());
    assert!(!pool.connection.pool_drains(), "this machine's host's");
}

/// **A runner made again in its place leaves the link naming one kept no more** (#4149, #4248): the
/// desktop's host refuses a start on such a link, so the next start goes to the pool's runner.
#[test]
fn a_start_after_a_runner_was_made_again_runs_on_the_new_one() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = routed(&pool, &root);
    started(&sessions).expect("it starts");
    pool.follows();
    let path =
        purlis_core::machine::dir(pool.config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"].as_array_mut().unwrap().remove(0);
    write_private(&path, &kept.to_string());

    started(&sessions).unwrap_or_else(|why| panic!("it starts on the new runner: {why}"));
    until("the new runner runs it", || pool.new.ran().len() == 1);
}

/// **Only a start moves on** (#4248): a look at the project's link leaves it where it is, so a
/// fetch while the runner drains still reaches the chats' work.
#[test]
fn nothing_but_a_start_moves_the_project_off_a_draining_runner() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let to_it = pool.connection.to_a_pool("builds");
    let sessions = routed(&pool, &root);
    started(&sessions).expect("it starts");
    pool.follows();
    let link = to_it.of_project(&root, Duration::from_secs(5)).unwrap();
    assert_eq!(link.reached_runner(), Some(OLD));
    assert_eq!(pool.relays.lock().unwrap().len(), 1);
}

/// **Once the draining runner is kept no more its link goes**, and nothing else does (#4248).
#[test]
fn a_link_left_on_a_draining_runner_ends_once_the_runner_is_kept_no_more() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let to_it = pool.connection.to_a_pool("builds");
    let sessions = routed(&pool, &root);
    let stayed = started(&sessions).expect("it starts");
    pool.follows();
    started(&sessions).expect("it starts");
    assert_eq!(to_it.links_of(&root).len(), 2);
    sessions.close(stayed).expect("it closes");

    let path =
        purlis_core::machine::dir(pool.config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"].as_array_mut().unwrap().remove(0);
    write_private(&path, &kept.to_string());

    started(&sessions).expect("it starts");
    assert_eq!(to_it.links_of(&root).len(), 1, "only the pool's runner's");
}

/// **A runner kept no more leaves no link behind, without a start to notice** (#4168): the chats
/// on it are told they ended, rather than staying dimmed.
#[test]
fn links_to_a_runner_kept_no_more_end_as_it_goes() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let to_it = pool.connection.to_a_pool("builds");
    let sessions = routed(&pool, &root);
    let on_the_old = started(&sessions).expect("it starts");
    pool.follows();
    started(&sessions).expect("it starts");
    assert_eq!(to_it.links_of(&root).len(), 2);

    pool.connection
        .links_to_gone_runners_end(pool.config.path());
    assert_eq!(to_it.links_of(&root).len(), 2, "both are still kept");
    assert!(!sessions.lost_with_its_runner(on_the_old));

    let path =
        purlis_core::machine::dir(pool.config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"].as_array_mut().unwrap().remove(0);
    write_private(&path, &kept.to_string());

    pool.connection
        .links_to_gone_runners_end(pool.config.path());

    assert_eq!(to_it.links_of(&root).len(), 1, "only the pool's runner's");
    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !sessions.lost_with_its_runner(on_the_old) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(sessions.lost_with_its_runner(on_the_old), "#4350");
}

/// **A chat on a removed pool's runner ended with that runner** (#4350), and not merely with its
/// host: its conversation went with the runner's home.
#[test]
fn a_chat_of_a_removed_pool_ended_with_its_runner() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = routed(&pool, &root);
    let chat = started(&sessions).expect("it starts");

    assert!(!sessions.lost_with_its_runner(chat));
    pool.connection.pool_removed("builds", false);

    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !sessions.lost_with_its_host(chat) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(sessions.lost_with_its_host(chat), "its link ended");
    assert!(sessions.lost_with_its_runner(chat));
}

/// **A chat on a forgotten pool ends as Pool forgotten** (#7187): its runner and home may be
/// there still, so it did not end with its runner (#4350), and nothing is left to resume from
/// here.
#[test]
fn a_chat_of_a_forgotten_pool_ends_as_pool_forgotten_and_not_with_its_runner() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = routed(&pool, &root);
    let chat = started(&sessions).expect("it starts");

    assert!(!sessions.lost_with_its_pool_forgotten(chat));
    pool.connection.pool_removed("builds", true);

    let until = std::time::Instant::now() + Duration::from_secs(10);
    while !sessions.lost_with_its_host(chat) && std::time::Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(sessions.lost_with_its_host(chat), "its link ended");
    assert!(sessions.lost_with_its_pool_forgotten(chat));
    assert!(
        !sessions.lost_with_its_runner(chat),
        "its runner is not lost"
    );
}

/// **Forgetting a pool is not its runner going** (#7187): a chat lost on it, whether its link's end
/// was recorded before the forget's look at gone runners or ended earlier with its host, is not
/// said to have ended with its runner, and is told nothing more. Which comes first was a race
/// (#8488's merge group): the link's end is heard on another thread.
#[test]
fn a_chat_lost_on_a_forgotten_pool_is_never_said_lost_with_its_runner() {
    let root = tempfile::tempdir().unwrap();
    let window = Arc::new(Connection::default());
    let chats = HostedSessions::on_a_runner(window.to_a_pool(OLD), root.path());
    let told: Arc<Mutex<Vec<u32>>> = Arc::default();
    {
        let told = Arc::clone(&told);
        chats.when_one_ends(Arc::new(move |id, _| lock(&told).push(id)));
    }
    for (id, pool_forgotten) in [(1, true), (2, false)] {
        lock(&chats.lost).insert(
            id,
            LostChat {
                with_the_runner: false,
                pool_forgotten,
                left_behind: None,
                on: Some(RunnerName::named(OLD)),
            },
        );
    }

    window.pool_removed(OLD, true);

    std::thread::sleep(Duration::from_millis(200));
    assert!(
        !chats.lost_with_its_runner(1),
        "its end said Pool forgotten"
    );
    assert!(
        !chats.lost_with_its_runner(2),
        "it ended earlier, with its host"
    );
    assert!(lock(&told).is_empty(), "nothing more is told");
}

/// A host that answers a program's start only after `after`, and counts what it closes.
#[derive(Clone)]
struct SlowToStart<H> {
    inner: H,
    after: Duration,
    closed: Arc<Mutex<Vec<String>>>,
    /// How long each Close takes to be answered, where it is slow: a host that does not answer
    /// a close in time (#6227).
    close_takes: Arc<Mutex<Option<Duration>>>,
    /// How long the next hold takes, which it says once: a runner coming back (#4415).
    next_hold_takes: Arc<Mutex<Option<Duration>>>,
    holds: Arc<AtomicU32>,
    code_taken: Arc<AtomicU32>,
    /// How many times a project's programs were asked for (#8851).
    listed: Arc<AtomicU32>,
}

impl<H: session::Host + Clone + Send + Sync + 'static> session::Host for SlowToStart<H> {
    async fn call(
        &self,
        command: session::Command,
        peer: &session::Peer,
    ) -> Result<Answer, session::Refusal> {
        match &command {
            session::Command::StartProgram(_) => tokio::time::sleep(self.after).await,
            session::Command::HoldProject { .. } => {
                self.holds.fetch_add(1, Ordering::SeqCst);
                let takes = self.next_hold_takes.lock().unwrap().take();
                if let Some(takes) = takes {
                    tokio::time::sleep(takes).await;
                }
            }
            session::Command::TakeCode { .. } => {
                self.code_taken.fetch_add(1, Ordering::SeqCst);
            }
            session::Command::ProgramsOf { .. } => {
                self.listed.fetch_add(1, Ordering::SeqCst);
            }
            session::Command::Close { program } => {
                let takes = *self.close_takes.lock().unwrap();
                if let Some(takes) = takes {
                    tokio::time::sleep(takes).await;
                }
                self.closed.lock().unwrap().push(program.clone());
            }
            _ => {}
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

/// A window whose project links reach `host`.
fn a_window_on(host: SlowToStart<Hosting>, runtime: &tokio::runtime::Runtime) -> Arc<Connection> {
    let window = Arc::new(
        runtime
            .block_on(a_link_to(host.clone(), || {}))
            .expect("the window speaks to the host"),
    );
    let handle = runtime.handle().clone();
    let dial: Dial = Arc::new(move |within, naming| {
        open_within(&handle, within, a_named_link_to(host.clone(), naming))
    });
    let connection = Arc::new(Connection::default());
    connection.ready(window, dial);
    connection
}

fn a_host_slow_by(after: Duration, runtime: &tokio::runtime::Runtime) -> SlowToStart<Hosting> {
    SlowToStart {
        inner: runtime.block_on(async {
            Hosting::confining(
                ComposesConfined,
                StandInConfines::default(),
                StandIns::default(),
            )
        }),
        after,
        closed: Arc::default(),
        close_takes: Arc::default(),
        next_hold_takes: Arc::default(),
        holds: Arc::default(),
        code_taken: Arc::default(),
        listed: Arc::default(),
    }
}

/// A window's chats on a pool's runner, which keeps the project in its own place and is sent its
/// code, and the host behind them, whose next hold takes `takes` (#4415).
struct OnAnIdleRunner {
    _dir: tempfile::TempDir,
    _runtime: tokio::runtime::Runtime,
    holds: Arc<AtomicU32>,
    code_taken: Arc<AtomicU32>,
    next_hold_takes: Arc<Mutex<Option<Duration>>>,
    sessions: Arc<HostedSessions>,
}

fn on_an_idle_runner(takes: Duration) -> OnAnIdleRunner {
    let runtime = a_runtime();
    let dir = tempfile::tempdir().unwrap();
    let top = std::fs::canonicalize(dir.path()).unwrap();
    let root = top.join("project");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join(purlis_core::plane::MANIFEST), "").unwrap();
    for args in [
        &["init", "-q", "-b", "main"][..],
        &["add", "-A"][..],
        &[
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@t",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            "first",
        ][..],
    ] {
        let mut command = std::process::Command::new("git");
        command.args(args).current_dir(&root);
        let git = purlis_core::forklock::status(&mut command).unwrap();
        assert!(git.success(), "git {args:?}");
    }
    let projects = top.join("runner");
    std::fs::create_dir_all(&projects).unwrap();
    let mut host = a_host_slow_by(Duration::ZERO, &runtime);
    host.inner = host.inner.keeping_projects_in(projects).moving_code_with(
        purlis_core::codelink::Moves::in_home(top.join("runner-home")),
    );
    *host.next_hold_takes.lock().unwrap() = Some(takes);
    let holds = Arc::clone(&host.holds);
    let code_taken = Arc::clone(&host.code_taken);
    let next_hold_takes = Arc::clone(&host.next_hold_takes);
    let connection = a_window_on(host, &runtime);
    let sessions = Arc::new(HostedSessions::on_a_pools_runner(connection, &root));
    OnAnIdleRunner {
        _dir: dir,
        _runtime: runtime,
        holds,
        code_taken,
        next_hold_takes,
        sessions,
    }
}

/// **A dispatch's wait has a limit** (#4415): it has no Cancel, so a runner that keeps its link and
/// never answers must not hold it for ever. No pool here, so the limit is a quick command's. Waits
/// that long, for real.
#[test]
fn a_dispatchs_wait_for_a_runner_that_never_answers_ends() {
    let idle = on_an_idle_runner(ANSWER_WITHIN + Duration::from_secs(5));

    let said = a_dispatchs_start(|| started(idle.sessions.as_ref()))
        .expect_err("a hold not answered in time starts nothing");
    assert!(said.starts_with(NOT_HELD), "{said}");
}

/// **The window's commands do not wait on a dispatch's runner** (#4415).
#[test]
fn a_window_command_is_answered_while_a_dispatch_waits_for_its_runner() {
    let takes = Duration::from_secs(4);
    let idle = on_an_idle_runner(takes);
    let dispatch = {
        let sessions = Arc::clone(&idle.sessions);
        std::thread::spawn(move || a_dispatchs_start(|| started(sessions.as_ref())))
    };
    until("the dispatch's hold reached the host", || {
        idle.holds.load(Ordering::SeqCst) > 0
    });

    let asked = Instant::now();
    assert!(!idle.sessions.left_running(1));
    assert!(
        asked.elapsed() < takes / 2,
        "a window command waited {:?} on a runner coming back",
        asked.elapsed()
    );

    dispatch
        .join()
        .unwrap()
        .unwrap_or_else(|why| panic!("the dispatch still runs: {why}"));
}

/// **Only a start holds a project again on a link that is down** (#4403, #4415): a look at it
/// neither waits nor wakes an idle runner.
#[test]
fn a_project_on_a_link_that_is_down_is_held_again_by_a_start_alone() {
    let idle = on_an_idle_runner(Duration::ZERO);
    started(idle.sessions.as_ref()).unwrap();
    let (link, _) = idle.sessions.link().unwrap();
    lock(&link.shared.runner_log).link(true);
    let held = idle.holds.load(Ordering::SeqCst);

    assert!(!idle.sessions.left_running(1));
    assert_eq!(
        idle.holds.load(Ordering::SeqCst),
        held,
        "a look holds nothing"
    );

    a_dispatchs_start(|| started(idle.sessions.as_ref())).unwrap();
    assert!(
        idle.holds.load(Ordering::SeqCst) > held,
        "a start holds it again"
    );
}

/// **A start the host answers after a quick command's limit runs** (#4264): the person's Start was
/// failed at [`ANSWER_WITHIN`] though the host was only slow. A start has no limit of its own.
/// Waits that long, for real.
#[test]
fn a_start_slower_than_a_quick_commands_limit_still_runs() {
    let runtime = a_runtime();
    let host = a_host_slow_by(ANSWER_WITHIN + Duration::from_secs(1), &runtime);
    let connection = a_window_on(host, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);

    started(&sessions).unwrap_or_else(|why| panic!("a slow host is waited for: {why}"));
}

/// **The person's Cancel ends the wait, and the chat that comes up after is closed** (#4264).
#[test]
fn a_cancelled_start_stops_waiting_and_a_late_chat_is_closed() {
    let runtime = a_runtime();
    let host = a_host_slow_by(Duration::from_millis(800), &runtime);
    let closed = Arc::clone(&host.closed);
    let connection = a_window_on(host, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);

    let cancel = a_cancellable_start(&root);
    let cancelling = {
        let root = root.clone();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            cancel_starts(&root);
        })
    };
    let said = cancelled_by(cancel, || started(&sessions)).expect_err("it stopped waiting");
    cancelling.join().unwrap();
    assert_eq!(said, START_CANCELLED);
    until("the chat that came up late is closed", || {
        closed.lock().unwrap().len() == 1
    });
}

/// **A close never waits long on a host that does not answer it** (#6227). The window asks it
/// on its own thread, in order with what was typed to the chat, and the host's answer only says
/// whether the host let go: the chat is already gone from here. On a slow macOS runner the host
/// took the whole quick command's limit to answer, and the window and its WebDriver froze for
/// those 30 s. The close is still sent, and lands.
#[test]
fn a_close_the_host_is_slow_to_answer_does_not_hold_the_window() {
    let runtime = a_runtime();
    let host = a_host_slow_by(Duration::ZERO, &runtime);
    let closed = Arc::clone(&host.closed);
    let close_takes = Arc::clone(&host.close_takes);
    let connection = a_window_on(host, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    let chat = started(&sessions).expect("it starts");
    *close_takes.lock().unwrap() = Some(A_CLOSE_WAITS_AT_MOST * 5);

    let asked = Instant::now();
    sessions.close(chat).expect("a close is answered");

    assert!(
        asked.elapsed() < A_CLOSE_WAITS_AT_MOST * 3,
        "a close waited {:?} on a host that does not answer it",
        asked.elapsed()
    );
    assert!(
        sessions.running().is_empty(),
        "the chat is gone here at once"
    );
    until("the host is still told to close it", || {
        closed.lock().unwrap().len() == 1
    });
}

/// **What a close that waited only its second gives up** (#6227, ADR 0108 as amended
/// 2026-11-12): a chat put back under the closed one's number while the host still holds the
/// old program is numbered otherwise by the host, so its start is refused and closed, never run
/// as a second chat under another number.
#[test]
fn a_chat_put_back_under_a_number_the_host_has_not_let_go_of_is_refused() {
    let runtime = a_runtime();
    let host = a_host_slow_by(Duration::ZERO, &runtime);
    let close_takes = Arc::clone(&host.close_takes);
    let connection = a_window_on(host, &runtime);
    let (_dir, root) = a_project();
    let sessions = HostedSessions::new(connection, &root);
    let chat = started(&sessions).expect("it starts");
    *close_takes.lock().unwrap() = Some(A_CLOSE_WAITS_AT_MOST * 5);
    sessions.close(chat).expect("a close is answered");

    let refused = sessions
        .open_named(Some(chat), &by_its_names(), Default::default(), &|_| {})
        .map(|composed| composed.number)
        .expect_err("a number the host still holds is not taken");

    assert!(refused.contains(&format!("not {chat}")), "{refused}");
    assert!(
        sessions.running().is_empty(),
        "nothing runs under another number"
    );
}

/// **A link that comes back during the wait still gets what a hold does after it** (#4403,
/// #4415): the project's code as it is now, or the chat runs on what the runner held before.
#[test]
fn a_start_sends_the_code_though_its_link_came_back_during_the_wait() {
    let idle = on_an_idle_runner(Duration::ZERO);
    started(idle.sessions.as_ref()).unwrap();
    let (link, _) = idle.sessions.link().unwrap();
    lock(&link.shared.runner_log).link(true);
    let sent = idle.code_taken.load(Ordering::SeqCst);
    let held = idle.holds.load(Ordering::SeqCst);
    *idle.next_hold_takes.lock().unwrap() = Some(Duration::from_secs(1));

    let dispatch = {
        let sessions = Arc::clone(&idle.sessions);
        std::thread::spawn(move || a_dispatchs_start(|| started(sessions.as_ref())))
    };
    until("the dispatch's hold reached the host", || {
        idle.holds.load(Ordering::SeqCst) > held
    });
    lock(&link.shared.runner_log).link(false);
    dispatch.join().unwrap().unwrap();

    assert!(
        idle.code_taken.load(Ordering::SeqCst) > sent,
        "the code is sent again"
    );
}

/// **A chat that ended with its host earlier is told once its runner then goes, once** (#4421),
/// and a chat on another of the pool's runners is not.
#[test]
fn a_gone_runner_tells_only_the_chats_lost_on_it_and_only_once() {
    let root = tempfile::tempdir().unwrap();
    let window = Arc::new(Connection::default());
    let pool = window.to_a_pool("builds");
    let chats = HostedSessions::on_a_runner(Arc::clone(&pool), root.path());
    let told: Arc<Mutex<Vec<u32>>> = Arc::default();
    {
        let told = Arc::clone(&told);
        chats.when_one_ends(Arc::new(move |id, exit| {
            assert_eq!(
                exit,
                purlis_core::session::Exit::Signal(ITS_RUNNER_WENT.to_owned())
            );
            lock(&told).push(id);
        }));
    }
    for (id, on) in [(1, "old"), (2, "new")] {
        lock(&chats.lost).insert(
            id,
            LostChat {
                with_the_runner: false,
                pool_forgotten: false,
                left_behind: None,
                on: Some(RunnerName::named(on)),
            },
        );
    }

    let went = |on: Option<&RunnerName>| {
        if on.map(RunnerName::as_str) == Some("old") {
            purlis_core::runners::Whereabouts::Gone
        } else {
            purlis_core::runners::Whereabouts::Kept
        }
    };
    pool.runner_went(&went, None);
    pool.runner_went(&went, None);

    let told_now = |many: usize| {
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while lock(&told).len() < many && std::time::Instant::now() < until {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        // A second telling would have had its chance by now.
        std::thread::sleep(std::time::Duration::from_millis(50));
        lock(&told).clone()
    };
    assert_eq!(told_now(1), vec![1]);
    assert!(chats.lost_with_its_runner(1));
    assert!(!chats.lost_with_its_runner(2));

    window.pool_removed("builds", false);

    assert_eq!(told_now(2), vec![1, 2], "a removed pool's runners all went");
}

/// **A host a branch fetch lets go of, as its draining runner has left the list, still marks the
/// chats lost on it** (#4528): the fetch finds the runner gone before the window ends the links to
/// gone runners, and once the host is let go of, nothing would hear that runner go.
#[test]
fn a_host_let_go_of_as_its_runner_left_the_list_still_marks_the_chats_lost_on_it() {
    let root = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path(), true);
    let window = Arc::new(Connection::default());
    window.runners_in(config.path().to_path_buf());
    let chats = HostedSessions::on_a_runner(window.to_a_pool(&format!("{OLD}/{OLD}")), root.path());
    let told: Arc<Mutex<Vec<u32>>> = Arc::default();
    {
        let told = Arc::clone(&told);
        chats.when_one_ends(Arc::new(move |id, exit| {
            assert_eq!(
                exit,
                purlis_core::session::Exit::Signal(ITS_RUNNER_WENT.to_owned())
            );
            lock(&told).push(id);
        }));
    }
    lock(&chats.lost).insert(
        1,
        LostChat {
            with_the_runner: false,
            pool_forgotten: false,
            left_behind: None,
            on: Some(RunnerName::named(OLD)),
        },
    );
    assert!(
        !chats.runner_is_gone(),
        "its runner is still kept, draining"
    );

    // The drain is over: the runner leaves the list, and the fetch lets go of its host.
    let path = purlis_core::machine::dir(config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["name"] != OLD);
    write_private(&path, &kept.to_string());
    assert!(chats.runner_is_gone());
    // Asked again, and the window's own end of gone links, while the host is still held: once.
    assert!(chats.runner_is_gone());
    window.links_to_gone_runners_end(config.path());
    drop(chats);
    window.links_to_gone_runners_end(config.path());

    let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
    while lock(&told).is_empty() && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(*lock(&told), [1], "told once that it ended with its runner");
}

/// **A chat lost on a host too old to name its runner is marked as soon as the runner its record
/// names leaves the list** (#8470), not only once its whole pool is removed: the window kept which
/// runner it started on (`chatsOnPools`). A chat whose record names another runner, or none, is
/// not.
#[test]
fn a_chat_lost_on_a_host_that_named_no_runner_is_marked_as_its_recorded_runner_goes() {
    let root = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path(), true);
    purlis_core::machine::update(config.path(), |store| {
        store.remember(root.path(), 1);
        for (id, runner) in [(1, Some(OLD)), (2, Some(NEW)), (3, None)] {
            store.keep_chat_on_pool(
                root.path(),
                id,
                purlis_core::machine::ChatOnPool {
                    pool: OLD.to_owned(),
                    workspace: "ide".to_owned(),
                    runner: runner.map(str::to_owned),
                    rest: Default::default(),
                },
            );
        }
    })
    .unwrap();
    let window = Arc::new(Connection::default());
    window.runners_in(config.path().to_path_buf());
    let chats = HostedSessions::on_a_runner(window.to_a_pool(OLD), root.path());
    let told: Arc<Mutex<Vec<u32>>> = Arc::default();
    {
        let told = Arc::clone(&told);
        chats.when_one_ends(Arc::new(move |id, exit| {
            assert_eq!(
                exit,
                purlis_core::session::Exit::Signal(ITS_RUNNER_WENT.to_owned())
            );
            lock(&told).push(id);
        }));
    }
    // Each ended with a host that named no runner.
    for id in [1, 2, 3] {
        lock(&chats.lost).insert(
            id,
            LostChat {
                with_the_runner: false,
                pool_forgotten: false,
                left_behind: None,
                on: None,
            },
        );
    }
    window.links_to_gone_runners_end(config.path());
    assert!(
        !chats.lost_with_its_runner(1),
        "its runner drains, and is kept"
    );

    // The drain is over: the old runner leaves the list.
    let path = purlis_core::machine::dir(config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["name"] != OLD);
    write_private(&path, &kept.to_string());
    window.links_to_gone_runners_end(config.path());
    window.links_to_gone_runners_end(config.path());

    until("the chat on the gone runner is told", || {
        !lock(&told).is_empty()
    });
    assert!(chats.lost_with_its_runner(1), "lost with its runner");
    assert!(!chats.lost_with_its_runner(2), "its runner is kept");
    assert!(!chats.lost_with_its_runner(3), "its record names no runner");
    assert_eq!(*lock(&told), [1], "told once that it ended with its runner");
}

/// **A host a branch fetch lets go of, as its draining runner left the list, marks a chat lost on
/// it whose host named no runner** (#8470), by that chat's record (`chatsOnPools`): once the host
/// is let go of, nothing would hear that runner go.
#[test]
fn a_host_let_go_of_marks_a_chat_lost_on_it_whose_host_named_no_runner_by_its_record() {
    let root = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path(), true);
    purlis_core::machine::update(config.path(), |store| {
        store.remember(root.path(), 1);
        store.keep_chat_on_pool(
            root.path(),
            1,
            purlis_core::machine::ChatOnPool {
                pool: OLD.to_owned(),
                workspace: "ide".to_owned(),
                runner: Some(OLD.to_owned()),
                rest: Default::default(),
            },
        );
    })
    .unwrap();
    let window = Arc::new(Connection::default());
    window.runners_in(config.path().to_path_buf());
    let chats = HostedSessions::on_a_runner(window.to_a_pool(&format!("{OLD}/{OLD}")), root.path());
    let told: Arc<Mutex<Vec<u32>>> = Arc::default();
    {
        let told = Arc::clone(&told);
        chats.when_one_ends(Arc::new(move |id, _| lock(&told).push(id)));
    }
    lock(&chats.lost).insert(
        1,
        LostChat {
            with_the_runner: false,
            pool_forgotten: false,
            left_behind: None,
            on: None,
        },
    );

    let path = purlis_core::machine::dir(config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["name"] != OLD);
    write_private(&path, &kept.to_string());
    assert!(chats.runner_is_gone());

    until("the chat lost on it is told", || !lock(&told).is_empty());
    assert!(chats.lost_with_its_runner(1), "lost with its runner");
    assert_eq!(*lock(&told), [1]);
}

/// **A host that stayed on a draining runner ends that link with its runner once the runner leaves
/// the list** (#4528): a branch fetch lets go of the host at once, and its live chats are lost
/// with the runner, so nothing waits to resume them, nor tells them twice.
#[test]
fn a_host_that_stayed_on_a_runner_that_left_the_list_ends_its_chats_with_the_runner() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let chats = HostedSessions::on_a_runner(pool.connection.to_a_pool("builds"), &root);
    let told: Arc<Mutex<Vec<(u32, purlis_core::session::Exit)>>> = Arc::default();
    {
        let told = Arc::clone(&told);
        chats.when_one_ends(Arc::new(move |id, exit| lock(&told).push((id, exit))));
    }
    let chat = started(&chats).expect("it starts on the runner");
    until("the runner runs it", || pool.old.ran().len() == 1);
    pool.follows();
    assert!(
        chats.stays_on_a_draining_runner(),
        "its chats stay where they run"
    );
    assert!(!chats.runner_is_gone(), "the runner drains, and is kept");

    let path =
        purlis_core::machine::dir(pool.config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["name"] != OLD);
    write_private(&path, &kept.to_string());
    assert!(chats.runner_is_gone());

    until("its chat is told its program ended", || {
        !lock(&told).is_empty()
    });
    assert!(chats.lost_with_its_runner(chat), "lost with its runner");
    pool.connection
        .links_to_gone_runners_end(pool.config.path());
    std::thread::sleep(std::time::Duration::from_millis(50));
    assert_eq!(
        lock(&told).iter().filter(|(id, _)| *id == chat).count(),
        1,
        "told once: {:?}",
        lock(&told)
    );
}

/// What the window's end handler reads of each chat whose end it is told (`planes.rs`), through
/// the routing and on the thread that tells it: whether it was lost with its host, and with its
/// runner.
type ReadAtItsEnd = Arc<Mutex<Vec<(u32, bool, bool)>>>;

/// `sessions`, each end it tells read as the window reads it, into what this answers.
fn read_at_each_end(sessions: &Arc<crate::routedsessions::RoutedSessions>) -> ReadAtItsEnd {
    let read: ReadAtItsEnd = Arc::default();
    let (into, routed) = (Arc::clone(&read), Arc::downgrade(sessions));
    sessions.when_one_ends(Arc::new(move |id, _| {
        if let Some(routed) = routed.upgrade() {
            let with_the_host = routed.lost_with_its_host(id);
            let with_the_runner = routed.lost_with_its_runner(id);
            lock(&into).push((id, with_the_host, with_the_runner));
        }
    }));
    read
}

/// Takes `runner` out of the runners `pool` keeps, as a drain that is over does.
fn the_runner_leaves_the_list(pool: &Pool, runner: &str) {
    let path =
        purlis_core::machine::dir(pool.config.path()).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["name"] != runner);
    write_private(&path, &kept.to_string());
}

/// **A live chat on a link a branch fetch ends with its runner is said to have ended with its
/// runner** (#8472), though the fetch let go of its host before its end was told: the window reads
/// that end through the routing, on the link's own thread, after the fetch. Once, and the window's
/// own end of the links to gone runners tells it nothing more.
#[test]
fn a_live_chat_on_a_link_a_fetch_ends_with_its_runner_is_told_runner_gone_once() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = Arc::new(routed(&pool, &root));
    let read = read_at_each_end(&sessions);
    let stayed = started(&*sessions).expect("it starts on the runner");
    until("the runner runs it", || pool.old.ran().len() == 1);
    pool.follows();
    let moved_on = started(&*sessions).expect("a start during a drain just works");
    until("the pool's runner now runs it", || {
        pool.new.ran().len() == 1
    });

    the_runner_leaves_the_list(&pool, OLD);
    let _ = sessions.fetches_back_from("builds", "app");
    until("its end is told", || {
        lock(&read).iter().any(|(id, ..)| *id == stayed)
    });
    // A link tells each program's end once, and a gone runner tells only the chats lost on it
    // that are not yet marked lost with it: marked, this one is told nothing more.
    assert!(sessions.lost_with_its_runner(stayed));
    pool.connection
        .links_to_gone_runners_end(pool.config.path());

    let read = lock(&read).clone();
    assert_eq!(
        read.iter()
            .filter(|(id, ..)| *id == stayed)
            .collect::<Vec<_>>(),
        [&(stayed, true, true)],
        "told once, lost with its runner: {read:?}"
    );
    assert!(
        read.iter().all(|(id, ..)| *id != moved_on),
        "the chat on the pool's runner now runs on: {read:?}"
    );
}

/// **A chat on that link whose program ended on its own is still an ordinary end** (#8472): it is
/// not lost with its host as it ends, nor said to be lost with its runner once a fetch lets go of
/// the host it ran on.
#[test]
fn a_chat_on_a_link_a_fetch_ends_whose_program_ended_on_its_own_is_an_ordinary_end() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = Arc::new(routed(&pool, &root));
    let read = read_at_each_end(&sessions);
    let ended = started(&*sessions).expect("it starts on the runner");
    until("the runner runs it", || pool.old.ran().len() == 1);
    pool.follows();
    started(&*sessions).expect("a start during a drain just works");
    until("the pool's runner now runs it", || {
        pool.new.ran().len() == 1
    });

    pool.old.last().ends(Exit::Code(0));
    until("its end is told", || !lock(&read).is_empty());
    assert_eq!(*lock(&read), [(ended, false, false)], "an ordinary end");

    the_runner_leaves_the_list(&pool, OLD);
    let _ = sessions.fetches_back_from("builds", "app");
    // Not lost with its host, so a gone runner has nothing to tell it.
    assert!(!sessions.lost_with_its_host(ended));
    assert!(!sessions.lost_with_its_runner(ended));
    pool.connection
        .links_to_gone_runners_end(pool.config.path());
    assert_eq!(*lock(&read), [(ended, false, false)], "told nothing more");
}

/// Every end `sessions` tells, with how it ended.
fn ends_told(sessions: &dyn SessionHost) -> Arc<Mutex<Vec<(u32, purlis_core::session::Exit)>>> {
    let told: Arc<Mutex<Vec<(u32, purlis_core::session::Exit)>>> = Arc::default();
    let into = Arc::clone(&told);
    sessions.when_one_ends(Arc::new(move |id, exit| lock(&into).push((id, exit))));
    told
}

/// **A chat lost on a draining runner's host and started again elsewhere is lost there no more**
/// (#8473): put back under its number on the pool's runner now, it runs on, so the old runner's
/// going later tells it nothing, and least of all that its conversation went with that runner.
#[test]
fn a_chat_lost_on_a_draining_runner_and_started_again_elsewhere_is_told_nothing_as_it_goes() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = Arc::new(routed(&pool, &root));
    let told = ends_told(&*sessions);
    let chat = started(&*sessions).expect("it starts on the runner");
    until("the runner runs it", || pool.old.ran().len() == 1);
    pool.follows();
    started(&*sessions).expect("a start during a drain just works");
    until("the pool's runner now runs it", || {
        pool.new.ran().len() == 1
    });

    // Its link goes, and it is lost with its host on the draining runner's.
    pool.connection.links_to_pool_end("builds");
    until("it is lost with its host", || {
        sessions.lost_with_its_host(chat)
    });
    // Put back under its number, on the pool's runner now.
    sessions
        .open_named(Some(chat), &by_its_names(), Default::default(), &|_| {})
        .expect("it starts again");
    until("the pool's runner runs it again", || {
        pool.new.ran().len() == 2
    });
    assert!(!sessions.lost_with_its_host(chat), "it runs");

    the_runner_leaves_the_list(&pool, OLD);
    let _ = sessions.fetches_back_from("builds", "app");
    pool.connection
        .links_to_gone_runners_end(pool.config.path());
    std::thread::sleep(Duration::from_millis(100));

    let went = purlis_core::session::Exit::Signal(ITS_RUNNER_WENT.to_owned());
    assert!(
        !lock(&told).contains(&(chat, went)),
        "a chat that runs elsewhere is not told its runner went: {:?}",
        lock(&told)
    );
}

/// Moves `runner` from the runners kept in `config` to those left behind on another Docker
/// engine, as a pool made again on the engine trusted now does (#6270, `runners-left.json`).
fn the_runner_is_left_behind(config: &Path, runner: &str) {
    let path = purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["runners"]
        .as_array_mut()
        .unwrap()
        .retain(|row| row["name"] != runner);
    write_private(&path, &kept.to_string());
    let left = serde_json::json!({
        "version": 1,
        "runners": [{
            "name": runner,
            "pool": OLD,
            "container": "a".repeat(64),
            "image": IMAGE,
            "user": "10001:10001",
            "home": "/home/purlis",
            "engine": "ABCD:EFGH",
            "since": 1,
        }],
    });
    write_private(
        &purlis_core::machine::dir(config).join(purlis_core::runners::left::FILE),
        &left.to_string(),
    );
}

/// **A live chat on a runner left behind on another engine ends as left behind, and not with its
/// runner** (#8473): the pool was made again on the engine trusted now, and the old runner's home,
/// with the chat's conversation, stays on the engine before. Its link ends all the same: purlis
/// never links to a runner left behind.
#[test]
fn a_live_chat_on_a_runner_left_behind_ends_as_left_behind_and_not_with_its_runner() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let to_it = pool.connection.to_a_pool("builds");
    let sessions = routed(&pool, &root);
    let on_the_old = started(&sessions).expect("it starts");
    pool.follows();
    started(&sessions).expect("it starts");

    the_runner_is_left_behind(pool.config.path(), OLD);
    pool.connection
        .links_to_gone_runners_end(pool.config.path());

    assert_eq!(to_it.links_of(&root).len(), 1, "only the pool's runner's");
    until("its link ended", || sessions.lost_with_its_host(on_the_old));
    assert_eq!(
        sessions.lost_left_behind(on_the_old).as_deref(),
        Some(HOME_LEFT),
        "left behind, in its home"
    );
    // With the container it was left in, which a home name reused after `--remove` is not
    // (#8581).
    assert_eq!(
        sessions.lost_left_behind_container(on_the_old),
        Some("a".repeat(64))
    );
    assert!(
        !sessions.lost_with_its_runner(on_the_old),
        "its conversation did not go with its runner"
    );
}

/// **A chat on a pool removed while Docker answered as another engine ends as left behind**
/// (#8473): the removal kept its runner in `runners-left.json`, its home there still, so it did not
/// end with its runner.
#[test]
fn a_chat_of_a_pool_removed_on_another_engine_ends_as_left_behind() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = routed(&pool, &root);
    let chat = started(&sessions).expect("it starts");

    the_runner_is_left_behind(pool.config.path(), OLD);
    pool.connection.pool_removed("builds", false);

    until("its link ended", || sessions.lost_with_its_host(chat));
    assert_eq!(
        sessions.lost_left_behind(chat).as_deref(),
        Some(HOME_LEFT),
        "left behind, in its home"
    );
    assert!(
        !sessions.lost_with_its_runner(chat),
        "its conversation did not go with its runner"
    );
}

/// **A chat lost earlier on a runner since left behind is told so, once; one on a runner gone for
/// good is told its runner went** (#8473, #4421).
#[test]
fn a_chat_lost_on_a_runner_since_left_behind_is_told_so_and_one_on_a_gone_runner_is_not() {
    let root = tempfile::tempdir().unwrap();
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path(), true);
    let window = Arc::new(Connection::default());
    window.runners_in(config.path().to_path_buf());
    let chats = HostedSessions::on_a_runner(window.to_a_pool("builds"), root.path());
    let told = ends_told(&chats);
    for (id, on) in [(1, OLD), (2, "builds-gone")] {
        lock(&chats.lost).insert(
            id,
            LostChat {
                with_the_runner: false,
                pool_forgotten: false,
                left_behind: None,
                on: Some(RunnerName::named(on)),
            },
        );
    }

    the_runner_is_left_behind(config.path(), OLD);
    window.links_to_gone_runners_end(config.path());
    window.links_to_gone_runners_end(config.path());

    until("both are told", || lock(&told).len() >= 2);
    std::thread::sleep(Duration::from_millis(50));
    let mut told = lock(&told).clone();
    told.sort_by_key(|(id, _)| *id);
    assert_eq!(
        told,
        [
            (
                1,
                purlis_core::session::Exit::Signal(ITS_RUNNER_LEFT_BEHIND.to_owned())
            ),
            (
                2,
                purlis_core::session::Exit::Signal(ITS_RUNNER_WENT.to_owned())
            ),
        ],
        "each once, in its own words"
    );
    assert_eq!(chats.lost_left_behind(1).as_deref(), Some(HOME_LEFT));
    assert_eq!(
        chats.lost_left_behind_container(1),
        Some("a".repeat(64)),
        "and the container it was left in (#8581)"
    );
    assert!(!chats.lost_with_its_runner(1));
    assert!(chats.lost_with_its_runner(2) && chats.lost_left_behind(2).is_none());
}

/// **A host a branch fetch lets go of, as its draining runner was left behind on another engine,
/// ends its chats as left behind** (#8473, #4528): nothing is fetched from a runner purlis never
/// links to again, and its chats' conversations are still there.
#[test]
fn a_host_that_stayed_on_a_runner_left_behind_ends_its_chats_as_left_behind() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let chats = HostedSessions::on_a_runner(pool.connection.to_a_pool("builds"), &root);
    let told = ends_told(&chats);
    let chat = started(&chats).expect("it starts on the runner");
    until("the runner runs it", || pool.old.ran().len() == 1);
    pool.follows();
    assert!(
        chats.stays_on_a_draining_runner(),
        "its chats stay where they run"
    );
    assert!(!chats.runner_is_gone(), "the runner drains, and is kept");

    the_runner_is_left_behind(pool.config.path(), OLD);
    assert!(chats.runner_is_gone(), "the fetch lets go of its host");

    until("its chat is told its program ended", || {
        !lock(&told).is_empty()
    });
    assert_eq!(
        chats.lost_left_behind(chat).as_deref(),
        Some(HOME_LEFT),
        "left behind, in its home"
    );
    assert!(
        !chats.lost_with_its_runner(chat),
        "not lost with its runner"
    );
}

/// **A host cannot say a runner went** (#4421): that word is the window's, and a host's signal is
/// free text.
#[test]
fn a_hosts_signal_is_never_the_windows_word_for_a_gone_runner() {
    assert_ne!(a_hosts_signal(ITS_RUNNER_WENT.to_owned()), ITS_RUNNER_WENT);
    assert_eq!(a_hosts_signal("Hangup".to_owned()), "Hangup");
}

/// **Only a short task's start is one** (#3818), and the word ends with it, on a thread the next
/// start may share.
#[test]
fn a_short_tasks_start_says_so_only_while_it_runs() {
    assert!(!is_a_short_task());
    assert!(a_short_task(is_a_short_task));
    assert!(!is_a_short_task());
    let _ = std::panic::catch_unwind(|| a_short_task(|| panic!("a start that fails")));
    assert!(!is_a_short_task());
}

/// Pool `builds` under `config` waits `secs` for its runner's answer (spec #4275).
fn answers_awaited_for(config: &Path, secs: u64) {
    let path = purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE);
    let mut kept: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    kept["pools"][0]["answerWait"] = secs.into();
    write_private(&path, &kept.to_string());
}

/// The pool's least answer wait, which a test waits through for real.
const LEAST_ANSWER_WAIT: u64 = 5;

/// `sessions`' start, on a thread of its own, given `at_most` before the test says it hung.
fn started_within(
    sessions: &Arc<crate::routedsessions::RoutedSessions>,
    at_most: Duration,
) -> Result<u32, String> {
    let (said, heard) = std::sync::mpsc::channel();
    let sessions = Arc::clone(sessions);
    std::thread::spawn(move || {
        let _ = said.send(started(sessions.as_ref()));
    });
    heard
        .recv_timeout(at_most)
        .unwrap_or_else(|_| panic!("the start still waited after {at_most:?}"))
}

/// **A start nobody can cancel never waits on a runner past its pool's answer wait** (#4988):
/// a launch's put-back has no Cancel, and a runner older than the desktop held one relayed to it
/// for 4 minutes, until the pool's follow-up removed it. It fails in plain words, and Retry is
/// what is left. Waits that long, for real.
#[test]
fn a_start_nobody_can_cancel_ends_at_its_pools_answer_wait_when_the_runner_never_answers() {
    let runtime = a_runtime();
    let pool = Pool::whose_old_runner_starts_after(Duration::from_secs(3600), &runtime);
    answers_awaited_for(pool.config.path(), LEAST_ANSWER_WAIT);
    let (_dir, root) = a_project();
    let sessions = Arc::new(routed(&pool, &root));

    let asked = Instant::now();
    let said = started_within(&sessions, Duration::from_secs(LEAST_ANSWER_WAIT * 4))
        .expect_err("a start the runner never answers fails");

    assert!(
        asked.elapsed() >= Duration::from_secs(LEAST_ANSWER_WAIT),
        "it waited the pool's answer wait, not less: {:?}",
        asked.elapsed()
    );
    assert!(
        said.starts_with("the runner did not answer in time"),
        "{said}"
    );
}

/// **A start told as it moves waits its turn on a busy runner** (#10245): past the pool's answer
/// wait it says the runner is busy, and starts once the runner answers. Waits that long, for real.
#[test]
fn a_start_told_as_it_moves_waits_on_a_busy_runner_and_says_so() {
    use purlis_session_protocol::steps::{StartId, starting, under_way_for};
    let runtime = a_runtime();
    let pool =
        Pool::whose_old_runner_starts_after(Duration::from_secs(LEAST_ANSWER_WAIT + 3), &runtime);
    answers_awaited_for(pool.config.path(), LEAST_ANSWER_WAIT);
    let (_dir, root) = a_project();
    let sessions = Arc::new(routed(&pool, &root));
    let start = StartId::mint();

    let begun = std::thread::spawn({
        let (sessions, start) = (Arc::clone(&sessions), start.clone());
        move || {
            let _named = starting(start);
            waits_on_a_busy_runner(|| started(sessions.as_ref()))
        }
    });

    until("the start says the runner is busy", || {
        under_way_for(&start) == Some("runner_busy")
    });
    begun
        .join()
        .unwrap()
        .unwrap_or_else(|why| panic!("it starts once the runner answers: {why}"));
    assert_eq!(pool.old.ran().len(), 1, "once, and never asked twice");
}

/// **A start the window gave up on at its pool's answer wait stays one that may have run**
/// (#8446): the runner was asked and may start it yet, so, as with a Cancel, its mark (#4781)
/// stays and a fresh runner it made goes only on proof. Waits that long, for real.
#[test]
fn a_start_given_up_on_at_the_answer_wait_stays_asked_to_run() {
    let runtime = a_runtime();
    let pool = Pool::whose_old_runner_starts_after(Duration::from_secs(3600), &runtime);
    answers_awaited_for(pool.config.path(), LEAST_ANSWER_WAIT);
    let (_dir, root) = a_project();
    let sessions = Arc::new(routed(&pool, &root));
    let named = by_its_names();
    let asked_to_run = named.asked_to_run.clone();

    let said = std::thread::spawn({
        let sessions = Arc::clone(&sessions);
        move || {
            sessions
                .open_named(None, &named, Default::default(), &|_| {})
                .map(|composed| composed.number)
        }
    })
    .join()
    .unwrap()
    .expect_err("a start the runner never answers fails");

    assert!(
        said.starts_with("the runner did not answer in time"),
        "{said}"
    );
    assert!(
        asked_to_run.was(),
        "given up on, not refused: it may have run"
    );
}

/// **A Retry once the pool's follow-up moved it runs on the new runner** (#4988), while the old
/// one still holds the start that failed.
#[test]
fn a_retry_after_the_pool_moved_on_runs_on_its_new_runner() {
    let runtime = a_runtime();
    let pool = Pool::whose_old_runner_starts_after(Duration::from_secs(3600), &runtime);
    answers_awaited_for(pool.config.path(), LEAST_ANSWER_WAIT);
    let (_dir, root) = a_project();
    let sessions = Arc::new(routed(&pool, &root));
    started_within(&sessions, Duration::from_secs(LEAST_ANSWER_WAIT * 4))
        .expect_err("the old runner never answers");

    pool.follows();
    answers_awaited_for(pool.config.path(), LEAST_ANSWER_WAIT);
    started_within(&sessions, Duration::from_secs(LEAST_ANSWER_WAIT * 4))
        .unwrap_or_else(|why| panic!("the retry starts on the new runner: {why}"));

    until("the new runner runs it", || pool.new.ran().len() == 1);
    assert!(pool.old.ran().is_empty(), "the old runner never ran it");
}

/// **Following a program's end over a host with no link open dials and holds nothing** (#8733):
/// holding the project again would open a link to a runner the routing meant to leave. Nothing is
/// followed, and the follower is not told, since a link down for a moment is no end.
#[test]
fn following_a_programs_end_over_a_host_with_no_link_open_dials_nothing() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), &root);
    let told = Arc::new(AtomicBool::new(false));

    host.when_a_program_ends(
        "a-browser",
        None,
        Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        }),
    );

    assert_eq!(
        link_ids(&window, "builds", &root),
        [] as [u64; 0],
        "no link to the pool's runner is opened"
    );
    assert!(
        !told.load(Ordering::SeqCst),
        "the follower is not told of an end nobody heard"
    );
}

/// **A program's end the link let go of before it was followed is still told to its follower**
/// (#8805): past [`MOST_UNCLAIMED_ENDS`] the oldest end kept for nobody goes, and a browser's
/// follower that asked later waited for ever, its link held until the window quit. The host
/// still lists the browser as ended, and the follower is told so.
#[test]
fn a_programs_end_the_link_let_go_of_before_it_was_followed_is_still_told() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), &root);
    let (link, _) = host
        .link()
        .expect("the project is held on the pool's runner");
    pool.old_browsers.started()[0].ends(Exit::Code(0));
    until("the link keeps the end for nobody", || {
        lock(&link.shared.unclaimed_ends).holds(&program)
    });
    // As many more ends heard for nobody, as a window that comes back hears them: the oldest,
    // the browser's, is let go of.
    for other in 0..MOST_UNCLAIMED_ENDS {
        link.ended_before(&format!("another-{other}"), Exit::Code(0));
    }
    assert!(!lock(&link.shared.unclaimed_ends).holds(&program));
    let told = Arc::new(AtomicBool::new(false));

    host.when_a_program_ends(
        &program,
        None,
        Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        }),
    );

    until("the follower is told the browser ended", || {
        told.load(Ordering::SeqCst)
    });
}

/// The project at `root`'s link to pool `builds`'s runner ends from the host's side, as a host
/// that let it go: the window did not end it, and keeps it until it is asked for again.
fn the_host_lets_the_link_go(window: &Arc<Connection>, root: &Path) {
    let link = window
        .to_a_pool("builds")
        .held_link_of(root)
        .expect("the link is open");
    link.client.end_link();
    until("the link has ended", || link.has_ended());
}

/// A routing of the project at `root` on `window` whose browser, left for want of a driver on
/// pool `builds`, is put back and has its end followed; then its host lets the link go.
fn a_driverless_browser_whose_link_drops(
    pool: &Pool,
    window: &Arc<Connection>,
    root: &Path,
) -> crate::routedsessions::RoutedSessions {
    let sessions = routed_until_moved_off(pool, window, root, Arc::default());
    sessions.close_what_was_not_reattached();
    let left = sessions.browsers_left();
    sessions.browsers_put_back(&left);
    sessions.follow_the_ends_of(&left);
    sessions.let_go_has_run();
    the_host_lets_the_link_go(window, root);
    until(
        "the end is followed again, waiting for the next link",
        || window.to_a_pool("builds").waits_for_a_link(root),
    );
    sessions
}

/// **A link down for a moment is no end of a driverless browser** (#8805, D-8733-3): the link the
/// routing follows its end over ends from the host's side, and the routing still counts the
/// browser as going on over it. A fetch then asks for the link, which is made again in its
/// place, and the browser's end, once it comes over that link, is heard.
#[test]
fn a_driverless_browsers_link_that_drops_is_no_end_and_its_end_is_heard_over_the_next() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = a_driverless_browser_whose_link_drops(&pool, &window, &root);
    sessions.let_go_has_run();
    assert!(
        sessions.a_browser_goes_over("builds"),
        "the browser still goes on over its link"
    );

    let _ = sessions.fetches_back_from("builds", "w");
    pool.old_browsers.started()[0].ends(Exit::Code(0));

    until("the browser's end is heard over the next link", || {
        sessions.let_go_has_run();
        !sessions.a_browser_goes_over("builds")
    });
}

/// **A driverless browser that ends while its link is down is heard ended once the link is made
/// again** (#8805): the host tells no link of an end it heard while none was open, so the
/// routing asks it, once the project is held on the new link, whether it lists the browser as
/// ended.
#[test]
fn a_driverless_browser_that_ends_while_its_link_is_down_is_heard_once_the_link_is_made_again() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = a_driverless_browser_whose_link_drops(&pool, &window, &root);

    pool.old_browsers.started()[0].ends(Exit::Code(0));
    let _ = sessions.fetches_back_from("builds", "w");

    until(
        "the browser's end is heard once the link is made again",
        || {
            sessions.let_go_has_run();
            !sessions.a_browser_goes_over("builds")
        },
    );
}

/// **A link that ends for good ends the programs followed over it, where a link its host let go
/// of did not** (#8805, D-8733-3): the end is followed over the link made again, and once that
/// link ends with its runner, which no link reaches again, the follower is told.
#[test]
fn a_link_that_ends_with_its_runner_tells_the_follower_a_link_its_host_let_go_of_did_not() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), &root);
    host.link()
        .expect("the project is held on the pool's runner");
    let told = Arc::new(AtomicBool::new(false));
    host.when_a_program_ends(
        &program,
        None,
        Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        }),
    );
    the_host_lets_the_link_go(&window, &root);
    until(
        "the end is followed again, waiting for the next link",
        || window.to_a_pool("builds").waits_for_a_link(&root),
    );
    assert!(
        !told.load(Ordering::SeqCst),
        "a link its host let go of is no end"
    );
    let (link, _) = host
        .link()
        .expect("the project is held on a link made again");

    link.end_with_its_runner();

    until("the follower is told the browser ended", || {
        told.load(Ordering::SeqCst)
    });
}

/// **An end followed while no link is open is told once the pool is removed** (#8805): no link
/// of the pool will be opened again, so the follower is not left waiting for one.
#[test]
fn an_end_followed_while_no_link_is_open_is_told_as_the_pool_is_removed() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), &root);
    let told = Arc::new(AtomicBool::new(false));
    host.when_a_program_ends(
        "a-browser",
        None,
        Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        }),
    );
    assert!(window.to_a_pool("builds").waits_for_a_link(&root));
    assert!(
        !told.load(Ordering::SeqCst),
        "not told while the pool is kept"
    );

    window.pool_removed("builds", false);

    assert!(told.load(Ordering::SeqCst), "told as the pool goes");
    assert!(!window.to_a_pool("builds").waits_for_a_link(&root));
}

/// **An end followed while no link to a draining runner is open is told once that runner goes**
/// (#8805): no link to it is opened again, so the follower is not left waiting for one.
#[test]
fn an_end_followed_while_no_link_is_open_is_told_as_its_draining_runner_goes() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    pool.follows();
    let window = pool.window_restarts(&runtime);
    let to_it = window.to_a_pool("builds/builds");
    let host = HostedSessions::on_a_pools_runner(Arc::clone(&to_it), &root);
    let told = Arc::new(AtomicBool::new(false));
    host.when_a_program_ends(
        "a-browser",
        None,
        Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        }),
    );
    window.links_to_gone_runners_end(pool.config.path());
    assert!(
        !told.load(Ordering::SeqCst),
        "not told while the runner is kept"
    );

    the_runner_leaves_the_list(&pool, OLD);
    window.links_to_gone_runners_end(pool.config.path());

    assert!(told.load(Ordering::SeqCst), "told as the runner goes");
    assert!(!to_it.waits_for_a_link(&root));
}

/// The runner is sent `command` over a link of its own, as another window on this machine of
/// the same name: what the runner does while the window's own link is down. Ended after.
fn the_runner_is_sent(pool: &Pool, root: &Path, command: Command) {
    let other = HostedSessions::on_a_pools_runner(pool.connection.to_a_pool("builds"), root);
    let (link, _) = other.link().expect("the project is held on the runner");
    link.call(command).expect("the runner does as it is told");
    // The window's name is its own link's again.
    pool.connection.links_to_pool_end("builds");
}

/// **A driverless browser its runner closes while its link is down is heard ended once the link
/// is made again** (#8805): the runner forgets it as it closes it, lists it no more, and tells no
/// new link of it.
#[test]
fn a_driverless_browser_closed_while_its_link_is_down_is_heard_ended_once_the_link_is_made_again() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let program = a_runner_browser(&pool.connection, &root);
    let window = pool.window_restarts(&runtime);
    let sessions = a_driverless_browser_whose_link_drops(&pool, &window, &root);

    the_runner_is_sent(&pool, &root, Command::Close { program });
    let _ = sessions.fetches_back_from("builds", "w");

    until(
        "the browser's end is heard once the link is made again",
        || {
            sessions.let_go_has_run();
            !sessions.a_browser_goes_over("builds")
        },
    );
}

/// A follower of the end of browser `program` of the project at `root` on `window`'s pool
/// `builds`, told by setting what this answers.
fn follows_the_end_of(window: &Arc<Connection>, root: &Path, program: &str) -> Arc<AtomicBool> {
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), root);
    host.link()
        .expect("the project is held on the pool's runner");
    let told = Arc::new(AtomicBool::new(false));
    host.when_a_program_ends(
        program,
        None,
        Box::new({
            let told = Arc::clone(&told);
            move || told.store(true, Ordering::SeqCst)
        }),
    );
    told
}

/// **A runner's going tells only who waits for a link after one to that runner** (#8805): the
/// browser of one project runs on the pool's new runner while its old one drains, and its link
/// went down; the old runner goes, ending another project's link to it, and the browser on the
/// new runner is no end.
#[test]
fn a_runner_that_goes_is_no_end_of_a_browser_waiting_on_a_link_to_another() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, on_the_old) = a_project();
    let (_other_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let to_it = window.to_a_pool("builds");
    let old_link = HostedSessions::on_a_pools_runner(Arc::clone(&to_it), &on_the_old)
        .link()
        .expect("held on the old runner")
        .0;
    assert_eq!(old_link.reached_runner(), Some(OLD));
    pool.follows();
    let program = a_runner_browser(&window, &root);
    let told = follows_the_end_of(&window, &root, &program);
    assert_eq!(
        to_it.held_link_of(&root).unwrap().reached_runner(),
        Some(NEW)
    );
    the_host_lets_the_link_go(&window, &root);
    until(
        "the end is followed again, waiting for the next link",
        || to_it.waits_for_a_link(&root),
    );

    the_runner_leaves_the_list(&pool, OLD);
    window.links_to_gone_runners_end(pool.config.path());

    assert!(old_link.has_ended(), "the link to the runner gone ends");
    assert!(
        !told.load(Ordering::SeqCst),
        "a browser on the runner kept is no end"
    );
    assert!(to_it.waits_for_a_link(&root), "its end is still followed");
}

/// **A runner's going tells who waits for a link after one to it, though the window forgot that
/// link** (#8805): the link its host let go of was forgotten as the project's link was asked
/// for, so no link to the runner gone is left to end, and its browser's follower is told.
#[test]
fn a_runner_that_goes_ends_a_browser_waiting_after_a_link_to_it_the_window_forgot() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let to_it = window.to_a_pool("builds");
    let program = a_runner_browser(&window, &root);
    let told = follows_the_end_of(&window, &root, &program);
    the_host_lets_the_link_go(&window, &root);
    until(
        "the end is followed again, waiting for the next link",
        || to_it.waits_for_a_link(&root),
    );
    // Asked for without a wait, as a chat's look at its link is: the ended link is forgotten,
    // and none is dialled in its place.
    assert!(to_it.of_project(&root, Duration::ZERO).is_err());
    assert!(
        to_it.held_link_of(&root).is_none(),
        "the ended link is forgotten"
    );
    pool.follows();

    the_runner_leaves_the_list(&pool, OLD);
    window.links_to_gone_runners_end(pool.config.path());

    until("the follower is told as the runner goes", || {
        told.load(Ordering::SeqCst)
    });
    assert!(!to_it.waits_for_a_link(&root));
}

/// **A link its host let go of is no longer answered as the project's link open now** (#8851):
/// nothing is dialled for a look at the link open now, and the one that ended leads nowhere.
#[test]
fn a_link_its_host_let_go_of_is_not_the_link_open_now() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let to_it = window.to_a_pool("builds");
    HostedSessions::on_a_pools_runner(Arc::clone(&to_it), &root)
        .link()
        .expect("held");

    the_host_lets_the_link_go(&window, &root);

    assert!(to_it.held_link_of(&root).is_none());
}

/// **A start after the host let the project's link go runs over a link dialled anew** (#8814,
/// #8851), as a hold does.
#[test]
fn a_start_after_its_host_let_the_link_go_runs_over_a_link_dialled_anew() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), &root);
    let (first, _) = host.link().expect("held");
    the_host_lets_the_link_go(&window, &root);

    started(&host).expect("it starts over a link dialled anew");

    let (again, _) = host.link().expect("held on the new link");
    assert_ne!(again.id, first.id);
    assert!(!again.has_ended());
}

/// **A fetch after the host let the project's link go fetches over a link dialled anew**
/// (#8814, #8851), as a hold does.
#[test]
fn a_fetch_after_its_host_let_the_link_go_fetches_over_a_link_dialled_anew() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), &root);
    let (first, _) = host.link().expect("held");
    the_host_lets_the_link_go(&window, &root);

    let problems = host.fetch_back("w", "builds");

    assert_eq!(problems, [] as [String; 0], "the fetch ran");
    let again = window
        .to_a_pool("builds")
        .held_link_of(&root)
        .expect("a link dialled anew");
    assert_ne!(again.id, first.id);
}

/// **A link its host let go of is dialled anew as the project is held again** (#8814): before,
/// every ask got the link that had ended, and failed on it.
#[test]
fn a_link_its_host_let_go_of_is_dialled_anew_as_the_project_is_held_again() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let window = pool.window_restarts(&runtime);
    let host = HostedSessions::on_a_pools_runner(window.to_a_pool("builds"), &root);
    let (first, _) = host.link().expect("held");
    the_host_lets_the_link_go(&window, &root);

    let (again, _) = host.link().expect("held again on a link dialled anew");

    assert_ne!(again.id, first.id);
    assert!(!again.has_ended());
}

/// Opens a view of chat `id`, as its pane does: the host's refusal is the answer.
fn shown(sessions: &dyn SessionHost, id: u32) -> Result<(), String> {
    sessions.watch_drawn(id, Box::new(|_| {}), 100).map(|_| ())
}

/// The window's own link to its host is made again, the host having run on: the links it relays
/// to a pool's runner are open all the while.
fn the_windows_link_is_made_again(pool: &Pool, runtime: &tokio::runtime::Runtime) {
    let again = runtime
        .block_on(a_link_to(pool.desktop_host.clone(), || {}))
        .expect("the window speaks to its host again");
    let dial: Dial = Arc::new({
        let (handle, host) = (pool.handle.clone(), pool.desktop_host.clone());
        move |within, naming| open_within(&handle, within, a_named_link_to(host.clone(), naming))
    });
    pool.connection.ready(Arc::new(again), dial);
}

/// **A window started again shows each remote chat's screen** (#10915), one on a runner that
/// drains among them, and so does a chat it starts after that.
#[test]
fn a_window_started_again_shows_every_remote_chats_screen() {
    let runtime = a_runtime();
    for follows in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let before = started(&restarted(&pool, &pool.connection, &root)).expect("it starts");
        if follows {
            pool.follows();
        }

        let window = pool.window_restarts(&runtime);
        let sessions = restarted(&pool, &window, &root);
        until("the chat is found", || {
            sessions.left_running_in(before, None)
        });
        sessions.reattach(before, &|_| {}).expect("taken back");
        sessions.close_what_was_not_reattached();
        let since = started(&sessions).expect("it starts");

        assert_eq!(
            [shown(&sessions, before), shown(&sessions, since)],
            [Ok(()), Ok(())],
            "the pool followed an update: {follows}"
        );
    }
}

/// **A remote chat's pane asks the runner it runs on after the window's own link is made again**
/// (#10915): its host ran on, so the link to the runner is open still, and the pool's name may
/// reach another runner by now. A chat started after that shows its screen too, and the end of
/// the one before is still heard.
#[test]
fn a_remote_chat_shows_its_screen_after_the_windows_own_link_is_made_again() {
    let runtime = a_runtime();
    for follows in [false, true] {
        let pool = Pool::on(&runtime);
        let (_dir, root) = a_project();
        let sessions = restarted(&pool, &pool.connection, &root);
        let ended = Arc::new(Mutex::new(Vec::new()));
        sessions.when_one_ends({
            let ended = Arc::clone(&ended);
            Arc::new(move |id, _| ended.lock().unwrap().push(id))
        });
        let before = started(&sessions).expect("it starts");
        if follows {
            pool.follows();
        }

        the_windows_link_is_made_again(&pool, &runtime);

        let said = format!("the pool followed an update: {follows}");
        assert_eq!(shown(&sessions, before), Ok(()), "{said}");
        let since = started(&sessions).expect("it starts");
        assert_eq!(
            [shown(&sessions, before), shown(&sessions, since)],
            [Ok(()), Ok(())],
            "{said}, once another started"
        );
        pool.old.last().ends(Exit::Code(0));
        until("an end on its runner is heard", || {
            !ended.lock().unwrap().is_empty()
        });
    }
}

/// **A chat shows its screen though its link ended and the pool's name reaches another runner now**
/// (#10915): its runner is reached by its own name, and what is typed goes there too.
#[test]
fn a_chat_on_the_runner_the_pool_left_shows_its_screen_after_its_link_ended() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = restarted(&pool, &pool.connection, &root);
    let chat = started(&sessions).expect("it starts");
    assert!(!sessions.out_of_reach(chat), "its link is open");
    pool.follows();
    the_host_lets_the_link_go(&pool.connection, &root);

    assert_eq!(shown(&sessions, chat), Ok(()));
    assert_eq!(sessions.input(chat, b"hello\n"), Ok(()));
    assert!(sessions.out_of_reach(chat), "its hooks come over no link");
}

/// **A pane that can't reach its chat's runner says which pool, and that the link ended**
/// (#10915): never the words of another runner's host, which holds no such program.
#[test]
fn a_pane_whose_runner_is_not_reached_names_the_pool_and_the_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = restarted(&pool, &pool.connection, &root);
    let chat = started(&sessions).expect("it starts");
    pool.follows();
    the_host_lets_the_link_go(&pool.connection, &root);
    // The old runner is reached by no name any more.
    let reaches = lock(&pool.connection.relayed).clone().expect("it relays");
    let only_the_pool: RelayedDial = Arc::new(move |within, naming, named: &str| {
        if named.contains('/') {
            return Err("no such runner".to_owned());
        }
        reaches(within, naming, named)
    });
    *lock(&pool.connection.relayed) = Some(only_the_pool);

    let why = shown(&sessions, chat).expect_err("its runner is not reached");

    assert!(
        why.contains("pool builds's runner") && why.contains("link") && why.contains("ended"),
        "{why}"
    );
    assert!(!why.contains("holds no program"), "{why}");
}

/// **A pane refused while its runner's link is down names the pool and says the link is down**
/// (#10915), whatever the host's words are.
#[test]
fn a_pane_refused_while_the_link_is_down_names_the_pool_and_the_link() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = restarted(&pool, &pool.connection, &root);
    let chat = started(&sessions).expect("it starts");
    let link = the_link_to_builds(&pool, &root);
    link.call(Command::Close {
        program: pool_program(&sessions, chat, &link, &root),
    })
    .expect("closed there, so a view of it is refused");
    link.shared.runner_down.store(true, Ordering::SeqCst);

    let why = shown(&sessions, chat).expect_err("refused");

    assert!(
        why.contains("pool builds") && why.contains("is down"),
        "{why}"
    );
}

/// **A chat whose runner's host started again without it is told it ended** (#10915), though the
/// relay kept the window's link up: it is not shown as working for ever, with a pane that says the
/// host holds no program. One the new host runs goes on.
#[test]
fn a_chat_its_runners_host_forgot_as_it_started_again_is_told_it_ended() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let sessions = restarted(&pool, &pool.connection, &root);
    let ended = Arc::new(Mutex::new(Vec::new()));
    sessions.when_one_ends({
        let ended = Arc::clone(&ended);
        Arc::new(move |id, _| ended.lock().unwrap().push(id))
    });
    let chat = started(&sessions).expect("it starts");
    let link = the_link_to_builds(&pool, &root);

    pool.old_runner_starts_again();

    until("its end is told", || *ended.lock().unwrap() == [chat]);
    assert!(sessions.lost_with_its_host(chat));
    assert_eq!(the_link_to_builds(&pool, &root).id, link.id, "one link");
    let since = started(&sessions).expect("it starts on the host that came back");
    assert_eq!(shown(&sessions, since), Ok(()));
    assert_eq!(*ended.lock().unwrap(), [chat], "the new one runs on");
}

/// The project at `root`'s own link to pool `builds`, open now.
fn the_link_to_builds(pool: &Pool, root: &Path) -> Arc<HostLink> {
    pool.connection
        .to_a_pool("builds")
        .held_link_of(root)
        .expect("open")
}

/// The id of the one program the host at the other end of `link` runs for the project.
fn pool_program(sessions: &dyn SessionHost, chat: u32, link: &HostLink, root: &Path) -> String {
    assert!(sessions.running().contains(&chat));
    let project = purlis_core::scaffold::planefile::id_to_hold_by(root).expect("its id");
    match link.call(Command::ProgramsOf { project }) {
        Ok(Answer::Programs(programs)) => {
            programs
                .into_iter()
                .find(|one| one.number == chat)
                .expect("it runs there")
                .program
        }
        other => panic!("its programs, not {other:?}"),
    }
}

/// **A chat listed on one runner is not taken back over a link that reaches another** (#10915):
/// it is looked for again on its own runner, and shows its screen.
#[test]
fn a_chat_listed_before_its_link_moved_is_taken_back_on_its_own_runner() {
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let chat = started(&restarted(&pool, &pool.connection, &root)).expect("it starts");
    let window = pool.window_restarts(&runtime);
    let sessions = restarted(&pool, &window, &root);
    until("the chat is found", || sessions.left_running_in(chat, None));
    pool.follows();
    the_host_lets_the_link_go(&window, &root);

    assert!(
        sessions.reattach(chat, &|_| {}).is_err(),
        "not over a link to the pool's runner now"
    );
    until("it is found on its own runner", || {
        sessions.left_running_in(chat, None)
    });
    assert_eq!(sessions.reattach(chat, &|_| {}), Ok(chat));
    assert_eq!(shown(&sessions, chat), Ok(()));
}

/// **A pool's status counts the links its chats run over** (#10915): the window's host keeps
/// them, so the window's own kept links never hold one.
#[test]
fn a_pool_a_chat_runs_on_is_linked_in_its_status_until_the_link_is_down() {
    use purlis_core::poolstatus::State;
    let runtime = a_runtime();
    let pool = Pool::on(&runtime);
    let (_dir, root) = a_project();
    let kept = crate::poolstatus::Kept::default();
    kept.with_the_chats_links_of(&pool.connection);
    let state = || kept.standing("builds").expect("a pool's name").state;
    assert_eq!(state(), State::NotLinked);

    let sessions = restarted(&pool, &pool.connection, &root);
    started(&sessions).expect("it starts");
    assert_eq!(state(), State::Linked);

    // Another project's link is up all the while: the chats on this one hear nothing.
    let (_other_dir, other) = a_project();
    started(&restarted(&pool, &pool.connection, &other)).expect("it starts");
    let link = the_link_to_builds(&pool, &root);
    link.shared.runner_down.store(true, Ordering::SeqCst);
    assert_eq!(state(), State::Unreachable);
    link.shared.runner_gave_up.store(true, Ordering::SeqCst);
    assert_eq!(state(), State::Refused, "it tries no more");

    the_host_lets_the_link_go(&pool.connection, &root);
    assert_eq!(state(), State::Linked, "the other project's");
    the_host_lets_the_link_go(&pool.connection, &other);
    assert_eq!(state(), State::NotLinked);
}
