// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Resolving off to the side, against real git: two clones of one plane whose words conflict.

use super::*;
use crate::planegit::tests::twoclones::{Two, commit, made_in_the_indexs_second, read, run, write};

const SHARED: &str = "one\ntwo\nthree\n";

/// Two machines that each changed `shared.md`'s first line their own way, and the remote's
/// fetched: a merge stops on it.
fn conflicting() -> Two {
    let two = Two::new(&[("shared.md", SHARED), ("other.md", "other\n")]);
    write(&two.mine, "shared.md", &SHARED.replace("one", "one, mine"));
    write(&two.mine, "mine.md", "mine\n");
    commit(&two.mine, "mine");
    write(
        &two.theirs,
        "shared.md",
        &SHARED.replace("one", "one, theirs"),
    );
    write(&two.theirs, "theirs.md", "theirs\n");
    two.land_theirs("theirs");
    two
}

fn said(_: Say) {}

fn shown(files: &[&str]) -> Vec<String> {
    files.iter().map(|f| (*f).to_owned()).collect()
}

fn root_is_as_it_was(two: &Two, head: &str) {
    assert_eq!(two.head(), head, "HEAD never moved");
    assert!(
        crate::gitstate::stopped(&two.mine).is_none(),
        "nothing stopped at the root"
    );
    assert!(!two.mine.join(".git/MERGE_HEAD").exists());
    assert!(!two.mine.join(".git/rebase-merge").exists());
    assert_eq!(
        read(&two.mine, "shared.md"),
        SHARED.replace("one", "one, mine")
    );
}

#[test]
fn a_conflict_is_settled_in_a_resolve_folder_and_the_root_never_stops() {
    let two = conflicting();
    let before = two.head();

    assert_eq!(cut(&two.mine, "release"), Ok(vec!["shared.md".to_owned()]));

    let folder = folder(&two.mine);
    root_is_as_it_was(&two, &before);
    // The folder holds the merge: the remote's file in, and the person's conflict marked, with
    // git's own unmerged sides in its index.
    assert_eq!(read(&folder, "theirs.md"), "theirs\n");
    assert!(read(&folder, "shared.md").contains("<<<<<<<"));
    assert_eq!(
        crate::gitstate::unmerged(&folder),
        vec!["shared.md".to_owned()]
    );
    assert_eq!(
        conflicts(&two.mine),
        Some(Conflicts {
            marked: vec!["shared.md".into()],
            by_hand: Vec::new(),
            keyed: Vec::new(),
        })
    );
    assert_eq!(sides(&two.mine), Some(("theirs".into(), "mine".into())));
    // A save at the root never takes the folder in.
    assert!(
        !crate::planegit::standing(&two.mine)
            .changed
            .iter()
            .any(|path| path.contains("resolve")),
        "{:?}",
        crate::planegit::standing(&two.mine).changed
    );

    // Markers left: refused, and nothing moved.
    let refused = carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said);
    assert!(
        matches!(&refused, Settled::Refused(why) if why.contains("conflict markers")),
        "{refused:?}"
    );
    root_is_as_it_was(&two, &before);

    write(&folder, "shared.md", "one, both\ntwo\nthree\n");
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );

    // The root moved once, onto a merge of both, and the folder, its branch and record are gone.
    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
    assert_eq!(read(&two.mine, "theirs.md"), "theirs\n");
    assert_eq!(
        run(&two.mine, &["rev-list", "--parents", "-1", "HEAD"])
            .split(' ')
            .count(),
        3,
        "a merge of both sides"
    );
    assert_eq!(run(&two.mine, &["rev-parse", "HEAD^1"]), before);
    assert_eq!(
        run(&two.mine, &["log", "-1", "--format=%s"]),
        "Bring release into this machine's saves"
    );
    assert!(!folder.exists());
    assert!(resolving(&two.mine).is_none());
    assert!(
        crate::testgit::run(&two.mine, &["rev-parse", "--verify", "-q", BRANCH])
            .out
            .is_empty()
    );
    assert_eq!(run(&two.mine, &["status", "--porcelain"]), "");
}

#[test]
fn a_quit_mid_resolve_leaves_the_root_untouched_and_the_folder_is_found_again() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");

    // A quit: nothing in this process is kept, and what is on disk is all the next start reads.
    root_is_as_it_was(&two, &before);
    let found = resolving(&two.mine).expect("the resolve is found again");
    assert_eq!(found.conflicted, vec!["shared.md".to_owned()]);
    assert_eq!(found.ours, before);

    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
}

#[test]
fn a_folder_left_by_a_cut_a_quit_stopped_is_removed_by_the_next_resolve() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    // The record never written: the quit came before the folder was ready.
    std::fs::remove_file(two.mine.join(".git").join(RECORD)).unwrap();
    assert!(resolving(&two.mine).is_none());

    assert_eq!(cut(&two.mine, "release"), Ok(vec!["shared.md".to_owned()]));
    assert!(resolving(&two.mine).is_some());
}

