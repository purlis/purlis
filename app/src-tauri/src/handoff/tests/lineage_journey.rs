// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge-lineage journeys' harness** (#10642), and the smoke journeys that prove it: a
//! steward dispatches a task, the task pushes its branch and opens a pull request on the fake
//! forge, and the steward's pinned merge of it goes through the forge route's listener. The
//! harness then reads what was decided, what waits in Asks and which Updates the app kept. A
//! journey about who may merge whose work ([`Lineage`]) is written here, on these steps.
//!
//! The project, its chats, its dispatch records, its branch folders, its Asks and the forge
//! route are the app's own: a chat's route is the one its start makes, the task's push is
//! `purlis worktree push` as the app runs it, and the record of who pushed what is the app's.
//!
//! **What stands in, and where what it skips is tested instead:**
//!
//! | Stood in | Skipped | Covered by |
//! |---|---|---|
//! | The fake forge (`crates/fake-forge`) as the listener's upstream | `StrictUpstream`'s TLS to github.com | the forge-live nightly |
//! | The programs: [`Pretend`] starts none, and the test acts for each chat | a harness, its hooks and its sandbox | `behaviour` |
//! | A chat's `gh`: [`Lineage::sends`] hands its request to the listener's own `serve_plain`, on the test's thread, so a decision's per-thread test settings hold there | the run's unix socket, and the listener's framing | `crates/purlis-core/tests/it/a_chats_forge_listener_reads_one_request_and_never_hands_the_chat_a_credential.rs` |
//! | The merge stance's mode ([`merges_in`]), its log line written as the app writes it | `[policy] guards.merge` read from the project | `crates/purlis-core/src/forge/mergestance.rs`'s tests; [`merges_as_the_app_does`] is the app's own stance |
//! | The policy the person accepted ([`Lineage::under_a_policy_of`]), under the app's own stance: what the app answers a process that is not it | the committed file and the sealed acceptance | `crates/purlis-core/src/forge/mergestance.rs`'s tests |
//! | A GitLab chat's `glab`: its request is handed to its run's own proxy, which decides it | the listener's TLS door, the only one that serves GitLab | `crates/purlis-core/tests/it/a_chats_forge_listener_serves_the_real_gh_glab_and_git.rs` |
//! | `Recorded::repos` and the sign-in (`forgeroute::stand_in`), and the forge as the person (`forgewiring::over_a_fake`) | the keyring, the confirmed clones, the sweep that frees ended chats' branch names, and the person's reads of the forge | the rows of `forgewiring/journey_j4.rs` |
//! | The window's `Planes`, held by the test (`forgewiring::over_a_fake`) | `AppHeldSinks`' lookup of them in the `tauri::AppHandle` | none apart |
//! | The forge's own branch rules: none (`Seams::protection`'s stub) | `RunProtection`'s read | `crates/purlis-core/src/forge/runprotection.rs`'s tests |
//! | An ask's reads of the request's reviews and the repository's rulesets, and on GitLab of its protected tags: not served by the fake | those facts on the ask | `crates/purlis-core/tests/it/a_merge_ask_knows_who_looked_at_its_head_and_who_pushed_it.rs`, `crates/purlis-core/src/mergehold/tests.rs` |
//! | The Updates' keeper: a list ([`Updates`]), where the app's is `dispatched::keep_update` | this machine's Inbox store | `crates/purlis-core/src/inboxupdates.rs`'s tests |
//! | A restart ([`Lineage::restarts`]): the window's half, on the one set of routes this process has | the new process's own routes | `forgeroute::tests` |
//!
//! **Once a process**: the routes are the process's ([`install_for_a_test`]), so a test makes one
//! [`Lineage`], and nextest runs each test in a process of its own.
//!
//! A journey about a task that is waiting already starts from
//! `purlis_core::dispatchrecord::waiting_fixture::waiting_task_fixture`, over the project's root.
//!
//! It binds a loopback port for the task's push and makes its sockets under `/tmp`, so a sandbox
//! that allows neither fails it at its setup.

use std::io::{Cursor, Read, Write};
use std::os::unix::fs::PermissionsExt as _;

use fake_forge::FakeForge;
use purlis_core::enforcement::{self, Family, Logged, Mode, RULE_MERGE_HOLD};
use purlis_core::forge::mergestance::{ChatFloors, MergeStance, PolicyMergeStance};
use purlis_core::forge::proxy::listener::{
    Upstream, UpstreamError, UpstreamRequest, UpstreamResponse, serve_plain,
};
use purlis_core::hookwire::{GitAsk, GitWork};
use purlis_core::inboxupdates::{Kind, Update};
use purlis_core::reopen::Choice;
use serde_json::{Value, json};

use super::*;
use crate::forgeroute::prod::CoreListenerKeeping;
use crate::forgeroute::stand_in::{FailsComments, OnTheFake, seams_of_a_project};
use crate::forgeroute::{ChatSession, ForgeRoutes, MergesOf, install_for_a_test};
use crate::forgewiring::over_a_fake::{Folders, OverAFake};
use crate::mergeholds::journey::OverTheFake;

/// A merge carried without the person always gets its ending (#10664).
mod completion;
/// An ended task's branch, given to another task (#10674).
mod giving;
/// Journeys L1 to L4, and the base another chat holds on GitLab (#10665, #10671).
mod landing;

/// The Updates the app kept, oldest first.
type Updates = Arc<Mutex<Vec<Update>>>;

/// The project's clone of the fake's repository, in workspace `alpha`.
const CLONE: &str = "app";

/// Whether `asked` is what raising a merge's ask reads of the forge that the fake does not serve:
/// the request's reviews and the repository's rulesets, and on GitLab the project's protected tags,
/// facts the ask then shows as not read.
fn an_ask_reads(asked: &str) -> bool {
    asked.strip_prefix("GET ").is_some_and(|read| {
        read.ends_with("/reviews")
            || read.ends_with("/repos/acme/app/rulesets")
            || read.ends_with("/projects/group%2Fproj/protected_tags")
    })
}

/// What a test does as a request comes to the forge, with whether the forge then answers it.
type Midway = Box<dyn FnOnce() -> Answers + Send>;

/// How the forge meets a request a test stood in the way of ([`OnItsWay`]).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Answers {
    /// It does what it was asked, and says so.
    Yes,
    /// It does what it was asked, and its answer never comes.
    Lost,
    /// It refuses the request.
    No,
}

/// **The fake as the listener's upstream, met by a test on the way** (#11202): what the test does while
/// the next enqueue is between purlis and the forge.
struct OnItsWay {
    fake: Arc<FakeForge>,
    midway: Mutex<Option<Midway>>,
}

