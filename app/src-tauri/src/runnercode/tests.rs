// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A project held on a pool's runner, for real git (#2046): the window's link to its own host,
//! which relays it over the link between hosts to a runner that keeps its projects in a folder of
//! its own and moves code with the core, as `purlis serve` does.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;

use purlis_host::Hosting;
use purlis_host::standin::StandIns;

use crate::host::{Named, SessionHost};
use crate::hostedsessions::HostedSessions;
use crate::runnercode::Sent;

mod faults;
mod fetchedfolders;

/// git for the test's own fixtures: no template, no signer, a test's own identity.
fn git(dir: &Path, args: &[&str]) -> String {
    let out = purlis_core::forklock::output(
        Command::new("git")
            .arg("-C")
            .arg(dir)
            .args([
                "-c",
                "init.templateDir=",
                "-c",
                "commit.gpgsign=false",
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "core.excludesFile=/dev/null",
            ])
            .args(args),
    )
    .expect("git runs");
    assert!(out.status.success(), "git {args:?}: {out:?}");
    String::from_utf8_lossy(&out.stdout).trim().to_owned()
}

fn committed(dir: &Path, file: &str, text: &str) -> String {
    if let Some(parent) = dir.join(file).parent() {
        std::fs::create_dir_all(parent).unwrap();
    }
    std::fs::write(dir.join(file), text).unwrap();
    git(dir, &["add", file]);
    git(dir, &["commit", "-q", "-m", file]);
    git(dir, &["rev-parse", "HEAD"])
}

/// `bytes` bytes that do not compress, the same each time.
fn noise(bytes: usize) -> Vec<u8> {
    let mut seed: u64 = 9344;
    (0..bytes)
        .map(|_| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            (seed >> 56) as u8
        })
        .collect()
}

/// **The bytes of each bundle a runner took** (#7866), by the runner's own count: a send of
/// nothing the runner lacks takes no bundle at all.
#[derive(Clone, Default)]
struct Taken {
    bundles: Arc<std::sync::Mutex<Vec<u64>>>,
    /// What the runner says it holds in place of what it does, where a test makes it claim
    /// wrongly.
    claimed: Arc<std::sync::Mutex<Option<CodeRefs>>>,
    /// How many times the runner was asked which heads it holds.
    heads_asked: Arc<std::sync::atomic::AtomicUsize>,
    /// How many bundles the runner was asked for, to fetch back (#9793).
    gives: Arc<std::sync::atomic::AtomicUsize>,
    /// The most bytes the runner gives in one bundle, where a test sets it.
    gives_at_most: Arc<std::sync::Mutex<Option<u64>>>,
    /// How long each take of a bundle took the runner's git (#3070).
    took: Arc<std::sync::Mutex<Vec<std::time::Duration>>>,
    /// Told each time a take begins, its bundle wholly read (#9344).
    began: Arc<tokio::sync::Notify>,
    /// How many takes have begun.
    begun: Arc<std::sync::atomic::AtomicUsize>,
    /// The next take is refused as one out of the time it was given, where a test says so.
    out_of_time: Arc<std::sync::atomic::AtomicBool>,
    /// Shut, a take that begins waits at it until it is let go ([`Taken::hold`]).
    gate: Gate,
}

impl Taken {
    /// **The runner holds each take it begins** until [`Taken::let_go`], or the world ends.
    ///
    /// A held take is on a blocking thread, which keeps paused time from moving on by itself:
    /// while one is held, a test moves time on with [`tokio::time::advance`] alone.
    fn hold(&self) {
        self.gate.shut();
    }

    /// **A held take goes on**, and so does every take after it.
    fn let_go(&self) {
        self.gate.open();
    }

    /// Once the runner has begun a take after this is called, its bundle wholly read: what a
    /// link that ends "under `take_code`" ends under. `sending` is the send it is for: where it
    /// ends first, the take never came, and the test fails on what it said.
    ///
    /// A take of `sending` cannot begin before this is called: the runner serves on the test's
    /// own thread, which goes on only once the test waits here.
    async fn taking<T: std::fmt::Debug>(&self, sending: &mut tokio::task::JoinHandle<T>) {
        let from = self.begun.load(std::sync::atomic::Ordering::SeqCst);
        loop {
            // Asked for before `begun` is read, so a take that begins between the two is kept.
            let began = self.began.notified();
            tokio::pin!(began);
            began.as_mut().enable();
            if self.begun.load(std::sync::atomic::Ordering::SeqCst) > from {
                return;
            }
            tokio::select! {
                () = &mut began => {}
                sent = &mut *sending => {
                    panic!("the send ended before the runner took it: {sent:?}")
                }
            }
        }
    }

    /// **The next take, once let go, is given up as out of its time**, as a runner says it.
    fn runs_out_next(&self) {
        self.out_of_time
            .store(true, std::sync::atomic::Ordering::SeqCst);
    }

    /// The refusal of a take that runs out of its time, where this one is to.
    fn ran_out(&self) -> Result<(), Refusal> {
        if self
            .out_of_time
            .swap(false, std::sync::atomic::Ordering::SeqCst)
        {
            return Err(Refusal {
                code: purlis_host::protocol::session::OUT_OF_TIME.into(),
                why: "the send ran out of its time".into(),
                data: None,
            });
        }
        Ok(())
    }

    fn bytes(&self) -> u64 {
        self.bundles.lock().unwrap().iter().sum()
    }

    fn bundles(&self) -> usize {
        self.bundles.lock().unwrap().len()
    }