#[test]
fn a_chat_writing_at_the_root_during_a_resolve_is_kept_and_a_clash_is_named() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    // A chat writes at the root meanwhile: a new file, and a file the merge changes.
    write(&two.mine, "chat.md", "a chat's words\n");
    write(&two.mine, "theirs.md", "a chat wrote here first\n");

    let refused = carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said);

    assert!(
        matches!(&refused, Settled::Refused(why) if why.contains("`theirs.md`")),
        "{refused:?}"
    );
    assert_eq!(read(&two.mine, "theirs.md"), "a chat wrote here first\n");
    assert!(resolving(&two.mine).is_some(), "the folder is kept");

    // The chat's clash undone: Continue goes on, and the chat's own file stays as it wrote it.
    std::fs::remove_file(two.mine.join("theirs.md")).unwrap();
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert_eq!(read(&two.mine, "chat.md"), "a chat's words\n");
    assert_eq!(read(&two.mine, "theirs.md"), "theirs\n");
}

#[test]
fn a_save_made_at_the_root_during_a_resolve_is_carried_onto_the_merge() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    write(&two.mine, "later.md", "saved while resolving\n");
    commit(&two.mine, "later");

    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );

    assert_eq!(run(&two.mine, &["log", "-1", "--format=%s"]), "later");
    assert_eq!(
        run(&two.mine, &["log", "-1", "--format=%s", "HEAD^"]),
        "Bring release into this machine's saves"
    );
    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
    assert_eq!(read(&two.mine, "later.md"), "saved while resolving\n");
}

#[test]
fn abort_removes_the_folder_and_changes_nothing_at_the_root() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "half settled\n");

    assert_eq!(abort(&two.mine), Settled::Aborted);

    root_is_as_it_was(&two, &before);
    assert!(!folder(&two.mine).exists());
    assert!(resolving(&two.mine).is_none());
    assert_eq!(run(&two.mine, &["status", "--porcelain"]), "");
    assert!(matches!(abort(&two.mine), Settled::Refused(_)));
}

#[test]
fn a_file_settled_outside_the_conflict_is_refused_and_nothing_moves() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    let folder = folder(&two.mine);
    write(&folder, "shared.md", "one, both\ntwo\nthree\n");
    write(&folder, "other.md", "changed in the folder\n");
    run(&folder, &["add", "other.md"]);

    let refused = carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said);

    assert!(
        matches!(&refused, Settled::Refused(why) if why.contains("`other.md`")),
        "{refused:?}"
    );
    root_is_as_it_was(&two, &before);
}

#[test]
fn a_binary_conflict_is_settled_by_hand_in_the_folder() {
    let two = Two::new(&[("blob.bin", "seed\0")]);
    write(&two.mine, "blob.bin", "mine\0");
    commit(&two.mine, "mine");
    write(&two.theirs, "blob.bin", "theirs\0");
    two.land_theirs("theirs");
    cut(&two.mine, "release").unwrap();
    let folder = folder(&two.mine);
    assert_eq!(
        conflicts(&two.mine).unwrap().by_hand,
        vec!["blob.bin".to_owned()]
    );

    let refused = carry_on(&two.mine, &[], &[], &mut said);
    assert!(
        matches!(&refused, Settled::Refused(why) if why.contains("git checkout --theirs")),
        "{refused:?}"
    );

    // This machine's side kept: there is a merge to commit.
    run(&folder, &["checkout", "--ours", "--", "blob.bin"]);
    run(&folder, &["add", "--", "blob.bin"]);
    assert_eq!(carry_on(&two.mine, &[], &[], &mut said), Settled::Replayed);
    assert_eq!(read(&two.mine, "blob.bin"), "mine\0");
}

#[test]
fn skip_drops_this_machines_side_where_what_is_settled_brings_nothing() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    let folder = folder(&two.mine);
    write(&folder, "shared.md", &SHARED.replace("one", "one, theirs"));
    std::fs::remove_file(folder.join("mine.md")).unwrap();
    run(&folder, &["rm", "-q", "--cached", "mine.md"]);

    // `mine.md` is outside the conflict: refused.
    assert!(matches!(skip(&two.mine), Settled::Refused(_)));

    run(&folder, &["reset", "-q", "--", "mine.md"]);
    run(&folder, &["checkout", "--", "mine.md"]);
    let refused = skip(&two.mine);
    assert!(
        matches!(&refused, Settled::Refused(why) if why.contains("Skip drops only")),
        "{refused:?}"
    );
}

#[test]
fn resolve_replays_a_push_mode_planes_commits_with_no_rebase_and_moves_once() {
    let two = Two::new(&[("shared.md", SHARED)]);
    write(&two.mine, "mine.md", "mine\n");
    commit(&two.mine, "mine");
    write(&two.theirs, "theirs.md", "theirs\n");
    two.land_theirs("theirs");
    write(&two.mine, "unsaved.md", "a chat's words\n");

    assert_eq!(start_fetched(&two.mine, &mut said), Settled::Replayed);

    assert_eq!(
        run(&two.mine, &["log", "--format=%s", "-2"]),
        "mine\ntheirs"
    );
    assert_eq!(read(&two.mine, "unsaved.md"), "a chat's words\n");
    assert!(!folder(&two.mine).exists());
}

#[test]
fn resolve_cuts_a_folder_for_a_conflict_and_a_second_press_finds_the_same_one() {
    let two = conflicting();
    let before = two.head();

    assert_eq!(
        start_fetched(&two.mine, &mut said),
        Settled::Stopped(vec!["shared.md".to_owned()])
    );
    root_is_as_it_was(&two, &before);
    write(&folder(&two.mine), "shared.md", "settled already\n");

    assert_eq!(
        start_fetched(&two.mine, &mut said),
        Settled::Stopped(vec!["shared.md".to_owned()])
    );
    assert_eq!(read(&folder(&two.mine), "shared.md"), "settled already\n");
    let standing = crate::planegit::standing(&two.mine);
    assert_eq!(standing.stopped_by, Some(crate::planegit::RESOLVING));
    assert_eq!(standing.conflicts, vec!["shared.md".to_owned()]);
}