impl Upstream for OnItsWay {
    fn send(&self, request: UpstreamRequest) -> Result<UpstreamResponse, UpstreamError> {
        let enqueues = String::from_utf8_lossy(&request.body).contains("enqueuePullRequest");
        let midway = enqueues
            .then(|| self.midway.lock().unwrap().take())
            .flatten();
        match midway.map(|does| does()) {
            None | Some(Answers::Yes) => self.fake.send(request),
            Some(Answers::Lost) => {
                self.fake.send(request)?;
                Err(UpstreamError("the connection was reset".to_owned()))
            }
            Some(Answers::No) => Ok(UpstreamResponse {
                status: 422,
                headers: Vec::new(),
                body: Box::new(Cursor::new(br#"{"message":"Not now"}"#.to_vec())),
            }),
        }
    }
}

/// How merges run: as `mode`, whatever the project's policy says, each one carried written to the
/// chat's enforcement log as the app writes it.
fn merges_in(mode: Mode) -> MergesOf {
    Arc::new(move |project: &Path, floors: ChatFloors| {
        Arc::new(PolicyMergeStance::reading_into(
            project,
            &floors,
            move || mode,
        )) as Arc<dyn MergeStance>
    })
}

/// **The policy the app answered this process, while it is held**: a test's process is not the app,
/// and answers nothing itself. For the whole process, since a dispatch that cuts a branch folder
/// reads what its task inherits on a thread of its own.
struct Answered;

impl Answered {
    /// The policy of a project whose accepted `[policy]` says `guards.merge` is `mode`.
    fn merges(mode: Mode) -> Self {
        let text = format!("[policy]\nguards.merge = \"{}\"\n", mode.word());
        enforcement::answered_by_the_app(Some(enforcement::Resolved::of(
            &enforcement::Settings::from_text(Some(&text)),
            &purlis_core::sandbox::policy::Locks::none(),
        )));
        Self
    }
}

impl Drop for Answered {
    fn drop(&mut self) {
        enforcement::answered_by_the_app(None);
    }
}

/// How merges run in the app: as the project's accepted policy and the chat's chain say.
fn merges_as_the_app_does() -> MergesOf {
    Arc::new(|project: &Path, floors: ChatFloors| {
        Arc::new(PolicyMergeStance::for_chat(project, floors)) as Arc<dyn MergeStance>
    })
}

/// A pull request a task opened.
struct Opened {
    number: u64,
    branch: String,
    /// Its head as opened: the commit a merge is pinned to.
    head: String,
}

/// One request, in memory: what the chat's `gh` sent, and what it was answered.
struct InMemory {
    sent: Cursor<Vec<u8>>,
    answered: Vec<u8>,
}

impl Read for InMemory {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.sent.read(buf)
    }
}

impl Write for InMemory {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.answered.write(buf)
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// The status and the JSON body of an answer as the listener framed it: by length, or chunked.
fn read_answer(raw: &[u8]) -> (u16, Value) {
    let split = raw
        .windows(4)
        .position(|four| four == b"\r\n\r\n")
        .unwrap_or_else(|| panic!("no answer in {:?}", String::from_utf8_lossy(raw)));
    let head = String::from_utf8_lossy(&raw[..split]).to_ascii_lowercase();
    let status = head
        .split(' ')
        .nth(1)
        .and_then(|code| code.parse().ok())
        .expect("a status");
    let mut rest = &raw[split + 4..];
    let mut body = Vec::new();
    if head.contains("transfer-encoding: chunked") {
        loop {
            let end = rest
                .windows(2)
                .position(|two| two == b"\r\n")
                .expect("a chunk's size");
            let size = std::str::from_utf8(&rest[..end]).expect("a chunk's size");
            let size = usize::from_str_radix(size, 16).expect("a chunk's size");
            if size == 0 {
                break;
            }
            body.extend_from_slice(&rest[end + 2..end + 2 + size]);
            rest = &rest[end + 2 + size + 2..];
        }
    } else {
        body.extend_from_slice(rest);
    }
    (status, serde_json::from_slice(&body).unwrap_or(Value::Null))
}

/// The window on `host`, which keeps its Updates in `updates` and its queued merges in `queued`.
fn a_window(host: &Pretend, updates: &Updates, queued: &Path) -> Arc<Planes> {
    let updates = Arc::clone(updates);
    Arc::new(
        planes_on(host)
            .keeping_queued_merges(Some(purlis_core::mergequeued::Store::at(queued)))
            .telling_question_updates(Arc::new(move |_, update| {
                updates.lock().unwrap().push(update);
                true
            }))
            .asking_whether_updates_are_kept(Arc::new(|_| true)),
    )
}

/// **The journeys' world**: a project in the window, its clone of the fake's repository, the
/// forge route in front of the fake, and a steward chat standing in the clone.
struct Lineage {
    /// The project's repository on the fake: `acme/app`, but where a journey is GitLab's.
    at: OnTheFake,
    _policy: Option<Answered>,
    host: Pretend,
    held: Arc<Held>,
    planes: Arc<Planes>,
    id: PlaneId,
    steward: u32,
    fake: Arc<FakeForge>,
    /// The forge as anyone but a chat asks it.
    over: Arc<OverTheFake>,
    routes: &'static ForgeRoutes,
    listener: Arc<CoreListenerKeeping>,
    /// The forge as the listener reaches it.
    on_its_way: Arc<OnItsWay>,
    sinks: Arc<OverAFake>,
    updates: Updates,
    /// How many of the next comments purlis posts the forge fails to take.
    comments_fail: Arc<FailsComments>,
    /// The project, and the folders outside it: let go of last.
    plane: Plane,
    dir: tempfile::TempDir,
}

impl Lineage {
    /// A steward chat in the project, whose chats' merges run as `merges` says.
    fn new(merges: MergesOf) -> Self {
        Self::on(OnTheFake::GITHUB, merges, None)
    }

    /// [`Self::new`] under the app's own stance, in a project whose repository is `at` on the fake
    /// and whose accepted policy says `guards.merge` is `mode`.
    fn under_a_policy_of(at: OnTheFake, mode: Mode) -> Self {
        Self::on(at, merges_as_the_app_does(), Some(mode))
    }

    /// [`Self::new`], of a project whose repository is `at` on the fake, its policy's
    /// `guards.merge` as `accepted` says, where it says.
    fn on(at: OnTheFake, merges: MergesOf, accepted: Option<Mode>) -> Self {
        // A short path: the runs' unix sockets are made in it.
        let dir = tempfile::Builder::new()
            .prefix("ml")
            .tempdir_in("/tmp")
            .expect("a folder in /tmp, for a unix socket path short enough");
        let owned = std::fs::Permissions::from_mode(0o700);
        let folder = |name: &str| {
            let at = dir.path().join(name);
            std::fs::create_dir(&at).expect("a folder");
            std::fs::set_permissions(&at, owned.clone()).expect("this user's alone");
            at
        };
        let (config, quarantines, caches) =
            (folder("config"), folder("quarantines"), folder("caches"));
        let forge = std::fs::canonicalize(folder("forge")).expect("the forge's folder");
        let fake = FakeForge::new(&forge);
        let over = Arc::new(OverTheFake(Arc::clone(&fake)));

        // The chat's credential helper, as its git runs it: it answers the run's stand-in.
        let helper = dir.path().join("helper.sh");
        std::fs::write(
            &helper,
            format!(
                "#!/bin/sh\ncat >/dev/null\necho username=x-access-token\necho \"password=${}\"\n",
                purlis_core::forge::gitcredential::SENTINEL_ENV
            ),
        )
        .expect("the helper");
        std::fs::set_permissions(&helper, owned.clone()).expect("a program");

        let plane = a_plane_with_personas();
        let host = Pretend::default();
        let updates = Updates::default();
        let planes = a_window(&host, &updates, &dir.path().join("queued"));
        let id = planes.open(&plane.root);
        let held = planes.held(&id).expect("held");
        let clone = a_clone_of_the_fakes(&fake, at, held.root());

        let sinks = Arc::new(OverAFake::new(
            &fake,
            (&clone, at),
            Folders {
                config: config.clone(),
                quarantines,
                caches,
            },
        ));
        sinks.window_is(&planes);
        let on_its_way = Arc::new(OnItsWay {
            fake: Arc::clone(&fake),
            midway: Mutex::new(None),
        });
        let listener = Arc::new(CoreListenerKeeping::to(Arc::clone(&on_its_way) as Arc<_>));
        let comments_fail = Arc::new(FailsComments::default());
        let routes = install_for_a_test(
            dir.path().join("route"),
            helper,
            seams_of_a_project(
                &fake,
                Arc::clone(&listener),
                (&clone, at),
                &config,
                Arc::clone(&sinks) as Arc<_>,
                merges,
                Arc::clone(&comments_fail),
            ),
        );
        // Only once this process has its routes, which a second `Lineage` in it is refused.
        let policy = accepted.map(Answered::merges);
        held.merge_holds()
            .forge_over_for_a_test(Arc::clone(&over) as Arc<_>);
        held.merge_holds().records_in_for_a_test(&config);
        let steward = a_chat_as(&held, &plane.root, Some("steward"), &clone);
        Self {
            at,
            _policy: policy,
            host,
            held,
            planes,
            id,
            steward,
            fake,
            over,
            routes,
            listener,
            on_its_way,
            sinks,
            updates,
            comments_fail,
            plane,
            dir,
        }
    }

