// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The session host the window starts, and is the first client of (ADR 0068 §1, #1997).
//!
//! **The window's own binary runs the host.** The app starts itself again with
//! [`purlis_host::SERVE_FOR_THE_WINDOW`] (`main.rs` answers it before anything of the app
//! starts), so the host is the same program, with the same Keychain identity, and nothing
//! prompts (ADR 0068 §1, amended 2026-10-14). One host serves every project open in the window.
//!
//! **It outlives a window that crashes, for the grace period** (ADR 0068 §2, #2006). A quit
//! says so to the host (`quit`), which ends every chat as a quit and stops
//! ([`SessionHost::end`]). A window that goes without a word crashed or was killed: the host
//! keeps its chats for ten minutes, and the next window that starts finds it serving and
//! reattaches to it, rather than starting another ([`ANOTHER_SERVES`]). The host runs in a
//! process group of its own, so a signal to the window's group (an interrupt typed in the
//! terminal purlis was started from) does not end it with the window.
//!
//! **The window supervises it** (ADR 0068 §3, #2007): a host that ends without the window
//! asking, or whose link to the window ends, is started again, until three such ends within
//! five minutes trip the breaker ([`breaker`]); then the window says the host is failing, with
//! its last lines and Try again (`crate::hostfailing`). Every chat the host ran ends with it and
//! comes back as failed or hibernated with Resume (`crate::hostlost`), and the new host settles
//! what the last one left from its host record (the core's
//! [`purlis_core::hookchannel::EventLog`], #2494).
//!
//! **While something keeps the host running, the service manager supervises it** (FD-17, #655;
//! [`managed`]): a trigger or a paired device makes the host a login item, a launchd agent or a
//! systemd user unit starts it and starts it again, and the window connects to that host rather
//! than starting one of its own. The window's breaker then counts for launchd, which keeps no
//! limit of its own, and systemd's own limit is read from its unit; either raises the same
//! Notice. The login items are installed as Quit goes to the background, and removed once a
//! quit finds nothing keeping the host ([`SessionHost::keep_login_items`],
//! [`SessionHost::forget_login_items`]).
//!
//! **Its folder is made first, the host is started off the first paint.** The socket's folder
//! is made this user's alone on the window's own start, before any chat can start, so every
//! chat's sandbox denies a folder that is there; the host then starts on a thread of its own,
//! and nothing the window draws waits for it. Once it says it is ready, the window connects as `local-ui` with the
//! credential the host minted, and holds the link.
//!
//! **It may be of another build** (#10478): an update can leave a window beside a host that an
//! earlier one started. Each says its build as they link. The window asks a host of another build
//! that it did not start, once, to make way for one of its own, which the host does only where
//! nothing is in it; otherwise the window goes on with it, by the protocol version they agreed on,
//! and says so in a Notice ([`crate::hostfailing::AnotherBuild`]). It never ends a chat for it.
//!
//! **Every chat runs in it** (#1998, #2005, `crate::hostedsessions`): each project root's chats
//! run over a link of its own, opened as the window's is (#2178), and with no host of the
//! window's own, those chats are refused with the reason ([`Connection`]). The host takes every process below the window as inside a chat and refuses it a
//! person's scope (`purlis_host::Window`). What this host says goes to the window's log.
//!
//! **While chats run in it, it writes the event log** (#2003): the core's
//! [`purlis_core::hookchannel::EventLog`], which `purlis serve` keeps too (#2494). It opens the
//! log as it first holds a project, which only a window running its chats here asks, records each
//! line its hook channels hear with what the window's hearing made of it, drains their spools,
//! writes what the window decided, and keeps what each program's end leaves, window or no window.
//! The window then opens no log at all.

use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use purlis_session_protocol::auth::{Credential, Scope};
use purlis_session_protocol::version::{Build, Speaks};
use purlis_session_protocol::{link, session};

use crate::hostedsessions::{Connection, HostLink};

/// How long the window waits for its host to say it is ready.
const READY_WITHIN: Duration = Duration::from_secs(20);

/// How long a quit waits for the host to end once its standard input is closed, before it is
/// killed.
const ENDS_WITHIN: Duration = Duration::from_secs(2);

/// How long a quit waits for the host to say every chat has ended: the host gives its programs
/// five seconds together (`purlis_host::ENDS_WITHIN`).
const QUITS_WITHIN: Duration = Duration::from_secs(7);

/// How long the window waits for a host of another build to say whether it makes way (#10478):
/// one that says nothing in time is gone on with.
const MAKES_WAY_WITHIN: Duration = Duration::from_secs(2);

/// How long the window waits for a host that makes way to be gone, its process ended (#10478):
/// it has nothing left to end, so this is only ever a host that is stuck.
const GONE_WITHIN: Duration = Duration::from_secs(10);

/// The exit code a host gives when another host of this user already serves on this device
/// (`purlis_host::HostError::AlreadyServing`).
const ANOTHER_SERVES: i32 = 3;

/// Where this user's session host listens and keeps its credentials on this device: the place
/// the window's host takes and `purlis serve` takes, so each finds the other.
pub fn place() -> Option<purlis_host::Place> {
    let config = purlis_core::machine::config_root()?;
    Some(purlis_host::Place::at(
        purlis_core::hostsocket::here(),
        purlis_core::machine::charterd(&config),
    ))
}