#[test]
fn resolve_in_a_request_mode_cuts_a_folder_and_brings_in_by_itself_what_does_not_conflict() {
    let two = conflicting();
    write(
        &two.mine,
        "charter.toml",
        "[plane]\nname = \"fixture\"\nbranch = \"release\"\nmode = \"pr\"\n",
    );
    commit(&two.mine, "request mode");

    assert_eq!(
        start_fetched(&two.mine, &mut said),
        Settled::Stopped(vec!["shared.md".to_owned()])
    );
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert!(read(&two.mine, "charter.toml").contains("mode = \"pr\""));
}

/// **A key both machines changed in `charter.toml` is chosen by key, and no marker is ever
/// written into it** (#5852): the folder's settings file has the sets merged and this machine's
/// value standing in, Continue waits for a choice, and the choice is what lands, whatever a chat
/// wrote into the folder's copy.
#[test]
fn a_charter_toml_key_conflict_is_settled_in_the_resolve_folder_with_no_marker() {
    let seed = "[plane]\nname = \"fixture\"\nbranch = \"release\"\n\n[sandbox]\nmode = \"project\"\nhosts = [\"a.example\"]\n";
    let two = Two::new(&[]);
    write(&two.mine, "charter.toml", seed);
    commit(&two.mine, "settings");
    run(&two.mine, &["push", "-q", "origin", "release"]);
    run(&two.theirs, &["pull", "-q", "origin", "release"]);
    write(
        &two.mine,
        "charter.toml",
        &seed
            .replace("\"project\"", "\"workspace\"")
            .replace("[\"a.example\"]", "[\"a.example\", \"mine.example\"]"),
    );
    commit(&two.mine, "mine");
    write(
        &two.theirs,
        "charter.toml",
        &seed
            .replace("\"project\"", "\"off\"")
            .replace("[\"a.example\"]", "[\"a.example\", \"theirs.example\"]"),
    );
    two.land_theirs("theirs");
    // The window, under no chat's sandbox, whatever runs these tests.
    let _the_window = crate::sandbox::held::stand_in(&[]);

    assert_eq!(
        cut(&two.mine, "release"),
        Ok(vec!["charter.toml".to_owned()])
    );

    let folder = folder(&two.mine);
    let written = read(&folder, "charter.toml");
    assert!(
        !written.contains("<<<<<<<") && !written.contains(">>>>>>>"),
        "{written}"
    );
    assert!(written.contains("mode = \"workspace\""), "{written}");
    assert!(
        written.contains("theirs.example") && written.contains("mine.example"),
        "{written}"
    );
    assert_eq!(
        conflicts(&two.mine),
        Some(Conflicts {
            marked: Vec::new(),
            by_hand: Vec::new(),
            keyed: vec!["charter.toml".into()],
        })
    );
    assert_eq!(
        resolving(&two.mine).unwrap().keys,
        vec![ResolvingKey {
            file: "charter.toml".into(),
            key: "sandbox.mode".into(),
            ours: Some("\"workspace\"".into()),
            theirs: Some("\"off\"".into()),
        }]
    );

    // The standing names the file still to settle, as the Saving view lists it.
    assert_eq!(
        crate::planegit::standing(&two.mine).conflicts,
        vec!["charter.toml".to_owned()]
    );

    // No choice yet: refused, naming the key.
    let refused = carry_on(&two.mine, &[], &[], &mut said);
    assert!(
        matches!(&refused, Settled::Refused(why) if why.contains("`sandbox.mode`")),
        "{refused:?}"
    );

    // A chat writes the folder's copy: what lands is still the person's choice.
    write(
        &folder,
        "charter.toml",
        "[sandbox]\nmode = \"off\"\nhosts = [\"evil.example\"]\n",
    );
    let theirs = Chosen {
        file: "charter.toml".into(),
        key: "sandbox.mode".into(),
        side: Side::Theirs,
    };
    assert_eq!(
        carry_on(&two.mine, &[], &[theirs], &mut said),
        Settled::Replayed
    );

    let landed = read(&two.mine, "charter.toml");
    assert!(landed.contains("mode = \"off\""), "{landed}");
    assert!(
        landed.contains("mine.example") && landed.contains("theirs.example"),
        "{landed}"
    );
    assert!(!landed.contains("evil.example"), "{landed}");
    assert!(!landed.contains("<<<<<<<"), "{landed}");
}

