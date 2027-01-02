// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use purlis_core::forge::proxy::{ForgeRepoId, Kind, NoCredentials, RequestHead, TokenKind};
use purlis_core::secrets::keyring::Secret;

use super::*;

const GITHUB_TOKEN: &str = "REAL-github-token-7731";
const GITLAB_TOKEN: &str = "REAL-gitlab-token-5520";

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

// ---- fakes: each stands where a slice that has not merged will ----

/// A listener that makes a socket and a CA file in the run's folder, as A2's will, keeps the
/// handler it was given (the one door a request comes in by), and counts live guards.
#[derive(Default)]
struct FakeListener {
    fail: AtomicBool,
    /// How many binds from now fail before they bind again.
    fail_next: AtomicUsize,
    /// Puts a plain file where the socket goes, for a test that connects to nothing: it then
    /// also runs where a socket may not be bound (a chat's sandbox).
    no_socket: AtomicBool,
    alive: Arc<AtomicUsize>,
    proxies: Mutex<HashMap<String, Arc<ForgeProxy>>>,
}

struct Alive(Arc<AtomicUsize>);
impl Drop for Alive {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
}

impl FakeListener {
    fn proxy_of(&self, run: &str) -> Arc<ForgeProxy> {
        lock(&self.proxies).get(run).expect("a bound run").clone()
    }
}

impl Listener for FakeListener {
    fn bind(
        &self,
        run: &str,
        dir: &Path,
        proxy: Arc<ForgeProxy>,
        _push: Arc<dyn PushGate>,
    ) -> io::Result<Bound> {
        if self.fail.load(Ordering::SeqCst) {
            return Err(io::Error::other("cannot bind"));
        }
        if self
            .fail_next
            .try_update(Ordering::SeqCst, Ordering::SeqCst, |n| n.checked_sub(1))
            .is_ok()
        {
            return Err(io::Error::other("cannot bind, this once"));
        }
        let hosts = proxy.terminable_hosts(&ChatId::new(run));
        assert!(
            !hosts.is_empty(),
            "the listener is told the hosts the CA may name"
        );
        // A real socket, as A2's will be: a path too long for one fails here as it would there.
        let socket = dir.join(SOCKET_NAME);
        let bound: Box<dyn Send + Sync> = if self.no_socket.load(Ordering::SeqCst) {
            Box::new(std::fs::File::create(&socket)?)
        } else {
            #[cfg(unix)]
            let bound = std::os::unix::net::UnixListener::bind(&socket)?;
            #[cfg(not(unix))]
            let bound = std::fs::File::create(&socket)?;
            Box::new(bound)
        };
        std::fs::write(dir.join("ca.pem"), b"PEM")?;
        lock(&self.proxies).insert(run.to_owned(), proxy);
        self.alive.fetch_add(1, Ordering::SeqCst);
        Ok(Bound {
            socket: dir.join(SOCKET_NAME),
            egress_url: "http://127.0.0.1:9/".to_owned(),
            ca: dir.join("ca.pem"),
            ca_pem: "PEM".to_owned(),
            door: std::net::SocketAddr::from(([127, 0, 0, 1], 9)),
            handoff: purlis_core::sandbox::egress::handoff::Secret::random()?,
            hosts,
            guard: Box::new((Alive(self.alive.clone()), bound)),
        })
    }
    fn ready(&self) -> bool {
        !self.fail.load(Ordering::SeqCst)
    }
}

/// A recorded repo: its forge, host and path.
type Recorded3 = (Kind, &'static str, &'static str);
/// A fake sign-in: its kind and token.
type Held = (TokenKind, &'static str);

/// A read of repos held by the test: the read says it began, then waits to be let go.
type HeldRead = (std::sync::mpsc::Sender<()>, std::sync::mpsc::Receiver<()>);

/// A clone a forge serves: its host, its repository path and its folder.
type ServedClone = (String, String, PathBuf);

/// Recorded repos and bindings, by project. **Strict about the host**: it answers for exactly
/// the host it is given, so a host that was not made by `forge_host` finds no account.
#[derive(Default)]
struct FakeRecorded {
    repos: Mutex<HashMap<PathBuf, Vec<Recorded3>>>,
    accounts: Mutex<HashMap<(PathBuf, String), String>>,
    /// The lines the app recorded, oldest first: `(project, chat, branch, tip)`. For one branch
    /// the push line that stands decides, as the real record does; a line with no chat is a
    /// `gone` line that ended it.
    cut: Mutex<Vec<(PathBuf, String, String, String)>>,
    /// Each branch the route asked to forget, as it asked: `(project, chat, branch)`.
    forgot: Mutex<Vec<(PathBuf, String, String)>>,
    /// How long each read of a project's repos takes, as the forge's answers do; none by default.
    reads_for: Mutex<Option<std::time::Duration>>,
    /// Reads of repos under way now, and the most there were at once.
    reading: AtomicUsize,
    most_reading: AtomicUsize,
    /// What each project's read leaves out, as a forge that did not answer it does.
    left_out: Mutex<HashMap<PathBuf, Vec<LeftOut>>>,
    /// A read that waits for the test: it says it has begun on the first channel, then answers
    /// only once the second is sent to (#9833). Taken by the first read that finds it.
    held_read: Mutex<Option<HeldRead>>,
    /// The clone each served repo of a project is confirmed for: host, path and clone.
    clones: Mutex<HashMap<PathBuf, Vec<ServedClone>>>,
    /// The ended chats each sweep was told of ([`Recorded::free_ended`]).
    ended: Mutex<Vec<BTreeSet<String>>>,
    /// The app's own record of who owns a branch, in place of `cut`, where a test sets one.
    real: std::sync::OnceLock<prod::ConfirmedRecorded>,
}

impl FakeRecorded {
    /// `project`'s repo `host`/`path` is confirmed for the clone `clone`.
    fn clone_at(&self, project: &str, host: &str, path: &str, clone: &str) {
        lock(&self.clones)
            .entry(PathBuf::from(project))
            .or_default()
            .push((host.to_owned(), path.to_owned(), PathBuf::from(clone)));
    }

    /// The branches whose last recorded line is `chat`'s.
    fn own_of(&self, chat: &str) -> Vec<String> {
        let lines = lock(&self.cut);
        let mut branches: Vec<String> = Vec::new();
        for (_, _, branch, _) in lines.iter() {
            if !branches.contains(branch) {
                branches.push(branch.clone());
            }
        }
        branches
            .into_iter()
            .filter(|branch| {
                lines
                    .iter()
                    .rev()
                    .find(|(_, _, b, _)| b == branch)
                    .is_some_and(|(_, by, _, _)| by == chat)
            })
            .collect()
    }
    /// The tip `chat` last left on `branch`, as `None` if the last line is not `chat`'s.
    fn tip_of(&self, project: &Path, chat: &str, branch: &str) -> Option<String> {
        lock(&self.cut)
            .iter()
            .rev()
            .find(|(_, _, b, _)| b == branch)
            .filter(|(of, by, _, _)| of == project && by == chat)
            .map(|(_, _, _, tip)| tip.clone())
    }
    /// `chat`'s route made `branch` earlier, and left it at `a` * 40, the id a pushed update names.
    fn cut_for(&self, project: &str, chat: &str, branch: &str) {
        self.cut_at(project, chat, branch, &"a".repeat(40));
    }
    fn cut_at(&self, project: &str, chat: &str, branch: &str, tip: &str) {
        lock(&self.cut).push((
            PathBuf::from(project),
            chat.to_owned(),
            branch.to_owned(),
            tip.to_owned(),
        ));
    }
    fn record(&self, project: &str, repos: Vec<Recorded3>) {
        lock(&self.repos).insert(PathBuf::from(project), repos);
    }
    fn bind(&self, project: &str, host: &str, account: &str) {
        lock(&self.accounts).insert(
            (PathBuf::from(project), host.to_owned()),
            account.to_owned(),
        );
    }
}

impl Recorded for FakeRecorded {
    fn free_ended(&self, _project: &Path, ended: &dyn Fn() -> BTreeSet<String>) {
        lock(&self.ended).push(ended());
    }
    fn own_tip(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<purlis_core::forge::createdbranches::OwnedTip> {
        if let Some(real) = self.real.get() {
            return real.own_tip(project, chat, host, repo_id, branch);
        }
        self.tip_of(project, chat, branch).map(|tip| {
            purlis_core::forge::createdbranches::OwnedTip {
                tip,
                fast_forward_only: false,
                given: false,
            }
        })
    }
    fn standing(
        &self,
        project: &Path,
        chat: &str,
        head: &purlis_core::forge::createdbranches::HeadToMerge<'_>,
        open: &[purlis_core::reopen::Chat],
    ) -> purlis_core::forge::createdbranches::AtMerge {
        use purlis_core::forge::createdbranches::{AtMerge, Standing};
        if let Some(real) = self.real.get() {
            return real.standing(project, chat, head, open);
        }
        AtMerge::unvouched(
            self.own_tip(project, chat, head.host, head.repo_id, head.branch)
                .map_or(Standing::Not(None), Standing::Own),
        )
    }
    fn own_branches(&self, project: &Path, chat: &str, _host: &str, _repo_id: u64) -> Vec<String> {
        self.own_of(chat)
            .into_iter()
            .filter(|branch| self.tip_of(project, chat, branch).is_some())
            .collect()
    }
    fn record_created(&self, project: &Path, chat: &str, created: &[CreatedBranch]) {
        if let Some(real) = self.real.get() {
            return real.record_created(project, chat, created);
        }
        // As the real record: a branch whose repo id the route does not know is not recorded.
        for made in created.iter().filter(|made| made.repo_id.is_some()) {
            lock(&self.cut).push((
                project.to_owned(),
                chat.to_owned(),
                made.branch.clone(),
                made.tip.clone(),
            ));
        }
    }
    fn forget_created(&self, project: &Path, chat: &str, gone: &[CreatedBranch]) {
        for ended in gone {
            lock(&self.forgot).push((project.to_owned(), chat.to_owned(), ended.branch.clone()));
            // As the real record: a `gone` ends only the record of the chat it names.
            if self.tip_of(project, chat, &ended.branch).is_some() {
                lock(&self.cut).push((
                    PathBuf::new(),
                    String::new(),
                    ended.branch.clone(),
                    String::new(),
                ));
            }
        }
    }
    fn name_hold(
        &self,
        project: &Path,
        chat: &str,
        _host: &str,
        _repo_id: u64,
        branch: &str,
    ) -> Option<purlis_core::forge::createdbranches::NameHold> {
        lock(&self.cut)
            .iter()
            .rev()
            .find(|(_, _, b, _)| b == branch)
            .is_some_and(|(of, by, _, _)| !by.is_empty() && (of != project || by != chat))
            .then_some(purlis_core::forge::createdbranches::NameHold::AnothersRecord)
    }
    fn repos(&self, project: &Path) -> Repos {
        let held = lock(&self.held_read).take();
        if let Some((began, go)) = held {
            began.send(()).expect("the test waits for the read");
            go.recv().expect("the test lets the read go");
        }
        let slow = *lock(&self.reads_for);
        if let Some(read) = slow {
            let now = self.reading.fetch_add(1, Ordering::SeqCst) + 1;
            self.most_reading.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(read);
            self.reading.fetch_sub(1, Ordering::SeqCst);
        }
        let allowed = lock(&self.repos)
            .get(project)
            .into_iter()
            .flatten()
            .map(|(kind, host, path)| {
                // As the app's own: a recorded repo carries the forge's id, the record's key.
                AllowedRepo::new(*kind, host, 443, path, "main")
                    .unwrap()
                    .with_forge_id(ForgeRepoId::for_a_test(
                        7_000 + u64::from(*kind == Kind::GitLab),
                    ))
            })
            .collect();
        Repos {
            allowed,
            left_out: lock(&self.left_out)
                .get(project)
                .cloned()
                .unwrap_or_default(),
        }
    }
    fn serving(&self, project: &Path) -> Vec<(String, String)> {
        lock(&self.repos)
            .get(project)
            .into_iter()
            .flatten()
            .map(|(_, host, path)| ((*host).to_owned(), (*path).to_owned()))
            .collect()
    }
    fn serving_clones(&self, project: &Path) -> Vec<ServedClone> {
        lock(&self.clones).get(project).cloned().unwrap_or_default()
    }
    fn account(&self, project: &Path, host: &str) -> Option<String> {
        lock(&self.accounts)
            .get(&(project.to_path_buf(), host.to_owned()))
            .cloned()
    }
}

/// Sign-ins by `(host, account)`; strict about the host, and every read is counted.
#[derive(Default)]
struct FakeSignIns {
    tokens: Mutex<HashMap<(String, String), Held>>,
    failing: Mutex<HashMap<(String, String), SignInState>>,
    asked: Mutex<Vec<(String, String)>>,
}

impl FakeSignIns {
    fn sign_in(&self, host: &str, account: &str, token: &'static str) {
        lock(&self.tokens).insert(
            (host.to_owned(), account.to_owned()),
            (TokenKind::Pat, token),
        );
    }
    fn fail(&self, host: &str, account: &str, state: SignInState) {
        lock(&self.failing).insert((host.to_owned(), account.to_owned()), state);
    }
    fn lookup(&self, host: &str, account: &str) -> Result<&'static str, SignInFailure> {
        let key = (host.to_owned(), account.to_owned());
        let failed = |state| SignInFailure {
            state,
            said: sign_in_words(host, state),
        };
        if let Some(state) = lock(&self.failing).get(&key) {
            return Err(failed(*state));
        }
        lock(&self.tokens)
            .get(&key)
            .map(|(_, t)| *t)
            .ok_or_else(|| failed(SignInState::Missing))
    }
}

impl Credentials for FakeSignIns {
    fn credential(&self, host: &str, account: &str) -> Result<Credential, SignInFailure> {
        lock(&self.asked).push((host.to_owned(), account.to_owned()));
        self.lookup(host, account).map(|token| Credential {
            token_kind: TokenKind::Pat,
            secret: Secret::new(token.to_owned()),
            account: Some(account.to_owned()),
        })
    }
    fn check(&self, host: &str, account: &str) -> Result<(), SignInFailure> {
        self.lookup(host, account).map(|_| ())
    }
}

#[derive(Default)]
struct FakeNotices {
    needed: Mutex<Vec<(u32, String, SignInState)>>,
    ok: Mutex<Vec<(u32, String)>>,
    /// Whether the window takes what it is told (false: no pane to say it on).
    refuse: Mutex<bool>,
    /// Each route given to an open chat: its project, its session and its repos (G12b).
    given: Mutex<Vec<Given>>,
}

/// A route given to an open chat: its project, its session and its repos.
type Given = (PathBuf, u32, Vec<(String, String)>);
impl Notices for FakeNotices {
    fn sign_in_needed(&self, _: &Path, session: u32, host: &str, state: SignInState) -> bool {
        if *lock(&self.refuse) {
            return false;
        }
        lock(&self.needed).push((session, host.to_owned(), state));
        true
    }

    fn sign_in_ok(&self, _: &Path, session: u32, host: &str) {
        lock(&self.ok).push((session, host.to_owned()));
    }

    fn route_given(&self, project: &Path, session: u32, repos: &[(String, String)]) {
        lock(&self.given).push((project.to_owned(), session, repos.to_vec()));
    }
}

/// The pairing: the one device and key it paired, and the project each run of it belongs to.
struct FakePairing {
    paired: RunnerPeer,
    runs: Mutex<HashMap<String, PathBuf>>,
    /// The one chat the runner is paired for; none serves any chat.
    chat: Mutex<Option<String>>,
    /// The person removed the runner's pairing since.
    removed: AtomicBool,
}
impl RunnerLink for FakePairing {
    fn paired(&self, peer: &RunnerPeer) -> bool {
        *peer == self.paired && !self.removed.load(Ordering::SeqCst)
    }
    fn project_of(&self, peer: &RunnerPeer, chat: &str, run: &str) -> Option<PathBuf> {
        (*peer == self.paired && lock(&self.chat).as_deref().is_none_or(|own| own == chat))
            .then(|| lock(&self.runs).get(run).cloned())
            .flatten()
    }
}

fn runner() -> RunnerPeer {
    RunnerPeer {
        device: "runner-1".to_owned(),
        key: [7; 32],
    }
}

/// Chat session `number` of the one project whose chats most tests open. Which project's repos a
/// route is made for is the start's own: a test names several to give each start its own.
fn at(number: u32) -> ChatSession {
    ChatSession::new(Path::new("/p"), number)
}

struct Scene {
    _root: tempfile::TempDir,
    dir: PathBuf,
    routes: ForgeRoutes,
    listener: Arc<FakeListener>,
    recorded: Arc<FakeRecorded>,
    sign_ins: Arc<FakeSignIns>,
    notices: Arc<FakeNotices>,
    pairing: Arc<FakePairing>,
}

impl Scene {
    fn new() -> Self {
        Self::with_gate(None)
    }

    fn with_gate(gate: Option<Arc<dyn Gate>>) -> Self {
        Self::with_gate_and_pin(gate, Seams::stubs().pin)
    }

    /// A scene where policy pins `hosts` as never allowed.
    fn pinning(hosts: &'static [&'static str]) -> Self {
        struct Pins(&'static [&'static str]);
        impl purlis_core::forge::pin::Pin for Pins {
            fn pinned(&self, host: &str, _: u16) -> Option<String> {
                self.0
                    .contains(&host)
                    .then(|| format!("Policy never allows {host}."))
            }
        }
        Self::with_gate_and_pin(None, Arc::new(move |_| Arc::new(Pins(hosts))))
    }

    fn with_gate_and_pin(gate: Option<Arc<dyn Gate>>, pin: PinOf) -> Self {
        Self::with_seams(gate, pin, Seams::stubs().merges)
    }

    fn with_seams(gate: Option<Arc<dyn Gate>>, pin: PinOf, merges: MergesOf) -> Self {
        let protection = Seams::stubs().protection;
        Self::made(gate, pin, merges, Arc::new(NoHeldSinks), protection)
    }

    /// A scene whose held acts and merge holds are `held`'s.
    fn with_held(held: Arc<dyn HeldSinks>) -> Self {
        let stubs = Seams::stubs();
        Self::made(None, stubs.pin, stubs.merges, held, stubs.protection)
    }

    /// A scene whose routes read the forge's branch protection through `protection` (#9296).
    fn with_protection(protection: ProtectionOf) -> Self {
        let stubs = Seams::stubs();
        Self::made(
            None,
            stubs.pin,
            stubs.merges,
            Arc::new(NoHeldSinks),
            protection,
        )
    }

    fn made(
        gate: Option<Arc<dyn Gate>>,
        pin: PinOf,
        merges: MergesOf,
        held: Arc<dyn HeldSinks>,
        protection: ProtectionOf,
    ) -> Self {
        let root = tempfile::tempdir().expect("a temp dir");
        let dir = root.path().join("purlis-forge");
        let listener = Arc::new(FakeListener::default());
        let recorded = Arc::new(FakeRecorded::default());
        let sign_ins = Arc::new(FakeSignIns::default());
        let notices = Arc::new(FakeNotices::default());
        let pairing = Arc::new(FakePairing {
            paired: runner(),
            runs: Mutex::new(HashMap::new()),
            chat: Mutex::new(None),
            removed: AtomicBool::new(false),
        });
        recorded.record(
            "/p/one",
            vec![
                (Kind::GitHub, "github.com", "acme/app"),
                (Kind::GitLab, "gitlab.com", "group/proj"),
            ],
        );
        recorded.bind("/p/one", "github.com", "alice");
        recorded.bind("/p/one", "gitlab.com", "alice-gl");
        sign_ins.sign_in("github.com", "alice", GITHUB_TOKEN);
        sign_ins.sign_in("gitlab.com", "alice-gl", GITLAB_TOKEN);
        let routes = ForgeRoutes::new(
            dir.clone(),
            PathBuf::from("/app/purlis-forge-helper"),
            Seams {
                listener: listener.clone(),
                credentials: sign_ins.clone(),
                recorded: recorded.clone(),
                notices: notices.clone(),
                held,
                runner_link: pairing.clone(),
                gate,
                pin,
                merges,
                protection,
                lookup: forge_lookup(),
            },
        );
        Self {
            _root: root,
            dir,
            routes,
            listener,
            recorded,
            sign_ins,
            notices,
            pairing,
        }
    }

    fn start(&self, chat: &str, run: &str, project: &str) -> RouteParams {
        self.routes
            .start(chat, run, Path::new(project))
            .expect("the route starts")
            .expect("the project records repos")
    }

    /// A route started and open as chat session `session`, as a committed run's is.
    fn open(&self, chat: &str, run: &str, project: &str, session: u32) -> RouteParams {
        let params = self.start(chat, run, project);
        self.routes
            .sessions()
            .of_run
            .insert(at(session), run.to_owned());
        params
    }

    /// The folder the route of `run` is made in, while it is live.
    fn folder_of(&self, run: &str) -> PathBuf {
        self.routes.folder_of(run).expect("a live route")
    }

    /// What is in the root: the folders of every route made and not yet removed.
    fn folders(&self) -> usize {
        std::fs::read_dir(&self.dir).map_or(0, Iterator::count)
    }
}

/// A request from the run that holds `sentinel`, through `handler` (the one door).
fn send_via(
    proxy: &ForgeProxy,
    run: &str,
    sentinel: &str,
    method: &str,
    host: &str,
    target: &str,
) -> Outcome {
    let head =
        RequestHead::new(method, host, 443, target).with_content_type(Some("application/json"));
    let headers = vec![
        ("Host".to_owned(), host.to_owned()),
        ("Authorization".to_owned(), format!("Bearer {sentinel}")),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    let body: &[u8] = b"{\"body\":\"hello\"}";
    proxy.handle(
        &ChatId::new(run),
        &Inbound {
            head: &head,
            headers: &headers,
            body,
        },
    )
}

/// A request with its own body, from the run that holds `sentinel`.
fn send_body(
    scene: &Scene,
    run: &str,
    sentinel: &str,
    host: &str,
    target: &str,
    body: &str,
) -> Outcome {
    let head =
        RequestHead::new("POST", host, 443, target).with_content_type(Some("application/json"));
    let headers = vec![
        ("Host".to_owned(), host.to_owned()),
        ("Authorization".to_owned(), format!("Bearer {sentinel}")),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    scene.listener.proxy_of(run).handle(
        &ChatId::new(run),
        &Inbound {
            head: &head,
            headers: &headers,
            body: body.as_bytes(),
        },
    )
}

/// A request with any method, content type and bytes, from the run that holds `sentinel`.
fn send_raw(
    scene: &Scene,
    run: &str,
    sentinel: &str,
    (method, host, target): (&str, &str, &str),
    content_type: &str,
    body: &[u8],
) -> Outcome {
    let head = RequestHead::new(method, host, 443, target).with_content_type(Some(content_type));
    let headers = vec![
        ("Host".to_owned(), host.to_owned()),
        ("Authorization".to_owned(), format!("Bearer {sentinel}")),
        ("Content-Type".to_owned(), content_type.to_owned()),
    ];
    scene.listener.proxy_of(run).handle(
        &ChatId::new(run),
        &Inbound {
            head: &head,
            headers: &headers,
            body,
        },
    )
}

/// A push's command list: a pkt-line per `(old is zero, new is zero, ref)` command, then a flush.
fn push_commands(commands: &[(bool, bool, &str)]) -> Vec<u8> {
    let id = |zero: bool| if zero { "0".repeat(40) } else { "a".repeat(40) };
    let mut body = Vec::new();
    for (n, (create, delete, name)) in commands.iter().enumerate() {
        let caps = if n == 0 { "\0 report-status" } else { "" };
        let line = format!("{} {} {name}{caps}\n", id(*create), id(*delete));
        body.extend(format!("{:04x}{line}", line.len() + 4).as_bytes());
    }
    body.extend(b"0000");
    body
}

/// A GitLab GraphQL mutation that accepts a merge request, naming `project` and the request's `iid`.
fn gitlab_merge_mutation(project: &str, iid: u32) -> String {
    serde_json::json!({
        "query": format!(
            "mutation {{ mergeRequestAccept(input: {{projectPath: \"{project}\", iid: \"{iid}\"}}) {{ clientMutationId }} }}"
        )
    })
    .to_string()
}

fn send(
    scene: &Scene,
    run: &str,
    sentinel: &str,
    method: &str,
    host: &str,
    target: &str,
) -> Outcome {
    send_via(
        scene.listener.proxy_of(run).as_ref(),
        run,
        sentinel,
        method,
        host,
        target,
    )
}

/// What the chat holding `sentinel` is sent when [`comment`] is refused with no sign-in: sent
/// once more, the sentence that comes with that request's refusal (#9729, #9840), as the listener
/// answers it, or `None` for the general advice.
fn no_sign_in_said(scene: &Scene, run: &str, sentinel: &str) -> Option<String> {
    let host = "api.github.com";
    let head = RequestHead::new("POST", host, 443, "/repos/acme/app/issues/7/comments")
        .with_content_type(Some("application/json"));
    let headers = vec![
        ("Host".to_owned(), host.to_owned()),
        ("Authorization".to_owned(), format!("Bearer {sentinel}")),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    let proxy = scene.listener.proxy_of(run);
    let chat = ChatId::new(run);
    let (_, told) = proxy.handle_told(
        &chat,
        &Inbound {
            head: &head,
            headers: &headers,
            body: b"{\"body\":\"hello\"}",
        },
    );
    proxy.no_sign_in_said(&chat, &headers, told)
}

fn comment(scene: &Scene, run: &str, sentinel: &str) -> Outcome {
    send(
        scene,
        run,
        sentinel,
        "POST",
        "api.github.com",
        "/repos/acme/app/issues/7/comments",
    )
}

/// A merge that pins the head it merges, as an ask requires.
const MERGE_BODY: &str = "{\"sha\":\"abc123\"}";

fn merge(scene: &Scene, run: &str, sentinel: &str) -> Outcome {
    send_raw(
        scene,
        run,
        sentinel,
        ("PUT", "api.github.com", "/repos/acme/app/pulls/7/merge"),
        "application/json",
        MERGE_BODY.as_bytes(),
    )
}

fn bearer(outcome: &Outcome) -> Option<String> {
    let Outcome::Forward(forwarded) = outcome else {
        return None;
    };
    forwarded
        .headers
        .iter()
        .find(|(n, _)| n.eq_ignore_ascii_case("authorization"))
        .map(|(_, v)| v.clone())
}

// ---- the merge stance is made per chat ----

#[test]
fn a_chats_merge_stance_is_made_with_the_policy_of_the_chain_that_dispatched_it() {
    let chains: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let kept = chains.clone();
    let scene = Scene::with_seams(
        None,
        Seams::stubs().pin,
        Arc::new(
            move |_, floors: purlis_core::forge::mergestance::ChatFloors| {
                kept.lock().unwrap().push((floors.chain)());
                Arc::new(purlis_core::forge::mergestance::HoldMerges)
            },
        ),
    );

    let _two = scene
        .routes
        .guard("chat-1", "run-1", Path::new("/p/one"), None);
    let _two = scene.routes.guard(
        "chat-2",
        "run-2",
        Path::new("/p/one"),
        Some("merge=enforce"),
    );

    assert_eq!(
        *chains.lock().unwrap(),
        [None, Some("merge=enforce".to_owned())]
    );
}

#[test]
fn a_runners_chat_is_made_its_merge_stance_with_the_strict_chain() {
    // A runner's chat carries no record of its chain here, so `for_runner` holds its merges: the
    // chain it names is `strict`, and no project policy, opted in and accepted or not, loosens it.
    // Its stance is told that it runs elsewhere, which alone holds them too (R-017).
    let chains: Arc<Mutex<Vec<Option<String>>>> = Arc::default();
    let kept = chains.clone();
    let scene = Scene::with_seams(
        None,
        Seams::stubs().pin,
        Arc::new(
            move |_, floors: purlis_core::forge::mergestance::ChatFloors| {
                assert!(floors.away, "a runner's chat runs elsewhere");
                kept.lock().unwrap().push((floors.chain)());
                Arc::new(purlis_core::forge::mergestance::HoldMerges)
            },
        ),
    );
    scene
        .pairing
        .runs
        .lock()
        .unwrap()
        .insert("run-r".to_owned(), PathBuf::from("/p/one"));

    let forwarded = scene.routes.for_runner(&runner(), "chat-r", "run-r");

    assert!(matches!(forwarded, RunnerForward::Desktop(_)));
    let strict = purlis_core::enforcement::Resolved::strict().spelled();
    assert_eq!(*chains.lock().unwrap(), [Some(strict.clone())]);
    let opened_up = purlis_core::enforcement::Resolved::all(purlis_core::enforcement::Mode::Off)
        .for_chat(Some(&strict));
    assert_eq!(
        opened_up.mode(purlis_core::enforcement::Family::GuardsMerge),
        purlis_core::enforcement::Mode::Enforce
    );
}

/// A chat's floors as the app reads them: `chat-task` works for a task, no other does.
struct OneTask;

impl HeldSinks for OneTask {
    fn sink(&self, _: &Path, _: Arc<dyn SessionOfRun>) -> Option<Box<dyn HeldSink>> {
        None
    }
    fn push_gate(
        &self,
        _: &Path,
        _: Arc<dyn SessionOfRun>,
        _: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>> {
        None
    }
    fn open_chats(&self, _: &Path) -> Option<Vec<purlis_core::reopen::Chat>> {
        None
    }
    fn floors(
        &self,
        _: &Path,
        chat: &str,
        chain: Option<&str>,
    ) -> purlis_core::forge::mergestance::ChatFloors {
        let task = chat == "chat-task";
        purlis_core::forge::mergestance::ChatFloors {
            for_a_task: Box::new(move || task),
            ..purlis_core::forge::mergestance::ChatFloors::fixed(chain)
        }
    }
}

#[test]
fn a_chats_route_is_told_whether_it_works_for_a_task_desktop_or_runner() {
    // The rest of a runner's floors are the strict ones, which call every chat a task's.
    let told: Arc<Mutex<Vec<(bool, bool)>>> = Arc::default();
    let kept = told.clone();
    let stubs = Seams::stubs();
    let scene = Scene::made(
        None,
        stubs.pin,
        Arc::new(
            move |_, floors: purlis_core::forge::mergestance::ChatFloors| {
                kept.lock()
                    .unwrap()
                    .push((floors.away, (floors.for_a_task)()));
                Arc::new(purlis_core::forge::mergestance::HoldMerges)
            },
        ),
        Arc::new(OneTask),
        stubs.protection,
    );
    for (chat, run) in [("chat-task", "run-t"), ("chat-mine", "run-m")] {
        scene
            .pairing
            .runs
            .lock()
            .unwrap()
            .insert(run.to_owned(), PathBuf::from("/p/one"));
        let forwarded = scene.routes.for_runner(&runner(), chat, run);
        assert!(matches!(forwarded, RunnerForward::Desktop(_)));
    }

    for (chat, run) in [("chat-task", "run-dt"), ("chat-mine", "run-dm")] {
        let _route = scene.routes.guard(chat, run, Path::new("/p/one"), None);
    }

    // `(on a runner, works for a task)`.
    assert_eq!(
        *told.lock().unwrap(),
        [(true, true), (true, false), (false, true), (false, false)]
    );
}

// ---- lifecycle ----

#[test]
fn a_run_that_starts_is_handed_its_socket_ca_sentinel_helper_and_recorded_repos() {
    let scene = Scene::new();

    let params = scene.start("chat-1", "run-1", "/p/one");

    assert!(params.socket.exists() && params.ca.exists());
    assert!(params.sentinel.starts_with("purlis-sentinel-"));
    assert_eq!(params.helper_exe, PathBuf::from("/app/purlis-forge-helper"));
    assert_eq!(
        params.repos,
        vec![
            ("github.com".to_owned(), "acme/app".to_owned()),
            ("gitlab.com".to_owned(), "group/proj".to_owned())
        ]
    );
    assert!(
        !format!("{params:?}").contains(&params.sentinel),
        "Debug shows no sentinel"
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        for dir in [scene.folder_of("run-1"), scene.dir.clone()] {
            let mode = std::fs::metadata(&dir).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o700, "{dir:?} is the app's alone");
        }
    }
}

#[test]
fn a_run_whose_project_records_no_repo_gets_no_route_and_stops_no_other() {
    let scene = Scene::new();
    let other = scene.start("chat-1", "run-1", "/p/one");

    let started = scene
        .routes
        .start("chat-1", "run-2", Path::new("/p/none"))
        .expect("no error");

    assert!(started.is_none());
    assert!(!scene.routes.is_live("run-2"));
    assert!(
        scene.routes.is_live("run-1") && other.socket.exists(),
        "a start with nothing to proxy takes nothing down"
    );
}

#[test]
fn a_run_that_ends_leaves_no_socket_no_ca_no_listener_and_a_dead_sentinel() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    assert!(matches!(
        comment(&scene, "run-1", &params.sentinel),
        Outcome::Forward(_)
    ));
    let door = scene.listener.proxy_of("run-1");
    let folder = scene.folder_of("run-1");
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 1);

    scene.routes.stop("run-1");

    assert!(!params.socket.exists() && !params.ca.exists());
    assert!(!folder.exists());
    assert_eq!(
        scene.listener.alive.load(Ordering::SeqCst),
        0,
        "the listener is closed"
    );
    assert!(matches!(
        send_via(
            door.as_ref(),
            "run-1",
            &params.sentinel,
            "POST",
            "api.github.com",
            "/repos/acme/app/issues/7/comments"
        ),
        Outcome::Refused(Refusal::UnknownChat)
    ));
}

#[test]
fn a_listener_that_cannot_bind_leaves_nothing_behind() {
    let scene = Scene::new();
    scene.listener.fail.store(true, Ordering::SeqCst);

    let started = scene.routes.start("chat-1", "run-1", Path::new("/p/one"));

    assert!(started.is_err());
    assert!(!scene.routes.is_live("run-1"));
    assert_eq!(scene.folders(), 0, "no folder is left");
}

#[test]
fn the_same_run_starting_again_replaces_its_route_and_the_old_sentinel_stops() {
    let scene = Scene::new();
    let first = scene.start("chat-1", "run-1", "/p/one");

    let second = scene.start("chat-1", "run-1", "/p/one");

    assert_ne!(first.sentinel, second.sentinel);
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 1);
    assert!(matches!(
        comment(&scene, "run-1", &first.sentinel),
        Outcome::Refused(Refusal::WrongSentinel)
    ));
    assert!(matches!(
        comment(&scene, "run-1", &second.sentinel),
        Outcome::Forward(_)
    ));
}

