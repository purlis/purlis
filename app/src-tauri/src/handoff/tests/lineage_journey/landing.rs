// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **How a task's work lands, and a chat's own** (#10665): journeys L1 to L3, under the app's own
//! stance in a project that logs its merges, and the base another chat holds, on GitLab; and L4
//! (#10671), a merge from further up once the person lets one go. Each is on the harness above, and
//! stands in only for what its table lists.

use purlis_core::forge::proxy::{Inbound, Outcome, RequestHead};
use purlis_core::handback::Outcome as Came;
use purlis_core::reopen::Owed;

use super::*;
use crate::settings::{
    SettingsChange, SettingsEdit, SettingsSaved, SettingsStep, SettingsValue, SettingsWhich, save,
};

/// **The person at the Settings row _Merges from further down_**, in the project at `root`, which is
/// a repository of its own. This thread is the app's while it is held.
///
/// The writes are the row's own edits through the settings writer, and the commits are git's. A
/// test's process can seal no acceptance, so the Accept alone is stood in for
/// ([`enforcement::merge_lineage_accepted_on_this_thread`]).
pub(super) struct FurtherDown<'a> {
    root: &'a Path,
}

impl<'a> FurtherDown<'a> {
    pub(super) fn of(root: &'a Path) -> Self {
        // As purlis's own project has it: git would carry the file otherwise, and its profiles are
        // refused.
        let ignored = format!("{}\n", purlis_core::profiles::LOCAL_FILE);
        std::fs::write(root.join(".gitignore"), ignored).expect("what git ignores");
        git(root, &["init", "-q", "-b", "main"]);
        // Said again: this machine's record of the level is kept by the folder and its `.git`, which
        // is new. On the sandbox-only stand-in the chats run sandboxed, as a new folder's do.
        if !super::super::on_a_sandbox_only_stand_in() {
            crate::sandboxing::no_claude_sandbox_here_for_tests(root);
        }
        let person = Self { root };
        person.commits();
        enforcement::in_the_app_on_this_thread(Some(true));
        person
    }

    /// The row's switch: it takes the table out whole, and writes it anew where it is turned on.
    fn turns(&self, on: bool) {
        let table = SettingsStep::Key("merge_lineage".to_owned());
        let mut edits = vec![SettingsEdit {
            path: vec![table.clone()],
            value: None,
        }];
        if on {
            edits.push(SettingsEdit {
                path: vec![table, SettingsStep::Key("reach".to_owned())],
                value: Some(SettingsValue::Text("any".to_owned())),
            });
        }
        let base = std::fs::read_to_string(self.file()).expect("the settings");
        let change = SettingsChange::Edits { edits };
        let saved = save(self.root, SettingsWhich::Shared, Some(&base), change).expect("saved");
        assert!(matches!(saved, SettingsSaved::Saved { .. }), "{saved:?}");
    }

    fn commits(&self) {
        git(self.root, &["add", purlis_core::plane::MANIFEST]);
        git(self.root, &["commit", "-q", "-m", "the settings"]);
    }

    /// The switch on, committed and accepted.
    pub(super) fn allows(&self) {
        self.turns(true);
        self.commits();
        self.accepts();
    }

    fn accepts(&self) {
        enforcement::merge_lineage_accepted_on_this_thread(Some(self.root));
    }

    fn file(&self) -> PathBuf {
        self.root.join(purlis_core::plane::MANIFEST)
    }
}

impl Drop for FurtherDown<'_> {
    fn drop(&mut self) {
        enforcement::merge_lineage_accepted_on_this_thread(None);
        enforcement::in_the_app_on_this_thread(None);
    }
}

