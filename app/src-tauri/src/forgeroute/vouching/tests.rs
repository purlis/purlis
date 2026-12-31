// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Who may vouch for a request's head, and for which commit (#10645). The records are the app's
//! own, in folders of the test's; the forge is a stand-in that says where one request stands.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use purlis_core::chatrecords::{ChatRecord, StartedBy};
use purlis_core::dispatchrecord::{self, Asker, ChatRef, Mode, Opening, Place, Worker};
use purlis_core::forge::ForgeError;
use purlis_core::forge::createdbranches::{self, CreatedBranch, HeadToMerge, Via};
use purlis_core::forge::pr::HeadAt;
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Credential, CredentialRequest, ForgeRepoId, Kind, Node, PullHead, PullRef,
    TokenKind,
};
use purlis_core::forge::requestvouch::{self, Verdict, Vouch, Vouched};
use purlis_core::reopen::{
    self, Arrival, CarriedRoot, CloneSeat, HandedFrom, Hibernation, Identity, Owed, ReopenedTask,
};
use purlis_core::scaffold::planefile::id_to_hold_by;

use super::super::prod::ConfirmedRecorded;
use super::super::{
    Bound, Credentials, Listener, PushGate, Recorded, Repos, SignInFailure, objects,
};
use super::*;
use crate::anystep::AnyStep;
use crate::forgeroute::tests::logged;

mod at_the_merge;

const STEWARD: &str = "01K6R00T00000000000000000A";
const TASK: &str = "01K6R00T00000000000000000B";
const OTHER_TASK: &str = "01K6R00T00000000000000000C";
const BELOW: &str = "01K6R00T00000000000000000D";
const ANOTHER: &str = "01K6R00T00000000000000000E";
const GONE: &str = "01K6R00T00000000000000000F";

const HOST: &str = "github.com";
const REPO: &str = "acme/app";
const REPO_ID: u64 = 41;
const BRANCH: &str = "task/parser";
const REQUEST: u64 = 12;

const WHO: &str = "A chat above the one that pushed it can, or a chat in another lineage.";

fn head_sha() -> String {
    "ab".repeat(20)
}

/// A chat the person started.
fn mine(id: &str) -> Chat {
    Chat {
        program: "claude".to_owned(),
        identity: Identity {
            id: Some(id.to_owned()),
            ..Default::default()
        },
        ..Default::default()
    }
}

/// A chat another one dispatched, whose record names `root`.
fn dispatched(id: &str, root: &str) -> Chat {
    Chat {
        from: Some(HandedFrom {
            id: None,
            chat: 1,
            name: "steward 1".to_owned(),
            workspace: purlis_core::active::Place::PlaneRoot,
            report: Owed::Due,
            mode: purlis_core::reopen::Mode::Task,
            depth: 1,
            root: Some(root.to_owned()),
            above: None,
            by_person: false,
            long: false,
            policy: None,
        }),
        ..mine(id)
    }
}

/// A chat **Resume** started from `source`, carrying `root`.
fn resumed(id: &str, source: &str, root: CarriedRoot) -> Chat {
    let mut chat = mine(id);
    chat.identity.resumed_from = Some(source.to_owned());
    chat.identity.root = Some(root);
    chat
}

/// The app's records of one project, on this machine: nothing here is asked of a forge.
struct World {
    config: tempfile::TempDir,
    _dir: tempfile::TempDir,
    project: PathBuf,
    open: Vec<Chat>,
}

impl World {
    fn new(open: Vec<Chat>) -> Self {
        let dir = tempfile::tempdir().expect("a project");
        let project = std::fs::canonicalize(dir.path()).expect("its path");
        Self {
            config: tempfile::tempdir().expect("a config folder"),
            _dir: dir,
            project,
            open,
        }
    }

    /// The steward and its task, whose push made the request's head: what most cases start from.
    fn with_a_task(others: Vec<Chat>) -> Self {
        let mut open = vec![mine(STEWARD), dispatched(TASK, STEWARD)];
        open.extend(others);
        let world = Self::new(open);
        world.dispatches(STEWARD, TASK);
        world.pushes(TASK);
        world
    }

    fn dispatches(&self, asker: &str, worker: &str) -> String {
        self.asks(asker, worker, "steward", "alpha", Mode::Task)
    }

    fn asks(
        &self,
        asker: &str,
        worker: &str,
        persona: &str,
        workspace: &str,
        mode: Mode,
    ) -> String {
        let chat = |id: &str, persona: &str| ChatRef {
            chat: 1,
            id: Some(id.to_owned()),
            name: "a chat".to_owned(),
            persona: Some(persona.to_owned()),
        };
        let opening = Opening {
            mode,
            asker: Asker {
                chat: chat(asker, "steward"),
                workspace: Some("alpha".to_owned()),
                ..Default::default()
            },
            persona: Some(persona.to_owned()),
            worker: Worker {
                chat: chat(worker, persona),
                ..Default::default()
            },
            task: None,
            place: Place {
                workspace: Some(workspace.to_owned()),
                ..Default::default()
            },
            brief: "Do the work.".to_owned(),
            report_owed: mode == Mode::Task,
        };
        dispatchrecord::open(&self.project, opening, jiff::Timestamp::now())
            .expect("a dispatch")
            .id
    }

    fn pushes(&self, chat: &str) {
        self.pushed(&self.project_id(), chat, Via::Route);
    }

    fn pushed(&self, project_id: &str, chat: &str, via: Via) {
        let made = CreatedBranch {
            host: HOST.to_owned(),
            repo: REPO.to_owned(),
            repo_id: Some(REPO_ID),
            branch: BRANCH.to_owned(),
            tip: head_sha(),
            fast_forward_only: false,
        };
        createdbranches::record_via(self.config.path(), project_id, chat, &[made], Some(via))
            .expect("recorded");
    }

    fn project_id(&self) -> String {
        id_to_hold_by(&self.project).expect("the project's id")
    }

    /// `chat` has closed: only its closed record is left, and that only where `kept`.
    fn closes(&mut self, chat: &str, kept: bool) {
        let at = self
            .open
            .iter()
            .position(|one| one.identity.id.as_deref() == Some(chat))
            .expect("an open chat");
        let was = self.open.remove(at);
        if kept {
            let record = ChatRecord {
                number: 9,
                id: chat.to_owned(),
                title: "a chat".to_owned(),
                started: "2026-12-26T09:00:00Z".to_owned(),
                ended: "2026-12-26T10:00:00Z".to_owned(),
                started_by: StartedBy::Person,
                place: "alpha".to_owned(),
                earlier: Vec::new(),
                chat: Some(was),
            };
            purlis_core::chatrecords::keep(&self.project, &record).expect("its record");
        }
    }