    /// The steward dispatches a task named `name` on a branch of its own, and it is at work.
    fn dispatches(&self, name: &str) -> u32 {
        self.dispatches_from(self.steward, name)
    }

    /// [`Self::dispatches`], by chat `asking`.
    fn dispatches_from(&self, asking: u32, name: &str) -> u32 {
        let (said, _) = dispatch_in(
            &self.held,
            &self.id,
            &Tickets::default(),
            asking,
            (None, name),
            &format!("worktree:{CLONE}"),
        );
        let Answer::Dispatched { chat, .. } = said else {
            panic!("dispatched, not {said:?}")
        };
        works(&self.held, chat);
        chat
    }

    /// Task `task` commits `file` in its folder, pushes its branch as `purlis worktree push` does,
    /// and opens a pull request for it into `main`.
    fn opens_a_request(&self, task: u32, file: &str) -> Opened {
        let (branch, head) = self.pushes(task, file);
        self.requests(task, branch, head, file)
    }

    /// Task `task` commits `file` in its folder and pushes its branch: the branch, and its head.
    fn pushes(&self, task: u32, file: &str) -> (String, String) {
        let (branch, head, pushed) = self.asks_to_push(task, file);
        assert!(
            matches!(pushed, Answer::Said { code: 0, .. }),
            "the task's push: {pushed:?}"
        );
        assert_eq!(self.fake.tip(&branch).as_deref(), Some(head.as_str()));
        (branch, head)
    }

    /// [`Self::pushes`], whatever it is answered: the branch, the commit and the answer.
    fn asks_to_push(&self, task: u32, file: &str) -> (String, String, Answer) {
        let (branch, head, ask) = self.commits(task, file);
        let pushed = crate::gitbroker::answer(&self.held, &ask);
        (branch, head, pushed)
    }

    /// Task `task` commits `file` in its folder: its branch, the commit, and its ask to push it.
    fn commits(&self, task: u32, file: &str) -> (String, String, GitAsk) {
        let folder = self
            .held
            .chats()
            .recorded_chat(task)
            .and_then(|chat| chat.cwd)
            .expect("the task stands in its folder");
        std::fs::write(folder.join(file), "its work\n").expect("its work");
        git(&folder, &["add", file]);
        git(&folder, &["commit", "-q", "-m", "its work"]);
        let head = git(&folder, &["rev-parse", "HEAD"]);

        let tree = the_worktree(&self.held, task);
        let branch = tree.branch.expect("its branch");
        let ask = GitAsk {
            chat: task,
            workspace: "alpha".to_owned(),
            work: GitWork::WorktreePush {
                repo: tree.repo,
                piece: tree.piece,
                lease: false,
            },
            alive: false,
        };
        (branch, head, ask)
    }

    /// Chat `chat` opens a pull request titled `title` for `branch`, at `head`, into `main`.
    fn requests(&self, chat: u32, branch: String, head: String, title: &str) -> Opened {
        let (status, said) = self.sends(
            chat,
            "POST",
            "/repos/acme/app/pulls",
            Some(&json!({"head": branch, "base": "main", "title": title})),
        );
        assert_eq!(status, 201, "the chat's pull request: {said}");
        let number = said["number"].as_u64().expect("its number");
        // The forge works out whether it merges after the first read of it, as GitHub does.
        let url = format!("https://api.github.com/repos/acme/app/pulls/{number}");
        self.over.ask("GET", &url, None);
        self.fake.clock().advance(std::time::Duration::from_secs(1));
        self.over.ask("GET", &url, None);
        Opened {
            number,
            branch,
            head,
        }
    }

    /// Chat `chat` asks for the merge of `request`, pinned to its head: what it is answered.
    fn merges(&self, chat: u32, request: &Opened) -> (u16, Value) {
        self.sends(
            chat,
            "PUT",
            &format!("/repos/acme/app/pulls/{}/merge", request.number),
            Some(&json!({"sha": request.head, "merge_method": "merge"})),
        )
    }

    /// **One request of chat `chat`'s `gh`, through its own run's listener**, on this thread:
    /// the status and the body it is answered with. The forge must never see the run's stand-in.
    fn sends(&self, chat: u32, method: &str, path: &str, body: Option<&Value>) -> (u16, Value) {
        let (run, sentinel) = self.route_of(chat);
        self.fake.must_not_see(&sentinel);
        let wiring = self.listener.wiring(&run).expect("the run's listener");
        let body = body.map(Value::to_string).unwrap_or_default();
        let mut line = InMemory {
            sent: Cursor::new(
                format!(
                    "{method} {path} HTTP/1.1\r\nHost: api.github.com\r\n\
                     Authorization: token {sentinel}\r\nContent-Type: application/json\r\n\
                     Content-Length: {}\r\n\r\n{body}",
                    body.len()
                )
                .into_bytes(),
            ),
            answered: Vec::new(),
        };
        serve_plain(&wiring, &mut line);
        read_answer(&line.answered)
    }

    /// Chat `chat`'s run now, and the stand-in its route takes.
    fn route_of(&self, chat: u32) -> (String, String) {
        self.routes
            .run_and_sentinel(&ChatSession::new(self.held.root(), chat))
            .unwrap_or_else(|| panic!("chat {chat} has no forge route"))
    }

    /// Chat `chat`'s lasting id, which its enforcement log is named by.
    fn lasting(&self, chat: u32) -> String {
        self.held.chats().id_of(chat).expect("its lasting id")
    }

    /// The merges of chat `chat` carried without the person, as its enforcement log has them.
    fn let_through(&self, chat: u32) -> Vec<Logged> {
        enforcement::read_log(self.held.root(), &self.lasting(chat))
    }

    /// What became of the merges of chat `chat`, as the ending lines of its log say it.
    fn endings(&self, chat: u32) -> Vec<String> {
        let log = enforcement::log_file(self.held.root(), &self.lasting(chat)).expect("a log");
        let text = std::fs::read_to_string(log).unwrap_or_default();
        text.lines()
            .filter_map(|line| serde_json::from_str::<Logged>(line).ok()?.ending)
            .collect()
    }

    /// Chat `chat` asks for a place in the merge queue for `request`, pinned to `head`.
    fn enqueues(&self, chat: u32, request: &Opened, head: &str) -> (u16, Value) {
        let read = format!("/repos/acme/app/pulls/{}", request.number);
        let (_, said) = self.sends(chat, "GET", &read, None);
        let query = format!(
            "mutation{{enqueuePullRequest(input:{{pullRequestId:{},expectedHeadOid:\"{head}\"}}){{\
             mergeQueueEntry{{position}}}}}}",
            said["node_id"]
        );
        self.sends(chat, "POST", "/graphql", Some(&json!({ "query": query })))
    }