impl Lineage {
    /// Task `task` reports `text` as done, and its turn ends.
    fn reports(&self, task: u32, text: &str) {
        let tickets = Tickets::default();
        let ticket = ticket(&self.held, &self.id, &tickets, task);
        let report = Ask::Report(Box::new(purlis_core::hookwire::ReportBack {
            chat: task,
            summary: text.to_owned(),
            ticket,
            task: Some(TaskReport {
                outcome: Came::Done,
                changed: None,
            }),
        }));
        let said = answer(&self.held, &self.id, &tickets, 1, report, &nothing_opens);
        assert!(matches!(said, Answer::Reported { .. }), "{said:?}");
        the_board_hears(&self.held, task, Event::Stop);
        crate::dispatched::woke_later::settled();
    }

    /// Task `task` is at work on nothing but `request`, which it waits on.
    fn waits_on(&self, task: u32, request: &Opened) {
        let owed = self.held.chats().handed_from(task).map(|from| from.report);
        let request = request.number;
        assert_eq!(owed, Some(Owed::Waiting { request }));
    }

    /// The lines of chat `chat`'s enforcement log, oldest first: the request and the head each is of,
    /// and the ending it says, where it says one.
    pub(super) fn log_of(&self, chat: u32) -> Vec<(Option<u64>, Option<String>, Option<String>)> {
        let log = enforcement::log_file(self.held.root(), &self.lasting(chat)).expect("a log");
        let text = std::fs::read_to_string(log).unwrap_or_default();
        text.lines()
            .map(|line| serde_json::from_str::<Logged>(line).expect("a line of the log"))
            .map(|line| (line.request, line.head, line.ending))
            .collect()
    }

    /// The one merge carried without the person was of `request` at its head, by the steward: its
    /// two log lines, the merge and then its ending, and its one Update.
    fn one_merge_was_carried(&self, request: &Opened) {
        let of = |ending: Option<&str>| {
            let head = Some(request.head.clone());
            (Some(request.number), head, ending.map(str::to_owned))
        };
        assert_eq!(self.log_of(self.steward), [of(None), of(Some("merged"))]);
        let kept = eventually(|| Some(self.updates()).filter(|kept| !kept.is_empty()))
            .expect("the merge's Update");
        assert_eq!(kept.len(), 1, "{kept:?}");
        assert_eq!(json!(kept[0].kind), "merge-carried");
        assert_eq!(
            kept[0].key,
            format!("merge-carried:acme/app:{}:{}", request.number, request.head)
        );
        assert_eq!(kept[0].session, Some(self.steward));
    }

    /// The merge watch reads the forge, and the dispatch `record`, whose request merged, ends with
    /// `report`.
    fn the_watch_ends(&self, record: &str, report: &str) {
        self.the_watch_reads();
        let ended = eventually(|| {
            purlis_core::dispatchrecord::read(self.held.root(), record).filter(|one| !one.running())
        })
        .expect("its dispatch ended with its request");
        assert_eq!(ended.report.expect("its last report").text, report);
    }

    /// Why each merge that waits for the person is held, as its row says it.
    fn reasons(&self) -> Vec<String> {
        crate::asking::counted(&self.held)
            .asks
            .into_iter()
            .filter_map(|ask| match ask.answer {
                crate::asking::AnswerPath::MergeHold { facts, .. } => facts.reason,
                _ => None,
            })
            .collect()
    }

    /// What chat `chat`'s run is told of `method` on `target` of GitLab with `body`, by the run's own
    /// proxy: a request it sends nothing of.
    fn is_told(&self, chat: u32, method: &str, target: &str, body: &Value) -> String {
        let (run, sentinel) = self.route_of(chat);
        self.fake.must_not_see(&sentinel);
        let wiring = self.listener.wiring(&run).expect("the run's listener");
        let head = RequestHead::new(method, self.at.host, 443, target)
            .with_content_type(Some("application/json"));
        let headers = [
            ("Host".to_owned(), self.at.host.to_owned()),
            ("Authorization".to_owned(), format!("Bearer {sentinel}")),
            ("Content-Type".to_owned(), "application/json".to_owned()),
        ];
        let answered = wiring.proxy.handle(
            &wiring.chat,
            &Inbound {
                head: &head,
                headers: &headers,
                body: body.to_string().as_bytes(),
            },
        );
        match answered {
            Outcome::Held(held) => held.said,
            other => panic!("nothing is sent, not {other:?}"),
        }
    }
}