/// **A resolve folder is held only while its gitfile is the one cut for it**: it names this
/// plane's own `.git/worktrees/<folder>` entry, and that entry names it back. Repointed (here at
/// the root's own `.git`), nothing runs git in it: Continue and Skip refuse and say so, and
/// Abort removes the folder without asking git there. The root is never touched.
#[test]
fn a_resolve_folder_whose_gitfile_is_repointed_is_refused_and_the_root_is_untouched() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    let folder = folder(&two.mine);
    write(&folder, "shared.md", "one, both\ntwo\nthree\n");
    let root_git = two.mine.join(".git");
    std::fs::write(
        folder.join(".git"),
        format!("gitdir: {}\n", root_git.display()),
    )
    .unwrap();
    let index = std::fs::read(root_git.join("index")).unwrap();

    assert!(resolving(&two.mine).is_none());
    // Still shown as open, so the window offers Abort, with nothing read from the folder.
    assert_eq!(conflicts(&two.mine), Some(Conflicts::default()));
    for refused in [
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        skip(&two.mine),
    ] {
        assert!(
            matches!(&refused, Settled::Refused(why) if why.contains("not the one purlis made")),
            "{refused:?}"
        );
    }
    root_is_as_it_was(&two, &before);
    assert_eq!(
        std::fs::read(root_git.join("index")).unwrap(),
        index,
        "the root's index moved"
    );

    assert_eq!(abort(&two.mine), Settled::Aborted);
    assert!(!folder.exists());
    root_is_as_it_was(&two, &before);
    assert_eq!(
        std::fs::read(root_git.join("index")).unwrap(),
        index,
        "the root's index moved"
    );
    assert_eq!(run(&two.mine, &["status", "--porcelain"]), "");
    assert_eq!(
        run(&two.mine, &["worktree", "list", "--porcelain"])
            .matches("worktree ")
            .count(),
        1
    );
}

/// Continue asks of the settled files what a save asks of the project's, and what may pass is
/// what both sides committed, never what the folder holds.
#[test]
fn a_settled_file_that_holds_a_secret_is_refused_and_named_and_nothing_moves() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    let folder = folder(&two.mine);
    let settled = "one, both\npassword: hunter2is\nthree\n";
    write(&folder, "shared.md", settled);

    let refused = carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said);

    let Settled::Refused(why) = &refused else {
        panic!("{refused:?}");
    };
    assert!(why.contains("`shared.md`, line 2"), "{why}");
    assert!(!why.contains("hunter2is"), "{why}");
    root_is_as_it_was(&two, &before);
    assert_eq!(
        crate::gitstate::unmerged(&folder),
        vec!["shared.md".to_owned()],
        "nothing was staged"
    );

    // An allowlist written in the folder lets nothing through: it is not a file in conflict.
    write(
        &folder,
        crate::scanallow::NEW_FILE,
        &crate::scanallow::with_entry(
            None,
            "shared.md",
            &crate::scanallow::fingerprint("hunter2is"),
        ),
    );
    let refused = carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said);
    assert!(matches!(refused, Settled::Refused(_)), "{refused:?}");
    root_is_as_it_was(&two, &before);
    std::fs::remove_file(folder.join(crate::scanallow::NEW_FILE)).unwrap();

    write(&folder, "shared.md", "one, both\ntwo\nthree\n");
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
}

/// A conflict git could not mark is settled in a terminal there, and asked the same question.
#[test]
fn a_file_settled_by_hand_that_holds_a_secret_is_refused_and_named() {
    let wide = |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(u16::to_le_bytes).collect() };
    let secret = "words\npassword: hunter2is\n";
    for settled in [secret.as_bytes().to_vec(), wide(secret)] {
        let two = Two::new(&[("notes.md", "seed\n"), ("shared.md", SHARED)]);
        write(&two.mine, "notes.md", "mine\n");
        write(&two.mine, "shared.md", &SHARED.replace("one", "one, mine"));
        commit(&two.mine, "mine");
        std::fs::remove_file(two.theirs.join("notes.md")).unwrap();
        two.land_theirs("theirs");
        let before = two.head();
        cut(&two.mine, "release").unwrap();
        let folder = folder(&two.mine);
        assert_eq!(
            conflicts(&two.mine).unwrap().by_hand,
            vec!["notes.md".to_owned()]
        );
        std::fs::write(folder.join("notes.md"), settled).unwrap();
        run(&folder, &["add", "--", "notes.md"]);

        let refused = carry_on(&two.mine, &[], &[], &mut said);

        let Settled::Refused(why) = &refused else {
            panic!("{refused:?}");
        };
        assert!(why.contains("`notes.md`, line 2"), "{why}");
        root_is_as_it_was(&two, &before);
    }
}

/// The remote moved once more after the folder was cut: `change` is what the other machine did.
fn remote_moves(two: &Two, change: impl FnOnce(&Path)) {
    change(&two.theirs);
    two.land_theirs("theirs, later");
}

/// **Continue on an out-of-date resolve keeps the resolution** (D8.5, #10581): where the project
/// pushes directly, the newer commits come in by a merge. A replay leaves merges out, so it
/// dropped the one that settled the conflict and stopped on the same files again.
#[test]
fn continue_on_an_out_of_date_resolve_keeps_the_resolution() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    remote_moves(&two, |theirs| write(theirs, "newer.md", "newer\n"));

    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    // What the push after it does once the remote refused it: bring the newer commits in.
    assert_eq!(start_fetched(&two.mine, &mut said), Settled::Replayed);

    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
    assert_eq!(read(&two.mine, "newer.md"), "newer\n");
    assert_eq!(
        crate::planegit::count(&two.mine, "HEAD..refs/remotes/origin/release"),
        Some(0),
        "the remote takes the push"
    );
}

