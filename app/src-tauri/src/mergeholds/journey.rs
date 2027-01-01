// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat's held enqueue, on GitHub's fake** (#9728): the forge route hands the app a pinned
//! `enqueuePullRequest` it held, the app reads the request from the fake forge
//! (`crates/fake-forge`) and raises its ask, the chat's 403 names that ask as its row in Asks
//! draws it, and the person's press puts the request in the fake's merge queue. A request the
//! fake says conflicts with its base is answered with the conflict, and nobody is asked. A press
//! the forge refuses says why, and the ask still waits; a press of a request that conflicts
//! with its base since it was asked says so in purlis's words and puts the ask away (#9845).
//!
//! Each step is the app's own code over the fake's answers, asked in-process through a transport
//! that sends each call as the native one would ([`http::request_for`]), so nothing binds a
//! socket.
//!
//! **What stands in, and where what it skips is tested instead:**
//!
//! | Stood in | Skipped | Covered by |
//! |---|---|---|
//! | The route's hand-off: [`super::answer_within`] with the request [`Requested::land_of`] makes, read within the route's wait | the proxy's reading of the GraphQL document and its node id | `crates/purlis-core/tests/it/a_chats_graphql_merge_or_enqueue_is_held_with_an_ask_that_names_it.rs` |
//! | The project: [`Journey`], whose forge is the fake | the app's `Held`, its rate and its Chat log | `super::tests` |
//! | The window's press: [`super::reread`] then [`super::press`], as `pressed_in` runs them | the press's digest and the window's proof | `super::tests::a_press_that_hands_back_a_stale_digest_merges_nothing_though_the_core_holds_the_same_facts` |

use std::collections::BTreeMap;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use fake_forge::FakeForge;
use purlis_core::eventlog::stops::Stop;
use purlis_core::forge::backend::ForgeBackend;
use purlis_core::forge::http::{self, ApiRoot};
use purlis_core::forge::pr::{Changes, Landing, Repo as OnForge};
use purlis_core::forge::proxy::listener::{Upstream, UpstreamRequest};
use purlis_core::forge::transport::{Call, NoAnswer, Reply, Transport};
use purlis_core::forge::{Forge, ForgeError};
use purlis_core::heldact::Requested;
use purlis_core::hookwire::{Answer, MergeAsk};
use purlis_core::mergehold::{self, HeadSha, LandAs, MergeKey, Repo, Reread, TheLock};
use serde_json::{Value, json};

use super::{MergeHolds, MovingHeads, Project, answer_within};

/// The chat whose route held the enqueue.
const SESSION: u32 = 7;
/// Its lasting id (ADR 0066), which a restart keeps though its number changes (#9957).
const SESSION_ID: &str = "01JFB7AAAAAAAAAAAAAAAAAAAA";
/// Another chat of the project, which asks for the same request in some journeys (#9957).
const OTHER: u32 = 8;
const OTHER_ID: &str = "01JFB8BBBBBBBBBBBBBBBBBBBB";
const REPO: &str = "acme/app";

/// The fake, asked in-process as the native transport would ask github.com.
pub(crate) struct OverTheFake(pub(crate) Arc<FakeForge>);

impl OverTheFake {
    pub(crate) fn ask(&self, method: &str, url: &str, body: Option<&Value>) -> (u16, String) {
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

/// The fake, with every read of a base's rules counted by its path in the repo (#10800).
struct Counted {
    over: Arc<OverTheFake>,
    rules: Mutex<BTreeMap<String, u32>>,
}

impl Transport for Counted {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        let (_, url, _) = http::request_for(&ApiRoot::of(forge.kind, &forge.host), call)
            .map_err(NoAnswer::Missing)?;
        let path = url.split('?').next().unwrap_or_default();
        if let Some((_, path)) = path.split_once("repos/acme/app/")
            && ["rules", "branches/main"]
                .iter()
                .any(|of| path.starts_with(of))
        {
            *self
                .rules
                .lock()
                .unwrap()
                .entry(path.to_owned())
                .or_default() += 1;
        }
        self.over.send(forge, call)
    }

    fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError> {
        self.over.check_auth(forge)
    }
}

pub(crate) fn git(dir: &Path, args: &[&str]) {
    let mut git = std::process::Command::new("git");
    git.current_dir(dir)
        .args(args)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    let done = purlis_core::forklock::output(&mut git).expect("git runs");
    assert!(done.status.success(), "git {args:?}: {done:?}");
}

/// **The journey's project**: one clone of the fake's `acme/app`, which its inventory lists, and
/// the merge holds, with every forge read made of the fake.
struct Journey {
    _dir: tempfile::TempDir,
    fake: Arc<FakeForge>,
    over: Arc<OverTheFake>,
    counted: Arc<Counted>,
    root: PathBuf,
    clone: PathBuf,
    holds: MergeHolds,
    /// Where the holds keep the requests in a merge queue, so a restart reads them back (#9957).
    kept: purlis_core::mergequeued::Store,
    /// The chats open now, by number and lasting id.
    open: Mutex<Vec<(u32, String)>>,
    /// What the chat's Chat log was told, in order.
    recorded: Mutex<Vec<Stop>>,
    /// What each chat was told on its next turn, in order.
    told: Mutex<Vec<(u32, purlis_core::askoutcome::Outcome)>>,
    /// How many of the next reads of the repo's lock the forge fails (#10785).
    lock_fails: Mutex<u32>,
    /// How many reads of which checks the base requires fail from now, as a broken connection does.
    required_fails: Mutex<u32>,
    /// Why the forge refuses to say which checks a base requires, where it does.
    required_refused: Mutex<Option<String>>,
    /// Whether only a commit status, of no known app, passed `gate`, whose rule names an app, and
    /// the sign-in can bypass that rule.
    status_alone: Mutex<bool>,
    /// How many reads asked for the lock and for which checks the base requires.
    rules_read: Mutex<u32>,
}

impl Journey {
    fn new() -> Journey {
        let dir = tempfile::tempdir().unwrap();
        let top = std::fs::canonicalize(dir.path()).unwrap();
        let fake = FakeForge::new(&top);
        fake.merge_queue().require("main");
        let over = Arc::new(OverTheFake(fake.clone()));
        let root = top.join("project");
        let clone = root.join("repos").join("app");
        std::fs::create_dir_all(&clone).unwrap();
        git(&clone, &["init", "-q"]);
        git(
            &clone,
            &["remote", "add", "origin", "https://github.com/acme/app.git"],
        );
        let inventory = purlis_core::inventory::path(&root);
        std::fs::create_dir_all(inventory.parent().unwrap()).unwrap();
        let row = json!({"path_with_namespace": REPO, "forge": "github",
                         "web_url": "https://github.com/acme/app"});
        std::fs::write(inventory, json!({"repos": [row]}).to_string()).unwrap();
        let kept = purlis_core::mergequeued::Store::at(top.join("merge-queued"));
        Journey {
            _dir: dir,
            fake,
            counted: Arc::new(Counted {
                over: over.clone(),
                rules: Mutex::default(),
            }),
            over,
            holds: MergeHolds::kept(Some(kept.clone()), &root, MovingHeads::default()),
            kept,
            root,
            clone,
            open: Mutex::new(vec![
                (SESSION, SESSION_ID.to_owned()),
                (OTHER, OTHER_ID.to_owned()),
            ]),
            recorded: Mutex::default(),
            told: Mutex::default(),
            lock_fails: Mutex::default(),
            required_fails: Mutex::default(),
            required_refused: Mutex::default(),
            status_alone: Mutex::default(),
            rules_read: Mutex::default(),
        }
    }