/// The command that starts `binary`, the window's own, as its session host: the host's
/// standard input is the window's to hold, and what it says is read for the window's log. It
/// runs in a process group of its own, so it outlives a window that crashes (#2006).
pub fn command(binary: &Path) -> Command {
    use std::os::unix::process::CommandExt as _;
    let mut command = Command::new(binary);
    command
        .arg(purlis_host::SERVE_FOR_THE_WINDOW)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .process_group(0);
    command
}

/// What the window does with a host it started that did not become ready, by its exit.
#[derive(Debug, PartialEq, Eq)]
pub enum NotReady {
    /// Another host of this user serves on this device: one a window that crashed left, within
    /// its grace period. This window reattaches to it (#2006).
    AnotherServes,
    /// There is no host, for this reason.
    Gone(&'static str),
}

/// What a host that did not become ready said by its exit.
pub fn not_ready(code: Option<i32>) -> NotReady {
    match code {
        Some(ANOTHER_SERVES) => NotReady::AnotherServes,
        _ => NotReady::Gone("the session host ended before it was ready"),
    }
}

/// **How the window's host composes each start** (#2174, #2171): the window's launch by its
/// words, or, for a start with no launch, the launch the window would compose, from the
/// project's own files, with what this app ships ([`purlis_core::hoststart::spec`]).
pub struct Composes(pub purlis_core::hoststart::Kit);

impl Composes {
    /// With what this app ships, found as the host starts: its `purlis`, its bundled plugin and
    /// the git hooks the window wrote at its launch.
    pub fn shipped() -> Composes {
        let binary = crate::charter_binary();
        let plugin = crate::bundled_plugin_here();
        Composes(purlis_core::hoststart::Kit::found(binary, plugin))
    }

    /// With what a test's build ships ([`crate::Shipped::default`]): a stand-in `purlis` and an
    /// empty plugin, and, as every host the person runs has, a folder for a chat's settings too
    /// long for its command line, such as a Claude Code chat's on Linux.
    #[cfg(test)]
    pub fn as_the_tests_ship() -> Composes {
        static SETTINGS: std::sync::OnceLock<tempfile::TempDir> = std::sync::OnceLock::new();
        let settings = SETTINGS.get_or_init(|| {
            // Beside this test's own program, as the app's data folder is: outside every plane
            // and every temp folder a sandboxed chat writes.
            let beside = std::env::current_exe()
                .ok()
                .and_then(|exe| exe.parent().map(std::path::Path::to_path_buf))
                .expect("this test's own folder");
            tempfile::tempdir_in(beside).expect("a folder for chats' settings")
        });
        let shipped = crate::Shipped::default();
        Composes(purlis_core::hoststart::Kit {
            binary: shipped.binary,
            plugin: shipped.plugin,
            git_hooks: shipped.git_hooks,
            skill_sets: None,
            chat_settings: Some(settings.path().join("chat-settings")),
            read_here: None,
        })
    }
}

impl purlis_host::Compose for Composes {
    fn compose(
        &self,
        starting: &purlis_host::ToCompose<'_>,
    ) -> Result<purlis_core::session::Spec, String> {
        let beside = starting.beside;
        purlis_core::hoststart::spec(
            &purlis_core::hoststart::Starting {
                root: starting.project_path,
                number: starting.number,
                start: starting.start,
                reporting: starting.reporting,
                prompt_key: starting.prompt_key,
                started_by: starting.started_by.word(),
            },
            starting.size,
            &self.0,
            &(
                |plan: &session::ConfinePlan| beside.confine(plan),
                |entry| beside.record(entry),
                // A chat's router extension, asked at its start with this program's own
                // executor (SK-15b).
                std::sync::Arc::new(
                    purlis_core::skills::router::OnThisMachine::with_this_programs(
                        starting.project_path,
                    ),
                ) as std::sync::Arc<dyn purlis_core::skills::router::AskRouter>,
                // The chat's confinement as it is now, which its tool's runs here are held to
                // (#3407).
                |confinement: &str| beside.reach_of(confinement),
                // The skills it was armed with, which the host answers its start and a window
                // that takes it back with (#4218).
                |skills| beside.armed(skills),
                // The skills its persona names that it starts without here, which the host
                // answers its start with (#2977).
                |not| beside.not_there(not),
            ),
        )
    }