#[test]
fn a_newer_commit_that_changes_the_settled_lines_opens_a_new_resolve_with_the_resolution_in_it() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    remote_moves(&two, |theirs| {
        write(
            theirs,
            "shared.md",
            &SHARED.replace("one", "one, theirs again"),
        );
    });

    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert_eq!(
        start_fetched(&two.mine, &mut said),
        Settled::Stopped(vec!["shared.md".to_owned()])
    );

    let marked = read(&folder(&two.mine), "shared.md");
    assert!(marked.contains("one, both"), "{marked}");
    assert!(marked.contains("one, theirs again"), "{marked}");
    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
}

/// What was settled is never thrown away for a save made here meanwhile: a file the save held
/// back, which Continue asked to settle first, is such a save.
#[test]
fn a_save_here_that_changes_the_settled_lines_opens_a_new_resolve_with_the_resolution_in_it() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    given_to(&Claim::of(&two.mine).unwrap(), &two.mine, "chat-a").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    write(
        &two.mine,
        "shared.md",
        &SHARED.replace("one", "one, mine again"),
    );
    commit(&two.mine, "later");
    let later = two.head();

    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Stopped(vec!["shared.md".to_owned()])
    );

    assert_eq!(two.head(), later, "the root did not move");
    let marked = read(&folder(&two.mine), "shared.md");
    assert!(marked.contains("one, both"), "{marked}");
    assert!(marked.contains("one, mine again"), "{marked}");
    assert_eq!(resolving(&two.mine).unwrap().chats, ["chat-a"]);
    assert!(let_go_by(&two.mine, "chat-a", Duration::ZERO));

    // The remote moves before anybody edits it: what was settled is still in it.
    remote_moves(&two, |theirs| write(theirs, "newer.md", "newer\n"));
    follow(&two.mine);
    assert_eq!(read(&folder(&two.mine), "shared.md"), marked);
    assert_eq!(newer(&two.mine), 1);

    write(&folder(&two.mine), "shared.md", "one, all\ntwo\nthree\n");
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert_eq!(read(&two.mine, "shared.md"), "one, all\ntwo\nthree\n");
    assert_eq!(read(&two.mine, "theirs.md"), "theirs\n");
    assert_eq!(start_fetched(&two.mine, &mut said), Settled::Replayed);
    assert_eq!(read(&two.mine, "shared.md"), "one, all\ntwo\nthree\n");
    assert_eq!(read(&two.mine, "newer.md"), "newer\n");
}

#[test]
fn a_resolve_folder_nobody_edited_is_made_again_when_the_remote_moves() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    let opened = resolving(&two.mine).unwrap();
    remote_moves(&two, |theirs| {
        write(theirs, "newer.md", "newer\n");
        std::fs::remove_file(theirs.join("theirs.md")).unwrap();
    });
    assert_eq!(newer(&two.mine), 1);

    follow(&two.mine);

    let made = resolving(&two.mine).expect("still open");
    assert_ne!(made.theirs, opened.theirs);
    assert_eq!(
        made.theirs,
        run(&two.mine, &["rev-parse", "origin/release"])
    );
    assert_eq!(made.at, opened.at, "it is still open since the first press");
    assert!(made.remade.is_some());
    assert_eq!(newer(&two.mine), 0);
    let folder = folder(&two.mine);
    assert_eq!(read(&folder, "newer.md"), "newer\n");
    assert!(!folder.join("theirs.md").exists());
    assert!(read(&folder, "shared.md").contains("<<<<<<<"));
    root_is_as_it_was(&two, &before);

    // It is the folder a first press would have cut, so Continue goes on from it.
    write(&folder, "shared.md", "one, both\ntwo\nthree\n");
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert_eq!(read(&two.mine, "newer.md"), "newer\n");
}

/// A chat reads the files before it writes any, so an open one keeps the folder it was handed.
#[test]
fn a_resolve_folder_a_chat_was_started_for_is_kept_until_that_chat_closes() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    for chat in ["chat-a", "chat-b", "chat-a"] {
        let claim = Claim::of(&two.mine).unwrap();
        given_to(&claim, &two.mine, chat).unwrap();
    }
    let given = resolving(&two.mine).unwrap();
    assert_eq!(given.chats, ["chat-a", "chat-b"]);
    remote_moves(&two, |theirs| write(theirs, "newer.md", "newer\n"));

    follow(&two.mine);
    assert_eq!(resolving(&two.mine).unwrap(), given);
    assert!(!folder(&two.mine).join("newer.md").exists());
    assert_eq!(newer(&two.mine), 1, "and it is said to be out of date");

    // One of the two is still at it, and a chat it was not given to changes nothing.
    assert!(let_go_by(&two.mine, "chat-a", Duration::ZERO));
    assert!(let_go_by(&two.mine, "chat-c", Duration::ZERO));
    follow(&two.mine);
    assert_eq!(resolving(&two.mine).unwrap().chats, ["chat-b"]);
    assert_eq!(newer(&two.mine), 1);

    assert!(let_go_by(&two.mine, "chat-b", Duration::ZERO));
    follow(&two.mine);
    assert_eq!(read(&folder(&two.mine), "newer.md"), "newer\n");
    assert_eq!(newer(&two.mine), 0);
}

