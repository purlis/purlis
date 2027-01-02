// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A chat gives an ended task's branch to another task** (#10674): the whole way, from the dispatch
//! that frees the branch to the receiver's first push, each refusal on it, and what the next launch
//! makes of a give purlis was killed in. Each journey is on the harness above.
//!
//! | Stood in | Skipped | Covered by |
//! |---|---|---|
//! | The clone's `origin` while a task is dispatched onto a branch: the fake's own repository | the fetch of that branch over HTTPS | `crates/purlis-core/tests/it/a_dispatched_chat_works_in_a_worktree_of_its_own.rs` |
//! | The person's trust of the clone, recorded as their press records it | the press | `crates/purlis-core/tests/it/a_chats_route_is_given_a_credential_only_for_what_the_person_confirmed.rs` |

use std::time::Duration;

use purlis_core::enforcement::{GIVEN, LoggedGive, NOT_GIVEN, RULE_BRANCH_GIVE};
use purlis_core::forge::accounts::{ForgeAccount, Method, State};
use purlis_core::forge::confirmed;
use purlis_core::forge::createdbranches::{self, CreatedBranch, Given, Owner, Via};
use purlis_core::forge::gitcredential::remote::record_for_a_test;
use purlis_core::forge::route::HostScope;
use purlis_core::hookwire::GiveAsk;

use super::landing::FurtherDown;
use super::*;
use crate::forgeroute::giving::give;

/// How long these journeys wait for a push on its way.
const SETTLE: Duration = Duration::from_millis(200);

/// The branch the first task pushed, and the commit it left it at.
struct Left {
    id: String,
    branch: String,
    tip: String,
}

impl Lineage {
    /// The project's clone is the one the person trusts, as the app's own record has it.
    fn trusts_its_clone(&self) {
        let config = self.config();
        let clone = self.clone_dir();
        let account = ForgeAccount {
            id: "01PERSONAL".to_owned(),
            kind: self.at.kind,
            host: self.at.host.to_owned(),
            login: "octocat".to_owned(),
            method: Method::Pat,
            state: State::SignedIn,
            scopes: None,
            client_id: None,
        };
        let repo = confirmed::Candidate {
            kind: self.at.kind,
            host: self.at.host.to_owned(),
            path: self.at.path.to_owned(),
            repo_id: self.at.repo_id,
        };
        confirmed::confirm(
            &HostScope::for_a_test(),
            &config,
            &clone,
            &repo,
            &account,
            "",
        )
        .expect("confirmed");
        let place = format!("{}/{}", self.at.host, self.at.path);
        record_for_a_test(&config, &clone, &place).expect("trusted");
    }

    fn config(&self) -> PathBuf {
        self.dir.path().join("config")
    }

    fn clone_dir(&self) -> PathBuf {
        self.held.root().join("workspaces/alpha").join(CLONE)
    }

    /// The steward's task pushed its branch, and its chat has closed.
    fn a_task_left_its_branch(&self) -> Left {
        let task = self.dispatches("add the parser");
        let (branch, tip) = self.pushes(task, "parser.rs");
        let id = self.lasting(task);
        closes(&self.held, task).expect("closed");
        Left { id, branch, tip }
    }

    /// Chat `asking` dispatches a task onto `branch`: what it is answered.
    fn asks_for_a_task_on(&self, asking: u32, branch: &str) -> Answer {
        let clone = self.clone_dir();
        let bare = self.fake.bare().display().to_string();
        let origin = git(&clone, &["remote", "get-url", "origin"]);
        git(&clone, &["remote", "set-url", "origin", &bare]);
        let (said, _) = dispatch_in(
            &self.held,
            &self.id,
            &Tickets::default(),
            asking,
            (None, "finish the parser"),
            &format!("worktree:{CLONE}@{branch}"),
        );
        git(&clone, &["remote", "set-url", "origin", &origin]);
        said
    }

    /// [`Self::asks_for_a_task_on`], of the steward's, which starts: the new task, at work.
    fn dispatches_onto(&self, branch: &str) -> u32 {
        let said = self.asks_for_a_task_on(self.steward, branch);
        let Answer::Dispatched { chat, .. } = said else {
            panic!("dispatched, not {said:?}")
        };
        works(&self.held, chat);
        chat
    }

    /// Chat `giver` gives the branch of task `to`'s folder to it.
    fn gives(&self, giver: u32, to: u32) -> Result<String, String> {
        let tree = the_worktree(&self.held, to);
        let asked = GiveAsk {
            chat: giver,
            folder: format!("{}/{}", tree.repo, tree.piece),
            to: to.to_string(),
        };
        give(&self.held, &asked, SETTLE).map_err(|why| why.to_string())
    }

