// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **From an issue to its merged request, on GitHub's fake** (W16, #739's acceptance): an
//! issue of `acme/app` on the fake forge (`crates/fake-forge`) is listed in the Work view, Start a
//! chat on this cuts its branch and starts the chat there, the chat commits, the window's Push
//! opens the request with `Closes #n` in its block, and the card shows the chat running, its
//! request open, its CI red and then that it needs the person. Merging on the forge closes the
//! issue, and the card shows the issue closed.
//!
//! Each step is the window's own code over the fake's answers, asked in-process through a
//! transport that sends each call as the native one would ([`http::request_for`]), so nothing
//! binds a socket: the fill ([`Fill::round`]), the start ([`planned`], then
//! [`crate::started_on_item`] cutting the branch with [`crate::worktrees::on_a_branch_as`],
//! putting it in a change with [`registered`] and linking the chat), the Push's question and its
//! yes ([`changes::push_question_in`], [`changes::push_in`], then [`changes::read_after_push`],
//! as `change_push` runs them) handed the closings the window hands ([`closings`]), a second
//! Push of the same branch, and the Work model ([`workmodel::read`], [`workmodel::model`],
//! [`live`]).
//!
//! **What stands in, and where what it skips is tested instead:**
//!
//! | Stood in | Skipped | Covered by |
//! |---|---|---|
//! | The window's WebDriver press of the row's Start, the picker and Push | the window's markup and its calls | `app/src/WorkView.window.test.tsx` (the row's Start a chat on this, and each card state) |
//! | The chat: a session number on a core `Board` that is told hook reports, and a `git commit` in its folder | the harness, its terminal and `start_chat_in` | `crate::tests::a_start_on_an_item_always_cuts_the_issues_branch_in_its_clone_then_links_the_chat` |
//! | The link: the work link log's `link_chat` op, written as `worklinks::link` writes it | the session's chat id read from the app's `Chats` | `crate::worklinks` tests |
//! | `open_chats`, built from the same board reads (`state`, `needs_you`) and the folder's reading | the app's `Planes`, its `Hooks` and the sweeper's `seen` | `crate::workmodel::tests::a_chat_whose_turn_is_in_flight_is_running_and_nothing_else` and its neighbours |
//! | The sweeper's reading of the folder: the RequestCache asked by `by_head` over the fake, and the CI record made from `open_on_branch` and `ci_at`, the two reads `glrefresh::state_for_repo_as` makes | the cistate file's round trip, and the merge watch's `forget` on a list change (done by hand after the merge) | `crate::reposmodel` tests of `needs_read`; `purlis_core::glrefresh` tests |
//! | git pushes into the fake's bare repo by path, which then takes the push as one over HTTP (`FakeForge::pushed_by_path`) | git's smart HTTP into the fake | `forgewiring::journey_j4` |
//!
//! The scenario run (WebdriverIO) answers forge calls only from recordings, so the fake cannot
//! stand behind the real window there yet: that needs a fake-forge server and the scenario jobs'
//! wiring, tracked apart.

use std::collections::BTreeSet;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use fake_forge::{Conclusion, FakeForge, Job, Plan};
use purlis_core::finished::{Forges, Request, RequestCache, answered};
use purlis_core::forge::backend::{About, ItemPage, Since};
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::http::{self, ApiRoot};
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Account, Forge, ForgeError, RepoRecord};
use purlis_core::hookwire::{Conversation, Report};
use purlis_core::reposmodel::{NeedsRead, RecordedCi, open_request};
use purlis_core::state::{Board, Detail, Event, State};
use purlis_core::sweep::{Folder, Scope, Trigger};
use purlis_core::work::log::{Op, append};
use serde_json::{Value, json};

use crate::changes::{self, PushDestination, Reach};
use crate::workcache::{Fill, Reads};
use crate::workmodel::{self, OpenChat, WorkChat, WorkRow, WorkState, live};
use crate::workstart::*;