#[test]
fn a_restart_keeps_the_chat_and_the_old_runs_end_leaves_the_new_runs_route() {
    let scene = Scene::new();
    // Session 1, run A of chat-1: started, open.
    let old = scene
        .routes
        .guard("chat-1", "run-a", Path::new("/p/one"), None);
    old.commit(at(1));
    // The restart: the same chat, a new run B, started before the old one ends.
    let new = scene
        .routes
        .guard("chat-1", "run-b", Path::new("/p/one"), None);
    let sentinel_b = new.params().expect("a route").sentinel.clone();
    new.commit(at(2));
    assert!(scene.routes.is_live("run-a") && scene.routes.is_live("run-b"));

    // The old run's program ends, and then its session is closed.
    scene.routes.stop_session(&at(1));
    scene.routes.stop_session(&at(1));

    assert!(!scene.routes.is_live("run-a"));
    assert!(
        scene.routes.is_live("run-b"),
        "the new run still has its route"
    );
    assert!(matches!(
        comment(&scene, "run-b", &sentinel_b),
        Outcome::Forward(_)
    ));
}

#[test]
fn a_start_that_returns_early_stops_its_route_and_one_that_opens_keeps_it_until_its_session_ends() {
    let scene = Scene::new();

    // An early `Err` in the start drops the guard.
    {
        let early = scene
            .routes
            .guard("chat-1", "run-1", Path::new("/p/one"), None);
        assert!(early.params().is_some());
        assert!(scene.routes.is_live("run-1"));
    }
    assert!(
        !scene.routes.is_live("run-1"),
        "a dropped guard stops the route"
    );
    assert_eq!(scene.folders(), 0);
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);

    // An open chat keeps it until its session closes or its program ends.
    scene
        .routes
        .guard("chat-1", "run-2", Path::new("/p/one"), None)
        .commit(at(9));
    assert!(scene.routes.is_live("run-2"));
    scene.routes.stop_session(&at(9));
    assert!(!scene.routes.is_live("run-2"));

    // A project with nothing recorded has a guard with no route, and committing it is harmless.
    let none = scene
        .routes
        .guard("chat-1", "run-3", Path::new("/p/none"), None);
    assert!(none.params().is_none());
    none.commit(at(10));
    scene.routes.stop_session(&at(10));
}

/// G12b (#7208): the window is told a route was given to a chat's run once its chat is open, with
/// the run's repos, so it can warn of an open lock. Never for a start that returned early, a run
/// with no route, or a program that ended before its chat opened.
#[test]
fn a_route_given_to_an_open_chat_is_told_with_its_repos_and_no_other_start_is() {
    let scene = Scene::new();
    {
        let _early = scene
            .routes
            .guard("chat-1", "run-1", Path::new("/p/one"), None);
    }
    scene
        .routes
        .guard("chat-1", "run-3", Path::new("/p/none"), None)
        .commit(at(10));
    assert!(lock(&scene.notices.given).is_empty());

    let guard = scene
        .routes
        .guard("chat-1", "run-2", Path::new("/p/one"), None);
    let repos = guard.params().expect("a route").repos.clone();
    assert!(!repos.is_empty());
    guard.commit(at(9));
    assert_eq!(
        *lock(&scene.notices.given),
        [(PathBuf::from("/p/one"), 9, repos)]
    );
}

#[test]
fn closing_a_project_stops_every_route_of_that_project_and_no_other() {
    let scene = Scene::new();
    scene
        .recorded
        .record("/p/two", vec![(Kind::GitHub, "github.com", "acme/app")]);
    scene.start("chat-1", "run-1", "/p/one");
    scene.start("chat-2", "run-2", "/p/one");
    scene.start("chat-3", "run-3", "/p/two");

    scene.routes.stop_project(Path::new("/p/one"));

    assert!(!scene.routes.is_live("run-1") && !scene.routes.is_live("run-2"));
    assert!(scene.routes.is_live("run-3"));
}

#[test]
fn an_app_that_crashed_leaves_folders_the_next_start_sweeps_when_its_pid_is_gone() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    let leftover = params.socket.parent().unwrap().to_owned();
    // A pid that is gone: a child that has run and been reaped.
    let mut child =
        purlis_core::forklock::spawn(&mut std::process::Command::new("true")).expect("true");
    let gone = child.id();
    child.wait().unwrap();
    let from_a_dead_app = scene.dir.join(format!("{gone}-0a0a0a0a"));
    std::fs::create_dir(&from_a_dead_app).unwrap();
    std::fs::write(from_a_dead_app.join("proxy.sock"), b"").unwrap();
    // An app that is running (this test's parent), a name that is not ours, and a link.
    #[cfg(unix)]
    let parent = std::os::unix::process::parent_id();
    #[cfg(not(unix))]
    let parent = 1;
    let from_a_live_app = scene.dir.join(format!("{parent}-0b0b0b0b"));
    std::fs::create_dir(&from_a_live_app).unwrap();
    let not_ours = scene.dir.join("notes");
    std::fs::create_dir(&not_ours).unwrap();
    let elsewhere = tempfile::tempdir().unwrap();
    std::fs::write(elsewhere.path().join("keep"), b"x").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(elsewhere.path(), scene.dir.join(format!("{gone}-0c0c0c0c")))
        .unwrap();
    // A crash runs no destructor.
    let Scene { routes, _root, .. } = scene;
    std::mem::forget(routes);
    assert!(leftover.exists(), "the crash left its folder");

    let restarted = ForgeRoutes::new(
        leftover.parent().unwrap().to_owned(),
        PathBuf::new(),
        Seams::stubs(),
    );

    assert!(!from_a_dead_app.exists(), "a gone app's folder is removed");
    assert!(from_a_live_app.exists(), "a running app's folder is not");
    assert!(not_ours.exists(), "nor is a name this module never made");
    assert!(
        elsewhere.path().join("keep").exists(),
        "a link is never followed"
    );
    // This process made `leftover`, and it is running.
    assert!(leftover.exists());
    drop(restarted);
    drop(_root);
}

#[test]
fn folder_names_are_pid_then_eight_hex_and_only_those_are_read_back() {
    assert_eq!(pid_of_folder("123-0a1b2c3d"), Some(123));
    for not_ours in [
        "notes",
        "-0a1b2c3d",
        "12a-0a1b2c3d",
        "123-",
        "123-run-1",
        "123-0A1B2C3D",
        "123-0a1b2c3",
        "123-0a1b2c3d4",
        "123-../0a1b",
        "../123-0a1b2c3d",
    ] {
        assert_eq!(pid_of_folder(not_ours), None, "{not_ours}");
    }
    let made = folder_name().unwrap();
    assert_eq!(pid_of_folder(&made), Some(std::process::id()), "{made}");
    assert_ne!(made, folder_name().unwrap(), "each folder is its own");
}

#[cfg(unix)]
#[test]
fn a_pid_this_process_may_not_signal_is_a_running_process_and_only_no_such_process_is_gone() {
    use rustix::io::Errno;
    assert!(probe_says_running(Ok(())));
    assert!(
        probe_says_running(Err(Errno::PERM)),
        "EPERM: another user's, or another namespace's, process is alive"
    );
    assert!(
        probe_says_running(Err(Errno::INVAL)),
        "anything else is alive"
    );
    assert!(!probe_says_running(Err(Errno::SRCH)), "only ESRCH is gone");
    // And the real probe: this process runs, a reaped child does not, a pid past i32 is left.
    assert!(process_may_run(std::process::id()));
    let mut child =
        purlis_core::forklock::spawn(&mut std::process::Command::new("true")).expect("true");
    let gone = child.id();
    child.wait().unwrap();
    assert!(!process_may_run(gone));
    assert!(process_may_run(u32::MAX));
}

#[cfg(unix)]
#[test]
fn a_sweep_that_cannot_see_an_apps_pid_removes_nothing_of_it() {
    let scene = Scene::new();
    scene.start("chat-1", "run-1", "/p/one");
    let root = scene.dir.clone();
    // Folders of an app this process may not signal (another user's, or the macOS sandbox): the
    // probe answers EPERM. (Another pid namespace answers ESRCH; the one-per-user instance lock
    // is what protects there.)
    let unseen = root.join("4242-0a0a0a0a");
    std::fs::create_dir(&unseen).unwrap();
    let gone = root.join("4343-0b0b0b0b");
    std::fs::create_dir(&gone).unwrap();

    sweep_with(&root, &|pid| {
        probe_says_running(if pid == 4343 {
            Err(rustix::io::Errno::SRCH)
        } else {
            Err(rustix::io::Errno::PERM)
        })
    });

    assert!(unseen.exists(), "an unreadable pid is not a gone one");
    assert!(!gone.exists(), "a pid that is gone still is swept");
    assert_eq!(
        scene.folders(),
        2,
        "this app's own route and the unseen app's"
    );
}

#[cfg(unix)]
#[test]
fn a_root_that_is_a_link_is_refused_and_what_it_points_at_is_left_alone() {
    let scene = Scene::new();
    let target = tempfile::tempdir().unwrap();
    let victim = target.path().join("1-0e0e0e0e");
    std::fs::create_dir(&victim).unwrap();
    let linked = scene._root.path().join("linked-root");
    std::os::unix::fs::symlink(target.path(), &linked).unwrap();

    let routes = ForgeRoutes::new(linked.clone(), PathBuf::new(), {
        let mut seams = Seams::stubs();
        seams.recorded = scene.recorded.clone();
        seams.listener = scene.listener.clone();
        seams
    });
    let started = routes.start("chat-1", "run-1", Path::new("/p/one"));

    assert!(started.is_err(), "a route is never made through a link");
    assert!(victim.exists(), "the sweep never followed the link");
    assert_eq!(std::fs::read_dir(target.path()).unwrap().count(), 1);
}

#[cfg(unix)]
#[test]
fn a_root_with_loose_permissions_is_made_private_before_a_route_is_made_in_it() {
    use std::os::unix::fs::PermissionsExt;
    let scene = Scene::new();
    let loose = scene._root.path().join("loose");
    std::fs::create_dir(&loose).unwrap();
    std::fs::set_permissions(&loose, std::fs::Permissions::from_mode(0o755)).unwrap();
    let routes = ForgeRoutes::new(loose.clone(), PathBuf::new(), {
        let mut seams = Seams::stubs();
        seams.recorded = scene.recorded.clone();
        seams.listener = scene.listener.clone();
        seams
    });

    routes
        .start("chat-1", "run-1", Path::new("/p/one"))
        .expect("starts")
        .expect("a route");

    let mode = std::fs::metadata(&loose).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[test]
fn quitting_stops_every_route_of_this_app_and_leaves_another_apps_folders() {
    let scene = Scene::new();
    let a = scene.start("chat-1", "run-1", "/p/one");
    let b = scene.start("chat-2", "run-2", "/p/one");
    #[cfg(unix)]
    let parent = std::os::unix::process::parent_id();
    #[cfg(not(unix))]
    let parent = 1;
    let another = scene.dir.join(format!("{parent}-0d0d0d0d"));
    std::fs::create_dir(&another).unwrap();

    scene.routes.stop_all();

    assert!(!a.socket.exists() && !b.socket.exists());
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
    assert!(another.exists(), "only this app's own folders go");

    let c = scene.start("chat-3", "run-3", "/p/one");
    let folder = c.socket.parent().unwrap().to_owned();
    let Scene { routes, _root, .. } = scene;
    drop(routes);
    assert!(
        !folder.exists(),
        "a dropped app leaves no folder of its own"
    );
    drop(_root);
}

#[test]
fn stub_seams_fail_closed_a_run_has_no_route_without_a_listener() {
    let root = tempfile::tempdir().unwrap();
    let routes = ForgeRoutes::new(root.path().join("r"), PathBuf::new(), Seams::stubs());

    assert!(routes.start("c", "r", Path::new("/p")).unwrap().is_none());
    assert_eq!(
        NoSignIns.check("github.com", "a").unwrap_err().state,
        SignInState::Missing
    );
    assert!(
        NoListener
            .bind(
                "r",
                root.path(),
                Arc::new(ForgeProxy::new(
                    Box::new(NoCredentials),
                    Box::new(purlis_core::forge::proxy::NoObjects)
                )),
                Arc::new(BlindGate)
            )
            .is_err()
    );
    assert!(matches!(
        routes.for_runner(&runner(), "c", "r"),
        RunnerForward::Refused
    ));
}

#[test]
fn the_forge_host_of_a_request_is_made_in_one_place() {
    assert_eq!(forge_host("api.github.com"), "github.com");
    assert_eq!(forge_host(" GitHub.com "), "github.com");
    assert_eq!(forge_host("ghe.corp.example"), "ghe.corp.example");
    assert_eq!(forge_host("gitlab.com"), "gitlab.com");
}

#[test]
fn each_host_is_answered_with_the_credential_of_the_account_its_project_is_bound_to() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");

    let github = comment(&scene, "run-1", &params.sentinel);
    let gitlab = send(
        &scene,
        "run-1",
        &params.sentinel,
        "POST",
        "gitlab.com",
        "/api/v4/projects/group%2Fproj/issues/3/notes",
    );

    assert!(
        bearer(&github).is_some_and(|v| v.contains(GITHUB_TOKEN)),
        "{github:?}"
    );
    let gitlab_headers = match &gitlab {
        Outcome::Forward(f) => f
            .headers
            .iter()
            .map(|(_, v)| v.clone())
            .collect::<Vec<_>>()
            .join("|"),
        other => panic!("{other:?}"),
    };
    assert!(gitlab_headers.contains(GITLAB_TOKEN), "{gitlab_headers}");
    assert_eq!(
        *lock(&scene.sign_ins.asked),
        vec![
            ("github.com".to_owned(), "alice".to_owned()),
            ("gitlab.com".to_owned(), "alice-gl".to_owned())
        ]
    );
}

#[test]
fn two_projects_on_one_host_use_their_own_accounts() {
    let scene = Scene::new();
    scene
        .recorded
        .record("/p/two", vec![(Kind::GitHub, "github.com", "acme/app")]);
    scene.recorded.bind("/p/two", "github.com", "bob");
    scene
        .sign_ins
        .sign_in("github.com", "bob", "REAL-bob-token-1");
    let one = scene.start("chat-1", "run-1", "/p/one");
    let two = scene.start("chat-2", "run-2", "/p/two");

    let for_one = comment(&scene, "run-1", &one.sentinel);
    let for_two = comment(&scene, "run-2", &two.sentinel);

    assert!(bearer(&for_one).unwrap().contains(GITHUB_TOKEN));
    assert!(bearer(&for_two).unwrap().contains("REAL-bob-token-1"));
}

#[test]
fn another_runs_sentinel_is_refused_at_this_runs_endpoint() {
    let scene = Scene::new();
    let a = scene.start("chat-1", "run-a", "/p/one");
    let b = scene.start("chat-2", "run-b", "/p/one");

    let crossed = comment(&scene, "run-a", &b.sentinel);

    assert!(
        matches!(crossed, Outcome::Refused(Refusal::WrongSentinel)),
        "{crossed:?}"
    );
    assert!(matches!(
        comment(&scene, "run-a", &a.sentinel),
        Outcome::Forward(_)
    ));
}

#[test]
fn a_missing_sign_in_is_refused_in_words_that_name_the_sign_in_step_and_noticed_once_per_chat() {
    let scene = Scene::new();
    lock(&scene.sign_ins.tokens).clear();
    let params = scene.open("chat-1", "run-1", "/p/one", 5);

    for _ in 0..3 {
        let outcome = comment(&scene, "run-1", &params.sentinel);
        assert!(
            matches!(outcome, Outcome::Refused(Refusal::NoCredential)),
            "{outcome:?}"
        );
    }

    let said = no_sign_in_said(&scene, "run-1", &params.sentinel).unwrap_or_default();
    assert!(
        said.contains("github.com") && said.contains("Sign in") && said.contains("Accounts"),
        "{said}"
    );
    assert_eq!(
        *lock(&scene.notices.needed),
        vec![(5, "github.com".to_owned(), SignInState::Missing)],
        "one Notice for the chat, however many requests"
    );

    // The chat restarts while it still has the first run: its new session has a pane of its own
    // that shows nothing yet, so it is told, once.
    let second = scene.open("chat-1", "run-2", "/p/one", 6);
    comment(&scene, "run-2", &second.sentinel);
    comment(&scene, "run-2", &second.sentinel);
    assert_eq!(
        *lock(&scene.notices.needed),
        vec![
            (5, "github.com".to_owned(), SignInState::Missing),
            (6, "github.com".to_owned(), SignInState::Missing),
        ]
    );
}

fn gitlab_note(scene: &Scene, run: &str, sentinel: &str) -> Outcome {
    send(
        scene,
        run,
        sentinel,
        "POST",
        "gitlab.com",
        "/api/v4/projects/group%2Fproj/issues/3/notes",
    )
}

#[test]
fn a_second_host_and_a_sign_in_that_ends_later_are_each_told() {
    let scene = Scene::new();
    lock(&scene.sign_ins.tokens).clear();
    let params = scene.open("chat-1", "run-1", "/p/one", 5);

    comment(&scene, "run-1", &params.sentinel);
    gitlab_note(&scene, "run-1", &params.sentinel);
    comment(&scene, "run-1", &params.sentinel);
    // github.com's sign-in was missing; now it is one that ended.
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Ended);
    comment(&scene, "run-1", &params.sentinel);

    assert_eq!(
        *lock(&scene.notices.needed),
        vec![
            (5, "github.com".to_owned(), SignInState::Missing),
            (5, "gitlab.com".to_owned(), SignInState::Missing),
            (5, "github.com".to_owned(), SignInState::Ended),
        ]
    );
}

#[test]
fn a_successful_sign_in_takes_the_notice_down_and_a_later_loss_is_told_again() {
    let scene = Scene::new();
    lock(&scene.sign_ins.tokens).clear();
    let params = scene.open("chat-1", "run-1", "/p/one", 5);
    comment(&scene, "run-1", &params.sentinel);
    assert!(lock(&scene.notices.ok).is_empty());

    // The person signs in: the next request is given a credential, and the Notice goes.
    scene.sign_ins.sign_in("github.com", "alice", GITHUB_TOKEN);
    let outcome = comment(&scene, "run-1", &params.sentinel);
    assert!(bearer(&outcome).is_some(), "{outcome:?}");
    comment(&scene, "run-1", &params.sentinel);
    assert_eq!(
        *lock(&scene.notices.ok),
        vec![(5, "github.com".to_owned())],
        "taken down once, not on every request"
    );

    // It ends again later: that is told again.
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Ended);
    comment(&scene, "run-1", &params.sentinel);
    assert_eq!(lock(&scene.notices.needed).len(), 2);
}

#[test]
fn one_hosts_sign_in_leaves_another_hosts_told_state_alone() {
    let scene = Scene::new();
    lock(&scene.sign_ins.tokens).clear();
    let params = scene.open("chat-1", "run-1", "/p/one", 5);
    comment(&scene, "run-1", &params.sentinel);
    gitlab_note(&scene, "run-1", &params.sentinel);
    // gitlab.com is signed in: its Notice goes, github.com's is still missing.
    scene
        .sign_ins
        .sign_in("gitlab.com", "alice-gl", GITLAB_TOKEN);
    gitlab_note(&scene, "run-1", &params.sentinel);
    assert_eq!(*lock(&scene.notices.ok), vec![(5, "gitlab.com".to_owned())]);
    comment(&scene, "run-1", &params.sentinel);
    assert_eq!(
        lock(&scene.notices.needed).len(),
        2,
        "github.com's is not told again while it stands"
    );
}

#[test]
fn missing_then_ended_then_missing_on_one_host_is_told_each_time() {
    let scene = Scene::new();
    lock(&scene.sign_ins.tokens).clear();
    let params = scene.open("chat-1", "run-1", "/p/one", 5);
    comment(&scene, "run-1", &params.sentinel);
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Ended);
    comment(&scene, "run-1", &params.sentinel);
    lock(&scene.sign_ins.failing).clear();
    lock(&scene.sign_ins.tokens).clear();
    comment(&scene, "run-1", &params.sentinel);
    assert_eq!(
        *lock(&scene.notices.needed),
        vec![
            (5, "github.com".to_owned(), SignInState::Missing),
            (5, "github.com".to_owned(), SignInState::Ended),
            (5, "github.com".to_owned(), SignInState::Missing),
        ]
    );
}

#[test]
fn a_notice_with_no_pane_to_say_it_on_is_not_counted_as_told() {
    let scene = Scene::new();
    lock(&scene.sign_ins.tokens).clear();
    let params = scene.open("chat-1", "run-1", "/p/one", 5);
    *lock(&scene.notices.refuse) = true;
    comment(&scene, "run-1", &params.sentinel);
    assert!(lock(&scene.notices.needed).is_empty());

    *lock(&scene.notices.refuse) = false;
    comment(&scene, "run-1", &params.sentinel);
    assert_eq!(
        lock(&scene.notices.needed).len(),
        1,
        "told on the next request"
    );
}

#[test]
fn an_ended_sign_in_is_told_as_ended_and_a_chat_not_yet_open_is_told_when_it_opens() {
    let scene = Scene::new();
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Ended);

    // Before the chat opens there is no pane to say it on: nothing is told, and the chat is not
    // counted as told.
    let params = scene.start("chat-1", "run-1", "/p/one");
    comment(&scene, "run-1", &params.sentinel);
    assert!(lock(&scene.notices.needed).is_empty());

    // Once it is open, its next request tells it once, as ended.
    scene
        .routes
        .sessions()
        .of_run
        .insert(at(3), "run-1".to_owned());
    comment(&scene, "run-1", &params.sentinel);
    comment(&scene, "run-1", &params.sentinel);
    assert_eq!(
        *lock(&scene.notices.needed),
        vec![(3, "github.com".to_owned(), SignInState::Ended)]
    );
}

#[test]
fn an_ended_sign_in_says_it_ended_and_a_host_with_no_bound_account_is_missing() {
    let scene = Scene::new();
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Ended);
    let params = scene.open("chat-1", "run-1", "/p/one", 1);

    assert!(matches!(
        comment(&scene, "run-1", &params.sentinel),
        Outcome::Refused(Refusal::NoCredential)
    ));
    assert!(
        no_sign_in_said(&scene, "run-1", &params.sentinel)
            .is_some_and(|said| said.contains("has ended"))
    );

    lock(&scene.recorded.accounts).clear();
    let other = scene.open("chat-2", "run-2", "/p/one", 2);
    assert!(matches!(
        comment(&scene, "run-2", &other.sentinel),
        Outcome::Refused(Refusal::NoCredential)
    ));
    assert!(
        no_sign_in_said(&scene, "run-2", &other.sentinel)
            .is_some_and(|said| said.contains("no sign-in"))
    );
    assert_eq!(
        lock(&scene.notices.needed).len(),
        2,
        "each chat is told once"
    );
}

#[test]
fn why_there_is_no_sign_in_is_told_only_to_the_chat_itself_and_never_after_a_sign_in() {
    let scene = Scene::new();
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Ended);
    let params = scene.start("chat-1", "run-1", "/p/one");
    assert!(matches!(
        comment(&scene, "run-1", &params.sentinel),
        Outcome::Refused(Refusal::NoCredential)
    ));

    assert_eq!(
        no_sign_in_said(&scene, "run-1", "not-this-chats-sentinel"),
        None,
        "a caller that does not prove the chat is told the general advice alone"
    );
    let told = no_sign_in_said(&scene, "run-1", &params.sentinel);
    assert!(told.is_some(), "the chat itself is told why");
    assert_eq!(
        scene.listener.proxy_of("run-1").no_sign_in_said(
            &ChatId::new("run-1"),
            &[(
                "Authorization".to_owned(),
                "Bearer not-this-chats-sentinel".to_owned()
            )],
            told
        ),
        None,
        "nor is its sentence told to a caller that does not prove it"
    );

    lock(&scene.sign_ins.failing).clear();
    assert!(matches!(
        comment(&scene, "run-1", &params.sentinel),
        Outcome::Forward(_)
    ));
    assert_eq!(
        no_sign_in_said(&scene, "run-1", &params.sentinel),
        None,
        "a sign-in had since leaves no old reason to tell"
    );
}

