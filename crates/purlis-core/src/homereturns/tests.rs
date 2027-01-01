// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::PathBuf;

use super::*;
use crate::homechats::Sandboxed;
use crate::reopen::Identity;

fn id_of(number: u32) -> String {
    format!("01K6W0RKER00000000000000{number:02}")
}

/// A project with the workspaces `alpha` and `beta`.
fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join(crate::plane::MANIFEST), "").unwrap();
    for workspace in ["alpha", "beta"] {
        std::fs::create_dir_all(root.join("workspaces").join(workspace)).unwrap();
    }
    (dir, root)
}

/// A chat of the window's in `alpha`.
fn chat(root: &Path, number: u32) -> Chat {
    Chat {
        program: "claude".into(),
        cwd: Some(root.join("workspaces/alpha")),
        name: format!("chat {number}"),
        profile: Some("work".into()),
        number: Some(number),
        identity: Identity {
            id: Some(id_of(number)),
            ..Identity::default()
        },
        ..Chat::default()
    }
}

/// A chat the home started in `alpha`.
fn home(root: &Path, number: u32) -> HomeChat {
    HomeChat {
        id: id_of(number),
        number,
        run: None,
        began: true,
        shell: false,
        harness: Some("claude".into()),
        profile: Some("work".into()),
        workspace: Some("alpha".into()),
        persona: None,
        cwd: Some(root.join("workspaces/alpha")),
        sandbox: Some(Sandboxed::On),
        process: None,
        home: None,
        conversation: None,
        was_in: None,
        stopped: None,
    }
}

fn record(chats: Vec<Chat>) -> Record {
    Record {
        chats,
        ..Record::default()
    }
}

fn back(returns: &Returns) -> Vec<u32> {
    returns.back.iter().map(|one| one.number).collect()
}

/// Why a home that is asked for `chat` alone, with `homes` as its own record, leaves it.
fn left(root: &Path, chat: Chat, homes: &[HomeChat]) -> &'static str {
    let said = returns(root, &record(vec![chat]), homes);
    assert_eq!(back(&said), [0_u32; 0]);
    assert_eq!(said.left.len(), 1, "{said:?}");
    said.left[0].why
}

#[test]
fn the_chat_in_front_comes_first_then_the_records_order_then_the_homes_own_by_number() {
    let (_dir, root) = project();
    let front = Chat {
        active: true,
        ..chat(&root, 2)
    };
    let record = record(vec![chat(&root, 5), chat(&root, 1), front]);

    let said = returns(
        &root,
        &record,
        &[home(&root, 9), home(&root, 7), home(&root, 1)],
    );

    assert_eq!(back(&said), [2, 5, 1, 7, 9]);
    assert_eq!(said.left, []);
}

#[test]
fn a_chat_that_was_not_running_is_not_brought_back_and_nothing_is_said_of_it() {
    let (_dir, root) = project();
    let asleep = Chat {
        hibernated: Some(crate::reopen::Hibernation {
            by: crate::reopen::HibernatedBy::Operator,
            at: 1,
        }),
        ..chat(&root, 1)
    };
    let without_its_runner = Chat {
        ended_with_its_runner: true,
        ..chat(&root, 2)
    };
    let graded = Chat {
        graded: true,
        ..chat(&root, 3)
    };
    let record = record(vec![asleep, without_its_runner, graded]);
    let never_began = HomeChat {
        began: false,
        ..home(&root, 6)
    };

    let said = returns(&root, &record, &[home(&root, 1), never_began]);

    assert_eq!(said, Returns::default());
}

#[test]
fn a_chat_comes_back_by_its_names_with_its_conversation() {
    let (_dir, root) = project();
    let in_the_window = Chat {
        resume: Some(crate::harness::SessionId::new("0198-window").unwrap()),
        persona: Some("steward".into()),
        ..chat(&root, 1)
    };
    let at_home = HomeChat {
        conversation: Some("0198-home".into()),
        workspace: None,
        cwd: Some(root.clone()),
        ..home(&root, 2)
    };

    let said = returns(&root, &record(vec![in_the_window]), &[at_home]);

    assert_eq!(
        said.back,
        [
            Returning {
                id: id_of(1),
                number: 1,
                workspace: Some("alpha".into()),
                persona: Some("steward".into()),
                profile: "work".into(),
                conversation: Some("0198-window".into()),
            },
            Returning {
                id: id_of(2),
                number: 2,
                workspace: None,
                persona: None,
                profile: "work".into(),
                conversation: Some("0198-home".into()),
            },
        ]
    );
}

#[test]
fn a_chat_held_to_more_than_a_new_one_is_left_for_the_window() {
    let (_dir, root) = project();
    let held: [fn(&mut Chat); 4] = [
        |chat| chat.held_from_clusters = true,
        |chat| chat.from_a_phone = true,
        |chat| chat.unattended = true,
        |chat| chat.held = Some(crate::reopen::HeldGrants { persona: None }),
    ];
    for hold in held {
        let mut one = chat(&root, 1);
        hold(&mut one);
        assert_eq!(left(&root, one, &[]), HELD);
    }
    let on_a_pool = Chat {
        runs_on: Some(crate::machine::StartChoice::Pool("big".into())),
        ..chat(&root, 1)
    };
    assert_eq!(left(&root, on_a_pool, &[]), ELSEWHERE);
}