    /// The Updates kept so far.
    fn updates(&self) -> Vec<Update> {
        self.updates.lock().unwrap().clone()
    }

    /// Whether `request` is merged: `main` on the forge holds its head.
    fn is_merged(&self, request: &Opened) -> bool {
        let url = format!(
            "https://api.github.com/repos/acme/app/pulls/{}",
            request.number
        );
        let (status, said) = self.over.ask("GET", &url, None);
        assert_eq!(status, 200, "{said}");
        let read: Value = serde_json::from_str(&said).expect("a pull request");
        read["merged"].as_bool().expect("whether it is merged")
    }

    /// No Update is kept, though one that was on its way has had the time to come.
    fn keeps_no_update(&self) {
        let until = Instant::now() + std::time::Duration::from_secs(1);
        let kept = eventually(|| {
            Some(self.updates()).filter(|kept| !kept.is_empty() || Instant::now() >= until)
        });
        assert_eq!(kept, Some(Vec::new()));
    }

    /// The forge answered everything it was asked, and saw no run's stand-in.
    fn the_forge_was_asked_only_what_it_knows(&self) {
        assert_eq!(self.fake.unknown(), Vec::<String>::new());
        assert_eq!(self.fake.saw_what_it_must_not(), Vec::<String>::new());
    }

    /// [`Self::the_forge_was_asked_only_what_it_knows`], where a merge was asked of the person: but
    /// for [`an_ask_reads`].
    fn the_forge_was_asked_only_what_it_knows_and_an_ask_reads(&self) {
        let mut unknown = self.fake.unknown();
        unknown.retain(|asked| !an_ask_reads(asked));
        assert_eq!(unknown, Vec::<String>::new());
        assert_eq!(self.fake.saw_what_it_must_not(), Vec::<String>::new());
    }

    /// **The app quits and is launched again**: its chats end, the next window opens the project
    /// and puts each back under the number it had, on a run and a route of its own.
    fn restarts(self) -> Self {
        self.restarts_from(|_| ())
    }

    /// [`Self::restarts`], from the record of open chats as `left` changes what the quit wrote.
    fn restarts_from(self, left: impl FnOnce(&mut purlis_core::reopen::Record)) -> Self {
        let over = Arc::clone(&self.over) as Arc<_>;
        self.restarts_with(over, left, |_| ())
    }

    /// [`Self::restarts`], the next launch asking the forge through `over`.
    fn restarts_asking(self, over: Arc<dyn purlis_core::forge::transport::Transport>) -> Self {
        self.restarts_with(over, |_| (), |_| ())
    }

    /// [`Self::restarts_from`] and [`Self::restarts_asking`] at once, `before` done to the project
    /// before its chats are put back.
    fn restarts_with(
        self,
        over: Arc<dyn purlis_core::forge::transport::Transport>,
        left: impl FnOnce(&mut purlis_core::reopen::Record),
        before: impl FnOnce(&Held),
    ) -> Self {
        let mut at_quit = across_restart::quits(&self.held);
        left(&mut at_quit);
        self.held.chats().end_all();
        let host = Pretend::default();
        let planes = a_window(&host, &self.updates, &self.dir.path().join("queued"));
        self.sinks.window_is(&planes);
        let quit = (self.host, self.planes, self.held);
        bounded("the app that quit, closing its project", move || drop(quit));
        let id = planes.open(&self.plane.root);
        let held = planes.held(&id).expect("held");
        // Before its chats are put back, since the launch reads the forge once they are.
        held.merge_holds().forge_over_for_a_test(over);
        held.merge_holds()
            .records_in_for_a_test(&self.dir.path().join("config"));
        before(&held);
        held.reopen(across_restart::A_SIZE, Ok(at_quit), Choice::ReopenAll);
        Self {
            host,
            held,
            planes,
            id,
            ..self
        }
    }
}

/// The project at `root`'s clone of `fake`'s repository `at`, in workspace `alpha` and its
/// inventory: the fake's history, with `origin` at the address the route serves.
fn a_clone_of_the_fakes(fake: &FakeForge, at: OnTheFake, root: &Path) -> PathBuf {
    let url = format!("https://{}/{}", at.host, at.path);
    let clone = root.join("workspaces").join("alpha").join(CLONE);
    std::fs::create_dir_all(&clone).expect("the clone's folder");
    git(&clone, &["init", "-q", "-b", "main"]);
    git(&clone, &["config", "commit.gpgsign", "false"]);
    git(&clone, &["remote", "add", "origin", &format!("{url}.git")]);
    let bare = fake.bare().display().to_string();
    git(
        &clone,
        &["fetch", "-q", &bare, "+refs/heads/*:refs/remotes/origin/*"],
    );
    git(&clone, &["reset", "-q", "--hard", "origin/main"]);

    let inventory = purlis_core::inventory::path(root);
    std::fs::create_dir_all(inventory.parent().expect("its folder")).expect("its folder");
    let forge = match at.kind {
        purlis_core::forge::Kind::GitHub => "github",
        purlis_core::forge::Kind::GitLab => "gitlab",
    };
    let row = json!({"path_with_namespace": at.path, "forge": forge, "web_url": url});
    std::fs::write(inventory, json!({"repos": [row]}).to_string()).expect("the inventory");
    clone
}

#[test]
fn a_stewards_pinned_merge_of_its_running_tasks_request_is_carried_and_logged() {
    let world = Lineage::new(merges_in(Mode::Log));
    // The merge deletes the head, so only the task's own steward may have it carried (#9745).
    world.fake.set_delete_branch_on_merge(true);
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");

    let (status, said) = world.merges(world.steward, &request);

    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&request));
    assert_eq!(world.fake.tip(&request.branch), None, "its branch went too");
    let logged = world.let_through(world.steward);
    assert_eq!(logged.len(), 1, "{logged:?}");
    assert_eq!(logged[0].rule, RULE_MERGE_HOLD);
    assert_eq!(logged[0].family, Family::GuardsMerge.key());
    assert!(
        logged[0]
            .host
            .as_deref()
            .is_some_and(|at| at.ends_with("/acme/app")),
        "{logged:?}"
    );
    assert_eq!(logged[0].request, Some(request.number));
    assert_eq!(logged[0].head.as_deref(), Some(request.head.as_str()));
    assert_eq!(logged[0].chat, world.lasting(world.steward));
    assert!(
        world.let_through(task).is_empty(),
        "the task merged nothing"
    );
    // #10662: the forge's answer is the merge's ending, so there is this one Update of it.
    let kept = world.updates();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let sha = &request.head[..12];
    let named = |chat| world.held.chats().shown_name(chat).expect("its name");
    let (steward, pushed) = (named(world.steward), named(task));
    assert_eq!(
        kept[0].says,
        format!(
            "`{steward}` merged request {} of `acme/app` at `{sha}` without your press. \
             `{pushed}` pushed it; the chat `{steward}` vouched for it.",
            request.number
        )
    );
    assert_eq!(
        kept[0].key,
        format!("merge-carried:acme/app:{}:{}", request.number, request.head)
    );
    assert_eq!(kept[0].session, Some(world.steward));
    assert_eq!(kept[0].chain, [steward]);
    assert_eq!(json!(kept[0].kind), "merge-carried");
    assert_eq!(world.endings(world.steward), ["merged"]);