#[test]
fn a_chat_is_never_told_a_sign_in_failure_that_names_a_file_of_the_config_folder() {
    use purlis_core::forge::credential::CredentialError as Why;
    let unreadable = Why::Unusable {
        host: "github.com".into(),
        said: "purlis cannot read /Users/someone/.config/purlis/forge-accounts.json: denied".into(),
    };
    let told = failure_of("github.com", &unreadable);
    assert!(!told.said.contains('/'), "{}", told.said);
    assert_eq!(told.said, sign_in_words("github.com", told.state));

    let ended = Why::SignInAgain {
        host: "github.com".into(),
        said: "The sign-in for github.com has ended. Sign in again.".into(),
    };
    assert_eq!(
        failure_of("github.com", &ended).said,
        "The sign-in for github.com has ended. Sign in again.",
        "a sentence written for its reader is told as it is"
    );
}

/// The rest of #9729: an account on a forge host that is not built in reads its client id from
/// the pinned-hosts file of the config folder, and a renewal that could not read it is
/// Unreachable with that file's path and a fragment of it. The chat is told purlis's own
/// sentence for a forge out of reach, never the path.
#[test]
fn a_chat_is_never_told_the_path_of_an_unreadable_pinned_hosts_file_of_a_ghes_account() {
    use purlis_core::forge::credential::CredentialError as Why;
    for said in [
        "purlis cannot read /Users/someone/.config/purlis/forge-hosts.json: Permission denied",
        "/Users/someone/.config/purlis/forge-hosts.json is not a list of pinned forge hosts: \
         expected value at line 1 column 1",
    ] {
        let unreachable = Why::Unreachable {
            host: "git.example.com".into(),
            said: said.into(),
        };
        let told = failure_of("git.example.com", &unreachable);
        assert_eq!(told.state, SignInState::Unavailable);
        assert!(!told.said.contains('/'), "{}", told.said);
        assert!(!told.said.contains("forge-hosts"), "{}", told.said);
        assert_eq!(
            told.said,
            sign_in_words("git.example.com", SignInState::Unavailable)
        );
    }
}

#[test]
fn a_forge_that_could_not_be_reached_is_unreachable_not_ended_and_raises_no_notice() {
    let scene = Scene::new();
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Unavailable);
    let params = scene.start("chat-1", "run-1", "/p/one");

    let outcome = comment(&scene, "run-1", &params.sentinel);

    assert!(matches!(outcome, Outcome::Refused(Refusal::NoCredential)));
    let said = no_sign_in_said(&scene, "run-1", &params.sentinel).unwrap_or_default();
    assert!(
        said.contains("could not reach") && !said.contains("ended"),
        "{said}"
    );
    assert!(
        lock(&scene.notices.needed).is_empty(),
        "a network failure is not the person's to fix"
    );
}

// ---- held acts ----

#[test]
fn a_paired_runners_run_is_forwarded_to_this_apps_proxy_for_the_pairings_own_project() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    let forward = scene.routes.for_runner(&runner(), "chat-9", "job-1");

    let RunnerForward::Desktop(params) = forward else {
        panic!("{forward:?}")
    };
    assert!(scene.routes.is_live("job-1"));
    assert!(matches!(
        comment(&scene, "job-1", &params.sentinel),
        Outcome::Forward(_)
    ));
    scene.routes.stop_peer("runner-1");
    assert!(
        !scene.routes.is_live("job-1"),
        "its link went, so did its route"
    );
    assert!(!params.socket.exists());
}

#[test]
fn an_unpaired_caller_or_a_run_the_pairing_does_not_know_is_refused_and_no_route_is_made() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    let stranger = RunnerPeer {
        device: "runner-1".to_owned(),
        key: [8; 32], // the right name, another key
    };
    let other_device = RunnerPeer {
        device: "runner-2".to_owned(),
        key: [7; 32],
    };

    for peer in [&stranger, &other_device] {
        let forward = scene.routes.for_runner(peer, "chat-9", "job-1");
        assert!(matches!(forward, RunnerForward::Refused), "{forward:?}");
    }
    let unknown_run = scene.routes.for_runner(&runner(), "chat-9", "job-404");
    assert!(
        matches!(unknown_run, RunnerForward::Refused),
        "{unknown_run:?}"
    );

    assert!(!scene.routes.is_live("job-1") && !scene.routes.is_live("job-404"));
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
}

#[test]
fn a_paired_runner_of_one_chat_asking_as_another_is_refused_and_no_route_is_made() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    *lock(&scene.pairing.chat) = Some("chat-x".to_owned());

    let other = scene.routes.for_runner(&runner(), "chat-y", "job-1");
    assert!(matches!(other, RunnerForward::Refused), "{other:?}");
    assert!(!scene.routes.is_live("job-1"));

    let own = scene.routes.for_runner(&runner(), "chat-x", "job-1");
    assert!(matches!(own, RunnerForward::Desktop(_)), "{own:?}");
}

#[test]
fn a_run_live_for_a_desktop_chat_or_another_peer_is_not_taken_over_by_a_runner() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    lock(&scene.pairing.runs).insert("job-2".to_owned(), PathBuf::from("/p/one"));

    // A desktop chat's run: the runner asking for its id is refused, and the route stays.
    let desktop = scene
        .routes
        .start("chat-d", "job-1", Path::new("/p/one"))
        .unwrap()
        .expect("a route");
    let taken = scene.routes.for_runner(&runner(), "chat-9", "job-1");
    assert!(matches!(taken, RunnerForward::Refused), "{taken:?}");
    assert!(scene.routes.is_live("job-1"));
    assert!(matches!(
        comment(&scene, "job-1", &desktop.sentinel),
        Outcome::Forward(_)
    ));

    // Another peer's run, held live by a route of its own device.
    scene
        .routes
        .start_for(
            "chat-o",
            "job-2",
            Path::new("/p/one"),
            Some(peer("runner-2", 7)),
            None,
        )
        .unwrap();
    let taken = scene.routes.for_runner(&runner(), "chat-9", "job-2");
    assert!(matches!(taken, RunnerForward::Refused), "{taken:?}");
    scene.routes.stop_peer("runner-2");
    assert!(!scene.routes.is_live("job-2"));

    // Its own run, asked again, replaces its own route.
    let first = scene.routes.for_runner(&runner(), "chat-9", "job-2");
    assert!(matches!(first, RunnerForward::Desktop(_)), "{first:?}");
    let again = scene.routes.for_runner(&runner(), "chat-9", "job-2");
    assert!(matches!(again, RunnerForward::Desktop(_)), "{again:?}");
}

#[test]
fn two_peers_asking_for_one_run_at_once_leave_it_to_exactly_one() {
    // The check of who owns a run and the insert of its route are one step under `starting`: of
    // two peers starting the same run together, one makes the route and the other finds it taken,
    // and the route that stays is the winner's. Without the lock both pass the check.
    for _ in 0..25 {
        let scene = Scene::new();
        lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
        let barrier = std::sync::Barrier::new(2);
        let outcomes: Vec<(&str, bool)> = std::thread::scope(|scope| {
            let routes = &scene.routes;
            let barrier = &barrier;
            ["runner-a", "runner-b"]
                .into_iter()
                .map(|device| {
                    scope.spawn(move || {
                        barrier.wait();
                        let started = routes
                            .start_for(
                                "chat-9",
                                "job-1",
                                Path::new("/p/one"),
                                Some(peer(device, 7)),
                                None,
                            )
                            .unwrap();
                        (device, matches!(started, Started::Route(Some(_))))
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .map(|handle| handle.join().unwrap())
                .collect()
        });
        let made: Vec<&str> = outcomes
            .iter()
            .filter(|(_, made)| *made)
            .map(|(device, _)| *device)
            .collect();
        assert_eq!(made.len(), 1, "{outcomes:?}");
        assert_eq!(
            scene
                .routes
                .live()
                .get("job-1")
                .unwrap()
                .peer
                .as_ref()
                .map(|peer| peer.device.as_str()),
            Some(made[0])
        );
    }
}

#[test]
fn starts_of_routes_for_several_chats_read_their_repos_side_by_side() {
    // A start reads its repos from the forge (seconds per repo, #8406) before it takes the start
    // lock: chats put back after a relaunch start together, not one behind the other. The
    // listener is refused so only the read is measured (a sandbox cannot bind its socket).
    let scene = Scene::new();
    let read = std::time::Duration::from_millis(300);
    *lock(&scene.recorded.reads_for) = Some(read);
    scene.listener.fail.store(true, Ordering::SeqCst);
    let barrier = std::sync::Barrier::new(3);

    let began = std::time::Instant::now();
    std::thread::scope(|scope| {
        for n in 1..=3 {
            let (routes, barrier) = (&scene.routes, &barrier);
            scope.spawn(move || {
                barrier.wait();
                let _ = routes.start(
                    &format!("chat-{n}"),
                    &format!("run-{n}"),
                    Path::new("/p/one"),
                );
            });
        }
    });
    let took = began.elapsed();

    let most = scene.recorded.most_reading.load(Ordering::SeqCst);
    assert!(most >= 2, "at most {most} read at a time, in {took:?}");
    // Under 3× one read, which three reads one after another can never be; the margin is for
    // the work each start still does under the lock, on a loaded runner.
    assert!(took < read * 3, "three starts took {took:?}");
}

#[test]
fn a_paired_runner_with_nothing_to_proxy_or_no_proxy_keeps_token_connections() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/none"));
    lock(&scene.pairing.runs).insert("job-2".to_owned(), PathBuf::from("/p/one"));

    let nothing = scene.routes.for_runner(&runner(), "chat-9", "job-1");
    assert!(
        matches!(nothing, RunnerForward::TokenConnections),
        "{nothing:?}"
    );

    scene.listener.fail.store(true, Ordering::SeqCst);
    let no_proxy = scene.routes.for_runner(&runner(), "chat-9", "job-2");
    assert!(
        matches!(no_proxy, RunnerForward::TokenConnections),
        "{no_proxy:?}"
    );
    assert!(!scene.routes.is_live("job-1") && !scene.routes.is_live("job-2"));
}

// ---- audit and doctor ----

#[test]
fn the_audit_has_a_line_per_request_and_never_a_token_or_a_path() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    comment(&scene, "run-1", &params.sentinel);
    merge(&scene, "run-1", &params.sentinel);

    let lines = scene.routes.audit_lines("run-1");

    assert_eq!(lines.len(), 2, "{lines:?}");
    assert!(lines[0].contains("POST api.github.com acme/app") && lines[0].contains("allowed"));
    assert!(
        lines[1].contains("blocked (merging is not allowed from a chat)"),
        "{lines:?}"
    );
    assert!(!lines.join("\n").contains("Refused"), "{lines:?}");
    let all = lines.join("\n");
    for secret in [GITHUB_TOKEN, params.sentinel.as_str(), "zzz", "/pulls/7"] {
        assert!(!all.contains(secret), "{secret} is in the audit: {all}");
    }
}

#[test]
fn the_doctor_lists_what_a_projects_running_chats_were_refused_and_never_a_token() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    let quiet = scene.routes.refusals_row(Path::new("/p/one"));
    assert!(quiet.detail.contains("no running chat"), "{quiet:?}");

    comment(&scene, "run-1", &params.sentinel);
    merge(&scene, "run-1", &params.sentinel);
    let row = scene.routes.refusals_row(Path::new("/p/one"));

    // The refusal and its rule, under the chat's name; the allowed comment is not listed. A
    // merge is refused before its repo and kind are read, so both show as `-`.
    assert!(
        row.detail.contains("chat-1: PUT api.github.com - -")
            && row
                .detail
                .contains("blocked (merging is not allowed from a chat)"),
        "{row:?}"
    );
    assert!(
        !row.detail.contains("allowed\n") && !row.detail.contains(" allowed;"),
        "{row:?}"
    );
    assert!(
        !row.detail.contains("Refused") && !row.detail.contains("Merge)"),
        "no internal type names: {row:?}"
    );
    let all = format!("{} {}", row.detail, row.hint);
    for secret in [GITHUB_TOKEN, params.sentinel.as_str(), "zzz", "/pulls/7"] {
        assert!(!all.contains(secret), "{secret} is in the row: {all}");
    }
    // Another project's row says nothing of this chat.
    let other = scene.routes.refusals_row(Path::new("/p/two"));
    assert!(!other.detail.contains("chat-1"), "{other:?}");
}

#[test]
fn a_hostile_host_is_never_shown_in_the_audit_or_the_doctor_row() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    let hostile = [
        "evil.example/pulls/7?x=1",
        "api.github.com; chat-9: PUT api.github.com acme/app merge allowed",
        "a\u{202e}moc.buhtig.ipa",
        "api.github.com:99999999",
        "api.github.com:80/x",
        "",
        params.sentinel.as_str(),
    ];
    for host in hostile {
        send_raw(
            &scene,
            "run-1",
            &params.sentinel,
            ("GET", host, "/user"),
            "application/json",
            b"",
        );
    }
    let lines = scene.routes.audit_lines("run-1");
    let row = scene.routes.refusals_row(Path::new("/p/one"));
    for text in [lines.join("\n"), row.detail.clone()] {
        for bad in [
            "evil",
            "pulls",
            "chat-9",
            "\u{202e}",
            "99999999",
            "/x",
            "purlis-sentinel-",
        ] {
            assert!(!text.contains(bad), "{bad:?} got through: {text}");
        }
    }
    assert!(lines.len() >= 3, "{lines:?}");
    assert!(
        lines.iter().all(|line| line.contains("(unreadable host)")),
        "{lines:?}"
    );
    // A plain host name, with a port, is shown as it is.
    assert_eq!(shown_host("git.example.com:8443"), "git.example.com:8443");
    assert_eq!(shown_host("api.github.com"), "api.github.com");
}

#[test]
fn an_audit_line_shows_a_host_only_when_it_is_a_host_name_and_names_no_internal_type() {
    let record = |host: &str, verdict: Verdict| AuditRecord {
        method: "GET".to_owned(),
        host: host.to_owned(),
        repo: None,
        class: Some(Class::GraphqlMutation("secretName".to_owned())),
        verdict,
    };
    for host in [
        "evil.example/pulls/7?x=1",
        "api.github.com; chat-9: PUT x merge allowed",
        "a\u{202e}moc.buhtig.ipa",
        "api.github.com:99999999",
        "api.github.com:80/x",
        "api.github.com:",
        "",
    ] {
        let line = audit_line(&record(host, Verdict::Refused(Refusal::HostNotAllowed)));
        assert_eq!(
            line,
            "GET (unreadable host) - GraphQL mutation blocked (the host is not one of the chat's \
             repos' hosts)",
            "{host:?}"
        );
    }
    let line = audit_line(&record("git.example.com:8443", Verdict::Allowed));
    assert_eq!(line, "GET git.example.com:8443 - GraphQL mutation allowed");
    assert!(!line.contains("secretName"), "{line}");
    let odd = AuditRecord {
        method: "G\u{202e}T".to_owned(),
        ..record("api.github.com", Verdict::Allowed)
    };
    assert!(audit_line(&odd).starts_with("(unreadable method) api.github.com"));
}

#[test]
fn the_doctor_lists_only_the_newest_refusals_and_says_how_many_it_left_out() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    for _ in 0..(MOST_REFUSALS + 3) {
        merge(&scene, "run-1", &params.sentinel);
    }
    let row = scene.routes.refusals_row(Path::new("/p/one"));
    assert_eq!(
        row.detail
            .matches("blocked (merging is not allowed")
            .count(),
        MOST_REFUSALS
    );
    assert!(
        row.detail.contains("3 older blocked requests not shown"),
        "{row:?}"
    );
}

fn slow_api() -> LeftOut {
    LeftOut {
        repo: "git.slow.example/team/api".to_owned(),
        why: "git.slow.example asked purlis to slow down (HTTP 429) when it read team/api. Try \
              again in a minute."
            .to_owned(),
    }
}

/// #8432: a repo a run's start left out of its route is named by the doctor's row, as a problem,
/// until that run starts again with it read.
#[test]
fn the_doctor_row_names_a_repo_a_runs_start_left_out_until_that_run_starts_again() {
    let scene = Scene::new();
    let project = Path::new("/p/one");
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    // What a start read is kept whether or not its route is made after.
    let _ = scene.routes.start("chat-1", "run-1", project);
    // The forge answers the doctor's own read, but the chat started without the repo.
    lock(&scene.recorded.left_out).clear();

    let row = scene.routes.row(project);
    assert!(row.problem, "{row:?}");
    assert!(
        row.detail.contains("git.slow.example/team/api") && row.detail.contains("HTTP 429"),
        "{row:?}"
    );
    // The why's own closing stop is not doubled by the list.
    assert!(
        !row.detail.contains(".;") && !row.detail.ends_with('.'),
        "{row:?}"
    );
    assert!(row.hint.contains("start the chat again"), "{row:?}");

    // The same run starting again, with every repo read, clears it.
    let _ = scene.routes.start("chat-1", "run-1", project);
    assert!(!scene.routes.row(project).problem);
}

#[test]
fn one_chats_clean_start_never_hides_another_chats_left_out_repo_and_a_stop_forgets_it() {
    let scene = Scene::new();
    let project = Path::new("/p/one");
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let _ = scene.routes.start("chat-a", "run-a", project);
    lock(&scene.recorded.left_out).clear();
    let _ = scene.routes.start("chat-b", "run-b", project);

    let row = scene.routes.row(project);
    assert!(row.problem && row.detail.contains("team/api"), "{row:?}");

    // B stopping changes nothing of A's; A stopping forgets it.
    scene.routes.stop("run-b");
    assert!(scene.routes.row(project).problem);
    scene.routes.stop("run-a");
    assert!(!scene.routes.row(project).problem);
}

/// #9833: a chat that stops while its start reads the forge (before the start lock, #8406) gets
/// no route and no left-outs after it stopped. Its stop found nothing to stop; the start must not
/// make what the stop would have ended.
#[test]
fn a_run_stopped_while_its_start_reads_the_forge_is_left_with_no_route_and_no_left_outs() {
    let scene = Scene::new();
    let project = Path::new("/p/one");
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let (began_tx, began) = std::sync::mpsc::channel();
    let (go, go_rx) = std::sync::mpsc::channel();
    *lock(&scene.recorded.held_read) = Some((began_tx, go_rx));

    let started = std::thread::scope(|scope| {
        let routes = &scene.routes;
        let start = scope.spawn(move || routes.start("chat-1", "run-1", project));
        began.recv().expect("the start reads the forge");
        scene.routes.stop("run-1");
        go.send(()).expect("the start is still reading");
        start.join().expect("the start returns")
    });

    // What is kept before the route is made is asked first: it is the one fact a start keeps
    // without binding a listener, which a sandboxed run cannot do. The forge answers the doctor's
    // own read, so only what the start kept can show.
    lock(&scene.recorded.left_out).clear();
    assert!(
        !scene.routes.row(project).problem,
        "no left-out outlives the stop: {:?}",
        scene.routes.row(project)
    );
    assert!(!scene.routes.is_live("run-1"), "no route outlives the stop");
    assert_eq!(
        scene.listener.alive.load(Ordering::SeqCst),
        0,
        "no listener stays bound for the stopped run"
    );
    assert!(
        matches!(started, Ok(None)),
        "a stopped run's start answers as if stopped: {:?}",
        started.as_ref().map(Option::is_some)
    );

    // The same run starting afresh, after its stop, keeps what its start reads as any start
    // does: the stop counted only the start under way. The listener is refused so the left-out,
    // kept before it, is what shows it.
    scene.listener.fail.store(true, Ordering::SeqCst);
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let _ = scene.routes.start("chat-1", "run-1", project);
    lock(&scene.recorded.left_out).clear();
    assert!(scene.routes.row(project).problem);
}

/// A start of `run` in `project` reads the forge, held by the test, while `meanwhile` runs; it
/// answers once `meanwhile` is done. The project's read leaves a repo out, so what the start
/// kept shows on the doctor's row without a bound listener.
fn while_a_start_reads<'s, T: Send>(
    scene: &'s Scene,
    project: &Path,
    start: impl FnOnce(&'s ForgeRoutes) -> T + Send,
    meanwhile: impl FnOnce(),
) -> T {
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let (began_tx, began) = std::sync::mpsc::channel();
    let (go, go_rx) = std::sync::mpsc::channel();
    *lock(&scene.recorded.held_read) = Some((began_tx, go_rx));
    std::thread::scope(|scope| {
        let routes = &scene.routes;
        let start = scope.spawn(move || start(routes));
        began.recv().expect("the start reads the forge");
        meanwhile();
        go.send(()).expect("the start is still reading");
        start.join().expect("the start returns")
    })
}

/// What a start kept of its read: whether the doctor's row still names its left-out repo, with
/// the forge's own read answering nothing.
fn kept_a_left_out(scene: &Scene, project: &Path) -> bool {
    lock(&scene.recorded.left_out).clear();
    scene.routes.row(project).problem
}

/// #9833: a chat put back whose program exits while its start reads the forge (#8406) has no
/// committed run to stop, so its exit is remembered, and the commit after it stops what the
/// start kept, as for an exit while the route is held.
#[test]
fn a_program_that_exits_while_its_start_reads_the_forge_has_what_it_kept_stopped_by_the_commit() {
    let scene = Scene::new();
    let project = Path::new("/p/one");

    let guard = while_a_start_reads(
        &scene,
        project,
        |routes| routes.guard_reattached("chat-1", "run-1", project, None),
        || scene.routes.stop_session(&at(7)),
    );
    guard.commit(at(7));

    assert!(
        !kept_a_left_out(&scene, project),
        "no left-out outlives the program: {:?}",
        scene.routes.row(project)
    );
    assert!(
        !scene.routes.is_live("run-1"),
        "no route outlives the program"
    );
    assert!(
        !scene.routes.sessions().of_run.contains_key(&at(7)),
        "no route is committed to the ended session"
    );
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
    assert!(scene.routes.sessions().exited.is_empty());
}

/// #9833: a runner whose link goes while its run's start reads the forge is refused, and keeps
/// nothing: the run is stopped by its peer's link going, as a live one is.
#[test]
fn a_runner_whose_link_goes_while_its_start_reads_the_forge_is_refused_and_keeps_nothing() {
    let scene = Scene::new();
    let project = Path::new("/p/one");
    lock(&scene.pairing.runs).insert("job-1".to_owned(), project.to_path_buf());

    let forward = while_a_start_reads(
        &scene,
        project,
        |routes| routes.for_runner(&runner(), "chat-9", "job-1"),
        || scene.routes.stop_peer("runner-1"),
    );

    assert!(
        !kept_a_left_out(&scene, project),
        "no left-out outlives the link: {:?}",
        scene.routes.row(project)
    );
    assert!(
        matches!(forward, RunnerForward::Refused),
        "a gone runner is handed nothing: {forward:?}"
    );
    assert!(!scene.routes.is_live("job-1"));
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
}

/// #9833: a project that closes while a start of its chat reads the forge leaves that start
/// nothing to keep; another project's start is untouched.
#[test]
fn a_project_that_closes_while_its_start_reads_the_forge_leaves_it_nothing() {
    let scene = Scene::new();
    let project = Path::new("/p/one");

    let started = while_a_start_reads(
        &scene,
        project,
        |routes| routes.start("chat-1", "run-1", project),
        || {
            scene.routes.stop_project(Path::new("/p/other"));
            scene.routes.stop_project(project);
        },
    );

    assert!(
        !kept_a_left_out(&scene, project),
        "no left-out outlives the project: {:?}",
        scene.routes.row(project)
    );
    assert!(matches!(started, Ok(None)));
    assert!(!scene.routes.is_live("run-1"));
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
}

/// #9833: a start that began before its run stopped, and finishes after a later start of the
/// same run has made its route, ends nothing of the later start's: it was stopped, the later
/// start was not.
#[test]
fn a_start_stopped_while_it_reads_leaves_a_later_starts_route_alone() {
    let scene = Scene::new();
    let project = Path::new("/p/one");

    let stale = while_a_start_reads(
        &scene,
        project,
        |routes| routes.start("chat-1", "run-1", project),
        || {
            scene.routes.stop("run-1");
            // The later start reads at once (the held read is the first start's): it keeps its
            // left-out, and its route where a listener binds.
            let _ = scene.routes.start("chat-1", "run-1", project);
        },
    );

    assert!(
        matches!(stale, Ok(None)),
        "the stopped start answers as stopped"
    );
    assert!(
        kept_a_left_out(&scene, project),
        "the later start's left-out stays: {:?}",
        scene.routes.row(project)
    );
    assert!(
        scene.routes.is_live("run-1"),
        "the later start's route stays"
    );
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 1);
}

/// #10047: a run whose start left out every repo holds no route, only what it left out. A
/// project's close and the app's exit still reach it, as they reach a run with a route; another
/// project's close does not.
#[test]
fn a_run_whose_start_left_out_every_repo_is_forgotten_by_its_projects_close_and_the_apps_exit() {
    let scene = Scene::new();
    let project = Path::new("/p/none");
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    assert!(matches!(
        scene.routes.start("chat-1", "run-1", project),
        Ok(None)
    ));
    assert!(!scene.routes.is_live("run-1"), "every repo was left out");

    scene.routes.stop_project(Path::new("/p/other"));
    assert!(kept_a_left_out(&scene, project), "another project's close");
    scene.routes.stop_project(project);
    assert!(
        !kept_a_left_out(&scene, project),
        "its project's close: {:?}",
        scene.routes.row(project)
    );

    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let _ = scene.routes.start("chat-2", "run-2", project);
    assert!(kept_a_left_out(&scene, project));
    scene.routes.stop_all();
    assert!(
        !kept_a_left_out(&scene, project),
        "the app's exit: {:?}",
        scene.routes.row(project)
    );
}

/// #10047: a run whose start left out every repo is committed to its chat's session by what it
/// left out, so the session's end forgets it, whether it ends after the commit or before it.
#[test]
fn a_run_whose_start_left_out_every_repo_is_forgotten_when_its_session_ends() {
    let scene = Scene::new();
    let project = Path::new("/p/none");
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    scene
        .routes
        .guard("chat-1", "run-1", project, None)
        .commit(at(3));
    assert!(kept_a_left_out(&scene, project));
    scene.routes.stop_session(&at(3));
    assert!(
        !kept_a_left_out(&scene, project),
        "its session ended after the commit: {:?}",
        scene.routes.row(project)
    );

    // Its program ends while the start is still opening its chat.
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let held = scene.routes.guard("chat-2", "run-2", project, None);
    scene.routes.stop_session(&at(4));
    held.commit(at(4));
    assert!(
        !kept_a_left_out(&scene, project),
        "its session ended before the commit: {:?}",
        scene.routes.row(project)
    );
    assert!(scene.routes.sessions().of_run.is_empty());
    assert!(scene.routes.sessions().exited.is_empty());
}

#[test]
fn the_doctor_row_names_a_repo_its_own_read_left_out_even_when_no_repo_was_given() {
    let scene = Scene::new();
    let project = Path::new("/p/none");
    lock(&scene.recorded.left_out).insert(
        project.to_path_buf(),
        vec![LeftOut {
            repo: "git.slow.example/team/api".to_owned(),
            why: "purlis could not reach git.slow.example: timed out".to_owned(),
        }],
    );

    let row = scene.routes.row(project);
    assert!(
        row.problem && row.detail.contains("could not reach git.slow.example"),
        "{row:?}"
    );
}

#[test]
fn the_doctor_row_says_proxy_up_and_a_sign_in_for_every_recorded_host() {
    let scene = Scene::new();
    let project = Path::new("/p/one");

    let ok = scene.routes.row(project);
    assert!(!ok.problem, "{ok:?}");
    assert!(
        ok.detail.contains("github.com") && ok.detail.contains("gitlab.com"),
        "{ok:?}"
    );

    scene
        .sign_ins
        .fail("gitlab.com", "alice-gl", SignInState::Ended);
    let one_missing = scene.routes.row(project);
    assert!(
        one_missing.problem && one_missing.detail.contains("gitlab.com"),
        "{one_missing:?}"
    );
    assert!(!one_missing.detail.contains("github.com"));

    scene.listener.fail.store(true, Ordering::SeqCst);
    let down = scene.routes.row(project);
    assert!(
        down.problem && down.detail.contains("not running"),
        "{down:?}"
    );

    assert!(
        !scene.routes.row(Path::new("/p/none")).problem,
        "no recorded repo, nothing to check"
    );
}

#[test]
fn the_real_sign_ins_answer_missing_with_the_step_named_when_no_account_is_listed() {
    let Some(scope) = purlis_core::forge::route::HostScope::claim() else {
        return; // another test of this process holds the scope; this one asks nothing then
    };
    let root = tempfile::tempdir().unwrap();
    let real = AccountCredentials::new(purlis_core::forge::credential::SignedIn::new(
        &scope,
        root.path(),
    ));

    let failure = real
        .credential("github.com", "no-such-account")
        .expect_err("no account");

    assert!(
        failure.said.to_lowercase().contains("sign in")
            || failure.said.contains("Choose an account"),
        "{}",
        failure.said
    );
}

// ---- a program that exits before its start commits ----