    /// Who holds `branch`, by the record of pushes.
    fn holder(&self, branch: &str) -> Option<Owner> {
        createdbranches::owner_line_read(&self.config(), self.at.host, self.at.repo_id, branch)
            .expect("the record reads")
    }

    fn holds(&self, chat: &str, branch: &str) -> bool {
        self.holder(branch).is_some_and(|owner| owner.chat == chat)
    }

    /// The gives in chat `chat`'s enforcement log, oldest first: each line's ending, where it is one.
    fn give_lines(&self, chat: u32) -> Vec<Option<String>> {
        let log = enforcement::log_file(self.held.root(), &self.lasting(chat)).expect("a log");
        let text = std::fs::read_to_string(log).unwrap_or_default();
        text.lines()
            .filter_map(|line| serde_json::from_str::<Logged>(line).ok())
            .filter(|line| line.rule == RULE_BRANCH_GIVE)
            .map(|line| line.ending)
            .collect()
    }

    /// The Updates of `kind` the app kept.
    fn updates_of(&self, kind: Kind) -> Vec<Update> {
        let mut kept = self.updates();
        kept.retain(|one| one.kind == kind);
        kept
    }

    fn named(&self, chat: u32) -> String {
        self.held.chats().shown_name(chat).expect("its name")
    }

    /// The line of a give of `left` to task `to` by the steward, in the steward's log, and nothing
    /// after it: purlis was killed there.
    fn killed_in_a_give(&self, left: &Left, to: u32) {
        let repo = format!("{}/{}", self.at.host, self.at.path);
        let line = LoggedGive {
            repo: &repo,
            repo_id: self.at.repo_id,
            branch: &left.branch,
            tip: &left.tip,
            from: &left.id,
            to: &self.lasting(to),
        };
        enforcement::write_give(self.held.root(), &self.lasting(self.steward), &line)
            .expect("its line");
    }

    /// The give of `left` to task `to` by the steward, recorded.
    fn recorded_a_give(&self, left: &Left, to: u32) {
        createdbranches::record_give(
            &self.config(),
            &purlis_core::scaffold::planefile::id_to_hold_by(self.held.root()).expect("its id"),
            &self.lasting(to),
            &Given {
                by: self.lasting(self.steward),
                from: left.id.clone(),
            },
            &self.at_tip(left),
        )
        .expect("recorded");
    }

    fn at_tip(&self, left: &Left) -> CreatedBranch {
        CreatedBranch {
            host: self.at.host.to_owned(),
            repo: self.at.path.to_owned(),
            repo_id: Some(self.at.repo_id),
            branch: left.branch.clone(),
            tip: left.tip.clone(),
            fast_forward_only: false,
        }
    }
}

/// A steward whose task pushed a branch and ended, and its second task on that branch, in a project
/// that lets chats give branches.
macro_rules! a_second_task {
    ($world:ident, $person:ident, $left:ident, $next:ident) => {
        let $world = Lineage::new(merges_in(Mode::Log));
        $world.trusts_its_clone();
        let $left = $world.a_task_left_its_branch();
        let root = $world.held.root().to_owned();
        let $person = FurtherDown::of(&root);
        $person.allows();
        let $next = $world.dispatches_onto(&$left.branch);
    };
}

