// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **From an issue to its merged merge request, on GitLab's fake** (W17a, a step to #740's
//! acceptance): the twin of GitHub's journey ([`super::journey`]). An issue of `group/proj` on the
//! fake forge's GitLab side (F2) is listed in the Work view, Start a chat on this cuts its branch
//! and starts the chat there, the chat commits, the window's Push opens the merge request with
//! `Closes #n` in its block, and the card shows the chat running, its merge request open by its
//! iid, its pipeline running and then failed, and that it needs the person. Merging on the forge
//! closes the issue, and the card shows the issue closed.
//!
//! Each step is the window's own code over the fake's answers, asked in-process as GitHub's
//! journey asks them, and what stands in is what stands in there. GitLab's CI is scripted rather
//! than started by the push: the fake's GitLab runs no pipeline of its own, so the test scripts
//! one at the pushed tip ([`FakeForge::gitlab_pipeline`]) and fails its job
//! ([`FakeForge::gitlab_finish_job`]), as a runner would. The window's run of this journey is
//! W17b's, on #9501's server.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use fake_forge::FakeForge;
use purlis_core::finished::{Forges, RequestCache, answered};
use purlis_core::forge::backend::{About, ItemPage, Since};
use purlis_core::forge::budget::VirtualClock;
use purlis_core::forge::http::{self, ApiRoot};
use purlis_core::forge::poll::WatchKey;
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Account, Forge, ForgeError, RepoRecord};
use purlis_core::hookwire::{Conversation, Report};
use purlis_core::reposmodel::{NeedsRead, RecordedCi, open_request};
use purlis_core::state::{Board, Detail, Event, State};
use purlis_core::work::log::{Op, append};
use serde_json::{Value, json};

use super::journey::{OverTheFake, git};
use crate::changes::{self, Reach};
use crate::workcache::{Fill, Reads};
use crate::workmodel::{self, OpenChat, WorkChat, WorkRow, WorkState, live};
use crate::workstart::*;

/// The workspace, and the name of its clone of `group/proj`.
const WS: &str = "alpha";
const REPO: &str = "proj";
/// The project, as the fake's GitLab serves it, and its API path.
const PROJECT: &str = "group/proj";
const API: &str = "https://gitlab.com/api/v4/projects/group%2Fproj";
/// The chat's id, and its session in this run.
const CHAT: &str = "01K6H10000AAAAAAAAAAAAAAAA";
const SESSION: u32 = 7;
const DEVICE: &str = "01K6H0Z8Y3V1N3G4QK0A9T5B7C";
/// The wall clock the fill reads: 2026-01-01T00:00:00Z, where the fake's own clock starts.
const START: u64 = 1_767_225_600_000;

/// **The fake's GitLab, counting each endpoint's calls**: the path after the project's, up to
/// its query (`milestones`, `issues_statistics`, `issues`), or the whole path for one that is not
/// under it.
struct Counted {
    over: Arc<OverTheFake>,
    calls: Mutex<BTreeMap<String, u32>>,
}

impl Counted {
    /// The calls made of each endpoint since the last `taken`, which starts them again.
    fn taken(&self) -> BTreeMap<String, u32> {
        std::mem::take(&mut *self.calls.lock().unwrap())
    }
}

impl Transport for Counted {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let (_, url, _) = http::request_for(&ApiRoot::of(forge.kind, &forge.host), call)
            .map_err(NoAnswer::Missing)?;
        let path = url.split('?').next().unwrap_or_default();
        let endpoint = path
            .split_once("projects/group%2Fproj/")
            .map_or(path, |(_, endpoint)| endpoint)
            .to_owned();
        *self.calls.lock().unwrap().entry(endpoint).or_default() += 1;
        self.over.send(forge, call)
    }

    fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError> {
        self.over.check_auth(forge)
    }
}

/// The fill's reads, over the fake's GitLab, each call counted.
struct FillOverTheFake(Arc<Counted>);

impl FillOverTheFake {
    fn gitlab(&self) -> Box<dyn ForgeBackend> {
        Forge {
            kind: Kind::GitLab,
            host: "gitlab.com".into(),
        }
        .backend_over(self.0.clone())
    }
}