    /// How the run of `spec` is sandboxed, read by the core from what is started (#2636).
    fn sandbox_of(
        &self,
        spec: &purlis_core::session::Spec,
        confined: bool,
    ) -> purlis_host::protocol::session::RunSandbox {
        purlis_core::sandbox::ran::applied_to(
            &spec.program,
            &spec.args,
            confined,
            purlis_core::sandbox::Os::this(),
        )
    }
}

/// **What hears each held project's hooks in the window's session host** (#2000): the core's
/// hook channels ([`purlis_core::hookchannel::HookChannels`]), which `purlis serve` hears with
/// too (#2447), recording in the event log this host keeps
/// ([`purlis_core::hookchannel::EventLog`]), each chat's spool looked at as the window's own
/// hearing looks at it.
pub fn hook_channels(
    log: &purlis_core::hookchannel::EventLog,
) -> purlis_core::hookchannel::HookChannels {
    purlis_core::hookchannel::HookChannels::keeping(log.clone())
        .looking_at_spools_after(crate::hooks::A_SPOOL_IS_LOOKED_AT_AFTER)
}

/// The window's session host, while it runs, and its supervisor (#2007).
#[derive(Default)]
pub struct SessionHost {
    held: Arc<Mutex<Option<Held>>>,
    /// The link to it, for the chats that run in it.
    connection: Arc<Connection>,
    supervision: Arc<Supervision>,
    /// This platform's service manager, where there is one (FD-17): what runs the host while
    /// something keeps it running, and what removes its login items once nothing does.
    manager: Mutex<Option<Arc<dyn purlis_core::loginitem::Manager>>>,
    /// Whether the manager runs the host this launch, rather than the window.
    managed: Arc<std::sync::atomic::AtomicBool>,
}

struct Held {
    child: Child,
    /// The host's standard input: closing it tells the host this window has gone.
    stdin: Option<ChildStdin>,
}

/// **The window supervises its host** (ADR 0068 §3, #2007): no service manager may be used
/// for a host that is not a login item, so the window is the one that starts it again; for one
/// that is, the window watches the manager's ([`managed`]). What the supervisor shares with the
/// window's other threads.
#[derive(Default)]
struct Supervision {
    /// This window's build, which it says to the host (#10478).
    own: Own,
    /// The window asked a host of another build to make way: once a launch, so a host that comes
    /// back of another build again is gone on with, never asked in a loop.
    asked_to_make_way: std::sync::atomic::AtomicBool,
    /// A host is making way, or has: its link's end is no unexpected one.
    making_way: std::sync::atomic::AtomicBool,
    /// The process of the host asked to make way, where the system says one: the next host is
    /// started once it has ended.
    process_making_way: Mutex<Option<u32>>,
    /// The window is ending its host: nothing starts it again.
    ending: std::sync::atomic::AtomicBool,
    /// What wakes the supervisor.
    woken: Mutex<Woken>,
    changed: std::sync::Condvar,
    breaker: Mutex<breaker::Breaker>,
    /// The last lines the host wrote to its log, oldest first.
    said: Mutex<std::collections::VecDeque<String>>,
    /// What the window says while the breaker holds the host stopped.
    failing: Arc<crate::hostfailing::HostFailing>,
}

/// This window's build: the one this binary is, or a test's.
struct Own(Build);

impl Default for Own {
    fn default() -> Own {
        Own(crate::ownbuild::here())
    }
}

/// Who started the host the window links to.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StartedBy {
    /// This window, from the binary on disk now: another start would give the same build.
    ThisWindow,
    /// A window before this one, or the service manager.
    Another,
}

#[derive(Default)]
struct Woken {
    /// The window's link to the host ended without the window ending it.
    link_lost: bool,
    /// The person pressed Try again.
    try_again: bool,
}

/// How many of the host's last lines the window keeps, to say them when it is failing.
const LINES_KEPT: usize = 20;

/// How often the supervisor looks at its host when nothing wakes it.
const LOOK_EVERY: Duration = Duration::from_millis(100);

impl Supervision {
    fn ending(&self) -> bool {
        self.ending.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// The window is ending its host: nothing starts it again, and the supervisor is woken.
    fn end_now(&self) {
        self.ending.store(true, std::sync::atomic::Ordering::SeqCst);
        self.wake(|_| {});
    }

    fn wake(&self, how: impl FnOnce(&mut Woken)) {
        how(&mut self.woken.lock().unwrap_or_else(PoisonError::into_inner));
        self.changed.notify_all();
    }

    /// Every version the window speaks, said by its build.
    fn speaks(&self) -> Speaks {
        session::speaks().of_build(self.own.0.clone())
    }

    /// Whether the host whose link just ended made way for one of this window's build: read once.
    fn take_made_way(&self) -> bool {
        self.making_way
            .swap(false, std::sync::atomic::Ordering::SeqCst)
    }

    /// The link ended: a host the window cannot speak to is ended, and started again.
    fn link_lost(&self) {
        self.wake(|woken| woken.link_lost = true);
    }

    fn heard(&self, line: &str) {
        let mut said = self.said.lock().unwrap_or_else(PoisonError::into_inner);
        if said.len() == LINES_KEPT {
            said.pop_front();
        }
        said.push_back(line.to_owned());
    }

    /// Waits up to [`LOOK_EVERY`] for something to wake it, and answers what did.
    fn rest(&self) -> Woken {
        let woken = self.woken.lock().unwrap_or_else(PoisonError::into_inner);
        let (mut woken, _) = self
            .changed
            .wait_timeout_while(woken, LOOK_EVERY, |woken| {
                !woken.link_lost && !woken.try_again && !self.ending()
            })
            .unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *woken)
    }
}

impl SessionHost {
    /// A window of `build`, as a test has two builds meet without building two (#10478).
    #[cfg(test)]
    fn of_build(build: Build) -> SessionHost {
        SessionHost {
            supervision: Arc::new(Supervision {
                own: Own(build),
                ..Supervision::default()
            }),
            ..SessionHost::default()
        }
    }

    /// Makes the host's socket folder this user's alone now, on the calling thread, so that
    /// every chat's sandbox, compiled from here on, denies a folder that is there; then starts
    /// the host on a thread of its own and connects to it once it is ready, and supervises it
    /// from there. Nothing waits for the host; what goes wrong is said in the log.
    pub fn start(&self) {
        let Some(place) = place() else {
            let why = "there is no home folder to keep its credentials in";
            tracing::warn!("purlis: no session host: {why}");
            self.connection.gone(why);
            return;
        };
        // Each project's link names the window by the name it keeps for it (#2623).
        if let Some(config) = purlis_core::machine::config_root() {
            self.connection.naming_in(config.clone());
            // Where a runner a chat ran on without the sandbox is kept as one (D-2050-27).
            self.connection.runners_in(config);
        }
        if self.managed.load(std::sync::atomic::Ordering::SeqCst)
            && let Some(manager) = self.manager()
        {
            self.start_managed_at(
                place,
                manager,
                managed::log_here(),
                READY_WITHIN,
                own_binary,
            );
            return;
        }
        self.start_at(place, own_binary);
    }