/// L1: a task waits on the request it opened; the chat above vouches for it and merges it, pinned;
/// the merge is carried, with its Update and both log lines, and the merge watch ends the task.
#[test]
fn l1_a_waiting_tasks_vouched_request_is_merged_by_the_chat_above_and_the_watch_ends_the_task() {
    let world = Lineage::under_a_policy_of(OnTheFake::GITHUB, Mode::Log);
    let task = world.dispatches("add the parser");
    let request = world.opens_a_request(task, "parser.rs");
    world.reports(task, "The parser is built.");
    world.waits_on(task, &request);
    let record = record_of(&world.held, task).id;

    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch");
    let (status, said) = told(world.merges(world.steward, &request));

    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&request));
    assert_eq!(world.asked(), Vec::<u32>::new());
    world.one_merge_was_carried(&request);
    world.waits_on(task, &request);
    world.the_watch_ends(&record, "The parser is built.");
    world.the_forge_was_asked_only_what_it_knows();
}

/// L2: a fix round. The waiting task is told, wakes, pushes and reports the new head. The vouch of
/// the old head carries no merge of the new one; a vouch of the new one does.
#[test]
fn l2_a_told_tasks_new_head_is_merged_only_once_it_is_vouched_for_itself() {
    let world = Lineage::under_a_policy_of(OnTheFake::GITHUB, Mode::Log);
    let task = world.dispatches("add the parser");
    let first = world.opens_a_request(task, "parser.rs");
    world.reports(task, "The parser is built.");
    world.waits_on(task, &first);
    let record = record_of(&world.held, task).id;
    world
        .vouches(world.steward, &first, &first.head)
        .expect("the steward may vouch");

    let fix = "The parser drops the last line.";
    let sent = asks(
        &world.held,
        &world.id,
        world.steward,
        What::Tell {
            to: task,
            text: fix.to_owned(),
        },
    );
    assert!(matches!(sent, Answer::Task(_)), "{sent:?}");
    crate::dispatched::woke_later::settled();
    works(&world.held, task);
    let heard = purlis_core::dispatchtalk::take(world.held.root(), task);
    assert!(
        heard.iter().any(|message| message.text == fix),
        "its turn reads the fix: {heard:?}"
    );
    let (_, head) = world.pushes(task, "last_line.rs");
    let fixed = format!("Fixed, at {head}.");
    world.reports(task, &fixed);
    let second = Opened { head, ..first };
    world.waits_on(task, &second);

    let (status, said) = told(world.merges(world.steward, &second));
    assert_eq!(status, 403, "{said}");
    assert!(
        said.contains("Refused: the vouch is for an earlier head (`"),
        "{said}"
    );
    assert!(!world.is_merged(&second));
    assert_eq!(world.asked(), Vec::<u32>::new());
    assert_eq!(world.log_of(world.steward), []);
    world.keeps_no_update();

    world
        .vouches(world.steward, &second, &second.head)
        .expect("the steward may vouch");
    let (status, said) = told(world.merges(world.steward, &second));
    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&second));
    world.one_merge_was_carried(&second);
    world.the_watch_ends(&record, &fixed);
    world.the_forge_was_asked_only_what_it_knows();
}