/// R-102, R-155, R-266: the order, and what each who is told is told.
#[test]
fn a_branch_is_given_to_a_second_task_which_alone_may_push_it_then() {
    a_second_task!(world, person, left, next);

    // The dispatch took the first folder off the branch, and says so to the person.
    let freed = world.updates_of(Kind::BranchFreed);
    assert_eq!(freed.len(), 1, "{freed:?}");
    assert!(freed[0].says.contains(&left.branch), "{freed:?}");
    let (lines, dropped) = crate::policypress::logged_at(world.held.root());
    let lines: Vec<_> = (lines.iter())
        .filter(|line| line.rule == enforcement::RULE_BRANCH_FREED)
        .map(|line| (&line.chat, line.given_from.as_ref(), line.ending.as_deref()))
        .collect();
    let steward_id = world.lasting(world.steward);
    assert_eq!(
        lines,
        [(&steward_id, Some(&left.id), Some(enforcement::FREED))]
    );
    assert_eq!(dropped, 0);
    // The new task is told that it can't push yet, and it can't.
    let first = world.host.openings().pop().expect("its start").args;
    let told = "This chat can't push it until the branch is given to it";
    assert!(first.iter().any(|arg| arg.contains(told)), "{first:?}");
    let (_, _, pushed) = world.asks_to_push(next, "early.rs");
    assert!(
        !matches!(pushed, Answer::Said { code: 0, .. }),
        "{pushed:?}"
    );
    assert_eq!(world.fake.tip(&left.branch).as_deref(), Some(&*left.tip));
    assert!(world.holds(&left.id, &left.branch));

    let heard = world.chats_are_told();
    let said = world.gives(world.steward, next).expect("given");

    let receiver = world.named(next);
    assert_eq!(
        said,
        format!(
            "Gave `{}` to `{receiver}`. Only it pushes there now; this chat can't.",
            left.branch
        )
    );
    let owner = world.holder(&left.branch).expect("an owner");
    assert_eq!(owner.chat, world.lasting(next));
    assert_eq!(
        owner.given(),
        Some(Given {
            by: world.lasting(world.steward),
            from: left.id.clone(),
        })
    );
    assert_eq!(
        world.give_lines(world.steward),
        [None, Some(GIVEN.to_owned())],
        "its line, then its one ending"
    );
    let kept = world.updates_of(Kind::BranchGiven);
    assert_eq!(kept.len(), 1, "{kept:?}");
    let steward = world.named(world.steward);
    let says = format!(
        "`{steward}` gave `{}` of `acme/app` to `{receiver}`, at `{}`. ",
        left.branch,
        &left.tip[..12]
    );
    assert!(kept[0].says.starts_with(&says), "{kept:?}");
    assert_eq!(kept[0].session, Some(world.steward));
    let heard = heard.lock().unwrap().clone();
    assert!(
        heard.iter().any(|(chat, said)| *chat == next
            && said.contains(&format!("`{steward}` gave this chat `{}`", left.branch))),
        "{heard:?}"
    );

    let (_, head) = world.pushes(next, "rest.rs");
    assert_eq!(world.fake.tip(&left.branch), Some(head));
    assert!(world.holds(&world.lasting(next), &left.branch));
    // The same give again is refused, and changes nothing.
    assert!(world.gives(world.steward, next).is_err());
    assert!(world.holds(&world.lasting(next), &left.branch));
    world.the_forge_was_asked_only_what_it_knows();
}

/// R-100, and the ruling of #10674: without the key nothing is freed and nothing is given.
#[test]
fn without_the_key_the_branch_stays_and_no_give_is_made() {
    let world = Lineage::new(merges_in(Mode::Log));
    world.trusts_its_clone();
    let left = world.a_task_left_its_branch();
    let refused = |said: Answer| match said {
        Answer::No { why } => why,
        other => panic!("refused, not {other:?}"),
    };

    let why = refused(world.asks_for_a_task_on(world.steward, &left.branch));
    assert!(why.contains("is checked out in"), "{why}");
    assert!(
        why.contains("this project doesn't let chats give branches"),
        "{why}"
    );
    assert_eq!(world.updates_of(Kind::BranchFreed), []);

    let root = world.held.root().to_owned();
    let person = FurtherDown::of(&root);
    person.allows();
    let next = world.dispatches_onto(&left.branch);
    drop(person);
    let why = world.gives(world.steward, next).expect_err("no key");
    assert!(
        why.contains("this project doesn't let chats give branches"),
        "{why}"
    );
    assert!(world.holds(&left.id, &left.branch));
    assert_eq!(world.give_lines(world.steward), []);
}

/// D4.4: the app takes the giver from the run that asked, and no chat but one above both gives it.
#[test]
fn a_chat_that_is_not_above_both_tasks_gives_nothing() {
    a_second_task!(world, person, left, next);
    let beside = world.dispatches("add the lexer");

    for chat in [beside, next] {
        let why = world
            .gives(chat, next)
            .expect_err("not above the first task");
        assert!(why.starts_with("Give refused: "), "{why}");
        assert_eq!(world.give_lines(chat), []);
    }

    assert!(world.holds(&left.id, &left.branch));
    assert_eq!(world.updates_of(Kind::BranchGiven), []);
}