    /// `chat` says `verdict` of the head: the sentence it is refused with, where it is.
    fn says(&self, chat: &str, verdict: Verdict) -> Result<(), String> {
        let sha = head_sha();
        let head = HeadToMerge {
            host: HOST,
            repo_id: REPO_ID,
            branch: BRANCH,
            sha: &sha,
            request: Some(REQUEST),
            base_ref: Some("main"),
        };
        self.says_of(chat, &head, verdict)
    }

    fn says_of(&self, chat: &str, head: &HeadToMerge<'_>, verdict: Verdict) -> Result<(), String> {
        self.vouched(chat, head, verdict, "Read it through.")
            .map(|_| ())
    }

    fn vouched(
        &self,
        chat: &str,
        head: &HeadToMerge<'_>,
        verdict: Verdict,
        summary: &str,
    ) -> Result<super::Vouched, String> {
        ConfirmedRecorded::new(self.config.path().to_owned())
            .vouch(
                &self.project,
                &self.open,
                chat,
                head,
                &Said { verdict, summary },
            )
            .map_err(|why| why.to_string())
    }

    /// Every vouch recorded for the head.
    fn vouches(&self) -> Vec<Vouch> {
        requestvouch::vouched(
            self.config.path(),
            &self.project_id(),
            HOST,
            REPO_ID,
            BRANCH,
            &head_sha(),
        )
        .expect("the record reads")
    }

    /// `chat` is recorded, whichever it says.
    fn counts(&self, chat: &str) {
        for verdict in [Verdict::Ready, Verdict::NotReady] {
            assert_eq!(self.says(chat, verdict), Ok(()), "{verdict:?}");
            let kept = self.vouches();
            assert_eq!(
                kept.iter()
                    .map(|v| (v.chat.as_str(), v.verdict))
                    .collect::<Vec<_>>(),
                [(chat, verdict)]
            );
        }
    }

    /// `chat` is refused with `why`, whichever it says, and nothing is recorded.
    fn refuses(&self, chat: &str, why: &str) {
        for verdict in [Verdict::Ready, Verdict::NotReady] {
            assert_eq!(self.says(chat, verdict), Err(why.to_owned()), "{verdict:?}");
        }
        assert_eq!(self.vouches(), []);
    }
}

fn pushed_it() -> String {
    format!("This chat pushed to `{BRANCH}`, so it can't vouch for request 12. {WHO}")
}

fn same_lineage() -> String {
    format!(
        "This chat is in the same lineage as the one that pushed the head of request 12 and isn't \
         above it by 8 steps or fewer, so it can't vouch for it. {WHO}"
    )
}

fn lineage_unknown() -> String {
    format!(
        "purlis can't tell which lineage this chat is in, so it can't vouch for request 12. {WHO}"
    )
}

#[test]
fn the_chat_that_dispatched_the_head_owner_is_recorded_ready_or_not() {
    World::with_a_task(vec![]).counts(STEWARD);
}

#[test]
fn a_chat_of_another_lineage_is_recorded_ready_or_not() {
    let world = World::with_a_task(vec![mine(ANOTHER), dispatched(BELOW, ANOTHER)]);
    world.counts(ANOTHER);
    // And a task there: which lineage is what counts, not who started it.
    let world = World::with_a_task(vec![mine(ANOTHER), dispatched(BELOW, ANOTHER)]);
    world.dispatches(ANOTHER, BELOW);
    world.counts(BELOW);
}

/// R-065, G11: how far a merge may reach is the project's policy's to say, and how far a vouch
/// may is not. This project's says nothing, so a merge reaches one step.
#[test]
fn a_chat_as_many_steps_above_as_purlis_ever_reads_may_vouch_whatever_the_policy_says() {
    let chat = |n: usize| format!("01K6R00T000000000000000{n:03}");
    let most = dispatchrecord::ABOVE_MAX_HOPS;
    let mut open = vec![mine(&chat(0))];
    open.extend((1..=most + 1).map(|n| dispatched(&chat(n), &chat(0))));
    let world = World::new(open);
    for n in 1..=most + 1 {
        world.dispatches(&chat(n - 1), &chat(n));
    }
    world.pushes(&chat(most + 1));

    world.refuses(&chat(0), &same_lineage());
    world.counts(&chat(1));
}

#[test]
fn the_head_owner_is_refused() {
    World::with_a_task(vec![]).refuses(TASK, &pushed_it());
}

#[test]
fn a_chat_that_ever_pushed_the_branch_is_refused_even_above_the_head_owner() {
    let world = World::with_a_task(vec![mine(ANOTHER)]);
    for chat in [STEWARD, ANOTHER] {
        world.pushes(chat);
    }
    world.pushes(TASK);
    world.refuses(STEWARD, &pushed_it());
    world.refuses(ANOTHER, &pushed_it());
}

#[test]
fn a_chat_below_the_head_owner_is_refused() {
    let world = World::with_a_task(vec![dispatched(BELOW, STEWARD)]);
    world.dispatches(TASK, BELOW);
    world.refuses(
        BELOW,
        &format!(
            "This chat is below the one that pushed the head of request 12, so it can't vouch for \
             it. {WHO}"
        ),
    );
}

#[test]
fn two_tasks_of_one_asking_chat_are_refused_for_each_others_heads() {
    for (owner, says) in [(TASK, OTHER_TASK), (OTHER_TASK, TASK)] {
        let world = World::new(vec![
            mine(STEWARD),
            dispatched(TASK, STEWARD),
            dispatched(OTHER_TASK, STEWARD),
        ]);
        world.dispatches(STEWARD, TASK);
        world.dispatches(STEWARD, OTHER_TASK);
        world.pushes(owner);
        world.refuses(says, &same_lineage());
    }
}

#[test]
fn a_chat_the_steward_handed_work_to_is_refused_for_its_tasks_head() {
    let world = World::with_a_task(vec![dispatched(OTHER_TASK, STEWARD)]);
    world.asks(STEWARD, OTHER_TASK, "steward", "alpha", Mode::Handoff);
    world.refuses(OTHER_TASK, &same_lineage());
}

#[test]
fn a_chat_of_the_lineage_in_another_persona_or_workspace_is_refused() {
    for (persona, workspace) in [("devops", "alpha"), ("steward", "beta")] {
        let world = World::with_a_task(vec![dispatched(OTHER_TASK, STEWARD)]);
        world.asks(STEWARD, OTHER_TASK, persona, workspace, Mode::Task);
        world.refuses(OTHER_TASK, &same_lineage());
    }
}