    /// How many times the runner was asked which heads it holds.
    fn heads_asked(&self) -> usize {
        self.heads_asked.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// The core's code mover, as `purlis serve` runs it, counting each bundle it is handed.
struct Counting {
    moves: purlis_core::codelink::Moves,
    taken: Taken,
}

impl Counting {
    fn count(&self, bundle: Option<&Path>) {
        if let Some(bundle) = bundle {
            let bytes = std::fs::metadata(bundle)
                .map(|meta| meta.len())
                .unwrap_or(0);
            self.taken.bundles.lock().unwrap().push(bytes);
        }
    }

    /// `gave`, refused as a host refuses a bundle past its bound, where a test set one.
    fn given(
        &self,
        into: &Path,
        gave: Result<(CodeRefs, bool), Refusal>,
    ) -> Result<(CodeRefs, bool), Refusal> {
        self.taken
            .gives
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        let bytes = std::fs::metadata(into).map_or(0, |file| file.len());
        match *self.taken.gives_at_most.lock().unwrap() {
            Some(most) if gave.is_ok() && bytes > most => Err(Refusal {
                code: purlis_host::protocol::session::TOO_LARGE.into(),
                why: format!("the bundle is larger than {most} bytes"),
                data: None,
            }),
            _ => gave,
        }
    }
}

type CodeRefs = Vec<purlis_host::protocol::session::CodeRef>;
type Refusal = purlis_host::protocol::session::Refusal;

impl purlis_host::Code for Counting {
    fn take(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[purlis_host::protocol::session::CodeRef],
        checkout: Option<&str>,
    ) -> Result<CodeRefs, Refusal> {
        self.count(bundle);
        self.taken
            .begun
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.taken.began.notify_one();
        self.taken.gate.wait();
        self.taken.ran_out()?;
        let began = std::time::Instant::now();
        let took = self.moves.take(project, repo, bundle, refs, checkout);
        self.taken.took.lock().unwrap().push(began.elapsed());
        took
    }

    fn take_cut(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[purlis_host::protocol::session::CodeRef],
        checkout: Option<&str>,
        shallow: &[String],
    ) -> Result<CodeRefs, Refusal> {
        self.count(bundle);
        self.taken
            .begun
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.taken.began.notify_one();
        self.taken.gate.wait();
        self.taken.ran_out()?;
        let began = std::time::Instant::now();
        let took = self
            .moves
            .take_cut(project, repo, bundle, refs, checkout, shallow);
        self.taken.took.lock().unwrap().push(began.elapsed());
        took
    }

    fn records_cuts(&self) -> bool {
        self.moves.records_cuts()
    }

    fn give(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(CodeRefs, bool), Refusal> {
        self.given(into, self.moves.give(project, repo, have, into))
    }

    fn take_work(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[purlis_host::protocol::session::CodeRef],
        checkout: &str,
    ) -> Result<CodeRefs, Refusal> {
        self.count(bundle);
        self.moves.take_work(project, repo, bundle, refs, checkout)
    }

    fn give_work(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(CodeRefs, bool), Refusal> {
        self.moves.give_work(project, repo, have, into)
    }

    fn take_conversation(
        &self,
        project: &Path,
        carried: &purlis_host::Carried,
        from: &Path,
    ) -> Result<(), Refusal> {
        self.moves.take_conversation(project, carried, from)
    }

    fn give_conversation(
        &self,
        project: &Path,
        carried: &purlis_host::Carried,
        into: &Path,
    ) -> Result<String, Refusal> {
        self.moves.give_conversation(project, carried, into)
    }

    fn give_with_turns(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(CodeRefs, bool), Refusal> {
        self.given(into, self.moves.give_with_turns(project, repo, have, into))
    }

    fn clones_of(&self, project: &Path, workspace: &str) -> Result<Vec<String>, Refusal> {
        self.moves.clones_of(project, workspace)
    }

    fn heads_held(&self, project: &Path, repo: &str) -> Result<CodeRefs, Refusal> {
        self.taken
            .heads_asked
            .fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        match self.taken.claimed.lock().unwrap().clone() {
            Some(claimed) => Ok(claimed),
            None => self.moves.heads_held(project, repo),
        }
    }

    fn program_starting(&self, projects: &Path) -> Result<(), Refusal> {
        self.moves.program_starting(projects)
    }

    fn repos_held(
        &self,
        projects: &Path,
    ) -> Result<(Vec<purlis_host::protocol::session::RepoHeld>, Vec<String>), Refusal> {
        self.moves.repos_held(projects)
    }

    fn read_file(
        &self,
        project: &Path,
        cwd: Option<&Path>,
        path: &str,
        reach: purlis_host::protocol::session::FileReach,
        at: Option<u64>,
    ) -> Result<purlis_host::protocol::session::FileRead, Refusal> {
        self.moves.read_file(project, cwd, path, reach, at)
    }

    fn origins_of(
        &self,
        project: &Path,
        workspace: &str,
        repos: &[String],
    ) -> std::collections::BTreeMap<String, String> {
        self.moves.origins_of(project, workspace, repos)
    }
}

/// **A gate a runner's work waits at while it is shut** (#9344): for at most [`HELD_AT_MOST`] of
/// the machine's own time, as a held take is on a blocking thread, which keeps paused time from
/// running on, so a gate never opened would otherwise leave its test waiting for ever. Past that
/// the work goes on, and the test fails on its answer.
#[derive(Clone, Default)]
struct Gate {
    at: Arc<GateAt>,
}

/// What a [`Gate`] holds: whether it is shut, and where work waiting at it is told it opened.
#[derive(Default)]
struct GateAt {
    shut: std::sync::Mutex<bool>,
    opened: std::sync::Condvar,
}

/// The longest work waits at a shut [`Gate`], in the machine's own time.
const HELD_AT_MOST: std::time::Duration = std::time::Duration::from_secs(10);

/// **How long, in real time, what the window does in a test may take** ([`World::on_the_window`])
/// before the test's process is ended (#9344): far past any send these tests make, and far short
/// of the time their runner allows a test.
const ON_THE_WINDOW_AT_MOST: std::time::Duration = std::time::Duration::from_secs(60);

impl Gate {
    fn shut(&self) {
        *self.at.shut.lock().unwrap() = true;
    }

    fn open(&self) {
        *self.at.shut.lock().unwrap() = false;
        self.at.opened.notify_all();
    }

    fn wait(&self) {
        let shut = self.at.shut.lock().unwrap();
        let _ = self
            .at
            .opened
            .wait_timeout_while(shut, HELD_AT_MOST, |shut| *shut)
            .unwrap();
    }
}

/// **A gate opened as the test ends**, however it ends, so nothing waits at it past the test.
struct OpensAtTheEnd(Gate);

impl Drop for OpensAtTheEnd {
    fn drop(&mut self) {
        self.0.open();
    }
}

/// **The runtime a world runs on**: its own, for a test on threads of its own, or the test's,
/// whose clock is paused (#9344).
enum Runs {
    Own(tokio::runtime::Runtime),
    Paused(tokio::runtime::Handle),
}

/// **The window, its host's relay and the pool's runner**, real git at both ends (#2046), with
/// the runner's links in the test's hands ([`faults::Faults`], #9344): the window sends as it
/// does, through `HostedSessions`, and every fault is met by that send.
struct World {
    root: PathBuf,
    projects: PathBuf,
    sessions: HostedSessions,
    /// Each bundle the pool's runner took, by its bytes, and the take a test holds.
    taken: Taken,
    /// What the runner is asked to let go of (#10328), and what it answers.
    folders: fetchedfolders::Folders,
    /// The fresh runner's host, where the world has one, for a window that comes to it anew.
    fresh: Option<Hosting>,
    /// The runner's links, and what goes wrong with them.
    faults: Arc<faults::Faults>,
    /// The relay every window of the world links through, which keeps a set of links to the
    /// runner for each.
    relay: faults::Answering,
    versions: faults::Versions,
    /// The pool its links name, where they name one.
    pool: Option<&'static str>,
    /// A take held as the test ends is let go, so the runtime's end does not wait on it.
    _lets_go: OpensAtTheEnd,
    runs: Runs,
    /// Dropped last, once a held take is let go and the runtime has ended, so nothing still at
    /// work finds its folders gone.
    _dir: tempfile::TempDir,
}

/// A chat's fresh runner of pool `builds`, by the name a link reaches it by.
const FRESH: &str = "builds/fresh-0123456789abcdef";

/// The origin of the clone a runner holds of its own ([`World::runner_holds_web`]).
const RUNNERS_ORIGIN: &str = "https://forge.example.invalid/acme/web.git";

impl World {
    /// A project that is a git repository, with workspace `app` and its clone `web` (which the
    /// project's own repository ignores), held through this machine's host on a pool's runner,
    /// on a runtime of the world's own.
    fn new() -> World {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        World::on(Runs::Own(runtime), faults::Versions::default(), None)
    }

    /// [`World::new`], its links to a runner of `pool`, as the window's own name one.
    fn of_pool(pool: &'static str) -> World {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .enable_all()
            .build()
            .unwrap();
        World::on(Runs::Own(runtime), faults::Versions::default(), Some(pool))
    }

    /// [`World::new`], on the test's own runtime, whose clock is paused (#9344): a test of
    /// `#[tokio::test(start_paused = true)]`. What the window does goes on a blocking thread
    /// ([`World::on_the_window`]), as the window's own threads do it.
    async fn on_paused_time() -> Arc<World> {
        World::speaking(faults::Versions::default()).await
    }

    /// [`World::on_paused_time`], its links speaking `versions`.
    async fn speaking(versions: faults::Versions) -> Arc<World> {
        let handle = tokio::runtime::Handle::current();
        tokio::task::spawn_blocking(move || {
            Arc::new(World::on(Runs::Paused(handle), versions, None))
        })
        .await
        .expect("the world is made")
    }

    fn on(runs: Runs, versions: faults::Versions, pool: Option<&'static str>) -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let root = top.join("project");
        std::fs::create_dir_all(&root).unwrap();
        git(&root, &["init", "-q", "-b", "main"]);
        // As a LIVE workspace's lines keep it: its file and its memory go with the project, its
        // clones do not.
        std::fs::write(
            root.join(".gitignore"),
            "/.purlis/\n/workspaces/*/*\n!/workspaces/*/workspace.md\n!/workspaces/*/memory\n",
        )
        .unwrap();
        committed(&root, purlis_core::plane::MANIFEST, "");
        committed(&root, "workspaces/app/workspace.md", "# app\n");
        let web = root.join("workspaces/app/web");
        std::fs::create_dir_all(&web).unwrap();
        git(&web, &["init", "-q", "-b", "main"]);
        committed(&web, "README", "web\n");
        git(&web, &["checkout", "-q", "-b", "fix-login"]);

        let projects = top.join("runner/projects");
        std::fs::create_dir_all(&projects).unwrap();
        let taken = Taken::default();
        let folders = fetchedfolders::Folders::default();
        let runner = Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        )
        .keeping_projects_in(projects.clone())
        .keeping_partials_in(top.join("runner/code-store/partials"))
        .moving_code_with(Counting {
            moves: purlis_core::codelink::Moves::in_home(top.join("runner")),
            taken: taken.clone(),
        })
        .clearing_with(folders.clone());
        let faults = faults::Faults::new(runner, versions.peer);
        let relay = faults.relay(versions.relay);
        let handle = match &runs {
            Runs::Own(runtime) => runtime.handle().clone(),
            Runs::Paused(handle) => handle.clone(),
        };
        let sessions = World::window_through(&relay, &faults, versions, &root, pool, &handle);
        World {
            _dir: dir,
            root,
            projects,
            sessions,
            _lets_go: OpensAtTheEnd(taken.gate.clone()),
            taken,
            folders,
            fresh: None,
            faults,
            relay,
            versions,
            pool,
            runs,
        }
    }

    /// A window linked through `relay`, holding nothing yet, whose sends ask the runner's
    /// connector how it stands where they do not land.
    fn window_through(
        relay: &faults::Answering,
        faults: &Arc<faults::Faults>,
        versions: faults::Versions,
        root: &Path,
        pool: Option<&'static str>,
        runtime: &tokio::runtime::Handle,
    ) -> HostedSessions {
        let connector = faults.connector();
        let keeps = Arc::clone(faults);
        let connection = crate::hostedsessions::tests::in_memory_through(
            relay.clone(),
            purlis_session_protocol::version::Speaks::new([versions.relay]),
            move |link| {
                link.asking_the_connector(Arc::clone(&connector))
                    .keeping_code(keeps.keeps_code())
            },
            pool,
            runtime,
        );
        HostedSessions::on_a_pools_runner(connection, root)
    }

    /// **Another window, through the same relay** (#9344): as after the app starts again, a
    /// connection of its own, holding nothing yet.
    fn another_window(&self) -> HostedSessions {
        World::window_through(
            &self.relay,
            &self.faults,
            self.versions,
            &self.root,
            self.pool,
            &self.handle(),
        )
    }

    fn handle(&self) -> tokio::runtime::Handle {
        match &self.runs {
            Runs::Own(runtime) => runtime.handle().clone(),
            Runs::Paused(handle) => handle.clone(),
        }
    }

    /// The world's own runtime, for a test on threads of its own.
    fn runtime(&self) -> &tokio::runtime::Runtime {
        match &self.runs {
            Runs::Own(runtime) => runtime,
            Runs::Paused(_) => panic!("a world on paused time runs on the test's runtime"),
        }
    }

    /// **What the window does, on a blocking thread**, as the window's own threads do it (#9344):
    /// its sends wait for their answers, which the test's one thread must go on serving.
    ///
    /// It ends the test's process if it has not returned within [`ON_THE_WINDOW_AT_MOST`] of real
    /// time: while it runs paused time does not move on by itself, so a relay that never answers
    /// would otherwise hold the test until its runner gives up on it, and a blocking thread that
    /// never returns holds the runtime's end too, so a panic alone would not end it. Under
    /// `cargo nextest` that ends this test alone; under plain `cargo test` it ends the whole test
    /// binary, every other test in it with it.
    fn on_the_window<T: Send + 'static>(
        self: &Arc<Self>,
        does: impl FnOnce(&World) -> T + Send + 'static,
    ) -> tokio::task::JoinHandle<T> {
        let world = Arc::clone(self);
        let (done, watched) = std::sync::mpsc::channel::<()>();
        std::thread::spawn(move || {
            if let Err(std::sync::mpsc::RecvTimeoutError::Timeout) =
                watched.recv_timeout(ON_THE_WINDOW_AT_MOST)
            {
                // Straight to the process's standard error: the test's own output is captured,
                // and would go with the process.
                let _ = writeln!(
                    std::io::stderr(),
                    "what the window does did not end within {ON_THE_WINDOW_AT_MOST:?} of real \
                     time: a relay or runner that never answers"
                );
                std::process::exit(101);
            }
        });
        tokio::task::spawn_blocking(move || {
            // Dropped as it returns or panics, which tells the watch it ended.
            let _done = done;
            does(&world)
        })
    }

    /// What a chat's start in workspace `app` sends, through `sessions`, as the window makes it:
    /// a start's harness is no part of what it sends, and these tests declare none.
    fn starts_in_app(sessions: &HostedSessions) -> Result<(), String> {
        sessions.sends_of_a_start_in_a_test("app")
    }

    /// [`World::new`], held on a chat's fresh runner, [`FRESH`] (#4569): the window's links to it
    /// named so, as a task's are.
    fn on_a_fresh_runner() -> World {
        let world = World::new();
        let runner = Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        )
        .keeping_projects_in(world.projects.clone())
        .moving_code_with(purlis_core::codelink::Moves::in_home(
            world
                .projects
                .parent()
                .expect("the runner's home")
                .to_path_buf(),
        ));
        let connection = crate::hostedsessions::tests::in_memory_with_a_runner(
            runner.clone(),
            runner.clone(),
            world.runtime(),
        )
        .to_a_pool(FRESH);
        World {
            sessions: HostedSessions::on_a_pools_runner(connection, &world.root),
            fresh: Some(runner),
            ..world
        }
    }

    /// A window started anew on the fresh runner: a connection of its own, holding nothing yet.
    fn a_new_window_on_the_fresh_runner(&self) -> HostedSessions {
        let runner = self.fresh.clone().expect("a fresh runner");
        let connection = crate::hostedsessions::tests::in_memory_with_a_runner(
            runner.clone(),
            runner,
            self.runtime(),
        )
        .to_a_pool(FRESH);
        HostedSessions::on_a_pools_runner(connection, &self.root)
    }

    /// This project's own code and its clones of `app`, sent to the runner as a start sends them.
    fn sends_its_clones(&self) {
        let (link, project) = self
            .sessions
            .link_of_a_start_in_a_test()
            .expect("held, its own code sent");
        crate::runnercode::send_workspace(
            &link,
            &project,
            &self.root,
            "app",
            None,
            &Sent::default(),
        )
        .expect("sent");
    }

    /// Where the runner keeps this project.
    fn kept(&self) -> PathBuf {
        let id = purlis_core::scaffold::planefile::id_to_hold_by(&self.root).unwrap();
        self.projects.join(id)
    }

    /// **The project's own repository holds `bytes` that do not compress**, committed: its send
    /// carries at least that many.
    fn holds_bytes_that_do_not_compress(&self, bytes: usize) {
        std::fs::write(self.root.join("noise.bin"), noise(bytes)).unwrap();
        git(&self.root, &["add", "noise.bin"]);
        git(&self.root, &["commit", "-q", "-m", "noise"]);
    }

    /// **The runner holds a clone `web` of `app` of its own**, from [`RUNNERS_ORIGIN`], as one
    /// its chat made there.
    fn runner_holds_web(&self) {
        let there = self.kept().join("workspaces/app/web");
        std::fs::create_dir_all(&there).unwrap();
        git(&there, &["init", "-q", "-b", "main"]);
        // On a branch with a commit, or it is no clone a move gives work of.
        committed(&there, "README", "web\n");
        git(&there, &["remote", "add", "origin", RUNNERS_ORIGIN]);
    }

    /// The clones the runner holds in `app`, and where each came from, as the window asks them.
    fn clones(&self) -> (Vec<String>, std::collections::BTreeMap<String, String>) {
        let (link, project) = self.sessions.link_in_a_test().expect("held");
        link.clones_of(&project, "app")
            .expect("answered")
            .expect("named")
    }
}

#[test]
fn a_project_held_on_a_pools_runner_is_checked_out_where_it_keeps_it_with_its_uncommitted_work() {
    let world = World::new();
    // A memory written here and not saved yet, and what is this machine's alone.
    std::fs::create_dir_all(world.root.join("workspaces/app/memory")).unwrap();
    std::fs::write(
        world.root.join("workspaces/app/memory/runners.md"),
        "a memory not yet saved\n",
    )
    .unwrap();
    std::fs::create_dir_all(world.root.join(".purlis/vaults")).unwrap();
    std::fs::write(world.root.join(".purlis/vaults/forge.json"), "{}").unwrap();
    std::fs::write(world.root.join("purlis.local.toml"), "[sandbox]\n").unwrap();

    world.sessions.hold().expect("held on the runner");
    assert!(
        !world.kept().join(purlis_core::plane::MANIFEST).exists(),
        "a hold alone asks what the runner has, and sends it nothing"
    );

    world
        .sessions
        .hold_with_the_code()
        .expect("sent, as a chat's start sends it");

    let kept = world.kept();
    assert!(
        kept.join(purlis_core::plane::MANIFEST).is_file(),
        "checked out there"
    );
    assert_eq!(
        std::fs::read_to_string(kept.join("workspaces/app/memory/runners.md")).unwrap(),
        "a memory not yet saved\n"
    );
    assert!(
        !kept.join(".purlis").exists(),
        "no state or vault of this machine's"
    );
    assert!(!kept.join("purlis.local.toml").exists());
    // The project's own branch, untouched here.
    assert_eq!(
        git(&world.root, &["symbolic-ref", "--short", "HEAD"]),
        "main"
    );
}

#[test]
fn a_workspaces_clones_reach_the_runner_before_a_chat_starts_there_and_its_commits_come_back() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    std::fs::write(web.join("login.rs"), "fn log_in() {}\n").unwrap();
    let here = git(&web, &["rev-parse", "fix-login"]);

    // The start itself is the runner's to compose; the code reaches it first, whatever it says.
    let _ = world.sessions.open_named(
        None,
        &Named {
            workspace: Some("app".into()),
            ..crate::hostedsessions::tests::by_its_names()
        },
        Default::default(),
        &|_| {},
    );

    let there = world.kept().join("workspaces/app/web");
    assert_eq!(git(&there, &["rev-parse", "refs/heads/fix-login"]), here);
    assert_eq!(
        std::fs::read_to_string(there.join("login.rs")).unwrap(),
        "fn log_in() {}\n",
        "the uncommitted work reached the runner"
    );

    // A runner chat commits there; the window fetches it back under the pool alone.
    let on_the_runner = committed(&there, "login.rs", "fn log_in() { done() }\n");
    let failed = world.sessions.fetch_back("app", "builds");
    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        git(&web, &["rev-parse", "refs/remotes/builds/fix-login"]),
        on_the_runner
    );
    assert_eq!(
        git(&web, &["rev-parse", "fix-login"]),
        here,
        "the branch here is the same"
    );
    assert_eq!(
        std::fs::read_to_string(web.join("login.rs")).unwrap(),
        "fn log_in() {}\n",
        "the work tree here is untouched"
    );
}

/// #9929: **a first send is the branch's tip alone**, which the runner holds as a shallow clone,
/// and a commit made there on it still comes home.
#[test]
fn a_first_send_to_a_runner_is_the_branchs_tip_alone_and_its_commits_still_come_home() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    committed(&web, "login.rs", "fn log_in() {}\n");
    let here = git(&web, &["rev-parse", "fix-login"]);

    world.sends_its_clones();

    let there = world.kept().join("workspaces/app/web");
    assert_eq!(git(&there, &["rev-parse", "refs/heads/fix-login"]), here);
    assert_eq!(
        git(&there, &["rev-parse", "--is-shallow-repository"]),
        "true"
    );
    assert_eq!(git(&there, &["rev-list", "--count", "fix-login"]), "1");
    let on_the_runner = committed(&there, "login.rs", "fn log_in() { done() }\n");
    assert_eq!(
        world.sessions.fetch_back("app", "builds"),
        Vec::<String>::new()
    );
    assert_eq!(
        git(&web, &["rev-parse", "refs/remotes/builds/fix-login"]),
        on_the_runner
    );
}

impl World {
    /// **The clone `web` is checked out on a `main` left behind**, and its branch `fix-login`,
    /// far ahead of it, stands in a branch folder (#10018), as purlis's own clone stood when its
    /// first cut send carried two trees: `fix-login` merges a side line that parts from `main`'s
    /// history below `main`, so a send of it that stands on `main` alone needs history below it.
    /// The branch folder, and `main`'s commit, which no send of `fix-login` alone carries.
    fn a_branch_folder_beside_a_stale_main(&self) -> (PathBuf, String) {
        let web = self.root.join("workspaces/app/web");
        git(&web, &["checkout", "-q", "main"]);
        git(&web, &["checkout", "-q", "-b", "side"]);
        committed(&web, "side.rs", "fn side() {}\n");
        git(&web, &["checkout", "-q", "main"]);
        let stale = committed(&web, "stale.rs", "fn stale() {}\n");
        git(&web, &["branch", "-q", "-f", "fix-login", "main"]);
        git(&web, &["checkout", "-q", "fix-login"]);
        git(&web, &["merge", "-q", "--no-edit", "side"]);
        committed(&web, "login.rs", "fn log_in() {}\n");
        git(&web, &["checkout", "-q", "main"]);
        let folder = self.root.join("workspaces/app/.worktrees/web/fix-login");
        git(
            &web,
            &[
                "worktree",
                "add",
                "-q",
                folder.to_str().unwrap(),
                "fix-login",
            ],
        );
        (folder, stale)
    }
}