    /// **The app restarts** (#9957): the holds are read back from where they were kept, and the
    /// chats open now are `open`, each by its number in the new run and its lasting id. What
    /// the chats were told before is forgotten.
    fn restarted(&mut self, open: &[(u32, &str)]) {
        self.holds = MergeHolds::kept(Some(self.kept.clone()), &self.root, MovingHeads::default());
        *self.open.lock().unwrap() = open
            .iter()
            .map(|(session, id)| (*session, (*id).to_owned()))
            .collect();
        self.told.lock().unwrap().clear();
    }

    /// The forge's merge queue writes its group and, with no checks to wait for, merges it.
    fn queue_merges(&self, number: u64) -> String {
        for _ in 0..3 {
            self.fake
                .clock()
                .advance(std::time::Duration::from_secs(60));
            let _ = self.queued();
        }
        assert!(self.queued().is_empty(), "the queue merged it");
        self.worked_out(number)["merge_commit_sha"]
            .as_str()
            .expect("the fake names the merge commit")
            .to_owned()
    }

    fn backend(&self, on: &OnForge) -> Box<dyn ForgeBackend> {
        on.forge.backend_over(self.counted.clone())
    }

    /// A pull request into main from a branch that writes `parser.rs`, and its head. The fake
    /// works out whether it merges at the first read after its clock moves, as GitHub does.
    fn a_pull_request(&self) -> (u64, String) {
        let head = self
            .fake
            .push_from_elsewhere("parser", "parser.rs", "fn parse() {}\n");
        let body = json!({"head": "parser", "base": "main", "title": "Add the parser"});
        let (status, out) = self.over.ask(
            "POST",
            "https://api.github.com/repos/acme/app/pulls",
            Some(&body),
        );
        assert_eq!(status, 201, "{out}");
        let number = serde_json::from_str::<Value>(&out).unwrap()["number"]
            .as_u64()
            .unwrap();
        (number, head)
    }

    /// Main moves in a way that conflicts with the pull request's branch.
    fn main_conflicts(&self) {
        self.fake
            .push_from_elsewhere("main", "parser.rs", "fn parse() { todo!() }\n");
    }

    /// The fake works out whether request `number` merges: a read asks, the clock moves, and the
    /// next read answers.
    fn worked_out(&self, number: u64) -> Value {
        let url = format!("https://api.github.com/repos/acme/app/pulls/{number}");
        self.over.ask("GET", &url, None);
        self.fake.clock().advance(std::time::Duration::from_secs(1));
        serde_json::from_str(&self.over.ask("GET", &url, None).1).unwrap()
    }

    /// The enqueue of request `number` pinned to `head`, as the forge route hands it over.
    fn enqueue(&self, number: u64, head: &str) -> (Answer, String) {
        self.enqueue_by(SESSION, number, head)
    }

    /// [`Self::enqueue`], held on chat `session`'s route.
    fn enqueue_by(&self, session: u32, number: u64, head: &str) -> (Answer, String) {
        let Requested::Merge(request) = Requested::land_of(
            Repo::try_from(REPO).unwrap(),
            number,
            LandAs::Enqueue,
            HeadSha::try_from(head.to_owned()).unwrap(),
        ) else {
            unreachable!("a land is a merge request")
        };
        let ask = MergeAsk {
            chat: session,
            request: request.clone(),
            cwd: self.clone.display().to_string(),
        };
        let answer = answer_within(
            self,
            &ask,
            mergehold::THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN,
            None,
        );
        let said = super::route_said(&request, &answer);
        (answer, said)
    }

    /// The person's press of the ask's Enqueue, as the window makes it: the ask is read once
    /// more, then pressed with what its row showed.
    fn pressed(&self, number: u64, head: &str) -> Result<(), String> {
        let number = u32::try_from(number).unwrap();
        super::reread(self, SESSION, REPO, number, head, Reread::AsksOnceMore)?;
        let seen = self.holds.every()[0].facts.ruleset.seen();
        let backend_of = |on: &OnForge| self.backend(on);
        super::press(
            &self.holds,
            SESSION,
            REPO,
            number,
            head,
            seen,
            &backend_of,
            &|| {},
            &|key, base| super::put_away_for_a_conflict(self, SESSION, key, base),
        )
        .map(|_| ())
        .map_err(|refused| refused.said)
    }

    /// The press of the ask's Enqueue as the window's command runs it, digest and all, so the
    /// chat is told what it did (#9920).
    fn pressed_as_the_window(&self, number: u64, head: &str) -> Result<(), String> {
        self.pressed_by_the_window_for(SESSION, number, head)
    }

    /// [`Self::pressed_as_the_window`], on chat `session`'s ask.
    fn pressed_by_the_window_for(
        &self,
        session: u32,
        number: u64,
        head: &str,
    ) -> Result<(), String> {
        let number = u32::try_from(number).unwrap();
        super::reread(self, session, REPO, number, head, Reread::AsksOnceMore)?;
        let waits = self
            .holds
            .every()
            .into_iter()
            .find(|one| one.session == session)
            .expect("the chat's ask waits");
        let backend_of = |on: &OnForge| self.backend(on);
        super::pressed_in(
            self,
            session,
            REPO,
            number,
            head,
            waits.facts.ruleset.seen(),
            &waits.facts.digest(waits.act),
            &backend_of,
        )
        .map(|_| ())
    }