#[test]
fn a_head_owner_that_closed_is_still_in_its_lineage_and_one_whose_record_is_gone_is_in_none() {
    let mut world = World::with_a_task(vec![dispatched(OTHER_TASK, STEWARD)]);
    world.dispatches(STEWARD, OTHER_TASK);
    world.closes(TASK, true);
    world.refuses(OTHER_TASK, &same_lineage());

    // A chat the person started, closed long ago: nothing says which lineage it was in.
    let mut world = World::new(vec![mine(TASK), mine(ANOTHER)]);
    world.pushes(TASK);
    world.closes(TASK, false);
    world.refuses(
        ANOTHER,
        "purlis can't tell which lineage the chat that pushed the head of request 12 is in, so \
         this chat can't vouch for it. A chat above that one can.",
    );
}

#[test]
fn a_chat_with_no_lineage_purlis_can_tell_is_refused() {
    let mut chat = mine(ANOTHER);
    chat.reopened = Some(ReopenedTask { by_person: false });
    World::with_a_task(vec![chat]).refuses(ANOTHER, &lineage_unknown());
    // And one the app has no record of at all.
    World::with_a_task(vec![]).refuses(GONE, &lineage_unknown());
}

/// Which reading *another lineage* rests on: a root written on a chat's record counts only where
/// purlis knows that chat for a root. A chat resumed before roots were carried gave what it
/// dispatched its own id.
#[test]
fn a_root_a_chats_record_names_counts_only_where_purlis_knows_that_chat_for_a_root() {
    let mut old = mine(ANOTHER);
    old.identity.resumed_from = Some(STEWARD.to_owned());
    let task_of_it = dispatched(BELOW, ANOTHER);
    assert_eq!(task_of_it.lineage_root(), Some(ANOTHER), "as written");
    World::with_a_task(vec![old, task_of_it]).refuses(BELOW, &lineage_unknown());

    World::with_a_task(vec![dispatched(BELOW, GONE)]).refuses(BELOW, &lineage_unknown());
}

#[test]
fn a_head_another_projects_chat_pushed_is_refused() {
    let world = World::new(vec![mine(ANOTHER)]);
    world.pushed("another-project", TASK, Via::Route);
    world.refuses(
        ANOTHER,
        "A chat of another project pushed the head of request 12, so this chat can't vouch for \
         it. A chat of that project can.",
    );
}

#[test]
fn a_task_of_a_reopened_task_is_refused_in_the_lineage_the_task_was_in() {
    let mut reopened = mine(OTHER_TASK);
    reopened.reopened = Some(ReopenedTask { by_person: false });
    reopened.identity.root = Some(CarriedRoot::Of(STEWARD.to_owned()));
    let world = World::with_a_task(vec![reopened, dispatched(BELOW, STEWARD)]);
    world.dispatches(OTHER_TASK, BELOW);
    world.refuses(BELOW, &same_lineage());
    world.refuses(OTHER_TASK, &same_lineage());
}

#[test]
fn a_task_of_a_resumed_asking_chat_is_refused_in_the_lineage_that_was_resumed() {
    let again = resumed(ANOTHER, STEWARD, CarriedRoot::Of(STEWARD.to_owned()));
    let mut world = World::with_a_task(vec![again, dispatched(BELOW, STEWARD)]);
    world.closes(STEWARD, true);
    world.dispatches(ANOTHER, BELOW);
    world.refuses(BELOW, &same_lineage());
}

#[test]
fn a_resumed_chat_is_refused_by_the_name_of_the_chat_it_came_from() {
    let why = format!(
        "This chat was resumed from `{STEWARD}`, so it can't vouch for that lineage. {WHO}"
    );
    for root in [CarriedRoot::Of(STEWARD.to_owned()), CarriedRoot::Unknown] {
        let world = World::with_a_task(vec![resumed(ANOTHER, STEWARD, root)]);
        world.refuses(ANOTHER, &why);
    }
    // One whose source's record named no chat.
    let from_nobody = resumed(ANOTHER, A_CHAT_NOT_NAMED, CarriedRoot::Unknown);
    World::with_a_task(vec![from_nobody]).refuses(
        ANOTHER,
        &format!(
            "This chat was resumed from one purlis can't name, so it can't vouch for that \
             lineage. {WHO}"
        ),
    );
}

#[test]
fn a_head_no_chats_push_stands_for_is_refused_for_every_chat() {
    let why = "purlis has no record of a chat that pushed the head of request 12, so no chat can \
               vouch for it. The person can merge it.";
    World::new(vec![mine(ANOTHER)]).refuses(ANOTHER, why);
    // The person let a chat push it: that chat is no head owner.
    let world = World::new(vec![mine(STEWARD), mine(ANOTHER)]);
    world.pushed(&world.project_id(), STEWARD, Via::Allow);
    world.refuses(ANOTHER, why);
}

#[test]
fn a_dispatch_record_that_does_not_read_refuses_the_vouch() {
    let why = "Nothing was recorded: purlis can't read every record of which chat started which. \
               Only the person can repair them; tell them so.";
    // It names the head owner and is cut short.
    let world = World::with_a_task(vec![mine(ANOTHER)]);
    let id = world.dispatches(ANOTHER, TASK);
    let path = dispatchrecord::dir(&world.project).join(format!("{id}.json"));
    let text = std::fs::read_to_string(&path).expect("a record");
    let end = text.rfind(TASK).expect("the worker") + TASK.len();
    std::fs::write(&path, &text[..end]).expect("cut short");
    world.refuses(STEWARD, why);
    world.refuses(ANOTHER, why);
}

#[test]
fn a_record_of_pushes_that_does_not_read_whole_refuses_the_vouch() {
    let world = World::with_a_task(vec![]);
    let path = createdbranches::file_in(world.config.path());
    let mut text = std::fs::read_to_string(&path).expect("the record");
    text.push_str("{\"project_id\":\"p\",\"chat\":\"01K6\n");
    std::fs::write(&path, text).expect("a line cut short");
    world.refuses(
        STEWARD,
        &format!(
            "Nothing was recorded: purlis can't read its record of which chat pushed what (`{}`, \
             line 2). Only the person can repair it; tell them so.",
            path.display()
        ),
    );
}

#[test]
fn a_record_of_vouches_that_does_not_read_takes_no_vouch_and_says_where() {
    let world = World::with_a_task(vec![]);
    let path = requestvouch::file_in(world.config.path());
    std::fs::create_dir_all(path.parent().expect("a folder")).expect("its folder");
    std::fs::write(&path, "not a vouch\n").expect("a line");
    assert_eq!(
        world.says(STEWARD, Verdict::Ready),
        Err(format!(
            "Nothing was recorded: purlis can't read its record of vouches (`{}`, line 1). Only \
             the person can repair it; tell them to run `purlis doctor`.",
            path.display()
        ))
    );
    assert_eq!(
        std::fs::read_to_string(&path).expect("the file"),
        "not a vouch\n"
    );
}