/// The workspace, and the name of its clone of `acme/app`.
const WS: &str = "alpha";
const REPO: &str = "app";
/// The chat's id, and its session in this run.
const CHAT: &str = "01K6H10000AAAAAAAAAAAAAAAA";
const SESSION: u32 = 7;
const DEVICE: &str = "01K6H0Z8Y3V1N3G4QK0A9T5B7C";
/// The wall clock the fill reads, in milliseconds since the epoch: 2026-01-01T00:00:00Z, where
/// the fake's own clock starts, so its first fill's cut-off (90 days back) is before every item
/// the fake stamps.
const START: u64 = 1_767_225_600_000;

/// The fake, asked in-process as the native transport would ask github.com (or gitlab.com, for
/// GitLab's journey).
pub(super) struct OverTheFake(pub(super) Arc<FakeForge>);

impl OverTheFake {
    fn ask(&self, method: &str, url: &str, body: Option<&Value>) -> (u16, String) {
        let answer = self
            .0
            .send(UpstreamRequest {
                method: method.to_owned(),
                url: url.to_owned(),
                headers: vec![("Content-Type".into(), "application/json".into())],
                body: body.map(Value::to_string).unwrap_or_default().into_bytes(),
            })
            .expect("the fake answers");
        let mut out = String::new();
        let mut read = answer.body;
        read.read_to_string(&mut out).unwrap();
        (answer.status, out)
    }

    pub(super) fn json(&self, method: &str, url: &str, body: Option<&Value>) -> Value {
        let (status, out) = self.ask(method, url, body);
        assert!(
            (200..300).contains(&status),
            "{method} {url}: {status} {out}"
        );
        serde_json::from_str(&out).unwrap()
    }
}