impl Reads for FillOverTheFake {
    fn about(&self, key: &WatchKey, caller: &Caller) -> Result<About, ForgeError> {
        self.gitlab().about(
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
        self.gitlab().list(caller, &key.path, since)
    }

    fn milestones(
        &self,
        key: &WatchKey,
        caller: &Caller,
    ) -> Result<purlis_core::forge::backend::Milestones, ForgeError> {
        self.gitlab().milestone_progress(caller, &key.path, true)
    }
}

fn gitlab(over: &Arc<OverTheFake>) -> Box<dyn ForgeBackend> {
    Forge {
        kind: Kind::GitLab,
        host: "gitlab.com".into(),
    }
    .backend_over(over.clone())
}

/// **The journey's world**, as GitHub's, with the clone's `origin` naming gitlab.com.
struct World {
    _dir: tempfile::TempDir,
    fake: Arc<FakeForge>,
    over: Arc<OverTheFake>,
    counted: Arc<Counted>,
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
                "https://gitlab.com/group/proj.git",
            ],
        );
        git(&clone, &["config", "user.name", "Fixture"]);
        git(&clone, &["config", "user.email", "fixture@example.invalid"]);
        git(&clone, &["config", "commit.gpgsign", "false"]);
        let cache = ItemCache::at(top.join("item-cache"));
        let counted = Arc::new(Counted {
            over: over.clone(),
            calls: Mutex::default(),
        });
        let fill = Fill::new(
            ItemCache::at(top.join("item-cache")),
            Arc::new(FillOverTheFake(counted.clone())),
            Arc::new(VirtualClock::new(START, 0)),
        );
        let requests = RequestCache::empty();
        requests.bind(WS, REPO, Kind::GitLab, "gitlab.com", PROJECT);
        World {
            _dir: dir,
            fake,
            over,
            counted,
            root,
            cache,
            fill,
            board: Board::new(),
            requests,
        }
    }

    fn api(&self, method: &str, path: &str, body: Option<&Value>) -> Value {
        self.over.json(method, &format!("{API}/{path}"), body)
    }

    /// One round of the fill, as the merge watch's read of `group/proj` makes it: the most
    /// calls its next round may make.
    fn fill(&self) -> u32 {
        self.fill.round(&WatchKey {
            account: Account {
                kind: Kind::GitLab,
                host: "gitlab.com".into(),
                login: "tanuki".into(),
            },
            path: PROJECT.into(),
        })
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
    /// of the fake's `by_head` on a miss, and the pipeline GitLab reports at the branch, as
    /// `glrefresh` records it.
    fn reading(&self, branch: &str) -> NeedsRead {
        let over = self.over.clone();
        let ask = move |_: &str, _: &str, branch: &str| {
            answered(
                Kind::GitLab,
                gitlab(&over).by_head(&Caller::window().background(), PROJECT, branch),
            )
        };
        Forges::cached(&ask, &self.requests).ask(WS, REPO, branch);
        let backend = gitlab(&self.over);
        let caller = Caller::window().background();
        let change = backend
            .open_on_branch(&caller, PROJECT, branch)
            .ok()
            .and_then(|value| purlis_core::glrefresh::change_or_none(value.as_ref()));
        let ci = backend
            .ci_at(&caller, PROJECT, branch)
            .expect("the fake answers the pipeline at the branch");
        NeedsRead {
            request: open_request(&self.requests, WS, REPO, branch),
            ci: Some(RecordedCi {
                state: ci.word,
                request: change,
                at: "2026-01-01T00:00:00Z".parse().unwrap(),
                head: ci.at,
            }),
            tip: purlis_core::glrefresh::tip_of(
                &self.root.join("workspaces").join(WS).join(REPO),
                branch,
            ),
            ..NeedsRead::default()
        }
    }

    /// The chat as `open_chats` hands it.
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

    /// The Work view's row for issue `iid`, as the model draws it with `chats` open.
    fn row(&self, iid: u64, chats: &[OpenChat]) -> WorkRow {
        let places = BTreeSet::from([Place::gitlab("gitlab.com", PROJECT).unwrap()]);
        let (repos, links) = workmodel::read(&self.root, &self.cache, &places);
        let model = workmodel::model(WS, &repos, &links, chats);
        let key = format!("gitlab:gitlab.com/{PROJECT}#{iid}");
        model
            .rows
            .into_iter()
            .find(|row| row.key == key)
            .unwrap_or_else(|| panic!("no row for {key}"))
    }

    fn card(&self, iid: u64, folder: &Path) -> WorkChat {
        let row = self.row(iid, &[self.chat(folder)]);
        assert_eq!(row.chats.len(), 1, "{row:?}");
        row.chats.into_iter().next().unwrap()
    }
}