/// Q-M10: a vouch is for one request into one base.
#[test]
fn a_head_with_no_base_or_no_request_is_never_recorded() {
    let world = World::with_a_task(vec![]);
    let sha = head_sha();
    let whole = HeadToMerge {
        host: HOST,
        repo_id: REPO_ID,
        branch: BRANCH,
        sha: &sha,
        request: Some(REQUEST),
        base_ref: Some("main"),
    };
    for base_ref in [None, Some("")] {
        let head = HeadToMerge { base_ref, ..whole };
        let said = world.says_of(STEWARD, &head, Verdict::Ready);
        let why = "Nothing was recorded: the forge names no branch request 12 merges into, so no \
                   chat can vouch for it. The person can look at it on the forge.";
        assert_eq!(said, Err(why.to_owned()));
    }
    let head = HeadToMerge {
        request: None,
        ..whole
    };
    let said = world.says_of(STEWARD, &head, Verdict::Ready);
    let why = "Nothing was recorded: no request was named. Vouch again with the request's number.";
    assert_eq!(said, Err(why.to_owned()));
    assert_eq!(world.vouches(), []);
}

/// Without it no chat's lineage is known, so no chat but one above could do better.
#[test]
fn a_record_of_closed_chats_that_does_not_read_is_named_as_what_is_wrong() {
    let mut world = World::with_a_task(vec![mine(ANOTHER), mine(GONE)]);
    world.closes(GONE, true);
    let path = purlis_core::chatrecords::path(&world.project);
    std::fs::write(&path, "not a record").expect("a file that does not read");
    world.refuses(
        ANOTHER,
        "Nothing was recorded: purlis can't read its record of closed chats, so it can't tell \
         which lineage a chat is in. Only the person can repair it; tell them so.",
    );
    world.counts(STEWARD);
}

/// R-074: who is named, and as what.
#[test]
fn the_comment_names_both_chats_by_title_or_persona_and_never_by_a_number() {
    let sha = head_sha();
    let head = HeadToMerge {
        host: HOST,
        repo_id: REPO_ID,
        branch: BRANCH,
        sha: &sha,
        request: Some(REQUEST),
        base_ref: Some("main"),
    };
    let comment = |world: &World| {
        world
            .vouched(STEWARD, &head, Verdict::Ready, "Read it through.")
            .expect("it may vouch")
            .comment
    };
    let mut world = World::with_a_task(vec![]);
    for chat in &mut world.open {
        chat.name = "31".to_owned();
        chat.persona = Some("steward".to_owned());
    }
    world.open[1].label = Some("add the parser".to_owned());
    let said = comment(&world);
    assert!(
        said.starts_with(&format!("purlis: the chat `steward` (`{STEWARD}`) said ")),
        "{said}"
    );
    let pushed_it = "The chat that pushed it: `add the parser`. ";
    assert!(said.contains(pushed_it), "{said}");
    assert!(!said.contains("31"), "{said}");
    // Closed, it is still known by its title.
    world.closes(TASK, true);
    assert!(comment(&world).contains(pushed_it));
    // And by its lasting id once nothing is kept of it.
    let mut world = World::with_a_task(vec![]);
    world.closes(TASK, false);
    let said = comment(&world);
    assert!(
        said.contains(&format!("The chat that pushed it: `{TASK}`. ")),
        "{said}"
    );
}

/// R-068, R-069.
#[test]
fn a_vouch_whose_comment_cannot_be_posted_is_not_recorded() {
    let sha = head_sha();
    let head = HeadToMerge {
        host: HOST,
        repo_id: REPO_ID,
        branch: BRANCH,
        sha: &sha,
        request: Some(REQUEST),
        base_ref: Some("main"),
    };
    let mut world = World::with_a_task(vec![]);
    let in_the_project = format!("See {}/notes", world.project.display());
    for summary in [
        "one\ntwo",
        "/merge",
        "/label ~bug",
        "lgtm",
        "lgtm.",
        in_the_project.as_str(),
        "See /opt/x",
    ] {
        let why = world
            .vouched(STEWARD, &head, Verdict::Ready, summary)
            .expect_err("it can't be posted");
        assert!(
            why.starts_with("Nothing was recorded: the summary "),
            "{why}"
        );
    }
    assert_eq!(world.vouches(), []);
    // Its own title is the person's to mend, so it is left out and the vouch stands.
    world.open[0].label = Some("one\ntwo".to_owned());
    let said = world
        .vouched(STEWARD, &head, Verdict::Ready, "Read it through.")
        .expect("it may vouch")
        .comment;
    assert!(
        said.starts_with(&format!("purlis: the chat `{STEWARD}` said ")),
        "{said}"
    );
    assert_eq!(world.vouches().len(), 1);
}

// ---- what the vouches come to at a merge (#10655) ----

fn ready(chat: &str) -> Vouched {
    Vouched::Ready(chat.to_owned())
}

fn not_ready(chat: &str) -> Vouched {
    Vouched::NotReady(chat.to_owned())
}

/// The head every merge here is of.
fn head_at(sha: &str) -> HeadToMerge<'_> {
    HeadToMerge {
        host: HOST,
        repo_id: REPO_ID,
        branch: BRANCH,
        sha,
        request: Some(REQUEST),
        base_ref: Some("main"),
    }
}

impl World {
    /// The project's record of open chats, as the app writes it behind the window, names `chats`.
    fn on_disk(&self, chats: Vec<Chat>) {
        let record = reopen::Record {
            chats,
            dealt: 40,
            ..Default::default()
        };
        reopen::write(&self.project, &record).expect("the record of open chats");
    }

    /// What the vouches come to at a merge of `head` the steward sends now, with the chats the
    /// window has open.
    fn at_a_merge_of(&self, head: &HeadToMerge<'_>) -> Vouched {
        ConfirmedRecorded::new(self.config.path().to_owned())
            .standing(&self.project, STEWARD, head, &self.open)
            .vouched
    }

    fn at_the_merge(&self) -> Vouched {
        self.at_a_merge_of(&head_at(&head_sha()))
    }

    /// `chat` says `verdict`, and is recorded.
    fn said(&self, chat: &str, verdict: Verdict) {
        assert_eq!(self.says(chat, verdict), Ok(()), "{chat} {verdict:?}");
    }
}

