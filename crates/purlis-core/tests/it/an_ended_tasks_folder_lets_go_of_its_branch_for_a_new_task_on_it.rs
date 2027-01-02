// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A dispatch onto a branch an ended task's folder still has takes that folder off it** (#10674),
//! and only where every condition holds: the asking chat is above the task, the task has ended and is
//! not open, the project lets chats give branches, the folder holds nothing uncommitted, no open chat
//! stands in it, and no push from the branch is on its way. Otherwise the dispatch is refused, naming
//! the folder and the task that has it, and nothing is changed. The folder and its commits stay.

use crate::support;

use std::cell::{Cell, RefCell};

use purlis_core::chatpiece::Cut;
use purlis_core::dispatchplace::{self, Refused, Repo};
use purlis_core::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker, Worktree};
use purlis_core::enforcement;
use purlis_core::forge::Kind;
use purlis_core::forge::accounts::{ForgeAccount, Method, State};
use purlis_core::forge::branchfree::{self, Freed, Wanted};
use purlis_core::forge::confirmed::{self, Candidate};
use purlis_core::forge::gitcredential::remote::record_for_a_test;
use purlis_core::forge::route::HostScope;
use purlis_core::reopen::{Chat, Identity};
use purlis_core::worktree::git::Isolated;

const STEWARD: &str = "01J0000000000000000000000A";
const BETWEEN: &str = "01J0000000000000000000000B";
const HOLDER: &str = "01J0000000000000000000000C";
const SIBLING: &str = "01J0000000000000000000000D";
const BELOW: &str = "01J0000000000000000000000E";

/// A task of `BETWEEN`, itself `STEWARD`'s, pushed its branch and ended: its folder has it still.
struct World {
    f: support::Fixture,
    config: tempfile::TempDir,
    holder: Cut,
    record: String,
    open: Vec<Chat>,
    a_push_runs: Cell<bool>,
    asked_from: RefCell<Vec<String>>,
}

impl Drop for World {
    fn drop(&mut self) {
        enforcement::merge_lineage_accepted_on_this_thread(None);
        enforcement::in_the_app_on_this_thread(None);
    }
}

fn chat(id: &str) -> ChatRef {
    ChatRef {
        chat: 1,
        id: Some(id.to_owned()),
        name: format!("chat {}", &id[id.len() - 1..]),
        persona: Some("steward".to_owned()),
    }
}

fn open(id: &str) -> Chat {
    Chat {
        identity: Identity {
            id: Some(id.to_owned()),
            ..Identity::default()
        },
        ..Chat::default()
    }
}

impl World {
    fn new() -> Self {
        let f = support::plane_with_clone("api");
        let key = "schema = 1\n[merge_lineage]\nreach = \"any\"\n";
        std::fs::write(f.plane.join("charter.toml"), key).unwrap();
        enforcement::in_the_app_on_this_thread(Some(true));
        enforcement::merge_lineage_accepted_on_this_thread(Some(&f.plane));
        let remote = f.plane.join("remote.git").display().to_string();
        let clone = f.clone.display().to_string();
        support::git(&f.plane, &["clone", "-q", "--bare", &clone, &remote]);
        support::git(&f.clone, &["remote", "add", "origin", &remote]);
        support::git(&f.clone, &["fetch", "-q", "origin"]);

        let config = tempfile::tempdir().unwrap();
        let account = ForgeAccount {
            id: "01PERSONAL".to_owned(),
            kind: Kind::GitHub,
            host: "github.com".to_owned(),
            login: "octocat".to_owned(),
            method: Method::Pat,
            state: State::SignedIn,
            scopes: None,
            client_id: None,
        };
        let of = Candidate {
            kind: Kind::GitHub,
            host: "github.com".to_owned(),
            path: "acme/api".to_owned(),
            repo_id: 7,
        };
        confirmed::confirm(
            &HostScope::for_a_test(),
            config.path(),
            &f.clone,
            &of,
            &account,
            "",
        )
        .expect("confirmed");
        record_for_a_test(config.path(), &f.clone, "github.com/acme/api").expect("trusted");

        let id = dispatchrecord::mint();
        let repo = Repo {
            workspace: f.ws.clone(),
            repo: f.repo.clone(),
            piece: None,
            from_default: false,
            on: None,
            branch: None,
        };
        let holder = dispatchplace::cut(&f.plane, &repo, "parser", &id, &Isolated::default())
            .expect("the first task's folder");
        f.commit(&holder.path, "parser-work");
        support::git(&holder.path, &["push", "-q", "origin", &holder.branch]);
        let world = Self {
            f,
            config,
            holder,
            record: id.clone(),
            open: vec![open(STEWARD), open(BETWEEN)],
            a_push_runs: Cell::new(false),
            asked_from: RefCell::default(),
        };
        world.dispatched(dispatchrecord::mint(), STEWARD, BETWEEN, None);
        world.dispatched(id, BETWEEN, HOLDER, Some(&world.holder));
        world.dispatched(dispatchrecord::mint(), BETWEEN, SIBLING, None);
        world.dispatched(dispatchrecord::mint(), HOLDER, BELOW, None);
        world.ends();
        world
    }