    // The keeper is the app's: an Update landed code keeps is in the same list.
    asks(
        &world.held,
        &world.id,
        task,
        What::Question {
            text: "Which one is next?".to_owned(),
        },
    );
    world.held.close_chat(task).expect("the task's chat closes");
    let kept = eventually(|| Some(world.updates()).filter(|kept| kept.len() > 1))
        .expect("the question closed unanswered is an Update");
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_eq!(
        (kept[1].kind, kept[1].session),
        (Kind::QuestionClosed, Some(task))
    );
    world.the_forge_was_asked_only_what_it_knows();
}

#[test]
fn the_same_merge_under_the_apps_own_stance_is_one_ask_and_merges_nothing() {
    let world = Lineage::new(merges_as_the_app_does());
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");

    let (status, said) = world.merges(world.steward, &request);

    assert_eq!(status, 403, "{said}");
    let asks = crate::asking::counted(&world.held).asks;
    let raised: Vec<_> = asks
        .iter()
        .filter(|ask| ask.says.contains("acme/app"))
        .collect();
    assert_eq!(raised.len(), 1, "{asks:?}");
    assert_eq!(raised[0].session, world.steward);
    let told = said["message"].as_str().expect("why it is held");
    assert!(
        told.contains(&raised[0].says),
        "the 403 names the ask the window lists: {told}"
    );
    // The route's own record of the task's push names the head's owner on the row (#10656).
    let crate::asking::AnswerPath::MergeHold { facts, .. } = &raised[0].answer else {
        panic!("a merge hold's path: {:?}", raised[0].answer)
    };
    assert!(facts.owner.is_some(), "{facts:?}");
    assert_eq!(facts.vouch, Some(crate::asking::VouchShown::Nobody));
    assert!(!world.is_merged(&request));
    assert!(world.let_through(world.steward).is_empty());
    world.keeps_no_update();
    world.the_forge_was_asked_only_what_it_knows_and_an_ask_reads();
}

/// #10662: a place in the queue is not its ending yet, and the one Update says so.
#[test]
fn a_carried_enqueue_keeps_one_update_that_says_the_request_is_in_the_merge_queue() {
    let world = Lineage::new(merges_in(Mode::Off));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");

    let (status, said) = world.enqueues(world.steward, &request, &request.head);

    assert_eq!(status, 200, "{said}");
    assert_eq!(said.get("errors"), None, "{said}");
    let kept = world.updates();
    assert_eq!(kept.len(), 1, "{kept:?}");
    let named = |chat| world.held.chats().shown_name(chat).expect("its name");
    assert_eq!(
        kept[0].says,
        format!(
            "`{}` put request {} of `acme/app` at `{}` in the merge queue without your press. \
             `{}` pushed it; the chat `{}` vouched for it.",
            named(world.steward),
            request.number,
            &request.head[..12],
            named(task),
            named(world.steward)
        )
    );
    assert_eq!(world.endings(world.steward), ["queued"]);
    world.the_forge_was_asked_only_what_it_knows();
}

/// #10662: a merge the forge refuses says so in the Inbox, and the same head merged later still
/// has an Update of its own.
#[test]
fn a_merge_the_forge_refused_and_then_took_keeps_an_update_of_each() {
    let world = Lineage::new(merges_in(Mode::Off));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");

    // Its base merges through the queue alone, so the forge refuses a direct merge.
    let (status, said) = world.merges(world.steward, &request);
    assert!((400..500).contains(&status), "{status}: {said}");
    let refused = world.updates();
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert!(
        refused[0]
            .says
            .contains("without your press, and the forge refused it: `"),
        "{refused:?}"
    );
    let (status, said) = world.enqueues(world.steward, &request, &request.head);
    assert_eq!(status, 200, "{said}");
    let kept = world.updates();
    assert_eq!(kept.len(), 2, "{kept:?}");
    assert_ne!(kept[0].key, kept[1].key, "a store keeps the first of a key");
    let endings = world.endings(world.steward);
    assert!(endings[0].starts_with("refused "), "{endings:?}");
    assert_eq!(endings[1..], ["queued"]);
}

/// #10657: with no room in the steward's log for the merge's line and its ending, `off` sends the
/// forge nothing to merge and the person is asked instead.
#[test]
fn a_merge_the_stewards_full_log_cannot_take_is_held_and_the_forge_is_sent_nothing() {
    let world = Lineage::new(merges_in(Mode::Off));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let log = enforcement::log_file(world.held.root(), &world.lasting(world.steward))
        .expect("its log has a file");
    std::fs::create_dir_all(log.parent().expect("its folder")).expect("its folder");
    let almost = "{}\n".repeat(enforcement::MOST_LINES - 1);
    std::fs::write(&log, &almost).expect("a log with room for one line");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");

    let (status, said) = world.merges(world.steward, &request);

    assert_eq!(status, 403, "{said}");
    let told = said["message"].as_str().expect("why it is held");
    assert!(
        told.contains("this chat's enforcement log is full (10,000 lines)"),
        "{told}"
    );
    assert!(!world.is_merged(&request));
    let asks = crate::asking::counted(&world.held).asks;
    let raised = asks.iter().filter(|ask| ask.says.contains("acme/app"));
    assert_eq!(raised.count(), 1, "{asks:?}");
    assert_eq!(std::fs::read_to_string(&log).expect("the log"), almost);
    world.the_forge_was_asked_only_what_it_knows_and_an_ask_reads();
}

#[test]
fn after_a_restart_the_steward_still_merges_its_running_tasks_request() {
    let world = Lineage::new(merges_in(Mode::Log));
    world.fake.set_delete_branch_on_merge(true);
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let (run_before, _) = world.route_of(world.steward);
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");

    let world = world.restarts();

    assert!(
        record_of(&world.held, task).running(),
        "its dispatch goes on"
    );
    assert_ne!(
        world.route_of(world.steward).0,
        run_before,
        "the steward came back on a run and a route of its own"
    );
    let (status, said) = world.merges(world.steward, &request);
    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&request));
    assert_eq!(world.let_through(world.steward).len(), 1);
    world.the_forge_was_asked_only_what_it_knows();
}

impl Lineage {
    /// Chat `chat` calls `vouch` for `request` at `sha`: what it is told, or refused with.
    fn vouches(&self, chat: u32, request: &Opened, sha: &str) -> Result<String, String> {
        let ready = purlis_core::forge::requestvouch::Verdict::Ready;
        self.says(chat, request, sha, ready)
    }

    /// [`Self::vouches`], saying `verdict`.
    fn says(
        &self,
        chat: u32,
        request: &Opened,
        sha: &str,
        verdict: purlis_core::forge::requestvouch::Verdict,
    ) -> Result<String, String> {
        let ask = Ask::Vouch(Box::new(purlis_core::hookwire::VouchAsk {
            chat,
            repo: "acme/app".to_owned(),
            request: request.number,
            sha: sha.to_owned(),
            verdict,
            summary: "Read it through.".to_owned(),
        }));
        let tickets = Tickets::default();
        match answer(&self.held, &self.id, &tickets, 1, ask, &|_| {}) {
            Answer::Said { lines, code: 0 } => Ok(format!("{lines:?}")),
            Answer::No { why } => Err(why),
            other => panic!("said or refused, not {other:?}"),
        }
    }