/// R-102's wait: a push that does not finish is waited for, then the give is refused; once it has, the
/// same give is made.
#[test]
fn a_give_waits_for_a_push_on_its_way_and_is_refused_where_it_does_not_finish() {
    a_second_task!(world, person, left, next);
    let moving = world.held.merge_holds().moving();
    let on_its_way = moving.on_its_way(world.at.host, 443, world.at.path, &left.tip);

    let why = world.gives(world.steward, next).expect_err("it runs");

    assert_eq!(
        why,
        format!(
            "Give refused: a push to `{}` is still running after 60 s. Try again when it has \
             finished.",
            left.branch
        )
    );
    assert!(world.holds(&left.id, &left.branch));
    assert_eq!(
        world.give_lines(world.steward),
        [None, Some(NOT_GIVEN.to_owned())]
    );
    assert!(!moving.is_given(world.at.host, 443, world.at.path, &left.tip));

    drop(on_its_way);
    world.gives(world.steward, next).expect("given now");
    assert!(world.holds(&world.lasting(next), &left.branch));
    assert_eq!(
        world.give_lines(world.steward),
        [
            None,
            Some(NOT_GIVEN.to_owned()),
            None,
            Some(GIVEN.to_owned())
        ]
    );
}

/// D4.8: a push that was on its way moved the branch, so nothing is given at the commit it was at.
#[test]
fn a_push_that_lands_while_a_give_waits_leaves_the_branch_to_its_holder() {
    a_second_task!(world, person, left, next);
    let moving = world.held.merge_holds().moving().clone();
    let on_its_way = moving.on_its_way(world.at.host, 443, world.at.path, &left.tip);
    let (at, config) = (world.at_tip(&left), world.config());
    let project = purlis_core::scaffold::planefile::id_to_hold_by(world.held.root()).expect("id");
    let (fake, owner) = (Arc::clone(&world.fake), left.id.clone());
    let lands = std::thread::spawn(move || {
        while !moving.is_given(&at.host, 443, &at.repo, &at.tip) {
            std::thread::sleep(Duration::from_millis(2));
        }
        let tip = fake.push_from_elsewhere(&at.branch, "late.rs", "its work\n");
        let pushed = CreatedBranch { tip, ..at };
        createdbranches::record_via(&config, &project, &owner, &[pushed], Some(Via::Route))
            .expect("recorded");
        drop(on_its_way);
    });

    let tree = the_worktree(&world.held, next);
    let asked = GiveAsk {
        chat: world.steward,
        folder: format!("{}/{}", tree.repo, tree.piece),
        to: world.lasting(next),
    };
    let why = give(&world.held, &asked, Duration::from_secs(20)).expect_err("it moved");
    lands.join().expect("the push landed");

    let why = why.to_string();
    assert!(
        why.contains("moved since the push purlis recorded"),
        "{why}"
    );
    assert!(world.holds(&left.id, &left.branch));
    assert_eq!(
        world.give_lines(world.steward),
        [None, Some(NOT_GIVEN.to_owned())]
    );
}

/// R-264: with no room in the giver's log for a line and its ending, nothing is done.
#[test]
fn a_give_the_givers_log_cannot_take_is_refused_and_changes_nothing() {
    a_second_task!(world, person, left, next);
    let log = enforcement::log_file(world.held.root(), &world.lasting(world.steward))
        .expect("its log has a file");
    std::fs::create_dir_all(log.parent().expect("its folder")).expect("its folder");
    let almost = "{}\n".repeat(enforcement::MOST_LINES - 1);
    std::fs::write(&log, &almost).expect("a log with room for one line");

    let why = world.gives(world.steward, next).expect_err("no room");

    assert_eq!(
        why,
        "Give refused: purlis can't write its enforcement log, so it gives no branch."
    );
    assert!(world.holds(&left.id, &left.branch));
    assert_eq!(std::fs::read_to_string(&log).expect("the log"), almost);
    assert_eq!(world.updates_of(Kind::BranchGiven), []);
}

/// The next launch of purlis killed in a give, `recorded` or not: the receiver, whose branch it was and
/// what became of the give.
fn a_launch_after_a_give(recorded: bool) {
    a_second_task!(world, person, left, next);
    drop(person);
    world.killed_in_a_give(&left, next);
    if recorded {
        world.recorded_a_give(&left, next);
    }
    let receiver = world.lasting(next);
    assert_eq!(world.give_lines(world.steward), [None]);
    // A launch ends only what was written before it opened the project.
    std::thread::sleep(Duration::from_millis(1100));

    let world = world.restarts();

    let ending = if recorded { GIVEN } else { NOT_GIVEN };
    let lines =
        eventually(|| Some(world.give_lines(world.steward)).filter(|lines| lines.len() > 1));
    assert_eq!(lines, Some(vec![None, Some(ending.to_owned())]));
    let told = world.updates_of(Kind::BranchGiven);
    assert_eq!(told.len(), usize::from(recorded), "{told:?}");
    assert_eq!(world.holds(&receiver, &left.branch), recorded);
    assert_eq!(world.holds(&left.id, &left.branch), !recorded);
    // A second launch finds nothing to end.
    let world = world.restarts();
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(world.give_lines(world.steward).len(), 2);
}