#[test]
fn a_chat_that_names_do_not_lead_to_is_left_for_the_window() {
    let (_dir, root) = project();
    let shell = Chat {
        program: "/bin/sh".into(),
        profile: None,
        ..chat(&root, 1)
    };
    assert_eq!(left(&root, shell, &[]), SHELL);
    let branch_folder = root.join("workspaces/alpha/.worktrees/app/fix");
    std::fs::create_dir_all(&branch_folder).unwrap();
    for cwd in [
        Some(branch_folder),
        Some(root.join("workspaces/gone")),
        Some(std::env::temp_dir()),
        None,
    ] {
        let one = Chat {
            cwd: cwd.clone(),
            ..chat(&root, 1)
        };
        assert_eq!(left(&root, one, &[]), FOLDER, "{cwd:?}");
    }
    let nameless = Chat {
        number: None,
        ..chat(&root, 1)
    };
    assert_eq!(left(&root, nameless, &[]), NAMELESS);
}

#[test]
fn a_chat_its_two_records_place_apart_or_whose_sandbox_is_unknown_is_not_started() {
    let (_dir, root) = project();
    let in_beta = HomeChat {
        workspace: Some("beta".into()),
        cwd: Some(root.join("workspaces/beta")),
        ..home(&root, 1)
    };
    assert_eq!(left(&root, chat(&root, 1), &[in_beta]), DISAGREE);
    let unknown = HomeChat {
        sandbox: None,
        ..home(&root, 1)
    };
    assert_eq!(
        left(&root, chat(&root, 1), std::slice::from_ref(&unknown)),
        UNKNOWN_SANDBOX
    );
    let said = returns(&root, &record(Vec::new()), &[unknown]);
    assert_eq!(said.back, []);
    assert_eq!(said.left[0].why, UNKNOWN_SANDBOX);
}

/// Whichever of the two records names it.
#[test]
fn a_chat_that_was_stopped_is_not_started() {
    let (_dir, root) = project();
    let stopped = HomeChat {
        run: Some("its-run".into()),
        stopped: Some("its-run".into()),
        ..home(&root, 1)
    };
    let homes = std::slice::from_ref(&stopped);
    assert_eq!(left(&root, chat(&root, 1), homes), STOPPED);
    let said = returns(&root, &record(Vec::new()), homes);
    assert_eq!((said.back.len(), said.left[0].why), (0, STOPPED));
}

/// Both records name it still: its window ended between two writes, and no host heard the close.
#[test]
fn a_chat_that_was_closed_is_not_started_and_none_is_where_that_cannot_be_told() {
    use crate::chatrecords;
    let (_dir, root) = project();
    let closed = |number| chatrecords::ChatRecord {
        number,
        id: id_of(number),
        title: "chat".into(),
        started: "2026-12-30T00:00:00Z".into(),
        ended: "2026-12-30T01:00:00Z".into(),
        started_by: chatrecords::StartedBy::Person,
        place: "alpha".into(),
        earlier: Vec::new(),
        chat: None,
    };
    for number in [4, 5] {
        crate::homechats::starting(&root, home(&root, number)).unwrap();
        crate::homechats::began(&root, &id_of(number), None, None).unwrap();
    }
    chatrecords::keep_all(&root, &[closed(1), closed(4)]).unwrap();
    let open = || vec![chat(&root, 1), chat(&root, 2)];

    assert_eq!(back(&come_back_of(&root, open(), None).unwrap()), [2, 5]);

    std::fs::remove_file(crate::homechats::path(&root)).unwrap();
    std::fs::write(chatrecords::path(&root), "not json").unwrap();
    let why = come_back_of(&root, open(), None).unwrap_err();
    assert!(why.contains("were closed could not be read"), "{why}");
}

#[test]
fn two_chats_with_one_number_or_one_id_are_not_both_started() {
    let (_dir, root) = project();
    let same_number = Chat {
        number: Some(1),
        ..chat(&root, 2)
    };
    let same_id = Chat {
        number: Some(3),
        ..chat(&root, 1)
    };

    let said = returns(
        &root,
        &record(vec![chat(&root, 1), same_number, same_id]),
        &[],
    );

    assert_eq!(back(&said), [1]);
    assert_eq!(said.left.len(), 2);
}

/// A project both records of are written, as another clone wrote it where `from` says one.
fn come_back_of(root: &Path, chats: Vec<Chat>, from: Option<&Path>) -> Result<Returns, String> {
    let here = crate::reopen::CloneSeat::of(root, Some("01K6E8ZK6V4Q9T0N3M2B1C5D7K".into()));
    let mut wrote = here.clone();
    if let Some(from) = from {
        wrote = crate::reopen::CloneSeat::of(from, Some("01K6E8ZK6V4Q9T0N3M2B1C5D7M".into()));
    }
    let record = Record {
        clone_seat: Some(wrote),
        ..record(chats)
    };
    crate::reopen::write(root, &record).unwrap();
    come_back(root, &here, Vec::new)
}

#[test]
fn what_comes_back_is_read_from_both_records_and_none_does_where_one_cannot_be() {
    let (_dir, root) = project();
    crate::homechats::starting(&root, home(&root, 4)).unwrap();
    crate::homechats::began(&root, &id_of(4), None, None).unwrap();
    let said = come_back_of(&root, vec![chat(&root, 1)], None).unwrap();
    assert_eq!(back(&said), [1, 4]);

    let (_other, elsewhere) = project();
    let why = come_back_of(&root, vec![chat(&root, 1)], Some(&elsewhere)).unwrap_err();
    assert!(why.contains("a copy of another project"), "{why}");

    come_back_of(&root, vec![chat(&root, 1)], None).unwrap();
    std::fs::write(crate::homechats::path(&root), "not json").unwrap();
    let here = crate::reopen::CloneSeat::of(&root, None);
    assert!(come_back(&root, &here, Vec::new).is_err());

    std::fs::remove_file(crate::homechats::path(&root)).unwrap();
    std::fs::write(crate::reopen::path(&root), "not json").unwrap();
    let why = come_back(&root, &here, Vec::new).unwrap_err();
    assert!(why.contains("open chats could not be read"), "{why}");
}