    /// The lasting ids of the chats whose vouches are recorded for `request`'s head.
    fn vouched_by(&self, request: &Opened) -> Vec<String> {
        purlis_core::forge::requestvouch::vouched(
            &self.dir.path().join("config"),
            &purlis_core::scaffold::planefile::id_to_hold_by(self.held.root()).expect("its id"),
            "github.com",
            crate::forgeroute::stand_in::REPO_ID,
            &request.branch,
            &request.head,
        )
        .expect("the record reads")
        .into_iter()
        .map(|vouch| {
            assert_eq!(
                (vouch.request, vouch.base_ref.as_str()),
                (request.number, "main")
            );
            vouch.chat
        })
        .collect()
    }

    /// What the comments on `request` say, oldest first, read from the forge.
    fn comments_on(&self, request: &Opened) -> Vec<String> {
        let url = format!(
            "https://api.github.com/repos/acme/app/issues/{}/comments",
            request.number
        );
        let (status, said) = self.over.ask("GET", &url, None);
        assert_eq!(status, 200, "{said}");
        let read: Value = serde_json::from_str(&said).expect("a list of comments");
        read.as_array()
            .expect("a list")
            .iter()
            .map(|one| one["body"].as_str().expect("its text").to_owned())
            .collect()
    }

    fn lasting_id(&self, chat: u32) -> String {
        self.held.chats().logged_id_of(chat).expect("its id")
    }
}

#[test]
fn a_steward_and_a_chat_of_another_lineage_vouch_for_a_tasks_head_and_its_own_lineage_does_not() {
    let world = Lineage::new(merges_in(Mode::Log));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let beside = world.dispatches("add the lexer");
    let clone = world.held.root().join("workspaces/alpha").join(CLONE);
    let another = a_chat_as(&world.held, &world.plane.root, Some("steward"), &clone);

    // A commit that is not the head now, though the chat may vouch.
    let stale = world
        .vouches(world.steward, &request, &"0".repeat(40))
        .expect_err("not the head");
    assert!(
        stale.contains(&format!("is `{}` now", &request.head[..12])),
        "{stale}"
    );
    let own = world
        .vouches(task, &request, &request.head)
        .expect_err("it pushed it");
    assert!(own.contains("This chat pushed to"), "{own}");
    let sibling = world
        .vouches(beside, &request, &request.head)
        .expect_err("the same asking chat");
    assert!(sibling.contains("in the same lineage"), "{sibling}");
    assert_eq!(world.vouched_by(&request), Vec::<String>::new());
    assert_eq!(world.comments_on(&request), Vec::<String>::new());

    for chat in [world.steward, another] {
        world
            .vouches(chat, &request, &request.head)
            .unwrap_or_else(|why| panic!("chat {chat} may vouch: {why}"));
    }
    assert_eq!(
        world.vouched_by(&request),
        [world.lasting_id(world.steward), world.lasting_id(another)]
    );
    world.the_forge_was_asked_only_what_it_knows();
}

/// #10656, #10660: the row says a ready vouch once the watch has judged it, as a merge would: by the
/// chats the window has open, whatever their record on disk says.
#[test]
fn a_held_merges_row_names_the_chat_that_vouched_once_its_vouch_is_judged() {
    use crate::asking::{AnswerPath, VouchShown};
    let world = Lineage::new(merges_as_the_app_does());
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let clone = world.held.root().join("workspaces/alpha").join(CLONE);
    let another = a_chat_as(&world.held, &world.plane.root, Some("steward"), &clone);
    world
        .vouches(another, &request, &request.head)
        .expect("a chat of another lineage may vouch");
    let (status, said) = world.merges(world.steward, &request);
    assert_eq!(status, 403, "{said}");

    let vouch = || {
        let asks = crate::asking::counted(&world.held).asks;
        asks.into_iter()
            .find_map(|ask| match ask.answer {
                AnswerPath::MergeHold { facts, .. } => Some(facts.vouch),
                _ => None,
            })
            .expect("the held merge's row")
    };
    assert_eq!(vouch(), None, "it is not judged while the chat waits");

    let open = world.held.chats().record();
    let watched_with = |record: &purlis_core::reopen::Record| {
        purlis_core::reopen::write(world.held.root(), record).expect("the record is written");
        crate::mergeholds::MergeHolds::watch_once_in_a_test(&world.held);
        vouch()
    };
    let none_on_disk = purlis_core::reopen::Record {
        chats: Vec::new(),
        ..open.clone()
    };
    let shown = watched_with(&none_on_disk);
    assert!(matches!(shown, Some(VouchShown::Ready { .. })), "{shown:?}");
    // The vouch of a chat that has closed does not count, and no row names it.
    closes(&world.held, another).expect("closed");
    assert_eq!(watched_with(&open), Some(VouchShown::Nobody));
}

/// R-072, R-073, R-074, on a public repository: each vouch is one comment there, and one the forge
/// did not take is posted by the same vouch given again, with no second line on the record.
#[test]
fn a_vouch_is_posted_on_the_request_and_again_where_the_forge_did_not_take_it() {
    let world = Lineage::new(merges_in(Mode::Log));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let vouches = || {
        world
            .vouches(world.steward, &request, &request.head)
            .expect("the steward may vouch")
    };

    world
        .comments_fail
        .store(3, std::sync::atomic::Ordering::SeqCst);
    let said = vouches();
    assert!(
        said.contains(&format!(
            "Recorded. The comment on request {} could not be posted; vouch again at the same \
             head to post it.",
            request.number
        )),
        "{said}"
    );
    assert_eq!(world.comments_on(&request), Vec::<String>::new());

    let said = vouches();
    assert!(
        said.contains("It stands, and nothing was written"),
        "{said}"
    );
    let comments = world.comments_on(&request);
    assert_eq!(comments.len(), 1, "{comments:?}");
    assert!(
        comments[0].starts_with(&format!(
            "purlis: the chat `steward` (`{}`) said this request is ready at `{}`. The chat that \
             pushed it: `",
            world.lasting_id(world.steward),
            &request.head[..12]
        )),
        "{comments:?}"
    );
    let record = purlis_core::forge::requestvouch::file_in(&world.dir.path().join("config"));
    let lines = std::fs::read_to_string(record).expect("the record");
    assert_eq!(lines.lines().count(), 1, "{lines}");
    world.the_forge_was_asked_only_what_it_knows();
}

/// Whatever the app's own record says of where the chat runs, a line heard over a pool's link is
/// a runner's or a native host's.
#[test]
fn a_vouch_heard_from_a_pool_is_refused() {
    let world = Lineage::new(merges_in(Mode::Log));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");

    let said = crate::hooks::heard_from(Some("builds".to_owned()), || {
        world.vouches(world.steward, &request, &request.head)
    });

    assert_eq!(
        said,
        Err(
            "This chat runs on a runner or a native host, so it can't vouch. A chat that runs on \
             the computer purlis's window is on can."
                .to_owned()
        )
    );
    assert_eq!(world.vouched_by(&request), Vec::<String>::new());
}

impl Lineage {
    /// The person merges `request`, which waits in Asks for chat `chat`: both presses, as the window
    /// sends them, the second with what the row showed.
    fn the_person_merges(&self, chat: u32, request: &Opened) {
        let number = u32::try_from(request.number).expect("its number");
        // The first press reads the request again and asks; the second merges.
        crate::mergeholds::reread(
            &*self.held,
            chat,
            "acme/app",
            number,
            &request.head,
            purlis_core::mergehold::Reread::AsksOnceMore,
        )
        .expect("the person is asked once more");
        let waits = crate::mergeholds::waiting_now(&*self.held)
            .into_iter()
            .find(|one| one.session == chat)
            .expect("the held merge waits in Asks");
        // As the window's command presses it, with the fake in the place of the forge.
        let over = |on: &purlis_core::forge::pr::Repo| {
            on.forge.backend_over(Arc::clone(&self.over) as Arc<_>)
        };
        crate::mergeholds::pressed_in(
            &*self.held,
            chat,
            "acme/app",
            number,
            &request.head,
            waits.facts.ruleset.seen(),
            &waits.digest(),
            &over,
        )
        .expect("the person's press merges it");
    }