    /// `main` requires `gate`, which passes `gate_takes` seconds into the pull request's CI. A
    /// job no rule requires, `lint`, ends as `lint` says, `lint_takes` seconds in (#10785).
    fn main_requires_gate(&self, gate_takes: u64, lint: fake_forge::Conclusion, lint_takes: u64) {
        let takes = std::time::Duration::from_secs;
        self.fake.rules().protect("main");
        self.fake.rules().require_check("main", "gate");
        self.fake.ci().on_push(
            "parser",
            fake_forge::Plan::new("CI")
                .queued_for(takes(0))
                .job(fake_forge::Job::new("lint", lint).takes(takes(lint_takes)))
                .job(
                    fake_forge::Job::new("gate", fake_forge::Conclusion::Success)
                        .takes(takes(gate_takes)),
                ),
        );
    }

    fn wait(&self, secs: u64) {
        self.fake
            .clock()
            .advance(std::time::Duration::from_secs(secs));
    }

    /// The pull request's row in Asks, as the window is sent it.
    fn row(&self) -> Value {
        serde_json::to_value(crate::asking::merge_hold(&self.holds.every()[0])).unwrap()
    }

    /// The answers the row offers, by id.
    fn offers(&self) -> Vec<String> {
        crate::asking::merge_hold(&self.holds.every()[0])
            .options
            .into_iter()
            .map(|one| one.id)
            .collect()
    }

    /// The person's yes to the question asked of `shown`, as the window sends it: with the
    /// ruleset and the digest its row showed, and no other read.
    fn says_yes_to(&self, shown: &mergehold::Waits) -> Result<(), String> {
        let backend_of = |on: &OnForge| self.backend(on);
        super::pressed_in(
            self,
            shown.session,
            REPO,
            u32::try_from(shown.key.number).unwrap(),
            shown.key.head.as_str(),
            shown.facts.ruleset.seen(),
            &shown.facts.digest(shown.act),
            &backend_of,
        )
        .map(|_| ())
    }

    /// **How many presses the person makes until request `number` is in the merge queue**
    /// (#10785): Enqueue, then the yes to what it asks, then a few minutes pass with the app
    /// watching the ask. Where it is not queued by then the person starts again, three times at
    /// most. `between` happens once, between the first Enqueue and its yes. Beside the count is
    /// every refusal the person read.
    fn presses_until_queued(
        &self,
        number: u64,
        head: &str,
        between: impl FnOnce(&Self),
    ) -> (Option<usize>, Vec<String>) {
        let mut between = Some(between);
        let mut presses = 0;
        let mut refusals = Vec::new();
        for _ in 0..3 {
            presses += 1;
            let asked = u32::try_from(number).unwrap();
            if let Err(said) = super::reread(self, SESSION, REPO, asked, head, Reread::AsksOnceMore)
            {
                refusals.push(said);
            } else {
                let shown = self.holds.every().remove(0);
                if let Some(between) = between.take() {
                    between(self);
                }
                presses += 1;
                if let Err(said) = self.says_yes_to(&shown) {
                    refusals.push(said);
                }
            }
            for _ in 0..4 {
                if self.queued() == [number] {
                    return (Some(presses), refusals);
                }
                self.wait(60);
                super::watched_once(self);
            }
        }
        (None, refusals)
    }

    /// What the chat was told, in turn: every telling is of the journey's request.
    fn told(&self, number: u64) -> Vec<purlis_core::askoutcome::Answer> {
        self.told_to(SESSION, number)
    }

    /// What chat `session` was told, in turn: every telling is of the journey's request.
    fn told_to(&self, session: u32, number: u64) -> Vec<purlis_core::askoutcome::Answer> {
        self.told
            .lock()
            .unwrap()
            .iter()
            .filter(|(chat, _)| *chat == session)
            .map(|(_, outcome)| {
                assert_eq!(
                    outcome.about,
                    purlis_core::askoutcome::About::Merge {
                        repo: REPO.to_owned(),
                        number
                    }
                );
                outcome.answer.clone()
            })
            .collect()
    }