/// #10018: **a chat's first start in a branch folder sends that branch's tip alone**: the clone's
/// own checkout, a `main` left months behind, is neither sent nor kept, and the branch goes in
/// one bundle, cut once, not refused for a base below a stale cut and sent again.
#[test]
fn a_first_start_in_a_branch_folder_sends_its_tip_alone_and_no_stale_main_of_the_clone() {
    let world = World::new();
    let (folder, stale) = world.a_branch_folder_beside_a_stale_main();
    let web = world.root.join("workspaces/app/web");
    let tip = git(&web, &["rev-parse", "fix-login"]);

    let _ = world.sessions.open_named(
        None,
        &Named {
            workspace: Some("app".into()),
            folder: Some(folder),
            ..crate::hostedsessions::tests::by_its_names()
        },
        Default::default(),
        &|_| {},
    );

    let there = world.kept().join("workspaces/app/web");
    assert_eq!(git(&there, &["rev-parse", "refs/heads/fix-login"]), tip);
    assert_eq!(
        git(
            &there,
            &["for-each-ref", "--format=%(refname)", "refs/heads/"]
        ),
        "refs/heads/fix-login",
        "the clone's own checkout, its stale main, was not sent"
    );
    // Here main's commit is in fix-login's history, so its absence there is the cut's doing.
    git(&web, &["merge-base", "--is-ancestor", &stale, &tip]);
    let held_there =
        purlis_core::forklock::output(Command::new("git").arg("-C").arg(&there).args([
            "cat-file",
            "-e",
            &format!("{stale}^{{commit}}"),
        ]))
        .expect("git runs");
    assert!(
        !held_there.status.success(),
        "main's commit, and its tree, did not reach the runner"
    );
    assert_eq!(
        std::fs::read_to_string(there.join(git(&there, &["rev-parse", "--git-path", "shallow"])))
            .unwrap_or_default()
            .lines()
            .collect::<Vec<_>>(),
        [tip.as_str()],
        "the runner holds the tip alone, cut once"
    );
    assert_eq!(
        world.taken.bundles(),
        2,
        "the project's own code, then the tip of web"
    );
}

impl World {
    /// The clone `web` of `app` holds 256 KiB that does not compress and is sent to the runner,
    /// whose chat then commits there: the clone here, the one there, and that commit.
    fn a_large_clone_worked_in_there(&self) -> (PathBuf, PathBuf, String) {
        let web = self.root.join("workspaces/app/web");
        let mut seed: u64 = 9793;
        let noise: Vec<u8> = (0..256 * 1024)
            .map(|_| {
                seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
                (seed >> 56) as u8
            })
            .collect();
        std::fs::write(web.join("noise.bin"), noise).unwrap();
        git(&web, &["add", "noise.bin"]);
        git(&web, &["commit", "-q", "-m", "noise"]);
        self.sends_its_clones();
        let there = self.kept().join("workspaces/app/web");
        let made = committed(&there, "login.rs", "fn log_in() {}\n");
        *self.taken.gives_at_most.lock().unwrap() = Some(64 * 1024);
        (web, there, made)
    }

    /// How many times the runner was asked to bundle its code for a fetch.
    fn gives(&self) -> usize {
        self.taken.gives.load(std::sync::atomic::Ordering::SeqCst)
    }
}

/// #9793: **a chat dispatched to a pool its workspace does not run on brings its one commit home
/// on the first fetch**, from a repository whose whole history is past what a fetch carries.
#[test]
fn a_pool_runs_one_commit_comes_home_on_the_first_fetch_from_a_history_past_the_bound() {
    let world = World::of_pool("builds");
    let (web, _, made) = world.a_large_clone_worked_in_there();

    let failed = world.sessions.fetch_back_left("app", "builds");

    assert_eq!(failed, Vec::<String>::new());
    assert_eq!(
        git(&web, &["rev-parse", "refs/remotes/builds/fix-login"]),
        made
    );
    assert_eq!(world.gives(), 1);
}

/// #9793: **a fetch refused as too large is not asked again while nothing changes**, and the
/// Inbox says it once, until the work comes home.
#[test]
fn a_fetch_refused_as_too_large_is_not_asked_again_on_the_same_heads_and_is_said_once() {
    let world = World::of_pool("builds");
    let (web, there, _) = world.a_large_clone_worked_in_there();
    *world.taken.gives_at_most.lock().unwrap() = Some(1);

    for _ in 0..3 {
        let failed = world.sessions.fetch_back_left("app", "builds");
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert!(failed[0].contains("the runner says"), "{failed:?}");
        assert!(
            failed[0].contains("Largest code sent to a runner"),
            "{failed:?}"
        );
    }
    assert_eq!(world.gives(), 1, "the runner bundled once");
    let said = super::too_large_to_fetch(&world.root);
    assert_eq!(said.len(), 1, "{said:?}");
    assert!(said[0].contains("pool builds"), "{said:?}");
    assert!(said[0].contains("push its branch"), "{said:?}");

    // A commit made there since is a change, so it is asked for again.
    let made = committed(&there, "login.rs", "fn log_in() { done() }\n");
    assert_eq!(world.sessions.fetch_back_left("app", "builds").len(), 1);
    assert_eq!(world.gives(), 2);

    *world.taken.gives_at_most.lock().unwrap() = None;
    let last = committed(&there, "login.rs", "fn log_in() { done(); }\n");
    assert_eq!(
        world.sessions.fetch_back_left("app", "builds"),
        Vec::<String>::new()
    );
    assert_ne!(made, last);
    assert_eq!(
        git(&web, &["rev-parse", "refs/remotes/builds/fix-login"]),
        last
    );
    assert_eq!(super::too_large_to_fetch(&world.root), Vec::<String>::new());
}

/// #5427: **a runner chat's turns come back with its code**, over the link, as its runner's host
/// recorded them in its own folder, and the turn diff here reads them as the turn ended there.
#[test]
fn a_runner_chats_turns_come_back_with_its_code_and_the_turn_diff_reads_them() {
    use purlis_core::files::{self, Branch, InTurn, TurnChanged, turns};
    const CHAT: &str = "01J9CHAT0000000000000000RC";
    let world = World::new();
    world.sends_its_clones();
    let kept = world.kept();
    let there = kept.join("workspaces/app/web");
    let web = Branch::repo("app", "web");
    // As the runner's host records a turn of its chat, from its prompt and its stop.
    assert_eq!(turns::began(&kept, web, CHAT).unwrap(), Some(1));
    std::fs::write(there.join("login.rs"), "fn log_in() { done() }\n").unwrap();
    assert_eq!(turns::ended(&kept, web, CHAT).unwrap(), Some(1));

    let failed = world.sessions.fetch_back("app", "builds");

    assert_eq!(failed, Vec::<String>::new());
    let here = world.root.join("workspaces/app/web");
    let copy = format!("refs/purlis/runners/builds/turns/{CHAT}/1/end");
    assert_eq!(
        git(&here, &["rev-parse", &copy]),
        git(
            &there,
            &["rev-parse", &format!("refs/purlis/turns/{CHAT}/1/end")]
        )
    );
    let read = files::turn_changed(&crate::reader(), &world.root, web, "login.rs", None)
        .expect("it reads");
    let TurnChanged::Of {
        chat,
        number: 1,
        file: InTurn::Changed(shown),
        ..
    } = read
    else {
        panic!("login.rs is what the runner chat's turn made: {read:?}");
    };
    assert_eq!(chat, CHAT);
    assert!(!shown.since_turn_ended);
    assert!(
        !here.join("login.rs").exists(),
        "the work tree here is untouched"
    );
}

/// **Each branch tip a fetch brings is recorded** (ruled 2026-11-07): once here, it is home when
/// an older runner is let go, though the branch is squashed or deleted here since.
#[test]
fn the_branch_tips_a_fetch_brings_are_recorded_for_the_project() {
    let world = World::new();
    world.sends_its_clones();
    let there = world.kept().join("workspaces/app/web");
    let on_the_runner = committed(&there, "login.rs", "fn log_in() { done() }\n");
    let (link, project) = world
        .sessions
        .link_of_a_start_in_a_test()
        .expect("held, its own code sent");
    let config = tempfile::tempdir().unwrap();

    let failed = crate::runnercode::fetch_workspace(
        &link,
        &project,
        &world.root,
        "app",
        "builds",
        false,
        false,
        Some(config.path()),
    );

    assert_eq!(failed, Vec::<String>::new());
    assert!(
        purlis_core::tipsfetched::read(config.path(), &project).contains(&on_the_runner),
        "{:?}",
        purlis_core::tipsfetched::read(config.path(), &project)
    );
}

#[test]
fn a_runner_that_lost_a_repository_since_the_last_send_is_sent_it_whole() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    let start = || {
        let _ = world.sessions.open_named(
            None,
            &Named {
                workspace: Some("app".into()),
                ..crate::hostedsessions::tests::by_its_names()
            },
            Default::default(),
            &|_| {},
        );
    };
    start();
    let there = world.kept().join("workspaces/app/web");
    assert!(there.join("README").is_file(), "sent the first time");

    // The runner loses it; the next start sends it whole, not only what it lacked.
    std::fs::remove_dir_all(&there).unwrap();
    let here = committed(&web, "login.rs", "fn log_in() {}\n");
    start();

    assert_eq!(git(&there, &["rev-parse", "refs/heads/fix-login"]), here);
    assert_eq!(
        std::fs::read_to_string(there.join("README")).unwrap(),
        "web\n"
    );
}

/// **A reconnect keeps what the runner holds** (#7866, #7186 Q6): the window asks the runner
/// which commits it holds of each repository, so a start after it sends none of them again.
#[test]
fn a_reconnect_followed_by_a_start_sends_nothing_the_runner_already_has() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    // Uncommitted work too: its snapshot is on the runner after the first send.
    std::fs::write(web.join("login.rs"), "fn log_in() {}\n").unwrap();
    let sent = Sent::default();
    let (link, project) = world
        .sessions
        .link_of_a_start_in_a_test()
        .expect("held, its own code sent");
    crate::runnercode::send_workspace(&link, &project, &world.root, "app", None, &sent)
        .expect("sent");
    crate::runnercode::send(&link, &project, &world.root, "", &sent).expect("sent");
    assert!(world.taken.bytes() > 0, "the first send carries the code");

    // The link goes and comes back: what was sent is forgotten, as a re-hold forgets it.
    crate::runnercode::forget(&sent);
    let before = (world.taken.bundles(), world.taken.bytes());
    crate::runnercode::send_workspace(&link, &project, &world.root, "app", None, &sent)
        .expect("sent");
    crate::runnercode::send(&link, &project, &world.root, "", &sent).expect("sent");

    assert_eq!(
        (world.taken.bundles(), world.taken.bytes()),
        before,
        "nothing the runner holds is sent again"
    );
}

/// **A take that died between `checkout` and `restore` restores the snapshot on the next take**
/// (R-051, #9350): the runner is killed once the clone's tree is written and before its
/// uncommitted work is put back; the next start ends with that work in the tree.
#[test]
fn a_take_that_died_before_restore_restores_on_the_next() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    std::fs::write(web.join("README"), "web, changed\n").unwrap();
    std::fs::write(web.join("login.rs"), "fn log_in() {}\n").unwrap();
    let there = world.kept().join("workspaces/app/web");
    purlis_core::codelink::a_take_dies_before_its_restore_in_a_test(&there);

    World::starts_in_app(&world.sessions).expect_err("the take into web dies, and its start");
    assert!(
        !there.join("login.rs").exists(),
        "the take died before its restore"
    );
    let mut head = Command::new("git");
    head.arg("-C")
        .arg(&there)
        .args(["rev-parse", "--verify", "--quiet", "HEAD"]);
    assert!(
        !purlis_core::forklock::output(&mut head)
            .expect("git runs")
            .status
            .success(),
        "a take that died leaves HEAD unborn"
    );
    World::starts_in_app(&world.sessions).expect("the start after the take that died");

    assert_eq!(
        std::fs::read_to_string(there.join("login.rs"))
            .ok()
            .as_deref(),
        Some("fn log_in() {}\n"),
        "the snapshot's new file is in the tree"
    );
    assert_eq!(
        std::fs::read_to_string(there.join("README")).unwrap(),
        "web, changed\n",
        "the snapshot's change is in the tree"
    );
    assert_eq!(
        git(&there, &["symbolic-ref", "--short", "HEAD"]),
        "fix-login",
        "checked out on the branch"
    );
}

/// **A window that holds the project anew sends a start nothing the runner kept** (#7866): a new
/// link, the project held again over it, as after the app starts again or a link the runner did
/// not carry over, and the code it sends is asked of the runner first.
#[test]
fn a_start_from_a_window_that_holds_the_project_anew_sends_nothing_the_runner_kept() {
    let world = World::new();
    std::fs::write(
        world.root.join("workspaces/app/web/login.rs"),
        "fn log_in() {}\n",
    )
    .unwrap();
    World::starts_in_app(&world.sessions).expect("the first start");
    assert!(
        world.kept().join("workspaces/app/web/login.rs").is_file(),
        "the first start sent the clone"
    );
    let before = (world.taken.bundles(), world.taken.bytes());
    let asked = world
        .taken
        .heads_asked
        .load(std::sync::atomic::Ordering::SeqCst);

    let again = world.another_window();
    World::starts_in_app(&again).expect("the start from the window that holds it anew");

    assert!(
        world
            .taken
            .heads_asked
            .load(std::sync::atomic::Ordering::SeqCst)
            > asked,
        "the new window asked the runner what it holds"
    );
    assert_eq!(
        (world.taken.bundles(), world.taken.bytes()),
        before,
        "nothing the runner holds is sent again"
    );
}

/// **A new commit after a reconnect is all that goes** (#7866): what the runner holds is left out
/// of the bundle, by its prerequisites.
#[test]
fn a_reconnect_followed_by_a_new_commit_sends_only_that_commit() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    // Bytes no compression shrinks, so the bundle's size is the code's.
    let mut seed: u64 = 7866;
    let big: String = (0..200_000)
        .map(|_| {
            seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
            char::from(b'a' + (seed >> 59) as u8)
        })
        .collect();
    std::fs::write(web.join("big.txt"), big).unwrap();
    git(&web, &["add", "big.txt"]);
    git(&web, &["commit", "-q", "-m", "big"]);
    let sent = Sent::default();
    let (link, project) = world.sessions.link_of_a_start_in_a_test().expect("held");
    crate::runnercode::send_workspace(&link, &project, &world.root, "app", None, &sent)
        .expect("sent");
    let whole = world.taken.bytes();

    crate::runnercode::forget(&sent);
    let here = committed(&web, "login.rs", "fn log_in() {}\n");
    // Uncommitted on top, so its snapshot, which the runner takes, carries the new commit there.
    std::fs::write(web.join("login.rs"), "fn log_in() { done() }\n").unwrap();
    let before = world.taken.bytes();
    crate::runnercode::send_workspace(&link, &project, &world.root, "app", None, &sent)
        .expect("sent");

    let there = world.kept().join("workspaces/app/web");
    git(&there, &["cat-file", "-e", &format!("{here}^{{commit}}")]);
    let again = world.taken.bytes() - before;
    assert!(
        again * 10 < whole,
        "only the new commit went: {again} bytes of a first send of {whole}"
    );
}