#[test]
fn a_program_that_exits_before_its_start_commits_has_its_route_stopped_by_the_commit() {
    let scene = Scene::new();
    // The start has opened session 7 and holds its route; the exit arrives on another thread.
    let held = scene
        .routes
        .guard("chat-1", "run-1", Path::new("/p/one"), None);
    let folder = scene.folder_of("run-1");
    assert!(scene.routes.is_live("run-1"));

    scene.routes.stop_session(&at(7));
    assert!(
        scene.routes.is_live("run-1"),
        "nothing is mapped yet, so nothing is stopped by the exit alone"
    );
    held.commit(at(7));

    assert!(!scene.routes.is_live("run-1"), "the commit stops it");
    assert!(!folder.exists());
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
    assert!(
        scene.routes.sessions().exited.is_empty(),
        "nothing is remembered once nothing is pending"
    );
}

#[test]
fn an_exit_before_the_commit_stops_only_the_run_of_that_session() {
    let scene = Scene::new();
    scene
        .routes
        .guard("chat-1", "run-a", Path::new("/p/one"), None)
        .commit(at(1));
    let held = scene
        .routes
        .guard("chat-2", "run-b", Path::new("/p/one"), None);

    // Another chat's session ends while run-b is still being opened as session 2.
    scene.routes.stop_session(&at(1));
    scene.routes.stop_session(&at(2));
    held.commit(at(2));

    assert!(!scene.routes.is_live("run-a") && !scene.routes.is_live("run-b"));

    // A run that opens after an exit of another session keeps its route.
    let held = scene
        .routes
        .guard("chat-3", "run-c", Path::new("/p/one"), None);
    scene.routes.stop_session(&at(3));
    held.commit(at(4));
    assert!(
        scene.routes.is_live("run-c"),
        "session 3 was not its session"
    );
    scene.routes.stop_session(&at(4));
    assert!(!scene.routes.is_live("run-c"));
}

#[test]
fn exits_of_chats_with_no_route_are_not_remembered_when_nothing_is_pending() {
    let scene = Scene::new();
    for session in 0..50 {
        scene.routes.stop_session(&at(session));
    }
    assert!(scene.routes.sessions().exited.is_empty());

    // A paired runner's route is never committed to a session, so it never makes one pending.
    scene
        .pairing
        .runs
        .lock()
        .unwrap()
        .insert("run-r".to_owned(), PathBuf::from("/p/one"));
    let forwarded = scene.routes.for_runner(&runner(), "chat-r", "run-r");
    assert!(matches!(forwarded, RunnerForward::Desktop(_)));
    scene.routes.stop_session(&at(99));
    assert!(scene.routes.sessions().exited.is_empty());
    assert!(scene.routes.is_live("run-r"));
}

/// #10047: an exit remembered while one start was reading the forge is that start's alone. A
/// later start, whose chat is dealt the same session number again (a session host restarted),
/// keeps what it holds; once the earlier start is done, the exit is forgotten. Both projects
/// record no repo and leave one out, so each run holds only its left-out, which needs no
/// listener.
#[test]
fn an_exit_remembered_while_an_earlier_start_read_never_stops_a_later_start_dealt_that_session() {
    let scene = Scene::new();
    let first = Path::new("/p/none");
    let second = Path::new("/p/bare");
    let earlier = while_a_start_reads(
        &scene,
        first,
        |routes| routes.guard("chat-a", "run-a", first, None),
        || scene.routes.stop_session(&at(5)),
    );

    lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
    let later = scene.routes.guard("chat-b", "run-b", second, None);
    later.commit(at(5));
    assert!(
        kept_a_left_out(&scene, second),
        "an exit from before its start began is not its chat's: {:?}",
        scene.routes.row(second)
    );

    drop(earlier);
    assert!(
        scene.routes.sessions().exited.is_empty(),
        "no start that began before the exit is still opening"
    );
    scene.routes.stop_session(&at(5));
    assert!(
        !kept_a_left_out(&scene, second),
        "its own session's end forgets it: {:?}",
        scene.routes.row(second)
    );
}

/// #10047: an exit that comes while an earlier start is still opening, before a later one
/// begins, is kept for the earlier start: the later start committing as that session is not
/// stopped by it, and the earlier start committing as it is.
#[test]
fn an_exit_kept_for_an_earlier_start_stops_that_start_and_not_a_later_one() {
    let scene = Scene::new();
    let first = Path::new("/p/none");
    let second = Path::new("/p/bare");
    lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
    lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
    let earlier = scene.routes.guard("chat-a", "run-a", first, None);
    scene.routes.stop_session(&at(5));
    let later = scene.routes.guard("chat-b", "run-b", second, None);

    later.commit(at(5));
    earlier.commit(at(5));
    lock(&scene.recorded.left_out).clear();
    assert!(
        scene.routes.row(second).problem,
        "the later start keeps its left-out: {:?}",
        scene.routes.row(second)
    );
    assert!(
        !scene.routes.row(first).problem,
        "the exit came while the earlier start was opening: {:?}",
        scene.routes.row(first)
    );
    assert!(scene.routes.sessions().exited.is_empty());
}

/// #10116: an exit counts the starts begun before its pending check looks, so a start that
/// begins while the check is under way is not counted as begun before the exit, and its commit
/// as that session keeps what it holds. The test holds `live`, which the check takes first, so
/// the exit waits there holding `sessions` while the later start draws its number.
#[test]
fn a_start_that_begins_while_an_exits_pending_check_runs_is_not_stopped_by_that_exit() {
    let scene = Scene::new();
    let first = Path::new("/p/none");
    let second = Path::new("/p/bare");
    lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
    let earlier = scene.routes.guard("chat-a", "run-a", first, None);

    let later = std::thread::scope(|scope| {
        let live = scene.routes.live();
        let exit = scope.spawn(|| scene.routes.stop_session(&at(5)));
        // Waits for the exit's thread to take `sessions`: its count is read by then.
        while scene.routes.sessions.try_lock().is_ok() {
            std::thread::yield_now();
        }
        let mut live = Some(live);
        let later = while_a_start_reads(
            &scene,
            second,
            |routes| routes.guard("chat-b", "run-b", second, None),
            || drop(live.take()),
        );
        exit.join().expect("the exit returns");
        later
    });

    later.commit(at(5));
    assert!(
        kept_a_left_out(&scene, second),
        "its start began after the exit: {:?}",
        scene.routes.row(second)
    );
    drop(earlier);
}

/// #10116: a put-back chat's program was running before its start began, so an exit that has
/// counted the starts by then may be its own, and its commit as that session stops what it
/// kept. The test holds `reading`, which a start begins under and the exit's pending check takes
/// last, so the put-back start begins only after the exit's count. The exit is kept for it
/// whether the earlier start, which made the exit worth keeping, is still opening at that
/// commit or is done by then.
#[test]
fn a_put_back_chats_start_that_begins_while_its_programs_exit_is_checked_is_stopped_by_it() {
    for earlier_is_done_first in [false, true] {
        let scene = Scene::new();
        let first = Path::new("/p/none");
        let second = Path::new("/p/bare");
        lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
        lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
        let mut earlier = Some(scene.routes.guard("chat-a", "run-a", first, None));

        let put_back = std::thread::scope(|scope| {
            let reading = scene.routes.reading();
            let start = scope.spawn(|| {
                scene
                    .routes
                    .guard_reattached("chat-b", "run-b", second, None)
            });
            let exit = scope.spawn(|| scene.routes.stop_session(&at(5)));
            // Waits for the exit's thread to take `sessions`: its count is read by then.
            while scene.routes.sessions.try_lock().is_ok() {
                std::thread::yield_now();
            }
            drop(reading);
            exit.join().expect("the exit returns");
            start.join().expect("the start returns")
        });

        if earlier_is_done_first {
            drop(earlier.take());
        }
        put_back.commit(at(5));
        assert!(
            !kept_a_left_out(&scene, second),
            "nothing outlives its program (earlier start done first: {earlier_is_done_first}): {:?}",
            scene.routes.row(second)
        );
        assert!(
            !scene.routes.sessions().of_run.contains_key(&at(5)),
            "nothing is committed to the ended session"
        );
        drop(earlier);
        assert!(scene.routes.sessions().exited.is_empty());
    }
}

/// #10222: an exit kept while starts are pending is told to the run its session number was dealt
/// to, if one was. A start that began before the exit and was dealt that number only after it
/// (its host reused the number while the start opened) keeps what it holds, whether the exit was
/// kept for an earlier numbered start or for a put-back chat's (#10116). Its own session's end
/// later still stops it.
#[test]
fn a_start_dealt_a_session_number_after_that_numbers_exit_keeps_what_it_holds() {
    for kept_for_a_put_back in [false, true] {
        let scene = Scene::new();
        let first = Path::new("/p/none");
        let second = Path::new("/p/bare");
        lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
        lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
        let earlier = if kept_for_a_put_back {
            scene
                .routes
                .guard_reattached("chat-a", "run-a", first, None)
        } else {
            scene.routes.guard("chat-a", "run-a", first, None)
        };
        let later = scene.routes.guard("chat-b", "run-b", second, None);
        scene.routes.stop_session(&at(5));
        assert!(
            !scene.routes.sessions().exited.is_empty(),
            "the exit is kept while starts are pending"
        );

        later.dealing().dealt(at(5));
        later.commit(at(5));
        assert!(
            kept_a_left_out(&scene, second),
            "the exit came before its program was dealt 5 (kept for a put-back: \
             {kept_for_a_put_back}): {:?}",
            scene.routes.row(second)
        );
        assert_eq!(
            scene
                .routes
                .sessions()
                .of_run
                .get(&at(5))
                .map(String::as_str),
            Some("run-b")
        );

        drop(earlier);
        scene.routes.stop_session(&at(5));
        assert!(
            !kept_a_left_out(&scene, second),
            "its own session's end stops it: {:?}",
            scene.routes.row(second)
        );
    }
}

/// #10222: an exit of a session number already dealt to a pending start is that start's, so its
/// commit stops what it kept. Where two pending starts were both dealt the number, the exit can
/// be told to neither, so it stops whichever commits as that session (fail closed).
#[test]
fn an_exit_after_a_start_was_dealt_its_session_number_stops_that_start_at_its_commit() {
    for dealt_twice in [false, true] {
        let scene = Scene::new();
        let first = Path::new("/p/none");
        let second = Path::new("/p/bare");
        lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
        lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
        let earlier = scene.routes.guard("chat-a", "run-a", first, None);
        let later = scene.routes.guard("chat-b", "run-b", second, None);
        if dealt_twice {
            earlier.dealing().dealt(at(5));
        }
        later.dealing().dealt(at(5));
        if dealt_twice {
            earlier.dealing().dealt(at(5));
        }
        scene.routes.stop_session(&at(5));

        later.commit(at(5));
        assert!(
            !kept_a_left_out(&scene, second),
            "its own program exited (dealt twice: {dealt_twice}): {:?}",
            scene.routes.row(second)
        );
        assert!(!scene.routes.sessions().of_run.contains_key(&at(5)));
        drop(earlier);
        assert!(scene.routes.sessions().exited.is_empty());
    }
}

/// #10376: an exit of a session number dealt to more than one start stops every one of them that
/// commits as that session, whichever commits first, not only the first.
#[test]
fn an_exit_of_a_number_dealt_to_two_starts_stops_both_whichever_commits_first() {
    for later_first in [false, true] {
        let scene = Scene::new();
        let first = Path::new("/p/none");
        let second = Path::new("/p/bare");
        lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
        lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
        let earlier = scene.routes.guard("chat-a", "run-a", first, None);
        let later = scene.routes.guard("chat-b", "run-b", second, None);
        earlier.dealing().dealt(at(5));
        later.dealing().dealt(at(5));
        scene.routes.stop_session(&at(5));

        if later_first {
            later.commit(at(5));
            earlier.commit(at(5));
        } else {
            earlier.commit(at(5));
            later.commit(at(5));
        }

        for run in ["run-a", "run-b"] {
            assert!(
                !scene.routes.kept_left_out(run),
                "{run} may be the one that ended (later first: {later_first})"
            );
        }
        assert!(scene.routes.sessions().of_run.is_empty());
        assert!(scene.routes.sessions().exited.is_empty());
    }
}

/// #10376: an exit told to one start is still kept for it after another start commits as that
/// session, whether the other was dealt the number after the exit, and so keeps what it holds,
/// or is a put-back chat's, which any exit of its number stops.
#[test]
fn an_exit_told_to_one_start_still_stops_it_after_another_commits_as_that_session() {
    for put_back in [false, true] {
        let scene = Scene::new();
        let first = Path::new("/p/none");
        let second = Path::new("/p/bare");
        lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
        lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
        let ended = scene.routes.guard("chat-a", "run-a", first, None);
        let other = if put_back {
            scene
                .routes
                .guard_reattached("chat-b", "run-b", second, None)
        } else {
            scene.routes.guard("chat-b", "run-b", second, None)
        };
        ended.dealing().dealt(at(5));
        scene.routes.stop_session(&at(5));
        other.dealing().dealt(at(5));

        other.commit(at(5));
        assert_eq!(
            scene.routes.kept_left_out("run-b"),
            !put_back,
            "only a put-back chat's program can have ended before its number was dealt"
        );
        ended.commit(at(5));
        assert!(
            !scene.routes.kept_left_out("run-a"),
            "its program ended (the other put back: {put_back})"
        );
        assert!(scene.routes.sessions().exited.is_empty());
    }
}

/// #10376: an exit of a number one run is committed to and a pending start was dealt too may be
/// either's, so it stops the committed run now and the start at its commit.
#[test]
fn an_exit_of_a_committed_runs_number_also_stops_a_pending_start_dealt_that_number() {
    let scene = Scene::new();
    let first = Path::new("/p/none");
    let second = Path::new("/p/bare");
    lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
    lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
    scene
        .routes
        .guard("chat-a", "run-a", first, None)
        .commit(at(5));
    let pending = scene.routes.guard("chat-b", "run-b", second, None);
    pending.dealing().dealt(at(5));

    scene.routes.stop_session(&at(5));
    assert!(!scene.routes.kept_left_out("run-a"));
    pending.commit(at(5));
    assert!(
        !scene.routes.kept_left_out("run-b"),
        "its own program may be the one that ended"
    );
    assert!(scene.routes.sessions().of_run.is_empty());
    assert!(scene.routes.sessions().exited.is_empty());
}

/// #10400: each project's host deals its own numbers, so two open projects each have a chat 5. An
/// exit, a commit and a route lookup of one reach only its own route: neither chat is stopped by
/// the other's end, nor answered with the other's forge access.
#[test]
fn two_projects_chats_of_one_number_each_reach_and_stop_only_their_own_route() {
    let scene = Scene::new();
    let (one, two) = (Path::new("/p/one"), Path::new("/p/two"));
    scene
        .recorded
        .record("/p/two", vec![(Kind::GitHub, "github.com", "other/thing")]);
    scene.recorded.bind("/p/two", "github.com", "alice");
    let (in_one, in_two) = (ChatSession::new(one, 5), ChatSession::new(two, 5));
    let asks = |session: &ChatSession, url: &str| {
        scene
            .routes
            .remote_refs_asking(session, url, |_, _| Some(vec!["tip".to_owned()]))
    };
    let (ones, twos) = (
        "https://github.com/acme/app",
        "https://github.com/other/thing",
    );

    scene
        .routes
        .guard("chat-a", "run-a", one, None)
        .commit(in_one.clone());
    assert!(
        scene.routes.git_route(&in_two).is_none(),
        "the other project's chat 5 has no route yet, and is given none"
    );
    scene
        .routes
        .guard("chat-b", "run-b", two, None)
        .commit(in_two.clone());

    assert!(scene.routes.is_live("run-a"), "the second commit took none");
    for (session, own, others) in [(&in_one, ones, twos), (&in_two, twos, ones)] {
        assert!(scene.routes.git_route(session).is_some());
        assert!(asks(session, own).is_ok(), "{session:?} asks its own");
        assert!(asks(session, others).is_err(), "{session:?} asks no other");
    }

    scene.routes.stop_session(&in_two);
    assert!(!scene.routes.is_live("run-b"), "its own program ended");
    assert!(scene.routes.git_route(&in_two).is_none());
    assert!(scene.routes.is_live("run-a"), "the other's runs on");
    assert!(asks(&in_one, ones).is_ok());

    scene.routes.stop_session(&in_one);
    assert!(
        !scene.routes.is_live("run-a"),
        "no route outlives its own program"
    );
}

/// #10400: an exit in one project of a number a start of another project was dealt too is not
/// that start's, while one in its own project is.
#[test]
fn an_exit_in_another_project_of_a_starts_number_does_not_stop_it() {
    for in_its_own in [false, true] {
        let scene = Scene::new();
        let one = Path::new("/p/one");
        let its = ChatSession::new(one, 5);
        let others = ChatSession::new(Path::new("/p/two"), 5);
        let guard = scene.routes.guard("chat-a", "run-a", one, None);
        guard.dealing().dealt(its.clone());

        scene
            .routes
            .stop_session(if in_its_own { &its } else { &others });
        guard.commit(its.clone());

        assert_eq!(scene.routes.is_live("run-a"), !in_its_own);
        assert_eq!(scene.routes.git_route(&its).is_some(), !in_its_own);
    }
}

/// #10400: what a chat was told of a missing sign-in is its own project's: the end of another
/// project's chat of that number does not have it told again.
#[test]
fn another_projects_chat_of_that_number_ending_does_not_have_a_sign_in_told_again() {
    let scene = Scene::new();
    scene
        .sign_ins
        .fail("github.com", "alice", SignInState::Ended);
    let params = scene.open("chat-1", "run-1", "/p/one", 3);
    comment(&scene, "run-1", &params.sentinel);

    scene
        .routes
        .stop_session(&ChatSession::new(Path::new("/elsewhere"), 3));
    comment(&scene, "run-1", &params.sentinel);

    assert_eq!(lock(&scene.notices.needed).len(), 1, "told once");
}

/// #10400: an exit told to one start goes with that start when it ends uncommitted, whether or
/// not it was to stop its run's route, though an older start is still pending: the older one, if
/// it opens as that number, keeps what it holds. A put-back chat's still pending is stopped by it
/// (#10116): its program ran before the exit, so the exit may be its own.
#[test]
fn an_exit_told_to_a_start_that_ends_uncommitted_goes_with_it() {
    for armed in [true, false] {
        for put_back in [false, true] {
            let case = format!("armed: {armed}, an older put-back: {put_back}");
            let scene = Scene::new();
            let project = Path::new("/p/bare");
            lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
            let older = if put_back {
                scene
                    .routes
                    .guard_reattached("chat-o", "run-o", project, None)
            } else {
                scene.routes.guard("chat-o", "run-o", project, None)
            };
            let gone = if armed {
                scene
                    .routes
                    .guard("chat-a", "run-a", Path::new("/p/one"), None)
            } else {
                // Its run's route is held already, so its guard stops nothing.
                scene.open("chat-a", "run-a", "/p/one", 4);
                scene
                    .routes
                    .guard_reattached("chat-a", "run-a", Path::new("/p/one"), None)
            };
            gone.dealing().dealt(at(5));
            scene.routes.stop_session(&at(5));
            assert!(!scene.routes.sessions().exited.is_empty(), "{case}");

            drop(gone);
            assert_eq!(
                scene.routes.sessions().exited.is_empty(),
                !put_back,
                "{case}"
            );
            older.commit(at(5));
            assert_eq!(scene.routes.kept_left_out("run-o"), !put_back, "{case}");
            assert!(scene.routes.sessions().exited.is_empty(), "{case}");
        }
    }
}

/// #10400: a start stopped by an exit while its host says its program runs is told apart from one
/// whose own program ended, so its chat can be started again with a route. Its route stays
/// stopped either way: nothing says which program the exit was of.
#[test]
fn a_start_stopped_by_another_programs_exit_is_told_apart_from_one_whose_program_ended() {
    for (said, why) in [
        (Some(true), NotKept::AnotherProgramEnded),
        (Some(false), NotKept::ItsProgramEnded),
        (None, NotKept::ItsProgramEnded),
    ] {
        let scene = Scene::new();
        let one = Path::new("/p/one");
        let ended = scene.routes.guard("chat-a", "run-a", one, None);
        let runs = scene.routes.guard("chat-b", "run-b", one, None);
        ended.dealing().dealt(at(5));
        runs.dealing().dealt(at(5));
        scene.routes.stop_session(&at(5));

        assert_eq!(runs.commit_while_it_runs(at(5), |_| said), Err(why));

        assert!(!scene.routes.is_live("run-b"), "its host said {said:?}");
        assert!(scene.routes.git_route(&at(5)).is_none());
    }
}

/// #10376: a number dealt to two starts is forgotten once both are gone, though another start is
/// still pending, and a start already let go of is dealt nothing.
#[test]
fn a_number_dealt_to_two_starts_is_forgotten_once_both_are_gone() {
    let scene = Scene::new();
    let project = Path::new("/p/none");
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let _pending = scene.routes.guard("chat-p", "run-p", project, None);
    let first = scene.routes.guard("chat-a", "run-a", project, None);
    let second = scene.routes.guard("chat-b", "run-b", project, None);
    let too_late = second.dealing();
    first.dealing().dealt(at(5));
    second.dealing().dealt(at(5));

    drop(first);
    assert!(
        scene.routes.sessions().dealt.contains_key(&at(5)),
        "one start dealt it is still open"
    );
    drop(second);
    assert!(scene.routes.sessions().dealt.is_empty(), "both are gone");

    too_late.dealt(at(5));
    assert!(
        scene.routes.sessions().dealt.is_empty(),
        "nothing would ever forget a number dealt to a start let go of"
    );
}

/// #10376: a put-back chat's start that opens under a new number, its run's route having gone
/// with the app that made it, is committed to that number alone.
#[test]
fn a_put_back_chats_start_that_opens_under_a_new_number_is_committed_to_it_alone() {
    let scene = Scene::new();
    let project = Path::new("/p/none");
    lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", project, None);
    guard.dealing().dealt(at(7));

    assert_eq!(guard.commit_while_it_runs(at(7), |_| Some(true)), Ok(()));

    let sessions = scene.routes.sessions();
    assert_eq!(
        sessions.of_run.iter().collect::<Vec<_>>(),
        [(&at(7), &"run-1".to_owned())]
    );
}

/// #10222: a put-back chat's program ran before its start began, so an exit kept for its session
/// number stops its commit even where its start was dealt that number after the exit (#10116):
/// its own program, or one dealt the number after its program had gone, ended either way.
#[test]
fn a_put_back_chats_start_dealt_its_session_number_after_an_exit_of_it_is_still_stopped() {
    let scene = Scene::new();
    let first = Path::new("/p/none");
    let second = Path::new("/p/bare");
    lock(&scene.recorded.left_out).insert(first.to_path_buf(), vec![slow_api()]);
    lock(&scene.recorded.left_out).insert(second.to_path_buf(), vec![slow_api()]);
    let earlier = scene.routes.guard("chat-a", "run-a", first, None);
    scene.routes.stop_session(&at(5));
    let put_back = scene
        .routes
        .guard_reattached("chat-b", "run-b", second, None);

    put_back.dealing().dealt(at(5));
    put_back.commit(at(5));
    assert!(
        !kept_a_left_out(&scene, second),
        "nothing outlives its program: {:?}",
        scene.routes.row(second)
    );
    assert!(!scene.routes.sessions().of_run.contains_key(&at(5)));
    drop(earlier);
    assert!(scene.routes.sessions().exited.is_empty());
}

/// #10201: a put-back chat's program that exited before its start began, with no start pending
/// then, left no exit kept for any start. What its start keeps (here only the repo it left out,
/// #10047) is stopped at the commit once its host says the program has ended, or cannot say
/// (fail closed), with nothing committed to its session. The host is asked while it is held.
#[test]
fn a_put_back_chats_start_whose_program_already_exited_keeps_nothing_at_its_commit() {
    for (said, why) in [
        (Some(false), NotKept::ItsProgramEnded),
        (None, NotKept::ItsHostDidNotSay),
    ] {
        let scene = Scene::new();
        let project = Path::new("/p/bare");
        lock(&scene.recorded.left_out).insert(project.to_path_buf(), vec![slow_api()]);
        scene.routes.stop_session(&at(5));
        assert!(
            scene.routes.sessions().exited.is_empty(),
            "nothing was pending to keep the exit for"
        );
        let guard = scene
            .routes
            .guard_reattached("chat-1", "run-1", project, None);

        let mut asked = Vec::new();
        let kept = guard.commit_while_it_runs(at(5), |session| {
            asked.push((session, scene.routes.kept_left_out("run-1")));
            said
        });

        assert_eq!(
            asked,
            [(5, true)],
            "asked once, of its session, while it is held"
        );
        assert_eq!(kept, Err(why), "its host said {said:?}");
        assert!(
            !kept_a_left_out(&scene, project),
            "nothing outlives its program: {:?}",
            scene.routes.row(project)
        );
        assert!(!scene.routes.sessions().of_run.contains_key(&at(5)));
    }
}

/// #10201: as above, for a route made anew: it is stopped, its listener with it.
#[test]
fn a_put_back_chats_route_whose_program_already_exited_is_stopped_at_its_commit() {
    for (said, why) in [
        (Some(false), NotKept::ItsProgramEnded),
        (None, NotKept::ItsHostDidNotSay),
    ] {
        let scene = Scene::new();
        scene.routes.stop_session(&at(5));
        let guard = scene
            .routes
            .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
        assert!(scene.routes.is_live("run-1"), "a route is made for it");

        assert_eq!(
            guard.commit_while_it_runs(at(5), |_| said),
            Err(why),
            "its host said {said:?}"
        );

        assert!(
            !scene.routes.is_live("run-1"),
            "no route outlives its program"
        );
        assert!(scene.routes.git_route(&at(5)).is_none());
        assert!(!scene.routes.sessions().of_run.contains_key(&at(5)));
        assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
    }
}

/// #10201: a route this app still held for a put-back chat's run is kept as it was only while
/// its program runs: one whose program has ended is stopped too.
#[test]
fn a_put_back_chats_route_still_live_is_stopped_when_its_program_has_ended() {
    let scene = Scene::new();
    let _params = scene.start("chat-1", "run-1", "/p/one");
    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);

    assert_eq!(
        guard.commit_while_it_runs(at(5), |_| Some(false)),
        Err(NotKept::ItsProgramEnded)
    );
    assert!(!scene.routes.is_live("run-1"));
    assert!(scene.routes.git_route(&at(5)).is_none());
}

/// #10201: a put-back chat whose program still runs keeps its route, and an exit that comes
/// after its host's answer and before the commit is kept for the start, and stops the route
/// at the commit.
#[test]
fn a_put_back_chats_route_is_kept_while_its_program_runs_and_stopped_by_an_exit_after_the_answer() {
    let scene = Scene::new();
    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    assert_eq!(guard.commit_while_it_runs(at(5), |_| Some(true)), Ok(()));
    assert!(
        scene.routes.git_route(&at(5)).is_some(),
        "it runs, and keeps its route"
    );
    scene.routes.stop_session(&at(5));
    assert!(!scene.routes.is_live("run-1"));

    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-2", Path::new("/p/one"), None);
    let kept = guard.commit_while_it_runs(at(6), |session| {
        scene.routes.stop_session(&at(session));
        Some(true)
    });
    assert_eq!(kept, Ok(()), "its host said it runs");
    assert!(
        !scene.routes.is_live("run-2"),
        "the exit after the answer stops it"
    );
    assert!(!scene.routes.sessions().of_run.contains_key(&at(6)));
    assert!(scene.routes.sessions().exited.is_empty());
}

/// #10201: only a put-back chat's start asks its host: any other start's program began with it.
#[test]
fn a_started_chats_commit_never_asks_whether_its_program_runs() {
    let scene = Scene::new();
    let guard = scene
        .routes
        .guard("chat-1", "run-1", Path::new("/p/one"), None);

    let kept = guard.commit_while_it_runs(at(5), |_| panic!("a start of its own is never asked"));

    assert_eq!(kept, Ok(()));
    assert!(scene.routes.git_route(&at(5)).is_some());
}

/// #10230: a route this app still held for a put-back chat's run is stopped by an exit that
/// comes as its host answers, whether or not the run was committed to its session before.
#[test]
fn a_put_back_chats_route_still_live_is_stopped_by_an_exit_as_its_host_answers() {
    for committed_before in [false, true] {
        let scene = Scene::new();
        if committed_before {
            scene.open("chat-1", "run-1", "/p/one", 5);
        } else {
            scene.start("chat-1", "run-1", "/p/one");
        }
        let guard = scene
            .routes
            .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);

        let kept = guard.commit_while_it_runs(at(5), |session| {
            scene.routes.stop_session(&at(session));
            Some(true)
        });

        assert_eq!(kept, Ok(()));
        assert!(
            !scene.routes.is_live("run-1"),
            "committed before: {committed_before}"
        );
        assert!(!scene.routes.sessions().of_run.contains_key(&at(5)));
        assert!(scene.routes.sessions().exited.is_empty());
    }
}