    /// **The service manager this platform has**, for the host's login items (FD-17); and, with
    /// `runs_it`, the manager runs the host this launch: something keeps it running
    /// (`purlis_core::loginitem::supervisor`). Said before [`Self::start`].
    pub fn with_manager(&self, manager: Arc<dyn purlis_core::loginitem::Manager>, runs_it: bool) {
        *self.manager.lock().unwrap_or_else(PoisonError::into_inner) = Some(manager);
        self.managed
            .store(runs_it, std::sync::atomic::Ordering::SeqCst);
    }

    fn manager(&self) -> Option<Arc<dyn purlis_core::loginitem::Manager>> {
        self.manager
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether the service manager runs the host this launch (FD-17).
    #[cfg(test)]
    pub fn is_managed(&self) -> bool {
        self.managed.load(std::sync::atomic::Ordering::SeqCst)
    }

    /// **Installs the host's login items** (FD-17): something keeps the host running, so the
    /// manager starts it at the next login, and the app in the background with it. A host the
    /// window runs this launch goes on as it is; the manager's, finding it serving, has nothing
    /// to do. Where there is no manager, nothing is installed and the host ends with the app.
    pub fn keep_login_items(&self) {
        if let Some(manager) = self.manager()
            && let Err(why) = manager.install()
        {
            tracing::warn!("purlis: the session host's login items were not installed: {why}");
        }
    }

    /// **Removes the host's login items** (FD-17): nothing keeps the host running any more, so
    /// it ends with the app, as before. Said once the host has quit.
    pub fn forget_login_items(&self) {
        if let Some(manager) = self.manager()
            && let Err(why) = manager.remove()
        {
            tracing::warn!("purlis: the session host's login items were not removed: {why}");
        }
    }

    /// [`SessionHost::start`], the host run by `manager` and serving at `place`, with what it
    /// says written to `log` where the manager writes it (FD-17, [`managed`]). Where the manager
    /// cannot run it, the window does, started by `starts` as [`Self::start_at`] starts it, and
    /// says why.
    pub(crate) fn start_managed_at(
        &self,
        place: purlis_host::Place,
        manager: Arc<dyn purlis_core::loginitem::Manager>,
        log: Option<PathBuf>,
        answers_within: Duration,
        starts: impl Fn() -> Result<Command, String> + Send + Sync + 'static,
    ) {
        *self.manager.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::clone(&manager));
        self.managed
            .store(true, std::sync::atomic::Ordering::SeqCst);
        if let Err(why) = purlis_core::hostsocket::make_the_folder(&place.socket) {
            let why = format!(
                "its folder {} could not be made this user's alone: {why}",
                place.socket.parent().unwrap_or(&place.socket).display()
            );
            tracing::warn!("purlis: no session host: {why}");
            self.connection.gone(why);
            return;
        }
        let try_again = Arc::clone(&self.supervision);
        self.supervision.failing.tried_again_by(Arc::new(move || {
            try_again.wake(|woken| woken.try_again = true)
        }));
        let connection = Arc::clone(&self.connection);
        let supervision = Arc::clone(&self.supervision);
        let held = Arc::clone(&self.held);
        let managed = Arc::clone(&self.managed);
        let spawned = std::thread::Builder::new()
            .name("session host".into())
            .spawn({
                let connection = Arc::clone(&connection);
                move || {
                    let supervised = managed::supervise(
                        &place,
                        &manager,
                        log.as_deref(),
                        answers_within,
                        &connection,
                        &supervision,
                    );
                    if let managed::Supervised::NotByTheManager(why) = supervised {
                        // The window runs it as before, and says why it is not in the
                        // background; the host does not start at the next login.
                        managed.store(false, std::sync::atomic::Ordering::SeqCst);
                        supervision.failing.not_run_in_the_background(why);
                        supervise(&held, &place, &starts, &connection, &supervision);
                    }
                }
            });
        if let Err(why) = spawned {
            tracing::warn!("purlis: the session host was not started: {why}");
            connection.gone(format!("it was not started: {why}"));
        }
    }

    /// [`SessionHost::start`], the host serving at `place` and started, each time, by the
    /// command `starts` gives, on the host's own thread: the window's own binary as [`command`]
    /// makes it, or, for the behaviour suite, that binary in an environment of the test's
    /// (#2170).
    pub(crate) fn start_at(
        &self,
        place: purlis_host::Place,
        starts: impl Fn() -> Result<Command, String> + Send + Sync + 'static,
    ) {
        let connection = &self.connection;
        if let Err(why) = purlis_core::hostsocket::make_the_folder(&place.socket) {
            let why = format!(
                "its folder {} could not be made this user's alone: {why}",
                place.socket.parent().unwrap_or(&place.socket).display()
            );
            tracing::warn!("purlis: no session host: {why}");
            connection.gone(why);
            return;
        }
        let held = Arc::clone(&self.held);
        let connection = Arc::clone(connection);
        let supervision = Arc::clone(&self.supervision);
        let try_again = Arc::clone(&self.supervision);
        self.supervision.failing.tried_again_by(Arc::new(move || {
            try_again.wake(|woken| woken.try_again = true)
        }));
        let spawned = std::thread::Builder::new()
            .name("session host".into())
            .spawn({
                let connection = Arc::clone(&connection);
                move || supervise(&held, &place, &starts, &connection, &supervision)
            });
        if let Err(why) = spawned {
            tracing::warn!("purlis: the session host was not started: {why}");
            connection.gone(format!("it was not started: {why}"));
        }
    }

