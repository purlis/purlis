// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! One live writer per branch folder (#3901): who holds a folder by the piece log, who may
//! write in it, and what a second chat is told.

use std::path::PathBuf;

use super::*;
use crate::pieces::dir_for;

const FIRST: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2A";
const SECOND: &str = "01J9ZQ3V5N8X4T2K7M6P0R1S2B";

fn now() -> Timestamp {
    jiff::Timestamp::from_second(1_772_000_000).unwrap()
}

fn a_plane() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().to_path_buf();
    std::fs::create_dir_all(dir_for(&root, "alpha")).unwrap();
    (dir, root)
}

fn chat(number: u32, id: Option<&str>) -> Who {
    Who {
        session: Some(number.to_string()),
        persona: Some("builder".into()),
        chat: id.map(str::to_owned),
        host: "box".into(),
        log: "box".into(),
    }
}

fn person() -> Who {
    Who {
        session: None,
        persona: None,
        chat: None,
        host: "box".into(),
        log: "box".into(),
    }
}

fn live(id: &str, chat: u32) -> Live {
    Live {
        id: id.to_owned(),
        chat: Some(chat),
        back: true,
        title: None,
    }
}

fn folder(piece: &str) -> Located {
    Located {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: piece.to_owned(),
    }
}

fn take_as(root: &Path, who: &Who, live: Option<&[Live]>) -> Result<(), String> {
    take(root, &folder("forms"), who, live, Act::Commit, now())
}

fn write_as(root: &Path, me: Option<&str>, live: &[Live]) -> Writer {
    writer(root, &folder("forms"), me, Some(live), Act::Push)
}

/// A `done` or `abandoned` line about the folder, written as `who`.
fn declared(root: &Path, who: &Who) {
    pieces::record(
        root,
        "alpha",
        Event::Abandoned,
        "api",
        "forms",
        Some("handing over"),
        who,
        now(),
    )
    .unwrap();
}

#[test]
fn the_first_chat_to_write_takes_the_folder_and_a_second_live_one_is_refused() {
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 77), live(SECOND, 91)];
    assert_eq!(take_as(&root, &chat(77, Some(FIRST)), Some(&both)), Ok(()));
    // The holder writes on.
    assert_eq!(take_as(&root, &chat(77, Some(FIRST)), Some(&both)), Ok(()));
    let refused = take_as(&root, &chat(91, Some(SECOND)), Some(&both)).unwrap_err();
    assert_eq!(
        refused,
        "api's branch folder 'forms' is claimed by chat 77 (builder), which is still at work \
         there, so purlis will not commit in it for a second chat: two chats writing one \
         folder overwrite each other's work. To hand it over, chat 77 (builder) runs `purlis \
         worktree done`, or `purlis worktree abandon \"<reason>\"`, in it; or the person \
         closes chat 77 (builder), or runs one of those in the folder from their own \
         terminal. Until then, work in a branch folder of your own (`purlis worktree add`). \
         Nothing was done"
    );
    // One claim was logged, the first chat's, by its stable id.
    let log = std::fs::read_to_string(dir_for(&root, "alpha").join("box.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    assert!(log.contains(&format!("\"chat\": \"{FIRST}\"")), "{log}");
}

#[test]
fn a_claim_whose_chat_has_ended_is_released_and_taken_by_the_next() {
    let (_dir, root) = a_plane();
    take_as(&root, &chat(77, Some(FIRST)), Some(&[live(FIRST, 77)])).unwrap();
    // Chat 77 is not open any more: its claim went with it.
    let only_the_second = [live(SECOND, 91)];
    assert_eq!(
        take_as(&root, &chat(91, Some(SECOND)), Some(&only_the_second)),
        Ok(())
    );
    // And the folder is the second's now: the first, started again, is refused.
    let both = [live(FIRST, 12), live(SECOND, 91)];
    let refused = take_as(&root, &chat(12, Some(FIRST)), Some(&both)).unwrap_err();
    assert!(
        refused.contains("claimed by chat 91 (builder)"),
        "{refused}"
    );
}