    fn dispatched(&self, id: String, asker: &str, worker: &str, cut: Option<&Cut>) {
        let opening = Opening {
            mode: Mode::Task,
            asker: Asker {
                chat: chat(asker),
                workspace: Some(self.f.ws.clone()),
                ..Asker::default()
            },
            persona: Some("steward".to_owned()),
            worker: Worker {
                chat: chat(worker),
                ..Worker::default()
            },
            task: None,
            place: Place {
                workspace: Some(self.f.ws.clone()),
                worktree: cut.map(|cut| Worktree {
                    repo: cut.repo.clone(),
                    piece: cut.piece.clone(),
                    branch: Some(cut.branch.clone()),
                    there_before: false,
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                ..Place::default()
            },
            brief: "do it".to_owned(),
            report_owed: true,
        };
        dispatchrecord::open_as(&self.f.plane, id, opening, jiff::Timestamp::now())
            .expect("a dispatch");
    }

    fn ends(&self) {
        let now = jiff::Timestamp::now();
        let ending = dispatchrecord::Ending::default();
        dispatchrecord::close(&self.f.plane, &self.record, ending, now).expect("it ended");
    }

    /// Chat `asker` dispatches a task onto the branch.
    fn dispatches(&self, asker: &str) -> (Result<Cut, Refused>, Option<Freed>) {
        let isolation = Isolated::default();
        let repo = Repo {
            workspace: self.f.ws.clone(),
            repo: self.f.repo.clone(),
            piece: None,
            from_default: true,
            on: Some(self.holder.branch.clone()),
            branch: None,
        };
        let no_push = |host: &str, port: u16, path: &str, oid: &str| {
            assert_eq!((host, port, path), ("github.com", 443, "acme/api"));
            self.asked_from.borrow_mut().push(oid.to_owned());
            (!self.a_push_runs.get()).then(|| Box::new(()) as Box<dyn std::any::Any + Send + Sync>)
        };
        let wanted = Wanted {
            root: &self.f.plane,
            config_root: self.config.path(),
            asker: Some(asker),
            repo: &repo,
            open: Some(&self.open),
            no_push: &no_push,
            isolation: &isolation,
        };
        let freed = RefCell::new(None);
        let cut = dispatchplace::cut_freeing(
            &self.f.plane,
            &repo,
            "finish it",
            &dispatchrecord::mint(),
            &isolation,
            &|tree, forge_at| {
                let it = branchfree::freed(&wanted, tree, &self.holder.branch, forge_at)?;
                *freed.borrow_mut() = Some(it);
                Ok(())
            },
        );
        (cut, freed.take())
    }

    /// The branch the first task's folder is on: nothing where it is on none.
    fn holder_is_on(&self) -> String {
        let out = support::git(&self.holder.path, &["branch", "--show-current"]);
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    fn head_of(&self, tree: &std::path::Path) -> String {
        let out = support::git(tree, &["rev-parse", "HEAD"]);
        String::from_utf8(out.stdout).unwrap().trim().to_owned()
    }

    /// `asker`'s dispatch is refused, saying `why` after whose folder it is, and the folder keeps the
    /// branch.
    fn is_refused(&self, asker: &str, why: &str) {
        let (cut, freed) = self.dispatches(asker);
        let said = cut.expect_err(why).say();
        let folder = self.holder.path.display().to_string();
        assert!(said.contains(&folder), "it names the folder: {said}");
        let holder = format!("It is the folder of `chat C`{why}");
        assert!(said.contains(&holder), "{holder}: {said}");
        assert_eq!(freed, None);
        assert_eq!(self.holder_is_on(), self.holder.branch, "{why}");
        assert_eq!(self.freed_lines(asker), [], "{why}");
    }

    /// The folders taken off a branch, by the enforcement log of chat `asker`, oldest first.
    fn freed_lines(&self, asker: &str) -> Vec<enforcement::Logged> {
        let log = enforcement::log_file(&self.f.plane, asker).expect("its log");
        let text = std::fs::read_to_string(log).unwrap_or_default();
        text.lines()
            .filter_map(|line| serde_json::from_str::<enforcement::Logged>(line).ok())
            .filter(|line| line.rule == enforcement::RULE_BRANCH_FREED)
            .collect()
    }
}

/// The asking chat's log says whose folder was taken off which branch: a line, then its one ending.
#[test]
fn a_folder_taken_off_its_branch_is_in_the_asking_chats_enforcement_log() {
    purlis_core::unsteered!();
    let world = World::new();
    let head = world.head_of(&world.holder.path);

    world.dispatches(BETWEEN).0.expect("the branch is free");

    let lines = world.freed_lines(BETWEEN);
    let endings: Vec<_> = lines.iter().map(|line| line.ending.as_deref()).collect();
    assert_eq!(endings, [None, Some(enforcement::FREED)]);
    for line in lines {
        assert_eq!(line.chat, BETWEEN);
        assert_eq!(line.host.as_deref(), Some("github.com/acme/api"));
        assert_eq!(line.repo_id, Some(7));
        assert_eq!(line.branch.as_ref(), Some(&world.holder.branch));
        assert_eq!(line.head.as_ref(), Some(&head));
        assert_eq!(line.given_from.as_deref(), Some(HOLDER));
        let folder = format!("{}/{}", world.holder.repo, world.holder.piece);
        assert_eq!(line.folder, Some(folder));
    }
}

/// As a give is: nothing is done that the log does not say.
#[test]
fn a_folder_stays_on_its_branch_where_the_log_has_no_room_to_say_it_left() {
    purlis_core::unsteered!();
    let world = World::new();
    let log = enforcement::log_file(&world.f.plane, BETWEEN).expect("its log");
    std::fs::create_dir_all(log.parent().expect("its folder")).unwrap();
    std::fs::write(&log, "{}\n".repeat(enforcement::MOST_LINES - 1)).unwrap();

    world.is_refused(BETWEEN, ", and purlis can't write its enforcement log");
}

#[test]
fn a_chat_above_an_ended_task_starts_another_on_its_branch_and_the_first_folder_is_kept() {
    purlis_core::unsteered!();
    for asker in [BETWEEN, STEWARD] {
        let world = World::new();
        let head = world.head_of(&world.holder.path);

        let (cut, freed) = world.dispatches(asker);

        let cut = cut.expect("the branch is free");
        assert_eq!(cut.branch, world.holder.branch);
        assert_eq!(
            world.head_of(&cut.path),
            head,
            "where the first task left it"
        );
        assert_eq!(world.holder_is_on(), "", "off its branch");
        assert_eq!(
            world.head_of(&world.holder.path),
            head,
            "at the same commit"
        );
        assert!(world.holder.path.join("parser-work").is_file());
        assert_eq!(
            *world.asked_from.borrow(),
            [head],
            "no push from it is on its way"
        );
        let freed = freed.expect("it was freed");
        assert_eq!(freed.holder.as_deref(), Some("chat C"));
        let of = |cut| freed.update(("work", "api"), cut, Some("steward"), Some(4), 9);
        let update = of(true);
        assert_eq!(
            update.says,
            "`steward` starts a new task on `work` of `api`, so the folder of `chat C` is off that \
             branch now. The folder and its commits are kept."
        );
        assert_eq!(
            of(false).says,
            "`steward` asked for a new task on `work` of `api`, and it did not start. The folder of \
             `chat C` was taken off that branch for it, and stays off. The folder and its commits \
             are kept."
        );
        assert_eq!(
            freed.left_off("work"),
            "The folder of `chat C` is off `work` now. The folder and its commits are kept."
        );
    }
}

#[test]
fn a_chat_that_is_not_above_the_ended_task_frees_nothing() {
    purlis_core::unsteered!();
    let world = World::new();
    for asker in [SIBLING, BELOW, HOLDER] {
        world.is_refused(
            asker,
            "; this chat didn't start it, nor did a task it started",
        );
    }
}

#[test]
fn a_folder_with_uncommitted_changes_keeps_its_branch() {
    purlis_core::unsteered!();
    let world = World::new();
    std::fs::write(world.holder.path.join("notes.txt"), "not committed\n").unwrap();
    world.is_refused(STEWARD, ", and it holds uncommitted changes");
}

#[test]
fn a_task_that_still_runs_or_is_open_keeps_its_branch() {
    purlis_core::unsteered!();
    let not_ended = ", which hasn't ended. Close it first";
    let mut world = World::new();
    world.open.push(open(HOLDER));
    world.is_refused(STEWARD, not_ended);

    let world = World::new();
    world.dispatched(dispatchrecord::mint(), BETWEEN, HOLDER, None);
    world.is_refused(STEWARD, not_ended);
}

#[test]
fn a_folder_another_open_chat_stands_in_keeps_its_branch() {
    purlis_core::unsteered!();
    let mut world = World::new();
    world.open.push(Chat {
        cwd: Some(world.holder.path.clone()),
        ..open("01J0000000000000000000000F")
    });
    world.is_refused(STEWARD, ", and another open chat works in it");
}

#[test]
fn a_project_that_lets_no_chat_give_a_branch_keeps_an_ended_tasks_branch() {
    purlis_core::unsteered!();
    let world = World::new();
    enforcement::merge_lineage_accepted_on_this_thread(None);
    world.is_refused(
        STEWARD,
        ", and this project doesn't let chats give branches",
    );
}

#[test]
fn a_branch_a_push_is_on_its_way_to_is_kept() {
    purlis_core::unsteered!();
    let world = World::new();
    world.a_push_runs.set(true);
    world.is_refused(STEWARD, ", and a push to the branch is still running");
}

/// A branch checked out in the clone itself is no task's folder: refused as it was before.
#[test]
fn a_folder_that_is_no_tasks_keeps_its_branch() {
    purlis_core::unsteered!();
    let world = World::new();
    support::git(&world.holder.path, &["switch", "-q", "--detach"]);
    support::git(&world.f.clone, &["switch", "-q", &world.holder.branch]);

    let (cut, freed) = world.dispatches(STEWARD);

    let said = cut.expect_err("the clone has it").say();
    assert!(said.contains("is checked out in"), "{said}");
    assert!(!said.contains("It is the folder of"), "{said}");
    assert_eq!(freed, None);
}

/// What a new task is told of a branch it stands on: that it may push, or that it can't yet.
#[test]
fn a_new_task_on_another_chats_branch_is_told_it_can_not_push_until_it_is_given() {
    purlis_core::unsteered!();
    let told = |waits| dispatchplace::told_on_a_branch("api", "work", true, waits);
    let given = "This chat can't push it until the branch is given to it; purlis says so here when \
                 it is.";
    let asked = "The person is asked before this chat first pushes it.";
    assert!(told(true).contains(given) && !told(true).contains(asked));
    assert!(told(false).contains(asked) && !told(false).contains(given));
}