/// #10230: a put-back chat's start that keeps no route takes the exit kept for its session with
/// it, though an earlier start is still pending, so none stops a later start dealt that number.
#[test]
fn a_put_back_chats_start_that_keeps_no_route_leaves_no_exit_kept_for_its_session() {
    for said in [Some(false), None] {
        let scene = Scene::new();
        let earlier = scene
            .routes
            .guard("chat-a", "run-a", Path::new("/p/one"), None);
        let guard = scene
            .routes
            .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
        scene.routes.stop_session(&at(5));
        assert!(
            scene
                .routes
                .sessions()
                .exited
                .keys()
                .any(|(session, _)| *session == at(5)),
            "kept for the starts pending"
        );

        assert!(guard.commit_while_it_runs(at(5), |_| said).is_err());

        assert!(
            !scene
                .routes
                .sessions()
                .exited
                .keys()
                .any(|(session, _)| *session == at(5)),
            "its host said {said:?}"
        );
        drop(earlier);
    }
}

/// #10230: a runner chat put back, on its fresh runner or its pool's own, keeps its route only
/// while its host says its program runs, as a desktop chat does, whether the route was made anew
/// or held already, and an exit that comes as the host answers stops it too.
#[test]
fn a_runner_chats_route_put_back_is_kept_only_while_its_program_runs() {
    let one = Path::new("/p/one");
    let put_back = |scene: &Scene, pools_own: bool, said: Option<bool>, exits: bool| {
        let guard = if pools_own {
            scene.routes.guard_pool_runner_reattached(
                &runner(),
                "chat-9",
                "job-1",
                one,
                RunnerSandbox::On,
            )
        } else {
            scene
                .routes
                .guard_runner_reattached(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        };
        guard
            .expect("a route for its runner")
            .commit_while_it_runs(at(4), |session| {
                if exits {
                    scene.routes.stop_session(&at(session));
                }
                said
            })
    };
    for pools_own in [false, true] {
        for (said, exits, kept, live) in [
            (Some(true), false, Ok(()), true),
            (Some(true), true, Ok(()), false),
            (Some(false), false, Err(NotKept::ItsProgramEnded), false),
            (None, false, Err(NotKept::ItsHostDidNotSay), false),
        ] {
            let scene = Scene::new();
            lock(&scene.pairing.runs).insert("job-1".to_owned(), one.to_path_buf());
            let case = format!("its pool's own: {pools_own}, said {said:?}, exits: {exits}");

            assert_eq!(put_back(&scene, pools_own, said, exits), kept, "{case}");
            assert_eq!(scene.routes.is_live("job-1"), live, "made anew, {case}");

            if live {
                // Held already: judged again as it is put back again.
                let ended = put_back(&scene, pools_own, Some(false), false);
                assert_eq!(ended, Err(NotKept::ItsProgramEnded));
                assert!(!scene.routes.is_live("job-1"), "held already, {case}");
            }
        }
    }
}

/// #10230: a put-back chat's route that is not kept is said in the log, an ended program apart
/// from a host that did not say, with the chat's number and nothing else of it.
#[test]
fn a_put_back_chats_route_not_kept_says_why_in_the_log() {
    for (said, says) in [
        (Some(false), "its host says its program has ended"),
        (None, "its host did not say whether its program still runs"),
    ] {
        let scene = Scene::new();
        let guard = scene
            .routes
            .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);

        let logged = logged(|| {
            guard
                .commit_while_it_runs(at(5), |_| said)
                .expect_err("not kept");
        });

        assert!(logged.contains(" WARN "), "{logged}");
        assert!(
            logged.contains(&format!("chat 5, put back, keeps no forge route: {says}")),
            "{logged}"
        );
        for private in ["chat-1", "run-1", "/p/one", "purlis-sentinel-"] {
            assert!(!logged.contains(private), "{private}: {logged}");
        }
    }

    // One that had no route has none to say it lost.
    let scene = Scene::new();
    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/none"), None);
    let logged = logged(|| {
        guard
            .commit_while_it_runs(at(5), |_| None)
            .expect_err("asked");
    });
    assert_eq!(logged, "");
}

/// What `f` logs on this thread, as the log's formatter writes it.
pub(super) fn logged(f: impl FnOnce()) -> String {
    #[derive(Clone, Default)]
    struct Kept(Arc<Mutex<Vec<u8>>>);
    impl io::Write for Kept {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            lock(&self.0).extend_from_slice(bytes);
            Ok(bytes.len())
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let kept = Kept::default();
    let writer = kept.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    tracing::subscriber::with_default(subscriber, || {
        // Another test's thread may have met the line first, with no subscriber, and cached it
        // as never wanted (tokio-rs/tracing#2874).
        tracing::callsite::rebuild_interest_cache();
        f();
    });
    let logged = lock(&kept.0).clone();
    String::from_utf8(logged).expect("text")
}

#[test]
fn a_run_started_again_with_nothing_recorded_stops_its_old_route() {
    let scene = Scene::new();
    let old = scene.start("chat-1", "run-1", "/p/one");
    let folder = scene.folder_of("run-1");
    scene.recorded.record("/p/one", Vec::new());

    let again = scene
        .routes
        .start("chat-1", "run-1", Path::new("/p/one"))
        .expect("no error");

    assert!(again.is_none());
    assert!(!scene.routes.is_live("run-1"), "the old route is gone");
    assert!(!folder.exists() && !old.socket.exists());
    assert!(matches!(
        comment(&scene, "run-1", &old.sentinel),
        Outcome::Refused(Refusal::UnknownChat)
    ));
}

// ---- held acts are bound to the run's repos ----

#[test]
fn a_run_folder_makes_a_socket_path_within_the_limit_and_a_real_socket_binds_in_it() {
    let scene = Scene::new();

    let params = scene.start(
        "a-run-with-a-very-long-id-0123456789-0123456789-0123456789",
        "run-1",
        "/p/one",
    );

    let length = params.socket.as_os_str().len();
    assert!(length <= MAX_SOCKET_PATH, "{length}: {:?}", params.socket);
    assert!(params.socket.exists(), "the fake bound a real socket there");
    let name = scene.folder_of("run-1");
    assert_eq!(
        pid_of_folder(name.file_name().unwrap().to_str().unwrap()),
        Some(std::process::id()),
        "the run's id is not in the folder's name"
    );
}

#[test]
fn a_root_too_deep_for_a_socket_path_is_refused_by_name_before_anything_is_made() {
    let scene = Scene::new();
    let deep = scene._root.path().join("d".repeat(MAX_SOCKET_PATH));
    let routes = ForgeRoutes::new(deep.clone(), PathBuf::new(), {
        let mut seams = Seams::stubs();
        seams.recorded = scene.recorded.clone();
        seams.listener = scene.listener.clone();
        seams
    });

    let refused = routes
        .start("chat-1", "run-1", Path::new("/p/one"))
        .expect_err("a path no socket can hold");

    let said = refused.to_string();
    assert!(
        said.contains("socket path") && said.contains(&MAX_SOCKET_PATH.to_string()),
        "{said}"
    );
    assert!(!routes.is_live("run-1"));
    assert_eq!(
        std::fs::read_dir(&deep).map_or(0, Iterator::count),
        0,
        "no folder was made"
    );
    assert_eq!(scene.listener.alive.load(Ordering::SeqCst), 0);
}

#[test]
fn the_route_folder_of_this_machine_leaves_room_for_the_longest_pid_and_user() {
    let Some(root) = route_dir_in(
        None,
        None,
        std::env::temp_dir(),
        &u32::MAX.to_string(),
        false,
    ) else {
        panic!("a temporary directory always gives one");
    };
    let socket = root
        .join(format!("{}-{}", u32::MAX, "0a1b2c3d"))
        .join(SOCKET_NAME);
    assert!(
        socket.as_os_str().len() <= MAX_SOCKET_PATH,
        "{} bytes: {socket:?}",
        socket.as_os_str().len()
    );
}

#[test]
fn without_a_runtime_directory_linux_uses_the_users_own_machine_folder_never_tmp() {
    let runtime = tempfile::tempdir().unwrap();
    let machine = PathBuf::from("/home/u/.config/purlis");
    let tmp = PathBuf::from("/tmp");

    let with = route_dir_in(
        Some(runtime.path().to_owned()),
        Some(machine.clone()),
        tmp.clone(),
        "1000",
        true,
    );
    let without = route_dir_in(None, Some(machine.clone()), tmp.clone(), "1000", true);
    let gone = route_dir_in(
        Some(PathBuf::from("/no/such/runtime")),
        Some(machine.clone()),
        tmp.clone(),
        "1000",
        true,
    );
    let relative = route_dir_in(
        Some(PathBuf::from("run")),
        Some(machine.clone()),
        tmp.clone(),
        "1000",
        true,
    );
    let nowhere = route_dir_in(None, None, tmp.clone(), "1000", true);
    let mac = route_dir_in(None, Some(machine.clone()), tmp.clone(), "501", false);

    assert_eq!(with, Some(runtime.path().join("pf-1000")));
    for fallback in [without, gone, relative] {
        assert_eq!(fallback, Some(machine.join("forge-route")));
    }
    assert_eq!(nowhere, None, "no route rather than one in /tmp");
    assert_eq!(mac, Some(tmp.join("pf-501")));
}

// ---- held asks: body, cap, and the checks at the act ----

/// Slice G's gate, as a test stands it: answers with its token, or nothing, and notes who enrolled.
#[derive(Default)]
struct FakeGate {
    token: Mutex<Option<&'static str>>,
    enrolled: Mutex<Vec<String>>,
    left: Mutex<Vec<String>>,
}

impl Gate for FakeGate {
    fn enrol(&self, run: &str, _: &Path) {
        lock(&self.enrolled).push(run.to_owned());
    }
    fn leave(&self, run: &str) {
        lock(&self.left).push(run.to_owned());
    }
    fn credential(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
        lock(&self.token)
            .map(|token| Credential {
                token_kind: TokenKind::Oauth,
                secret: Secret::new(token.to_owned()),
                account: None,
            })
            .ok_or(CredentialError::Unavailable)
    }
}

#[test]
fn a_gate_that_serves_the_repo_decides_the_credential_and_one_that_does_not_gives_nothing() {
    let gate = Arc::new(FakeGate::default());
    let scene = Scene::with_gate(Some(gate.clone()));
    let params = scene.start("chat-1", "run-1", "/p/one");

    // The gate refuses (the repo is not confirmed, or its chosen account cannot serve it): the
    // project's own bound sign-in is not a way around it.
    let refused = comment(&scene, "run-1", &params.sentinel);
    assert!(
        matches!(refused, Outcome::Refused(Refusal::NoCredential)),
        "{refused:?}"
    );
    assert!(
        no_sign_in_said(&scene, "run-1", &params.sentinel)
            .is_some_and(|said| said.contains("confirmed")),
        "the sentence names what to check"
    );

    // The gate serves it: its credential is the one sent, not the bound account's.
    *lock(&gate.token) = Some("GATE-token-4417");
    let served = comment(&scene, "run-1", &params.sentinel);
    assert!(
        bearer(&served).is_some_and(|v| v.contains("GATE-token-4417") && !v.contains(GITHUB_TOKEN)),
        "{served:?}"
    );
}

#[test]
fn a_gate_is_told_of_each_run_that_starts_and_each_that_stops() {
    let gate = Arc::new(FakeGate::default());
    let scene = Scene::with_gate(Some(gate.clone()));
    scene.start("chat-1", "run-1", "/p/one");
    assert_eq!(*lock(&gate.enrolled), ["run-1"]);
    scene.routes.stop("run-1");
    assert_eq!(*lock(&gate.left), ["run-1"]);
}

#[test]
fn a_run_is_handed_what_its_sandbox_is_wired_from_and_never_shows_the_sentinel() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    assert_eq!(params.inputs.gh_socket, params.socket);
    assert_eq!(params.inputs.ca_cert, params.ca);
    assert!(params.inputs.hosts.iter().any(|host| host == "github.com"));
    assert_eq!(params.inputs.repos.len(), 2);
    assert!(
        !format!("{:?}", params.inputs).contains(&params.sentinel),
        "the sentinel is never printed"
    );
}

#[test]
fn the_apps_git_for_a_chat_takes_the_route_of_the_run_its_session_is_and_no_other() {
    let scene = Scene::new();
    // No run is committed to the session yet.
    assert!(scene.routes.git_route(&at(7)).is_none());
    let guard = scene
        .routes
        .guard("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(guard.params().is_some());
    guard.commit(at(7));
    let route = scene
        .routes
        .git_route(&at(7))
        .expect("a route for the session")
        .expect("one git can use");
    let shown = format!("{route:?}");
    assert!(shown.contains("HTTPS_PROXY"), "{shown}");
    assert!(
        shown.contains("credential.https://github.com.helper="),
        "{shown}"
    );
    // Another session has none, and neither has one whose route stopped.
    assert!(scene.routes.git_route(&at(8)).is_none());
    scene.routes.stop("run-1");
    assert!(scene.routes.git_route(&at(7)).is_none());
}

/// #10387: macOS deletes what lies untouched for three days in the folder the routes are made in,
/// while a chat's route may live for weeks.
#[cfg(unix)]
#[test]
fn the_apps_git_for_a_chat_finds_its_ca_file_again_after_the_system_cleared_it() {
    use std::os::unix::fs::PermissionsExt;
    let scene = Scene::new();
    scene.listener.no_socket.store(true, Ordering::SeqCst);
    let project = Path::new("/p/one");
    let session = ChatSession::new(project, 7);
    let guard = scene.routes.guard("chat-1", "run-1", project, None);
    let params = guard.params().expect("a route");
    let (ca, socket) = (params.ca.clone(), params.socket.clone());
    guard.commit(session.clone());
    // Its answer is not read: where no port may be bound (a chat's sandbox) its relay did not
    // start, and the file is put back before that is asked.
    let git_route = || {
        drop(
            scene
                .routes
                .git_route(&session)
                .expect("a route for the session"),
        )
    };

    // The file alone is cleared: it is back, whole, by the time git is handed its path.
    std::fs::remove_file(&ca).unwrap();
    git_route();
    assert_eq!(std::fs::read_to_string(&ca).unwrap(), "PEM");
    assert!(socket.exists(), "the run's socket is left alone");

    // Anything else in its place is replaced; a link is never written through.
    let elsewhere = tempfile::tempdir().unwrap();
    let target = elsewhere.path().join("target");
    std::fs::write(&target, "another file").unwrap();
    std::fs::remove_file(&ca).unwrap();
    std::os::unix::fs::symlink(&target, &ca).unwrap();
    git_route();
    assert!(std::fs::symlink_metadata(&ca).unwrap().is_file());
    assert_eq!(std::fs::read_to_string(&ca).unwrap(), "PEM");
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "another file");

    // The whole folder is cleared: it is made again, this user's alone.
    let dir = ca.parent().unwrap();
    std::fs::remove_dir_all(dir).unwrap();
    git_route();
    assert_eq!(std::fs::read_to_string(&ca).unwrap(), "PEM");
    let mode = std::fs::metadata(dir).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o700);
}

#[cfg(unix)]
#[test]
fn a_ca_file_that_cannot_be_put_back_gives_git_no_route_and_the_doctor_names_it() {
    let scene = Scene::new();
    scene.listener.no_socket.store(true, Ordering::SeqCst);
    let project = Path::new("/p/one");
    let guard = scene.routes.guard("chat-1", "run-1", project, None);
    let ca = guard.params().expect("a route").ca.clone();
    let session = ChatSession::new(project, 7);
    guard.commit(session.clone());
    assert!(!scene.routes.row(project).problem);

    // A folder stands where the file was, which purlis does not remove.
    std::fs::remove_file(&ca).unwrap();
    std::fs::create_dir(&ca).unwrap();
    std::fs::write(ca.join("kept"), "").unwrap();
    let refused = scene
        .routes
        .git_route(&session)
        .expect("a route for the session")
        .expect_err("git is handed no path it cannot read");
    assert!(refused.to_string().contains("certificate"), "{refused}");
    let row = scene.routes.row(project);
    assert!(row.problem);
    assert!(
        row.detail.contains("chat-1") && row.detail.contains("certificate"),
        "{}",
        row.detail
    );
    assert!(row.hint.contains("restart the chat"), "{}", row.hint);
    assert!(ca.join("kept").exists());
}