/// L3: the chat the person started merges its own head, which no chat vouched for: it is held, with
/// an ask that says why. purlis restarts, which ends the ask; the chat sends the merge again, and
/// that ask stands.
#[test]
fn l3_a_merge_of_the_persons_own_chats_head_is_asked_and_asked_again_after_a_restart() {
    let world = Lineage::under_a_policy_of(OnTheFake::GITHUB, Mode::Log);
    let request = world.requests_its_own(world.steward, "steward/own");
    let is_asked = |world: &Lineage| {
        let (status, said) = told(world.merges(world.steward, &request));
        assert_eq!(status, 403, "{said}");
        let why = format!(
            "Held whatever `guards.merge` says: this chat pushed the head of request {}, and no \
             chat started it",
            request.number
        );
        assert!(said.contains(&why), "{said}");
        assert_eq!(world.asked(), [world.steward]);
        let chat = world.held.chats().shown_name(world.steward);
        let row = format!(
            "No chat above `{}` can vouch for it, so the merge is yours to press.",
            chat.expect("its name")
        );
        assert_eq!(world.reasons(), [row]);
    };
    is_asked(&world);

    let world = world.restarts();
    assert_eq!(world.asked(), Vec::<u32>::new(), "it went with the app");
    is_asked(&world);

    // The merge watch reads the request, which is open at the same head.
    crate::mergeholds::MergeHolds::watch_round_in_a_test(&world.held);
    assert_eq!(world.asked(), [world.steward], "it stands");
    assert!(!world.is_merged(&request));
    assert_eq!(world.log_of(world.steward), []);
    world.keeps_no_update();
    world.the_forge_was_asked_only_what_it_knows_and_an_ask_reads();
}

/// L4 (#10671): a chat two steps above a vouched head is held, and told where the person can let it
/// go. The key only written, and then only committed, moves nothing. Once the person accepts it the
/// same pinned merge is carried, with its Update and both log lines; once they take it out the next
/// one is held again.
#[test]
fn l4_a_merge_from_two_steps_above_is_carried_only_while_the_person_lets_it() {
    let world = Lineage::new(merges_in(Mode::Log));
    let between = world.dispatches("plan the parser");
    let [first, next] = [
        ("add the parser", "parser.rs"),
        ("add the lexer", "lexer.rs"),
    ]
    .map(|(name, file)| {
        let task = world.dispatches_from(between, name);
        let request = world.opens_a_request(task, file);
        world
            .vouches(world.steward, &request, &request.head)
            .expect("the steward may vouch");
        (task, request)
    });
    let root = world.held.root().to_owned();
    let person = FurtherDown::of(&root);
    let is_held = |(task, request): &(u32, Opened), when: &str| {
        let (status, said) = told(world.merges(world.steward, request));
        assert_eq!(status, 403, "{when}: {said}");
        let owner = world.held.chats().shown_name(*task).expect("its name");
        let why = format!(
            "Held whatever `guards.merge` says: this chat is above `{owner}`, but more than one \
             step. See Settings › Project › Policy."
        );
        assert!(said.contains(&why), "{when}: {said}");
        assert!(!world.is_merged(request), "{when}");
    };

    is_held(&first, "without the key");
    person.turns(true);
    is_held(&first, "written, not committed");
    person.commits();
    is_held(&first, "committed, not accepted");
    assert_eq!(world.asked(), [world.steward]);
    assert_eq!(world.log_of(world.steward), []);
    world.keeps_no_update();

    person.accepts();
    let (status, said) = told(world.merges(world.steward, &first.1));
    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&first.1));
    world.one_merge_was_carried(&first.1);

    person.turns(false);
    person.commits();
    is_held(&next, "taken out");
    world.one_merge_was_carried(&first.1);
    world.the_forge_was_asked_only_what_it_knows_and_an_ask_reads();
}