    /// The merge watch reads the forge's closed list once, and tells the project's waiting tasks.
    fn the_watch_reads(&self) {
        use crate::requestends::{OfAProject, Reader, Waiting, by_number};
        use purlis_core::forge::poll::WatchKey;
        use purlis_core::forge::{Account, Caller, Forge, Kind, pr::Asking};
        let forge = Forge {
            kind: Kind::GitHub,
            host: "github.com".to_owned(),
        };
        let backend = forge.backend_over(Arc::clone(&self.over) as Arc<_>);
        let caller = Caller::window().background();
        let closed = backend
            .recently_closed(&caller, "acme/app", Asking::Whole)
            .expect("the closed list");
        let project: Arc<dyn Waiting> = Arc::new(OfAProject(Arc::downgrade(&self.held)));
        let waiting = project
            .waiting()
            .into_iter()
            .map(|one| (Arc::clone(&project), one))
            .collect();
        let key = WatchKey {
            account: Account {
                kind: Kind::GitHub,
                host: "github.com".to_owned(),
                login: "octocat".to_owned(),
            },
            path: "acme/app".to_owned(),
        };
        Reader::default().heard(&key, &closed, waiting, &|number| {
            backend.state(&caller, "acme/app", &by_number(number))
        });
    }
}

/// J6 (#10659): nobody writes the wait for it. Its own `done` report starts it, on the request it
/// opened itself.
#[test]
fn a_task_that_reported_waits_through_a_relaunch_and_ends_as_the_person_merges_its_request() {
    use purlis_core::reopen::Owed;
    let world = Lineage::new(merges_as_the_app_does());
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let owes = |world: &Lineage, task| world.held.chats().handed_from(task).map(|one| one.report);
    let waits = Some(Owed::Waiting {
        request: request.number,
    });

    let said = tasks_report(
        &world.held,
        &world.id,
        &Tickets::default(),
        task,
        purlis_core::handback::Outcome::Done,
        None,
    );

    assert!(matches!(said, Answer::Reported { .. }), "{said:?}");
    assert_eq!(owes(&world, task), waits);
    let (id, record) = (world.lasting(task), record_of(&world.held, task).id);

    let world = world.restarts();

    let task = world.held.chats().session_of_id(&id).expect("it is back");
    assert_eq!(owes(&world, task), waits);
    let (status, said) = world.merges(world.steward, &request);
    assert_eq!(status, 403, "it is asked of the person: {said}");
    world.the_watch_reads();
    assert_eq!(owes(&world, task), waits, "its request is open");

    world.the_person_merges(world.steward, &request);
    assert!(world.is_merged(&request));
    world.the_watch_reads();

    let ended = eventually(|| {
        purlis_core::dispatchrecord::read(world.held.root(), &record).filter(|one| !one.running())
    })
    .expect("its dispatch ended with its request");
    assert_eq!(
        ended.report.expect("the report it waited with").text,
        "Forty are stuck."
    );
}

impl Lineage {
    /// The merges that wait for the person in Asks, by the chat that asked.
    fn asked(&self) -> Vec<u32> {
        crate::asking::counted(&self.held)
            .asks
            .iter()
            .filter(|ask| ask.says.contains(self.at.path))
            .map(|ask| ask.session)
            .collect()
    }

    /// Chat `chat` pushes `branch`, a branch of its own, through its route, and opens a pull
    /// request for it.
    fn requests_its_own(&self, chat: u32, branch: &str) -> Opened {
        let head = self.pushed_its_own(chat, branch, "own.rs");
        self.requests(chat, branch.to_owned(), head, branch)
    }

    /// Chat `chat` pushed `file` to `branch`, a branch of its own, through its route: its head. The
    /// commit is made on the forge, and the push recorded as the route records one the forge
    /// confirmed.
    fn pushed_its_own(&self, chat: u32, branch: &str, file: &str) -> String {
        let head = self.fake.push_from_elsewhere(branch, file, "its work\n");
        purlis_core::forge::createdbranches::record_via(
            &self.dir.path().join("config"),
            &purlis_core::scaffold::planefile::id_to_hold_by(self.held.root()).expect("its id"),
            &self.lasting_id(chat),
            &[purlis_core::forge::createdbranches::CreatedBranch {
                host: self.at.host.to_owned(),
                repo: self.at.path.to_owned(),
                repo_id: Some(self.at.repo_id),
                branch: branch.to_owned(),
                tip: head.clone(),
                fast_forward_only: false,
            }],
            Some(purlis_core::forge::createdbranches::Via::Route),
        )
        .expect("recorded");
        head
    }
}

/// What a refusal tells the chat, or the forge's answer whole.
fn told((status, said): (u16, Value)) -> (u16, String) {
    let message = said["message"].as_str().map(str::to_owned);
    (status, message.unwrap_or_else(|| said.to_string()))
}

/// R-012, R-024, R-171: with no vouch a task's merge of its own head is refused and nothing waits
/// in Asks; vouched for by the chat that gave it the work, it is carried (R-260's own head).
#[test]
fn a_tasks_merge_of_its_own_head_is_refused_with_nobody_asked_until_its_steward_vouches() {
    let world = Lineage::new(merges_in(Mode::Log));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");

    let (status, said) = told(world.merges(task, &request));
    assert_eq!(status, 403, "{said}");
    assert!(
        said.contains(&format!(
            "Refused, and nobody was asked: request {} of `acme/app` has no ready vouch at `{}`. \
             This chat pushed it, so it can't vouch. `steward` can.",
            request.number,
            &request.head[..12]
        )),
        "{said}"
    );
    assert_eq!(world.asked(), Vec::<u32>::new());
    assert!(!world.is_merged(&request));

    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let (status, said) = told(world.merges(task, &request));
    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&request));
    assert_eq!(world.asked(), Vec::<u32>::new());
    world.the_forge_was_asked_only_what_it_knows();
}

/// S3 on the forge's queue (R-148, R-259): a vouched head is enqueued, and a push while it waits is
/// refused, so it stays queued. Once it has left the queue the branch is pushed again, and the head
/// it was moved to lands only once that one is vouched for.
#[test]
fn a_push_while_queued_is_refused_and_only_a_vouched_head_lands_after_it() {
    let world = Lineage::new(merges_in(Mode::Log));
    world.fake.merge_queue().require("main");
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let (status, said) = told(world.enqueues(world.steward, &request, &request.head));
    assert_eq!(status, 200, "{said}");
    assert_eq!(world.fake.merge_queue().entries("main").len(), 1, "{said}");

    let refused = |file: &str| {
        let (branch, _, answer) = world.asks_to_push(task, file);
        let said = format!("{answer:?}");
        assert!(!matches!(answer, Answer::Said { code: 0, .. }), "{said}");
        assert!(
            said.contains("Leave the queue first, then push again in a minute."),
            "{said}"
        );
        assert_eq!(world.fake.tip(&branch).as_deref(), Some(&*request.head));
    };
    refused("lexer.rs");
    assert_eq!(world.fake.merge_queue().entries("main").len(), 1);

    // Out of the forge's queue, its head waits until the watch has read so (Q-m14).
    world.watches(1);
    let queue = world.fake.merge_queue();
    queue.dequeue(request.number).expect("it was queued");
    refused("tokens.rs");
    world.watches(1);
    let (_, moved) = world.pushes(task, "tree.rs");
    assert!(world.fake.merge_queue().entries("main").is_empty());
    assert!(!world.is_merged(&request));

    for head in [&request.head, &moved] {
        let (status, said) = told(world.enqueues(world.steward, &request, head));
        assert_eq!(status, 403, "{said}");
        assert!(world.fake.merge_queue().entries("main").is_empty());
    }
    let (_, said) = told(world.enqueues(world.steward, &request, &moved));
    assert!(
        said.contains(&format!(
            "Refused: the vouch is for an earlier head (`{}`, now `{}`).",
            &request.head[..12],
            &moved[..12]
        )),
        "{said}"
    );
    let moved_to = Opened {
        head: moved,
        ..request
    };
    world
        .vouches(world.steward, &moved_to, &moved_to.head)
        .expect("the steward may vouch");
    let (status, said) = told(world.enqueues(world.steward, &moved_to, &moved_to.head));
    assert_eq!(status, 200, "{said}");
    assert_eq!(world.fake.merge_queue().entries("main").len(), 1, "{said}");
}

