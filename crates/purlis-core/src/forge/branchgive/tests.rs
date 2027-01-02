// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Each condition of a give failing alone: first as a fact, then as the app's own records say it.

use super::*;
use crate::dispatchrecord::{self, Asker, ChatRef, Ending, Opening, Place, Worker, Worktree};
use crate::forge::accounts::{ForgeAccount, Method, State};
use crate::forge::confirmed::Candidate;
use crate::forge::createdbranches::{self, CreatedBranch, Given, Via};
use crate::forge::proxy::{ForgeRepoId, Kind};
use crate::forge::route::HostScope;
use crate::reopen::{HibernatedBy, Hibernation, Identity};

const TIP: &str = "1111111111111111111111111111111111111111";
const LATER: &str = "2222222222222222222222222222222222222222";

fn every_one_holds() -> GiveFacts {
    GiveFacts {
        branch: "work".to_owned(),
        owner_name: Some("old".to_owned()),
        receiver_name: Some("new".to_owned()),
        merges: Mode::Log,
        lineage: true,
        any_step: true,
        head: Some(Head::Owned {
            tip: TIP.to_owned(),
        }),
        above_owner: Some(true),
        one_step: true,
        above_receiver: Some(true),
        owner: Some(OwnerIs::Ended),
        receiver: Ok(Receiver {
            runs: true,
            here: true,
            with_the_owner: true,
            on_the_branch: Some(true),
        }),
        cut_below: Ok(true),
        protected: Some(false),
        forge_tip: Some(TIP.to_owned()),
        waits: None,
    }
}

#[test]
fn a_give_is_made_where_every_condition_holds_whether_merges_are_logged_or_not_checked() {
    assert_eq!(may_give(&every_one_holds()), Ok(()));
    let mut off = every_one_holds();
    off.merges = Mode::Off;
    off.one_step = false;
    off.forge_tip = Some("ABCDEF1111111111111111111111111111111111".to_owned());
    off.head = Some(Head::Owned {
        tip: "abcdef1111111111111111111111111111111111".to_owned(),
    });
    assert_eq!(may_give(&off), Ok(()));
}

#[test]
fn each_condition_that_fails_alone_refuses_a_give_in_a_sentence_of_its_own() {
    type Change = fn(&mut GiveFacts);
    let rows: &[(Change, &str)] = &[
        (
            |f| f.merges = Mode::Enforce,
            "`guards.merge` holds this chat's merges for the person, so it gives no branch. See \
             Settings › Project › Policy",
        ),
        (|f| f.lineage = false, "`[policy] lineage` is denied here"),
        (
            |f| f.head = Some(Head::NotOwned),
            "no chat in this lineage is the head owner of `work`",
        ),
        (
            |f| f.above_owner = Some(false),
            "`old` holds `work`; this chat didn't start it, nor did a task it started",
        ),
        (
            |f| f.above_receiver = Some(false),
            "this chat didn't start `new`, nor did a task it started",
        ),
        (
            |f| f.any_step = false,
            "this project doesn't let chats give branches. See Settings › Project › Policy",
        ),
        (
            |f| {
                f.any_step = false;
                f.one_step = false;
            },
            "this chat is above `old`, but more than one step. See Settings › Project › Policy",
        ),
        (
            |f| f.owner = Some(OwnerIs::Open),
            "`old` hasn't ended. Close it first, then give `work`",
        ),
        (
            |f| f.owner = Some(OwnerIs::ThePersons),
            "the person typed in `old`, so only they can close it, in the window. Once it has \
             ended, give `work`",
        ),
        (
            |f| f.receiver.as_mut().unwrap().runs = false,
            "`new` is not a running task",
        ),
        (
            |f| f.receiver.as_mut().unwrap().here = false,
            "`new` doesn't run on this computer, and a branch is given only to a task that does",
        ),
        (
            |f| f.receiver.as_mut().unwrap().with_the_owner = false,
            "`new` is in another workspace or persona than the head owner was",
        ),
        (
            |f| f.receiver.as_mut().unwrap().on_the_branch = Some(false),
            "`new` wasn't started on `work`",
        ),
        (
            |f| f.cut_below = Ok(false),
            "`work` was not cut by a chat in this lineage",
        ),
        (|f| f.protected = Some(true), "`work` is protected"),
        (
            |f| f.forge_tip = Some(LATER.to_owned()),
            "`work` moved since the push purlis recorded (`111111111111`, now `222222222222`)",
        ),
        (
            |f| f.waits = Some(HeadWaits::Queued),
            "the head of `work` is in a merge queue. Give it once its request has left the queue",
        ),
        (
            |f| f.waits = Some(HeadWaits::BeingGiven),
            "`work` is being given by another command now",
        ),
        (
            |f| f.waits = Some(HeadWaits::Pressed),
            "the person's merge of `work` is on its way to the forge",
        ),
    ];
    let mut said = Vec::new();
    for (change, sentence) in rows {
        let mut facts = every_one_holds();
        change(&mut facts);
        let refused = may_give(&facts).expect_err(sentence);
        assert_eq!(refused.to_string(), format!("Give refused: {sentence}."));
        assert!(!said.contains(&refused), "{refused:?} is its own");
        said.push(refused);
    }
}