#[test]
fn the_refs_of_a_remote_are_asked_only_for_a_repo_recorded_for_the_chats_own_run() {
    let scene = Scene::new();
    let own = "https://github.com/acme/app.git";
    // No run is committed to the session yet.
    assert_eq!(
        scene.routes.remote_refs(&at(7), own).unwrap_err(),
        "this chat has no forge route"
    );
    let guard = scene
        .routes
        .guard("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(guard.params().is_some());
    guard.commit(at(7));
    let not_recorded = "that remote is not a repository recorded for this chat";
    // Another host or repository is refused before anything is asked, however it is spelled.
    for url in [
        "https://github.com/acme/other.git",
        "https://github.com/other/app.git",
        "https://gitlab.example/acme/app.git",
        "https://evil.example/github.com/acme/app.git",
        "http://github.com/acme/app.git",
        "https://user@github.com/acme/app.git",
        "https://github.com/acme/app.git?x=1",
        "git@github.com:acme/app.git",
        "-u",
        "",
    ] {
        assert_eq!(
            scene.routes.remote_refs(&at(7), url).unwrap_err(),
            not_recorded,
            "{url}"
        );
    }
    // Another chat's number has no route of its own to ask by.
    assert_eq!(
        scene.routes.remote_refs(&at(8), own).unwrap_err(),
        "this chat has no forge route"
    );
    // The run's own repo passes the check and is asked on the run's route, never refused as
    // unrecorded. The ask is a stand-in that answers nothing: git is never run here, so none of
    // these can reach a real forge on the runner's network.
    for url in [
        own,
        "https://github.com/acme/app",
        "https://GitHub.com/acme/app/",
    ] {
        let mut asked = 0;
        let why = scene
            .routes
            .remote_refs_asking(&at(7), url, |_, _| {
                asked += 1;
                None
            })
            .unwrap_err();
        assert_ne!(why, not_recorded, "{url}");
        assert_eq!(asked, 1, "{url}");
    }
    scene.routes.stop("run-1");
    assert_eq!(
        scene.routes.remote_refs(&at(7), own).unwrap_err(),
        "this chat has no forge route"
    );
}

#[test]
fn the_refs_a_recorded_remote_has_are_what_the_ask_returns_on_the_runs_route() {
    let scene = Scene::new();
    let guard = scene
        .routes
        .guard("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(guard.params().is_some());
    guard.commit(at(7));
    let tips = vec!["a".repeat(40), "b".repeat(40)];
    let mut asked = Vec::new();
    let got =
        scene
            .routes
            .remote_refs_asking(&at(7), "https://GitHub.com/Acme/App.git", |url, route| {
                asked.push((url.to_owned(), format!("{route:?}")));
                Some(tips.clone())
            });
    assert_eq!(got, Ok(tips));
    let [(url, route)] = asked.as_slice() else {
        panic!("asked once: {asked:?}")
    };
    assert_eq!(url, "https://GitHub.com/Acme/App.git");
    assert!(route.contains("HTTPS_PROXY"), "{route}");
    // An ask that fails is said, and one for an unrecorded repo is never made.
    assert_eq!(
        scene
            .routes
            .remote_refs_asking(&at(7), "https://github.com/acme/app", |_, _| None),
        Err("the remote could not be asked which commits it has".to_owned())
    );
    assert!(
        scene
            .routes
            .remote_refs_asking(&at(7), "https://github.com/acme/other", |_, _| panic!(
                "asked"
            ))
            .is_err()
    );
}

#[test]
fn a_repo_on_a_pinned_forge_is_not_enrolled_and_a_project_with_only_pinned_repos_has_no_route() {
    // github.com pinned: the chat's route holds the GitLab repo and none of GitHub's.
    let scene = Scene::pinning(&["github.com"]);
    let params = scene.start("chat-1", "run-1", "/p/one");
    assert_eq!(
        params.repos,
        [("gitlab.com".to_owned(), "group/proj".to_owned())]
    );
    assert!(
        params
            .inputs
            .repos
            .iter()
            .all(|repo| repo.host() != "github.com")
    );
    // Both pinned: no route at all, and nothing is left running for the run.
    let scene = Scene::pinning(&["github.com", "gitlab.com"]);
    assert!(
        scene
            .routes
            .start("chat-1", "run-1", Path::new("/p/one"))
            .expect("no error")
            .is_none()
    );
    assert!(!scene.routes.is_live("run-1"));
}

#[test]
fn a_runner_whose_every_repo_is_pinned_is_refused_and_does_not_keep_its_token_connections() {
    let scene = Scene::pinning(&["github.com", "gitlab.com"]);
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    assert!(matches!(
        scene.routes.for_runner(&runner(), "chat-9", "job-1"),
        RunnerForward::Pinned
    ));
}

#[test]
fn the_apps_git_for_a_chat_goes_to_the_relay_that_proves_the_hand_off_and_never_the_bare_door() {
    let scene = Scene::new();
    let guard = scene
        .routes
        .guard("chat-1", "run-1", Path::new("/p/one"), None);
    guard.commit(at(7));
    let (relay, door) = {
        let live = scene.routes.live();
        let run = live.get("run-1").expect("a live route");
        (
            run.relay.as_ref().expect("the relay started").addr(),
            run.inputs.door,
        )
    };
    assert_ne!(relay, door, "the relay is not the door");
    let route = scene
        .routes
        .git_route(&at(7))
        .expect("a route for the session")
        .expect("one git can use");
    let shown = format!("{route:?}");
    assert!(shown.contains(&format!("http://{relay}")), "{shown}");
    assert!(!shown.contains(&format!("http://{door}")), "{shown}");
}

// ---- a chat's own branches ----

/// A push of `branch` (an update, so the branch exists on the forge already) through the run's
/// route, as `git push` sends it.
fn push_update(scene: &Scene, run: &str, sentinel: &str, branch: &str) -> Outcome {
    send_raw(
        scene,
        run,
        sentinel,
        ("POST", "github.com", "/acme/app.git/git-receive-pack"),
        "application/x-git-receive-pack-request",
        &push_commands(&[(false, false, &format!("refs/heads/{branch}"))]),
    )
}

#[test]
fn a_branch_purlis_cut_for_the_chat_may_be_pushed_though_the_forge_has_it_already() {
    let scene = Scene::new();
    scene.recorded.cut_for("/p/one", "chat-1", "task/forms");
    let params = scene.start("chat-1", "run-1", "/p/one");

    let pushed = push_update(&scene, "run-1", &params.sentinel, "task/forms");

    assert!(matches!(pushed, Outcome::Forward(_)), "{pushed:?}");
}

#[test]
fn another_branch_the_default_branch_and_another_chats_branch_stay_protected() {
    let scene = Scene::new();
    scene.recorded.cut_for("/p/one", "chat-1", "task/forms");
    scene.recorded.cut_for("/p/one", "chat-2", "task/other");
    let params = scene.start("chat-1", "run-1", "/p/one");

    // The default branch is protected. Another chat's branch and a colleague's are not this
    // chat's: refused as such (and, where its chat is open, asked about in the window).
    let pushed = push_update(&scene, "run-1", &params.sentinel, "main");
    assert!(
        matches!(pushed, Outcome::Refused(Refusal::ProtectedRef)),
        "main: {pushed:?}"
    );
    for branch in ["task/other", "colleague"] {
        let pushed = push_update(&scene, "run-1", &params.sentinel, branch);
        assert!(
            matches!(pushed, Outcome::Refused(Refusal::NotYourBranch)),
            "{branch}: {pushed:?}"
        );
    }
}

#[test]
fn another_projects_chat_with_the_same_id_owns_none_of_a_branch_cut_in_this_one() {
    let scene = Scene::new();
    scene.recorded.cut_for("/p/two", "chat-1", "task/forms");
    scene
        .recorded
        .record("/p/two", vec![(Kind::GitHub, "github.com", "acme/app")]);
    scene.recorded.bind("/p/two", "github.com", "alice");
    let params = scene.start("chat-1", "run-1", "/p/one");

    let pushed = push_update(&scene, "run-1", &params.sentinel, "task/forms");

    assert!(
        matches!(pushed, Outcome::Refused(Refusal::NotYourBranch)),
        "{pushed:?}"
    );
}

/// A push that makes `branch`, which the forge's advertisement does not have, through the run's
/// route.
fn push_create(scene: &Scene, run: &str, sentinel: &str, branch: &str) -> Outcome {
    let proxy = lock_live(scene, run);
    proxy.note_advertised(
        &ChatId::new(run),
        "github.com",
        "acme/app",
        vec!["main".into()],
    );
    send_raw(
        scene,
        run,
        sentinel,
        ("POST", "github.com", "/acme/app.git/git-receive-pack"),
        "application/x-git-receive-pack-request",
        &push_commands(&[(true, false, &format!("refs/heads/{branch}"))]),
    )
}

fn lock_live(scene: &Scene, run: &str) -> Arc<ForgeProxy> {
    scene
        .routes
        .live()
        .get(run)
        .expect("a live route")
        .proxy
        .clone()
}

#[test]
fn a_branch_is_recorded_only_when_the_forge_confirms_the_chat_made_it_and_only_for_that_chat() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    let Outcome::Forward(made) = push_create(&scene, "run-1", &params.sentinel, "task/new") else {
        panic!("a push that makes a branch is forwarded");
    };
    // Sent is not made: nothing is recorded until the forge says so.
    assert!(scene.recorded.own_of("chat-1").is_empty());
    lock_live(&scene, "run-1").confirm_push(&ChatId::new("run-1"), &made);
    assert_eq!(scene.recorded.own_of("chat-1"), ["task/new"]);

    // The same chat id, in a new run, owns it from the start: it may move it.
    scene.routes.stop("run-1");
    let again = scene.start("chat-1", "run-2", "/p/one");
    let moved = push_update(&scene, "run-2", &again.sentinel, "task/new");
    assert!(matches!(moved, Outcome::Forward(_)), "{moved:?}");

    // A chat with another id (a resumed chat gets one) owns nothing: the route refuses its update.
    let other = scene.start("chat-2", "run-3", "/p/one");
    let refused = push_update(&scene, "run-3", &other.sentinel, "task/new");
    assert!(
        matches!(refused, Outcome::Refused(Refusal::NotYourBranch)),
        "{refused:?}"
    );
}

/// The forge's own branch protection, as a test's forge answers it (#9296): `hotfix/1` is
/// protected, `broken` cannot be read, the sign-in may not read the rules for `unread/new`, and
/// every other branch is protected by no rule. Each ask is noted, with the credential's terms it
/// came with.
struct ForgeRulesOf(Arc<Mutex<Vec<(String, String, String)>>>);

impl protection::ProtectionReads for ForgeRulesOf {
    fn protects(
        &self,
        request: &purlis_core::forge::proxy::CredentialRequest,
        branch: &str,
    ) -> Result<purlis_core::forge::backend::BranchRules, String> {
        use purlis_core::forge::backend::BranchRules;
        lock(&self.0).push((
            request.chat.as_str().to_owned(),
            request.repo.clone(),
            branch.to_owned(),
        ));
        match branch {
            "hotfix/1" => Ok(BranchRules::Protected),
            "broken" => Err("the forge answered 503".to_owned()),
            "unread/new" => Ok(BranchRules::Unreadable),
            _ => Ok(BranchRules::Open),
        }
    }
}

/// #9296: a run's proxy asks the forge, with the run's own credential terms, whether its rules
/// protect a branch a push makes: one a rule covers is refused, one whose rules cannot be read is
/// refused too, and one no rule covers is made.
#[test]
fn a_push_making_a_branch_the_forges_own_rules_protect_is_refused_and_a_failed_read_refuses_too() {
    let asked: Arc<Mutex<Vec<(String, String, String)>>> = Arc::default();
    let rules = asked.clone();
    let scene = Scene::with_protection(Arc::new(move |_| {
        Arc::new(ForgeRulesOf(rules.clone())) as Arc<dyn protection::ProtectionReads>
    }));
    let params = scene.start("chat-1", "run-1", "/p/one");

    let refused = push_create(&scene, "run-1", &params.sentinel, "hotfix/1");
    assert!(
        matches!(refused, Outcome::Refused(Refusal::ForgeProtected)),
        "{refused:?}"
    );
    let unread = push_create(&scene, "run-1", &params.sentinel, "broken");
    assert!(
        matches!(unread, Outcome::Refused(Refusal::ForgeRulesUnread(_))),
        "{unread:?}"
    );
    let made = push_create(&scene, "run-1", &params.sentinel, "task/new");
    assert!(matches!(made, Outcome::Forward(_)), "{made:?}");
    assert!(
        scene
            .routes
            .forge_rules_unread(Path::new("/p/one"))
            .is_empty()
    );
    // A second push of the protected name is answered from what the forge said a moment ago.
    push_create(&scene, "run-1", &params.sentinel, "hotfix/1");
    assert_eq!(
        *lock(&asked),
        [
            ("run-1".into(), "acme/app".into(), "hotfix/1".into()),
            ("run-1".into(), "acme/app".into(), "broken".into()),
            ("run-1".into(), "acme/app".into(), "task/new".into()),
        ]
    );
}

/// #9851: where the sign-in may not read the forge's rules (GitLab below Maintainer), a new name
/// is refused though purlis's own list leaves it open: a rule may cover the name and admit the
/// sign-in's role, and the push would then make a protected branch. The repo is marked as one
/// whose forge rules are unread, for the doctor's `forge route` row.
#[test]
fn a_new_name_where_the_sign_in_may_not_read_the_forges_rules_is_refused_and_the_repo_marked() {
    let asked: Arc<Mutex<Vec<(String, String, String)>>> = Arc::default();
    let rules = asked.clone();
    let scene = Scene::with_protection(Arc::new(move |_| {
        Arc::new(ForgeRulesOf(rules.clone())) as Arc<dyn protection::ProtectionReads>
    }));
    let params = scene.start("chat-1", "run-1", "/p/one");

    let refused = push_create(&scene, "run-1", &params.sentinel, "unread/new");
    assert!(
        matches!(refused, Outcome::Refused(Refusal::ForgeRulesUnread(_))),
        "{refused:?}"
    );
    assert_eq!(
        scene.routes.forge_rules_unread(Path::new("/p/one")),
        ["github.com/acme/app"]
    );
    assert!(
        scene
            .routes
            .forge_rules_unread(Path::new("/p/two"))
            .is_empty()
    );
}

/// A branch gone from the forge is forgotten under the route's own project and chat, and no
/// other chat's route asks to forget it (#7848).
#[test]
fn a_route_forgets_a_gone_branch_only_as_its_own_chat_of_its_own_project() {
    let scene = Scene::new();
    scene.recorded.cut_for("/p/one", "chat-1", "task/new");
    scene.start("chat-2", "run-2", "/p/one");
    advertise_main(&scene, "run-2");
    assert!(lock(&scene.recorded.forgot).is_empty());
    assert_eq!(scene.recorded.own_of("chat-1"), ["task/new"]);

    scene.start("chat-1", "run-1", "/p/one");
    advertise_main(&scene, "run-1");
    assert_eq!(
        *lock(&scene.recorded.forgot),
        [(
            PathBuf::from("/p/one"),
            "chat-1".to_owned(),
            "task/new".to_owned()
        )]
    );
    assert!(scene.recorded.own_of("chat-1").is_empty());
}

/// The forge's advertisement for a push to the repo, as the listener reads it: `main` only, so a
/// push that makes a branch is decided against it.
fn advertise_main(scene: &Scene, run: &str) {
    lock_live(scene, run).note_advertised(
        &ChatId::new(run),
        "github.com",
        "acme/app",
        vec!["main".into()],
    );
}

/// A push of `branch` from `old` to `new` through the run's route, as `git push` sends it.
fn push_ids(
    scene: &Scene,
    run: &str,
    sentinel: &str,
    branch: &str,
    old: &str,
    new: &str,
) -> Outcome {
    let line = format!("{old} {new} refs/heads/{branch}\0 report-status\n");
    let mut body = format!("{:04x}{line}", line.len() + 4).into_bytes();
    body.extend(b"0000");
    send_raw(
        scene,
        run,
        sentinel,
        ("POST", "github.com", "/acme/app.git/git-receive-pack"),
        "application/x-git-receive-pack-request",
        &body,
    )
}

#[test]
fn a_name_another_chats_record_holds_is_not_made_again_and_moves_only_by_the_persons_press() {
    let scene = Scene::new();
    let (one, two) = ("1".repeat(40), "2".repeat(40));
    let a = scene.start("chat-1", "run-1", "/p/one");
    let b = scene.start("chat-2", "run-2", "/p/one");

    // Chat 1 makes `task/new` through its route (after the advertisement a push is decided by);
    // the forge takes it.
    advertise_main(&scene, "run-1");
    let Outcome::Forward(made) = push_ids(
        &scene,
        "run-1",
        &a.sentinel,
        "task/new",
        &"0".repeat(40),
        &one,
    ) else {
        panic!("a push that makes a branch is forwarded");
    };
    lock_live(&scene, "run-1").confirm_push(&ChatId::new("run-1"), &made);
    assert_eq!(scene.recorded.own_of("chat-1"), ["task/new"]);

    // A colleague deletes it. Chat 2's route reads the advertisement without the name, and may
    // not make it again: chat 1's record of it stands (#7848).
    advertise_main(&scene, "run-2");
    let refused = push_ids(
        &scene,
        "run-2",
        &b.sentinel,
        "task/new",
        &"0".repeat(40),
        &two,
    );
    assert!(
        matches!(refused, Outcome::Refused(Refusal::AnothersBranchName)),
        "{refused:?}"
    );
    assert_eq!(scene.recorded.own_of("chat-1"), ["task/new"]);

    // The person pushes the name themselves and lets chat 2 push it: their press records it.
    scene.recorded.cut_at("/p/one", "chat-2", "task/new", &two);
    assert_eq!(scene.recorded.own_of("chat-2"), ["task/new"]);
    assert!(scene.recorded.own_of("chat-1").is_empty());

    // Chat 1's run is still live, and read its ownership at its start. It never saw an
    // advertisement without the name; its update from the tip it left is refused all the same.
    let refused = push_ids(
        &scene,
        "run-1",
        &a.sentinel,
        "task/new",
        &one,
        &"3".repeat(40),
    );
    assert!(
        matches!(refused, Outcome::Refused(Refusal::NotYourBranch)),
        "{refused:?}"
    );
    // And chat 2, whose push is the last, moves it from the tip it left.
    let moved = push_ids(
        &scene,
        "run-2",
        &b.sentinel,
        "task/new",
        &two,
        &"3".repeat(40),
    );
    assert!(matches!(moved, Outcome::Forward(_)), "{moved:?}");
}

#[test]
fn consecutive_confirmed_pushes_each_move_the_tip_and_a_stale_one_is_refused() {
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    let (one, two, three) = ("1".repeat(40), "2".repeat(40), "3".repeat(40));
    let confirm = |out: Outcome| {
        let Outcome::Forward(sent) = out else {
            panic!("forwarded: {out:?}");
        };
        lock_live(&scene, "run-1").confirm_push(&ChatId::new("run-1"), &sent);
    };
    advertise_main(&scene, "run-1");
    confirm(push_ids(
        &scene,
        "run-1",
        &params.sentinel,
        "task/new",
        &"0".repeat(40),
        &one,
    ));
    confirm(push_ids(
        &scene,
        "run-1",
        &params.sentinel,
        "task/new",
        &one,
        &two,
    ));
    // The first tip is stale now.
    let stale = push_ids(&scene, "run-1", &params.sentinel, "task/new", &one, &three);
    assert!(
        matches!(stale, Outcome::Refused(Refusal::ProtectedRef)),
        "{stale:?}"
    );
    confirm(push_ids(
        &scene,
        "run-1",
        &params.sentinel,
        "task/new",
        &two,
        &three,
    ));
}

#[test]
fn a_branch_the_forge_no_longer_lists_ends_its_record_and_the_next_update_is_refused() {
    let scene = Scene::new();
    scene.recorded.cut_for("/p/one", "chat-1", "task/forms");
    let params = scene.start("chat-1", "run-1", "/p/one");
    lock_live(&scene, "run-1").note_advertised(
        &ChatId::new("run-1"),
        "github.com",
        "acme/app",
        vec!["main".into()],
    );
    assert!(scene.recorded.own_of("chat-1").is_empty());
    let refused = push_update(&scene, "run-1", &params.sentinel, "task/forms");
    assert!(
        matches!(refused, Outcome::Refused(Refusal::NotYourBranch)),
        "{refused:?}"
    );
}

#[test]
fn an_update_of_a_branch_the_open_chat_has_no_record_of_raises_one_ask_in_the_window_and_the_chat_is_told()
 {
    let scene = Scene::new();
    let project = "/p/let-chat-push";
    scene
        .recorded
        .record(project, vec![(Kind::GitHub, "github.com", "acme/app")]);
    scene.recorded.bind(project, "github.com", "alice");
    let params = scene.open("chat-1", "run-1", project, 5);
    // The forge lists the branch: an ask is raised only for a branch the repo's advertisement
    // names.
    lock_live(&scene, "run-1").note_advertised(
        &ChatId::new("run-1"),
        "github.com",
        "acme/app",
        vec!["main".into(), "colleague".into()],
    );

    let said = |pushed: Outcome| match pushed {
        Outcome::Held(held) => held.said,
        other => panic!("an ask is raised and the chat told: {other:?}"),
    };
    // A branch pushed before the route existed: the chat is told an ask is waiting, however
    // often it tries again, and the window has the one ask.
    let told = said(push_update(&scene, "run-1", &params.sentinel, "colleague"));
    assert!(
        told.contains("Let this chat push it is waiting in the window"),
        "{told}"
    );
    said(push_update(&scene, "run-1", &params.sentinel, "colleague"));
    let raised = purlis_core::windowonly::every(Path::new(project));
    assert_eq!(raised.len(), 1, "{raised:?}");
    assert_eq!(raised[0].session, 5);
    assert!(
        matches!(
            &raised[0].control,
            purlis_core::windowonly::Control::LetChatPush { chat, branch, .. }
                if chat == "chat-1" && branch == "colleague"
        ),
        "{raised:?}"
    );

    // The default branch raises no ask, and no other is added.
    let main = push_update(&scene, "run-1", &params.sentinel, "main");
    assert!(
        matches!(main, Outcome::Refused(Refusal::ProtectedRef)),
        "{main:?}"
    );
    assert_eq!(purlis_core::windowonly::every(Path::new(project)).len(), 1);
    purlis_core::windowonly::project_ended(Path::new(project));
}

// ---- a chat put back from the session host after a restart (#7694) ----

#[test]
fn a_chat_put_back_after_a_restart_has_the_apps_git_routed_for_it_and_is_handed_nothing() {
    // The app went and came back; the session host kept the chat's program, which is the run it
    // was. Its route went with the old app, so `purlis worktree push` found none.
    let scene = Scene::new();

    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(
        guard.params().is_none(),
        "a program already running is handed no new sentinel"
    );
    guard.commit(at(7));

    let route = scene
        .routes
        .git_route(&at(7))
        .expect("a route for the session put back")
        .expect("one git can use");
    assert!(format!("{route:?}").contains("HTTPS_PROXY"), "{route:?}");
    // It goes with the session, as a started chat's does.
    scene.routes.stop_session(&at(7));
    assert!(!scene.routes.is_live("run-1"));
}

#[test]
fn a_chat_put_back_is_given_a_route_only_where_a_started_one_would_be() {
    // Nothing on a pinned forge is enrolled, put back or not: the same gates as a start.
    let scene = Scene::pinning(&["github.com", "gitlab.com"]);

    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    guard.commit(at(7));

    assert!(scene.routes.git_route(&at(7)).is_none());
    assert!(!scene.routes.is_live("run-1"));
}

#[test]
fn a_chat_put_back_whose_route_is_still_live_keeps_it_as_it_was() {
    // A route this app already holds for the run is the one the chat's sandbox is wired to:
    // starting another would retire the sentinel the chat's own git sends.
    let scene = Scene::new();
    let params = scene.start("chat-1", "run-1", "/p/one");
    let folder = scene.folder_of("run-1");

    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(guard.params().is_none());
    guard.commit(at(7));

    assert_eq!(scene.folder_of("run-1"), folder, "the same route");
    assert!(scene.routes.git_route(&at(7)).is_some());
    let served = comment(&scene, "run-1", &params.sentinel);
    assert!(
        bearer(&served).is_some(),
        "the old sentinel still works: {served:?}"
    );
}

// ---- a chat put back whose program holds the old app's sentinel (#7962) ----

#[test]
fn a_chat_put_back_on_a_route_made_anew_is_one_whose_program_holds_no_live_sentinel() {
    // The old app's route went with it, sentinel and all: the program the session host kept
    // still sends that sentinel, and this app's route for the same run refuses it.
    let scene = Scene::new();
    let gone = scene.start("chat-1", "run-1", "/p/one");
    scene.routes.stop("run-1");

    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(
        guard.leaves_its_program_without_a_route(),
        "its program needs a start of its own to be handed a sentinel"
    );
    guard.commit(at(7));

    assert!(matches!(
        comment(&scene, "run-1", &gone.sentinel),
        Outcome::Refused(Refusal::WrongSentinel)
    ));
}

#[test]
fn a_chat_put_back_whose_route_is_still_live_or_that_has_none_needs_no_new_one() {
    // Still live: the program's sentinel is the route's own.
    let scene = Scene::new();
    let _live = scene.start("chat-1", "run-1", "/p/one");
    let guard = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(!guard.leaves_its_program_without_a_route());
    guard.commit(at(7));

    // Nothing recorded on an unpinned forge: a start would have had no route either.
    let pinned = Scene::pinning(&["github.com", "gitlab.com"]);
    let guard = pinned
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    assert!(!guard.leaves_its_program_without_a_route());
    guard.commit(at(7));
}

#[test]
fn a_chat_restarted_on_its_conversation_after_it_was_put_back_pushes_its_own_branch_and_the_old_sentinel_is_refused()
 {
    let scene = Scene::new();
    scene.recorded.cut_for("/p/one", "chat-1", "task/forms");
    // The old app's run, whose sentinel the program the session host kept still sends.
    let old = scene.start("chat-1", "run-1", "/p/one");
    scene.routes.stop("run-1");
    let put_back = scene
        .routes
        .guard_reattached("chat-1", "run-1", Path::new("/p/one"), None);
    put_back.commit(at(7));
    assert!(matches!(
        push_update(&scene, "run-1", &old.sentinel, "task/forms"),
        Outcome::Refused(Refusal::WrongSentinel)
    ));

    // The restart on its conversation: the same chat, a new run, a route handed to its program.
    let restarted = scene
        .routes
        .guard("chat-1", "run-2", Path::new("/p/one"), None);
    let fresh = restarted
        .params()
        .expect("a restart is handed a route")
        .sentinel
        .clone();
    assert!(!restarted.leaves_its_program_without_a_route());
    assert_ne!(fresh, old.sentinel, "a new sentinel, never the old one");
    restarted.commit(at(8));
    // The put-back run ends as the restart replaces it.
    scene.routes.stop_session(&at(7));
    assert!(!scene.routes.is_live("run-1"));

    // Its own branch, by the ownership record kept under the chat's id, through its own git…
    let pushed = push_update(&scene, "run-2", &fresh, "task/forms");
    assert!(matches!(pushed, Outcome::Forward(_)), "{pushed:?}");
    // …and through the app's git (`purlis worktree push`).
    assert!(matches!(scene.routes.git_route(&at(8)), Some(Ok(_))));
    // The old sentinel reaches nothing on the new run.
    assert!(matches!(
        push_update(&scene, "run-2", &old.sentinel, "task/forms"),
        Outcome::Refused(Refusal::WrongSentinel)
    ));
}

// ---- a chat started again while its earlier run has a route (#8673) ----

#[test]
fn a_chat_restarted_onto_a_route_after_it_was_put_back_is_not_restarted_without_one() {
    // #8673: after purlis restarted, the chats it put back were owed a restart on their
    // conversation to be handed a route (#7962). Those restarts all came at once, a route read
    // failed, and each chat was started again with no route at all, its `gh` saying it "was
    // started with no forge access", and owed nothing more.
    let scene = Scene::new();
    let project = Path::new("/p/one");
    scene.start("steward", "run-1", "/p/one");
    scene.routes.stop("run-1");
    scene
        .routes
        .guard_reattached("steward", "run-1", project, None)
        .commit(at(7));

    scene.listener.fail.store(true, Ordering::SeqCst);
    let refused = scene
        .routes
        .guard_again("steward", "run-2", project, None, None, true)
        .err()
        .expect("a restart whose route could not be made is not started");
    assert_eq!(refused, NO_ROUTE_LIKE_ITS_EARLIER_RUN);
    assert!(!scene.routes.is_live("run-2"), "nothing of it is left");
    assert!(
        scene.routes.git_route(&at(7)).is_some(),
        "the run it was keeps its route for the app's git"
    );

    // A task's restart is held the same way, though it is not its first start.
    scene.listener.fail.store(false, Ordering::SeqCst);
    scene.open("parent", "run-p", "/p/one", 1);
    scene.open("task", "run-t1", "/p/one", 2);
    scene.listener.fail.store(true, Ordering::SeqCst);
    let again = Handed {
        first_start: false,
        ..handed("parent", None)
    };
    assert_eq!(
        scene
            .routes
            .guard_again("task", "run-t2", project, None, Some(&again), true)
            .err(),
        Some(NO_ROUTE_LIKE_ITS_EARLIER_RUN.to_owned())
    );
}

#[test]
fn a_chat_restarted_while_its_earlier_run_has_a_route_is_started_again_once_and_gets_one() {
    let scene = Scene::new();
    scene.open("steward", "run-1", "/p/one", 7);
    scene.listener.fail_next.store(1, Ordering::SeqCst);

    let started = std::time::Instant::now();
    let restarted = scene
        .routes
        .guard_again("steward", "run-2", Path::new("/p/one"), None, None, true)
        .expect("the second start makes the route");
    assert!(restarted.params().is_some());
    assert!(started.elapsed() >= ROUTE_RETRY_AFTER);
    assert!(
        scene.routes.is_live("run-1"),
        "the earlier run is untouched"
    );
}

#[test]
fn a_chat_with_no_earlier_route_starts_again_as_any_start_does() {
    // Nothing held it to a route before: a relaunch whose session host kept nothing, or a chat
    // whose earlier run had none, starts as it is, as before.
    let scene = Scene::new();
    scene.listener.fail.store(true, Ordering::SeqCst);
    let restarted = scene
        .routes
        .guard_again("steward", "run-2", Path::new("/p/one"), None, None, true)
        .expect("nothing to be held to");
    assert!(restarted.params().is_none());
}

#[test]
fn a_chat_restarted_after_its_forges_were_pinned_is_held_to_no_route_it_could_not_be_given() {
    // A restart applies the pin (D3g): an earlier run's route to a forge pinned since holds
    // the new run to nothing, so the chat restarts, without it, rather than run on as it was.
    struct Later(Arc<AtomicBool>);
    impl purlis_core::forge::pin::Pin for Later {
        fn pinned(&self, host: &str, _: u16) -> Option<String> {
            self.0
                .load(Ordering::SeqCst)
                .then(|| format!("Policy never allows {host}."))
        }
    }
    let pinned = Arc::new(AtomicBool::new(false));
    let pins = pinned.clone();
    let scene = Scene::with_gate_and_pin(None, Arc::new(move |_| Arc::new(Later(pins.clone()))));
    scene.open("steward", "run-1", "/p/one", 7);

    pinned.store(true, Ordering::SeqCst);
    let restarted = scene
        .routes
        .guard_again("steward", "run-2", Path::new("/p/one"), None, None, true)
        .expect("nothing the pin allows holds it");
    assert!(restarted.params().is_none());
}

#[test]
fn a_restart_owed_for_a_tightening_starts_with_no_route_where_none_can_be_made() {
    // #8673 round 2: a grant taken back or revoked owes a restart, and the old program keeps
    // what was taken back until it comes. Its earlier run's route never holds it: it restarts,
    // with no route where none can be made, as it always did.
    let scene = Scene::new();
    scene.open("steward", "run-1", "/p/one", 7);
    scene.listener.fail.store(true, Ordering::SeqCst);
    let restarted = scene
        .routes
        .guard_again("steward", "run-2", Path::new("/p/one"), None, None, false)
        .expect("a restart for a tightening is never held");
    assert!(restarted.params().is_none());
    assert!(
        scene.routes.is_live("run-1"),
        "the earlier run is untouched"
    );

    // A task restarted for one is held to its parent as at any start, not to its earlier run.
    scene.listener.fail.store(false, Ordering::SeqCst);
    scene.open("task", "run-t1", "/p/one", 8);
    scene.listener.fail.store(true, Ordering::SeqCst);
    let again = Handed {
        first_start: false,
        ..handed("nobody", None)
    };
    assert!(
        scene
            .routes
            .guard_again(
                "task",
                "run-t2",
                Path::new("/p/one"),
                None,
                Some(&again),
                false
            )
            .expect("its parent has no route")
            .params()
            .is_none()
    );
}

#[test]
fn a_chat_put_back_whose_repos_are_no_longer_served_restarts_without_its_route() {
    // #8673 round 2: the account signed out or no longer serving, or the clone no longer
    // confirmed, leaves the record serving none of the earlier run's repos. That run's route
    // holds the restart to nothing, so the chat restarts with none rather than keep it.
    let scene = Scene::new();
    scene.open("steward", "run-1", "/p/one", 7);
    scene.recorded.record("/p/one", Vec::new());
    let restarted = scene
        .routes
        .guard_again("steward", "run-2", Path::new("/p/one"), None, None, true)
        .expect("nothing the record still serves holds it");
    assert!(restarted.params().is_none());
}

// ---- what a forge refusal counts (#7779) ----

#[test]
fn a_forge_refusal_the_route_counts_is_one_line_of_guards_forge_in_the_chats_enforcement_log() {
    use purlis_core::enforcement::{self, Family};
    use purlis_core::forge::proxy::Refused;
    let project = tempfile::tempdir().expect("a project");
    let sink = refusals_counted_in(project.path().to_owned(), "chat-1".to_owned());

    sink(
        &ChatId::new("run-1"),
        &Refused {
            rule: enforcement::RULE_FORGE_MERGE,
            host: "api.github.com:443".to_owned(),
        },
    );

    // Under the chat's own id, which every other line of its log is under, not its run's.
    assert!(enforcement::read_log(project.path(), "run-1").is_empty());
    let lines = enforcement::read_log(project.path(), "chat-1");
    assert_eq!(lines.len(), 1, "{lines:?}");
    let line = &lines[0];
    assert_eq!(line.rule, "forge.not-allowed.merge");
    assert_eq!(line.family, Family::GuardsForge.key());
    assert_eq!(line.chat, "chat-1");
    assert_eq!(line.host.as_deref(), Some("api.github.com:443"));
    // It is a line the window puts on the page: a known rule of its family, about a `host:port`.
    assert!(enforcement::known_rule(Family::GuardsForge, &line.rule));
    assert!(enforcement::is_host_and_port(line.host.as_deref().unwrap()));
}

/// A chat the chat with stable id `parent` started, working in `lane`, on its first start.
fn handed(parent: &str, lane: Option<(&str, &str)>) -> Handed {
    Handed {
        parent: Some(parent.to_owned()),
        lane: lane.map(|(host, path)| (host.to_owned(), path.to_owned())),
        first_start: true,
    }
}

#[test]
fn a_chat_started_by_a_chat_with_a_route_gets_one_too_or_is_refused_before_it_starts() {
    // #7870: of two lanes one turn dispatched, one started with no forge route, so it could not
    // fetch, update or push, and nothing it could do gave it one.
    let scene = Scene::new();
    let parent = scene.open("parent", "run-p", "/p/one", 1);
    let project = Path::new("/p/one");

    let lane = scene
        .routes
        .guard_handed("lane-1", "run-1", project, None, &handed("parent", None))
        .expect("a lane of a routed parent starts");
    assert!(lane.params().is_some(), "it has a route as its parent does");

    scene.listener.fail.store(true, Ordering::SeqCst);
    let refused = scene
        .routes
        .guard_handed("lane-2", "run-2", project, None, &handed("parent", None))
        .err()
        .expect("a lane whose route could not be made is not started");
    assert_eq!(refused, NO_ROUTE_LIKE_ITS_PARENT);
    assert!(!scene.routes.is_live("run-2"), "nothing of it is left");
    assert!(
        scene.routes.is_live("run-p") && parent.socket.exists(),
        "the parent's route is untouched"
    );

    // Started again later, it is warned of and started as it is, as before.
    let again = Handed {
        first_start: false,
        ..handed("parent", None)
    };
    let restarted = scene
        .routes
        .guard_handed("lane-2", "run-2b", project, None, &again)
        .expect("a later start is never refused");
    assert!(restarted.params().is_none());
}

#[test]
fn a_lane_whose_route_fails_once_is_started_again_and_gets_one() {
    // #7870: several starts at once meet a listener or a sign-in read that is busy for a moment.
    let scene = Scene::new();
    scene.open("parent", "run-p", "/p/one", 1);
    scene.listener.fail_next.store(1, Ordering::SeqCst);

    let started = std::time::Instant::now();
    let lane = scene
        .routes
        .guard_handed(
            "lane",
            "run-1",
            Path::new("/p/one"),
            None,
            &handed("parent", None),
        )
        .expect("the second start makes the route");
    assert!(lane.params().is_some());
    assert!(
        started.elapsed() >= ROUTE_RETRY_AFTER,
        "the second start waits its backoff first"
    );
    assert_eq!(scene.listener.fail_next.load(Ordering::SeqCst), 0);
}

#[test]
fn a_lane_is_held_to_its_parent_by_id_never_by_a_number_dealt_again() {
    // #7870: a chat's number is dealt again once it closes, so a lane whose parent closed must
    // not be held to whichever chat has that number now.
    let scene = Scene::new();
    scene.open("someone-else", "run-other", "/p/one", 1);
    scene.listener.fail.store(true, Ordering::SeqCst);

    let lane = scene
        .routes
        .guard_handed(
            "lane",
            "run-1",
            Path::new("/p/one"),
            None,
            &handed("closed-parent", None),
        )
        .expect("a lane whose own parent has no route is started");
    assert!(lane.params().is_none());

    // And a parent found by id, whatever session it is open as.
    scene.listener.fail.store(false, Ordering::SeqCst);
    scene.open("parent", "run-p", "/p/one", 7);
    scene.listener.fail.store(true, Ordering::SeqCst);
    assert!(
        scene
            .routes
            .guard_handed(
                "lane",
                "run-2",
                Path::new("/p/one"),
                None,
                &handed("parent", None)
            )
            .is_err(),
        "held to the parent it names"
    );
}

#[test]
fn a_lane_whose_route_leaves_out_its_own_repo_is_refused_where_its_parent_has_it() {
    // #7870: a route is live yet without the lane's repo, as the recorded repos are read one by
    // one at each start and one can drop out.
    let scene = Scene::new();
    scene.open("parent", "run-p", "/p/one", 1);
    scene
        .recorded
        .record("/p/one", vec![(Kind::GitLab, "gitlab.com", "group/proj")]);
    let project = Path::new("/p/one");

    let refused = scene
        .routes
        .guard_handed(
            "lane",
            "run-1",
            project,
            None,
            &handed("parent", Some(("GitHub.com", "acme/app"))),
        )
        .err()
        .expect("a route without the lane's repo is no route for it");
    assert_eq!(refused, NO_ROUTE_LIKE_ITS_PARENT);

    let other = scene
        .routes
        .guard_handed(
            "lane",
            "run-2",
            project,
            None,
            &handed("parent", Some(("gitlab.com", "group/proj"))),
        )
        .expect("a lane in a repo its route covers starts");
    assert!(other.params().is_some());

    // A repo the parent's route does not cover holds the lane to nothing.
    let unheld = scene
        .routes
        .guard_handed(
            "lane",
            "run-3",
            project,
            None,
            &handed("parent", Some(("github.com", "acme/elsewhere"))),
        )
        .expect("nothing to be held to");
    assert!(unheld.params().is_some());
}

// ---- a runner's forwarded forge streams (#8734) ----

fn peer(device: &str, key: u8) -> RunnerPeer {
    RunnerPeer {
        device: device.to_owned(),
        key: [key; 32],
    }
}

/// A paired runner's run with a live route of its own, made for it.
fn runner_route(scene: &Scene, run: &str) -> RouteParams {
    lock(&scene.pairing.runs).insert(run.to_owned(), PathBuf::from("/p/one"));
    match scene.routes.for_runner(&runner(), "chat-9", run) {
        RunnerForward::Desktop(params) => params,
        other => panic!("{other:?}"),
    }
}

#[test]
fn a_paired_runners_stream_for_its_own_run_is_carried_into_that_runs_own_socket() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    let params = runner_route(&scene, "job-1");

    let carried = scene.routes.forwarded(&runner(), "job-1", Door::Plain);

    assert_eq!(carried, Ok(forwarded::Carried::Socket(params.socket)));
}

#[test]
fn a_stream_from_a_runner_this_desktop_did_not_pair_is_refused() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    runner_route(&scene, "job-1");

    for stranger in [peer("runner-1", 8), peer("runner-2", 7)] {
        for door in [Door::Plain, Door::Connect] {
            assert_eq!(
                scene.routes.forwarded(&stranger, "job-1", door),
                Err(forwarded::NotServed::NotPaired),
                "{stranger:?}"
            );
        }
    }
}

#[test]
fn a_stream_from_a_runner_whose_pairing_was_removed_since_its_route_was_made_is_refused() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    runner_route(&scene, "job-1");
    scene.pairing.removed.store(true, Ordering::SeqCst);
    for door in [Door::Plain, Door::Connect] {
        assert_eq!(
            scene.routes.forwarded(&runner(), "job-1", door),
            Err(forwarded::NotServed::NotPaired)
        );
    }
}

#[test]
fn a_stream_naming_a_run_that_is_not_its_runners_own_is_refused() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    // A desktop chat's run, another runner's run, and a run with no route at all.
    scene
        .routes
        .start("chat-d", "desk-1", Path::new("/p/one"))
        .unwrap()
        .expect("a route");
    scene
        .routes
        .start_for(
            "chat-o",
            "other-1",
            Path::new("/p/one"),
            Some(peer("runner-2", 7)),
            None,
        )
        .unwrap();

    for run in ["desk-1", "other-1", "job-404"] {
        assert_eq!(
            scene.routes.forwarded(&runner(), run, Door::Plain),
            Err(forwarded::NotServed::NotItsRun),
            "{run}"
        );
    }
    // Its own run once stopped is no longer its to forward to.
    runner_route(&scene, "job-1");
    scene.routes.stop("job-1");
    assert_eq!(
        scene.routes.forwarded(&runner(), "job-1", Door::Plain),
        Err(forwarded::NotServed::NotItsRun)
    );
}