    fn queued(&self) -> Vec<u64> {
        self.fake
            .merge_queue()
            .entries("main")
            .iter()
            .map(|entry| entry.pr)
            .collect()
    }
}

impl Project for Journey {
    fn root(&self) -> &Path {
        &self.root
    }
    fn is_open(&self, chat: u32) -> bool {
        self.open
            .lock()
            .unwrap()
            .iter()
            .any(|(open, _)| *open == chat)
    }
    fn id_of(&self, chat: u32) -> Option<String> {
        let open = self.open.lock().unwrap();
        open.iter()
            .find(|(open, _)| *open == chat)
            .map(|(_, id)| id.clone())
    }
    fn session_of_id(&self, id: &str) -> Option<u32> {
        let open = self.open.lock().unwrap();
        open.iter()
            .find(|(_, open)| open == id)
            .map(|(chat, _)| *chat)
    }
    fn allow(&self, _chat: u32) -> Result<(), String> {
        Ok(())
    }
    fn holds(&self) -> &MergeHolds {
        &self.holds
    }
    /// Its records read, and hold nothing of any request.
    fn recorded(
        &self,
        _on: &OnForge,
        _number: u64,
        _at: &purlis_core::forge::pr::HeadAt,
        _judging: super::Judging,
    ) -> Option<mergehold::Recorded> {
        Some(mergehold::Recorded::default())
    }
    fn read(
        &self,
        on: &OnForge,
        number: u64,
        within: std::time::Duration,
        lock: TheLock,
    ) -> Result<mergehold::Read, String> {
        let mut read = mergehold::read_with(
            Arc::from(self.backend(on)),
            &on.path,
            number,
            within,
            crate::sandboxing::now_secs(),
            lock,
        )?;
        let mut fails = self.lock_fails.lock().unwrap();
        if lock != TheLock::Skipped && *fails > 0 {
            *fails -= 1;
            read.facts.ruleset = mergehold::Ruleset::NotYet("the forge did not answer".to_owned());
            read.facts.gaps = String::new();
        }
        let mut fails = self.required_fails.lock().unwrap();
        if lock != TheLock::Skipped && *fails > 0 {
            *fails -= 1;
            read.facts.required = purlis_core::forge::checks::Required::Unread;
        }
        if lock != TheLock::Skipped {
            *self.rules_read.lock().unwrap() += 1;
            if let Some(why) = self.required_refused.lock().unwrap().clone() {
                read.facts.required = purlis_core::forge::checks::Required::Refused(why);
            }
            read.facts.skips_checks = Some(*self.status_alone.lock().unwrap());
        }
        if *self.status_alone.lock().unwrap() {
            for check in &mut read.facts.checks.each {
                check.app = None;
            }
            if let purlis_core::forge::checks::Required::Named(named) = &mut read.facts.required {
                named.iter_mut().for_each(|one| one.app = Some(7));
            }
        }
        Ok(read)
    }
    fn record(&self, _chat: u32, stop: Stop) {
        self.recorded.lock().unwrap().push(stop);
    }
    fn keep_update(&self, _chat: Option<u32>, _key: String, _says: String) {}
    fn tell_chat(&self, chat: u32, outcome: purlis_core::askoutcome::Outcome) {
        self.told.lock().unwrap().push((chat, outcome));
    }
    fn moved(&self) {}
    fn queue_unread_moved(&self, _refused: Option<super::QueuedUnread>) {}
    fn changes(&self, _on: &OnForge, _base: &str, _head: &str) -> Result<Changes, String> {
        Err("this journey views no changes".to_owned())
    }
    fn commits(&self, _on: &OnForge, _from: &HeadSha, _to: &HeadSha) -> Option<u32> {
        None
    }
    fn landed(&self, on: &OnForge, key: &MergeKey) -> Option<Landing> {
        mergehold::landed(self.backend(on).as_ref(), &on.path, key)
    }
    fn merge_commit(&self, on: &OnForge, key: &MergeKey) -> Option<String> {
        super::merge_commit_of(self.backend(on).as_ref(), &on.path, key.number)
    }
    fn tell_merged_after(&self, session: u32, key: &MergeKey, on: &OnForge) {
        super::tell_merged(self, session, key, on);
    }
    fn read_landing(&self, on: &OnForge, key: &MergeKey) -> mergehold::LandedRead {
        mergehold::LandedRead::start(Arc::from(self.backend(on)), &on.path, key)
    }
    fn landed_within(
        &self,
        read: &mergehold::LandedRead,
        within: std::time::Duration,
    ) -> Option<Option<Landing>> {
        read.within(within)
    }
}

/// #9728: a pinned enqueue the route held raises one ask, listed in Asks with the request's
/// number, repo and head; the chat's 403 names that ask in the row's own words; and the person's
/// press of Enqueue puts the request in the fake's merge queue at that head.
#[test]
fn a_held_enqueue_is_named_in_its_403_listed_in_asks_and_queued_by_the_persons_press() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    assert_eq!(journey.worked_out(number)["mergeable_state"], "clean");

    let (answer, said) = journey.enqueue(number, &head);

    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    let waits = journey.holds.every();
    assert_eq!(waits.len(), 1, "one ask waits on the person");
    let row = crate::asking::merge_hold(&waits[0]);
    assert_eq!(row.session, SESSION);
    assert_eq!(
        row.says,
        format!(
            "Enqueue request {number} of acme/app at {} in the merge queue?",
            &head[..12]
        ),
        "the row names the request, its repo and its head"
    );
    // #9752: one sentence that the person is asked, then the naming; never "in Asks" twice.
    // #9782: that sentence keeps the hook's rule for a pinned request.
    assert_eq!(
        said,
        format!(
            "purlis holds merge-queue entries. It has asked the person; putting it in the merge \
             queue happens when they approve it in Asks; don't merge or queue it another way, and \
             if a push moves its head, ask again pinned to it. The ask in Asks reads: \"{}\"",
            row.says
        ),
        "the 403 names the ask as its row draws it"
    );
    assert!(
        journey.queued().is_empty(),
        "nothing is queued before the press"
    );

    journey.pressed(number, &head).expect("the press enqueues");

    assert_eq!(
        journey.queued(),
        vec![number],
        "the press queued the request"
    );
    assert!(journey.holds.every().is_empty(), "the ask is answered");
}

/// #9728: a request the forge says conflicts with its base can never be queued, so the route's
/// enqueue is answered with the conflict and that the base must be merged in first, and no ask
/// is raised for the person.
#[test]
fn a_held_enqueue_of_a_request_that_conflicts_with_its_base_asks_nobody_and_says_so() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.main_conflicts();
    assert_eq!(journey.worked_out(number)["mergeable_state"], "dirty");

    let (answer, said) = journey.enqueue(number, &head);

    assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    assert!(journey.holds.every().is_empty(), "nobody is asked");
    assert_eq!(
        said,
        format!(
            "purlis did not hold this merge-queue entry: request {number} of acme/app conflicts \
             with its base \"main\", so the forge would refuse to put it in the merge queue, \
             and nobody was asked. Merge \"main\" into its branch first (`purlis worktree \
             update --merge`), push, then ask again at the new head."
        )
    );
    assert!(journey.queued().is_empty());
}

/// #9728: where the forge refuses the person's press, the refusal says why in the forge's
/// words, on the ask, and the ask still waits to be pressed again or put away.
#[test]
fn a_press_of_a_held_enqueue_the_forge_refuses_says_why_and_the_ask_still_waits() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    // The request is closed on the forge before the person presses.
    journey.over.ask(
        "PATCH",
        &format!("https://api.github.com/repos/acme/app/pulls/{number}"),
        Some(&json!({"state": "closed"})),
    );

    let said = journey
        .pressed(number, &head)
        .expect_err("the forge refuses to queue a closed request");

    // #9752: the forge's own words reach the person.
    assert!(said.contains("Pull request is closed"), "{said}");
    assert!(journey.queued().is_empty(), "nothing was queued");
    assert_eq!(
        journey.holds.every().len(),
        1,
        "the ask still waits: {said}"
    );
}