/// **A wrong claim fails safe** (#7866): a runner that names a commit it does not hold is sent a
/// bundle whose prerequisite it lacks, which git refuses by hash, and the send is made again
/// whole.
#[test]
fn a_runner_that_claims_a_commit_it_does_not_hold_is_sent_the_code_whole() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    std::fs::write(web.join("login.rs"), "fn log_in() {}\n").unwrap();
    let sent = Sent::default();
    let (link, project) = world.sessions.link_of_a_start_in_a_test().expect("held");
    crate::runnercode::send_workspace(&link, &project, &world.root, "app", None, &sent)
        .expect("sent");

    let here = committed(&web, "login.rs", "fn log_in() { done() }\n");
    std::fs::write(web.join("login.rs"), "fn log_in() { done(); }\n").unwrap();
    *world.taken.claimed.lock().unwrap() = Some(vec![purlis_session_protocol::session::CodeRef {
        name: "refs/heads/fix-login".into(),
        oid: here.clone(),
    }]);
    crate::runnercode::forget(&sent);
    let bundles = world.taken.bundles();
    crate::runnercode::send_workspace(&link, &project, &world.root, "app", None, &sent)
        .expect("sent again whole, where the runner refused what left out its claim");

    assert_eq!(
        world.taken.bundles() - bundles,
        2,
        "the send left out, then the send whole"
    );
    let there = world.kept().join("workspaces/app/web");
    git(&there, &["cat-file", "-e", &format!("{here}^{{commit}}")]);
    let snapshot = git(&there, &["rev-parse", "refs/purlis/snapshots/fix-login"]);
    assert_eq!(
        git(&there, &["show", &format!("{snapshot}:login.rs")]),
        "fn log_in() { done(); }"
    );
}

/// [`a_runner_that_claims_a_commit_it_does_not_hold_is_sent_the_code_whole`], for the send ahead
/// of a move (#2048), which has no work tree's snapshot to carry.
#[test]
fn a_send_ahead_to_a_runner_that_claims_a_commit_it_does_not_hold_is_made_again_whole() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    let sent = Sent::default();
    let (link, project) = world.sessions.link_of_a_start_in_a_test().expect("held");
    crate::runnercode::send_ahead(&link, &project, &world.root, "app", &sent).expect("sent");

    git(&web, &["checkout", "-q", "-b", "ahead"]);
    let here = committed(&web, "login.rs", "fn log_in() {}\n");
    let newer = committed(&web, "login.rs", "fn log_in() { done() }\n");
    *world.taken.claimed.lock().unwrap() = Some(vec![purlis_session_protocol::session::CodeRef {
        name: "refs/heads/fix-login".into(),
        oid: here.clone(),
    }]);
    crate::runnercode::forget(&sent);
    let bundles = world.taken.bundles();
    crate::runnercode::send_ahead(&link, &project, &world.root, "app", &sent)
        .expect("sent again whole, where the runner refused what left out its claim");

    assert_eq!(
        world.taken.bundles() - bundles,
        2,
        "the send left out, then the send whole"
    );
    let there = world.kept().join("workspaces/app/web");
    assert_eq!(git(&there, &["rev-parse", "refs/heads/ahead"]), newer);
}

/// [`a_runner_that_claims_a_commit_it_does_not_hold_is_sent_the_code_whole`], for the move of a
/// chat's work tree to the runner (#2048): its branch, commits and uncommitted work.
/// Seen red: with the move's whole retry taken out, the runner's refusal ended the move.
#[test]
fn a_work_move_to_a_runner_that_claims_a_commit_it_does_not_hold_is_made_again_whole() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    let sent = Sent::default();
    let (link, project) = world.sessions.link_of_a_start_in_a_test().expect("held");
    crate::runnercode::send_ahead(&link, &project, &world.root, "app", &sent).expect("sent");

    let here = committed(&web, "login.rs", "fn log_in() {}\n");
    let newer = committed(&web, "login.rs", "fn log_in() { done() }\n");
    std::fs::write(web.join("login.rs"), "fn log_in() { done(); }\n").unwrap();
    *world.taken.claimed.lock().unwrap() = Some(vec![purlis_session_protocol::session::CodeRef {
        name: "refs/heads/fix-login".into(),
        oid: here.clone(),
    }]);
    crate::runnercode::forget(&sent);
    let bundles = world.taken.bundles();
    crate::runnercode::move_workspace_to(&link, &project, &world.root, "app", &sent)
        .expect("moved again whole, where the runner refused what left out its claim");

    assert_eq!(
        world.taken.bundles() - bundles,
        2,
        "the move left out, then the move whole"
    );
    let there = world.kept().join("workspaces/app/web");
    assert_eq!(git(&there, &["rev-parse", "HEAD"]), newer);
    assert_eq!(
        std::fs::read_to_string(there.join("login.rs")).unwrap(),
        "fn log_in() { done(); }\n"
    );
}

#[test]
fn no_credential_file_of_a_clone_reaches_the_runner() {
    let world = World::new();
    let web = world.root.join("workspaces/app/web");
    std::fs::write(web.join(".env"), "TOKEN=not-for-the-runner\n").unwrap();
    std::fs::write(web.join("id_ed25519"), "a key\n").unwrap();
    std::fs::write(web.join(".env.example"), "TOKEN=\n").unwrap();
    std::fs::write(web.join("login.rs"), "fn log_in() {}\n").unwrap();

    let _ = world.sessions.open_named(
        None,
        &Named {
            workspace: Some("app".into()),
            ..crate::hostedsessions::tests::by_its_names()
        },
        Default::default(),
        &|_| {},
    );

    let there = world.kept().join("workspaces/app/web");
    assert!(
        there.join("login.rs").is_file(),
        "the work reached the runner"
    );
    assert!(there.join(".env.example").is_file());
    assert!(
        !there.join(".env").exists(),
        "nothing secret is kept on a runner"
    );
    assert!(!there.join("id_ed25519").exists());
}

#[test]
fn a_clones_send_leaves_out_the_persons_list_and_names_what_a_save_refuses() {
    let world = World::new();
    purlis_core::settings::workspace::set_send_leaves_out(
        &world.root,
        "app",
        &["local/".to_owned()],
    )
    .expect("the list is saved");
    let web = world.root.join("workspaces/app/web");
    std::fs::create_dir_all(web.join("local")).unwrap();
    std::fs::write(web.join("local/notes.txt"), "mine alone\n").unwrap();
    std::fs::write(
        web.join(".npmrc"),
        "//registry.example.invalid/:_authToken=abc123\n",
    )
    .unwrap();
    std::fs::write(web.join("login.rs"), "fn log_in() {}\n").unwrap();

    let _ = world.sessions.open_named(
        None,
        &Named {
            workspace: Some("app".into()),
            ..crate::hostedsessions::tests::by_its_names()
        },
        Default::default(),
        &|_| {},
    );

    let there = world.kept().join("workspaces/app/web");
    assert!(
        there.join("login.rs").is_file(),
        "the work reached the runner"
    );
    assert!(
        !there.join("local").exists(),
        "what the person named stays here"
    );
    assert!(
        !there.join(".npmrc").exists(),
        "what a save refuses stays here"
    );
    // Named in Changes; the person's own list is theirs to know.
    assert_eq!(
        crate::panels::left_out_of_send(&web),
        vec![".npmrc".to_owned()]
    );
}

#[test]
fn a_leave_out_list_that_cannot_be_read_refuses_the_send_in_words() {
    let world = World::new();
    std::fs::write(
        world.root.join("workspaces/app/workspace.json"),
        serde_json::json!({
            "name": "app",
            "settings": {"runners": {"leave_out": ["local/", "../out"]}},
        })
        .to_string(),
    )
    .unwrap();
    let web = world.root.join("workspaces/app/web");
    std::fs::create_dir_all(web.join("local")).unwrap();
    std::fs::write(web.join("local/notes.txt"), "mine alone\n").unwrap();

    let refused = world
        .sessions
        .open_named(
            None,
            &Named {
                workspace: Some("app".into()),
                ..crate::hostedsessions::tests::by_its_names()
            },
            Default::default(),
            &|_| {},
        )
        .map(|composed| composed.number)
        .expect_err("not sent");

    assert!(refused.contains("settings.runners.leave_out"), "{refused}");
    assert!(refused.contains("Sent to runners"), "{refused}");
    assert!(
        !world.kept().join("workspaces/app/web").exists(),
        "nothing reached the runner"
    );
}

/// **A clone the runner chat made comes back with Move here** (#3811): the runner names it, and
/// this machine, which has none of it, makes it fresh from the runner's work, its branch, its
/// commits and its uncommitted work; what a tool here runs that came in it is named. The clone
/// this machine has and the runner never had stays as it is.
#[test]
fn a_clone_the_runner_chat_made_comes_back_with_move_here_and_names_what_a_tool_here_runs() {
    let world = World::new();
    world
        .sessions
        .moving_link_in_a_test()
        .expect("a chat moving off a pool");
    assert!(
        !world.kept().join(purlis_core::plane::MANIFEST).exists(),
        "a chat moving off a pool sends it nothing"
    );
    world.sessions.hold_with_the_code().expect("sent");
    let (link, project) = world.sessions.moving_link_in_a_test().unwrap();
    assert!(
        link.names_its_clones(),
        "this build's runner names its clones"
    );
    let web = world.root.join("workspaces/app/web");
    let web_head = git(&web, &["rev-parse", "HEAD"]);

    // The runner's chat clones `api` into the workspace there, commits, and leaves work.
    let there = world.kept().join("workspaces/app/api");
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q", "-b", "main"]);
    let made = committed(&there, "Makefile", "all:\n");
    std::fs::write(there.join("lib.rs"), "pub fn api() {}\n").unwrap();
    git(
        &there,
        &[
            "config",
            "remote.origin.url",
            "https://github.com/owner/api.git",
        ],
    );

    let came =
        super::move_workspace_back(&link, &project, &world.root, "app", "builds").expect("moved");
    assert_eq!(came.watch, ["workspaces/app/repos/api/Makefile"]);
    assert_eq!(
        came.made,
        [crate::host::MadeHere {
            clone: "workspaces/app/repos/api".into(),
            remote: Ok("https://github.com/owner/api.git".into()),
        }],
        "the clone is said to be whole from the runner, with the remote it may be given (#3985)"
    );
    // It lands where every new clone lands (#5534, ADR 0114).
    assert!(!world.root.join("workspaces/app/api").exists());
    let api = world.root.join("workspaces/app/repos/api");
    assert_eq!(git(&api, &["rev-parse", "main"]), made);
    assert_eq!(git(&api, &["symbolic-ref", "--short", "HEAD"]), "main");
    assert_eq!(
        std::fs::read_to_string(api.join("lib.rs")).unwrap(),
        "pub fn api() {}\n",
        "its uncommitted work came too"
    );
    assert_eq!(git(&api, &["rev-parse", "refs/remotes/builds/main"]), made);
    assert_eq!(
        git(&api, &["remote"]),
        "",
        "the runner's remote is offered, never written: no save pushes to it on its own (#3985)"
    );
    assert_eq!(
        git(&web, &["rev-parse", "HEAD"]),
        web_head,
        "the clone the runner never had is as it was"
    );
}

/// **A fresh runner goes only on proof that its work is here** (#4569): a commit on a branch,
/// fetched back, is proved home; one on no branch, which no fetch brings, is said missing.
#[test]
fn a_fresh_runners_work_is_proved_home_and_a_commit_on_no_branch_keeps_it() {
    let world = World::on_a_fresh_runner();
    world.sessions.hold().expect("held on the runner");
    world.sends_its_clones();
    let web = world.root.join("workspaces/app/web");
    let there = world.kept().join("workspaces/app/web");
    let on_the_runner = committed(&there, "login.rs", "fn log_in() { done() }\n");

    assert_eq!(
        world.sessions.fetch_back_whole("app", FRESH),
        Vec::<String>::new(),
        "every commit it holds came"
    );
    assert_eq!(
        world.sessions.not_home_of_runner(FRESH),
        Vec::<String>::new(),
        "every commit it holds is here"
    );
    assert_eq!(
        git(
            &web,
            &["rev-parse", &format!("refs/remotes/{FRESH}/fix-login")]
        ),
        on_the_runner
    );

    git(&there, &["checkout", "-q", "--detach"]);
    committed(&there, "lost.rs", "on no branch\n");
    assert_eq!(
        world.sessions.fetch_back_whole("app", FRESH),
        Vec::<String>::new()
    );
    let missing = world.sessions.not_home_of_runner(FRESH);
    assert!(
        missing.iter().any(|why| why.contains("HEAD")),
        "{missing:?}"
    );
}

/// **A look that took long is taken again, and only a second that passes lets the runner go**
/// (#5393): what a first look found is no answer once it is old.
#[test]
fn a_passing_look_that_took_long_is_taken_again_and_a_quick_one_is_not() {
    use std::cell::Cell;
    use std::time::{Duration, Instant};
    // The test's clock: a look moves it on as long as it says it took.
    let at = Instant::now();
    let moved = Cell::new(Duration::ZERO);
    let now = || at + moved.get();
    let takes = |long: Duration| moved.set(moved.get() + long);
    let again = Cell::new(0);
    let looks_again = |said: Vec<String>| {
        again.set(again.get() + 1);
        said
    };

    let said = super::proved_recently_by(now, Duration::from_secs(60), Vec::new, || {
        looks_again(vec!["never asked".to_owned()])
    });
    assert!(said.is_empty(), "{said:?}");
    assert_eq!(again.get(), 0, "a quick look is recent enough");

    let said = super::proved_recently_by(
        now,
        Duration::from_secs(60),
        || {
            takes(Duration::from_secs(61));
            vec!["it holds more".to_owned()]
        },
        || looks_again(Vec::new()),
    );
    assert_eq!(said, ["it holds more"], "a look that failed already failed");
    assert_eq!(again.get(), 0);

    let slow = || {
        takes(Duration::from_secs(61));
        Vec::new()
    };
    let said = super::proved_recently_by(now, Duration::from_secs(60), slow, || {
        looks_again(vec!["a commit since".to_owned()])
    });
    assert_eq!(said, ["a commit since"], "the second look is what counts");
    assert_eq!(again.get(), 1);
}

/// A start on a kept runner that takes too long to list what it holds is refused, and says what
/// helps (#5393): that wait may run under a lock the window's commands wait on.
#[test]
fn a_start_on_a_runner_too_slow_to_say_what_it_holds_says_what_helps() {
    let world = World::new();
    let (slow, _lists_at_the_end) = SlowToList::new();
    let runner = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .keeping_projects_in(world.projects.clone())
    .moving_code_with(slow);
    let connection = crate::hostedsessions::tests::in_memory_with_a_runner(
        runner.clone(),
        runner,
        world.runtime(),
    )
    .to_a_pool(FRESH);
    let link = connection
        .of_project(&world.root, std::time::Duration::from_secs(30))
        .expect("a link to the runner");

    let refused = crate::hostedsessions::holds_its_own_code_within(
        &link,
        "project",
        std::time::Duration::from_millis(100),
    )
    .expect_err("it did not answer in time");

    assert!(refused.contains("nothing was started"), "{refused}");
    assert!(refused.contains("Start the task again"), "{refused}");
}

/// A runner that takes its time over a list of what it holds, as the look through a very large
/// image can: it lists nothing until its gate opens, as the test ends ([`SlowToList::new`]).
#[derive(Clone)]
struct SlowToList(Gate);

impl SlowToList {
    /// A runner slow to list, and what lets it list as the test ends.
    fn new() -> (SlowToList, OpensAtTheEnd) {
        let gate = Gate::default();
        gate.shut();
        (SlowToList(gate.clone()), OpensAtTheEnd(gate))
    }
}

impl purlis_host::Code for SlowToList {
    fn take(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[purlis_session_protocol::session::CodeRef],
        checkout: Option<&str>,
    ) -> Result<
        Vec<purlis_session_protocol::session::CodeRef>,
        purlis_session_protocol::session::Refusal,
    > {
        purlis_host::MovesNoCode.take(project, repo, bundle, refs, checkout)
    }