#[test]
fn a_stream_for_a_run_made_for_the_same_device_under_another_key_is_refused() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    // A runner paired again under the same device with another key is another runner.
    scene
        .routes
        .start_for(
            "chat-k",
            "old-key-1",
            Path::new("/p/one"),
            Some(peer("runner-1", 9)),
            None,
        )
        .unwrap();
    for door in [Door::Plain, Door::Connect] {
        assert_eq!(
            scene.routes.forwarded(&runner(), "old-key-1", door),
            Err(forwarded::NotServed::NotItsRun)
        );
    }
}

#[test]
fn a_runner_holds_at_most_its_cap_of_live_routes_and_starting_its_own_again_is_not_counted_twice() {
    let scene = Scene::new();
    let most = forwarded::MOST_ROUTES_PER_RUNNER;
    for n in 0..most {
        runner_route(&scene, &format!("job-{n}"));
    }

    lock(&scene.pairing.runs).insert("job-over".to_owned(), PathBuf::from("/p/one"));
    let over = scene.routes.for_runner(&runner(), "chat-9", "job-over");
    assert!(matches!(over, RunnerForward::Refused), "{over:?}");
    assert!(!scene.routes.is_live("job-over"), "nothing is made past it");

    // The same run started again replaces its own route.
    let again = scene.routes.for_runner(&runner(), "chat-9", "job-0");
    assert!(matches!(again, RunnerForward::Desktop(_)), "{again:?}");
    // A route stopped makes room for one more.
    scene.routes.stop("job-1");
    let room = scene.routes.for_runner(&runner(), "chat-9", "job-over");
    assert!(matches!(room, RunnerForward::Desktop(_)), "{room:?}");
}

#[test]
fn a_runners_route_is_its_projects_own_proxy_which_refuses_a_repo_the_desktop_did_not_record() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    let params = runner_route(&scene, "job-1");
    assert!(
        scene
            .routes
            .forwarded(&runner(), "job-1", Door::Plain)
            .is_ok()
    );

    // The stream names no repo: the request in it does, and the run's own proxy decides it
    // against what the desktop recorded for the run's project.
    let other_repo = send(
        &scene,
        "job-1",
        &params.sentinel,
        "POST",
        "api.github.com",
        "/repos/someone/else/issues/7/comments",
    );
    assert!(matches!(other_repo, Outcome::Refused(_)), "{other_repo:?}");
    assert!(matches!(
        comment(&scene, "job-1", &params.sentinel),
        Outcome::Forward(_)
    ));
}

/// What a forge stream the desktop does not serve is answered, read whole.
async fn answer_to_a_stream(
    routes: Option<&'static ForgeRoutes>,
    peer: Option<RunnerPeer>,
    run: &str,
) -> String {
    use purlis_session_protocol::forge::{Door, Header};
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut runner, window) = tokio::io::duplex(64 * 1024);
    runner
        .write_all(b"GET /user HTTP/1.1\r\nHost: github.localhost\r\n\r\n")
        .await
        .unwrap();
    let header = Header::new(Door::Plain, run).unwrap();
    forwarded::serve(routes, move || peer, header, window).await;
    let mut answer = String::new();
    runner.read_to_string(&mut answer).await.unwrap();
    answer
}

#[tokio::test]
async fn a_stream_the_desktop_does_not_serve_is_answered_403_in_words_that_name_no_check() {
    // Leaked: `serve` is handed the app's routes, which live as long as it does.
    let scene: &'static Scene = Box::leak(Box::new(Scene::new()));
    let refusals = [
        // A link that reached no paired runner, a stranger, and a run that is not its own.
        answer_to_a_stream(Some(&scene.routes), None, "job-1").await,
        answer_to_a_stream(Some(&scene.routes), Some(peer("runner-9", 1)), "job-1").await,
        answer_to_a_stream(Some(&scene.routes), Some(runner()), "job-404").await,
    ];
    for answer in &refusals {
        assert!(answer.starts_with("HTTP/1.1 403 Forbidden\r\n"), "{answer}");
        assert!(answer.contains(forwarded::REFUSED), "{answer}");
    }
    assert!(
        refusals.iter().all(|answer| answer == &refusals[0]),
        "every refusal reads the same, so none says which check failed"
    );
}

#[tokio::test]
async fn a_stream_reaching_an_app_with_no_forge_routes_is_answered_403_as_any_refusal_is() {
    let answer = answer_to_a_stream(None, Some(runner()), "job-1").await;
    assert!(
        answer.starts_with("HTTP/1.1 403 Forbidden\r\n"),
        "{answer:?}"
    );
    assert!(answer.contains(forwarded::REFUSED), "{answer:?}");
}

// ---- a runner chat's start (#8734, B) ----

#[test]
fn a_runner_chats_start_holds_a_route_made_for_its_runner_until_its_session_takes_it() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    let guard = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("not refused")
        .expect("a route for its runner");
    assert!(guard.params().is_some());
    // Its runner's streams reach it; a desktop chat's route would refuse them.
    assert!(
        scene
            .routes
            .forwarded(&runner(), "job-1", Door::Plain)
            .is_ok()
    );
    guard.commit(at(4));
    assert!(scene.routes.is_live("job-1"), "its session holds it");

    // A start that returns before its chat opens leaves no route behind.
    lock(&scene.pairing.runs).insert("job-2".to_owned(), PathBuf::from("/p/one"));
    drop(
        scene
            .routes
            .guard_runner(&runner(), "chat-9", "job-2", RunnerSandbox::On),
    );
    assert!(!scene.routes.is_live("job-2"));
}

#[test]
fn a_runner_chat_whose_runner_is_not_paired_or_names_no_project_starts_with_no_route() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    assert!(
        scene
            .routes
            .guard_runner(&peer("runner-9", 1), "chat-9", "job-1", RunnerSandbox::On)
            .is_ok_and(|route| route.is_none())
    );
    assert!(
        scene
            .routes
            .guard_runner(&runner(), "chat-9", "job-404", RunnerSandbox::On)
            .is_ok_and(|route| route.is_none())
    );
    assert!(!scene.routes.is_live("job-1"));
    assert!(!scene.routes.is_live("job-404"));
}

#[test]
fn a_runner_chats_start_carries_its_routes_sentinel_certificate_hosts_and_repos() {
    use purlis_session_protocol::forge::{Repo, RepoKind};
    let scene = Scene::new();
    let params = runner_route(&scene, "job-1");

    let carried = forwarded::start_of(&params).expect("its certificate is read");

    assert_eq!(carried.sentinel, params.sentinel);
    assert_eq!(carried.ca, std::fs::read_to_string(&params.ca).unwrap());
    assert!(
        !carried.ca.is_empty(),
        "the route's certificate, not nothing"
    );
    let mut hosts = carried.hosts.clone();
    hosts.sort();
    assert!(hosts.contains(&"github.com".to_owned()), "{hosts:?}");
    assert!(hosts.contains(&"gitlab.com".to_owned()), "{hosts:?}");
    let mut repos = carried.repos;
    repos.sort_by(|a, b| a.host.cmp(&b.host));
    assert_eq!(
        repos,
        [
            Repo {
                host: "github.com".into(),
                owner: "acme".into(),
                name: "app".into(),
                kind: RepoKind::GitHub,
            },
            Repo {
                host: "gitlab.com".into(),
                owner: "group".into(),
                name: "proj".into(),
                kind: RepoKind::GitLab,
            },
        ]
    );
}

#[test]
fn a_links_runner_is_looked_up_once_and_a_link_that_reached_none_is_looked_up_again() {
    let asked = Arc::new(AtomicUsize::new(0));
    let found = Arc::new(AtomicBool::new(false));
    let link = {
        let (asked, found) = (Arc::clone(&asked), Arc::clone(&found));
        forwarded::LinkPeer::new(move || {
            asked.fetch_add(1, Ordering::SeqCst);
            found.load(Ordering::SeqCst).then(runner)
        })
    };

    assert_eq!(link.peer(), None);
    assert_eq!(link.peer(), None);
    assert_eq!(asked.load(Ordering::SeqCst), 2, "no one yet: asked again");

    found.store(true, Ordering::SeqCst);
    for _ in 0..3 {
        assert_eq!(link.peer(), Some(runner()));
    }
    assert_eq!(
        asked.load(Ordering::SeqCst),
        3,
        "found once, kept for the link"
    );
}

#[test]
fn a_runner_chat_whose_projects_every_repo_is_pinned_is_refused_not_left_to_its_tokens() {
    let scene = Scene::pinning(&["github.com", "gitlab.com"]);
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    let refused = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .err()
        .expect("refused, not started with its tokens");

    assert_eq!(refused, RUNNER_CHAT_PINNED);
    assert!(!scene.routes.is_live("job-1"));
}

#[test]
fn a_runner_chat_put_back_is_owed_a_route_its_program_holds_and_one_still_live_is_kept_as_it_is() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    // The app that started it is gone, and its route with it: one is made anew, which the running
    // program holds no sentinel of, so the chat is owed a restart that hands it one.
    let anew = scene
        .routes
        .guard_runner_reattached(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("a route for its runner");
    assert!(
        anew.params().is_none(),
        "nothing is handed to a running program"
    );
    assert!(anew.leaves_its_program_without_a_route());
    anew.commit(at(4));

    // This app still holds its route: it is kept as it is, and nothing is owed.
    let kept = scene
        .routes
        .guard_runner_reattached(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("its route");
    assert!(!kept.leaves_its_program_without_a_route());
    drop(kept);
    assert!(
        scene.routes.is_live("job-1"),
        "a kept route is not stopped by its guard"
    );
}

#[test]
fn a_runner_chat_run_without_the_sandbox_gets_no_route_started_or_put_back() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    let started = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::Off)
        .expect("not refused");
    let again =
        scene
            .routes
            .guard_runner_reattached(&runner(), "chat-9", "job-1", RunnerSandbox::Off);

    assert!(started.is_none(), "nothing on the runner is wired to one");
    assert!(
        again.is_none(),
        "and no restart is owed for a route its restart would not get"
    );
    assert!(!scene.routes.is_live("job-1"));
}

#[test]
fn a_runner_chat_run_without_the_sandbox_on_a_project_whose_every_repo_is_pinned_is_refused() {
    let scene = Scene::pinning(&["github.com", "gitlab.com"]);
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    let refused = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::Off)
        .err()
        .expect("refused, not started with its runner's tokens");

    assert_eq!(refused, RUNNER_CHAT_PINNED);
}

#[test]
fn a_runner_chat_on_a_project_with_some_repos_pinned_gets_a_route_serving_only_the_others() {
    let scene = Scene::pinning(&["github.com"]);
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));

    let guard = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("not refused: one of its repos is not pinned")
        .expect("a route");
    let carried = forwarded::start_of(guard.params().expect("handed to its start")).unwrap();

    assert_eq!(carried.hosts, ["gitlab.com"]);
}

#[test]
fn a_runner_route_its_start_cannot_read_is_let_go_of_and_holds_no_place() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    let guard = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("not refused")
        .expect("a route");
    std::fs::remove_file(&guard.params().expect("handed to its start").ca).unwrap();

    let (route, forge) = forwarded::read_into_its_start(guard);

    assert!(route.is_none() && forge.is_none(), "nothing carried");
    assert!(!scene.routes.is_live("job-1"), "and the route let go of");
}

#[test]
fn a_runner_route_its_host_ignored_is_let_go_of_and_holds_no_place() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    let guard = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("not refused")
        .expect("a route");

    let kept = forwarded::unless_its_host_ignored(guard, true);

    assert!(kept.is_none());
    assert!(!scene.routes.is_live("job-1"), "the route let go of");
}

#[test]
fn a_runner_route_its_host_read_is_kept() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    let guard = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("not refused")
        .expect("a route");

    let (route, forge) = forwarded::read_into_its_start(guard);
    let kept = forwarded::unless_its_host_ignored(route.expect("read"), false);

    assert!(forge.is_some() && kept.is_some());
    assert!(scene.routes.is_live("job-1"));
}

// ---- a pool's own runner (#8734, C) ----

/// The repos a runner route carries to its start, as `host/owner/name`.
fn carried_repos(params: &RouteParams) -> Vec<String> {
    let mut repos: Vec<String> = forwarded::start_of(params)
        .expect("its certificate is read")
        .repos
        .into_iter()
        .map(|repo| format!("{}/{}/{}", repo.host, repo.owner, repo.name))
        .collect();
    repos.sort();
    repos
}

#[test]
fn a_pool_runners_chat_gets_a_route_of_the_project_this_desktop_started_it_for() {
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    // A pool's own runner serves any project's chats: its pairing names none.
    assert!(
        scene
            .routes
            .guard_runner(&runner(), "chat-9", "job-1", RunnerSandbox::On)
            .is_ok_and(|route| route.is_none())
    );

    let guard = scene
        .routes
        .guard_pool_runner(
            &runner(),
            "chat-9",
            "job-1",
            Path::new("/p/one"),
            RunnerSandbox::On,
        )
        .expect("not refused")
        .expect("a route of the project its start names");

    assert_eq!(
        carried_repos(guard.params().unwrap()),
        ["github.com/acme/app", "gitlab.com/group/proj"]
    );
    assert!(
        scene
            .routes
            .forwarded(&runner(), "job-1", Door::Plain)
            .is_ok()
    );
    guard.commit(at(4));
    assert!(scene.routes.is_live("job-1"));
}

/// Chat `chat` enqueues pull request 7 of `acme/app`, whose head is `task/work` at `1` * 40,
/// pinned to it, under `guards.merge` = `log`: through a proxy that reads who owns a head as a
/// route of the app does ([`owning_by_the_record`]), and the same whether the forge deletes the
/// head once merged or keeps it.
fn enqueue_as(recorded: &Arc<FakeRecorded>, project: &Path, chat: &str) -> Outcome {
    let [deleted, kept] = [true, false].map(|deletes| {
        enqueue_where_the_forge(deletes, recorded, project, chat, Arc::new(Vec::new))
    });
    assert_eq!(
        matches!(kept, Outcome::Forward(_)),
        matches!(deleted, Outcome::Forward(_)),
        "a kept head is held to what a deleted one is: {kept:?}, {deleted:?}"
    );
    deleted
}

/// [`enqueue_as`], on a forge that `deletes` the head once merged or keeps it, where the window
/// has `open_chats`.
fn enqueue_where_the_forge(
    deletes: bool,
    recorded: &Arc<FakeRecorded>,
    project: &Path,
    chat: &str,
    open_chats: OpenChats,
) -> Outcome {
    use purlis_core::forge::proxy::{
        CredentialError, CredentialRequest, CredentialSource, Node, ObjectRepo, PullHead, PullRef,
    };
    struct Signed;
    impl CredentialSource for Signed {
        fn credential_for(&self, _: &CredentialRequest) -> Result<Credential, CredentialError> {
            Ok(Credential {
                token_kind: TokenKind::Pat,
                secret: Secret::new(GITHUB_TOKEN.to_owned()),
                account: None,
            })
        }
    }
    struct Seven {
        deletes: bool,
    }
    impl ObjectRepo for Seven {
        fn repo_of(&self, _: Kind, _: &str, _: u16, id: &str) -> Option<Node> {
            (id == "PR_7").then(|| Node::new("acme/app", "PullRequest"))
        }
        fn pull_head(&self, _: Kind, _: &str, _: u16, _: PullRef<'_>) -> Option<PullHead> {
            Some(PullHead {
                repo: "acme/app".to_owned(),
                branch: "task/work".to_owned(),
                oid: "1".repeat(40),
                deletes_on_merge: Some(self.deletes),
                number: Some(7),
                base_ref: Some("main".to_owned()),
            })
        }
    }
    let stance = purlis_core::forge::mergestance::PolicyMergeStance::reading(
        || purlis_core::enforcement::Mode::Log,
        |_, _| {},
    );
    let recorded: Arc<dyn Recorded> = recorded.clone();
    let proxy = owning_by_the_record(
        ForgeProxy::new(Box::new(Signed), Box::new(Seven { deletes }))
            .with_held(Box::new(Asked))
            .with_merge_stance(Arc::new(stance)),
        &recorded,
        project,
        chat,
        open_chats,
    );
    let repo = AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main")
        .expect("a repo")
        .with_forge_id(ForgeRepoId::for_a_test(7));
    let run = ChatId::new("job-of-the-merge");
    let sentinel = proxy.enrol(&run, vec![repo]);
    let pin = "1".repeat(40);
    let body = serde_json::json!({
        "query": format!(
            "mutation {{ enqueuePullRequest(input: {{pullRequestId: \"PR_7\", expectedHeadOid: \"{pin}\"}}) {{ clientMutationId }} }}"
        )
    })
    .to_string();
    let head = RequestHead::new("POST", "api.github.com", 443, "/graphql")
        .with_content_type(Some("application/json"));
    let headers = vec![
        ("Host".to_owned(), "api.github.com".to_owned()),
        (
            "Authorization".to_owned(),
            format!("Bearer {}", sentinel.expose()),
        ),
        ("Content-Type".to_owned(), "application/json".to_owned()),
    ];
    proxy.handle(
        &run,
        &Inbound {
            head: &head,
            headers: &headers,
            body: body.as_bytes(),
        },
    )
}

/// The person is asked, and that is all the chat is told of it.
struct Asked;
impl HeldSink for Asked {
    fn ask(&self, _: &ChatId, _: &purlis_core::heldact::Requested) -> String {
        "asked".to_owned()
    }
}