    /// The link to the host, for the chats that run in it: ready once the host is, or gone with
    /// the reason there is none.
    pub fn connection(&self) -> Arc<Connection> {
        Arc::clone(&self.connection)
    }

    /// What kills the host running now outright, as a crash or `kill -9` ends it, leaving the
    /// window to see it go: the behaviour suite's crash test (#2007).
    #[cfg(test)]
    pub(crate) fn killer(&self) -> Arc<dyn Fn() + Send + Sync> {
        let held = Arc::clone(&self.held);
        Arc::new(move || {
            if let Some(host) = held.lock().unwrap_or_else(PoisonError::into_inner).as_mut() {
                let _ = host.child.kill();
            }
        })
    }

    /// What the window says while the host is failing, and its Try again (#2007).
    pub fn failing(&self) -> Arc<crate::hostfailing::HostFailing> {
        Arc::clone(&self.supervision.failing)
    }

    /// Ends the host at the app's quit: nothing starts it again, and it is told the window
    /// quits, so it ends every chat as a quit and stops, waiting at most [`QUITS_WITHIN`] for its
    /// answer (#2006). Then, for a host this window started, its standard input is closed, it is
    /// given [`ENDS_WITHIN`] to go, and is killed if it has not. A host this window reattached to
    /// that does not answer ends its chats when its grace period passes, as after a crash (ADR
    /// 0068 §2).
    pub fn end(&self) {
        self.supervision.end_now();
        let quit = self
            .connection
            .wait(Duration::ZERO)
            .and_then(|link| link.quit_within(QUITS_WITHIN));
        if let Err(why) = quit {
            tracing::warn!("purlis: the session host did not answer the quit: {why}");
            // A host its service manager runs is stopped by the manager instead, so no chat
            // outlives the quit (FD-17).
            if self.managed.load(std::sync::atomic::Ordering::SeqCst)
                && let Some(manager) = self.manager()
                && let Err(why) = manager.hold()
            {
                tracing::warn!("purlis: the service manager was not told to stop the host: {why}");
            }
        }
        end_held(&self.held);
    }

    /// What ends the host from elsewhere: a quit that the host did not answer in time ends it
    /// before the save at quit (#2002). The host is told the window quits, without waiting,
    /// so it ends every chat as a quit; then a host this window started is ended as
    /// [`Self::end`] ends it. Ending it twice ends it once.
    pub fn ender(&self) -> Arc<dyn Fn() + Send + Sync> {
        let held = Arc::clone(&self.held);
        let supervision = Arc::clone(&self.supervision);
        let connection = Arc::clone(&self.connection);
        Arc::new(move || {
            supervision.end_now();
            if let Ok(link) = connection.wait(Duration::ZERO) {
                link.send(purlis_session_protocol::session::Command::Quit);
            }
            end_held(&held);
        })
    }
}

/// Ends the host `held` holds, if it still does: closes its standard input, waits
/// [`ENDS_WITHIN`] for it to go, and kills it if it has not.
fn end_held(held: &Mutex<Option<Held>>) {
    let Some(held) = held.lock().unwrap_or_else(|e| e.into_inner()).take() else {
        return;
    };
    end_one(held);
}

