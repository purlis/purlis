// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A branch one task was given from another** (#10672), through the route the app gives a chat:
//! the steward's task pushed it and ended, and the steward gave it to a second task of its own.

use purlis_core::forge::createdbranches::{Given, OwnedTip, record_give};

use super::*;

const RECEIVER: &str = OTHER_TASK;

/// Commits pushed after the give.
fn next_sha() -> String {
    "cd".repeat(20)
}

fn branch_at(sha: &str) -> CreatedBranch {
    CreatedBranch {
        host: HOST.to_owned(),
        repo: REPO.to_owned(),
        repo_id: Some(REPO_ID),
        branch: BRANCH.to_owned(),
        tip: sha.to_owned(),
        fast_forward_only: false,
    }
}

impl World {
    fn route(&self) -> ConfirmedRecorded {
        ConfirmedRecorded::new(self.config.path().to_owned())
    }

    fn ends(&self, task: &str) {
        let of = |r: &dispatchrecord::Record| r.worker.chat.id.as_deref() == Some(task);
        let record = dispatchrecord::list(&self.project)
            .into_iter()
            .find(of)
            .expect("its dispatch");
        let ended = dispatchrecord::Ending::default();
        dispatchrecord::close(&self.project, &record.id, ended, jiff::Timestamp::now())
            .expect("it has ended");
    }

    /// The steward gives the branch to the receiver, at the head.
    fn gives(&self) {
        let given = Given {
            by: STEWARD.to_owned(),
            from: TASK.to_owned(),
        };
        let at = branch_at(&head_sha());
        record_give(
            self.config.path(),
            &self.project_id(),
            RECEIVER,
            &given,
            &at,
        )
        .expect("recorded");
    }

    /// The forge confirmed `chat`'s push to `sha`, as the chat's own route records it: marked as
    /// forward only where that is how the chat holds the branch.
    fn confirmed(&self, chat: &str, sha: &str) {
        let held = self.pushes_from(chat);
        let made = [CreatedBranch {
            fast_forward_only: held.is_some_and(|tip| tip.fast_forward_only),
            ..branch_at(sha)
        }];
        self.route().record_created(&self.project, chat, &made);
    }

    /// The commit `chat`'s route lets it move the branch from.
    fn pushes_from(&self, chat: &str) -> Option<OwnedTip> {
        self.route()
            .own_tip(&self.project, chat, HOST, REPO_ID, BRANCH)
    }

    fn vouches_at(&self, chat: &str, sha: &str) -> Result<(), String> {
        self.says_of(chat, &head_at(sha), Verdict::Ready)
    }
}

/// The first task has pushed and ended, and the second runs on the same branch.
fn before_the_give() -> World {
    let world = World::with_a_task(vec![dispatched(RECEIVER, STEWARD), mine(ANOTHER)]);
    world.dispatches(STEWARD, RECEIVER);
    let world = world.cut();
    world.ends(TASK);
    world
}

fn held_by_give(sha: &str) -> Option<OwnedTip> {
    Some(OwnedTip {
        tip: sha.to_owned(),
        fast_forward_only: true,
        given: true,
    })
}

fn has_no_vouch(came: &Came) -> bool {
    matches!(came, Came::Refused(said) if said.contains("has no ready vouch"))
}

/// R-067, and R-149's receiver: carried on the giver's vouch, refused once it gave the branch away,
/// and carried again on its vouch for a head pushed since.
#[test]
fn a_givers_vouch_is_void_after_its_give_and_one_for_a_later_head_counts() {
    let world = before_the_give();
    world.said(STEWARD, Verdict::Ready);
    assert_eq!(world.merges(STEWARD), Came::Carried, "before the give");
    world.gives();
    assert_eq!(world.at_the_merge(), Vouched::Nobody);
    for chat in [STEWARD, RECEIVER] {
        let came = world.merges(chat);
        assert!(has_no_vouch(&came), "{chat}: {came:?}");
        assert!(
            matches!(&came, Came::Refused(said) if said.contains("This chat can't vouch for it.")),
            "neither is told that it may, nor that it pushed it: {chat}: {came:?}"
        );
    }
    assert_eq!(
        world.vouches_at(STEWARD, &head_sha()),
        Err(format!(
            "This chat gave `{BRANCH}` to another chat, so it can't vouch for request 12 until a \
             new head is pushed. {WHO}"
        ))
    );

    let next = next_sha();
    world.confirmed(RECEIVER, &next);
    assert_eq!(world.vouches_at(STEWARD, &next), Ok(()));
    for chat in [STEWARD, RECEIVER] {
        let came = world.merges_at(chat, &Stands::at(&next));
        assert_eq!(came, Came::Carried, "{chat}");
    }
}

/// D-04: what the giver said of a commit before its give is void though the record first has that commit
/// after it, and the same said again counts.
#[test]
fn a_givers_vouch_from_before_its_give_is_void_for_a_head_pushed_after_it_until_it_is_said_again() {
    let world = before_the_give();
    let next = next_sha();
    assert_eq!(world.vouches_at(STEWARD, &next), Ok(()));
    world.gives();
    world.confirmed(RECEIVER, &next);
    for chat in [STEWARD, RECEIVER] {
        let came = world.merges_at(chat, &Stands::at(&next));
        assert!(has_no_vouch(&came), "{chat}: {came:?}");
    }

    assert_eq!(world.vouches_at(STEWARD, &next), Ok(()));
    for chat in [STEWARD, RECEIVER] {
        let came = world.merges_at(chat, &Stands::at(&next));
        assert_eq!(came, Came::Carried, "{chat}: said again");
    }
}