/// The base another chat holds (#10663), on GitLab: a task's merge of its own head is refused for
/// want of a vouch, and once another chat has pushed the branch it merges into, the person is asked
/// and the chat is told whose that branch is.
#[test]
fn on_gitlab_a_merge_into_a_base_another_chat_pushed_is_held_and_names_that_chat() {
    const API: &str = "/api/v4/projects/group%2Fproj/merge_requests";
    const BASE: &str = "feature/stack";
    let world = Lineage::under_a_policy_of(OnTheFake::GITLAB, Mode::Log);
    let task = world.dispatches("add the parser");
    let clone = world.held.root().join("workspaces/alpha").join(CLONE);
    let another = a_chat_as(&world.held, &world.plane.root, Some("devops"), &clone);
    world
        .fake
        .push_from_elsewhere(BASE, "stack.rs", "a stack\n");
    let head = world.pushed_its_own(task, "task/parser", "parser.rs");
    let url = format!("https://gitlab.com{API}");
    let opens = json!({"source_branch": "task/parser", "target_branch": BASE, "title": "Parser"});
    let (status, said) = world.over.ask("POST", &url, Some(&opens));
    assert_eq!(status, 201, "{said}");
    let opened: Value = serde_json::from_str(&said).expect("a merge request");
    let iid = opened["iid"].as_u64().expect("its number");
    let merges = || {
        let target = format!("{API}/{iid}/merge");
        world.is_told(task, "PUT", &target, &json!({ "sha": head }))
    };

    let said = merges();
    let unvouched = format!(
        "Refused, and nobody was asked: request {iid} of `group/proj` has no ready vouch at `{}`.",
        &head[..12]
    );
    assert!(said.contains(&unvouched), "{said}");
    assert_eq!(world.asked(), Vec::<u32>::new());

    world.pushed_its_own(another, BASE, "more.rs");
    let said = merges();
    assert!(
        said.contains(
            "Held whatever `guards.merge` says: `devops` owns the base branch `feature/stack`."
        ),
        "{said}"
    );
    assert_eq!(world.asked(), [task]);

    let (_, now) = world.over.ask("GET", &format!("{url}/{iid}"), None);
    let now: Value = serde_json::from_str(&now).expect("a merge request");
    assert_eq!(now["state"], "opened");
    assert_eq!(world.log_of(task), []);
    world.keeps_no_update();
    world.the_forge_was_asked_only_what_it_knows_and_an_ask_reads();
}

/// R-051, R-052: the steward's merge of its task's head waits for the person on a GitLab project
/// that has a merge train, or does not say, which the task's own merge does not. On a project with
/// none, all the steward's merge wants is a vouch.
#[test]
fn on_gitlab_a_stewards_merge_waits_for_the_person_where_there_may_be_a_merge_train() {
    const API: &str = "/api/v4/projects/group%2Fproj/merge_requests";
    const UNVOUCHED: &str = "Refused, and nobody was asked: ";
    let world = Lineage::under_a_policy_of(OnTheFake::GITLAB, Mode::Log);
    let task = world.dispatches("add the parser");
    let branch = the_worktree(&world.held, task).branch.expect("its branch");
    let head = world.pushed_its_own(task, &branch, "parser.rs");
    let url = format!("https://gitlab.com{API}");
    let opens = json!({"source_branch": branch, "target_branch": "main", "title": "Parser"});
    let (status, said) = world.over.ask("POST", &url, Some(&opens));
    assert_eq!(status, 201, "{said}");
    let opened: Value = serde_json::from_str(&said).expect("a merge request");
    let target = format!("{API}/{}/merge", opened["iid"]);
    let merges = |chat| world.is_told(chat, "PUT", &target, &json!({ "sha": head }));

    world.fake.gitlab_merge_trains(Some(false));
    let said = merges(world.steward);
    assert!(said.contains(UNVOUCHED), "{said}");
    assert_eq!(world.asked(), Vec::<u32>::new());

    for (trains, why) in [
        (Some(true), "`group/proj` runs merge trains."),
        (
            None,
            "GitLab did not say whether `group/proj` has a merge train.",
        ),
    ] {
        world.fake.gitlab_merge_trains(trains);
        let said = merges(task);
        assert!(said.contains(UNVOUCHED), "its own, {trains:?}: {said}");
        let said = merges(world.steward);
        let held = format!("Held whatever `guards.merge` says: {why}");
        assert!(said.contains(&held), "{trains:?}: {said}");
        assert_eq!(world.asked(), [world.steward]);
    }
    assert_eq!(world.log_of(world.steward), []);
    world.keeps_no_update();
    world.the_forge_was_asked_only_what_it_knows_and_an_ask_reads();
}