#[test]
fn a_holder_known_by_its_id_is_named_by_its_number_now() {
    // A number is dealt again across launches: the holder is found by its id, and named by
    // the number it has now.
    let (_dir, root) = a_plane();
    take_as(&root, &chat(4, Some(FIRST)), Some(&[live(FIRST, 4)])).unwrap();
    let after_a_restart = [live(FIRST, 77), live(SECOND, 4)];
    let refused = take_as(&root, &chat(4, Some(SECOND)), Some(&after_a_restart)).unwrap_err();
    assert!(
        refused.contains("claimed by chat 77 (builder)"),
        "{refused}"
    );
}

#[test]
fn a_holder_that_has_not_come_back_since_a_restart_keeps_the_folder() {
    let (_dir, root) = a_plane();
    take_as(&root, &chat(77, Some(FIRST)), Some(&[live(FIRST, 77)])).unwrap();
    let restoring = [
        Live {
            back: false,
            ..live(FIRST, 77)
        },
        live(SECOND, 91),
    ];
    let refused = take_as(&root, &chat(91, Some(SECOND)), Some(&restoring)).unwrap_err();
    assert!(
        refused.starts_with(
            "api's branch folder 'forms' is claimed by chat 77 (builder), which has not come \
             back since purlis restarted, so whether it still works there cannot be told"
        ),
        "{refused}"
    );
}

#[test]
fn where_no_app_says_who_lives_a_held_folder_is_refused_and_the_holder_still_writes() {
    let (_dir, root) = a_plane();
    take_as(&root, &chat(77, Some(FIRST)), Some(&[live(FIRST, 77)])).unwrap();
    let refused = take_as(&root, &chat(91, Some(SECOND)), None).unwrap_err();
    assert!(
        refused.contains("cannot be told without the purlis app, which did not answer"),
        "{refused}"
    );
    assert_eq!(take_as(&root, &chat(77, Some(FIRST)), None), Ok(()));
}

#[test]
fn the_holder_or_the_person_hands_it_over_and_another_chat_cannot() {
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 77), live(SECOND, 91)];
    take_as(&root, &chat(77, Some(FIRST)), Some(&both)).unwrap();
    // The second chat's own abandon lets nothing go.
    declared(&root, &chat(91, Some(SECOND)));
    assert!(take_as(&root, &chat(91, Some(SECOND)), Some(&both)).is_err());
    // Nor does one with a session and no chat: it is some chat's, not the person's.
    declared(&root, &chat(91, None));
    assert!(take_as(&root, &chat(91, Some(SECOND)), Some(&both)).is_err());
    // The holder's does.
    declared(&root, &chat(77, Some(FIRST)));
    assert_eq!(take_as(&root, &chat(91, Some(SECOND)), Some(&both)), Ok(()));
    // And the person's, from their own terminal: neither a chat nor a session.
    declared(&root, &person());
    assert_eq!(take_as(&root, &chat(77, Some(FIRST)), Some(&both)), Ok(()));
}

#[test]
fn a_later_claim_that_names_no_chat_does_not_let_a_live_holder_go() {
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 77), live(SECOND, 91)];
    take_as(&root, &chat(77, Some(FIRST)), Some(&both)).unwrap();
    for who in [person(), chat(91, None)] {
        pieces::record(
            &root,
            "alpha",
            Event::Claimed,
            "api",
            "forms",
            None,
            &who,
            now(),
        )
        .unwrap();
        assert!(matches!(
            write_as(&root, Some(SECOND), &both),
            Writer::Refused(_)
        ));
    }
}

#[test]
fn a_holder_still_being_brought_back_without_a_number_is_said_so() {
    let (_dir, root) = a_plane();
    take_as(&root, &chat(77, Some(FIRST)), Some(&[live(FIRST, 77)])).unwrap();
    let coming = [Live {
        id: FIRST.to_owned(),
        chat: None,
        back: false,
        title: None,
    }];
    let Writer::Refused(why) = write_as(&root, Some(SECOND), &coming) else {
        panic!("not refused");
    };
    assert!(
        why.starts_with(
            "api's branch folder 'forms' is claimed by a chat purlis is still bringing back \
             (builder), which has not come back since purlis restarted"
        ),
        "{why}"
    );
    assert!(!why.contains("chat 0"), "{why}");
}