#[test]
fn a_ready_vouch_from_above_or_from_another_lineage_stands_at_the_merge_of_that_head_alone() {
    for (chat, others) in [(STEWARD, vec![]), (ANOTHER, vec![mine(ANOTHER)])] {
        let world = World::with_a_task(others);
        assert_eq!(
            world.at_the_merge(),
            Vouched::Nobody,
            "nobody said anything"
        );
        world.said(chat, Verdict::Ready);
        assert_eq!(world.at_the_merge(), ready(chat));

        let (sha, elsewhere) = (head_sha(), "cd".repeat(20));
        for (what, head, comes_to) in [
            (
                "another commit",
                head_at(&elsewhere),
                Vouched::EarlierHead(sha.clone()),
            ),
            (
                "another request",
                HeadToMerge {
                    request: Some(REQUEST + 1),
                    ..head_at(&sha)
                },
                Vouched::Nobody,
            ),
            (
                "a base changed since",
                HeadToMerge {
                    base_ref: Some("release"),
                    ..head_at(&sha)
                },
                Vouched::BaseChanged,
            ),
            (
                "a base not read",
                HeadToMerge {
                    base_ref: None,
                    ..head_at(&sha)
                },
                Vouched::Nobody,
            ),
        ] {
            assert_eq!(world.at_a_merge_of(&head), comes_to, "{what}");
        }
    }
}

#[test]
fn a_line_with_no_project_or_no_repo_vouches_for_nothing_at_the_merge() {
    let world = World::with_a_task(vec![]);
    world.said(STEWARD, Verdict::Ready);
    let path = requestvouch::file_in(world.config.path());
    let whole = std::fs::read_to_string(&path).expect("the record");
    assert_eq!(world.at_the_merge(), ready(STEWARD), "as it was recorded");
    let project = format!("\"project_id\":\"{}\",", world.project_id());
    for key in [project, format!("\"repo_id\":{REPO_ID},")] {
        let without = whole.replace(&key, "");
        assert_ne!(without, whole);
        std::fs::write(&path, without).expect("rewritten");
        assert_eq!(world.at_the_merge(), Vouched::Nobody, "without {key}");
    }
}

#[test]
fn a_chat_that_closed_counts_no_more_for_ready_and_a_hibernated_one_does() {
    let mut world = World::with_a_task(vec![mine(ANOTHER)]);
    world.said(ANOTHER, Verdict::Ready);
    let hibernated = world.open.last_mut().expect("a chat");
    hibernated.hibernated = Some(Hibernation {
        by: reopen::HibernatedBy::Idle,
        at: 1,
    });
    assert_eq!(world.at_the_merge(), ready(ANOTHER), "hibernated");
    world.closes(ANOTHER, true);
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "closed");
}

#[test]
fn a_not_ready_stands_once_its_chat_has_closed_whatever_another_said_before_or_after() {
    for ready_first in [true, false] {
        let mut world = World::with_a_task(vec![mine(ANOTHER)]);
        if ready_first {
            world.said(STEWARD, Verdict::Ready);
        }
        world.said(ANOTHER, Verdict::NotReady);
        if !ready_first {
            world.said(STEWARD, Verdict::Ready);
        }
        assert_eq!(world.at_the_merge(), not_ready(ANOTHER), "open");
        world.closes(ANOTHER, false);
        assert_eq!(world.at_the_merge(), not_ready(ANOTHER), "closed");
    }
}

/// R-144: every chat in the window's list is open, whichever of its three states it is in, and
/// the record on disk, which is written behind the window, says nothing.
#[test]
fn a_ready_counts_by_the_chats_the_window_has_open_whatever_the_record_on_disk_says() {
    let mut world = World::with_a_task(vec![mine(ANOTHER)]);
    world.said(STEWARD, Verdict::Ready);
    world.on_disk(Vec::new());
    world.open[0].pid = Some(1);
    assert_eq!(world.at_the_merge(), ready(STEWARD), "running");
    world.open[0].hibernated = Some(Hibernation {
        by: reopen::HibernatedBy::Idle,
        at: 1,
    });
    assert_eq!(world.at_the_merge(), ready(STEWARD), "hibernated");
    world.open[0].hibernated = None;
    world.open[0].pid = None;
    assert_eq!(world.at_the_merge(), ready(STEWARD), "waiting to start");

    world.on_disk(world.open.clone());
    let open = std::mem::take(&mut world.open);
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "open on disk alone");
    world.open = open;
    world.said(ANOTHER, Verdict::NotReady);
    world.open.clear();
    assert_eq!(
        world.at_the_merge(),
        not_ready(ANOTHER),
        "a not ready needs no open chat"
    );
}

/// R-070: whether a chat may vouch is judged again at the merge, from the records as they are.
#[test]
fn a_ready_counts_only_while_its_chat_may_still_vouch() {
    // It has pushed the branch since, and the head is back where it was.
    let world = World::with_a_task(vec![mine(ANOTHER)]);
    world.said(ANOTHER, Verdict::Ready);
    assert_eq!(world.at_the_merge(), ready(ANOTHER));
    world.pushes(ANOTHER);
    world.pushes(TASK);
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "it pushed");

    // The head owner has asked it for work since, which puts it below.
    let world = World::with_a_task(vec![mine(ANOTHER)]);
    world.said(ANOTHER, Verdict::Ready);
    world.dispatches(TASK, ANOTHER);
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "it is below");

    // The branch has passed to a chat of another project.
    let world = World::with_a_task(vec![]);
    world.said(STEWARD, Verdict::Ready);
    world.pushed("another-project", TASK, Via::Route);
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "another project's");
}

/// R-248: a vouch from two steps above stays as the project takes `[merge_lineage]` out, and counts
/// at the same head once it is back.
#[test]
fn a_vouch_stays_after_merge_lineage_is_taken_out_and_counts_once_it_is_back() {
    let world = World::new(vec![
        mine(STEWARD),
        dispatched(TASK, STEWARD),
        dispatched(BELOW, STEWARD),
    ]);
    world.dispatches(STEWARD, TASK);
    world.dispatches(TASK, BELOW);
    world.pushes(BELOW);
    let any_step = AnyStep::accepted(&world.project);
    world.said(STEWARD, Verdict::Ready);
    assert_eq!(world.at_the_merge(), ready(STEWARD), "with the key");
    let vouched = world.vouches();
    assert_eq!(vouched.len(), 1);

    drop(any_step);
    assert_eq!(world.vouches(), vouched, "it stays");
    // The merge's reach is the key's; whose vouch counts never was.
    assert_eq!(world.at_the_merge(), ready(STEWARD), "without it");

    let _again = AnyStep::accepted(&world.project);
    assert_eq!(world.at_the_merge(), ready(STEWARD), "it counts again");
}

#[test]
fn a_record_that_does_not_read_at_the_merge_counts_no_ready() {
    let world = World::with_a_task(vec![mine(ANOTHER)]);
    world.said(STEWARD, Verdict::Ready);
    world.said(ANOTHER, Verdict::Ready);
    assert_ne!(world.at_the_merge(), Vouched::Nobody);
    let unopenable = dispatchrecord::dir(&world.project).join("01K6R00T0000000000000000ZZ.json");
    std::fs::create_dir(&unopenable).expect("a folder in a record's place");
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "a dispatch record");
    std::fs::remove_dir(&unopenable).expect("taken away");
    assert_ne!(world.at_the_merge(), Vouched::Nobody);

    let path = createdbranches::file_in(world.config.path());
    let whole = std::fs::read_to_string(&path).expect("the record");
    // Before the push that stands, where it hides no newer one: it may be a push of either chat.
    std::fs::write(&path, format!("not json\n{whole}")).expect("a line");
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "the pushes");
}