/// #9845: a request that starts to conflict with its base after the person was asked can never
/// be queued at that head. The press says so in purlis's words, that its branch must take the
/// base first, and queues nothing; the ask is put away, so Enqueue is not offered again at a head
/// no press can land; its Chat log says the forge put it away, and the chat is told to merge the
/// base in and ask again at the new head.
#[test]
fn a_press_of_a_held_enqueue_whose_base_conflicts_since_it_was_asked_puts_the_ask_away() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    journey.main_conflicts();
    assert_eq!(journey.worked_out(number)["mergeable_state"], "dirty");

    let said = journey
        .pressed(number, &head)
        .expect_err("a request that conflicts with its base is not queued");

    assert_eq!(
        said,
        "the request conflicts with its base main, so the forge refuses to put it in the merge \
         queue, and nothing was done. Its branch must take main first: the chat merges main into \
         it (`purlis worktree update --merge`), pushes, and asks again at the new head. This ask \
         was put away"
    );
    assert!(journey.queued().is_empty(), "nothing was queued");
    assert!(
        journey.holds.every().is_empty(),
        "the ask is put away, so its Enqueue is not offered again: {said}"
    );
    assert_eq!(
        journey.recorded.lock().unwrap().last(),
        Some(&Stop::AskAnswered(
            purlis_core::eventlog::stops::AskAnswered::put_away_for_a_conflict()
        )),
        "its Chat log says the forge put it away"
    );
    assert_eq!(
        journey.told(number),
        [purlis_core::askoutcome::Answer::Conflicts {
            base: "main".to_owned(),
        }],
        "the chat is told to take its base first"
    );
    assert_eq!(
        journey.pressed(number, &head),
        Err(mergehold::NotMerged::NotHeld.to_string()),
        "a second press finds no ask to land"
    );
}

/// #9920: the press of an ask whose request conflicts with its base since it was asked, as the
/// window presses it, tells the chat exactly once: to take its base first, never that the forge
/// refused it as well.
#[test]
fn a_press_that_conflicts_tells_its_chat_only_to_take_its_base_first() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    journey.main_conflicts();
    assert_eq!(journey.worked_out(number)["mergeable_state"], "dirty");

    journey
        .pressed_as_the_window(number, &head)
        .expect_err("a request that conflicts with its base is not queued");

    assert_eq!(
        journey.told(number),
        [purlis_core::askoutcome::Answer::Conflicts {
            base: "main".to_owned(),
        }]
    );
}

/// #9752: where the chat's ask already waits in Asks and the request then starts to conflict, a
/// try again raises nothing, and the chat is told the ask that waits would be refused too: never
/// that nobody was asked, while its ask still sits in Asks.
#[test]
fn a_held_enqueue_asked_again_once_it_conflicts_says_the_ask_already_waiting_would_be_refused() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    journey.main_conflicts();
    assert_eq!(journey.worked_out(number)["mergeable_state"], "dirty");

    let (answer, said) = journey.enqueue(number, &head);

    assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    assert_eq!(journey.holds.every().len(), 1, "no second ask: {said}");
    assert_eq!(
        said,
        format!(
            "purlis did not hold this merge-queue entry: request {number} of acme/app conflicts \
             with its base \"main\", so the forge would refuse to put it in the merge queue, \
             and nobody was asked again: the ask already waiting in Asks for it would be refused \
             too. Merge \"main\" into its branch first (`purlis worktree update --merge`), push, \
             then ask again at the new head."
        )
    );
}

/// #9957, 4: a request a press queued names its chat only once the chat was told it is queued,
/// so a watch round between the forge taking it and that telling tells the chat nothing yet; and
/// once the chat is told it is queued, it is told how the queue ended, which the watch saw before
/// it was named. Red where that end was lost.
#[test]
fn a_merge_the_watch_saw_before_the_queued_telling_is_told_after_it() {
    use purlis_core::askoutcome::Answer as Told;
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");

    // The forge takes it, and the press has not told the chat yet.
    journey.pressed(number, &head).expect("the press enqueues");
    let commit = journey.queue_merges(number);
    super::watched_once(&journey);
    super::watched_once(&journey);
    assert!(
        journey.told(number).is_empty(),
        "nothing before the queued telling: {:?}",
        journey.told(number)
    );

    // The press's own end: the chat is told it is queued, and named for its end.
    let key = MergeKey {
        repo: Repo::try_from(REPO).unwrap(),
        number,
        head: HeadSha::try_from(head.clone()).unwrap(),
        base: "main".try_into().unwrap(),
    };
    let on = OnForge {
        forge: Forge {
            kind: purlis_core::forge::Kind::GitHub,
            host: "github.com".to_owned(),
        },
        path: REPO.to_owned(),
    };
    super::told_queued(&journey, SESSION, &key, &on, Some(1));
    super::watched_once(&journey);

    assert_eq!(
        journey.told(number),
        [
            Told::Queued {
                base: "main".to_owned(),
                position: Some(1),
            },
            Told::Merged {
                base: "main".to_owned(),
                commit: Some(commit),
                by_queue: true,
            }
        ],
        "queued, then the merge the watch saw, once"
    );
}

/// #9957, 1: the chat whose press queued a request is told how the queue ended though the app
/// restarted in between, by its lasting id: the chat is numbered anew in the new run, and the
/// number it had is another chat's now, which is told nothing. Red where the queue was read back
/// naming no chat.
#[test]
fn a_queued_merge_is_told_to_its_chat_once_after_a_restart() {
    use purlis_core::askoutcome::Answer as Told;
    purlis_core::unsteered!();
    let mut journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    assert!(matches!(
        journey.enqueue(number, &head).0,
        Answer::MergeHeld { .. }
    ));
    journey
        .pressed_as_the_window(number, &head)
        .expect("the press enqueues");
    assert_eq!(
        journey.told(number),
        [Told::Queued {
            base: "main".to_owned(),
            position: Some(1),
        }]
    );

    // The chat comes back as number 12; number 7 is another chat now.
    journey.restarted(&[(SESSION, "01JFB9CCCCCCCCCCCCCCCCCCCC"), (12, SESSION_ID)]);
    let commit = journey.queue_merges(number);
    super::watched_once(&journey);
    super::watched_once(&journey);

    let merged = Told::Merged {
        base: "main".to_owned(),
        commit: Some(commit),
        by_queue: true,
    };
    assert_eq!(
        journey.told_to(12, number),
        [merged],
        "told it merged, once"
    );
    assert!(
        journey.told_to(SESSION, number).is_empty(),
        "the chat numbered as it was is told nothing"
    );
}

/// #9957, 1: a queued request whose chat is not open after a restart tells nobody when it merges.
#[test]
fn a_queued_merge_whose_chat_did_not_come_back_after_a_restart_tells_nobody() {
    purlis_core::unsteered!();
    let mut journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    assert!(matches!(
        journey.enqueue(number, &head).0,
        Answer::MergeHeld { .. }
    ));
    journey
        .pressed_as_the_window(number, &head)
        .expect("the press enqueues");

    journey.restarted(&[(SESSION, "01JFB9CCCCCCCCCCCCCCCCCCCC")]);
    journey.queue_merges(number);
    super::watched_once(&journey);
    super::watched_once(&journey);

    assert!(journey.told.lock().unwrap().is_empty());
    assert!(journey.holds.queued().is_empty(), "let go all the same");
}