#[test]
fn a_fact_that_did_not_read_refuses_a_give_and_says_which() {
    type Change = fn(&mut GiveFacts);
    let rows: &[(Change, Unread, &str)] = &[
        (
            |f| f.head = None,
            Unread::Pushes,
            "purlis can't read its record of who pushed `work`",
        ),
        (
            |f| f.cut_below = Err(Unread::Pushes),
            Unread::Pushes,
            "purlis can't read its record of who pushed `work`",
        ),
        (
            |f| f.cut_below = Err(Unread::PushersRecord),
            Unread::PushersRecord,
            "a dispatch record of a chat that pushed `work` can't be read",
        ),
        (
            |f| f.cut_below = Err(Unread::FolderRepo),
            Unread::FolderRepo,
            "purlis can't tell which repo on the forge a task's folder on `work` is of",
        ),
        (
            |f| f.receiver.as_mut().unwrap().on_the_branch = None,
            Unread::FolderRepo,
            "purlis can't tell which repo on the forge a task's folder on `work` is of",
        ),
        (
            |f| f.above_owner = None,
            Unread::OwnersRecord,
            "a dispatch record of the head owner can't be read",
        ),
        (
            |f| f.above_receiver = None,
            Unread::ReceiversRecord,
            "a dispatch record of the chat it was to go to can't be read",
        ),
        (
            |f| f.owner = None,
            Unread::OpenChats,
            "purlis can't read which chats are open",
        ),
        (
            |f| f.receiver = Err(Unread::OpenChats),
            Unread::OpenChats,
            "purlis can't read which chats are open",
        ),
        (
            |f| f.protected = None,
            Unread::Protection,
            "purlis can't tell whether `work` is protected",
        ),
        (
            |f| f.forge_tip = None,
            Unread::ForgeTip,
            "purlis can't tell where `work` is on the forge",
        ),
        // Two that name no commit are not the same commit.
        (
            |f| {
                f.forge_tip = Some(String::new());
                f.head = Some(Head::Owned { tip: String::new() });
            },
            Unread::ForgeTip,
            "purlis can't tell where `work` is on the forge",
        ),
        (
            |f| f.waits = Some(HeadWaits::ListUnread),
            Unread::Queue,
            "purlis can't tell whether `work` is in a merge queue",
        ),
        (
            |f| f.waits = Some(HeadWaits::QueueUnread),
            Unread::Queue,
            "purlis can't tell whether `work` is in a merge queue",
        ),
    ];
    for (change, what, sentence) in rows {
        let mut facts = every_one_holds();
        change(&mut facts);
        let refused = may_give(&facts).expect_err(sentence);
        let unread = GiveRefused::Unread {
            branch: "work".to_owned(),
            what: *what,
        };
        assert_eq!(refused, unread);
        assert_eq!(refused.to_string(), format!("Give refused: {sentence}."));
    }
}

/// `TOP` gave `OLD` and `NEW` their tasks, and `MIDDLE` its own, which gave `LOW` one.
const TOP: &str = "01K6R00T00000000000000000A";
const OLD: &str = "01K6R00T00000000000000000B";
const NEW: &str = "01K6R00T00000000000000000C";
const MIDDLE: &str = "01K6R00T00000000000000000D";
const LOW: &str = "01K6R00T00000000000000000E";