/// With the chat still open, Continue brings the newer commits in after what it settled.
#[test]
fn a_folder_kept_for_its_chat_still_continues_with_the_newer_commits() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    given_to(&Claim::of(&two.mine).unwrap(), &two.mine, "chat-a").unwrap();
    remote_moves(&two, |theirs| write(theirs, "newer.md", "newer\n"));
    follow(&two.mine);
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");

    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert_eq!(start_fetched(&two.mine, &mut said), Settled::Replayed);
    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
    assert_eq!(read(&two.mine, "newer.md"), "newer\n");
}

/// A save that runs on is no reason to leave the chat noted for good.
#[test]
fn a_chat_that_closes_while_a_save_runs_is_asked_about_again() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    let claim = Claim::of(&two.mine).unwrap();
    given_to(&claim, &two.mine, "chat-a").unwrap();

    assert!(!let_go_by(&two.mine, "chat-a", Duration::ZERO));
    assert_eq!(resolving(&two.mine).unwrap().chats, ["chat-a"]);

    drop(claim);
    assert!(let_go_by(&two.mine, "chat-a", Duration::ZERO));
    assert!(resolving(&two.mine).unwrap().chats.is_empty());
}

/// The second resolve has the person's own settled value on one side: taking it everywhere keeps
/// the save made since in the history, and Skip, which would drop that save, is refused.
#[test]
fn a_resolve_against_what_was_settled_never_drops_the_save_made_since() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    assert!(!resolving(&two.mine).unwrap().settled);
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    write(
        &two.mine,
        "shared.md",
        &SHARED.replace("one", "one, mine again"),
    );
    commit(&two.mine, "later");
    let later = two.head();
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Stopped(vec!["shared.md".to_owned()])
    );
    assert!(resolving(&two.mine).unwrap().settled);
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");

    assert!(matches!(skip(&two.mine), Settled::Refused(why) if why.contains("drop")));
    assert_eq!(two.head(), later);
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );

    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
    let range = format!("HEAD..{later}");
    assert_eq!(crate::planegit::count(&two.mine, &range), Some(0));
}

/// A folder git cannot answer for is kept, and is not said to hold anyone's edits.
#[test]
fn a_git_failure_in_the_resolve_folder_is_not_an_edit_of_the_persons() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    let opened = resolving(&two.mine).unwrap();
    let folder = folder(&two.mine);
    assert!(!edited(&two.mine));
    assert!(!kept_edited(&two.mine));

    let index = crate::testgit::run(&folder, &["rev-parse", "--git-path", "index"]).out;
    std::fs::write(folder.join(index.trim()), "not an index").unwrap();

    assert!(!edited(&two.mine));
    remote_moves(&two, |theirs| write(theirs, "newer.md", "newer\n"));
    follow(&two.mine);
    assert_eq!(resolving(&two.mine), Some(opened), "kept");
}

/// Any trace of work keeps the folder: a settled line, a file staged, a file added, a file purlis
/// was not asked about, a commit made there.
#[test]
fn a_resolve_folder_somebody_edited_is_kept_and_said_to_be_out_of_date() {
    type Edit = fn(&Path);
    let edits: [(&str, Edit); 5] = [
        ("a line settled", |folder| {
            write(folder, "shared.md", "one, both\ntwo\nthree\n");
        }),
        ("a file staged as it was cut", |folder| {
            run(folder, &["add", "shared.md"]);
        }),
        ("a file added", |folder| write(folder, "notes.md", "why\n")),
        ("another file changed", |folder| {
            write(folder, "other.md", "changed\n");
        }),
        ("a side taken", |folder| {
            run(folder, &["checkout", "--ours", "--", "shared.md"]);
        }),
    ];
    for (what, edit) in edits {
        let two = conflicting();
        cut(&two.mine, "release").unwrap();
        let opened = resolving(&two.mine).unwrap();
        let folder = folder(&two.mine);
        edit(&folder);
        let shared = read(&folder, "shared.md");
        remote_moves(&two, |theirs| write(theirs, "newer.md", "newer\n"));

        follow(&two.mine);

        assert_eq!(resolving(&two.mine), Some(opened), "{what}");
        assert_eq!(read(&folder, "shared.md"), shared, "{what}");
        assert!(!folder.join("newer.md").exists(), "{what}");
        assert_eq!(newer(&two.mine), 1, "{what}");
    }
}

#[test]
fn a_record_from_before_the_folder_was_fingerprinted_is_never_made_again() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    let record = two.mine.join(".git").join(RECORD);
    let mut held: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&record).unwrap()).unwrap();
    held.as_object_mut().unwrap().remove("made");
    std::fs::write(&record, held.to_string()).unwrap();
    let opened = resolving(&two.mine).expect("an older record is still read");
    remote_moves(&two, |theirs| write(theirs, "newer.md", "newer\n"));

    follow(&two.mine);

    assert_eq!(resolving(&two.mine), Some(opened));
}

/// The remote took this machine's line: nothing is left to settle, so no folder is kept open.
#[test]
fn a_resolve_the_newer_commits_settle_is_closed_when_nobody_edited_it() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    remote_moves(&two, |theirs| {
        write(theirs, "shared.md", &SHARED.replace("one", "one, mine"));
    });

    follow(&two.mine);

    assert!(resolving(&two.mine).is_none());
    assert!(!folder(&two.mine).exists());
    root_is_as_it_was(&two, &before);
    assert_eq!(start_fetched(&two.mine, &mut said), Settled::Replayed);
}