#[test]
fn a_record_of_vouches_that_does_not_read_is_unread_at_the_merge_and_not_empty() {
    let world = World::with_a_task(vec![]);
    world.said(STEWARD, Verdict::Ready);
    let path = requestvouch::file_in(world.config.path());
    let whole = std::fs::read_to_string(&path).expect("the record");
    std::fs::write(&path, format!("{whole}not a vouch\n")).expect("a line");
    let unread = requestvouch::Unread {
        path,
        line: Some(2),
    };
    assert_eq!(world.at_the_merge(), Vouched::Unread(unread));
}

/// A copy of a project that keeps its stored id shares the original's vouches and pushes, and its
/// open chats are the original's under new ids. The copy of the head owner is never one that may
/// vouch for the owner's head: not in the copy, nor at a merge in the original.
#[test]
fn a_copied_projects_chat_never_vouches_for_the_head_its_original_pushed() {
    // The owner was closed and reopened, so the record of its close is copied too.
    let mut world = World::new(vec![mine(STEWARD)]);
    let toml = "[project]\nid = \"01K6R00T0000000000000000PR\"\n";
    std::fs::write(world.project.join("charter.toml"), toml).expect("its stored id");
    assert_eq!(world.project_id(), "01K6R00T0000000000000000PR");
    world.pushes(STEWARD);
    world.closes(STEWARD, true);
    world.open.push(Chat {
        number: Some(10),
        earlier: vec![9],
        ..mine(STEWARD)
    });
    // By which the copy is told from the project itself moved.
    world.on_disk(world.open.clone());

    let mut copy = World::new(Vec::new());
    std::fs::write(copy.project.join("charter.toml"), toml).expect("its stored id");
    purlis_core::chatrecords::keep_all(
        &copy.project,
        &purlis_core::chatrecords::every(&world.project),
    )
    .expect("copied");
    copy.config = std::mem::replace(&mut world.config, tempfile::tempdir().expect("a folder"));
    let record = reopen::Record {
        chats: world.open.clone(),
        dealt: 40,
        clone_seat: Some(CloneSeat::of(&world.project, None)),
        ..Default::default()
    };
    let (arrival, arrived) = reopen::arrive(record, &CloneSeat::of(&copy.project, None), Vec::new);
    assert_eq!(arrival, Arrival::Copied);
    copy.open = arrived.chats;
    let copied = copy.open[0].identity.id.clone().expect("a new id");
    assert_ne!(copied, STEWARD);

    // As a chat that hands its vouch to the app itself would have it recorded.
    let why = copy
        .says(&copied, Verdict::Ready)
        .expect_err("the copy of the chat that pushed the head");
    assert!(why.contains("purlis can't tell which lineage"), "{why}");
    let sha = head_sha();
    let line = Vouch {
        project_id: copy.project_id(),
        host: HOST.to_owned(),
        repo_id: REPO_ID,
        branch: BRANCH.to_owned(),
        sha: sha.clone(),
        request: REQUEST,
        base_ref: "main".to_owned(),
        chat: copied.clone(),
        verdict: Verdict::Ready,
        at: "2026-12-28T00:00:00Z".to_owned(),
    };
    requestvouch::record(copy.config.path(), &line).expect("recorded");
    assert_eq!(copy.at_the_merge(), Vouched::Nobody, "in the copy");
    std::mem::swap(&mut copy.config, &mut world.config);
    assert_eq!(world.at_the_merge(), Vouched::Nobody, "in the original");
    // And a chat the person starts in the original may, so it is the copy that may not.
    world.open.push(mine(ANOTHER));
    world.said(ANOTHER, Verdict::Ready);
    assert_eq!(world.at_the_merge(), ready(ANOTHER));
}

// ---- on a chat's own route: which repo, which commit, and as whom ----

/// The forge's answers about request 12.
#[derive(Clone)]
struct Says {
    /// Where it stands, by the forge seam's read. `None` is no answer.
    at: Option<(String, String)>,
    /// Its head's repo and commit, by the route's read. `None` is no answer.
    head: Option<(String, String)>,
    comments: Arc<Comments>,
}

/// The comments on request 12, and how the next sends of one fail.
#[derive(Default)]
struct Comments {
    posted: Mutex<Vec<String>>,
    fails: Mutex<Vec<ForgeError>>,
}

impl Says {
    fn at_the_head() -> Self {
        Self {
            at: Some((head_sha(), "main".to_owned())),
            head: Some((REPO.to_owned(), head_sha())),
            comments: Arc::default(),
        }
    }
}

impl objects::NodeRepos for Says {
    fn repo_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<Node>, String> {
        Err("not asked".to_owned())
    }
    fn pull_number_of_node(&self, _: &CredentialRequest, _: &str) -> Result<Option<u64>, String> {
        Err("not asked".to_owned())
    }
    fn pull_head(
        &self,
        request: &CredentialRequest,
        pull: PullRef<'_>,
    ) -> Result<Option<PullHead>, String> {
        assert_eq!(
            (request.repo.as_str(), request.repo_id),
            (REPO, Some(REPO_ID))
        );
        assert_eq!(
            pull,
            PullRef::Number {
                repo: REPO,
                number: REQUEST
            }
        );
        let (repo, oid) = self.head.clone().ok_or("no answer")?;
        Ok(Some(PullHead {
            repo,
            branch: BRANCH.to_owned(),
            oid,
            deletes_on_merge: None,
            number: Some(REQUEST),
            base_ref: Some("main".to_owned()),
        }))
    }
    fn comment(
        &self,
        request: &CredentialRequest,
        number: u64,
        body: &str,
    ) -> Result<(), ForgeError> {
        assert_eq!(
            (request.chat.as_str(), request.repo.as_str(), number),
            ("run-3", REPO, REQUEST)
        );
        if let Some(why) = self.comments.fails.lock().unwrap().pop() {
            return Err(why);
        }
        self.comments.posted.lock().unwrap().push(body.to_owned());
        Ok(())
    }
    fn head_at(&self, request: &CredentialRequest, number: u64) -> Result<HeadAt, String> {
        assert_eq!((request.repo.as_str(), number), (REPO, REQUEST));
        let (sha, base) = self.at.clone().ok_or("no answer")?;
        Ok(HeadAt {
            sha,
            base,
            title: "Add the parser".to_owned(),
            author: "alice".to_owned(),
            squash: false,
            conflicts: false,
            from: None,
        })
    }
}