const PROJECT: &str = "the-project";
const KEY: &str = "[merge_lineage]\nreach = \"any\"\n";

/// The branch purlis cut for `OLD`, which pushed it and has ended; `NEW` runs on it.
struct World {
    root: tempfile::TempDir,
    _home: crate::sandbox::local::OwnConfigHome,
    config: tempfile::TempDir,
    repo: AllowedRepo,
    project_id: Option<&'static str>,
    open: Option<Vec<Chat>>,
    typed_in: bool,
    away: bool,
    forge_tip: Option<&'static str>,
    rules: Option<BranchRules>,
    waits: Option<HeadWaits>,
}

impl Drop for World {
    fn drop(&mut self) {
        enforcement::merge_lineage_accepted_on_this_thread(None);
    }
}

fn open(id: &str) -> Chat {
    Chat {
        name: format!("open {}", &id[id.len() - 1..]),
        identity: Identity {
            id: Some(id.to_owned()),
            ..Identity::default()
        },
        ..Chat::default()
    }
}

impl World {
    fn new() -> Self {
        Self::under(KEY)
    }

    /// The project whose committed file is `text`, its `[merge_lineage]` accepted.
    fn under(text: &str) -> Self {
        let home = crate::sandbox::local::OwnConfigHome::new();
        enforcement::set_in_the_app_for_this_test(true);
        let root = tempfile::tempdir().expect("a folder");
        std::fs::write(root.path().join("charter.toml"), text).expect("the committed file");
        enforcement::merge_lineage_accepted_on_this_thread(Some(root.path()));
        let world = Self {
            root,
            _home: home,
            config: tempfile::tempdir().expect("a folder"),
            repo: AllowedRepo::new(Kind::GitHub, "github.com", 443, "acme/app", "main")
                .unwrap()
                .with_forge_id(ForgeRepoId::from_forge_read(7)),
            project_id: Some(PROJECT),
            open: Some(vec![open(TOP), open(NEW)]),
            typed_in: false,
            away: false,
            forge_tip: Some(TIP),
            rules: Some(BranchRules::Open),
            waits: None,
        };
        world.clones("app", "acme/app", 7);
        world.gives_task(TOP, OLD, false);
        world.ends(OLD);
        world.gives_task(TOP, NEW, true);
        world.pushes(OLD, TIP, Via::Route);
        world
    }

    /// The workspace's clone `name`, which the person trusts as `path`, the repo numbered `id`.
    fn clones(&self, name: &str, path: &str, id: u64) {
        let clone = self.root.path().join("workspaces/alpha").join(name);
        std::fs::create_dir_all(clone.join(".git")).unwrap();
        let account = ForgeAccount {
            id: "01PERSONAL".to_owned(),
            kind: crate::forge::Kind::GitHub,
            host: "github.com".to_owned(),
            login: "octocat".to_owned(),
            method: Method::Pat,
            state: State::SignedIn,
            scopes: None,
            client_id: None,
        };
        let repo = Candidate {
            kind: crate::forge::Kind::GitHub,
            host: "github.com".to_owned(),
            path: path.to_owned(),
            repo_id: id,
        };
        let home = self.config.path();
        confirmed::confirm(&HostScope::for_a_test(), home, &clone, &repo, &account, "")
            .expect("confirmed");
        self.trusts(name, path);
    }

    /// The person trusts clone `name` at `path` now.
    fn trusts(&self, name: &str, path: &str) {
        let clone = self.root.path().join("workspaces/alpha").join(name);
        let place = format!("github.com/{path}");
        let home = self.config.path();
        crate::forge::gitcredential::remote::record_for_a_test(home, &clone, &place)
            .expect("trusted");
    }

    /// The task of chat `worker` is in a folder of clone `name`.
    fn works_in(&self, worker: &str, name: &str) {
        self.changes(worker, |record| {
            record.place.worktree.as_mut().unwrap().repo = name.to_owned();
        });
    }