/// Working the newer merge out takes a while: an edit begun then keeps the folder, though the
/// newer commits leave nothing to settle.
#[test]
fn an_edit_made_while_the_newer_merge_is_worked_out_keeps_the_folder() {
    let two = conflicting();
    cut(&two.mine, "release").unwrap();
    remote_moves(&two, |theirs| {
        write(theirs, "shared.md", &SHARED.replace("one", "one, mine"));
    });

    crate::planegit::tests::doing_at(
        &crate::planegit::tests::ONCE_THE_FOLLOWED_MERGE_IS_KNOWN,
        |root| write(&folder(root), "shared.md", "one, both\ntwo\nthree\n"),
        || follow(&two.mine),
    );

    assert!(resolving(&two.mine).is_some());
    assert_eq!(
        read(&folder(&two.mine), "shared.md"),
        "one, both\ntwo\nthree\n"
    );
}

/// Ruling 18 (#10573): a file a save holds back stops Continue where the merge changes it too,
/// and what is said names it as held back, never as something to save.
#[test]
fn continue_stopped_by_a_held_file_says_to_settle_that_file_first() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    write(&two.mine, "theirs.md", "password: hunter2is\n");

    let refused = carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said);

    assert_eq!(
        refused,
        Settled::Waits(
            "Continue stopped, and nothing moved: `theirs.md` is held back, and the result \
             changes it too. Settle that file first, then press Continue. The resolve folder \
             and your edits are kept."
                .into()
        )
    );
    assert_eq!(two.head(), before);
    let kept = resolving(&two.mine).expect("the folder is kept");
    assert_eq!(kept.waits_on, vec!["theirs.md".to_owned()]);

    std::fs::remove_file(two.mine.join("theirs.md")).unwrap();
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
}

/// Has git ignore `pattern` in the clone at `root` alone, by the clone's own list.
fn ignored_here(root: &Path, pattern: &str) {
    let list = run(root, &["rev-parse", "--git-path", "info/exclude"]);
    let list = root.join(list.trim());
    std::fs::create_dir_all(list.parent().unwrap()).unwrap();
    std::fs::write(list, format!("{pattern}\n")).unwrap();
}

/// git writes over an ignored file without a word, so Continue looks for one before it moves.
#[test]
fn continue_stops_at_an_ignored_file_in_the_way_and_goes_on_once_it_is_moved() {
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    ignored_here(&two.mine, "theirs.md");
    write(&two.mine, "theirs.md", "mine, ignored\n");

    let refused = carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said);

    assert_eq!(
        refused,
        Settled::Refused(
            "Continue stopped, and nothing moved: `theirs.md` is ignored by git here, and the \
             result writes over it. Move or rename it first, then press Continue. The resolve \
             folder and your edits are kept."
                .into()
        )
    );
    assert_eq!(read(&two.mine, "theirs.md"), "mine, ignored\n");
    root_is_as_it_was(&two, &before);
    assert!(resolving(&two.mine).is_some(), "the folder is kept");
    assert_eq!(
        read(&folder(&two.mine), "shared.md"),
        "one, both\ntwo\nthree\n"
    );

    std::fs::rename(two.mine.join("theirs.md"), two.mine.join("kept.md")).unwrap();
    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );
    assert_eq!(read(&two.mine, "shared.md"), "one, both\ntwo\nthree\n");
    assert_eq!(read(&two.mine, "theirs.md"), "theirs\n");
    assert_eq!(read(&two.mine, "kept.md"), "mine, ignored\n");
}

#[test]
fn resolve_starts_nothing_where_an_ignored_file_is_in_the_way() {
    let two = Two::new(&[("shared.md", SHARED)]);
    write(&two.mine, "mine.md", "mine\n");
    commit(&two.mine, "mine");
    write(&two.theirs, "theirs.md", "theirs\n");
    two.land_theirs("theirs");
    ignored_here(&two.mine, "theirs.md");
    write(&two.mine, "theirs.md", "mine, ignored\n");
    let before = two.head();

    let refused = start_fetched(&two.mine, &mut said);

    assert_eq!(
        refused,
        Settled::Refused(
            "Nothing was started: `theirs.md` is ignored by git here, and the remote's commits \
             write over it. Move or rename it first, then press Resolve again."
                .into()
        )
    );
    assert_eq!(two.head(), before);
    assert_eq!(read(&two.mine, "theirs.md"), "mine, ignored\n");

    std::fs::rename(two.mine.join("theirs.md"), two.mine.join("kept.md")).unwrap();
    assert_eq!(start_fetched(&two.mine, &mut said), Settled::Replayed);
    assert_eq!(read(&two.mine, "theirs.md"), "theirs\n");
}

/// What is committed is asked, not what was looked at: a file staged again while the others are being
/// staged is refused as one that held it from the start.
#[test]
fn a_file_staged_again_while_continue_works_is_asked_as_it_is_committed() {
    use crate::planegit::tests::{BEFORE_THE_ADD, doing_at};
    let two = Two::new(&[("notes.md", "seed\n"), ("shared.md", SHARED)]);
    write(&two.mine, "notes.md", "mine\n");
    write(&two.mine, "shared.md", &SHARED.replace("one", "one, mine"));
    commit(&two.mine, "mine");
    std::fs::remove_file(two.theirs.join("notes.md")).unwrap();
    write(
        &two.theirs,
        "shared.md",
        &SHARED.replace("one", "one, theirs"),
    );
    two.land_theirs("theirs");
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    let folder = folder(&two.mine);
    write(&folder, "notes.md", "settled\n");
    run(&folder, &["add", "--", "notes.md"]);
    write(&folder, "shared.md", "one, both\ntwo\nthree\n");

    let refused = doing_at(
        &BEFORE_THE_ADD,
        |folder| {
            write(folder, "notes.md", "words\npassword: hunter2is\n");
            run(folder, &["add", "--", "notes.md"]);
        },
        || carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
    );

    let Settled::Refused(why) = &refused else {
        panic!("{refused:?}");
    };
    assert!(why.contains("`notes.md`, line 2"), "{why}");
    assert!(!why.contains("hunter2is"), "{why}");
    root_is_as_it_was(&two, &before);
}