/// The card's live state: running, its merge request, its pipeline red, needs you.
fn shown(card: &WorkChat) -> (bool, Option<u64>, bool, bool) {
    (card.running, card.request, card.ci_red, card.needs_you)
}

#[test]
fn an_issue_started_on_gitlab_is_pushed_with_closes_and_merging_its_merge_request_closes_it() {
    let mut w = World::new();

    // 1. A test issue, listed in the Work view, on GitLab, once the fill has read it.
    let issue = w.api(
        "POST",
        "issues",
        Some(&json!({"title": "Fix the login page"})),
    );
    let iid = issue["iid"].as_u64().unwrap();
    let key = format!("gitlab:gitlab.com/{PROJECT}#{iid}");
    w.fill();
    let row = w.row(iid, &[]);
    assert_eq!(row.state, WorkState::Open, "{row:?}");
    assert_eq!(row.forge, crate::changes::ForgeKind::Gitlab);
    assert_eq!(row.title, "Fix the login page");
    assert!(row.chats.is_empty(), "{row:?}");

    // 2. Start a chat on this: planned from the cache, the issue's branch cut in the clone, the
    //    chat started in its folder, the branch put in a change, the chat linked.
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
    assert_eq!(branch, format!("{iid}-fix-the-login-page"));
    assert_eq!(start.start.closing_line(), format!("Closes #{iid}"));
    let (folder, said) = crate::worktrees::on_a_branch_as(
        &w.root,
        None,
        Some(&start.clone),
        purlis_core::chatpiece::Naming::Exactly(branch.clone()),
        true,
        |cwd, _| Ok(cwd.expect("the chat starts in the branch's folder")),
    )
    .expect("the issue's branch is cut");
    assert!(!said.is_empty());
    w.board.opened(SESSION, None, None);
    let slug = registered(
        &w.root,
        WS,
        &start.repo,
        &branch,
        &start.title,
        "Fixture",
        "2026-01-01T00:00:00Z".parse().unwrap(),
    )
    .expect("the started branch is in a change");
    append(
        &w.root,
        WS,
        DEVICE,
        "2026-01-01T00:00:00Z".parse().unwrap(),
        &Op::link_chat(TrackerKey::parse(&key).unwrap(), CHAT),
    )
    .unwrap();

    // 3. The chat is on the issue's branch, and its card is on the row.
    let card = w.card(iid, &folder);
    assert_eq!(card.branch.as_deref(), Some(branch.as_str()));
    assert_eq!(shown(&card), (false, None, false, false));

    // 4. The chat works and commits: the card shows it running.
    w.heard(Event::UserPromptSubmit);
    std::fs::write(folder.join("login.rs"), "pub fn login() {}\n").unwrap();
    git(&folder, &["add", "login.rs"]);
    git(&folder, &["commit", "-q", "-m", "Fix the login page"]);
    assert_eq!(shown(&w.card(iid, &folder)), (true, None, false, false));

    // 5. The window's Push: its question names the closing before the yes, and the yes opens
    //    the merge request with it in its block, once.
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
    let closes = format!("Closes #{iid}");
    assert_eq!(
        question.destinations[0].closes.as_deref(),
        Some(closes.as_str())
    );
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
    changes::asked_again(&w.requests, WS, &question.destinations);
    let mrs = w.api(
        "GET",
        &format!("merge_requests?state=all&source_branch={branch}"),
        None,
    );
    let mrs = mrs.as_array().unwrap();
    assert_eq!(mrs.len(), 1, "one merge request from the branch: {mrs:?}");
    let mr = mrs[0]["iid"].as_u64().unwrap();
    let description = mrs[0]["description"].as_str().unwrap_or_default();
    assert_eq!(description.matches(&closes).count(), 1, "{description}");

    // 6. The card: running with its merge request open by its iid; its pipeline running is not
    //    red, and once its job fails, the pipeline is.
    assert_eq!(shown(&w.card(iid, &folder)), (true, Some(mr), false, false));
    let pipeline = w.fake.gitlab_pipeline(&branch, &[("test", "running", "")]);
    assert_eq!(shown(&w.card(iid, &folder)), (true, Some(mr), false, false));
    w.fake
        .gitlab_finish_job(pipeline.jobs[0], "failed", "1 test failed\n");
    assert_eq!(
        shown(&w.card(iid, &folder)),
        (true, Some(mr), true, false),
        "the folder's reading: {:?}; the fake was asked what it does not know: {:?}",
        w.reading(&branch),
        w.fake.unknown()
    );

    // 7. The chat's turn ends on the person: it needs them.
    w.heard(Event::Stop);
    assert_eq!(shown(&w.card(iid, &folder)), (false, Some(mr), true, true));

    // 8. Merged on the forge: GitLab closes the issue its description names, and the next fill
    //    shows it closed.
    w.api("PUT", &format!("merge_requests/{mr}/merge"), None);
    let issue = w.api("GET", &format!("issues/{iid}"), None);
    assert_eq!(issue["state"], "closed", "{issue}");
    w.requests
        .forget(&w.requests.key_of(WS, REPO, &branch).unwrap());
    w.fill();
    let row = w.row(iid, &[w.chat(&folder)]);
    assert_eq!(row.state, WorkState::Closed, "{row:?}");
    assert_eq!(
        row.chats[0].request, None,
        "a merged merge request is no open one"
    );

    assert!(w.fake.unknown().is_empty(), "{:?}", w.fake.unknown());
}

