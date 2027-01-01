// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Each condition of a give failing alone: first as a fact, then as the app's own records say it.

use super::*;
use crate::dispatchrecord::{self, Asker, ChatRef, Ending, Opening, Place, Worker, Worktree};
use crate::forge::createdbranches::{self, CreatedBranch, Given, Via};
use crate::forge::proxy::{ForgeRepoId, Kind};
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
        receiver: Some(Receiver {
            runs: true,
            here: true,
            with_the_owner: true,
            on_the_branch: true,
        }),
        cut_below: Some(true),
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
            |f| f.receiver.as_mut().unwrap().on_the_branch = false,
            "`new` wasn't started on `work`",
        ),
        (
            |f| f.cut_below = Some(false),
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
            |f| f.cut_below = None,
            Unread::Pushes,
            "purlis can't read its record of who pushed `work`",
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
            |f| f.receiver = None,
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
        world.gives_task(TOP, OLD, false);
        world.ends(OLD);
        world.gives_task(TOP, NEW, true);
        world.pushes(OLD, TIP, Via::Route);
        world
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
fn without_the_key_no_chat_gives_and_one_further_up_is_told_it_is_the_steps() {
    let near = World::under("");
    let owner = Some("chat B".to_owned());
    assert_eq!(
        near.refuses(),
        GiveRefused::KeyOff {
            owner: owner.clone(),
            one_step: true
        }
    );

    for (text, comes_to) in [
        (
            "",
            Err(GiveRefused::KeyOff {
                owner,
                one_step: false,
            }),
        ),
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
    let given = Given {
        by: TOP.to_owned(),
        from: OLD.to_owned(),
    };
    let at = World::branch(TIP);
    createdbranches::record_give(world.config.path(), PROJECT, NEW, &given, &at).expect("given");
    world.ends(NEW);
    world.gives_task(TOP, MIDDLE, true);
    world.open = Some(vec![open(TOP), open(MIDDLE)]);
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