/// The project's one repo, with the app's own records under `World`'s config folder.
struct OneRepo(ConfirmedRecorded);

impl Recorded for OneRepo {
    fn repos(&self, _: &Path) -> Repos {
        Repos {
            allowed: vec![
                AllowedRepo::new(Kind::GitHub, HOST, 443, REPO, "main")
                    .expect("a repo")
                    .with_forge_id(ForgeRepoId::for_a_test(REPO_ID)),
            ],
            left_out: Vec::new(),
        }
    }
    fn account(&self, _: &Path, _: &str) -> Option<String> {
        Some("alice".to_owned())
    }
    fn vouch(
        &self,
        project: &Path,
        open: &[Chat],
        chat: &str,
        head: &HeadToMerge<'_>,
        said: &Said<'_>,
    ) -> Result<super::Vouched, NotVouched> {
        self.0.vouch(project, open, chat, head, said)
    }
}

/// Every run's listener is up, and nothing is sent through it.
struct NothingSent;

impl Listener for NothingSent {
    fn bind(
        &self,
        run: &str,
        dir: &Path,
        proxy: Arc<purlis_core::forge::proxy::ForgeProxy>,
        _: Arc<dyn PushGate>,
    ) -> std::io::Result<Bound> {
        let socket = dir.join(super::super::SOCKET_NAME);
        std::fs::write(&socket, b"")?;
        std::fs::write(dir.join("ca.pem"), b"PEM")?;
        Ok(Bound {
            socket,
            egress_url: "http://127.0.0.1:9/".to_owned(),
            ca: dir.join("ca.pem"),
            ca_pem: "PEM".to_owned(),
            door: std::net::SocketAddr::from(([127, 0, 0, 1], 9)),
            handoff: purlis_core::sandbox::egress::handoff::Secret::random()?,
            hosts: proxy.terminable_hosts(&ChatId::new(run)),
            guard: Box::new(()),
        })
    }
    fn ready(&self) -> bool {
        true
    }
}

/// The person is signed in, with a token no forge gave.
struct SignedIn;

impl Credentials for SignedIn {
    fn credential(&self, _: &str, account: &str) -> Result<Credential, SignInFailure> {
        Ok(Credential {
            token_kind: TokenKind::Oauth,
            secret: purlis_core::secrets::keyring::Secret::new("a-tests-sign-in".to_owned()),
            account: Some(account.to_owned()),
        })
    }
    fn check(&self, _: &str, _: &str) -> Result<(), SignInFailure> {
        Ok(())
    }
}

/// Every runner is paired, for any project.
struct Paired;

impl super::super::RunnerLink for Paired {
    fn paired(&self, _: &super::super::RunnerPeer) -> bool {
        true
    }
    fn project_of(&self, _: &super::super::RunnerPeer, _: &str, _: &str) -> Option<PathBuf> {
        None
    }
}

struct Routed {
    world: World,
    routes: ForgeRoutes,
    says: Arc<Mutex<Says>>,
    _dir: tempfile::TempDir,
}

impl Routed {
    /// The steward, as chat 3, and its task, as chat 4, each on a route of its own.
    fn new() -> Self {
        let routed = Self::with_no_chat();
        for (number, chat) in [(3, STEWARD), (4, TASK)] {
            routed
                .routes
                .guard(chat, &format!("run-{number}"), &routed.world.project, None)
                .commit(routed.at(number));
        }
        routed
    }

    fn with_no_chat() -> Self {
        let world = World::with_a_task(vec![]);
        let says = Arc::new(Mutex::new(Says::at_the_head()));
        let dir = tempfile::tempdir().expect("a folder");
        let asked = says.clone();
        let routes = ForgeRoutes::new(
            dir.path().join("purlis-forge"),
            PathBuf::from("/app/purlis-forge-helper"),
            super::super::Seams {
                recorded: Arc::new(OneRepo(ConfirmedRecorded::new(
                    world.config.path().to_owned(),
                ))),
                listener: Arc::new(NothingSent),
                credentials: Arc::new(SignedIn),
                runner_link: Arc::new(Paired),
                lookup: Arc::new(move |_| -> Arc<dyn objects::NodeRepos> {
                    Arc::new(asked.lock().unwrap().clone())
                }),
                ..super::super::Seams::stubs()
            },
        );
        Self {
            world,
            routes,
            says,
            _dir: dir,
        }
    }

    /// What the forge says from the next route on.
    fn with(says: Says) -> Self {
        let routed = Self::with_no_chat();
        *routed.says.lock().unwrap() = says;
        routed
            .routes
            .guard(STEWARD, "run-3", &routed.world.project, None)
            .commit(routed.at(3));
        routed
    }

    fn at(&self, number: u32) -> ChatSession {
        ChatSession::new(&self.world.project, number)
    }

    /// Chat `number` vouches for `sha` of request 12 of `repo`.
    fn vouches(&self, number: u32, repo: &str, sha: &str) -> Result<String, String> {
        let asked = VouchAsk {
            chat: number,
            repo: repo.to_owned(),
            request: REQUEST,
            sha: sha.to_owned(),
            verdict: Verdict::Ready,
            summary: "Read it through.".to_owned(),
        };
        self.routes
            .vouch(&self.at(number), &self.world.open, &asked)
    }

    fn refuses(&self, number: u32, repo: &str, sha: &str, why: &str) {
        assert_eq!(self.vouches(number, repo, sha), Err(why.to_owned()));
        assert_eq!(self.world.vouches(), []);
        assert_eq!(self.posted(), Vec::<String>::new());
    }

    /// The comments on the request.
    fn posted(&self) -> Vec<String> {
        let says = self.says.lock().unwrap();
        let posted = says.comments.posted.lock().unwrap();
        posted.clone()
    }

    /// The next sends of a comment fail so, the first of `fails` first.
    fn fails(&self, mut fails: Vec<ForgeError>) {
        fails.reverse();
        *self.says.lock().unwrap().comments.fails.lock().unwrap() = fails;
    }

    fn lines(&self) -> usize {
        let path = requestvouch::file_in(self.world.config.path());
        std::fs::read_to_string(path)
            .expect("the record")
            .lines()
            .count()
    }
}

const COMMENT: &str = "purlis: the chat `01K6R00T00000000000000000A` said this request is ready at \
                       `abababababab`. The chat that pushed it: `01K6R00T00000000000000000B`. \
                       `Read it through`. The account's owner has not reviewed it. This mirrors \
                       purlis's record; purlis's own record decides, not this comment.";

