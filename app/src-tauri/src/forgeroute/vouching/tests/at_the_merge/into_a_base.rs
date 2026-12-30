// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Into which base a merge is carried** (#10663): never one another chat's record holds, and one
//! that is protected by the rule it always had.

use super::*;

const BASE: &str = "feature/stack";

fn into(base: &'static str) -> Stands {
    Stands {
        base,
        ..Stands::at(&head_sha())
    }
}

fn held(why: &str) -> Came {
    Came::Asked(format!("Held whatever `guards.merge` says: {why}."))
}

impl World {
    /// `chat` of `project_id` pushed `base`.
    fn base_pushed_in(&self, project_id: &str, chat: &str, base: &str, via: Via) {
        let made = CreatedBranch {
            host: HOST.to_owned(),
            repo: REPO.to_owned(),
            repo_id: Some(REPO_ID),
            branch: base.to_owned(),
            tip: "ef".repeat(20),
            fast_forward_only: false,
        };
        createdbranches::record_via(self.config.path(), project_id, chat, &[made], Some(via))
            .expect("recorded");
    }

    fn base_pushed_by(&self, chat: &str, base: &str) {
        self.base_pushed_in(&self.project_id(), chat, base, Via::Route);
    }

    /// The steward's `verdict` of the head, for the request as it goes into `base`.
    fn said_into(&self, base: &str, verdict: Verdict) {
        let vouch = Vouch {
            project_id: self.project_id(),
            host: HOST.to_owned(),
            repo_id: REPO_ID,
            branch: BRANCH.to_owned(),
            sha: head_sha(),
            request: REQUEST,
            base_ref: base.to_owned(),
            chat: STEWARD.to_owned(),
            verdict,
            at: "2026-12-30T00:00:00Z".to_owned(),
        };
        requestvouch::record(self.config.path(), &vouch).expect("recorded");
    }
}

/// R-019, R-157: by the head owner and by the chat above it, though the head is vouched for.
#[test]
fn a_merge_into_a_base_another_chat_pushed_is_held_naming_that_chat_and_the_base() {
    let world = tasks_head();
    world.said_into(BASE, Verdict::Ready);
    for chat in [TASK, STEWARD] {
        assert_eq!(world.merges_at(chat, &into(BASE)), Came::Carried, "{chat}");
    }
    world.base_pushed_by(ANOTHER, BASE);
    for chat in [TASK, STEWARD] {
        assert_eq!(
            world.merges_at(chat, &into(BASE)),
            held("`the reader` owns the base branch `feature/stack`"),
            "{chat}"
        );
    }
    // The person's Allow gave it to that chat: its record holds it too.
    world.base_pushed_in(&world.project_id(), ANOTHER, BASE, Via::Allow);
    assert_eq!(
        world.merges_at(TASK, &into(BASE)),
        held("`the reader` owns the base branch `feature/stack`")
    );
}

/// R-019: "another chat" is any but the one that merges, a task of its own included.
#[test]
fn a_base_the_merging_chats_own_task_pushed_is_another_chats() {
    let world = tasks_head();
    world.said_into(BASE, Verdict::Ready);
    world.base_pushed_by(TASK, BASE);
    assert_eq!(
        world.merges_at(TASK, &into(BASE)),
        Came::Carried,
        "its own base"
    );
    let came = world.merges_at(STEWARD, &into(BASE));
    assert!(
        matches!(&came, Came::Asked(said) if said.contains("owns the base branch `feature/stack`")),
        "{came:?}"
    );
}

/// R-157, where purlis has no name for that chat.
#[test]
fn a_base_of_a_chat_purlis_cannot_name_is_held_as_another_chats() {
    let world = tasks_head();
    world.said_into(BASE, Verdict::Ready);
    let says = held("another chat owns the base branch `feature/stack`");
    world.base_pushed_by(GONE, BASE);
    assert_eq!(world.merges_at(TASK, &into(BASE)), says, "gone");
    world.base_pushed_in("01K6R00T0000000000000000ZZ", TASK, BASE, Via::Route);
    assert_eq!(
        world.merges_at(TASK, &into(BASE)),
        says,
        "another project's"
    );
}

/// R-021: a merge that fails both the base and the vouch is told of the base, and one that fails
/// whose head it is, or the pin, of that first.
#[test]
fn a_merge_is_held_for_its_base_before_it_is_sent_for_a_vouch_and_after_whose_head_it_is() {
    let world = tasks_head();
    world.base_pushed_by(ANOTHER, BASE);
    let says = held("`the reader` owns the base branch `feature/stack`");
    for chat in [TASK, STEWARD] {
        assert_eq!(world.merges_at(chat, &into(BASE)), says, "no vouch, {chat}");
    }
    world.said_into(BASE, Verdict::NotReady);
    assert_eq!(world.merges_at(TASK, &into(BASE)), says, "not ready");

    // The base is another chat's to this one too, but so is the head.
    let world = tasks_head();
    world.base_pushed_by(STEWARD, BASE);
    let came = world.merges_at(ANOTHER, &into(BASE));
    assert!(
        matches!(&came, Came::Asked(said) if said.contains("pushed the head of request 12")),
        "{came:?}"
    );
    let moved = Stands {
        sha: "cd".repeat(20),
        ..into(BASE)
    };
    let came = world.merges_at(TASK, &moved);
    assert!(
        matches!(&came, Came::Asked(said) if said.contains("the branch moved since")),
        "{came:?}"
    );
}

/// R-019: whatever a chat once pushed there, a protected or integration base is not newly held.
#[test]
fn a_protected_or_integration_base_keeps_the_rule_it_had_whoever_pushed_it() {
    for (base, protected) in [
        ("main", Ok(false)),
        ("release", Ok(false)),
        ("integration/next", Ok(false)),
        ("phase-1", Ok(true)),
        // purlis's own list says enough: the forge need not be read.
        ("main", Err("no answer".to_owned())),
    ] {
        let world = tasks_head();
        world.base_pushed_by(ANOTHER, base);
        let stands = Stands {
            protected,
            ..into(base)
        };
        assert_eq!(
            world.merges_at(TASK, &stands),
            refused(PUSHED_IT),
            "{base}: it still needs a vouch"
        );
        world.said_into(base, Verdict::Ready);
        assert_eq!(world.merges_at(TASK, &stands), Came::Carried, "{base}");
    }
}

/// Fail closed: neither a record nor a protection that does not read lets a base through.
#[test]
fn a_base_whose_record_or_protection_does_not_read_is_held() {
    // Another chat's, and the forge does not say whether it is protected.
    let world = tasks_head();
    world.said_into(BASE, Verdict::Ready);
    world.base_pushed_by(ANOTHER, BASE);
    let stands = Stands {
        protected: Err("no answer".to_owned()),
        ..into(BASE)
    };
    assert_eq!(
        world.merges_at(TASK, &stands),
        held("`the reader` owns the base branch `feature/stack`")
    );

    // A line that may be a newer push of the base, before the head's own.
    let world = tasks_head();
    let path = createdbranches::file_in(world.config.path());
    let whole = std::fs::read_to_string(&path).expect("the record");
    std::fs::write(&path, format!("{whole}not a push\n")).expect("a line");
    world.pushes(TASK);
    assert_eq!(
        world.merges_at(TASK, &into(BASE)),
        held("purlis could not read its record of who pushed the base branch `feature/stack`")
    );
}