    fn give(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<
        (Vec<purlis_session_protocol::session::CodeRef>, bool),
        purlis_session_protocol::session::Refusal,
    > {
        purlis_host::MovesNoCode.give(project, repo, have, into)
    }

    fn repos_held(
        &self,
        _projects: &Path,
    ) -> Result<
        (Vec<purlis_session_protocol::session::RepoHeld>, Vec<String>),
        purlis_session_protocol::session::Refusal,
    > {
        self.0.wait();
        Ok((Vec::new(), Vec::new()))
    }
}

/// **A runner that does not finish its list in time is said in plain words** (#5312): what ran
/// out, by this machine's clock, and what helps. It proves nothing, so the runner stays.
#[test]
fn a_check_the_runner_does_not_finish_in_time_says_why_and_what_helps() {
    let world = World::new();
    let (slow, _lists_at_the_end) = SlowToList::new();
    let runner = Hosting::running_with(
        crate::sessionhost::Composes::as_the_tests_ship(),
        StandIns::default(),
    )
    .keeping_projects_in(world.projects.clone())
    .moving_code_with(slow);
    let connection = crate::hostedsessions::tests::in_memory_with_a_runner(
        runner.clone(),
        runner,
        world.runtime(),
    )
    .to_a_pool(FRESH);
    let link = connection
        .of_project(&world.root, std::time::Duration::from_secs(30))
        .expect("a link to the runner");

    assert!(
        link.proof_within() > purlis_core::codelink::held::LOOK_WITHIN,
        "the window outwaits the runner's own limit, so the runner's words reach it"
    );
    let said = crate::runnercode::not_home_within(
        &link,
        "project",
        &world.root,
        FRESH,
        std::time::Duration::from_millis(100),
    );

    assert_eq!(said.len(), 1, "{said:?}");
    assert!(
        said[0].contains("did not answer within")
            && said[0].contains("purlis can't tell")
            && said[0].contains("Fetch again")
            && said[0].contains("smaller image"),
        "{said:?}"
    );
}

/// **A repository the task made outside the workspace's clones keeps its runner** (#4569): the
/// runner lists it itself, though no clone here names it.
#[test]
fn a_repository_the_task_made_where_no_clone_is_keeps_its_runner() {
    let world = World::on_a_fresh_runner();
    world.sessions.hold().expect("held on the runner");
    world.sends_its_clones();
    let nested = world.kept().join("workspaces/app/web/vendor/made");
    std::fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "-q", "-b", "main"]);
    committed(&nested, "lib.rs", "made on the runner\n");

    assert_eq!(
        world.sessions.fetch_back_whole("app", FRESH),
        Vec::<String>::new()
    );
    let missing = world.sessions.not_home_of_runner(FRESH);

    assert!(
        missing.iter().any(|why| why.contains("vendor/made")),
        "{missing:?}"
    );
}

/// **A re-hold never sends code to a fresh runner** (#4569): a window started again holds the
/// project there again for its chat, and the task's commit on the project's own branch stays.
#[test]
fn a_start_on_a_fresh_runner_that_holds_the_project_sends_no_code_over_its_work() {
    let world = World::on_a_fresh_runner();
    world
        .sessions
        .link_of_a_start_in_a_test()
        .expect("held, its code sent");
    let kept = world.kept();
    let the_tasks = committed(&kept, "task.md", "the task's work\n");
    // The task moved on to a branch of its own, leaving its commit on `main`, which a send of
    // this machine's `main` would move.
    git(&kept, &["checkout", "-q", "-b", "the-tasks-next"]);
    // Here, the project's own branch moves on meanwhile.
    let here = committed(&world.root, "here.md", "moved on here\n");

    let again = world.a_new_window_on_the_fresh_runner();
    again
        .moving_link_in_a_test()
        .expect("held again for a chat");

    assert_eq!(
        git(&kept, &["rev-parse", "refs/heads/main"]),
        the_tasks,
        "the task's commit is where it left it"
    );
    assert_ne!(git(&kept, &["rev-parse", "refs/heads/main"]), here);
}

/// **A close waits for what still runs on the runner** (#4569): a program with no end yet counts,
/// one that ended does not, and the runner is kept in words while any runs.
#[test]
fn a_program_that_has_not_ended_holds_its_runner_back() {
    let programs: Vec<purlis_session_protocol::session::HeldProgram> =
        serde_json::from_value(serde_json::json!([
            {"program": "01J9ZQ3V7K8M2N4P6R8T0V2X4Z", "kind": "harness", "number": 3, "process": 4242, "cols": 120, "rows": 40},
            {"program": "01J9ZQ8000000000000000000E", "kind": "shell", "number": 4, "exit": {"code": 0}, "cols": 80, "rows": 24},
        ]))
        .expect("programs");

    assert_eq!(crate::runnercode::still_running(&programs), 1);
    assert_eq!(crate::runnercode::still_running(&programs[1..]), 0);
    assert_eq!(
        crate::runnercode::running_said(1),
        "1 program of this project still runs on the runner, and could still commit"
    );
}

#[test]
fn a_clone_whose_git_is_a_link_is_never_listed_for_a_runner() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let ws = root.join("workspaces/alpha");
    let real = ws.join("api");
    std::fs::create_dir_all(&real).unwrap();
    git(&real, &["init", "-q", "-b", "main", "."]);
    let linked = ws.join("web");
    std::fs::create_dir_all(&linked).unwrap();
    std::os::unix::fs::symlink(real.join(".git"), linked.join(".git")).unwrap();

    assert_eq!(super::clones_of(&root, "alpha"), ["workspaces/alpha/api"]);
}

#[test]
fn a_clone_in_a_workspace_reached_through_a_link_is_refused_and_never_joined_by_hand() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let elsewhere = root.join("elsewhere");
    std::fs::create_dir_all(elsewhere.join("api")).unwrap();
    std::fs::create_dir_all(root.join("workspaces")).unwrap();
    std::os::unix::fs::symlink(&elsewhere, root.join("workspaces/alpha")).unwrap();

    let found = super::folder_of(&root, "workspaces/alpha/api");

    assert!(found.is_err(), "{found:?}");
    assert_eq!(super::folder_of(&root, "").unwrap(), root);
}

/// **A clone the runner chat made lands in `repos/`** (#5534, ADR 0114), however the runner
/// holds it: a folder of the person's at the old place, sharing only its name, neither blocks it
/// nor is written into.
#[test]
fn a_clone_the_runner_chat_made_lands_in_repos_beside_a_folder_of_that_name_at_the_root() {
    let world = World::new();
    world.sessions.hold_with_the_code().expect("sent");
    let (link, project) = world.sessions.moving_link_in_a_test().unwrap();
    let notes = world.root.join("workspaces/app/api");
    std::fs::create_dir_all(&notes).unwrap();
    std::fs::write(notes.join("mine.txt"), "mine\n").unwrap();
    let there = world.kept().join("workspaces/app/repos/api");
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q", "-b", "main"]);
    let made = committed(&there, "lib.rs", "pub fn api() {}\n");

    let came =
        super::move_workspace_back(&link, &project, &world.root, "app", "builds").expect("moved");

    assert_eq!(
        came.made
            .iter()
            .map(|one| one.clone.as_str())
            .collect::<Vec<_>>(),
        ["workspaces/app/repos/api"]
    );
    let api = world.root.join("workspaces/app/repos/api");
    assert_eq!(git(&api, &["rev-parse", "main"]), made);
    assert_eq!(
        std::fs::read_dir(&notes).unwrap().count(),
        1,
        "the person's folder is as it was"
    );
}

/// **A clone the runner chat made is never a second copy beside an old clone at the root**
/// (#5601): a folder here whose `.git` is a link is not one a runner is sent, and still holds
/// the name, so the runner's clone of it is not made in `repos/`, where it would hide this one.
#[test]
fn a_clone_the_runner_chat_made_is_not_made_again_beside_a_root_clone_whose_git_is_a_link() {
    let world = World::new();
    world.sessions.hold_with_the_code().expect("sent");
    let (link, project) = world.sessions.moving_link_in_a_test().unwrap();
    let api = world.root.join("workspaces/app/api");
    std::fs::create_dir_all(&api).unwrap();
    std::os::unix::fs::symlink(world.root.join("workspaces/app/web/.git"), api.join(".git"))
        .unwrap();
    let there = world.kept().join("workspaces/app/repos/api");
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q", "-b", "main"]);
    committed(&there, "lib.rs", "pub fn api() {}\n");

    let came =
        super::move_workspace_back(&link, &project, &world.root, "app", "builds").expect("moved");

    assert_eq!(came.made, []);
    assert!(!world.root.join("workspaces/app/repos/api").exists());
    assert_eq!(
        came.stayed.len(),
        1,
        "it is said, never silent: {:?}",
        came.stayed
    );
    let said = &came.stayed[0];
    assert!(said.contains("workspaces/app/api"), "{said}");
    assert!(said.contains("stayed on the runner"), "{said}");
    assert!(said.contains(".git is a link"), "{said}");
}

/// **A runner's clone whose name a `repos/` folder with a `.git` file holds is said to stay**
/// (#5601): that folder is no clone purlis moves work for, and a second copy would hide it, so
/// the runner's work stays there, in words, and is never left behind in silence.
#[test]
fn a_clone_the_runner_chat_made_stays_in_words_beside_a_repos_folder_whose_git_is_a_file() {
    let world = World::new();
    world.sessions.hold_with_the_code().expect("sent");
    let (link, project) = world.sessions.moving_link_in_a_test().unwrap();
    let api = world.root.join("workspaces/app/repos/api");
    std::fs::create_dir_all(&api).unwrap();
    std::fs::write(api.join(".git"), "gitdir: /nowhere\n").unwrap();
    let there = world.kept().join("workspaces/app/repos/api");
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q", "-b", "main"]);
    committed(&there, "lib.rs", "pub fn api() {}\n");

    let came =
        super::move_workspace_back(&link, &project, &world.root, "app", "builds").expect("moved");

    assert_eq!(came.made, []);
    assert_eq!(came.stayed.len(), 1, "{:?}", came.stayed);
    let said = &came.stayed[0];
    assert!(said.contains("workspaces/app/api"), "{said}");
    assert!(said.contains("stayed on the runner"), "{said}");
    assert!(said.contains(".git is a file"), "{said}");
}

/// **A fresh runner's clone held here by a folder no work is moved for fails in words** (#5601):
/// it is in neither the clones fetched nor the clones made, so it is said, and the runner kept.
#[test]
fn a_fresh_runners_clone_beside_a_root_clone_whose_git_is_a_link_is_said_not_to_come_back() {
    let world = World::new();
    world.sessions.hold_with_the_code().expect("sent");
    let (link, project) = world.sessions.moving_link_in_a_test().unwrap();
    let api = world.root.join("workspaces/app/api");
    std::fs::create_dir_all(&api).unwrap();
    std::os::unix::fs::symlink(world.root.join("workspaces/app/web/.git"), api.join(".git"))
        .unwrap();
    let there = world.kept().join("workspaces/app/repos/api");
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q", "-b", "main"]);
    committed(&there, "lib.rs", "pub fn api() {}\n");

    let failed = super::fetch_whole(&link, &project, &world.root, "app", "builds");

    assert!(
        failed
            .iter()
            .any(|why| why.contains("workspaces/app/api") && why.contains(".git is a link")),
        "{failed:?}"
    );
    assert!(!world.root.join("workspaces/app/repos/api").exists());
}

/// **A fresh runner's clone is never a second copy beside an old clone at the root whose name
/// differs only in case** (#5601): this machine's disk may not tell `API` from `api`, so the
/// runner's `api` is the root's `API`, and no `repos/api` is made to hide it.
#[test]
fn a_fresh_runners_clone_is_not_made_again_beside_a_root_clone_named_in_another_case() {
    let world = World::new();
    world.sessions.hold_with_the_code().expect("sent");
    let (link, project) = world.sessions.moving_link_in_a_test().unwrap();
    let upper = world.root.join("workspaces/app/API");
    std::fs::create_dir_all(&upper).unwrap();
    git(&upper, &["init", "-q", "-b", "main"]);
    committed(&upper, "README", "api\n");
    let there = world.kept().join("workspaces/app/repos/api");
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q", "-b", "main"]);
    committed(&there, "lib.rs", "pub fn api() {}\n");

    let _ = super::fetch_whole(&link, &project, &world.root, "app", "builds");

    let repos = world.root.join("workspaces/app/repos");
    let made: Vec<_> = std::fs::read_dir(&repos)
        .map(|entries| entries.flatten().map(|one| one.file_name()).collect())
        .unwrap_or_default();
    assert!(made.is_empty(), "{made:?}");
}

/// **An old clone named `repos` holds back only what would go in `repos/`** (#5601): the
/// runner's chat's clone stays there, said with what to do, and the rest of the chat's work
/// still comes back.
#[test]
fn an_old_clone_named_repos_keeps_a_runner_made_clone_there_and_the_rest_comes_back() {
    let world = World::new();
    world.sessions.hold_with_the_code().expect("sent");
    let (link, project) = world.sessions.moving_link_in_a_test().unwrap();
    let old = world.root.join("workspaces/app/repos");
    std::fs::create_dir_all(&old).unwrap();
    git(&old, &["init", "-q", "-b", "main"]);
    committed(&old, "README", "old\n");
    let there = world.kept().join("workspaces/app/api");
    std::fs::create_dir_all(&there).unwrap();
    git(&there, &["init", "-q", "-b", "main"]);
    committed(&there, "lib.rs", "pub fn api() {}\n");

    let came =
        super::move_workspace_back(&link, &project, &world.root, "app", "builds").expect("moved");

    assert_eq!(came.made, []);
    assert_eq!(came.stayed.len(), 1, "{:?}", came.stayed);
    let said = &came.stayed[0];
    assert!(said.contains("workspaces/app/api"), "{said}");
    assert!(said.contains("stayed on the runner"), "{said}");
    assert!(said.contains("Rename it"), "{said}");
    assert!(!said.contains("add the repo again"), "{said}");
    assert!(!world.root.join("workspaces/app/repos/api").exists());
}

/// **Which runner's clone a folder here holds back, and why** (#5601): one whose name a folder
/// here holds that is no clone purlis moves work for is said, by what its `.git` is; one whose
/// name a clone here has, in any case, or nothing at all has, is not.
#[test]
fn a_name_held_here_by_no_clone_work_moves_for_is_said_with_why() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let ws = root.join("workspaces/alpha");
    let real = ws.join("API");
    std::fs::create_dir_all(&real).unwrap();
    git(&real, &["init", "-q", "-b", "main", "."]);
    let linked = ws.join("web");
    std::fs::create_dir_all(&linked).unwrap();
    std::os::unix::fs::symlink(real.join(".git"), linked.join(".git")).unwrap();
    let filed = ws.join("repos/docs");
    std::fs::create_dir_all(&filed).unwrap();
    std::fs::write(filed.join(".git"), "gitdir: /nowhere\n").unwrap();

    let web = super::held_back_here(&root, "alpha", "web").expect("web is held back");
    assert!(web.contains("workspaces/alpha/web"), "{web}");
    assert!(web.contains(".git is a link"), "{web}");
    let docs = super::held_back_here(&root, "alpha", "docs").expect("docs is held back");
    assert!(docs.contains("workspaces/alpha/repos/docs"), "{docs}");
    assert!(docs.contains(".git is a file"), "{docs}");
    assert_eq!(super::held_back_here(&root, "alpha", "api"), None);
    assert_eq!(super::held_back_here(&root, "alpha", "new"), None);
}