impl Transport for OverTheFake {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let (method, url, body) = http::request_for(&ApiRoot::of(forge.kind, &forge.host), call)
            .map_err(NoAnswer::Missing)?;
        let (status, out) = self.ask(method.as_str(), &url, body.as_ref());
        Ok(http::reply_of_for_a_test(call, status, out, Vec::new()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// The fill's reads, over the fake: `Repos::about` and `WorkItems::list`, as `OfTheForge` asks
/// the forge's own backend.
struct FillOverTheFake(Arc<OverTheFake>);

impl Reads for FillOverTheFake {
    fn about(&self, key: &WatchKey, caller: &Caller) -> Result<About, ForgeError> {
        github(&self.0).about(
            caller,
            &RepoRecord::addressed_by(&key.path, key.account.kind),
        )
    }

    fn list(
        &self,
        key: &WatchKey,
        caller: &Caller,
        since: Since<'_>,
    ) -> Result<ItemPage, ForgeError> {
        github(&self.0).list(caller, &key.path, since)
    }

    fn milestones(
        &self,
        key: &WatchKey,
        caller: &Caller,
    ) -> Result<purlis_core::forge::backend::Milestones, ForgeError> {
        github(&self.0).milestone_progress(caller, &key.path, true)
    }
}

fn github(over: &Arc<OverTheFake>) -> Box<dyn ForgeBackend> {
    Forge {
        kind: Kind::GitHub,
        host: "github.com".into(),
    }
    .backend_over(over.clone())
}

pub(super) fn git(dir: &Path, args: &[&str]) -> String {
    let mut git = std::process::Command::new("git");
    git.current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    let done = purlis_core::forklock::output(&mut git).expect("git runs");
    assert!(done.status.success(), "git {args:?}: {done:?}");
    String::from_utf8(done.stdout).unwrap().trim().to_owned()
}

/// **The journey's world**: the fake, a project whose workspace `alpha` holds a clone `app` of
/// the fake's `acme/app` (its `origin` naming github.com, as a clone of it would), the machine's
/// item cache and its fill, and the chats' board.
struct World {
    _dir: tempfile::TempDir,
    fake: Arc<FakeForge>,
    over: Arc<OverTheFake>,
    root: PathBuf,
    cache: ItemCache,
    fill: Arc<Fill>,
    board: Board,
    requests: RequestCache,
}

impl World {
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let fake = FakeForge::new(&top);
        let over = Arc::new(OverTheFake(fake.clone()));
        let root = top.join("project");
        std::fs::create_dir_all(root.join("workspaces").join(WS)).unwrap();
        std::fs::write(purlis_core::names::manifest(&root), "schema = 1\n").unwrap();
        let clone = root.join("workspaces").join(WS).join(REPO);
        git(
            &top,
            &[
                "clone",
                "-q",
                &fake.bare().display().to_string(),
                &clone.display().to_string(),
            ],
        );
        git(
            &clone,
            &[
                "remote",
                "set-url",
                "origin",
                "https://github.com/acme/app.git",
            ],
        );
        git(&clone, &["config", "user.name", "Fixture"]);
        git(&clone, &["config", "user.email", "fixture@example.invalid"]);
        git(&clone, &["config", "commit.gpgsign", "false"]);
        let cache = ItemCache::at(top.join("item-cache"));
        let fill = Fill::new(
            ItemCache::at(top.join("item-cache")),
            Arc::new(FillOverTheFake(over.clone())),
            Arc::new(VirtualClock::new(START, 0)),
        );
        let requests = RequestCache::empty();
        requests.bind(WS, REPO, Kind::GitHub, "github.com", "acme/app");
        World {
            _dir: dir,
            fake,
            over,
            root,
            cache,
            fill,
            board: Board::new(),
            requests,
        }
    }

    fn clone(&self) -> PathBuf {
        self.root.join("workspaces").join(WS).join(REPO)
    }

    fn api(&self, method: &str, path: &str, body: Option<&Value>) -> Value {
        self.over.json(
            method,
            &format!("https://api.github.com/repos/acme/app/{path}"),
            body,
        )
    }

    /// One round of the fill, as the merge watch's read of `acme/app` makes it.
    fn fill(&self) {
        self.fill.round(&WatchKey {
            account: Account {
                kind: Kind::GitHub,
                host: "github.com".into(),
                login: "octocat".into(),
            },
            path: "acme/app".into(),
        });
    }

    fn reach<T>(&self, then: impl FnOnce(&Reach) -> T) -> T {
        let bare = format!("file://{}", self.fake.bare().display());
        let over = self.over.clone();
        then(&Reach {
            backend_of: &move |repo: &Repo| repo.forge.backend_over(over.clone()),
            route: &|_: &str| bare.clone(),
            device: "laptop",
        })
    }

    /// The board told the chat's harness fired `event`.
    fn heard(&mut self, event: Event) {
        self.board.reported(&Report {
            agent: None,
            chat: SESSION,
            event,
            conversation: Conversation::Unknown,
            pid: None,
            detail: Detail::default(),
        });
    }

    /// What the sweeper read of the chat's folder on `branch`: the RequestCache's answer, asked
    /// of the fake's `by_head` on a miss, and the CI the fake reports at the branch, as
    /// `glrefresh` records it.
    fn reading(&self, branch: &str) -> NeedsRead {
        let over = self.over.clone();
        let ask = move |_: &str, _: &str, branch: &str| {
            answered(
                Kind::GitHub,
                github(&over).by_head(&Caller::window().background(), "acme/app", branch),
            )
        };
        Forges::cached(&ask, &self.requests).ask(WS, REPO, branch);
        let backend = github(&self.over);
        let caller = Caller::window().background();
        let change = backend
            .open_on_branch(&caller, "acme/app", branch)
            .ok()
            .and_then(|value| purlis_core::glrefresh::change_or_none(value.as_ref()));
        let ci = backend
            .ci_at(&caller, "acme/app", branch)
            .expect("the fake answers the CI at the branch");
        NeedsRead {
            request: open_request(&self.requests, WS, REPO, branch),
            ci: Some(RecordedCi {
                state: ci.word,
                request: change,
                at: "2026-01-01T00:00:00Z".parse().unwrap(),
                head: ci.at,
            }),
            tip: purlis_core::glrefresh::tip_of(&self.clone(), branch),
            ..NeedsRead::default()
        }
    }

    /// The chat as `open_chats` hands it: the branch its folder is on, the board's two reads
    /// and the sweeper's reading of its folder.
    fn chat(&self, folder: &Path) -> OpenChat {
        let branch = purlis_core::glrefresh::branch_on(folder);
        let read = branch.as_deref().map(|branch| self.reading(branch));
        OpenChat {
            session: SESSION,
            id: CHAT.to_owned(),
            name: "Fix the login page".to_owned(),
            branch,
            folder: Some(folder.to_path_buf()),
            live: live(
                self.board.state(SESSION) == State::Running,
                self.board.needs_you().contains(&SESSION),
                read.as_ref(),
            ),
        }
    }

    /// The Work view's row for issue `number`, as the model draws it with `chats` open.
    fn row(&self, number: u64, chats: &[OpenChat]) -> WorkRow {
        let places = BTreeSet::from([Place::github("github.com", "acme/app").unwrap()]);
        let (repos, links) = workmodel::read(&self.root, &self.cache, &places);
        let model = workmodel::model(WS, &repos, &links, chats);
        let key = format!("github:github.com/acme/app#{number}");
        model
            .rows
            .into_iter()
            .find(|row| row.key == key)
            .unwrap_or_else(|| panic!("no row for {key}"))
    }

    /// The sweeper's name of the chat's folder.
    fn folder_of(&self, folder: &Path) -> Folder {
        Folder {
            ws: WS.to_owned(),
            repo: REPO.to_owned(),
            piece: folder.file_name().unwrap().to_string_lossy().into_owned(),
        }
    }

    /// What `change_push` runs once a push of `pushed` answers, with the sweeper's listing of
    /// the chat's `folder`: what it handed the sweeper.
    fn pushed(&self, pushed: &[PushDestination], folder: &Path) -> Vec<(Trigger, Scope)> {
        let mut handed = Vec::new();
        let listed = self.folder_of(folder);
        let on = purlis_core::glrefresh::branch_on(folder);
        changes::read_after_push(
            &self.requests,
            WS,
            pushed,
            |repo, branch| {
                if repo == REPO && on.as_deref() == Some(branch) {
                    vec![listed.clone()]
                } else {
                    Vec::new()
                }
            },
            |trigger, scope| handed.push((trigger, scope)),
        );
        handed
    }

    /// What a cache-only run reads of `branch`: the kept answer, if any.
    fn cached(&self, branch: &str) -> Option<Request> {
        self.requests
            .answer(&self.requests.key_of(WS, REPO, branch).unwrap())
    }

    fn card(&self, number: u64, folder: &Path) -> WorkChat {
        let row = self.row(number, &[self.chat(folder)]);
        assert_eq!(row.chats.len(), 1, "{row:?}");
        row.chats.into_iter().next().unwrap()
    }
}

/// The card's live state, in the order the brief names it: running, its request, CI red, needs
/// you.
fn shown(card: &WorkChat) -> (bool, Option<u64>, bool, bool) {
    (card.running, card.request, card.ci_red, card.needs_you)
}

#[test]
fn an_issue_started_in_the_work_view_is_pushed_with_closes_and_merging_it_closes_the_issue() {
    let mut w = World::new();

    // 1. A test issue, listed in the Work view once the fill has read it.
    let issue = w.api(
        "POST",
        "issues",
        Some(&json!({"title": "Fix the login page"})),
    );
    let number = issue["number"].as_u64().unwrap();
    let key = format!("github:github.com/acme/app#{number}");
    w.fill();
    let row = w.row(number, &[]);
    assert_eq!(row.state, WorkState::Open, "{row:?}");
    assert_eq!(row.title, "Fix the login page");
    assert!(row.chats.is_empty(), "{row:?}");

    // 2. Start a chat on this: planned from the cache, the issue's branch cut in the clone,
    //    the chat started in its folder, the branch put in a change, the chat linked.
    let start = planned(
        &w.root,
        WS,
        &key,
        Some(&w.cache),
        &Caller::window(),
        &|repo| repo.forge.backend_over(w.over.clone()),
    )
    .expect("a person's start on the issue is planned");
    let branch = start.start.branch().to_owned();
    assert_eq!(branch, format!("{number}-fix-the-login-page"));
    // The repo's CI, which fails on every push to the issue's branch.
    w.fake.ci().on_push(
        &branch,
        Plan::new("CI").job(Job::new("test", Conclusion::Failure).takes(Duration::from_secs(60))),
    );
    // The window's start, as `start_on_item` hands it: the chat started in the folder the
    // issue's branch is cut in, then registered in a change, then linked.
    let cut = std::cell::RefCell::new(None);
    let slug = std::cell::RefCell::new(None);
    let started = crate::started_on_item(
        &key,
        &start.clone,
        &branch,
        crate::Boxes {
            show_footer: true,
            new_branch: false,
            without_sandbox: None,
            runs_on: None,
            start: None,
        },
        |boxes, clone, branch| {
            let (folder, said) = crate::worktrees::on_a_branch_as(
                &w.root,
                None,
                Some(clone),
                purlis_core::chatpiece::Naming::Exactly(branch),
                boxes.new_branch,
                |cwd, _| Ok(cwd.expect("the chat starts in the branch's folder")),
            )?;
            assert!(!said.is_empty());
            *cut.borrow_mut() = Some(folder);
            Ok(crate::Started {
                session: SESSION,
                label: None,
                notices: Vec::new(),
                agents_md: Vec::new(),
            })
        },
        || {
            let made = registered(
                &w.root,
                WS,
                &start.repo,
                &branch,
                &start.title,
                "Fixture",
                "2026-01-01T00:00:00Z".parse().unwrap(),
            )?;
            *slug.borrow_mut() = Some(made);
            Ok(())
        },
        |session| {
            assert_eq!(session, SESSION);
            append(
                &w.root,
                WS,
                DEVICE,
                "2026-01-01T00:00:00Z".parse().unwrap(),
                &Op::link_chat(TrackerKey::parse(&key).unwrap(), CHAT),
            )
            .map_err(|why| why.to_string())
        },
    )
    .expect("the chat starts on the issue");
    assert_eq!(
        started.notices,
        Vec::<String>::new(),
        "registered and linked"
    );
    let folder = cut.into_inner().expect("the issue's branch is cut");
    let slug = slug
        .into_inner()
        .expect("the started branch is in a change");
    w.board.opened(SESSION, None, None);

    // 3. The chat is on the issue's branch, and its card is on the row.
    assert_eq!(
        purlis_core::glrefresh::branch_on(&folder).as_deref(),
        Some(branch.as_str())
    );
    let card = w.card(number, &folder);
    assert_eq!(card.branch.as_deref(), Some(branch.as_str()));
    assert_eq!(shown(&card), (false, None, false, false));

    // 4. The chat works and commits: the card shows it running.
    w.heard(Event::UserPromptSubmit);
    std::fs::write(folder.join("login.rs"), "pub fn login() {}\n").unwrap();
    git(&folder, &["add", "login.rs"]);
    git(&folder, &["commit", "-q", "-m", "Fix the login page"]);
    assert_eq!(shown(&w.card(number, &folder)), (true, None, false, false));

    // 5. The window's Push over the started branch's change: its question names the closing
    //    before the yes, and the yes opens the request with it in its block, once.
    let chats = [w.chat(&folder)];
    let closing = closings(
        &w.root,
        &purlis_core::work::log::fold(&w.root),
        &chats,
        &|repo| repo.forge.backend_over(w.over.clone()),
    );
    let question = w
        .reach(|reach| changes::push_question_in(&w.root, WS, &slug, &closing, reach))
        .expect("the push question");
    assert_eq!(question.destinations.len(), 1, "{question:?}");
    let closes = format!("Closes #{number}");
    assert_eq!(
        question.destinations[0].closes.as_deref(),
        Some(closes.as_str())
    );
    assert_eq!(question.destinations[0].branch, branch);
    let pushed = w.fake.pushed_by_path(|| {
        w.reach(|reach| {
            changes::push_in(
                &w.root,
                WS,
                &slug,
                question.destinations.clone(),
                &closing,
                reach,
            )
        })
    });
    pushed.expect("the push");
    // As `change_push` does once the push answers: the branch's kept "no request", read before
    // it was pushed, is dropped, and its folder handed a fresh read at once (#9505).
    let handed = w.pushed(&question.destinations, &folder);
    assert_eq!(
        handed,
        vec![(Trigger::You, Scope::Folders(vec![w.folder_of(&folder)]))],
        "the first push's request is read now, not at the next fresh timer"
    );
    assert_eq!(
        w.cached(&branch),
        None,
        "the kept \"no request\" read before the push is dropped"
    );
    let pulls = w.api("GET", &format!("pulls?state=all&head=acme:{branch}"), None);
    let pulls = pulls.as_array().unwrap();
    assert_eq!(pulls.len(), 1, "one request from the branch: {pulls:?}");
    let request = pulls[0]["number"].as_u64().unwrap();
    let body = pulls[0]["body"].as_str().unwrap_or_default();
    assert_eq!(body.matches(&closes).count(), 1, "{body}");
    let closing_refs = w.over.json(
        "POST",
        "https://api.github.com/graphql",
        Some(&json!({
            "query": "query($n: Int!) { repository(owner: \"acme\", name: \"app\") { \
                      pullRequest(number: $n) { closingIssuesReferences(first: 10) { \
                      nodes { number } } } } }",
            "variables": {"n": request},
        })),
    );
    assert_eq!(
        closing_refs["data"]["repository"]["pullRequest"]["closingIssuesReferences"]["nodes"],
        json!([{"number": number}]),
        "GitHub reads the request as closing the issue: {closing_refs}"
    );

    // 6. The card, as the handed fresh read reads the folder: running with its request open,
    //    then its CI red once the run fails.
    assert_eq!(
        shown(&w.card(number, &folder)),
        (true, Some(request), false, false)
    );
    w.fake.clock().advance(Duration::from_secs(600));
    assert_eq!(
        shown(&w.card(number, &folder)),
        (true, Some(request), true, false),
        "the folder's reading: {:?}; the fake was asked what it does not know: {:?}",
        w.reading(&branch),
        w.fake.unknown()
    );

    // 7. The chat's turn ends on the person: it needs them.
    w.heard(Event::Stop);
    assert_eq!(
        shown(&w.card(number, &folder)),
        (false, Some(request), true, true)
    );

    // 7b. The chat commits again and the person pushes again: the open request is kept, so a
    //     cache-only run still reads it open, and the badge stays until the handed read.
    std::fs::write(folder.join("login.rs"), "pub fn login() -> bool { true }\n").unwrap();
    git(&folder, &["commit", "-q", "-am", "Check the password"]);
    let again = w
        .reach(|reach| changes::push_question_in(&w.root, WS, &slug, &closing, reach))
        .expect("the second push question");
    w.fake
        .pushed_by_path(|| {
            w.reach(|reach| {
                changes::push_in(
                    &w.root,
                    WS,
                    &slug,
                    again.destinations.clone(),
                    &closing,
                    reach,
                )
            })
        })
        .expect("the second push");
    let handed = w.pushed(&again.destinations, &folder);
    assert_eq!(handed.len(), 1, "{handed:?}");
    assert!(
        matches!(w.cached(&branch), Some(Request::Open { number, .. }) if number == request),
        "a re-push keeps the open request: {:?}",
        w.cached(&branch)
    );
    let pulls = w.api("GET", &format!("pulls?state=all&head=acme:{branch}"), None);
    assert_eq!(
        pulls.as_array().unwrap().len(),
        1,
        "still one request: {pulls}"
    );

    // 8. Merged on the forge: the issue closes, and the next fill shows it closed. The merge
    //    watch forgets the branch's answer on the list change that names it.
    w.api(
        "PUT",
        &format!("pulls/{request}/merge"),
        Some(&json!({"merge_method": "merge"})),
    );
    let issue = w.api("GET", &format!("issues/{number}"), None);
    assert_eq!(issue["state"], "closed", "{issue}");
    assert_eq!(issue["state_reason"], "completed", "{issue}");
    w.requests
        .forget(&w.requests.key_of(WS, REPO, &branch).unwrap());
    w.fill();
    let row = w.row(number, &[w.chat(&folder)]);
    assert_eq!(row.state, WorkState::Closed, "{row:?}");
    assert_eq!(
        row.chats[0].request, None,
        "a merged request is no open one"
    );

    assert!(w.fake.unknown().is_empty(), "{:?}", w.fake.unknown());
}