/// R-072, R-073: a comment that fails, and the vouch given again to post it.
#[test]
fn a_comment_the_forge_did_not_take_is_posted_by_the_same_vouch_given_again() {
    let fails = || {
        let routed = Routed::new();
        routed.fails(vec![ForgeError::new("no".to_owned())]);
        routed
    };
    // The line is met once first: `logged` hears only a line no other test's thread meets first
    // after it has begun to listen.
    let warmed = fails();
    logged(|| drop(warmed.vouches(3, REPO, &head_sha())));

    let routed = fails();
    let mut said = Ok(String::new());
    let log = logged(|| said = routed.vouches(3, REPO, &head_sha()));
    assert_eq!(
        said.as_deref(),
        Ok(
            "Recorded. The comment on request 12 could not be posted; vouch again at the same \
             head to post it."
        )
    );
    assert_eq!(routed.posted(), Vec::<String>::new());
    let told: Vec<&str> = log
        .lines()
        .filter(|line| line.contains("comment"))
        .collect();
    assert_eq!(told.len(), 1, "{log}");
    assert!(told[0].contains("request 12 of acme/app"), "{log}");
    assert!(!log.contains("Read it through"), "{log}");

    let said = routed.vouches(3, REPO, &head_sha());
    assert_eq!(
        said.as_deref(),
        Ok(
            "It stands, and nothing was written: this chat already said request 12 of `acme/app` \
             is ready at `abababababab`. The comment on request 12 was posted again."
        )
    );
    assert_eq!(routed.posted(), [COMMENT]);
    assert_eq!(routed.lines(), 1);
}

/// It may be on the request, so the chat is not told to post another.
#[test]
fn a_comment_with_no_answer_is_sent_once_and_the_vouch_stands() {
    let routed = Routed::new();
    routed.fails(vec![ForgeError::transport("reset")]);
    assert_eq!(
        routed.vouches(3, REPO, &head_sha()).as_deref(),
        Ok("Recorded. The comment on request 12 could not be posted.")
    );
    assert_eq!(routed.posted(), Vec::<String>::new());
    assert_eq!(routed.lines(), 1);
}

#[test]
fn a_vouch_that_stood_and_is_not_posted_says_both() {
    let routed = Routed::new();
    routed.vouches(3, REPO, &head_sha()).expect("it may vouch");
    routed.fails(vec![ForgeError::new("no".to_owned())]);
    assert_eq!(
        routed.vouches(3, REPO, &head_sha()).as_deref(),
        Ok(
            "It stands, and nothing was written: this chat already said request 12 of `acme/app` \
             is ready at `abababababab`. The comment on request 12 could not be posted; vouch \
             again at the same head to post it."
        )
    );
}

#[test]
fn a_vouch_is_recorded_at_the_head_for_the_request_and_its_base_under_the_runs_own_chat() {
    let routed = Routed::new();
    // However the forge's host and the commit are spelled.
    let said = routed.vouches(3, "github.com/Acme/App", &head_sha().to_uppercase());
    assert_eq!(
        said.as_deref(),
        Ok("Recorded: this chat said request 12 of `acme/app` is ready at `abababababab`.")
    );
    let kept = routed.world.vouches();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(
        kept[0],
        Vouch {
            project_id: routed.world.project_id(),
            host: HOST.to_owned(),
            repo_id: REPO_ID,
            branch: BRANCH.to_owned(),
            sha: head_sha(),
            request: REQUEST,
            base_ref: "main".to_owned(),
            chat: STEWARD.to_owned(),
            verdict: Verdict::Ready,
            at: kept[0].at.clone(),
        }
    );
    assert_eq!(routed.posted(), [COMMENT]);
    // The task's own run is the task, so it is refused as itself.
    assert_eq!(routed.vouches(4, REPO, &head_sha()), Err(pushed_it()));
}

#[test]
fn a_commit_that_is_not_the_head_now_is_not_recorded() {
    Routed::new().refuses(
        3,
        REPO,
        &"cd".repeat(20),
        "Nothing was recorded: the head of request 12 of `acme/app` is `abababababab` now, not \
         `cdcdcdcdcdcd`. Look at `abababababab`, then vouch again.",
    );
}

#[test]
fn a_head_the_forge_did_not_say_whole_records_nothing_and_says_to_vouch_again() {
    let whole = Says::at_the_head();
    let moved = Some((REPO.to_owned(), "cd".repeat(20)));
    for says in [
        Says {
            at: None,
            ..whole.clone()
        },
        Says {
            head: None,
            ..whole.clone()
        },
        // It moved between the two reads.
        Says {
            head: moved,
            ..whole
        },
    ] {
        let routed = Routed::with(says);
        routed.refuses(3, REPO, &head_sha(), "Nothing was recorded. Vouch again.");
    }
}

/// Vouching again would say the same, so the chat is told what is missing.
#[test]
fn a_head_the_forge_names_no_base_for_is_refused_as_that() {
    let routed = Routed::with(Says {
        at: Some((head_sha(), String::new())),
        ..Says::at_the_head()
    });
    routed.refuses(
        3,
        REPO,
        &head_sha(),
        "Nothing was recorded: the forge names no branch request 12 merges into, so no chat can \
         vouch for it. The person can look at it on the forge.",
    );
}

#[test]
fn a_head_in_another_repo_is_refused() {
    let routed = Routed::with(Says {
        head: Some(("somebody/app".to_owned(), head_sha())),
        ..Says::at_the_head()
    });
    routed.refuses(
        3,
        REPO,
        &head_sha(),
        "The head of request 12 is in another repo, where purlis records no push, so no chat can \
         vouch for it. The person can merge it.",
    );
}

#[test]
fn a_repo_the_chats_route_does_not_serve_is_refused() {
    let routed = Routed::new();
    routed.refuses(
        3,
        "acme/other",
        &head_sha(),
        "This chat's forge route doesn't serve `acme/other`, so it can't vouch there. A chat \
         whose forge route serves it can.",
    );
    // And a chat with no route is served none.
    routed.refuses(
        7,
        REPO,
        &head_sha(),
        "This chat has no forge route, so it can't vouch. A chat whose forge route serves the \
         repo can.",
    );
}

#[test]
fn a_runners_chat_is_refused_though_it_is_above_the_head_owner() {
    let routed = Routed::with_no_chat();
    let peer = super::super::RunnerPeer {
        device: "runner-1".to_owned(),
        key: [7; 32],
    };
    routed
        .routes
        .guard_pool_runner(
            &peer,
            STEWARD,
            "run-3",
            &routed.world.project,
            super::super::RunnerSandbox::On,
        )
        .expect("not pinned")
        .expect("a route")
        .commit(routed.at(3));
    routed.refuses(
        3,
        REPO,
        &head_sha(),
        "This chat runs on a runner or a native host, so it can't vouch. A chat that runs on the \
         computer purlis's window is on can.",
    );
}