/// **Only the runner's refusal is worth a send made again whole** (#7866): a send that failed
/// here, or ran out of its time, fails whole the same way, so it is said at once; one the runner
/// refused goes again with nothing left out, and where that is refused too both are said.
#[test]
fn only_a_refused_send_is_made_again_whole_and_a_second_refusal_keeps_the_first() {
    use crate::hostedsessions::NotSent;
    use purlis_core::codelink::Cut;
    let have = vec!["953ec40d20f02dbd1883899814e3e72e185f24b7".to_owned()];
    let refused = |why: &str| NotSent {
        refused: true,
        code: "missing_base".to_owned(),
        ..NotSent::from(why.to_owned())
    };

    let mut tries = Vec::new();
    let here = super::whole_if_refused(&have, Cut::Whole, |have, _| {
        tries.push(have.len());
        Err::<(), _>(NotSent::from("there is no room on this machine".to_owned()))
    });
    assert_eq!(
        here.map_err(String::from),
        Err("there is no room on this machine".to_owned())
    );
    assert_eq!(tries, [1], "a failure here is not sent again");

    let mut tries = Vec::new();
    let whole = super::whole_if_refused(&have, Cut::Whole, |have, _| {
        tries.push(have.len());
        if have.is_empty() {
            Ok(7)
        } else {
            Err(refused("lacks these prerequisite commits"))
        }
    });
    assert_eq!(whole, Ok(7));
    assert_eq!(tries, [1, 0], "left out, then whole");

    let twice = super::whole_if_refused(&have, Cut::Whole, |have, _| {
        Err::<(), _>(refused(if have.is_empty() {
            "this runner takes no more code"
        } else {
            "lacks these prerequisite commits"
        }))
    })
    .unwrap_err()
    .why;
    assert!(
        twice.starts_with("this runner takes no more code"),
        "{twice}"
    );
    assert!(
        twice.contains("lacks these prerequisite commits"),
        "{twice}"
    );

    let mut tries = 0;
    let nothing_left_out = super::whole_if_refused(&[], Cut::Whole, |_, _| {
        tries += 1;
        Err::<(), _>(refused("this runner takes no more code"))
    });
    assert_eq!(
        nothing_left_out.map_err(String::from),
        Err("this runner takes no more code".to_owned())
    );
    assert_eq!(tries, 1, "a send that left nothing out is not made again");
}

/// **A large first send to a pool's runner, measured** (#3070): a project whose own repository
/// holds `PURLIS_MEASURE_MIB` MiB (400 unless told) of bytes that do not compress, in 1 MiB files,
/// sent whole through this machine's host and its relay to the runner's, real git at both ends.
/// Prints how long the bundle, the bytes and the runner's take each took, and the longest the
/// start's step line saw no byte move while bytes were still to go: what the stall bound is
/// held against. Run by hand: `cargo test -p purlis-app --lib -- --ignored
/// a_large_first_send_is_measured --nocapture`.
#[test]
#[ignore = "a measurement, run by hand"]
// Its numbers are what it is run for, read with `--nocapture`.
#[allow(clippy::disallowed_macros)]
fn a_large_first_send_is_measured() {
    use purlis_session_protocol::steps::{self, StartId};
    let mib: usize = std::env::var("PURLIS_MEASURE_MIB")
        .ok()
        .and_then(|said| said.parse().ok())
        .unwrap_or(400);
    let world = World::new();
    // Bytes that do not compress, so the bundle is as large as the repository.
    let mut seed: u64 = 0x9E37_79B9_7F4A_7C15;
    let mut chunk = vec![0u8; 1 << 20];
    std::fs::create_dir_all(world.root.join("large")).unwrap();
    for at in 0..mib {
        for word in chunk.chunks_mut(8) {
            seed ^= seed << 13;
            seed ^= seed >> 7;
            seed ^= seed << 17;
            word.copy_from_slice(&seed.to_le_bytes()[..word.len()]);
        }
        std::fs::write(world.root.join(format!("large/{at:04}.bin")), &chunk).unwrap();
    }
    git(&world.root, &["add", "large"]);
    git(&world.root, &["commit", "-q", "-m", "large"]);

    let bundled_at = std::time::Instant::now();
    let probe = world.root.parent().unwrap().join("probe.bundle");
    git(
        &world.root,
        &["bundle", "create", probe.to_str().unwrap(), "main"],
    );
    let bundled = bundled_at.elapsed();
    let bundle_mib = std::fs::metadata(&probe).unwrap().len() >> 20;
    std::fs::remove_file(&probe).unwrap();

    let start = StartId::mint();
    let watching = {
        let start = start.clone();
        let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop = Arc::clone(&done);
        let watcher = std::thread::spawn(move || {
            let mut longest = std::time::Duration::ZERO;
            let mut last = (0u64, std::time::Instant::now());
            while !stop.load(std::sync::atomic::Ordering::Relaxed) {
                if let Some(now) = steps::now_for(&start)
                    && let Some((moved, of)) = now.moved
                {
                    if moved != last.0 {
                        last = (moved, std::time::Instant::now());
                    } else if moved < of {
                        longest = longest.max(last.1.elapsed());
                    }
                }
                std::thread::sleep(std::time::Duration::from_millis(50));
            }
            longest
        });
        (done, watcher)
    };
    // A start's hold sends the project's own code to the runner: the first send.
    let began = std::time::Instant::now();
    {
        let _starting = steps::starting(start.clone());
        world
            .sessions
            .link_of_a_start_in_a_test()
            .expect("held, its code sent");
    }
    let whole = began.elapsed();
    watching.0.store(true, std::sync::atomic::Ordering::Relaxed);
    let longest_quiet = watching.1.join().unwrap();
    let took = world.taken.took.lock().unwrap().clone();
    let take: std::time::Duration = took.iter().sum();

    eprintln!(
        "measured #3070: {mib} MiB repository, {bundle_mib} MiB bundle ({} MiB carried), \
         git bundle {bundled:?}, whole send {whole:?}, runner's take {take:?}, \
         longest with nothing moving mid-send {longest_quiet:?}",
        world.taken.bytes() >> 20
    );
    assert!(
        world.taken.bytes() >> 20 >= (mib as u64) * 9 / 10,
        "it all went"
    );
}

/// **A send, a start's or ahead, or a move the runner may have taken is never said as one that
/// did not reach it** (#8550): its link ended once every byte had gone, so the runner has the
/// whole of it.
#[test]
fn a_send_or_a_move_the_runner_may_have_taken_never_says_it_did_not_reach_it() {
    use crate::hostedsessions::NotSent;
    let reached = NotSent {
        reached: true,
        ..NotSent::from("the link is closed".to_owned())
    };

    let ahead = crate::runnercode::not_sent("workspaces/app/web", &reached);
    let moved = crate::runnercode::not_moved("workspaces/app/web", &reached);

    assert!(!ahead.contains("did not reach"), "{ahead}");
    assert!(ahead.contains("went to the runner whole"), "{ahead}");
    assert!(!moved.contains("did not move"), "{moved}");
    assert!(moved.contains("went to the runner whole"), "{moved}");
}

/// **A send, a start's or ahead, or a move that came short says it did not reach the runner**
/// (#8550's guard).
#[test]
fn a_send_or_a_move_that_came_short_says_it_did_not_reach_the_runner() {
    use crate::hostedsessions::NotSent;
    let short = NotSent::from("the link is closed".to_owned());

    let ahead = crate::runnercode::not_sent("workspaces/app/web", &short);
    let moved = crate::runnercode::not_moved("workspaces/app/web", &short);

    assert!(ahead.contains("did not reach the runner"), "{ahead}");
    assert!(moved.contains("did not move to the runner"), "{moved}");
}

/// **A send made again whole whose link ends once every byte has gone keeps that the runner may
/// have taken it** (#8550, #8679): the send that left out what the runner held is refused, the
/// one made whole all goes and its link ends, and it is the second's word that is kept.
#[test]
fn a_send_made_again_whole_keeps_that_the_runner_may_have_taken_it() {
    use crate::hostedsessions::NotSent;
    use purlis_core::codelink::Cut;
    let have = ["0123".to_owned()];
    let mut sends = 0;

    let answered: Result<(), NotSent> = super::whole_if_refused(&have, Cut::Whole, |have, _| {
        sends += 1;
        Err(if have.is_empty() {
            NotSent {
                reached: true,
                ..NotSent::from("the link is closed".to_owned())
            }
        } else {
            NotSent {
                refused: true,
                ..NotSent::from("a prerequisite is missing".to_owned())
            }
        })
    });

    let not_sent = answered.unwrap_err();
    assert_eq!(sends, 2);
    assert!(not_sent.reached, "{not_sent:?}");
    assert!(!not_sent.refused, "{not_sent:?}");
}

/// A runner's host that notes the number of each code transfer it is asked to take, and is
/// otherwise `inner`.
#[derive(Clone)]
struct NotingTransfers {
    inner: Hosting,
    transfers: Arc<std::sync::Mutex<Vec<u64>>>,
}

impl purlis_host::protocol::session::Host for NotingTransfers {
    async fn call(
        &self,
        command: purlis_host::protocol::session::Command,
        peer: &purlis_host::protocol::session::Peer,
    ) -> Result<purlis_host::protocol::session::Answer, Refusal> {
        if let purlis_host::protocol::session::Command::TakeCode { transfer, .. } = &command {
            self.transfers.lock().unwrap().push(*transfer);
        }
        self.inner.call(command, peer).await
    }

    async fn elicits_a_secret(&self, chat: &str, ask: &str) -> bool {
        self.inner.elicits_a_secret(chat, ask).await
    }

    async fn link_ended(&self, peer: &purlis_host::protocol::session::Peer) {
        self.inner.link_ended(peer).await;
    }

    fn answered(&self, word: &'static str, waited: std::time::Duration, ran: std::time::Duration) {
        self.inner.answered(word, waited, ran);
    }

    async fn subscribe(
        &self,
        since: purlis_host::protocol::session::Since,
        peer: &purlis_host::protocol::session::Peer,
    ) -> Result<tokio::sync::mpsc::Receiver<purlis_host::protocol::session::Pushed>, Refusal> {
        self.inner.subscribe(since, peer).await
    }
}

/// What a test's log holds, as the window's log would.
#[derive(Clone, Default)]
struct Logged(Arc<std::sync::Mutex<Vec<u8>>>);