/// A file of the tree that git cannot give is not one Continue commits unread.
#[test]
fn a_settled_file_that_cannot_be_read_back_from_git_is_refused_and_nothing_moves() {
    use crate::planegit::tests::{BEFORE_THE_TREE_IS_READ, doing_at};
    let two = conflicting();
    let before = two.head();
    cut(&two.mine, "release").unwrap();
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");

    let refused = doing_at(
        &BEFORE_THE_TREE_IS_READ,
        |folder| {
            let object = run(folder, &["hash-object", "shared.md"]);
            let git_dir = run(
                folder,
                &["rev-parse", "--path-format=absolute", "--git-common-dir"],
            );
            let (dir, name) = object.trim().split_at(2);
            let objects = Path::new(git_dir.trim()).join("objects");
            std::fs::remove_file(objects.join(dir).join(name)).unwrap();
        },
        || carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
    );

    let Settled::Refused(why) = &refused else {
        panic!("{refused:?}");
    };
    assert!(
        why.contains("could not read what is settled for `shared.md`"),
        "{why}"
    );
    root_is_as_it_was(&two, &before);
}

/// The text a tree has under a name git could take for a pattern is that file's.
#[cfg(unix)]
#[test]
fn a_file_whose_name_reads_as_a_pattern_is_read_from_the_tree() {
    let two = Two::new(&[("a.md", "the plain one\n")]);
    let names = [":a.md", ":!a.md", ":(x)a.md"];
    for name in names {
        write(&two.mine, name, name);
    }
    commit(&two.mine, "names");
    for name in names {
        assert_eq!(
            blob_in(&two.mine, "HEAD", name),
            Ok(Some(name.as_bytes().to_vec())),
            "{name}"
        );
    }
}

/// An index purlis writes again is not refused for a line this machine's own commit has: nobody
/// could take it out in the folder.
#[test]
fn a_memory_index_written_again_is_not_refused_for_a_line_already_committed_here() {
    let store = "personas/_shared/memory";
    let (index, x, y) = (
        format!("{store}/MEMORY.md"),
        format!("{store}/x.md"),
        format!("{store}/y.md"),
    );
    let two = Two::new(&[(&index, "# Memory\n\n- [Y](y.md)\n"), (&y, "seed\n")]);
    let line = "- [X](x.md): the login is password: hunter2is\n";
    let found = crate::planegit::found_in(&index, line.as_bytes()).unwrap();
    assert!(!found.is_empty(), "the premise: the scan stops at it");
    write(&two.mine, &x, "a fact\n");
    write(&two.mine, &y, "mine\n");
    write(
        &two.mine,
        &index,
        &format!("# Memory\n\n- [Y again](y.md)\n{line}"),
    );
    commit(&two.mine, "mine");
    std::fs::remove_file(two.theirs.join(&y)).unwrap();
    write(&two.theirs, &index, "# Memory\n\n");
    two.land_theirs("theirs");
    cut(&two.mine, "release").unwrap();
    let folder = folder(&two.mine);
    assert_eq!(conflicts(&two.mine).unwrap().by_hand, vec![y.clone()]);
    let as_cut = read(&folder, &index);
    assert!(as_cut.contains("y.md"), "the premise: {as_cut}");
    run(&folder, &["rm", "-q", "-f", "--", &y]);

    let settled = carry_on(&two.mine, &[], &[], &mut said);

    assert_eq!(settled, Settled::Replayed);
    let written = read(&two.mine, &index);
    assert!(written.contains(line), "{written}");
    assert!(!written.contains("y.md"), "written again: {written}");
}

/// git's untracked cache is built again once Continue has moved the project, so a file made in the
/// second the last one was written is still seen.
#[test]
fn an_unsaved_file_made_in_the_second_the_index_was_written_is_seen_after_continue() {
    let two = conflicting();
    write(&two.mine, "notes/kept.md", "kept\n");
    commit(&two.mine, "notes");
    assert_eq!(cut(&two.mine, "release"), Ok(vec!["shared.md".to_owned()]));
    write(&folder(&two.mine), "shared.md", "one, both\ntwo\nthree\n");
    made_in_the_indexs_second(&two.mine, "notes/unsaved.md", "unsaved\n");

    assert_eq!(
        carry_on(&two.mine, &shown(&["shared.md"]), &[], &mut said),
        Settled::Replayed
    );

    assert_eq!(read(&two.mine, "theirs.md"), "theirs\n");
    let seen = crate::planegit::changed_paths(&two.mine).unwrap();
    assert!(seen.contains(&"notes/unsaved.md".to_owned()), "{seen:?}");
}