/// #9989, 4: a request a press queued is read back after a restart with its chat's lasting id;
/// the same chat, numbered anew, asks for it again, and the watch finds it queued for that ask.
/// The chat is one chat by its id, so it is told the merge once.
#[test]
fn a_chat_that_asks_again_after_a_restart_is_told_its_queued_merge_once() {
    use purlis_core::askoutcome::Answer as Told;
    use purlis_core::askoutcome::PutAwayBy;
    purlis_core::unsteered!();
    let mut journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    assert!(matches!(
        journey.enqueue(number, &head).0,
        Answer::MergeHeld { .. }
    ));
    journey
        .pressed_as_the_window(number, &head)
        .expect("the press enqueues");

    // The chat comes back as number 12, and asks for the same request again.
    journey.restarted(&[(12, SESSION_ID)]);
    assert!(matches!(
        journey.enqueue_by(12, number, &head).0,
        Answer::MergeHeld { .. }
    ));
    super::watched_once(&journey);
    assert_eq!(
        journey.holds.queued()[0].chats.len(),
        1,
        "one chat, by its lasting id: {:?}",
        journey.holds.queued()
    );
    let commit = journey.queue_merges(number);
    super::watched_once(&journey);
    super::watched_once(&journey);

    assert_eq!(
        journey.told_to(12, number),
        [
            Told::PutAway {
                by: PutAwayBy::AlreadyQueued
            },
            Told::Merged {
                base: "main".to_owned(),
                commit: Some(commit),
                by_queue: true,
            }
        ],
        "told it merged, once"
    );
}

/// #9957, 2: two chats asked to queue one request. The person's press of the first's queues it;
/// the watch finds it queued for the second's ask and puts that ask away; once it merges, each
/// chat is told so, once. Red where the second's finding took the first chat's place.
#[test]
fn two_chats_queued_on_one_request_are_each_told_its_merge_once() {
    use purlis_core::askoutcome::Answer as Told;
    use purlis_core::askoutcome::PutAwayBy;
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    journey.worked_out(number);
    for chat in [SESSION, OTHER] {
        assert!(matches!(
            journey.enqueue_by(chat, number, &head).0,
            Answer::MergeHeld { .. }
        ));
    }
    assert_eq!(journey.holds.every().len(), 2, "each chat's ask waits");

    journey
        .pressed_by_the_window_for(SESSION, number, &head)
        .expect("the press enqueues");
    super::watched_once(&journey);
    let commit = journey.queue_merges(number);
    super::watched_once(&journey);
    super::watched_once(&journey);

    let merged = Told::Merged {
        base: "main".to_owned(),
        commit: Some(commit),
        by_queue: true,
    };
    assert_eq!(
        journey.told_to(SESSION, number),
        [
            Told::Queued {
                base: "main".to_owned(),
                position: Some(1),
            },
            merged.clone()
        ]
    );
    assert_eq!(
        journey.told_to(OTHER, number),
        [
            Told::PutAway {
                by: PutAwayBy::AlreadyQueued
            },
            merged
        ]
    );
}

/// #9920: the person's Enqueue puts the request in the fake's merge queue, and the chat is told
/// so once; once the queue merges it, the watch tells the chat it merged, with the merge commit
/// the fake wrote, once.
#[test]
fn a_queued_merge_tells_its_chat_queued_then_merged_with_the_merge_commit() {
    use purlis_core::askoutcome::Answer as Told;
    purlis_core::unsteered!();
    let journey = Journey::new();
    let (number, head) = journey.a_pull_request();
    assert_eq!(journey.worked_out(number)["mergeable_state"], "clean");
    assert!(matches!(
        journey.enqueue(number, &head).0,
        Answer::MergeHeld { .. }
    ));

    journey
        .pressed_as_the_window(number, &head)
        .expect("the press enqueues");

    let queued = Told::Queued {
        base: "main".to_owned(),
        position: Some(1),
    };
    assert_eq!(journey.told(number), std::slice::from_ref(&queued));
    assert!(super::watched_once(&journey), "still queued: watched on");
    assert_eq!(
        journey.told(number),
        std::slice::from_ref(&queued),
        "nothing new yet"
    );

    // The queue writes the group, and with no checks to wait for, merges it.
    for _ in 0..3 {
        journey
            .fake
            .clock()
            .advance(std::time::Duration::from_secs(60));
        let _ = journey.queued();
    }
    assert!(journey.queued().is_empty(), "the queue merged it");
    let pull = journey.worked_out(number);
    let commit = pull["merge_commit_sha"]
        .as_str()
        .expect("the fake names the merge commit")
        .to_owned();

    super::watched_once(&journey);
    super::watched_once(&journey);
    assert_eq!(
        journey.told(number),
        [
            queued,
            Told::Merged {
                base: "main".to_owned(),
                commit: Some(commit),
                by_queue: true,
            }
        ],
        "told it merged, once"
    );
}

/// #10785: a request whose required check passed is queued by two presses, Enqueue and its yes,
/// though a job no rule requires is red.
#[test]
fn a_request_whose_required_check_passed_is_queued_in_two_presses() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Failure, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");

    let (presses, refusals) = journey.presses_until_queued(number, &head, |_| {});

    assert_eq!(presses, Some(2), "{refusals:?}");
}

/// #10785: while a check the base requires still runs, Enqueue is not offered, and a press that
/// comes all the same says what it waits for and queues nothing, then or later. Once the check
/// passed the watch offers Enqueue again, and two presses queue the request.
#[test]
fn enqueue_waits_for_a_required_check_and_then_takes_two_presses() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(120, fake_forge::Conclusion::Failure, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");

    assert_eq!(journey.offers(), ["dont-merge"], "Enqueue is not offered");
    let said = journey
        .pressed_as_the_window(number, &head)
        .expect_err("the required check still runs");
    assert!(
        said.to_lowercase()
            .contains("waiting for a required check (gate)"),
        "{said}"
    );

    journey.wait(120);
    super::watched_once(&journey);
    assert!(journey.queued().is_empty(), "no press lands later");
    assert_eq!(journey.offers(), ["merge", "dont-merge"]);
    let (presses, refusals) = journey.presses_until_queued(number, &head, |_| {});
    assert_eq!(presses, Some(2), "{refusals:?}");
}