impl std::io::Write for Logged {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl<'a> tracing_subscriber::fmt::MakeWriter<'a> for Logged {
    type Writer = Logged;
    fn make_writer(&'a self) -> Logged {
        self.clone()
    }
}

/// **The window logs, for each transfer it starts, the pool's kind and the runner's** (#9338,
/// D9.1, D9.2): only the desktop knows them, so its line is what says whether a send that died
/// went to a fresh, kept or successor runner, and of which kind of pool, joined to the runner's
/// own lines by the transfer number they all carry.
#[test]
fn a_send_logs_its_pool_and_runner_kind() {
    let world = World::new();
    let config = tempfile::tempdir().unwrap();
    let path = purlis_core::machine::dir(config.path()).join(purlis_core::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(
        &path,
        serde_json::json!({
            "version": 1,
            "pools": [{
                "name": "builds",
                "kind": "docker",
                "image": "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            }],
            "runners": [],
        })
        .to_string(),
    )
    .unwrap();
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    }
    let runner = NotingTransfers {
        inner: Hosting::running_with(
            crate::sessionhost::Composes::as_the_tests_ship(),
            StandIns::default(),
        )
        .keeping_projects_in(world.projects.clone())
        .moving_code_with(purlis_core::codelink::Moves::in_home(
            world.projects.parent().unwrap().to_path_buf(),
        )),
        transfers: Arc::default(),
    };
    let window = crate::hostedsessions::tests::in_memory_with_a_runner(
        runner.inner.clone(),
        runner.clone(),
        world.runtime(),
    );
    window.runners_in(config.path().to_path_buf());
    // A runner of its own: whether this run moved code with a runner before is the process's,
    // and no other test sends to this one.
    let sessions = HostedSessions::on_a_pools_runner(
        window.to_a_pool("builds/fresh-9338000000000001"),
        &world.root,
    );
    let logged = Logged::default();
    let _logging = tracing::subscriber::set_default(
        tracing_subscriber::fmt()
            .with_writer(logged.clone())
            .with_ansi(false)
            .with_max_level(tracing::Level::INFO)
            .finish(),
    );

    sessions
        .link_of_a_start_in_a_test()
        .expect("held, its code sent");

    let asked = runner.transfers.lock().unwrap().clone();
    assert!(!asked.is_empty(), "the runner was sent the code");
    let said = String::from_utf8_lossy(&logged.0.lock().unwrap()).into_owned();
    for transfer in asked {
        let line = said
            .lines()
            .find(|line| {
                line.contains("purlis::code_transfer")
                    && line
                        .split_whitespace()
                        .any(|word| word == format!("transfer={transfer}"))
            })
            .unwrap_or_else(|| panic!("no line of transfer {transfer} in:\n{said}"));
        assert!(line.contains("pool_kind=\"docker\""), "{line}");
        assert!(line.contains("runner_kind=\"fresh\""), "{line}");
        let run = line
            .split_whitespace()
            .find_map(|word| word.strip_prefix("run="))
            .unwrap_or_else(|| panic!("no run in {line}"));
        assert!(
            run.len() == 17
                && run.starts_with('r')
                && run[1..].bytes().all(|byte| byte.is_ascii_hexdigit()),
            "{line}"
        );
    }
    let started: Vec<&str> = said
        .lines()
        .filter(|line| line.contains("this window started a code transfer"))
        .collect();
    for (at, line) in started.iter().enumerate() {
        assert_eq!(
            line.contains("transferred_before=false"),
            at == 0,
            "only this run's first transfer with the runner reads as its first: {line}"
        );
    }
}

/// **A transfer's kinds, row by row** (#9338): each kind of pool and of runner the window's line
/// names, read from one `runners.json`: `fresh` by the runner's name only, never the pool's, and
/// `unknown` where the file cannot be read or keeps no such pool or runner.
#[cfg(unix)]
#[test]
fn a_transfer_names_each_kind_of_pool_and_runner() {
    use std::os::unix::fs::PermissionsExt as _;
    const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";
    let runner = |name: &str, n: u8| {
        serde_json::json!({
            "name": name, "pool": "docker", "container": format!("{n:x}").repeat(64),
            "image": IMAGE, "user": "10001:10001", "home": "/nonexistent-home/purlis",
            "device": format!("01JB0RUNNER000000000000000{n}"),
            "key": format!("{n}{n}").repeat(32), "paired": 1,
        })
    };
    let mut successor = runner("builds-01234567", 2);
    successor["of"] = "builds".into();
    let file = serde_json::json!({
        "version": 1,
        "pools": [
            { "name": "builds", "kind": "docker", "image": IMAGE },
            { "name": "fresh-builds", "kind": "docker", "image": IMAGE },
            {
                "name": "remote", "kind": "remote-docker", "image": IMAGE,
                "route": "ssh://me@runners.example/var/run/docker.sock",
                "pin": {
                    "hostKey": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
                    "engine": "engine-b",
                },
            },
            {
                "name": "team", "kind": "cluster", "kubeconfig": "/nonexistent-home/.kube/config",
                "context": "team", "pool": "default", "namespace": "ada",
                "operatorKey": format!("ed25519:{}", "ab".repeat(32)),
                "cluster": "3e9a4b2c-7d10-4f5e-8a6b-9c0d1e2f3a4b",
                "holds": ["/opt/homebrew/bin/kubectl"],
            },
        ],
        "runners": [
            runner("builds", 1),
            successor,
            runner("fresh-builds", 3),
            runner("remote", 4),
            {
                "name": "team", "pool": "cluster", "namespace": "ada", "claim": "team-1",
                "claimUid": "6f1c2b8e-0f43-4c2e-9d7a-1b2c3d4e5f60",
                "requester": "ada@example.com", "pod": "team-1",
                "device": "01JB0RUNNER0000000000000005", "key": "55".repeat(32),
                "paired": 1_800_000_000_u64,
            },
        ],
    });
    let keep = |config: &Path, text: &str| {
        let path = purlis_core::machine::dir(config).join(purlis_core::machine::RUNNERS_FILE);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    };
    let kept = tempfile::tempdir().unwrap();
    keep(kept.path(), &file.to_string());
    let unreadable = tempfile::tempdir().unwrap();
    keep(unreadable.path(), "not as purlis writes it");
    let bound = |pool: &'static str, runner: &'static str| super::Bound { pool, runner };

    let rows = [
        (
            "kept",
            Some(kept.path()),
            Some("builds"),
            Some("builds"),
            bound("docker", "kept"),
        ),
        (
            "successor",
            Some(kept.path()),
            Some("builds"),
            Some("builds-01234567"),
            bound("docker", "successor"),
        ),
        (
            "fresh",
            Some(kept.path()),
            Some("team/fresh-01m7hnda"),
            None,
            bound("cluster", "fresh"),
        ),
        (
            "cluster",
            Some(kept.path()),
            Some("team"),
            None,
            bound("cluster", "kept"),
        ),
        (
            "remote-docker",
            Some(kept.path()),
            Some("remote"),
            None,
            bound("remote-docker", "kept"),
        ),
        (
            "a pool named fresh-",
            Some(kept.path()),
            Some("fresh-builds"),
            None,
            bound("docker", "kept"),
        ),
        (
            "a runner not kept",
            Some(kept.path()),
            Some("builds"),
            Some("builds-gone"),
            bound("docker", "unknown"),
        ),
        (
            "a pool not kept",
            Some(kept.path()),
            Some("gone"),
            None,
            bound("unknown", "unknown"),
        ),
        (
            "an unreadable runners.json",
            Some(unreadable.path()),
            Some("builds"),
            Some("builds-01234567"),
            bound("unknown", "unknown"),
        ),
        (
            "a link to no pool",
            Some(kept.path()),
            None,
            None,
            bound("none", "none"),
        ),
    ];
    assert_eq!(
        purlis_core::runners::pools(kept.path())
            .expect("the file is read as written")
            .len(),
        3
    );
    for (row, pools_in, named, reached, expected) in rows {
        assert_eq!(super::bound_of(pools_in, named, reached), expected, "{row}");
    }
}

/// **A runner this run moved code with reads so, and one made again under its name does not**
/// (#9338): the window tells them apart by the runner and the key its host proved.
#[test]
fn a_runner_made_again_under_its_name_reads_as_not_transferred_before() {
    let before =
        |reached| super::transferred_before(super::transferred_with(reached, Some("builds"), None));
    assert!(!before(Some("builds/builds@9338aa")), "the first send");
    assert!(before(Some("builds/builds@9338aa")), "the second");
    assert!(
        !before(Some("builds/builds@9338bb")),
        "the runner made again, its key new"
    );
    assert_eq!(
        super::transferred_with(None, Some("builds/fresh-9338"), Some("builds")),
        "builds/fresh-9338",
        "a link whose host said nothing is told by its name"
    );
}

/// **A task's commits are written here only from a pool on this machine** (#9608): a Docker pool
/// on another machine moves nothing, whatever engine this machine has.
#[cfg(unix)]
#[test]
fn a_tasks_commits_come_home_only_from_a_pool_on_this_machine() {
    use std::os::unix::fs::PermissionsExt as _;
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));
    let runner = |name: &str, n: u8| {
        serde_json::json!({
            "name": name, "pool": "docker", "container": format!("{n:x}").repeat(64),
            "image": image, "user": "10001:10001", "home": "/nonexistent-home/purlis",
            "device": format!("01JB0RUNNER000000000000000{n}"),
            "key": format!("{n}{n}").repeat(32), "paired": 1,
        })
    };
    let file = serde_json::json!({
        "version": 1,
        "pools": [
            { "name": "builds", "kind": "docker", "image": image },
            {
                "name": "remote", "kind": "remote-docker", "image": image,
                "route": "ssh://me@runners.example/var/run/docker.sock",
                "pin": {
                    "hostKey": "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
                    "engine": "engine-b",
                },
            },
        ],
        "runners": [runner("builds", 1), runner("remote", 2)],
    });
    let config = tempfile::tempdir().unwrap();
    let path = purlis_core::machine::dir(config.path()).join(purlis_core::machine::RUNNERS_FILE);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, file.to_string()).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o600)).unwrap();
    let here = || Ok(std::path::PathBuf::from("/var/run/docker.sock"));

    assert!(super::comes_home_from(here(), config.path(), "builds"));
    assert!(!super::comes_home_from(here(), config.path(), "remote"));
    // No pool's name can differ from another's by case alone, which would share its refs on a
    // disk that ignores it.
    assert!(purlis_core::runners::usable_pool_name("Builds").is_err());

    // Nor is a branch noted as running on a pool its commits may not come home from, and a note
    // from an earlier run on one they may is taken away.
    let repo = tempfile::tempdir().unwrap();
    let git = |args: &[&str]| {
        let done = purlis_core::forklock::output(
            Command::new("git")
                .current_dir(repo.path())
                .args(["-c", "user.name=T", "-c", "user.email=t@example.invalid"])
                .args(["-c", "commit.gpgsign=false"])
                .args(args),
        )
        .unwrap();
        assert!(done.status.success(), "git {args:?}");
        String::from_utf8(done.stdout).unwrap()
    };
    git(&["init", "-q", "-b", "task"]);
    git(&["commit", "-q", "--allow-empty", "-m", "one"]);
    let marks = || git(&["for-each-ref", "--format=%(refname)", "refs/purlis"]);
    super::notes_the_run(here(), config.path(), repo.path(), "builds", "task").unwrap();
    assert_eq!(marks().trim(), "refs/purlis/at-runner/builds/task");
    super::notes_the_run(here(), config.path(), repo.path(), "remote", "task").unwrap();
    assert_eq!(marks().trim(), "");
}