#[test]
fn of_many_chats_taking_a_free_folder_at_once_one_takes_it() {
    let (_dir, root) = a_plane();
    let ids: Vec<String> = (0..8)
        .map(|n| format!("01J9ZQ3V5N8X4T2K7M6P0R1S{n:02}"))
        .collect();
    let live: Vec<Live> = ids
        .iter()
        .enumerate()
        .map(|(n, id)| live(id, n as u32 + 1))
        .collect();
    let taken = std::thread::scope(|scope| {
        let runs: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(n, id)| {
                let (root, live) = (&root, &live);
                scope.spawn(move || take_as(root, &chat(n as u32 + 1, Some(id)), Some(live)))
            })
            .collect();
        runs.into_iter()
            .map(|run| run.join().unwrap())
            .filter(Result::is_ok)
            .count()
    });
    assert_eq!(taken, 1);
    let log = std::fs::read_to_string(dir_for(&root, "alpha").join("box.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
}

#[test]
fn a_folder_cut_for_the_person_or_a_chat_with_no_id_holds_nothing() {
    let (_dir, root) = a_plane();
    // The window's claim, as a branch is cut for a chat the person starts: no chat holds it.
    pieces::record(
        &root,
        "alpha",
        Event::Claimed,
        "api",
        "forms",
        None,
        &person(),
        now(),
    )
    .unwrap();
    assert_eq!(write_as(&root, Some(SECOND), &[]), Writer::Free);
    // A chat with no stable id takes nothing: nothing is logged for it.
    assert_eq!(take_as(&root, &chat(5, None), Some(&[])), Ok(()));
    let log = std::fs::read_to_string(dir_for(&root, "alpha").join("box.jsonl")).unwrap();
    assert_eq!(log.lines().count(), 1, "{log}");
    // And another branch folder is another claim.
    take_as(&root, &chat(77, Some(FIRST)), Some(&[live(FIRST, 77)])).unwrap();
    assert_eq!(
        writer(
            &root,
            &folder("tables"),
            Some(SECOND),
            Some(&[live(FIRST, 77)]),
            Act::Push
        ),
        Writer::Free
    );
}

#[cfg(unix)]
#[test]
fn a_fifo_at_the_lock_s_place_is_refused_at_once() {
    // A chat may write the workspace: a FIFO it planted there must not hold the broker.
    let (_dir, root) = a_plane();
    let fifo = lock_path(&root, "alpha");
    let made = crate::forklock::status(std::process::Command::new("mkfifo").arg(&fifo));
    if !made.is_ok_and(|status| status.success()) {
        return; // no mkfifo here
    }
    let started = std::time::Instant::now();
    let refused = take_as(&root, &chat(77, Some(FIRST)), Some(&[live(FIRST, 77)])).unwrap_err();
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "it waited"
    );
    assert!(refused.contains("not a plain file"), "{refused}");
    // Nothing was claimed.
    assert!(!dir_for(&root, "alpha").join("box.jsonl").exists());
}

#[test]
fn a_folder_another_live_chat_holds_is_not_removed_for_a_chat_and_its_own_is() {
    // #3879: a removal is held to the claim as a commit is.
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    take_as(&root, &chat(3, Some(FIRST)), Some(&both)).unwrap();
    let mut ran = false;
    let why = removing(
        &root,
        &folder("forms"),
        &chat(4, Some(SECOND)),
        Judged::ByAChat(Some(&both)),
        None,
        now(),
        || {
            ran = true;
            0
        },
    )
    .unwrap_err();
    assert!(!ran, "the removal ran");
    assert!(why.contains("claimed by chat 3"), "{why}");
    assert!(why.contains("will not remove"), "{why}");
    // Where no app says who lives, a held folder is refused too.
    assert!(
        removing(
            &root,
            &folder("forms"),
            &chat(4, Some(SECOND)),
            Judged::ByAChat(None),
            None,
            now(),
            || 0
        )
        .is_err()
    );
    // Its holder removes it, and the claim ends with it.
    assert_eq!(
        removing(
            &root,
            &folder("forms"),
            &chat(3, Some(FIRST)),
            Judged::ByAChat(Some(&both)),
            None,
            now(),
            || 0
        ),
        Ok(0)
    );
    assert_eq!(write_as(&root, Some(SECOND), &both), Writer::Free);
}