/// #10798: a required check that failed takes Enqueue away, the row and a press that comes all the
/// same name it and say what brings the press back, and nothing is queued. A re-run that passes at
/// the same head offers Enqueue again, and two presses queue the request.
#[test]
fn a_required_check_that_failed_offers_no_enqueue_until_a_re_run_passes() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    let takes = std::time::Duration::from_secs;
    journey.fake.rules().protect("main");
    journey.fake.rules().require_check("main", "gate");
    journey.fake.ci().on_push(
        "parser",
        fake_forge::Plan::new("CI").queued_for(takes(0)).job(
            fake_forge::Job::new("gate", fake_forge::Conclusion::Failure)
                .then(fake_forge::Conclusion::Success)
                .takes(takes(30)),
        ),
    );
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");

    assert_eq!(journey.offers(), ["dont-merge"], "Enqueue is not offered");
    assert_eq!(journey.row()["answer"]["facts"]["failed"], json!(["gate"]));
    let said = journey
        .pressed_as_the_window(number, &head)
        .expect_err("the required check failed");
    assert!(said.contains("a required check failed (gate)"), "{said}");
    assert!(said.contains("Re-run it"), "{said}");
    assert!(journey.queued().is_empty(), "nothing was queued");

    let runs = "https://api.github.com/repos/acme/app/actions/runs";
    let (_, listed) = journey.over.ask("GET", runs, None);
    let run = serde_json::from_str::<Value>(&listed).unwrap()["workflow_runs"][0]["id"].clone();
    let (status, out) = journey
        .over
        .ask("POST", &format!("{runs}/{run}/rerun-failed-jobs"), None);
    assert_eq!(status, 201, "{out}");
    super::watched_once(&journey);
    assert_eq!(journey.offers(), ["dont-merge"], "it runs again");
    journey.wait(60);
    super::watched_once(&journey);
    assert_eq!(journey.offers(), ["merge", "dont-merge"]);
    let (presses, refusals) = journey.presses_until_queued(number, &head, |_| {});
    assert_eq!(presses, Some(2), "{refusals:?}");
}

/// #10800: one press reads each of the base's rules once, and both the lock and the required
/// checks come of that one read, so the two never disagree. Red where the required checks were
/// read again beside the lock (`rules/branches/main` and `branches/main`).
#[test]
fn one_press_reads_the_bases_rules_once() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    let asked = u32::try_from(number).unwrap();
    super::reread(&journey, SESSION, REPO, asked, &head, Reread::AsksOnceMore).unwrap();
    let shown = journey.holds.every().remove(0);
    assert_eq!(shown.facts.ruleset, mergehold::Ruleset::Protects);
    assert_eq!(
        shown.facts.judged().ci,
        purlis_core::forge::checks::Ci::Passed
    );
    assert!(shown.facts.judged().by_required, "gate is required");
    journey.counted.rules.lock().unwrap().clear();

    assert_eq!(journey.says_yes_to(&shown), Ok(()));

    let read: Vec<(String, u32)> = journey
        .counted
        .rules
        .lock()
        .unwrap()
        .clone()
        .into_iter()
        .collect();
    let once = |path: &str| (path.to_owned(), 1);
    assert_eq!(
        read,
        [
            once("branches/main/protection"),
            once("rulesets"),
            once("rulesets/41"),
            once("rulesets/42"),
        ]
    );
}

/// #10785: the ruleset really stops protecting main between Enqueue and its yes. The yes queues
/// nothing and says what changed; the person is asked of what it shows now, and the yes to that
/// queues the request.
#[test]
fn a_ruleset_lifted_before_the_yes_is_said_and_asked_of_again() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    let asked = u32::try_from(number).unwrap();
    super::reread(&journey, SESSION, REPO, asked, &head, Reread::AsksOnceMore).unwrap();
    let shown = journey.holds.every().remove(0);
    journey.fake.rules().lift("main");

    let said = journey
        .says_yes_to(&shown)
        .expect_err("the ruleset the row showed is gone");

    assert!(said.contains("ruleset"), "{said}");
    assert!(journey.queued().is_empty(), "nothing was queued");
    let now = journey.holds.every().remove(0);
    assert_eq!(now.facts.ruleset, mergehold::Ruleset::None);
    assert_eq!(
        now.asking.changed.as_deref(),
        Some("a ruleset no longer protects its base")
    );
    assert!(
        journey.says_yes_to(&now).is_err(),
        "nobody was asked of it yet"
    );
    super::reread(&journey, SESSION, REPO, asked, &head, Reread::AsksOnceMore).unwrap();
    assert_eq!(journey.says_yes_to(&journey.holds.every()[0]), Ok(()));
    assert_eq!(journey.queued(), [number]);
}

/// #10785: the forge failing one read of the repo's lock is no change of the ruleset. The
/// ruleset protects main before and after, so the yes queues the request and asks nothing again.
#[test]
fn a_lock_read_that_fails_once_at_the_press_asks_nothing_again() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    assert_eq!(
        journey.holds.every()[0].facts.ruleset,
        mergehold::Ruleset::Protects,
        "the ask shows a ruleset that protects main"
    );

    let (presses, refusals) = journey.presses_until_queued(number, &head, |journey| {
        *journey.lock_fails.lock().unwrap() = 1;
    });

    assert_eq!(presses, Some(2), "{refusals:?}");
}

/// #10785: the forge failing the lock's read twice, as the press asks it again itself, leaves
/// nothing known to have changed: nothing is queued, the refusal says what could not be read, and
/// the yes stands, so the same press again queues the request.
#[test]
fn a_lock_the_press_cannot_read_queues_nothing_and_keeps_the_yes() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    let asked = u32::try_from(number).unwrap();
    super::reread(&journey, SESSION, REPO, asked, &head, Reread::AsksOnceMore).unwrap();
    let shown = journey.holds.every().remove(0);
    *journey.lock_fails.lock().unwrap() = 2;

    let said = journey
        .says_yes_to(&shown)
        .expect_err("the lock was not read");

    assert!(said.contains("could not read the rules"), "{said}");
    assert!(journey.queued().is_empty(), "nothing was queued");
    let now = journey.holds.every().remove(0);
    assert_eq!(
        now.asking.question, shown.asking.question,
        "the same question"
    );
    assert_eq!(now.facts.ruleset, mergehold::Ruleset::Protects);
    assert_eq!(journey.says_yes_to(&shown), Ok(()), "the yes still stands");
    assert_eq!(journey.queued(), [number]);
}