/// Ends `held`'s host: closes its standard input, waits [`ENDS_WITHIN`] for it to go, and kills
/// it if it has not.
fn end_one(mut held: Held) {
    drop(held.stdin.take());
    let deadline = Instant::now() + ENDS_WITHIN;
    while Instant::now() < deadline {
        if matches!(held.child.try_wait(), Ok(Some(_))) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let _ = held.child.kill();
    let _ = held.child.wait();
}

/// How a start of the host went.
enum Started {
    /// It serves, and the window connects to it.
    Serving,
    /// Another host of this user already serves: this window reattached to it (#2006).
    AnotherServes,
    /// It did not start, or ended before it was ready.
    Failed,
}

/// **The supervisor** (ADR 0068 §3, #2007), on the host's own thread: starts the host, and
/// after each unexpected exit starts it again, until its breaker trips; then says the host is
/// failing and waits for the person's Try again. Nothing starts it once the window ends it.
///
/// An unexpected exit is any end the window did not ask for: the host crashed or was killed, it
/// ended before it was ready, or the window's link to it ended, after which the host is ended
/// first. Each chat that ran in it has ended with it (`crate::hostedsessions::HostLink`), and the
/// next host settles what the last one left from its host record.
fn supervise(
    held: &Mutex<Option<Held>>,
    place: &purlis_host::Place,
    starts: &(dyn Fn() -> Result<Command, String> + Send + Sync),
    connection: &Arc<Connection>,
    supervision: &Arc<Supervision>,
) {
    loop {
        if supervision.ending() {
            return;
        }
        match start_here(held, place, starts, connection, supervision) {
            // A host a window that went left serving, which this window reattached to (#2006):
            // it is not this window's to end, so its end is its link's; once that ends, a host
            // is started again, which finds that one gone or reattaches to it again.
            Started::AnotherServes => {
                if !wait_for_its_link_to_end(supervision) {
                    return;
                }
            }
            Started::Serving => wait_for_an_unexpected_end(held, supervision),
            Started::Failed => {}
        }
        if supervision.ending() {
            return;
        }
        // Every start from here waits for the next host, as the first waited for the first.
        connection.restarting();
        if supervision.take_made_way() {
            wait_for_it_to_go(place, supervision);
            continue;
        }
        let after = supervision
            .breaker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .exited(Instant::now());
        if after == breaker::After::StartAgain {
            tracing::warn!("purlis: the session host ended unexpectedly; starting it again");
            continue;
        }
        let said: Vec<String> = supervision
            .said
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .cloned()
            .collect();
        say_it_is_failing(
            connection,
            supervision,
            said,
            crate::hostfailing::StoppedBy::Purlis,
        );
        if !wait_to_try_again(supervision) {
            return;
        }
        tried_again(connection, supervision);
    }
}

/// A breaker tripped, purlis's or the system's (`stopped_by`): no chat starts, and the window
/// says the host is failing, with `said`, the last lines it wrote to its log.
fn say_it_is_failing(
    connection: &Connection,
    supervision: &Supervision,
    said: Vec<String>,
    stopped_by: crate::hostfailing::StoppedBy,
) {
    let who = match stopped_by {
        crate::hostfailing::StoppedBy::Purlis => "purlis",
        crate::hostfailing::StoppedBy::System => "your system",
    };
    let why = format!(
        "it ended unexpectedly {} times within {} minutes, so {who} stopped starting it again",
        breaker::EXITS,
        breaker::WITHIN.as_secs() / 60
    );
    tracing::warn!("purlis: the session host is failing: {why}");
    connection.gone(why);
    supervision.failing.failing(crate::hostfailing::Failing {
        exits: u32::try_from(breaker::EXITS).unwrap_or(u32::MAX),
        within_minutes: u32::try_from(breaker::WITHIN.as_secs() / 60).unwrap_or(u32::MAX),
        said,
        stopped_by,
    });
}

/// The window's own binary, started as its session host ([`command`]).
fn own_binary() -> Result<Command, String> {
    std::env::current_exe()
        .map(|binary| command(&binary))
        .map_err(|why| format!("this program's path is unknown: {why}"))
}

/// Waits for the person's Try again: whether they pressed it, or the window is ending.
fn wait_to_try_again(supervision: &Supervision) -> bool {
    loop {
        let woken = supervision.rest();
        if supervision.ending() {
            return false;
        }
        if woken.try_again {
            return true;
        }
    }
}

/// The host is tried again: the count starts over, and the Notice goes.
fn tried_again(connection: &Connection, supervision: &Supervision) {
    tracing::info!("purlis: the session host is tried again");
    supervision
        .breaker
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .reset();
    supervision.failing.not_failing();
    connection.restarting();
}

/// Waits until the link to a host this window reattached to ends (#2006): whether the window
/// is still to supervise one, or is ending it.
fn wait_for_its_link_to_end(supervision: &Supervision) -> bool {
    loop {
        let woken = supervision.rest();
        if supervision.ending() {
            return false;
        }
        if woken.link_lost {
            return true;
        }
    }
}

/// Waits for a host that made way to be gone, at most [`GONE_WITHIN`] (#10478): it stops answering
/// at `place`, and its process ends. Its service manager starts none while the last one's still
/// runs, and a host started here would find its lock held.
fn wait_for_it_to_go(place: &purlis_host::Place, supervision: &Supervision) {
    let process = supervision
        .process_making_way
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take();
    let here =
        || purlis_host::answers(&place.socket) || process.is_some_and(purlis_core::process::alive);
    let deadline = Instant::now() + GONE_WITHIN;
    while here() && !supervision.ending() && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// The process serving at `socket`, as the system says: none where it does not, or where it is
/// this one, as a test's host is.
async fn process_at(socket: &Path) -> Option<u32> {
    let stream = tokio::net::UnixStream::connect(socket).await.ok()?;
    let process = u32::try_from(stream.peer_cred().ok()?.pid()?).ok()?;
    (process != std::process::id()).then_some(process)
}

/// Returns once the host has ended without the window ending it, or the window is ending it.
/// A host whose link to the window ended is ended here first: the window cannot speak to it.
fn wait_for_an_unexpected_end(held: &Mutex<Option<Held>>, supervision: &Supervision) {
    loop {
        let woken = supervision.rest();
        // The window is ending its host: whatever is held here is ended now, even one the
        // window's own end found nothing of.
        if supervision.ending() {
            end_held(held);
            return;
        }
        let mut held = held.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(host) = held.as_mut() else {
            // The window took it to end it.
            return;
        };
        match host.child.try_wait() {
            Ok(Some(status)) => {
                tracing::warn!("purlis: the session host ended ({status})");
                *held = None;
                return;
            }
            Ok(None) if woken.link_lost && !supervision.ending() => {
                tracing::warn!(
                    "purlis: the window's link to the session host ended while it ran; it is \
                     ended, to be started again"
                );
                let _ = host.child.kill();
            }
            Ok(None) => {}
            Err(why) => {
                tracing::warn!("purlis: the session host could not be waited for: {why}");
                let _ = host.child.kill();
            }
        }
    }
}

/// Starts the host with the command `starts` gives and connects to it, on the calling thread.
fn start_here(
    held: &Mutex<Option<Held>>,
    place: &purlis_host::Place,
    starts: &(dyn Fn() -> Result<Command, String> + Send + Sync),
    connection: &Arc<Connection>,
    supervision: &Arc<Supervision>,
) -> Started {
    let mut command = match starts() {
        Ok(command) => command,
        Err(why) => {
            tracing::warn!("purlis: no session host: {why}");
            connection.gone(why);
            return Started::Failed;
        }
    };
    let mut child = match purlis_core::forklock::spawn(&mut command) {
        Ok(child) => child,
        Err(why) => {
            tracing::warn!("purlis: the session host did not start: {why}");
            connection.gone(format!("it did not start: {why}"));
            return Started::Failed;
        }
    };
    if let Some(said) = child.stderr.take() {
        log_what_it_says(said, Arc::clone(supervision));
    }
    let stdout = child.stdout.take();
    let stdin = child.stdin.take();
    let pid = child.id();
    {
        // Held under the same lock the window's end takes it by: a window that began ending
        // while this host was starting found nothing to end, so the host is ended here.
        let mut holding = held.lock().unwrap_or_else(|e| e.into_inner());
        if supervision.ending() {
            drop(holding);
            end_one(Held { child, stdin });
            return Started::Failed;
        }
        *holding = Some(Held { child, stdin });
    }

    if !stdout.is_some_and(said_ready) {
        let code = wait_for_its_end(held, Instant::now() + ENDS_WITHIN);
        match not_ready(code) {
            // The host a window that went without a quit left serving: this window reattaches
            // to it, and every chat it kept is put back where it is (#2006). It is not started
            // again: it serves.
            NotReady::AnotherServes => {
                tracing::info!(
                    "purlis: a session host already serves at {}; this window reattaches to it",
                    place.socket.display()
                );
                connect(
                    place.socket.clone(),
                    place.credentials.clone(),
                    Arc::clone(connection),
                    Arc::clone(supervision),
                    StartedBy::Another,
                );
                return Started::AnotherServes;
            }
            NotReady::Gone(why) => {
                tracing::warn!("purlis: {why} (process {pid})");
                connection.gone(why);
            }
        }
        // One that never said it was ready and still runs is ended: it is started again.
        if let Some(mut host) = held.lock().unwrap_or_else(|e| e.into_inner()).take() {
            let _ = host.child.kill();
            let _ = host.child.wait();
        }
        return Started::Failed;
    }
    tracing::info!(
        "purlis: the session host serves at {}",
        place.socket.display()
    );
    connect(
        place.socket.clone(),
        place.credentials.clone(),
        Arc::clone(connection),
        Arc::clone(supervision),
        StartedBy::ThisWindow,
    );
    Started::Serving
}

/// The host's exit code, once it has ended by `deadline`.
fn wait_for_its_end(held: &Mutex<Option<Held>>, deadline: Instant) -> Option<i32> {
    while Instant::now() < deadline {
        let mut held = held.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(Ok(Some(status))) = held.as_mut().map(|held| held.child.try_wait()) {
            *held = None;
            return status.code();
        }
        drop(held);
        std::thread::sleep(Duration::from_millis(20));
    }
    None
}

/// Whether the host's first line says it is ready, within [`READY_WITHIN`]. A host that ends
/// first, or says anything else, is not.
fn said_ready(stdout: std::process::ChildStdout) -> bool {
    let (told, heard) = std::sync::mpsc::channel();
    let reading = std::thread::Builder::new()
        .name("session host ready".into())
        .spawn(move || {
            let mut line = String::new();
            let read = BufReader::new(stdout).read_line(&mut line);
            let _ = told.send(read.is_ok() && line.trim_end() == purlis_host::READY);
        });
    reading.is_ok() && heard.recv_timeout(READY_WITHIN).unwrap_or(false)
}

/// Each line the host says on its standard error, into the window's log, the last of them kept
/// to say when the host is failing.
fn log_what_it_says(said: std::process::ChildStderr, supervision: Arc<Supervision>) {
    let _ = std::thread::Builder::new()
        .name("session host log".into())
        .spawn(move || {
            for line in BufReader::new(said).lines().map_while(Result::ok) {
                tracing::info!("{line}");
                supervision.heard(&line);
            }
        });
}

/// Connect to the host as `local-ui`, the window's scope, and hold the link for as long as the
/// window runs: the chats that run in the host go over it, and over one more link for each
/// project root the window holds there, opened the same way ([`HostLink`], #2178). A link that
/// cannot be made, or a window's link that ends, wakes the supervisor (#2007). A host of another
/// build is asked to make way first ([`makes_way`]).
fn connect(
    socket: PathBuf,
    credentials: PathBuf,
    connection: Arc<Connection>,
    supervision: Arc<Supervision>,
    started_by: StartedBy,
) {
    tauri::async_runtime::spawn(async move {
        let lost = |why: String| {
            tracing::warn!("purlis: {why}");
            connection.gone(why);
            supervision.link_lost();
        };
        let credential = match Credential::read(&credentials, Scope::LocalUi) {
            Ok(credential) => credential,
            Err(why) => return lost(format!("its credential could not be read: {why}")),
        };
        let (it_ended, has_ended) = tokio::sync::oneshot::channel();
        let ended = {
            let connection = Arc::clone(&connection);
            let supervision = Arc::clone(&supervision);
            move || {
                let _ = it_ended.send(());
                if supervision.ending() {
                    tracing::info!("purlis: the link to the session host ended");
                    connection.gone("the link to it ended");
                    return;
                }
                if supervision
                    .making_way
                    .load(std::sync::atomic::Ordering::SeqCst)
                {
                    tracing::info!("purlis: the session host of another build made way");
                } else {
                    tracing::warn!("purlis: the link to the session host ended unexpectedly");
                }
                connection.restarting();
                supervision.link_lost();
            }
        };
        let runtime = tokio::runtime::Handle::current();
        let speaks = supervision.speaks();
        match open_link(&socket, &credential, speaks.clone(), ended, None).await {
            Ok(link) => {
                if makes_way(&link, &socket, &supervision, started_by).await {
                    // The link's end is what wakes the supervisor, once: the host's own as it
                    // stops, or, where it is slow to, this window's.
                    if tokio::time::timeout(GONE_WITHIN, has_ended).await.is_err() {
                        link.end();
                    }
                    return;
                }
                let dial = dialing(
                    socket.clone(),
                    credential.clone(),
                    speaks.clone(),
                    runtime.clone(),
                );
                let relayed = relaying(socket, credential, speaks, runtime);
                connection.ready_relaying(Arc::new(link), dial, relayed);
            }
            Err(why) => lost(why),
        }
    });
}

/// **What the window does on meeting the host at the other end of `link`** (#10478, ADR 0068 §2):
/// whether that host makes way for one of this window's build. A host of the same build is gone on
/// with. One of another build, which another window or the service manager started, is asked once
/// to make way; it does only where nothing is in it. One that refuses, or is too old to be asked,
/// is gone on with by the version agreed on, and the window says so.
async fn makes_way(
    link: &HostLink,
    socket: &Path,
    supervision: &Supervision,
    started_by: StartedBy,
) -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    let (ours, theirs) = (&supervision.own.0, link.build());
    if theirs == Some(ours) {
        supervision.failing.goes_on_with(None);
        return false;
    }
    let said = theirs.map(ToString::to_string);
    let named = said.as_deref().unwrap_or("too old to say its build");
    tracing::info!("purlis: the session host is of another build: {named}; this window is {ours}");
    if started_by == StartedBy::Another
        && link.version() >= session::KNOWS_STAND_DOWN
        && !supervision.asked_to_make_way.swap(true, SeqCst)
    {
        let process = process_at(socket).await;
        *supervision
            .process_making_way
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = process;
        // Said before it is asked: its link may end before its answer is read.
        supervision.making_way.store(true, SeqCst);
        let answered = tokio::time::timeout(MAKES_WAY_WITHIN, link.stand_down())
            .await
            .unwrap_or_else(|_| Err("it did not answer in time".to_owned()));
        match answered {
            Ok(()) => return true,
            Err(why) => {
                supervision.making_way.store(false, SeqCst);
                tracing::info!("purlis: this window goes on with that session host: {why}");
            }
        }
    }
    supervision
        .failing
        .goes_on_with(Some(crate::hostfailing::AnotherBuild {
            window: ours.to_string(),
            host: said,
        }));
    false
}

/// A `local-ui` link to the host at `socket`, the window saying `speaks`; `ended` is called once
/// it ends.
async fn open_link(
    socket: &Path,
    credential: &Credential,
    speaks: Speaks,
    ended: impl FnOnce() + Send + 'static,
    naming: Option<purlis_session_protocol::browsing::Secret>,
) -> Result<HostLink, String> {
    open_link_relayed(socket, credential, speaks, ended, naming, None).await
}

/// [`open_link`], the host relaying it to the runner of `pool` where one is named (`relay_to`,
/// #2046).
async fn open_link_relayed(
    socket: &Path,
    credential: &Credential,
    speaks: Speaks,
    ended: impl FnOnce() + Send + 'static,
    naming: Option<purlis_session_protocol::browsing::Secret>,
    pool: Option<&str>,
) -> Result<HostLink, String> {
    let stream = tokio::net::UnixStream::connect(socket)
        .await
        .map_err(|why| format!("its socket did not answer: {why}"))?;
    let link = link::connect(stream, speaks, Scope::LocalUi, credential)
        .await
        .map_err(|why| format!("it refused the window: {why}"))?;
    // How far each project logged its runner's skill runs, kept in this machine's config home, so
    // a window started again reads on from there (#4219).
    let cursors = pool.and_then(|_| purlis_core::machine::config_root());
    HostLink::over_relayed_keeping(
        link,
        tokio::runtime::Handle::current(),
        ended,
        naming,
        pool,
        cursors.as_deref(),
    )
    .await
}

/// Opens one more link to the host that the host relays to a pool's runner (#2046): what
/// [`Connection::relaying_to`] holds each project root on, for a workspace whose chats run on
/// the pool.
fn relaying(
    socket: PathBuf,
    credential: Credential,
    speaks: Speaks,
    runtime: tokio::runtime::Handle,
) -> crate::hostedsessions::RelayedDial {
    Arc::new(move |within, naming, pool: &str| {
        let (socket, credential, pool) = (socket.clone(), credential.clone(), pool.to_owned());
        let speaks = speaks.clone();
        crate::hostedsessions::open_within(&runtime, within, async move {
            open_link_relayed(
                &socket,
                &credential,
                speaks,
                || tracing::info!("purlis: a project's link to a pool's runner ended"),
                naming,
                Some(&pool),
            )
            .await
        })
    })
}

/// Opens one more link to the host, from any thread but the runtime's own: what
/// [`Connection::of_project`] holds each project root on. Its end is the window's link's to
/// judge: a host that went ends that one too, and the supervisor hears it there.
fn dialing(
    socket: PathBuf,
    credential: Credential,
    speaks: Speaks,
    runtime: tokio::runtime::Handle,
) -> crate::hostedsessions::Dial {
    Arc::new(move |within, naming| {
        let (socket, credential, speaks) = (socket.clone(), credential.clone(), speaks.clone());
        crate::hostedsessions::open_within(&runtime, within, async move {
            open_link(
                &socket,
                &credential,
                speaks,
                || {
                    tracing::info!("purlis: a project's link to the session host ended");
                },
                naming,
            )
            .await
        })
    })
}

mod breaker;
pub mod managed;

#[cfg(test)]
mod tests;