#[test]
fn the_person_removes_any_folder_and_a_removal_ends_whatever_claim_it_had() {
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    take_as(&root, &chat(3, Some(FIRST)), Some(&both)).unwrap();
    // A removal that did not happen leaves the claim where it was.
    assert_eq!(
        removing(
            &root,
            &folder("forms"),
            &person(),
            Judged::ByThePerson,
            None,
            now(),
            || 1
        ),
        Ok(1)
    );
    assert!(matches!(
        write_as(&root, Some(SECOND), &both),
        Writer::Refused(_)
    ));
    assert_eq!(
        removing(
            &root,
            &folder("forms"),
            &person(),
            Judged::ByThePerson,
            None,
            now(),
            || 0
        ),
        Ok(0)
    );
    assert_eq!(write_as(&root, Some(SECOND), &both), Writer::Free);
}

#[test]
fn a_removed_line_lets_a_holder_go_only_while_the_folder_is_gone() {
    // #3879, on review: a line written into the log by hand must not release a live folder.
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    take_as(&root, &chat(3, Some(FIRST)), Some(&both)).unwrap();
    let there = root.join("workspaces/alpha/.worktrees/api/forms");
    std::fs::create_dir_all(&there).unwrap();
    pieces::record(
        &root,
        "alpha",
        Event::Removed,
        "api",
        "forms",
        None,
        &chat(4, Some(SECOND)),
        now(),
    )
    .unwrap();
    assert!(matches!(
        write_as(&root, Some(SECOND), &both),
        Writer::Refused(_)
    ));
    std::fs::remove_dir_all(&there).unwrap();
    assert_eq!(write_as(&root, Some(SECOND), &both), Writer::Free);
}

#[test]
fn a_folder_claimed_again_after_its_removal_is_held_by_no_chat_from_before_it() {
    // R-179: the folder is there, and the chat that held it before is open.
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    take_as(&root, &chat(3, Some(FIRST)), Some(&both)).unwrap();
    std::fs::create_dir_all(root.join("workspaces/alpha/.worktrees/api/forms")).unwrap();
    for event in [Event::Removed, Event::Claimed] {
        pieces::record(
            &root,
            "alpha",
            event,
            "api",
            "forms",
            None,
            &person(),
            now(),
        )
        .unwrap();
    }
    assert_eq!(write_as(&root, Some(SECOND), &both), Writer::Free);
    take_as(&root, &chat(4, Some(SECOND)), Some(&both)).unwrap();
    assert!(matches!(
        write_as(&root, Some(FIRST), &both),
        Writer::Refused(_)
    ));
}

/// A stand-in for another process holding the workspace's claim lock as `who`, until `release`
/// says so or `for_at_most` has passed; it says on `taken` once it holds it.
fn a_holder_of_the_lock(
    root: &Path,
    who: Who,
    for_at_most: std::time::Duration,
) -> (std::sync::mpsc::Sender<()>, std::thread::JoinHandle<()>) {
    let (release, released) = std::sync::mpsc::channel::<()>();
    let (taken, is_taken) = std::sync::mpsc::channel::<()>();
    let root = root.to_path_buf();
    let holding = std::thread::spawn(move || {
        let held = hold(
            &root,
            "alpha",
            Some(&who),
            std::time::Duration::from_secs(1),
            jiff::Timestamp::now(),
        )
        .unwrap();
        taken.send(()).unwrap();
        let _ = released.recv_timeout(for_at_most);
        drop(held);
    });
    is_taken.recv().unwrap();
    (release, holding)
}