/// D4.5: only the giver's vouches are void.
#[test]
fn a_vouch_from_another_lineage_still_counts_after_a_give() {
    let world = before_the_give();
    world.said(ANOTHER, Verdict::Ready);
    world.gives();
    for chat in [STEWARD, RECEIVER] {
        assert_eq!(world.merges(chat), Came::Carried, "{chat}");
    }
}

/// R-106: it pushed nothing, and is refused all the same.
#[test]
fn the_chat_a_branch_was_given_to_may_not_vouch_for_it() {
    let world = before_the_give();
    world.gives();
    world.refuses(
        RECEIVER,
        &format!("This chat was given `{BRANCH}`, so it can't vouch for request 12. {WHO}"),
    );
    world.confirmed(RECEIVER, &head_sha());
    world.refuses(RECEIVER, &pushed_it());
}

/// R-103, R-107, R-238: by the route's own record and the app's own dispatch records.
#[test]
fn a_given_branch_is_its_receivers_to_push_until_it_ends_and_its_askers_after() {
    let world = before_the_give();
    let (head, next) = (head_sha(), next_sha());
    assert!(world.pushes_from(STEWARD).is_some(), "its ended task's");
    world.gives();
    assert_eq!(world.pushes_from(RECEIVER), held_by_give(&head));
    for chat in [STEWARD, TASK] {
        assert_eq!(world.pushes_from(chat), None, "{chat}");
        let held = world
            .route()
            .name_hold(&world.project, chat, HOST, REPO_ID, BRANCH);
        assert_eq!(held, Some(createdbranches::NameHold::AnothersRecord));
    }

    // Each push was checked before the give, and the forge confirms it after.
    for chat in [TASK, STEWARD] {
        world.confirmed(chat, &next);
        assert_eq!(world.pushes_from(RECEIVER), held_by_give(&next), "{chat}");
        assert_eq!(world.pushes_from(chat), None, "{chat}");
    }

    world.ends(RECEIVER);
    assert_eq!(world.pushes_from(STEWARD), held_by_give(&next));
    let last = "ef".repeat(20);
    world.confirmed(STEWARD, &last);
    assert_eq!(world.pushes_from(STEWARD), held_by_give(&last));
    assert_eq!(world.pushes_from(RECEIVER), None, "taken up");
    assert_eq!(world.vouches_at(ANOTHER, &last), Ok(()));
    let came = world.merges_at(STEWARD, &Stands::at(&last));
    assert_eq!(came, Came::Carried, "its own head now");
}

/// Round 3: a give that does not read leaves the head no chat's, to push or to merge.
#[test]
fn a_damaged_give_never_falls_back_to_the_old_owner() {
    let world = before_the_give();
    world.said(ANOTHER, Verdict::Ready);
    let path = createdbranches::file_in(world.config.path());
    let mut text = std::fs::read_to_string(&path).expect("the record");
    text.push_str("{\"given\":{\"by\"\n");
    std::fs::write(&path, text).expect("a give cut short");
    // Confirmed after it, a push of the old owner's brings nobody back.
    for _ in 0..2 {
        for chat in [STEWARD, TASK, RECEIVER] {
            assert_eq!(world.pushes_from(chat), None, "{chat}");
            let came = world.merges(chat);
            assert!(matches!(came, Came::Asked(_)), "{chat}: {came:?}");
        }
        world.confirmed(TASK, &head_sha());
    }
}

/// R-074: a receiver that has not pushed since the give is not named as the one that did.
#[test]
fn the_comment_on_a_given_branchs_head_names_the_chat_that_pushed_that_head() {
    let world = before_the_give();
    world.gives();
    let named = |chat: &str, sha: &str| {
        let vouched = world.vouched(chat, &head_at(sha), Verdict::Ready, "Read it through.");
        vouched.expect("it may vouch").comment
    };
    let pushed = |chat: &str| format!("The chat that pushed it: `{chat}`. ");
    let said = named(ANOTHER, &head_sha());
    assert!(said.contains(&pushed(TASK)), "{said}");
    world.confirmed(RECEIVER, &next_sha());
    let said = named(STEWARD, &next_sha());
    assert!(said.contains(&pushed(RECEIVER)), "{said}");
}

/// R-109: the first task, and a chat resumed from it, find who gave the branch and who has it now; no
/// other chat does, and no doubt is said as a give.
#[test]
fn a_chat_that_had_a_given_branch_is_told_who_has_it_and_whom_to_tell() {
    const ON_IT: &str = "01K6R00T00000000000000000H";
    let world = before_the_give();
    let named = |id: &str, name: &str| Chat {
        label: Some(name.to_owned()),
        ..mine(id)
    };
    let open = [
        named(STEWARD, "steward"),
        named(RECEIVER, "finish the parser"),
        resumed(ON_IT, TASK, CarriedRoot::Unknown),
    ];
    let away = |chat: &str| {
        let at = (HOST, REPO_ID, BRANCH);
        world.route().given_away(&world.project, &open, chat, at)
    };
    assert_eq!(away(TASK), None, "before the give");

    world.gives();

    let told = format!(
        "purlis: `{BRANCH}` was given to `finish the parser`, so this chat can't push to it. Tell \
         `steward` what needs to change."
    );
    for chat in [TASK, ON_IT] {
        assert_eq!(away(chat).as_deref(), Some(told.as_str()), "{chat}");
    }
    for chat in [STEWARD, RECEIVER, ANOTHER] {
        assert_eq!(away(chat), None, "{chat}");
    }

    let path = createdbranches::file_in(world.config.path());
    let mut text = std::fs::read_to_string(&path).expect("the record");
    text.push_str("{\"given\":{\"by\"\n");
    std::fs::write(&path, text).expect("a line cut short");
    assert_eq!(away(TASK), None, "the record doesn't read whole");
}