/// R-270: killed between the log line and the record, nothing was given.
#[test]
fn a_launch_says_a_give_that_was_not_recorded_was_not_given() {
    a_launch_after_a_give(false);
}

/// R-270: killed after the record, it was given, and the person is told now.
#[test]
fn a_launch_says_a_give_that_was_recorded_was_given_and_tells_the_person() {
    a_launch_after_a_give(true);
}

/// L5: a task pushed its branch, reported and ended; the chat above gives the branch to a second task,
/// which pushes; the chat above vouches for the new head and merges it, and the merge is carried. Once
/// the person reopens the first task, its push is refused, saying who has the branch now and whom to
/// tell.
#[test]
fn l5_a_given_branchs_new_head_is_merged_and_the_task_that_had_it_is_told_whose_it_is() {
    if super::super::ran_on_a_sandbox_only_stand_in() {
        return;
    }
    let world = Lineage::under_a_policy_of(OnTheFake::GITHUB, Mode::Log);
    world.trusts_its_clone();
    let first = world.dispatches("add the parser");
    let (branch, tip) = world.pushes(first, "parser.rs");
    let old = the_worktree(&world.held, first);
    ends_at_report::reports_and_ends(&world.held, &world.id, first);
    let root = world.held.root().to_owned();
    let person = FurtherDown::of(&root);
    person.allows();
    let next = world.dispatches_onto(&branch);
    world.gives(world.steward, next).expect("given");
    let (steward, receiver) = (world.named(world.steward), world.named(next));

    let request = world.opens_a_request(next, "rest.rs");
    assert_ne!(request.head, tip);
    world
        .vouches(world.steward, &request, &request.head)
        .expect("the steward may vouch for a head pushed since its give");
    let (status, said) = told(world.merges(world.steward, &request));

    assert_eq!(status, 200, "{said}");
    assert!(world.is_merged(&request));
    assert_eq!(world.asked(), Vec::<u32>::new());
    assert_eq!(
        world.give_lines(world.steward),
        [None, Some(GIVEN.to_owned())]
    );
    let merge: Vec<_> = (world.log_of(world.steward).into_iter())
        .filter(|(of, _, _)| *of == Some(request.number))
        .map(|(_, head, ending)| (head, ending))
        .collect();
    let head = Some(request.head.clone());
    assert_eq!(merge, [(head.clone(), None), (head, Some("merged".into()))]);
    let carried = eventually(|| {
        Some(world.updates_of(Kind::MergeCarried)).filter(|carried| !carried.is_empty())
    })
    .expect("the merge's Update");
    assert_eq!(carried.len(), 1, "{carried:?}");
    let given = world.updates_of(Kind::BranchGiven);
    assert_eq!(given.len(), 1, "{given:?}");
    let says = format!(
        "`{steward}` gave `{branch}` of `acme/app` to `{receiver}`, at `{}`. `add the parser` had \
         it before.",
        &tip[..12]
    );
    assert_eq!(given[0].says, says);

    let row = ends_at_report::finished_under(&world.held, world.steward)
        .into_iter()
        .find(|row| row.name == "add the parser")
        .expect("its row")
        .id;
    let size = purlis_core::engine::Size {
        columns: 80,
        rows: 24,
    };
    let reopened = crate::finished::reopen(&world.held, &row, size).expect("reopened");
    let later = crate::gitbroker::answer(
        &world.held,
        &GitAsk {
            chat: reopened,
            workspace: "alpha".to_owned(),
            work: GitWork::WorktreePush {
                repo: old.repo,
                piece: old.piece,
                lease: false,
            },
            alive: false,
        },
    );

    let Answer::No { why } = later else {
        panic!("refused, not {later:?}")
    };
    assert_eq!(
        why,
        format!(
            "purlis: `{branch}` was given to `finish the parser`, so this chat can't push to it. \
             Tell `steward` what needs to change."
        )
    );
    assert_eq!(world.fake.tip(&branch), Some(request.head));
    assert_eq!(world.asked(), Vec::<u32>::new());
    world.the_forge_was_asked_only_what_it_knows();
}