/// **A chat's request is answered while a code send to a runner goes on** (#9612): the window's
/// hold of the project is not kept across the send, so what asks for the link meanwhile
/// (a dispatch, a list, a close) is answered as it is when nothing is sent, not when the send ends.
#[test]
fn a_request_for_the_link_is_answered_while_a_code_send_goes_on() {
    let world = Arc::new(World::new());
    world.sessions.hold().expect("held on the runner");
    world.taken.hold();
    let sending = {
        let world = Arc::clone(&world);
        std::thread::spawn(move || world.sessions.hold_with_the_code())
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while world.taken.begun.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "the runner never began the take"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    let (answered, asked) = std::sync::mpsc::channel();
    {
        let world = Arc::clone(&world);
        std::thread::spawn(move || {
            let _ = answered.send(world.sessions.link_in_a_test().map(|_| ()));
        });
    }
    let meanwhile = asked.recv_timeout(std::time::Duration::from_secs(5));
    world.taken.let_go();
    sending.join().unwrap().expect("the send ended");

    assert_eq!(
        meanwhile,
        Ok(Ok(())),
        "a request for the link waited for the send to end"
    );
}

/// **A hold made again while a code send goes on does not mark the new hold's code sent** (#9612):
/// the relay holds the project on the runner after the one gone, which has none of what the send
/// carried, so the send that ends after it is made again and the next start skips nothing the new
/// runner lacks.
#[test]
fn a_hold_made_again_during_a_code_send_is_sent_the_code_again() {
    let world = Arc::new(World::new());
    world.sessions.hold().expect("held on the runner");
    world.taken.hold();
    let sending = {
        let world = Arc::clone(&world);
        std::thread::spawn(move || world.sessions.hold_with_the_code())
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    while world.taken.begun.load(std::sync::atomic::Ordering::SeqCst) == 0 {
        assert!(
            std::time::Instant::now() < deadline,
            "the runner never began the take"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }

    // A runner of the hold goes: the next request holds the project again, on the same link.
    let config = tempfile::tempdir().unwrap();
    world
        .sessions
        .a_runner_of_the_hold_goes_in_a_test(config.path());
    world.sessions.link_in_a_test().expect("held again");
    let asked = world.taken.heads_asked();
    world.taken.let_go();
    sending.join().unwrap().expect("the send ended");
    World::starts_in_app(&world.sessions).expect("the next start");

    assert!(
        world.taken.heads_asked() > asked,
        "the code was not sent again to the hold made after the send began"
    );
}

/// R-037, R-042 (#9347): a send made while the runner's link is down waits for `link_back`, and
/// the code is taken over the new link, with nothing sent again by the person.
#[tokio::test(start_paused = true)]
async fn a_send_made_while_the_link_is_down_waits_for_link_back_and_is_taken() {
    let world = World::on_paused_time().await;
    world
        .on_the_window(|world| World::starts_in_app(&world.sessions))
        .await
        .unwrap()
        .expect("sent");
    let before = world.taken.bundles();
    committed(&world.root.join("workspaces/app/web"), "new", "one\n");

    // Over the link already held: a hold made while the link is down is refused at once, so a
    // start made here would pass or fail by whether the window had heard yet.
    let (link, project) = world.sessions.link_in_a_test().expect("held");
    world.faults.cuts_the_link();
    let sending = world.on_the_window(move |world| {
        super::send_workspace(
            &link,
            &project,
            &world.root,
            "app",
            None,
            &Default::default(),
        )
    });
    // Real time, as the window's own thread waits in it: paused time stands still meanwhile.
    tokio::task::spawn_blocking(|| std::thread::sleep(std::time::Duration::from_secs(1)))
        .await
        .unwrap();
    assert!(!sending.is_finished(), "it waits for the link");
    world.faults.links_again().await;

    sending.await.unwrap().expect("sent");
    assert!(world.taken.bundles() > before);
}

/// **A runner that refused a send for history below its own cut is sent it cut beside what it
/// holds** (#10411), and whole only where that is refused too; one that lacks a commit it said it
/// held is sent it whole at once.
#[test]
fn a_send_refused_for_history_below_a_cut_goes_beside_it_before_it_goes_whole() {
    use crate::hostedsessions::NotSent;
    use purlis_core::codelink::Cut;
    let tip = "953ec40d20f02dbd1883899814e3e72e185f24b7".to_owned();
    let below = "0d1d7fc32e5a947fbd92ee598033d85bfc445a50".to_owned();
    let have = [tip.clone()];
    let lacks = |oid: &String| NotSent {
        refused: true,
        code: "missing_base".to_owned(),
        lacks: vec![oid.clone()],
        ..NotSent::from("lacks a commit".to_owned())
    };
    let sends = |lacking: &String, lands: usize| {
        let mut sent = Vec::new();
        let answered = super::whole_if_refused(&have, Cut::Tips, |have, cut| {
            sent.push((have.len(), cut));
            if sent.len() == lands {
                Ok(())
            } else {
                Err(lacks(lacking))
            }
        });
        assert_eq!(answered, Ok(()));
        sent
    };

    assert_eq!(sends(&below, 2), [(1, Cut::Tips), (1, Cut::TipsBesideHeld)]);
    assert_eq!(
        sends(&below, 3),
        [(1, Cut::Tips), (1, Cut::TipsBesideHeld), (0, Cut::Tips)]
    );
    assert_eq!(
        sends(&tip, 2),
        [(1, Cut::Tips), (0, Cut::Tips)],
        "nothing is known of what it holds"
    );
}

/// The bytes the clone's shared file holds in the tests of chats that start together: far past
/// any difference between their branches, and past the two MiB a start says.
const SHARED_BYTES: usize = 3 << 20;

/// The clone those chats stand on.
const WEB: &str = "workspaces/app/web";

impl World {
    /// **`many` branches of the clone `web`, each with a commit of its own**, cut from a `main`
    /// that holds a large file, and one left behind at `main` itself: what dispatches started
    /// together stand on. Each by its name and tip.
    fn sibling_branches(&self, many: usize) -> Vec<(String, String)> {
        let web = self.root.join("workspaces/app/web");
        git(&web, &["checkout", "-q", "main"]);
        std::fs::write(web.join("shared.bin"), noise(SHARED_BYTES)).unwrap();
        git(&web, &["add", "shared.bin"]);
        git(&web, &["commit", "-q", "-m", "shared"]);
        let mut branches = Vec::new();
        for at in 0..many {
            let name = format!("task-{at}");
            git(&web, &["checkout", "-q", "-b", &name, "main"]);
            let tip = committed(&web, &format!("{name}.rs"), "fn work() {}\n");
            branches.push((name, tip));
        }
        git(&web, &["checkout", "-q", "fix-login"]);
        branches
    }

    /// **A chat's start that sends `branch` of `web`**, as its branch folder's is sent, on a thread
    /// of its own and knowing nothing of what the runner holds: its Start, and what it said.
    fn starts_sending(
        self: &Arc<Self>,
        branch: &str,
    ) -> (
        purlis_session_protocol::steps::StartId,
        std::thread::JoinHandle<Result<(), String>>,
    ) {
        let branch = branch.to_owned();
        self.starts(move |world, link, project| {
            let sent = Sent::default();
            super::send_branch(link, project, &world.root, "app", "web", &branch, &sent)
        })
    }

    /// **A chat's start that sends the clone `web` with its checkout**, as [`Self::starts_sending`]
    /// sends a branch of it.
    fn starts_sending_web(
        self: &Arc<Self>,
    ) -> (
        purlis_session_protocol::steps::StartId,
        std::thread::JoinHandle<Result<(), String>>,
    ) {
        self.starts(|world, link, project| {
            let sent = Sent::default();
            super::send(link, project, &world.root, WEB, &sent)
        })
    }

    /// **Its links keep the bundles of their sends**, `most` bytes of them where a test says, as one
    /// to a pool does.
    fn keeps_code(&self, most: Option<u64>) {
        let store = purlis_core::codelink::kept::Store::at(self.root.join("../kept-code"));
        self.faults.keeps_code_in(match most {
            Some(most) => store.at_most(most),
            None => store,
        });
    }

    /// **The clone `web`'s send with its checkout runs out of its time**, a start that `waits`
    /// begins having waited on it: what each said.
    fn runs_out_under_web(
        self: &Arc<Self>,
        waits: impl FnOnce(
            &Arc<Self>,
        ) -> (
            purlis_session_protocol::steps::StartId,
            std::thread::JoinHandle<Result<(), String>>,
        ),
    ) -> (Result<(), String>, Result<(), String>) {
        self.taken.hold();
        let (first, sending) = self.starts_sending_web();
        once_it(&first, |now| {
            now.name == "code_send" && now.moved.is_some_and(|(moved, of)| moved == of)
        });
        let (second, waiting) = waits(self);
        once_it(&second, |now| now.name == "code_wait");
        self.taken.runs_out_next();
        self.taken.let_go();
        (sending.join().unwrap(), waiting.join().unwrap())
    }

    /// A start on a thread of its own, sending as `sends` does.
    fn starts(
        self: &Arc<Self>,
        sends: impl FnOnce(&World, &crate::hostedsessions::HostLink, &str) -> Result<(), String>
        + Send
        + 'static,
    ) -> (
        purlis_session_protocol::steps::StartId,
        std::thread::JoinHandle<Result<(), String>>,
    ) {
        let start = purlis_session_protocol::steps::StartId::mint();
        let (world, of) = (Arc::clone(self), start.clone());
        let sending = std::thread::spawn(move || {
            let _start = purlis_session_protocol::steps::starting(of);
            let (link, project) = world.sessions.link_in_a_test()?;
            sends(&world, &link, &project)
        });
        (start, sending)
    }
}

/// Where `start` has got to, once that `is` so.
fn once_it(
    start: &purlis_session_protocol::steps::StartId,
    is: impl Fn(&purlis_session_protocol::steps::Now) -> bool,
) -> purlis_session_protocol::steps::Now {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(9);
    loop {
        let now = purlis_session_protocol::steps::now_for(start);
        if let Some(now) = now.filter(&is) {
            return now;
        }
        assert!(std::time::Instant::now() < deadline, "it stands at {now:?}");
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// #10411: **chats that start together on a runner without the project cause one whole send**,
/// each on a branch of its own. While it goes, every other start says it waits on it and how far
/// it has got; then each sends its difference alone, and the runner holds every branch.
#[test]
fn chats_that_start_together_on_a_fresh_runner_cause_one_whole_send() {
    let world = Arc::new(World::new());
    let mut branches = world.sibling_branches(3);
    let web = world.root.join("workspaces/app/web");
    // Behind the others: a commit in the history of whatever goes first, but no tip of it.
    branches.push(("main".to_owned(), git(&web, &["rev-parse", "main"])));
    world.sessions.hold_with_the_code().expect("held");
    let before = world.taken.bundles();
    world.taken.hold();

    let (first, sending) = world.starts_sending(&branches[0].0);
    let whole = once_it(&first, |now| {
        now.name == "code_send" && now.moved.is_some_and(|(moved, of)| moved == of)
    });
    let waiting: Vec<_> = branches[1..]
        .iter()
        .map(|(branch, _)| world.starts_sending(branch))
        .collect();
    for (start, _) in &waiting {
        let now = once_it(start, |now| now.name == "code_wait" && now.moved.is_some());
        assert_eq!(
            now.moved, whole.moved,
            "it says how far the other's has got"
        );
        assert!(now.left.is_some(), "and when that gives up");
    }
    world.taken.let_go();

    sending.join().unwrap().expect("sent whole");
    for (_, sending) in waiting {
        sending.join().unwrap().expect("sent its difference");
    }
    let there = world.kept().join("workspaces/app/web");
    for (branch, tip) in &branches {
        let held = git(&there, &["rev-parse", &format!("refs/heads/{branch}")]);
        assert_eq!(&held, tip, "{branch}");
    }
    let went = world.taken.bundles.lock().unwrap()[before..].to_vec();
    let (whole, differences): (Vec<u64>, Vec<u64>) = went
        .iter()
        .partition(|bytes| **bytes >= SHARED_BYTES as u64);
    assert_eq!(whole.len(), 1, "one whole send: {went:?}");
    assert!(
        differences.iter().all(|bytes| *bytes < 64 << 10),
        "each other sent its difference alone: {went:?}"
    );
}

/// #10411: **the pool's Longest code send bounds a start's own send, never its wait** for another
/// chat's: once it has the slot, its send has the whole of that time.
#[test]
fn a_starts_wait_for_another_chats_send_is_no_part_of_its_own_sends_time() {
    let world = Arc::new(World::new());
    let branches = world.sibling_branches(1);
    world.sessions.hold_with_the_code().expect("held");
    let (link, project) = world.sessions.link_in_a_test().expect("held");
    let waited = std::time::Duration::from_secs(6);

    let mut started = None;
    super::in_its_slot(
        &link,
        &project,
        "workspaces/app/web",
        super::Sends::WithoutKeeping,
        super::not_sent,
        |_| {
            let (start, sending) = world.starts_sending(&branches[0].0);
            once_it(&start, |now| now.name == "code_wait");
            std::thread::sleep(waited);
            world.taken.hold();
            started = Some((start, sending));
            Ok(())
        },
    )
    .expect("the slot was free");
    let (start, sending) = started.expect("it started");

    let now = once_it(&start, |now| now.name == "code_send" && now.left.is_some());
    let spent = link.code_send_time() - now.left.expect("its time left");
    world.taken.let_go();
    sending.join().unwrap().expect("sent");
    assert!(spent < waited, "{spent:?} of its time was gone as it began");
}

/// #10463: a kept bundle is found by the next start only where it is of the way that start sends
/// first. One made again whole, after the runner refused what it held left out, ends a start of the
/// same work too: that start would begin as the first did, and let go of what is kept.
#[test]
fn a_kept_bundle_of_a_send_made_again_whole_goes_to_no_start_that_waited() {
    use crate::hostedsessions::NotSent;
    use purlis_core::codelink::Cut;
    use purlis_core::poollimits::{self, LimitId};
    let world = World::new();
    world.sessions.hold_with_the_code().expect("held");
    let (link, project) = world.sessions.link_in_a_test().expect("held");
    let web = world.root.join(WEB);
    let sends = super::Sends::WithCheckout;
    let hit = LimitId::CodeSendTime.limit().waited(20, None);

    // The start that waited on a send told that the runner holds `have`: whole, it runs out.
    let waited_on = |have: &[String]| {
        let start = purlis_session_protocol::steps::StartId::mint();
        std::thread::scope(|threads| {
            let mut waiting = None;
            let ended = super::in_its_slot(&link, &project, WEB, sends, super::not_sent, |slot| {
                let of = start.clone();
                let (link, project) = (&link, &project);
                waiting = Some(threads.spawn(move || {
                    let _start = purlis_session_protocol::steps::starting(of);
                    super::in_its_slot(link, project, WEB, sends, super::not_sent, |_| Ok(()))
                }));
                once_it(&start, |now| now.name == "code_wait");
                let leaves = || super::Leaves::ItsBundle;
                super::sent_in_its_slot(slot, leaves, &web, have, Cut::Tips, |have, _| {
                    Err::<(), _>(if have.is_empty() {
                        NotSent {
                            refused: true,
                            code: "out_of_time".to_owned(),
                            ..NotSent::from(poollimits::hit_on("lab", hit))
                        }
                    } else {
                        NotSent {
                            refused: true,
                            code: "missing_base".to_owned(),
                            ..NotSent::from("lacks a commit".to_owned())
                        }
                    })
                })
                .map_err(String::from)
            });
            assert!(ended.is_err());
            waiting.expect("it started").join().unwrap()
        })
    };

    assert_eq!(waited_on(&[]), Ok(()), "it goes on from what is kept");
    let here = git(&web, &["rev-parse", "HEAD"]);
    waited_on(&[here]).expect_err("nothing kept is of use to it");
}

/// #10411: **a whole send that hits the pool's Longest code send ends the start that waited on
/// it**, which sends nothing and offers the same raise; one that failed on no limit, as where its
/// link stayed down, hands the slot on.
#[test]
fn a_start_waiting_on_a_whole_send_that_hits_the_limit_ends_with_it_and_offers_the_raise() {
    use crate::hostedsessions::NotSent;
    use purlis_core::codelink::Cut;
    use purlis_core::poollimits::{self, LimitId};
    let world = World::new();
    world.sessions.hold_with_the_code().expect("held");
    let (link, project) = world.sessions.link_in_a_test().expect("held");
    let rel = "workspaces/app/web";
    let hit = LimitId::CodeSendTime.limit().waited(20, None);

    let web = world.root.join(rel);
    let sends = super::Sends::WithoutKeeping;

    // What the other start's send says, told that the runner holds `have`, and what the start that
    // waited on it then gets.
    let waits_on = |have: &[String], other: &dyn Fn() -> NotSent| {
        let start = purlis_session_protocol::steps::StartId::mint();
        std::thread::scope(|threads| {
            let mut waiting = None;
            let ended = super::in_its_slot(&link, &project, rel, sends, super::not_sent, |slot| {
                let of = start.clone();
                let (link, project) = (&link, &project);
                waiting = Some(threads.spawn(move || {
                    let _start = purlis_session_protocol::steps::starting(of);
                    poollimits::attempt(|| {
                        super::in_its_slot(link, project, rel, sends, super::not_sent, |_| Ok(()))
                    })
                }));
                once_it(&start, |now| now.name == "code_wait");
                let leaves = || super::Leaves::Nothing;
                super::sent_in_its_slot(slot, leaves, &web, have, Cut::Tips, |_, _| {
                    Err::<(), _>(other())
                })
                .map_err(String::from)
            });
            assert!(ended.is_err());
            waiting.expect("it started").join().unwrap()
        })
    };

    let runs_out = || NotSent {
        refused: true,
        code: "out_of_time".to_owned(),
        ..NotSent::from(poollimits::hit_on("lab", hit))
    };
    let (ended, refused) = waits_on(&[], &runs_out);
    let said = ended.expect_err("it would run out the same way");
    assert!(said.contains("another chat was sending it"), "{said}");
    assert!(said.contains(&hit.said()), "{said}");
    let refused = refused.expect("the limit to raise");
    assert_eq!((refused.pool.as_str(), refused.hits), ("lab", vec![hit]));

    let (ended, refused) = waits_on(&[], &|| NotSent::from("the link is down".to_owned()));
    assert_eq!((ended, refused), (Ok(()), None), "it has the slot");

    // #10440: whole is what left nothing out, whatever the runner said it holds.
    let not_here = "f".repeat(40);
    let (ended, _) = waits_on(std::slice::from_ref(&not_here), &runs_out);
    ended.expect_err("a commit this clone does not hold leaves nothing out");
    let here = git(&web, &["rev-parse", "HEAD"]);
    let (ended, refused) = waits_on(&[not_here, here], &runs_out);
    assert_eq!(
        (ended, refused),
        (Ok(()), None),
        "it was a difference alone"
    );
}

/// #10411: a real send of a branch, whose bundle is not kept, that the runner gives up as out of
/// its time ends the start that waited on it: one bundle went, and both name the limit.
#[test]
fn a_branchs_send_out_of_its_time_ends_the_start_that_waited_on_it() {
    let world = Arc::new(World::of_pool("builds"));
    let branches = world.sibling_branches(2);
    world.keeps_code(None);
    world.sessions.hold_with_the_code().expect("held");
    let before = world.taken.bundles();
    world.taken.hold();

    let (first, sending) = world.starts_sending(&branches[0].0);
    once_it(&first, |now| {
        now.name == "code_send" && now.moved.is_some_and(|(moved, of)| moved == of)
    });
    let (second, waiting) = world.starts_sending(&branches[1].0);
    once_it(&second, |now| now.name == "code_wait");
    world.taken.runs_out_next();
    world.taken.let_go();

    let first = sending.join().unwrap().expect_err("it ran out");
    let second = waiting.join().unwrap().expect_err("it would run out too");
    assert!(second.contains("another chat was sending it"), "{second}");
    for said in [&first, &second] {
        assert!(said.contains("Longest code send"), "{said}");
    }
    assert_eq!(world.taken.bundles() - before, 1, "the second sent nothing");
}

/// #10411: a real send of a clone with its checkout keeps its bundle, so one out of its time
/// hands the slot on, and the start that waited goes on from what is kept and lands: the code
/// goes to the runner once between them.
#[test]
fn a_clones_send_out_of_its_time_hands_the_slot_on_as_its_bundle_is_kept() {
    let world = Arc::new(World::of_pool("builds"));
    world.sibling_branches(1);
    git(&world.root.join(WEB), &["checkout", "-q", "task-0"]);
    world.keeps_code(None);
    world.sessions.hold_with_the_code().expect("held");
    let (before, went) = (world.taken.bundles(), world.faults.went());

    let (first, second) = world.runs_out_under_web(World::starts_sending_web);

    let first = first.expect_err("it ran out");
    assert!(first.contains("Longest code send"), "{first}");
    second.expect("it sent what was left");
    assert_eq!(world.taken.bundles() - before, 2);
    let went = world.faults.went() - went;
    assert!(
        went < 2 * SHARED_BYTES as u64,
        "the second went on from what the first left there: {went} bytes went"
    );
}

/// #10463: a branch's send cannot use the bundle a clone's send with its checkout keeps, so where
/// that one runs out of its time, the start that waited to send a branch ends with it.
#[test]
fn a_clones_send_out_of_its_time_ends_the_start_that_waited_to_send_a_branch() {
    let world = Arc::new(World::of_pool("builds"));
    let branches = world.sibling_branches(2);
    git(&world.root.join(WEB), &["checkout", "-q", "task-0"]);
    world.keeps_code(None);
    world.sessions.hold_with_the_code().expect("held");
    let before = world.taken.bundles();

    let (first, second) = world.runs_out_under_web(|world| world.starts_sending(&branches[1].0));

    first.expect_err("it ran out");
    let second = second.expect_err("it would run out too");
    assert!(second.contains("another chat was sending it"), "{second}");
    assert!(second.contains("Longest code send"), "{second}");
    assert_eq!(world.taken.bundles() - before, 1, "the second sent nothing");
}

/// #10463: a bundle over what this machine keeps at most is not there to go on from, so a send of
/// it that runs out of its time ends the start that waited on it.
#[test]
fn a_bundle_too_large_to_keep_out_of_its_time_ends_the_start_that_waited_on_it() {
    let world = Arc::new(World::of_pool("builds"));
    world.sibling_branches(1);
    git(&world.root.join(WEB), &["checkout", "-q", "task-0"]);
    world.keeps_code(Some(SHARED_BYTES as u64 / 2));
    world.sessions.hold_with_the_code().expect("held");
    let before = world.taken.bundles();

    let (first, second) = world.runs_out_under_web(World::starts_sending_web);

    first.expect_err("it ran out");
    let second = second.expect_err("it would run out too");
    assert!(second.contains("another chat was sending it"), "{second}");
    assert_eq!(world.taken.bundles() - before, 1, "the second sent nothing");
}