    /// Chat `asker` gives chat `worker` a task on `work`, `there_before` it or cut for it.
    fn gives_task(&self, asker: &str, worker: &str, there_before: bool) {
        let chat = |id: &str| ChatRef {
            chat: 1,
            id: Some(id.to_owned()),
            name: format!("chat {}", &id[id.len() - 1..]),
            persona: Some("builder".to_owned()),
        };
        let opening = Opening {
            mode: dispatchrecord::Mode::Task,
            asker: Asker {
                chat: chat(asker),
                workspace: Some("alpha".to_owned()),
                ..Asker::default()
            },
            persona: Some("builder".to_owned()),
            worker: Worker {
                chat: chat(worker),
                ..Worker::default()
            },
            task: None,
            place: Place {
                workspace: Some("alpha".to_owned()),
                worktree: Some(Worktree {
                    repo: "app".to_owned(),
                    piece: "work".to_owned(),
                    branch: Some("work".to_owned()),
                    there_before,
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                ..Place::default()
            },
            brief: "do it".to_owned(),
            report_owed: true,
        };
        dispatchrecord::open(self.root.path(), opening, jiff::Timestamp::now())
            .expect("a dispatch");
    }

    fn task_of(&self, worker: &str) -> Record {
        dispatchrecord::list(self.root.path())
            .into_iter()
            .find(|one| one.worker.chat.id.as_deref() == Some(worker))
            .expect("its dispatch")
    }

    fn ends(&self, worker: &str) {
        let ending = Ending {
            report: None,
            usage: None,
        };
        let id = self.task_of(worker).id;
        let now = jiff::Timestamp::now();
        assert!(dispatchrecord::close(self.root.path(), &id, ending, now).expect("closed"));
    }

    /// Changes the record of chat `worker`'s one dispatch.
    fn changes(&self, worker: &str, change: impl FnOnce(&mut Record)) {
        let mut record = self.task_of(worker);
        change(&mut record);
        self.writes(&record.id, &serde_json::to_string(&record).unwrap());
    }

    fn writes(&self, id: &str, text: &str) {
        let path = dispatchrecord::dir(self.root.path()).join(format!("{id}.json"));
        std::fs::write(path, text).unwrap();
    }

    /// Chat `worker`'s dispatch no longer reads as a record, and still names it.
    fn breaks(&self, worker: &str) {
        let id = self.task_of(worker).id;
        self.writes(&id, &format!("{{\"worker\":{{\"id\":\"{worker}\"}},"));
    }

    fn branch(tip: &str) -> CreatedBranch {
        CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: "work".into(),
            tip: tip.into(),
            fast_forward_only: false,
        }
    }

    fn pushes(&self, chat: &str, tip: &str, via: Via) {
        let pushed = [Self::branch(tip)];
        createdbranches::record_via(self.config.path(), PROJECT, chat, &pushed, Some(via))
            .expect("recorded");
    }

    /// `OLD`'s branch was given to `NEW`, which has ended; `MIDDLE` runs on it now.
    fn gives_it_on(&mut self) {
        let given = Given {
            by: TOP.to_owned(),
            from: OLD.to_owned(),
        };
        let at = Self::branch(TIP);
        createdbranches::record_give(self.config.path(), PROJECT, NEW, &given, &at).expect("given");
        self.ends(NEW);
        self.gives_task(TOP, MIDDLE, true);
        self.open = Some(vec![open(TOP), open(MIDDLE)]);
    }

    fn record_of_pushes(&self) -> std::path::PathBuf {
        createdbranches::file_in(self.config.path())
    }

    /// What `giver`'s give of `work` to `to` comes to.
    fn gives(&self, giver: &str, to: &str) -> Result<(), GiveRefused> {
        let give = Give {
            giver,
            to,
            repo: &self.repo,
            branch: "work",
        };
        let told = Told {
            merges: Mode::Log,
            open: self.open.as_deref(),
            typed_in: &|_| self.typed_in,
            away: &|_| self.away,
            forge_tip: self.forge_tip,
            rules: self.rules,
            waits_on: &|oid| {
                assert_eq!(oid, TIP, "asked of the head it would give");
                self.waits
            },
        };
        may_give(&GiveFacts::read(
            self.root.path(),
            self.config.path(),
            self.project_id,
            &give,
            &told,
        ))
    }

    fn refuses(&self) -> GiveRefused {
        self.gives(TOP, NEW).expect_err("refused")
    }

    fn unread(&self) -> Unread {
        match self.refuses() {
            GiveRefused::Unread { what, .. } => what,
            other => panic!("{other:?}"),
        }
    }
}

fn work() -> String {
    "work".to_owned()
}

#[test]
fn a_chat_above_an_ended_owner_and_a_running_task_on_its_branch_gives_it() {
    assert_eq!(World::new().gives(TOP, NEW), Ok(()));
}

#[test]
fn a_chat_that_is_not_above_both_gives_nothing() {
    let world = World::new();
    world.gives_task(TOP, MIDDLE, true);
    // The receiver, the old owner, one of the same asking chat, and a chat no record names.
    for giver in [NEW, OLD, MIDDLE, LOW] {
        let refused = world.gives(giver, NEW).expect_err(giver);
        assert!(
            matches!(&refused, GiveRefused::NotAboveOwner { owner, .. }
                if owner.as_deref() == Some("chat B")),
            "{giver}: {refused:?}"
        );
    }
    let refused = world.gives(TOP, LOW).expect_err("not a task of its");
    assert_eq!(refused, GiveRefused::NotAboveReceiver { receiver: None });
}

#[test]
fn a_branch_is_given_neither_to_the_giver_nor_back_to_its_ended_owner() {
    let world = World::new();
    let to_itself = GiveRefused::NotAboveReceiver {
        receiver: Some("open A".to_owned()),
    };
    assert_eq!(world.gives(TOP, TOP), Err(to_itself));
    let to_the_owner = GiveRefused::ReceiverNotRunning {
        receiver: Some("chat B".to_owned()),
    };
    assert_eq!(world.gives(TOP, OLD), Err(to_the_owner));
}

#[test]
fn a_receiver_on_another_repos_branch_of_the_same_name_is_not_on_the_branch() {
    let world = World::new();
    world.clones("web", "acme/web", 8);
    world.works_in(NEW, "web");
    let not_on_it = GiveRefused::ReceiverNotOnBranch {
        branch: work(),
        receiver: Some("open C".to_owned()),
    };
    assert_eq!(world.refuses(), not_on_it);
}

#[test]
fn a_branch_of_the_same_name_cut_in_another_repo_is_not_the_one_given() {
    let world = World::new();
    world.clones("web", "acme/web", 8);
    world.works_in(OLD, "web");
    assert_eq!(world.refuses(), GiveRefused::NotCut { branch: work() });
}

#[test]
fn a_folder_whose_repo_on_the_forge_is_not_known_refuses_a_give() {
    for worker in [OLD, NEW] {
        let world = World::new();
        world.works_in(worker, "gone");
        assert_eq!(world.unread(), Unread::FolderRepo, "no such clone");
    }

    let world = World::new();
    world.trusts("app", "acme/moved");
    assert_eq!(
        world.unread(),
        Unread::FolderRepo,
        "trusted at another address"
    );

    let world = World::new();
    world.clones("app", "acme/app", 8);
    assert_eq!(
        world.unread(),
        Unread::FolderRepo,
        "two repos at one address"
    );
}

#[test]
fn a_clone_is_told_by_its_repo_on_the_forge_and_not_by_its_folders_name() {
    let world = World::new();
    world.clones("another-name", "acme/app", 7);
    world.works_in(NEW, "another-name");
    assert_eq!(world.gives(TOP, NEW), Ok(()));
}

#[test]
fn without_the_key_no_chat_gives_and_one_further_up_is_told_it_is_the_steps() {
    let near = World::under("");
    let owner = Some("chat B".to_owned());
    assert_eq!(near.refuses(), GiveRefused::KeyOff);

    for (text, comes_to) in [
        ("", Err(GiveRefused::MoreThanOneStep { owner })),
        (KEY, Ok(())),
    ] {
        let world = World::under(text);
        world.gives_task(MIDDLE, TOP, true);
        assert_eq!(world.gives(MIDDLE, NEW), comes_to);
    }
}

#[test]
fn a_project_that_denies_lineage_has_no_gives() {
    let world = World::under(&format!("[policy]\nlineage = \"deny\"\n{KEY}"));
    assert_eq!(world.refuses(), GiveRefused::LineageDenied);
}

#[test]
fn an_owner_that_is_open_or_still_has_a_task_keeps_its_branch() {
    let mut world = World::new();
    let chats = world.open.as_mut().unwrap();
    chats.push(open(OLD));
    let owner = Some("open B".to_owned());
    let not_ended = GiveRefused::OwnerNotEnded {
        branch: work(),
        owner: owner.clone(),
    };
    assert_eq!(world.refuses(), not_ended);

    // One that waits on its request is hibernated, and open.
    world.open.as_mut().unwrap()[2].hibernated = Some(Hibernation {
        by: HibernatedBy::Idle,
        at: 0,
    });
    assert_eq!(world.refuses(), not_ended);

    world.typed_in = true;
    let the_persons = GiveRefused::ThePersons {
        branch: work(),
        owner,
    };
    assert_eq!(world.refuses(), the_persons);

    // Not open, and a dispatch of its has no end.
    let world = World::new();
    world.changes(OLD, |record| record.ended = None);
    assert!(matches!(world.refuses(), GiveRefused::OwnerNotEnded { .. }));
}

#[test]
fn a_branch_is_given_only_to_a_task_that_runs_here_beside_the_owner_and_on_that_branch() {
    let receiver = || Some("open C".to_owned());

    let mut world = World::new();
    world.open.as_mut().unwrap()[1].hibernated = Some(Hibernation {
        by: HibernatedBy::Idle,
        at: 0,
    });
    let not_running = GiveRefused::ReceiverNotRunning {
        receiver: receiver(),
    };
    assert_eq!(world.refuses(), not_running, "hibernated");

    let world = World::new();
    world.ends(NEW);
    assert_eq!(world.refuses(), not_running, "its task has ended");

    let mut world = World::new();
    world.open.as_mut().unwrap().pop();
    let closed = GiveRefused::ReceiverNotRunning {
        receiver: Some("chat C".to_owned()),
    };
    assert_eq!(world.refuses(), closed, "not open");

    let mut world = World::new();
    world.away = true;
    assert_eq!(
        world.refuses(),
        GiveRefused::ReceiverAway {
            receiver: receiver()
        }
    );

    let elsewhere = GiveRefused::ReceiverElsewhere {
        receiver: receiver(),
    };
    let world = World::new();
    world.changes(NEW, |record| {
        record.place.workspace = Some("beta".to_owned());
        record.asker.workspace = Some("beta".to_owned());
    });
    assert_eq!(world.refuses(), elsewhere, "another workspace");
    let world = World::new();
    world.changes(NEW, |record| {
        record.persona = Some("tester".to_owned());
        record.asker.chat.persona = Some("tester".to_owned());
    });
    assert_eq!(world.refuses(), elsewhere, "another persona");

    let not_on_it = GiveRefused::ReceiverNotOnBranch {
        branch: work(),
        receiver: receiver(),
    };
    type Change = fn(&mut Worktree);
    let changes: [Change; 3] = [
        |tree| tree.branch = Some("other".to_owned()),
        |tree| tree.branch = None,
        |tree| tree.there_before = false,
    ];
    for change in changes {
        let world = World::new();
        world.changes(NEW, |record| {
            change(record.place.worktree.as_mut().unwrap());
        });
        assert_eq!(world.refuses(), not_on_it);
    }
}

#[test]
fn a_branch_no_chats_push_stands_for_is_not_given() {
    let nobodys = GiveRefused::NoHeadOwner { branch: work() };

    let world = World::new();
    world.pushes(MIDDLE, TIP, Via::Allow);
    assert_eq!(world.refuses(), nobodys, "the person's Allow");

    let world = World::new();
    std::fs::remove_file(world.record_of_pushes()).unwrap();
    assert_eq!(world.refuses(), nobodys, "no line");

    let mut world = World::new();
    world.project_id = Some("another-project");
    assert_eq!(world.refuses(), nobodys, "another project's");
}

#[test]
fn a_branch_that_was_given_is_given_again_once_its_receiver_has_ended() {
    let mut world = World::new();
    world.gives_it_on();
    assert_eq!(world.gives(TOP, MIDDLE), Ok(()));
}

#[test]
fn a_branch_purlis_cut_for_no_chat_below_is_not_given() {
    let world = World::new();
    world.changes(OLD, |record| {
        record.place.worktree.as_mut().unwrap().there_before = true;
    });
    assert_eq!(world.refuses(), GiveRefused::NotCut { branch: work() });
}

#[test]
fn a_branch_the_project_or_the_forge_protects_is_not_given() {
    let protected = GiveRefused::Protected { branch: work() };
    let mut world = World::new();
    world.rules = Some(BranchRules::Protected);
    assert_eq!(world.refuses(), protected, "the forge's rules");

    let mut world = World::new();
    world.repo = world.repo.clone().with_protected_branches(&["wor*"]);
    assert_eq!(world.refuses(), protected, "the project's");
}

#[test]
fn a_branch_that_moved_or_waits_in_a_queue_is_not_given() {
    let mut world = World::new();
    world.forge_tip = Some(LATER);
    let moved = GiveRefused::Moved {
        branch: work(),
        recorded: TIP.to_owned(),
        now: LATER.to_owned(),
    };
    assert_eq!(world.refuses(), moved);

    let mut world = World::new();
    world.waits = Some(HeadWaits::Queued);
    assert_eq!(world.refuses(), GiveRefused::Queued { branch: work() });
}

#[test]
fn a_record_that_does_not_read_refuses_a_give() {
    let world = World::new();
    world.breaks(OLD);
    assert_eq!(world.unread(), Unread::OwnersRecord);

    let world = World::new();
    world.breaks(NEW);
    assert_eq!(world.unread(), Unread::ReceiversRecord);

    // The chat purlis cut the branch for, which has given it since.
    let mut world = World::new();
    world.gives_it_on();
    world.breaks(OLD);
    assert_eq!(
        world.gives(TOP, MIDDLE),
        Err(GiveRefused::Unread {
            branch: work(),
            what: Unread::PushersRecord
        })
    );

    let mut world = World::new();
    world.open = None;
    assert_eq!(world.unread(), Unread::OpenChats);

    // A line after the last push may be a newer one.
    let world = World::new();
    let mut lines = std::fs::read_to_string(world.record_of_pushes()).unwrap();
    lines.push_str("{\"project_id\":\n");
    std::fs::write(world.record_of_pushes(), lines).unwrap();
    assert_eq!(world.unread(), Unread::Pushes);

    let mut world = World::new();
    world.project_id = None;
    assert_eq!(world.unread(), Unread::Pushes, "whose any push is");

    for rules in [None, Some(BranchRules::Unreadable)] {
        let mut world = World::new();
        world.rules = rules;
        assert_eq!(world.unread(), Unread::Protection);
    }

    let mut world = World::new();
    world.forge_tip = None;
    assert_eq!(world.unread(), Unread::ForgeTip);

    let mut world = World::new();
    world.waits = Some(HeadWaits::ListUnread);
    assert_eq!(world.unread(), Unread::Queue);
}

/// R-109: the sentence of `refused`, by the variant alone, so that one added without a sentence here
/// does not compile. Those of [`may_give`]'s conditions and of each [`Unread`] are in the two tables
/// above, and here again only where no table has them.
fn sentence_of(refused: &GiveRefused) -> Option<&'static str> {
    Some(match refused {
        GiveRefused::Elsewhere => {
            "Give refused: this chat runs on a runner or a native host, so it gives no branch. A \
             chat that runs on the computer purlis's window is on can."
        }
        GiveRefused::NoRoute => {
            "Give refused: this chat has no forge route, so it gives no branch."
        }
        GiveRefused::NoSuchFolder { .. } => {
            "Give refused: `app/parser` is no task's branch folder here. Name one on the branch, by \
             its path or as `<repo>/<piece>`."
        }
        GiveRefused::NotServed { .. } => {
            "Give refused: this chat's forge route doesn't serve the repo `app/parser` is of."
        }
        GiveRefused::NoSuchChat { .. } => "Give refused: no chat `12` is open here.",
        GiveRefused::ProjectIdUnread => {
            "Give refused: purlis can't read this project's id. Only the person can repair it; tell \
             them so."
        }
        GiveRefused::InFlight { .. } => {
            "Give refused: a push to `work` is still running after 60 s. Try again when it has \
             finished."
        }
        GiveRefused::LogUnwritten => {
            "Give refused: purlis can't write its enforcement log, so it gives no branch."
        }
        GiveRefused::NotRecorded { .. } => {
            "Give refused: purlis could not write down that `work` is given, so it is not. Try again."
        }
        GiveRefused::MergesHeld
        | GiveRefused::LineageDenied
        | GiveRefused::NoHeadOwner { .. }
        | GiveRefused::NotAboveOwner { .. }
        | GiveRefused::NotAboveReceiver { .. }
        | GiveRefused::KeyOff
        | GiveRefused::MoreThanOneStep { .. }
        | GiveRefused::ThePersons { .. }
        | GiveRefused::OwnerNotEnded { .. }
        | GiveRefused::ReceiverNotRunning { .. }
        | GiveRefused::ReceiverAway { .. }
        | GiveRefused::ReceiverElsewhere { .. }
        | GiveRefused::ReceiverNotOnBranch { .. }
        | GiveRefused::NotCut { .. }
        | GiveRefused::Protected { .. }
        | GiveRefused::Moved { .. }
        | GiveRefused::Queued { .. }
        | GiveRefused::Pressed { .. }
        | GiveRefused::BeingGiven { .. }
        | GiveRefused::Unread { .. } => return None,
    })
}