/// #9553's review: **the reads a fill's round answers cover the calls GitLab's milestone read
/// really makes.** A project with more active milestones than are counted, and closed ones,
/// costs its list and one `issues_statistics` call for each of the first
/// [`MILESTONE_COUNTS`](purlis_core::forge::backend::MILESTONE_COUNTS) active ones, and no more:
/// the round before it answered at least that.
#[test]
fn a_rounds_answered_reads_cover_the_calls_of_gitlabs_milestone_read() {
    use purlis_core::forge::backend::MILESTONE_COUNTS;
    let w = World::new();
    let active = MILESTONE_COUNTS + 5;
    for n in 0..active + 3 {
        let made = w.api(
            "POST",
            "milestones",
            Some(&json!({"title": format!("M{n}")})),
        );
        if n >= active {
            let id = made["id"].as_u64().unwrap();
            w.api(
                "PUT",
                &format!("milestones/{id}"),
                Some(&json!({"state_event": "close"})),
            );
        }
    }
    w.api(
        "POST",
        "issues",
        Some(&json!({"title": "Fix the login page"})),
    );
    w.counted.taken();

    // The first round of the run reads the milestones, then a page that holds the issue: the
    // next round reads them again, and is paced for it.
    let answered = w.fill();
    let first = w.counted.taken();
    assert_eq!(first.get("milestones"), Some(&1), "{first:?}");
    assert_eq!(
        first.get("issues_statistics"),
        Some(&u32::try_from(MILESTONE_COUNTS).unwrap()),
        "only the first active milestones are counted: {first:?}"
    );

    w.fill();
    let next = w.counted.taken();
    assert_eq!(
        next.get("issues_statistics"),
        Some(&u32::try_from(MILESTONE_COUNTS).unwrap()),
        "the round after a changed page reads the milestones again: {next:?}"
    );
    let made: u32 = next.values().sum();
    assert!(
        made <= answered,
        "the round answered {answered} reads, and the next made {made}: {next:?}"
    );
}