/// #10785: which checks the base requires is asked once more inside the press. Not read still,
/// nothing is queued and Enqueue is not offered, in one sentence that says purlis asks again; its
/// watch does, and Enqueue comes back with the yes as it stood.
#[test]
fn required_checks_the_press_cannot_read_are_read_by_the_watch_and_enqueue_comes_back() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    let asked = u32::try_from(number).unwrap();
    super::reread(&journey, SESSION, REPO, asked, &head, Reread::AsksOnceMore).unwrap();
    let shown = journey.holds.every().remove(0);
    let offers = || {
        crate::asking::merge_hold(&journey.holds.every().remove(0))
            .options
            .iter()
            .any(|one| one.id == "merge")
    };
    *journey.required_fails.lock().unwrap() = 3;

    let said = journey.says_yes_to(&shown).expect_err("not read, twice");

    assert!(said.contains("asks the forge again by itself"), "{said}");
    assert_eq!(*journey.required_fails.lock().unwrap(), 1, "asked twice");
    assert!(journey.queued().is_empty(), "nothing was queued");
    assert!(!offers(), "Enqueue is not offered");
    super::watched_once(&journey);
    assert!(!offers(), "the watch's read failed too");
    super::watched_once(&journey);
    assert!(offers(), "read now");
    assert_eq!(journey.says_yes_to(&shown), Ok(()), "the yes still stands");
    assert_eq!(journey.queued(), [number]);
}

/// #10785: a forge that refuses to say which checks the base requires is asked once by the press
/// and never by the watch: Enqueue is not offered, and what is said names why and what to do. Once
/// it says, the chat that asks again has Enqueue offered.
#[test]
fn required_checks_the_forge_refuses_to_give_are_not_polled_for_and_the_row_says_what_to_do() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    let asked = u32::try_from(number).unwrap();
    super::reread(&journey, SESSION, REPO, asked, &head, Reread::AsksOnceMore).unwrap();
    let shown = journey.holds.every().remove(0);
    *journey.required_refused.lock().unwrap() = Some("GitHub answered 403".to_owned());
    let read = || *journey.rules_read.lock().unwrap();
    let before = read();

    let said = journey.says_yes_to(&shown).expect_err("it is not known");

    assert!(
        said.contains("GitHub answered 403. Merge it on the forge"),
        "{said}"
    );
    assert_eq!(read(), before + 1, "asked once: again would say the same");
    super::watched_once(&journey);
    super::watched_once(&journey);
    assert_eq!(read(), before + 1, "the watch does not ask");
    assert_eq!(journey.offers(), ["dont-merge"]);
    let facts = &journey.row()["answer"]["facts"];
    assert_eq!(
        facts["required_refused"],
        "GitHub answered 403. Merge it on the forge, or put that right and have the chat ask again"
    );
    assert_eq!(facts["required_unread"], false);
    assert!(journey.queued().is_empty(), "nothing was queued");

    *journey.required_refused.lock().unwrap() = None;
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    super::watched_once(&journey);
    assert_eq!(journey.offers(), ["merge", "dont-merge"]);
}

/// #10785: where a commit status alone passed a required check whose rule names an app, and the
/// sign-in can bypass that rule, Enqueue is not offered and a press that comes all the same queues
/// nothing and says why. The app's own check passing offers it again.
#[test]
fn a_status_alone_queues_nothing_where_the_sign_in_can_bypass_the_rule() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    *journey.status_alone.lock().unwrap() = true;
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");

    assert_eq!(journey.offers(), ["dont-merge"]);
    let facts = &journey.row()["answer"]["facts"];
    assert_eq!(facts["unconfirmed"], json!(["gate"]));
    assert_eq!(facts["app_unchecked"], true);
    let said = journey
        .pressed_as_the_window(number, &head)
        .expect_err("a chat can post a status itself");
    assert!(said.contains("commit status"), "{said}");
    assert!(journey.queued().is_empty(), "nothing was queued");

    *journey.status_alone.lock().unwrap() = false;
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    assert_eq!(journey.offers(), ["merge", "dont-merge"]);
    assert_eq!(journey.row()["answer"]["facts"]["app_unchecked"], false);
}

/// #10785: a job no rule requires that turns red between Enqueue and its yes was not on the row
/// the person said yes to: nothing is queued, and the refusal names it.
#[test]
fn a_job_not_required_that_fails_before_the_yes_is_named_and_asked_of_again() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Failure, 90);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");
    let asked = u32::try_from(number).unwrap();
    super::reread(&journey, SESSION, REPO, asked, &head, Reread::AsksOnceMore).unwrap();
    let shown = journey.holds.every().remove(0);
    journey.wait(60);

    let said = journey.says_yes_to(&shown).expect_err("lint failed since");

    assert!(
        said.starts_with("lint failed since you were asked"),
        "{said}"
    );
    assert!(journey.queued().is_empty(), "nothing was queued");
}

/// #10785: a job no rule requires that passes between Enqueue and its yes, seen by the watch and
/// then by the press, is not asked about: the yes queues the request.
#[test]
fn a_job_not_required_that_passes_before_the_yes_asks_nothing_again() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(30, fake_forge::Conclusion::Success, 90);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");

    let (presses, refusals) = journey.presses_until_queued(number, &head, |journey| {
        journey.wait(60);
        super::watched_once(journey);
    });

    assert_eq!(presses, Some(2), "{refusals:?}");
}

/// #10785: the row's word for the checks is that of the checks the base requires. A red job no
/// rule requires is named on the row, and is never that word.
#[test]
fn a_red_job_no_rule_requires_is_named_and_is_never_the_checks_word() {
    purlis_core::unsteered!();
    let journey = Journey::new();
    journey.main_requires_gate(120, fake_forge::Conclusion::Failure, 30);
    let (number, head) = journey.a_pull_request();
    journey.wait(60);
    let (answer, _) = journey.enqueue(number, &head);
    assert!(matches!(answer, Answer::MergeHeld { .. }), "{answer:?}");

    let facts = journey.row()["answer"]["facts"].clone();

    assert_eq!(facts["checks"], "RUNNING", "gate still runs: {facts:#}");
    assert!(facts.to_string().contains("\"lint\""), "{facts:#}");
}