/// R-261: a lineage dispatched by a build from before roots were kept: no chat's record names one,
/// and the dispatch and the push are recorded as they were then.
#[test]
fn a_lineage_dispatched_by_an_older_build_is_vouched_for_and_merged_on_this_one() {
    let world = Lineage::new(merges_in(Mode::Log));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let world = world.restarts_from(|record| {
        for from in record
            .chats
            .iter_mut()
            .filter_map(|chat| chat.from.as_mut())
        {
            from.root = None;
        }
    });

    let (status, said) = told(world.merges(world.steward, &request));
    assert_eq!(status, 403, "{said}");
    assert!(
        said.contains("This chat may vouch for it with `vouch`; then merge again, pinned."),
        "{said}"
    );
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let (status, said) = told(world.merges(world.steward, &request));
    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&request));
    world.the_forge_was_asked_only_what_it_knows();
}

/// R-026, R-145: the person is asked of the steward's own head, and a vouch recorded while that
/// ask waits settles nothing: it waits until the person answers.
#[test]
fn the_person_is_asked_of_a_chat_they_started_whose_own_head_nobody_vouched_for() {
    let world = Lineage::new(merges_in(Mode::Log));
    let request = world.requests_its_own(world.steward, "steward/own");
    let clone = world.held.root().join("workspaces/alpha").join(CLONE);
    let another = a_chat_as(&world.held, &world.plane.root, Some("steward"), &clone);

    let (status, said) = told(world.merges(world.steward, &request));
    assert_eq!(status, 403, "{said}");
    assert!(
        said.contains(&format!(
            "this chat pushed the head of request {}, and no chat started it",
            request.number
        )),
        "{said}"
    );
    assert_eq!(world.asked(), [world.steward]);
    // R-165: the row says so in the person's own words, of the chat that pushed it.
    let reason = crate::asking::counted(&world.held)
        .asks
        .into_iter()
        .find_map(|ask| match ask.answer {
            crate::asking::AnswerPath::MergeHold { facts, .. } => facts.reason,
            _ => None,
        })
        .expect("why it is held");
    assert!(
        reason.starts_with("No chat above `")
            && reason.ends_with("` can vouch for it, so the merge is yours to press."),
        "{reason}"
    );

    world
        .vouches(another, &request, &request.head)
        .expect("a chat of another lineage may vouch");
    assert_eq!(world.asked(), [world.steward], "the ask still waits");
    assert!(!world.is_merged(&request));
}

/// R-179: three merges of a chat's own heads wait for the person, and a fourth is told so and does
/// not wait.
#[test]
fn a_fourth_merge_held_for_want_of_a_chat_above_is_told_that_three_already_wait() {
    let world = Lineage::new(merges_in(Mode::Log));
    let says = "Three of this chat's merges already wait for the person.";
    for nth in 1..=4 {
        let request = world.requests_its_own(world.steward, &format!("steward/own-{nth}"));
        let (status, said) = told(world.merges(world.steward, &request));
        assert_eq!(status, 403, "{said}");
        assert_eq!(said.contains(says), nth == 4, "merge {nth}: {said}");
        assert!(!world.is_merged(&request));
    }
    assert_eq!(world.asked(), [world.steward; 3]);
}

/// R-027, by the start the person presses: **Resume** on a chat the person started is no chat the
/// person started, since it goes on from another.
#[test]
fn a_chat_resumed_from_one_the_person_started_is_refused_for_its_own_head_and_nobody_is_asked() {
    if super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let world = Lineage::new(merges_in(Mode::Log));
    let path = writes_its_record(&world.held, world.steward);
    closes(&world.held, world.steward).expect("closed");
    let resumed = across_restart::resumes_the_steward(&world.held, &path).expect("it resumes");
    let request = world.requests_its_own(resumed, "steward/own");

    let (status, said) = told(world.merges(resumed, &request));

    assert_eq!(status, 403, "{said}");
    assert!(
        said.contains("Refused, and nobody was asked") && said.contains("no ready vouch"),
        "{said}"
    );
    assert_eq!(world.asked(), Vec::<u32>::new());
}

/// R-027, by the other: a task that reported and ended, **reopened** by the person from its row.
#[test]
fn a_reopened_task_is_refused_for_its_own_head_and_nobody_is_asked() {
    if super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let world = Lineage::new(merges_in(Mode::Log));
    let task = world.dispatches("add the parser");
    // Not committed, so its folder is kept as its chat closes: one that holds nothing goes then, on a
    // thread nobody waits for, and the reopen below would race it.
    let its = world.held.chats().recorded_chat(task);
    let folder = its.and_then(|chat| chat.cwd).expect("its folder");
    std::fs::write(folder.join("notes.txt"), "not committed\n").expect("its work");
    ends_at_report::reports_and_ends(&world.held, &world.id, task);
    let row = ends_at_report::finished_under(&world.held, world.steward)
        .remove(0)
        .id;
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    let reopened = crate::finished::reopen(&world.held, &row, size).expect("reopened");
    let request = world.requests_its_own(reopened, "task/own");

    let (status, said) = told(world.merges(reopened, &request));

    assert_eq!(status, 403, "{said}");
    assert!(
        said.contains("Refused, and nobody was asked") && said.contains("no ready vouch"),
        "{said}"
    );
    assert_eq!(world.asked(), Vec::<u32>::new());
}

/// R-070, R-144: whether the chat that vouched is open is what the window holds at the merge, and
/// not the record of open chats on disk, which is written behind it.
#[test]
fn a_vouch_counts_while_its_chat_is_open_in_the_window_whatever_the_disk_says() {
    let world = Lineage::new(merges_in(Mode::Log));
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    let clone = world.held.root().join("workspaces/alpha").join(CLONE);
    let another = a_chat_as(&world.held, &world.plane.root, Some("steward"), &clone);
    world
        .vouches(another, &request, &request.head)
        .expect("a chat of another lineage may vouch");
    across_restart::quits(&world.held);
    world.held.close_chat(another).expect("it closes");

    let (status, said) = told(world.merges(task, &request));
    assert_eq!(status, 403, "closed, though the disk has it open: {said}");
    assert!(!world.is_merged(&request));

    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let on_disk = purlis_core::reopen::path(world.held.root());
    std::fs::remove_file(on_disk).expect("the record on disk is gone");
    let (status, said) = told(world.merges(task, &request));
    assert_eq!(status, 200, "{said}");
}