#[test]
fn each_refusal_only_the_app_finds_has_one_sentence_of_its_own() {
    let folder = || "app/parser".to_owned();
    let mut said = std::collections::BTreeSet::new();
    for refused in [
        GiveRefused::Elsewhere,
        GiveRefused::NoRoute,
        GiveRefused::NoSuchFolder { folder: folder() },
        GiveRefused::NotServed { folder: folder() },
        GiveRefused::NoSuchChat {
            to: "12".to_owned(),
        },
        GiveRefused::ProjectIdUnread,
        GiveRefused::InFlight { branch: work() },
        GiveRefused::LogUnwritten,
        GiveRefused::NotRecorded { branch: work() },
    ] {
        let says = refused.to_string();
        assert_eq!(Some(says.as_str()), sentence_of(&refused));
        assert!(said.insert(says), "{refused:?} is its own");
    }
}

/// R-109: what the chat that had the branch is told of its push after the give.
#[test]
fn a_chat_that_had_the_branch_is_told_who_has_it_now_and_whom_to_tell() {
    assert_eq!(
        old_owner_told(Some("steward"), "work", Some("finish the parser")),
        "purlis: `work` was given to `finish the parser`, so this chat can't push to it. Tell \
         `steward` what needs to change."
    );
    assert_eq!(
        old_owner_told(None, "work", None),
        "purlis: `work` was given to another chat, so this chat can't push to it. Tell the chat that \
         gave it what needs to change."
    );
}