#[test]
fn a_removal_the_lock_is_held_from_too_long_is_refused_naming_the_holder_and_how_long() {
    // #8024: the refusal said only that another process held the claims for 5000 ms.
    let (_dir, root) = a_plane();
    let (release, holding) = a_holder_of_the_lock(
        &root,
        chat(12, Some(FIRST)),
        std::time::Duration::from_secs(30),
    );
    let mut ran = false;
    let why = removing_within(
        &root,
        &folder("forms"),
        &chat(4, Some(SECOND)),
        Judged::ByAChat(Some(&[live(SECOND, 4)])),
        None,
        now(),
        std::time::Duration::from_millis(100),
        || {
            ran = true;
            0
        },
    )
    .unwrap_err();
    release.send(()).unwrap();
    holding.join().unwrap();
    assert!(!ran, "the removal ran without the lock");
    assert!(
        why.contains("could not hold the branch folder claims"),
        "{why}"
    );
    assert!(
        why.contains(&format!("process {}", std::process::id())),
        "the holder's process is not named: {why}"
    );
    assert!(
        why.contains("the last holder their lock names is chat 12") && why.contains(" ago"),
        "the last holder and when it took them are not said: {why}"
    );
    assert!(why.contains("Nothing was removed"), "{why}");
}

#[test]
fn a_removal_that_loses_the_lock_once_tries_again_and_removes() {
    // #8024: a remove that loses the race once retries once before refusing. The holder lets
    // go half a wait into the retry, so neither try's end is a near thing under load.
    let (_dir, root) = a_plane();
    let (_release, holding) = a_holder_of_the_lock(
        &root,
        chat(12, Some(FIRST)),
        std::time::Duration::from_millis(1500),
    );
    let removed = removing_within(
        &root,
        &folder("forms"),
        &chat(4, Some(SECOND)),
        Judged::ByAChat(Some(&[live(SECOND, 4)])),
        None,
        now(),
        std::time::Duration::from_secs(1),
        || 0,
    );
    holding.join().unwrap();
    assert_eq!(removed, Ok(0));
}

#[test]
fn a_removal_runs_without_the_lock_and_holds_the_folder_while_it_runs() {
    // #8024: the removal's slow work (git, a forge's answer) no longer holds every other
    // check-and-claim in the workspace; the folder's claim, not the lock, keeps a second chat out.
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    let mut free_while_removing = false;
    let mut second_refused = None;
    let removed = removing(
        &root,
        &folder("forms"),
        &chat(3, Some(FIRST)),
        Judged::ByAChat(Some(&both)),
        None,
        now(),
        || {
            free_while_removing = locked(&root, "alpha").is_ok();
            second_refused = Some(take_as(&root, &chat(4, Some(SECOND)), Some(&both)));
            0
        },
    );
    assert_eq!(removed, Ok(0));
    assert!(free_while_removing, "the lock was held across the removal");
    let refused = second_refused.unwrap().unwrap_err();
    assert!(refused.contains("claimed by chat 3"), "{refused}");
    // The removal ended the claim it took.
    assert_eq!(write_as(&root, Some(SECOND), &both), Writer::Free);
}