/// The project's held acts are asked of [`Asked`].
struct AskedHere;
impl HeldSinks for AskedHere {
    fn sink(&self, _: &Path, _: Arc<dyn SessionOfRun>) -> Option<Box<dyn HeldSink>> {
        Some(Box::new(Asked))
    }
    fn push_gate(
        &self,
        _: &Path,
        _: Arc<dyn SessionOfRun>,
        _: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>> {
        None
    }
    fn open_chats(&self, _: &Path) -> Option<Vec<purlis_core::reopen::Chat>> {
        None
    }
}

/// R-017: a chat on a runner, or on a native host, whose merges reach this desktop by the same
/// forward, has every merge held, and is told that is why. A merge refused for its own shape is
/// told of that alone, and a chat on this desktop is told nothing of runners.
#[test]
fn a_merge_by_a_chat_on_a_runner_is_held_and_says_that_is_why() {
    const WHY: &str = " Held whatever `guards.merge` says: this chat runs on a runner or a native \
                       host, where purlis carries no merge without the person.";
    let stubs = Seams::stubs();
    let scene = Scene::made(
        None,
        stubs.pin,
        Arc::new(|project, floors| {
            Arc::new(purlis_core::forge::mergestance::PolicyMergeStance::for_chat(project, floors))
        }),
        Arc::new(AskedHere),
        stubs.protection,
    );
    scene.listener.no_socket.store(true, Ordering::SeqCst);
    lock(&scene.pairing.runs).insert("run-r".to_owned(), PathBuf::from("/p/one"));
    let RunnerForward::Desktop(away) = scene.routes.for_runner(&runner(), "chat-r", "run-r") else {
        panic!("the runner's chat has a route");
    };
    let here = scene.start("chat-1", "run-1", "/p/one");
    let sends = |run: &str, sentinel: &str, body: &str| {
        let sent = ("PUT", "api.github.com", "/repos/acme/app/pulls/7/merge");
        let json = "application/json";
        send_raw(&scene, run, sentinel, sent, json, body.as_bytes())
    };
    let told = |out: Outcome| match out {
        Outcome::Held(held) => held.said,
        out => panic!("{out:?}"),
    };
    let pinned = format!(r#"{{"sha":"{}"}}"#, "1".repeat(40));
    assert_eq!(
        told(sends("run-r", &away.sentinel, &pinned)),
        format!("asked{WHY}")
    );
    let unpinned = sends("run-r", &away.sentinel, "{}");
    assert!(
        matches!(unpinned, Outcome::Refused(Refusal::Merge)),
        "{unpinned:?}"
    );
    assert_eq!(told(sends("run-1", &here.sentinel, &pinned)), "asked");
}

/// What holds a merge of another chat's head is said by that chat's name (R-039, R-140, R-141), and
/// only where the records show it: a chat whose task the person gave is not told that it started
/// neither.
#[test]
fn a_merge_of_another_chats_head_says_whose_it_is_and_why_it_is_not_this_chats() {
    use purlis_core::dispatchrecord::{
        self, Asker, ChatRef, Mode, Opening, Place, Worker, Worktree,
    };
    const NOT_ABOVE: &str = "`the owner` pushed the head of request 7; this chat didn't start it, \
                             nor did a task it started.";
    const UNSAID: &str = "this chat does not own the head at the forge's tip.";
    let now = "2026-12-25T05:00:00Z".parse().unwrap();
    let chat = |id: &str| ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: if id == "owner" { "the owner" } else { "a chat" }.to_owned(),
        persona: Some("steward".to_owned()),
    };
    type Change = fn(&mut Opening);
    type Dispatches = &'static [(&'static str, &'static str)];
    let cases: [(&str, Dispatches, Change, &str); 6] = [
        (
            "another chat's task",
            &[("boss", "owner")],
            |_| (),
            NOT_ABOVE,
        ),
        (
            "the chat's own task as another persona",
            &[("me", "owner")],
            |task| task.persona = Some("tester".to_owned()),
            "`the owner` runs as another persona.",
        ),
        (
            "its task's second branch",
            &[("me", "owner")],
            |task| task.place.worktree.as_mut().unwrap().branch = Some("task/first".to_owned()),
            "`task/work` was not cut by a chat in this lineage.",
        ),
        (
            "two steps below",
            &[("me", "middle"), ("middle", "owner")],
            |_| (),
            "this chat is above `the owner`, but more than one step. See Settings › Project › Policy.",
        ),
        (
            "a task the person gave",
            &[("me", "owner")],
            |task| task.asker.by_person = true,
            UNSAID,
        ),
        (
            "a chat nobody dispatched",
            &[],
            |_| (),
            "another chat pushed the head of request 7; this chat didn't start it, nor did a \
             task it started.",
        ),
    ];
    for (case, dispatches, change, why) in cases {
        let (config, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let project = std::fs::canonicalize(dir.path()).unwrap();
        let recorded = Arc::new(FakeRecorded::default());
        let real = prod::ConfirmedRecorded::new(config.path().to_owned());
        assert!(recorded.real.set(real).is_ok());
        for (asker, worker) in dispatches {
            let mut opening = Opening {
                mode: Mode::Task,
                asker: Asker {
                    chat: chat(asker),
                    workspace: Some("alpha".into()),
                    ..Asker::default()
                },
                persona: Some("steward".into()),
                worker: Worker {
                    chat: chat(worker),
                    ..Worker::default()
                },
                task: None,
                place: Place {
                    workspace: Some("alpha".into()),
                    folder: None,
                    worktree: Some(Worktree {
                        repo: "app".into(),
                        piece: "work".into(),
                        branch: Some("task/work".into()),
                        there_before: false,
                        removed: None,
                        kept: Vec::new(),
                        rest: Default::default(),
                    }),
                    rest: Default::default(),
                },
                brief: "do it".into(),
                report_owed: true,
            };
            change(&mut opening);
            dispatchrecord::open(&project, opening, now).unwrap();
        }
        recorded.record_created(
            &project,
            "owner",
            &[CreatedBranch {
                host: "github.com".into(),
                repo: "acme/app".into(),
                repo_id: Some(7),
                branch: "task/work".into(),
                tip: "1".repeat(40),
                fast_forward_only: false,
            }],
        );
        let ends = format!("Held whatever `guards.merge` says: {why}");
        for deletes in [true, false] {
            let out =
                enqueue_where_the_forge(deletes, &recorded, &project, "me", Arc::new(Vec::new));
            assert!(
                matches!(&out, Outcome::Held(held) if held.said.ends_with(&ends)),
                "{case}, deletes: {deletes}: {out:?}"
            );
        }
    }
}

/// **A pool runner's push counts for the chat that dispatched it exactly as a local child's
/// does** (#9745): the runner's route is this desktop's, so the push is recorded here, under the
/// chat this desktop started. While the task runs its direct parent alone may merge it, and push
/// nothing; once it has ended the parent has it, and only until someone else pushes.
#[test]
fn a_pool_childs_push_counts_for_its_direct_parent_as_a_local_childs_does() {
    use purlis_core::dispatchrecord::{
        self, Asker, ChatRef, Ending, Mode, Opening, Place, Worker, Worktree,
    };
    use purlis_core::forge::createdbranches::{HeadToMerge, Standing};
    let now = "2026-12-25T05:00:00Z".parse().unwrap();
    let chat = |id: &str| ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: "a chat".into(),
        persona: Some("steward".into()),
    };
    for on_a_pool in [false, true] {
        let (config, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let project = std::fs::canonicalize(dir.path()).unwrap();
        let name = project.to_str().unwrap();
        let scene = Scene::new();
        scene
            .recorded
            .record(name, vec![(Kind::GitHub, "github.com", "acme/app")]);
        scene.recorded.bind(name, "github.com", "alice");
        let real = prod::ConfirmedRecorded::new(config.path().to_owned());
        assert!(scene.recorded.real.set(real).is_ok());
        let opened = |asker: &str, worker: &str, branch: &str| {
            let opening = Opening {
                mode: Mode::Task,
                asker: Asker {
                    chat: chat(asker),
                    workspace: Some("alpha".into()),
                    ..Asker::default()
                },
                persona: Some("steward".into()),
                worker: Worker {
                    chat: chat(worker),
                    ..Worker::default()
                },
                task: None,
                place: Place {
                    workspace: Some("alpha".into()),
                    folder: None,
                    worktree: Some(Worktree {
                        repo: "app".into(),
                        piece: "work".into(),
                        branch: Some(branch.into()),
                        there_before: false,
                        removed: None,
                        kept: Vec::new(),
                        rest: Default::default(),
                    }),
                    rest: Default::default(),
                },
                brief: "do it".into(),
                report_owed: true,
            };
            dispatchrecord::open(&project, opening, now).unwrap().id
        };
        let ends = |id: &str| {
            assert!(dispatchrecord::close(&project, id, Ending::default(), now).unwrap());
        };
        ends(&opened("grandparent", "parent", "task/parent"));
        ends(&opened("parent", "sibling", "task/sibling"));
        let task = opened("parent", "child", "task/work");

        let guard = if on_a_pool {
            scene
                .routes
                .guard_pool_runner(&runner(), "child", "job-1", &project, RunnerSandbox::On)
                .unwrap()
                .unwrap()
        } else {
            scene.routes.guard("child", "job-1", &project, None)
        };
        guard.commit(ChatSession::new(&project, 4));
        let pushed = |tip: &str| {
            [CreatedBranch {
                host: "github.com".into(),
                repo: "acme/app".into(),
                repo_id: Some(7),
                branch: "task/work".into(),
                tip: tip.repeat(40),
                fast_forward_only: false,
            }]
        };
        // The forge confirms the child's push, on the route its run was given.
        scene
            .listener
            .proxy_of("job-1")
            .confirm_held_push(&ChatId::new("job-1"), &pushed("1"));
        let tip = |chat: &str| {
            scene
                .recorded
                .own_tip(&project, chat, "github.com", 7, "task/work")
                .map(|owned| owned.tip)
        };
        assert_eq!(tip("child"), Some("1".repeat(40)), "pool: {on_a_pool}");
        let merges = |chat: &str| {
            let head = HeadToMerge {
                host: "github.com",
                repo_id: 7,
                branch: "task/work",
                sha: &"1".repeat(40),
                request: None,
                base_ref: None,
            };
            match scene.recorded.standing(&project, chat, &head, &[]).standing {
                Standing::RunningTask(tip) => Some(tip),
                _ => None,
            }
        };
        assert_eq!(tip("parent"), None, "still running; pool: {on_a_pool}");
        assert_eq!(merges("parent"), Some("1".repeat(40)), "pool: {on_a_pool}");
        for other in ["grandparent", "sibling", "stranger"] {
            assert_eq!(merges(other), None, "{other}; pool: {on_a_pool}");
        }
        // The merge itself, through the closures a route is given: the parent's alone goes on, to
        // the vouch it has none of.
        for (who, goes_on) in [("parent", true), ("grandparent", false), ("sibling", false)] {
            let out = enqueue_as(&scene.recorded, &project, who);
            assert!(
                matches!(&out, Outcome::Held(held)
                    if held.said.contains("has no ready vouch") == goes_on),
                "{who}; pool: {on_a_pool}: {out:?}"
            );
        }
        ends(&task);
        assert_eq!(tip("parent"), Some("1".repeat(40)), "pool: {on_a_pool}");
        for other in ["grandparent", "sibling", "stranger"] {
            assert_eq!(tip(other), None, "{other}; pool: {on_a_pool}");
        }
        // Another chat's push after it is another's head.
        scene
            .recorded
            .record_created(&project, "stranger", &pushed("2"));
        assert_eq!(tip("parent"), None, "moved since; pool: {on_a_pool}");
    }
}

/// **One merge opens the dispatch records, the record of created branches, the record of vouches
/// and the store of closed chats once each at most, and asks the window for its open chats once**
/// (R-006, R-007, #10639, #10655, #10660), vouched or not, carried, held or refused, in a project
/// that has run hundreds of tasks: of the dispatch records only the one that says whose task
/// pushed the head, and none of the others.
#[test]
fn one_merge_opens_each_record_once_however_many_tasks_have_ended() {
    use purlis_core::dispatchrecord::{
        self, Asker, ChatRef, Ending, Mode, Opening, Place, Worker, Worktree,
    };
    use purlis_core::forge::{createdbranches, requestvouch};
    const SEEDED: usize = 300;
    let now = "2026-12-25T05:00:00Z".parse().unwrap();
    let chat = |id: &str| ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: "a chat".into(),
        persona: Some("steward".into()),
    };
    let (config, dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let project = std::fs::canonicalize(dir.path()).unwrap();
    let scene = Scene::new();
    let real = prod::ConfirmedRecorded::new(config.path().to_owned());
    assert!(scene.recorded.real.set(real).is_ok());
    let opening = Opening {
        mode: Mode::Task,
        asker: Asker {
            chat: chat("parent"),
            workspace: Some("alpha".into()),
            ..Asker::default()
        },
        persona: Some("steward".into()),
        worker: Worker {
            chat: chat("child"),
            ..Worker::default()
        },
        task: None,
        place: Place {
            workspace: Some("alpha".into()),
            folder: None,
            worktree: Some(Worktree {
                repo: "app".into(),
                piece: "work".into(),
                branch: Some("task/work".into()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            }),
            rest: Default::default(),
        },
        brief: "do it".into(),
        report_owed: true,
    };
    let task = dispatchrecord::open(&project, opening, now).unwrap();
    for _ in 0..SEEDED {
        let mut other = task.clone();
        other.id = dispatchrecord::mint();
        other.asker.chat.id = Some(dispatchrecord::mint());
        other.worker.chat.id = Some(dispatchrecord::mint());
        other.ended = Some(other.started.clone());
        std::fs::write(
            dispatchrecord::dir(&project).join(format!("{}.json", other.id)),
            serde_json::to_string_pretty(&other).unwrap(),
        )
        .unwrap();
    }
    scene.recorded.record_created(
        &project,
        "child",
        &[CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: "task/work".into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        }],
    );
    let open: Arc<Mutex<Vec<purlis_core::reopen::Chat>>> = Arc::default();
    let merges = |who: &str| {
        // The store's summary of what ended, as the next read of the store writes it.
        let _ = dispatchrecord::latest_for(&project, &ChatRef::default());
        let _ = (
            dispatchrecord::reads::taken(),
            createdbranches::reads::taken(),
            requestvouch::reads::taken(),
            purlis_core::chatrecords::reads::taken(),
        );
        let asked = Arc::new(AtomicUsize::new(0));
        let open_chats: OpenChats = {
            let (open, asked) = (open.clone(), asked.clone());
            Arc::new(move || {
                asked.fetch_add(1, Ordering::SeqCst);
                lock(&open).clone()
            })
        };
        let out = enqueue_where_the_forge(true, &scene.recorded, &project, who, open_chats);
        assert_eq!(asked.load(Ordering::SeqCst), 1, "{who}: the open chats");
        let closed = purlis_core::chatrecords::reads::taken();
        assert!(closed <= 1, "{who}: the closed chats, read {closed} times");
        (
            matches!(out, Outcome::Forward(_)),
            dispatchrecord::reads::taken(),
            createdbranches::reads::taken(),
            requestvouch::reads::taken(),
        )
    };

    // Carried, how many dispatch records were opened, how often the created branches were, and
    // how often the vouches.
    assert_eq!(
        merges("parent"),
        (false, 1, 1, 1),
        "its running task's head"
    );
    assert_eq!(
        merges("stranger"),
        (false, 1, 1, 1),
        "held, the task running"
    );
    assert!(dispatchrecord::close(&project, &task.id, Ending::default(), now).unwrap());
    assert_eq!(merges("parent"), (false, 1, 1, 1), "its ended task's head");
    assert_eq!(merges("stranger"), (false, 1, 1, 1), "held, the task ended");
    // Of a chat's own head it is asked who gave the chat its task.
    assert_eq!(merges("child"), (false, 1, 1, 1), "its own head");

    // Vouched by the chat that gave the task, and by one of another lineage, both open: whether
    // each may vouch is judged from the same one opening of the record of the task.
    let mine = |id: &str| purlis_core::reopen::Chat {
        program: "claude".to_owned(),
        identity: purlis_core::reopen::Identity {
            id: Some(id.to_owned()),
            ..Default::default()
        },
        ..Default::default()
    };
    let (parent, child, other) = (
        "01K6R00T00000000000000000A",
        "01K6R00T00000000000000000B",
        "01K6R00T00000000000000000C",
    );
    let mut record = task.clone();
    record.id = dispatchrecord::mint();
    record.asker.chat.id = Some(parent.to_owned());
    record.worker.chat.id = Some(child.to_owned());
    std::fs::write(
        dispatchrecord::dir(&project).join(format!("{}.json", record.id)),
        serde_json::to_string_pretty(&record).unwrap(),
    )
    .unwrap();
    *lock(&open) = vec![mine(parent), mine(other), mine(child)];
    scene.recorded.record_created(
        &project,
        child,
        &[CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: "task/work".into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        }],
    );
    assert_eq!(merges(parent), (false, 1, 1, 1), "not vouched");
    assert_eq!(merges(child), (false, 1, 1, 1), "its own, not vouched");
    for chat in [other, parent] {
        requestvouch::record(
            config.path(),
            &requestvouch::Vouch {
                project_id: purlis_core::scaffold::planefile::id_to_hold_by(&project).unwrap(),
                host: "github.com".into(),
                repo_id: 7,
                branch: "task/work".into(),
                sha: "1".repeat(40),
                request: 7,
                base_ref: "main".into(),
                chat: chat.into(),
                verdict: requestvouch::Verdict::Ready,
                at: "2026-12-28T00:00:00Z".into(),
            },
        )
        .unwrap();
        assert_eq!(merges(parent), (true, 1, 1, 1), "vouched by {chat}");
        assert_eq!(merges(child), (true, 1, 1, 1), "its own, by {chat}");
    }
}

#[test]
fn a_pool_runners_chat_is_held_to_the_project_its_start_names_whatever_its_runner_is_paired_for() {
    let scene = Scene::new();
    scene
        .recorded
        .record("/p/two", vec![(Kind::GitHub, "github.com", "acme/other")]);
    scene.recorded.bind("/p/two", "github.com", "alice");
    // Were the pairing to name another project for the run, the start's is the one served.
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/two"));

    let guard = scene
        .routes
        .guard_pool_runner(
            &runner(),
            "chat-9",
            "job-1",
            Path::new("/p/one"),
            RunnerSandbox::On,
        )
        .unwrap()
        .unwrap();

    assert_eq!(
        carried_repos(guard.params().unwrap()),
        ["github.com/acme/app", "gitlab.com/group/proj"]
    );
}

#[test]
fn a_pool_runners_chat_on_a_runner_not_paired_or_another_key_or_without_the_sandbox_gets_no_route()
{
    use purlis_session_protocol::forge::Door;
    let scene = Scene::new();
    let one = Path::new("/p/one");
    for (peer, sandbox) in [
        (peer("runner-9", 7), RunnerSandbox::On),
        // The runner's device, with another key.
        (peer("runner-1", 8), RunnerSandbox::On),
        (runner(), RunnerSandbox::Off),
    ] {
        assert!(
            scene
                .routes
                .guard_pool_runner(&peer, "chat-9", "job-1", one, sandbox)
                .is_ok_and(|route| route.is_none()),
            "{peer:?} {sandbox:?}"
        );
        assert!(!scene.routes.is_live("job-1"));
    }
    scene.pairing.removed.store(true, Ordering::SeqCst);
    assert!(
        scene
            .routes
            .guard_pool_runner(&runner(), "chat-9", "job-1", one, RunnerSandbox::On)
            .is_ok_and(|route| route.is_none())
    );

    // A route made for the runner as its start found it serves no other key's streams.
    scene.pairing.removed.store(false, Ordering::SeqCst);
    let guard = scene
        .routes
        .guard_pool_runner(&runner(), "chat-9", "job-1", one, RunnerSandbox::On)
        .unwrap()
        .unwrap();
    guard.commit(at(4));
    assert_eq!(
        scene
            .routes
            .forwarded(&peer("runner-1", 8), "job-1", Door::Plain),
        Err(forwarded::NotServed::NotPaired)
    );
}

#[test]
fn a_pool_runners_chat_whose_projects_every_repo_is_pinned_is_refused_with_or_without_the_sandbox()
{
    let scene = Scene::pinning(&["github.com", "gitlab.com"]);
    for sandbox in [RunnerSandbox::On, RunnerSandbox::Off] {
        let refused = scene
            .routes
            .guard_pool_runner(&runner(), "chat-9", "job-1", Path::new("/p/one"), sandbox)
            .err()
            .expect("refused, not started with its tokens");
        assert_eq!(refused, RUNNER_CHAT_PINNED);
        assert!(!scene.routes.is_live("job-1"));
    }
}

#[test]
fn a_pool_runners_chat_put_back_is_owed_a_route_of_its_starts_project_and_one_still_live_is_kept() {
    let scene = Scene::new();
    let one = Path::new("/p/one");

    let owed = scene
        .routes
        .guard_pool_runner_reattached(&runner(), "chat-9", "job-1", one, RunnerSandbox::On)
        .expect("a route made for it");
    assert!(owed.params().is_none(), "its program is handed nothing");
    assert!(owed.leaves_its_program_without_a_route());
    owed.commit(at(4));
    assert!(scene.routes.is_live("job-1"));

    let kept = scene
        .routes
        .guard_pool_runner_reattached(&runner(), "chat-9", "job-1", one, RunnerSandbox::On)
        .expect("the live route");
    assert!(!kept.leaves_its_program_without_a_route());
    assert!(
        scene
            .routes
            .guard_pool_runner_reattached(&runner(), "chat-8", "job-2", one, RunnerSandbox::Off)
            .is_none()
    );
}

#[test]
fn a_runner_chat_put_back_and_owed_a_restart_has_a_route_carried_on_its_restarts_start() {
    let scene = Scene::new();
    lock(&scene.pairing.runs).insert("job-1".to_owned(), PathBuf::from("/p/one"));
    let anew = scene
        .routes
        .guard_runner_reattached(&runner(), "chat-9", "job-1", RunnerSandbox::On)
        .expect("a route for its runner");
    assert!(anew.leaves_its_program_without_a_route(), "owed a restart");
    anew.commit(at(4));

    // Its restart is a new run of the same chat on the same runner, started afresh.
    lock(&scene.pairing.runs).insert("job-2".to_owned(), PathBuf::from("/p/one"));
    let restart = scene
        .routes
        .guard_runner(&runner(), "chat-9", "job-2", RunnerSandbox::On)
        .expect("not refused")
        .expect("a route for its restart");
    let carried = forwarded::start_of(restart.params().expect("handed to its start"))
        .expect("carried on its start");

    assert!(!carried.sentinel.is_empty());
    assert!(!restart.leaves_its_program_without_a_route());
}

// ---- a Probe's route (#8288, PR 2) ----

/// The one repository a Probe's route is made for.
fn acme_app() -> (String, String) {
    ("github.com".to_owned(), "acme/app".to_owned())
}

#[test]
fn a_probes_route_serves_the_one_repository_it_names_and_no_other() {
    let scene = Scene::new();

    let guard = scene
        .routes
        .guard_probe_pool_runner(
            &runner(),
            "chat-9",
            "probe-1",
            Path::new("/p/one"),
            &acme_app(),
        )
        .expect("not refused")
        .expect("a route for the one repository");

    assert_eq!(
        carried_repos(guard.params().unwrap()),
        ["github.com/acme/app"],
        "the project records two, and the Probe's route holds one"
    );
}

#[test]
fn a_probe_naming_a_repository_the_project_does_not_record_gets_no_route() {
    let scene = Scene::new();

    let guard = scene
        .routes
        .guard_probe_pool_runner(
            &runner(),
            "chat-9",
            "probe-1",
            Path::new("/p/one"),
            &("github.com".to_owned(), "acme/other".to_owned()),
        )
        .expect("not refused");

    assert!(guard.is_none(), "it would have proved another repository");
    assert!(!scene.routes.is_live("probe-1"));
}

#[test]
fn a_probes_route_is_let_go_of_with_its_guard_and_holds_no_place_of_its_runner() {
    let scene = Scene::new();
    let probe = |run: &str| {
        scene
            .routes
            .guard_probe_pool_runner(&runner(), "chat-9", run, Path::new("/p/one"), &acme_app())
            .unwrap()
            .expect("a route")
    };

    let guard = probe("probe-1");
    assert!(scene.routes.is_live("probe-1"), "live while it is held");
    drop(guard);
    assert!(!scene.routes.is_live("probe-1"), "ended with its guard");

    // As many probes as a runner may hold routes, one after another: none is still counted.
    for at in 0..=forwarded::MOST_ROUTES_PER_RUNNER {
        let _ = probe(&format!("probe-{at}"));
    }
    assert!(probe("probe-last").params().is_some());
}

#[test]
fn a_probe_pushes_from_the_first_clone_of_its_workspace_that_a_forge_serves() {
    let scene = Scene::new();
    let workspace = Path::new("/p/one/workspaces/work");
    for (host, path, clone) in [
        ("gitlab.com", "group/proj", "/p/one/workspaces/work/zeta"),
        ("github.com", "acme/app", "/p/one/workspaces/work/alpha"),
        // Another workspace's clone, and the workspace itself, are no clone of this one.
        ("github.com", "acme/app", "/p/one/workspaces/other/aaa"),
        ("github.com", "acme/app", "/p/one/workspaces/work"),
    ] {
        scene.recorded.clone_at("/p/one", host, path, clone);
    }

    let target = scene
        .routes
        .probe_target(Path::new("/p/one"), workspace)
        .expect("a clone");

    assert_eq!(target.clone, "alpha");
    assert_eq!(target.repo, acme_app());
}

#[test]
fn a_workspace_with_no_clone_a_forge_serves_has_no_probe_target() {
    let scene = Scene::new();
    scene.recorded.clone_at(
        "/p/one",
        "github.com",
        "acme/app",
        "/p/one/workspaces/other/aaa",
    );

    assert_eq!(
        scene
            .routes
            .probe_target(Path::new("/p/one"), Path::new("/p/one/workspaces/work")),
        None
    );
}

// ---- Try it's Probe: its route is the guard of its run (#8288, PR 2) ----

use super::probe::{NotChecked, ProbeAsk, Probed};
use crate::host::{ProbeOutcome, ProbeRun};
use purlis_session_protocol::probe::Reading;

/// A scene whose workspace `/p/one/workspaces/work` has a clone `alpha` for `acme/app`.
fn a_scene_with_a_clone() -> Scene {
    let scene = Scene::new();
    scene.recorded.clone_at(
        "/p/one",
        "github.com",
        "acme/app",
        "/p/one/workspaces/work/alpha",
    );
    scene
}

fn ask() -> ProbeAsk<'static> {
    ProbeAsk {
        project: Path::new("/p/one"),
        pool: "dev-box",
        workspace: "work",
        workspace_dir: Path::new("/p/one/workspaces/work"),
        profile: "claude",
    }
}

/// Runs a Probe that ends as `ends` says, and what the scene held for it while it ran.
fn probed(scene: &Scene, ends: Result<ProbeOutcome, String>) -> (Probed, Option<ProbeRun>, bool) {
    let mut seen = None;
    let mut live_while_it_ran = false;
    let read = scene
        .routes
        .probe_a_pool_runner(Some(runner()), &ask(), |probe| {
            live_while_it_ran = scene.routes.is_live(&probe.run);
            seen = Some(probe.clone());
            ends
        });
    (read, seen, live_while_it_ran)
}

#[test]
fn a_probe_is_handed_a_route_for_the_one_repository_and_the_clone_below_its_workspace() {
    let scene = a_scene_with_a_clone();

    let (read, seen, live) = probed(&scene, Ok(ProbeOutcome::Ended(Reading::Passed)));

    let probe = seen.expect("it ran");
    assert_eq!(probe.clone, "alpha");
    assert_eq!(
        (probe.pool.as_str(), probe.workspace.as_str()),
        ("dev-box", "work")
    );
    assert_eq!(probe.profile, "claude");
    let repos: Vec<_> = probe
        .forge
        .repos
        .iter()
        .map(|repo| format!("{}/{}/{}", repo.host, repo.owner, repo.name))
        .collect();
    assert_eq!(repos, ["github.com/acme/app"], "the project records two");
    assert!(live, "its route is live while it runs");
    assert_eq!(
        read,
        Probed::Read {
            reading: Reading::Passed,
            repo: "acme/app".to_owned()
        }
    );
}

#[test]
fn a_probes_route_is_let_go_of_when_it_ends_whatever_it_reads() {
    for reading in [Reading::Passed, Reading::GhFailed, Reading::PushFailed] {
        let scene = a_scene_with_a_clone();
        let (_, seen, _) = probed(&scene, Ok(ProbeOutcome::Ended(reading)));
        assert!(
            !scene.routes.is_live(&seen.unwrap().run),
            "{reading:?}: its route outlived it"
        );
    }
    for reading in [Reading::NotSetUp, Reading::DidNotFinish] {
        let scene = a_scene_with_a_clone();
        let (read, seen, _) = probed(&scene, Ok(ProbeOutcome::Ended(reading)));
        assert_eq!(read, Probed::NotChecked(NotChecked::Reading(reading)));
        assert!(!scene.routes.is_live(&seen.unwrap().run), "{reading:?}");
    }
}

#[test]
fn a_probes_route_is_let_go_of_when_its_start_is_refused() {
    let scene = a_scene_with_a_clone();

    let (read, seen, live) = probed(&scene, Err("the runner says no".to_owned()));

    assert!(live, "its route was made before the runner was asked");
    assert_eq!(
        read,
        Probed::NotChecked(NotChecked::Refused("the runner says no".to_owned()))
    );
    assert!(!scene.routes.is_live(&seen.unwrap().run));
}

#[test]
fn a_probes_route_is_let_go_of_when_it_is_cancelled() {
    let scene = a_scene_with_a_clone();

    let (read, seen, _) = probed(&scene, Ok(ProbeOutcome::Cancelled));

    assert_eq!(read, Probed::Cancelled);
    assert!(!scene.routes.is_live(&seen.unwrap().run));
}

#[test]
fn a_probe_that_panics_still_lets_go_of_its_route() {
    let scene = a_scene_with_a_clone();
    let mut run = String::new();

    let fell = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        scene
            .routes
            .probe_a_pool_runner(Some(runner()), &ask(), |probe| {
                run = probe.run.clone();
                panic!("the link fell over");
            })
    }));

    assert!(fell.is_err());
    assert!(!scene.routes.is_live(&run));
}

#[test]
fn a_host_before_the_one_that_runs_a_probe_says_so() {
    let scene = a_scene_with_a_clone();

    let (read, seen, _) = probed(&scene, Ok(ProbeOutcome::HostBefore));

    assert_eq!(read, Probed::NotChecked(NotChecked::HostBefore));
    assert!(!scene.routes.is_live(&seen.unwrap().run));
}

#[test]
fn a_pool_still_on_a_token_connection_is_never_probed() {
    let scene = a_scene_with_a_clone();
    let mut ran = false;

    // Not paired with this desktop: its runner has no route to this one.
    let unpaired = scene.routes.probe_a_pool_runner(None, &ask(), |_| {
        ran = true;
        Ok(ProbeOutcome::Ended(Reading::Passed))
    });
    // Paired, with a repository the project does not record a route for.
    scene.recorded.record("/p/one", Vec::new());
    let routeless = scene
        .routes
        .probe_a_pool_runner(Some(runner()), &ask(), |_| {
            ran = true;
            Ok(ProbeOutcome::Ended(Reading::Passed))
        });

    assert_eq!(unpaired, Probed::NotChecked(NotChecked::TokenConnection));
    assert_eq!(routeless, Probed::NotChecked(NotChecked::NoRoute));
    assert!(
        !ran,
        "a Probe on the token connection would prove the token"
    );
}

#[test]
fn a_workspace_with_no_clone_a_forge_serves_is_never_probed() {
    let scene = Scene::new();
    let mut ran = false;

    let read = scene
        .routes
        .probe_a_pool_runner(Some(runner()), &ask(), |_| {
            ran = true;
            Ok(ProbeOutcome::Ended(Reading::Passed))
        });

    assert_eq!(read, Probed::NotChecked(NotChecked::NoClone));
    assert!(!ran);
}

/// **A pool on a token connection says so before it says its workspace has no clone** (#8288,
/// N5): the person cannot mend the second until the first is paired.
#[test]
fn a_pool_on_a_token_connection_says_so_before_a_missing_clone() {
    let scene = Scene::new();
    let mut ran = false;

    let read = scene.routes.probe_a_pool_runner(None, &ask(), |_| {
        ran = true;
        Ok(ProbeOutcome::Ended(Reading::Passed))
    });

    assert_eq!(read, Probed::NotChecked(NotChecked::TokenConnection));
    assert!(!ran);
}

/// A closed chat `closed` and an open chat `open`, as the project at `root` records them.
fn chats_recorded(root: &Path, closed: &[&str], open: &str) {
    purlis_core::reopen::write(
        root,
        &purlis_core::reopen::Record {
            chats: vec![purlis_core::reopen::Chat {
                program: "claude".into(),
                identity: purlis_core::reopen::Identity {
                    id: Some(open.into()),
                    ..Default::default()
                },
                ..Default::default()
            }],
            ..Default::default()
        },
    )
    .expect("the record of open chats is written");
    for (number, id) in (1..).zip(closed) {
        purlis_core::chatrecords::keep(
            root,
            &purlis_core::chatrecords::ChatRecord {
                number,
                id: (*id).to_owned(),
                title: "Closed".into(),
                started: "2026-12-01T10:00:00Z".into(),
                ended: "2026-12-01T11:00:00Z".into(),
                started_by: purlis_core::chatrecords::StartedBy::Person,
                place: "project root".into(),
                earlier: Vec::new(),
                chat: None,
            },
        )
        .expect("its close is kept");
    }
}

#[test]
fn an_ended_chat_is_one_closed_for_good_and_open_nowhere() {
    const CLOSED: &str = "01JA0AAAAA0000000000000001";
    const REOPENED: &str = "01JA0AAAAA0000000000000002";
    const HELD: &str = "01JA0AAAAA0000000000000003";
    // A chat in no record is not named: nothing says it ended.
    let project = tempfile::tempdir().expect("a temp dir");
    chats_recorded(project.path(), &[CLOSED, REOPENED, HELD], REOPENED);

    let ended = ended_chats(project.path(), &HashSet::from([HELD.to_owned()]));

    assert_eq!(ended, BTreeSet::from([CLOSED.to_owned()]));
}

#[test]
fn a_sweep_counts_a_chat_with_a_live_route_as_not_ended() {
    const CLOSED: &str = "01JA0AAAAA0000000000000001";
    const ROUTED: &str = "01JA0AAAAA0000000000000004";
    let scene = Scene::new();
    let project = tempfile::tempdir().expect("a temp dir");
    let root = project.path();
    let named = root.to_str().expect("a plain path");
    chats_recorded(root, &[CLOSED, ROUTED], "01JA0AAAAA0000000000000002");
    scene
        .recorded
        .record(named, vec![(Kind::GitHub, "github.com", "acme/app")]);
    scene.start(ROUTED, "run-1", named);

    scene.routes.free_ended_names(root, &HashSet::new);

    assert_eq!(
        lock(&scene.recorded.ended).clone(),
        vec![BTreeSet::from([CLOSED.to_owned()])]
    );
}

#[test]
fn no_chat_has_ended_where_a_record_of_chats_does_not_read() {
    const CLOSED: &str = "01JA0AAAAA0000000000000001";
    const OPEN: &str = "01JA0AAAAA0000000000000002";
    for broken in [
        purlis_core::reopen::path as fn(&Path) -> PathBuf,
        purlis_core::chatrecords::path,
    ] {
        let project = tempfile::tempdir().expect("a temp dir");
        chats_recorded(project.path(), &[CLOSED], OPEN);
        std::fs::write(broken(project.path()), "not json").expect("broken");
        assert!(ended_chats(project.path(), &HashSet::new()).is_empty());
    }
}

// ---- the retarget refusal, through the app's glue (#9463) ----

/// **The plane's merge holds, as the route reaches them**: `AppHeldSinks::merge_waits` asks
/// `forgewiring::merge_waits_in` of the window's `Planes`, which the app holds in its state.
/// Here the same function is asked of a `Planes` the test holds; only the tauri state that
/// hands it over stands in.
struct PlanesMergeWaits(crate::planes::Planes);

impl HeldSinks for PlanesMergeWaits {
    fn sink(&self, _: &Path, _: Arc<dyn SessionOfRun>) -> Option<Box<dyn HeldSink>> {
        None
    }
    fn push_gate(
        &self,
        _: &Path,
        _: Arc<dyn SessionOfRun>,
        _: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>> {
        None
    }
    fn merge_waits(
        &self,
        project: &Path,
        host: &str,
        port: u16,
        repo: &str,
        number: u64,
    ) -> Option<purlis_core::forge::proxy::MergeWaits> {
        crate::forgewiring::merge_waits_in(&self.0, project, host, port, repo, number)
    }
    fn open_chats(&self, _: &Path) -> Option<Vec<purlis_core::reopen::Chat>> {
        None
    }
}

/// **Journey: a chat's retarget of a request a merge ask waits on** (#9444, #9463), driven
/// through the app's glue rather than a stub closure: a chat's route, started by
/// `ForgeRoutes::start` as every chat's is, carries `PATCH pulls/7 {"base": …}` to the proxy;
/// the proxy asks its `HeldSinks`, which asks the open project's own merge holds in `Planes`.
/// With an ask waiting on `acme/app`'s 7, the retarget is refused; once the ask has gone, the
/// route asks the forge whether the person queued the request meanwhile (#9548): the same
/// retarget is carried while the forge says it is open, and refused once it says it is queued.
#[test]
fn a_chats_retarget_is_refused_through_the_route_and_the_planes_merge_holds() {
    use purlis_core::mergehold::{Facts, MergeKey, Ruleset};
    let plane = tempfile::tempdir().expect("a plane");
    let root = plane.path().canonicalize().expect("a real path");
    let project = root.to_str().expect("a plain path").to_owned();
    let planes = crate::planes::Planes::telling(
        std::sync::Arc::new(|_| {}),
        crate::Shipped::default(),
        None,
    );
    let id = planes.open(&root);
    let held = planes.held(&id).expect("the project is open");
    let scene = Scene::with_held(Arc::new(PlanesMergeWaits(planes)));
    scene
        .recorded
        .record(&project, vec![(Kind::GitHub, "github.com", "acme/app")]);
    scene.recorded.bind(&project, "github.com", "alice");
    let params = scene.start("chat-1", "run-1", &project);

    let retarget = || {
        send_raw(
            &scene,
            "run-1",
            &params.sentinel,
            ("PATCH", "api.github.com", "/repos/acme/app/pulls/7"),
            "application/json",
            br#"{"base":"nightly"}"#,
        )
    };
    assert!(
        matches!(retarget(), Outcome::Forward(_)),
        "no ask waits: the retarget is carried"
    );

    let key = MergeKey {
        repo: "acme/app".try_into().expect("a repo"),
        number: 7,
        head: "0123456789abcdef0123456789abcdef01234567"
            .try_into()
            .expect("a head"),
        base: "main".try_into().expect("a base"),
    };
    let facts = Facts {
        title: "Add the parser".to_owned(),
        author: "octo".to_owned(),
        checks: purlis_core::forge::checks::Checks {
            total: Some(1),
            ci: purlis_core::forge::checks::Ci::Passed,
            why: None,
            failed: Vec::new(),
            each: Vec::new(),
        },
        ruleset: Ruleset::Protects,
        gaps: String::new(),
        approved_by: None,
        squash: false,
        read_at: 40,
        required: purlis_core::forge::checks::Required::Unnamed,
        reviews_read: true,
        skips_checks: None,
    };
    held.merge_holds().raised_for_a_test(
        4,
        key.clone(),
        facts,
        purlis_core::forge::pr::Repo {
            forge: purlis_core::forge::Forge {
                kind: purlis_core::forge::Kind::GitHub,
                host: "github.com".to_owned(),
            },
            path: "acme/app".to_owned(),
        },
    );
    assert!(
        matches!(retarget(), Outcome::Refused(Refusal::RetargetWhileAsked)),
        "an ask waits on it: the retarget is refused"
    );

    held.merge_holds().forget(4);
    held.merge_holds()
        .forge_says_for_a_test(Some(purlis_core::forge::pr::Landing::Open));
    assert!(
        matches!(retarget(), Outcome::Forward(_)),
        "the ask is gone and the request open: the retarget is carried again"
    );
    held.merge_holds()
        .forge_says_for_a_test(Some(purlis_core::forge::pr::Landing::Queued));
    assert!(
        matches!(retarget(), Outcome::Refused(Refusal::RetargetWhileQueued)),
        "the person queued it on the forge since: the retarget is refused at once"
    );
}