/// R-143, R-266: each sentence of a give that is made.
#[test]
fn a_give_says_who_pushes_the_branch_now_to_each_who_is_told() {
    let tip = "1234567890abcdef1234567890abcdef12345678";
    let said = Said {
        giver: Some("steward"),
        owner: Some("add the parser"),
        receiver: Some("finish the parser"),
        repo: "acme/app",
        branch: "work",
        tip,
    };
    assert_eq!(
        said.to_the_giver(),
        "Gave `work` to `finish the parser`. Only it pushes there now; this chat can't."
    );
    let told = "`steward` gave this chat `work`. This chat may push to it, building on \
                `1234567890ab`.";
    assert_eq!(said.to_the_receiver(), told);
    let outcome = crate::askoutcome::Outcome {
        about: crate::askoutcome::About::GivenBranch {
            branch: "work".to_owned(),
            by: Some("steward".to_owned()),
        },
        answer: crate::askoutcome::Answer::Given { at: tip.to_owned() },
    };
    assert_eq!(outcome.line(), format!("\u{2b22} purlis: {told}"));
    let update = said.update(Some(3), 9);
    assert_eq!(update.kind, crate::inboxupdates::Kind::BranchGiven);
    assert_eq!(
        update.says,
        "`steward` gave `work` of `acme/app` to `finish the parser`, at `1234567890ab`. `add the \
         parser` had it before."
    );
    assert_eq!((update.session, update.at), (Some(3), 9));
}