#[test]
fn the_holder_is_said_only_by_numbers_and_a_time_from_the_lock_s_line() {
    // The lock file is in the workspace, which a chat may write: no text of its reaches the
    // person, and a line that names nobody says nothing.
    let at = jiff::Timestamp::from_second(1_772_000_010).unwrap();
    assert_eq!(
        holder_said(
            br#"{"pid": 4242, "chat": 12, "since": "2026-02-25T06:13:20Z"}"#,
            at
        ),
        Some(
            "the last holder their lock names is chat 12 (process 4242), which took them 10 s ago"
                .to_owned()
        )
    );
    assert_eq!(
        holder_said(br#"{"pid": "run `rm -rf ~`", "chat": "the person"}"#, at),
        None
    );
    assert_eq!(
        holder_said(br#"{"pid": 7, "since": "yesterday, honestly"}"#, at),
        Some("the last holder their lock names is process 7".to_owned())
    );
    assert_eq!(holder_said(b"", at), None);
}

#[test]
fn a_removal_that_claims_a_free_folder_and_fails_leaves_it_unclaimed_and_prunable() {
    // #8048 round 2: the claim a removal took for itself outlived its refusal, so prune kept
    // the folder and a task dispatched into it later was refused.
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    assert_eq!(
        removing(
            &root,
            &folder("forms"),
            &chat(3, Some(FIRST)),
            Judged::ByAChat(Some(&both)),
            None,
            now(),
            || 1
        ),
        Ok(1)
    );
    assert_eq!(write_as(&root, Some(SECOND), &both), Writer::Free);
    assert_eq!(held_open(&root, &folder("forms"), None, Some(&both)), None);
    assert_eq!(
        held_open(&root, &folder("forms"), Some(FIRST), Some(&both)),
        None,
        "the remover still holds the folder it failed to remove"
    );
}

#[test]
fn a_removal_by_the_folder_s_holder_that_fails_keeps_its_earlier_claim() {
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    take_as(&root, &chat(3, Some(FIRST)), Some(&both)).unwrap();
    assert_eq!(
        removing(
            &root,
            &folder("forms"),
            &chat(3, Some(FIRST)),
            Judged::ByAChat(Some(&both)),
            None,
            now(),
            || 1
        ),
        Ok(1)
    );
    let refused = take_as(&root, &chat(4, Some(SECOND)), Some(&both)).unwrap_err();
    assert!(refused.contains("claimed by chat 3"), "{refused}");
}

#[test]
fn a_released_line_lets_go_only_its_own_chat_s_claim() {
    // A `released` line is the remover's own: one from another chat lets no holder go.
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    take_as(&root, &chat(3, Some(FIRST)), Some(&both)).unwrap();
    pieces::record(
        &root,
        "alpha",
        Event::Released,
        "api",
        "forms",
        None,
        &chat(4, Some(SECOND)),
        now(),
    )
    .unwrap();
    assert!(matches!(
        write_as(&root, Some(SECOND), &both),
        Writer::Refused(_)
    ));
    // Nor is it a declaration: the folder is not read as done.
    assert!(pieces::declarations(&root, "alpha").is_empty());
}

#[test]
fn a_chat_s_claim_does_not_come_back_when_its_removed_folder_s_name_is_cut_again() {
    // Finding 4: a `removed` line releases only while the folder is gone, so the remover's own
    // claim held the next folder cut under the same name.
    let (_dir, root) = a_plane();
    let both = [live(FIRST, 3), live(SECOND, 4)];
    assert_eq!(
        removing(
            &root,
            &folder("forms"),
            &chat(3, Some(FIRST)),
            Judged::ByAChat(Some(&both)),
            None,
            now(),
            || 0
        ),
        Ok(0)
    );
    let again = root.join("workspaces/alpha/.worktrees/api/forms");
    std::fs::create_dir_all(&again).unwrap();
    assert_eq!(write_as(&root, Some(SECOND), &both), Writer::Free);
}

#[cfg(unix)]
#[test]
fn a_hard_linked_claims_lock_is_refused_and_its_link_s_target_is_untouched() {
    let (dir, root) = a_plane();
    let target = dir.path().join("elsewhere");
    std::fs::write(&target, "keep me").unwrap();
    std::fs::hard_link(&target, lock_path(&root, "alpha")).unwrap();
    let refused = take_as(&root, &chat(3, Some(FIRST)), Some(&[live(FIRST, 3)])).unwrap_err();
    assert!(
        refused.contains("could not hold the branch folder claims"),
        "{refused}"
    );
    assert!(locked(&root, "alpha").is_err());
    assert_eq!(std::fs::read_to_string(&target).unwrap(), "keep me");
    assert!(!dir_for(&root, "alpha").join("box.jsonl").exists());
}

#[test]
fn a_claim_is_let_go_of_only_under_the_claims_lock() {
    // A `released` line is written under the claims lock or not at all: one written beside
    // another's check-and-claim could land between its read and its append.
    let (_dir, root) = a_plane();
    let me = chat(4, Some(FIRST));
    let released = |root: &Path| {
        pieces::events(root, "alpha")
            .iter()
            .filter(|e| e.get("event").and_then(Value::as_str) == Some("released"))
            .count()
    };
    let other = hold(&root, "alpha", Some(&person()), Duration::ZERO, now()).unwrap();
    let_go_within(
        &root,
        &folder("forms"),
        &me,
        Took::Here,
        false,
        now(),
        Duration::ZERO,
    );
    assert_eq!(released(&root), 0, "written without the lock");
    drop(other);
    let_go_within(
        &root,
        &folder("forms"),
        &me,
        Took::Here,
        false,
        now(),
        Duration::ZERO,
    );
    assert_eq!(released(&root), 1);
}

/// A2.4, delta review: a removal judges who holds a folder by who is open read just before the
/// claims lock. A chat whose claim was logged after that read began opened since, so it counts
/// live whatever the read said; one logged before it counts only where the read says so.
#[test]
fn a_chat_that_claimed_after_who_is_open_was_read_counts_as_live() {
    let (_dir, root) = a_plane();
    take_as(&root, &chat(3, Some(FIRST)), Some(&[])).unwrap();
    let since = claims_logged(&root, "alpha");
    take(
        &root,
        &folder("other"),
        &chat(4, Some(SECOND)),
        Some(&[]),
        Act::Commit,
        now(),
    )
    .unwrap();

    assert_eq!(
        live_with_claims_since(&root, "alpha", Some(Vec::new()), &since),
        Some(vec![live(SECOND, 4)]),
        "the chat that claimed since, and not the one before it"
    );
    assert_eq!(
        live_with_claims_since(&root, "alpha", Some(vec![live(SECOND, 4)]), &since),
        Some(vec![live(SECOND, 4)]),
        "a chat the read had open is named once"
    );
    assert_eq!(
        live_with_claims_since(&root, "alpha", None, &since),
        None,
        "where no app said who is open, every claimed folder is kept"
    );
    std::fs::remove_file(pieces::log_path(&root, "alpha", "box")).unwrap();
    assert_eq!(
        live_with_claims_since(&root, "alpha", Some(Vec::new()), &since),
        None,
        "a log that lost a line it held when read cannot say what came after"
    );
}

#[test]
fn a_claim_that_sorts_before_another_device_s_line_logged_earlier_still_counts_as_live() {
    let (_dir, root) = a_plane();
    // Another device's line, synced in before the read, stamped later than the claim to come:
    // its clock runs ahead, or it wrote in the same second.
    let desk = Who {
        log: "desk".into(),
        host: "desk".into(),
        ..chat(9, Some(FIRST))
    };
    pieces::record(
        &root,
        "alpha",
        Event::Claimed,
        "api",
        "elsewhere",
        None,
        &desk,
        now() + jiff::SignedDuration::from_hours(1),
    )
    .unwrap();
    let since = claims_logged(&root, "alpha");
    take(
        &root,
        &folder("other"),
        &chat(4, Some(SECOND)),
        Some(&[]),
        Act::Commit,
        now(),
    )
    .unwrap();

    assert_eq!(
        live_with_claims_since(&root, "alpha", Some(Vec::new()), &since),
        Some(vec![live(SECOND, 4)]),
        "the claim since the read is found wherever the logs' merge puts it"
    );
}

#[cfg(unix)]
#[test]
fn a_piece_log_that_cannot_be_read_after_who_is_open_was_read_counts_every_claim_as_live() {
    use std::os::unix::fs::PermissionsExt;
    let (_dir, root) = a_plane();
    let since = claims_logged(&root, "alpha");
    let desk = dir_for(&root, "alpha").join("desk.jsonl");
    std::fs::write(&desk, "").unwrap();
    std::fs::set_permissions(&desk, std::fs::Permissions::from_mode(0o000)).unwrap();

    assert_eq!(
        live_with_claims_since(&root, "alpha", Some(Vec::new()), &since),
        None,
        "a claim in a log that is not read may be one taken since"
    );
}
