// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a restored folder gets back** (R2.2, design §3.7 steps 4 and 6-8): its base, what its
//! branch follows, purlis's layer, a new life in the claims log, and its task's record.

use super::*;
use crate::dispatchrecord;
use crate::pieces::{self, Event};
use crate::sweep::restore::{caveat, finish, folder_recut};

/// One of the clone's own settings, every value it holds.
fn setting(fx: &Fx, key: &str) -> Vec<String> {
    testgit::run(&fx.clone, &["config", "--local", "--get-all", key])
        .out
        .lines()
        .map(str::to_owned)
        .collect()
}

/// What a Restore brings back of `fix-a`'s branch: its remote, its merge and its base.
fn kept_of_the_branch(fx: &Fx) -> [Vec<String>; 3] {
    [
        setting(fx, "branch.fix-a.remote"),
        setting(fx, "branch.fix-a.merge"),
        setting(fx, &worktree::base_key("fix-a")),
    ]
}

/// `fix-a`, cut and following `origin`'s branch of its name.
fn a_folder_with_an_upstream(fx: &Fx) {
    fx.cut("fix-a");
    for (key, value) in [
        ("remote.origin.url", "https://forge.invalid/api.git"),
        ("branch.fix-a.remote", "origin"),
        ("branch.fix-a.merge", "refs/heads/fix-a"),
    ] {
        assert!(testgit::run(&fx.clone, &["config", key, value]).ok());
    }
}

/// Every line of the workspace's piece logs, as written.
fn log_of(fx: &Fx) -> Vec<String> {
    pieces::events(&fx.plane, WS)
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// A chat, by its stable id and its number.
fn chat(id: &str, number: &str) -> Who {
    Who::here(None, Some(number.to_owned()), None).for_chat(Some(id.to_owned()))
}

/// The chat whose claim holds `fix-a`.
fn holder(fx: &Fx) -> Option<String> {
    crate::piececlaim::holder_id(
        &fx.plane,
        &crate::worktree::Located {
            workspace: WS.to_owned(),
            repo: REPO.to_owned(),
            piece: "fix-a".to_owned(),
        },
    )
}

/// `event` on `fix-a`, logged as `who` at the run's time.
fn logged(fx: &Fx, event: Event, who: &Who) {
    pieces::record(&fx.plane, WS, event, REPO, "fix-a", None, who, at()).expect("logged");
}

#[test]
fn a_restored_folder_gets_its_base_upstream_and_layer_back() {
    // R-178: for a branch that was deleted, whose settings git dropped with it, and one kept.
    for how in [How::Deleted, How::Kept] {
        let fx = a_plane();
        // A project with a layer to carry: a persona's agent.
        let agent = fx.plane.join(".claude/agents/devops.md");
        std::fs::create_dir_all(agent.parent().unwrap()).unwrap();
        std::fs::write(&agent, "---\nname: devops\ndescription: d\n---\nx\n").unwrap();
        a_folder_with_an_upstream(&fx);
        let linked = fx.place("fix-a").join(".claude/agents/devops.md");
        assert!(linked.symlink_metadata().is_ok(), "the cut has its layer");
        let before = kept_of_the_branch(&fx);
        assert_eq!(
            before,
            [
                vec!["origin".to_owned()],
                vec!["refs/heads/fix-a".to_owned()],
                vec!["main".to_owned()]
            ]
        );
        let (id, _) = fx.taken("fix-a", how, 1);
        if how == How::Deleted {
            assert!(kept_of_the_branch(&fx).iter().all(Vec::is_empty), "dropped");
        }

        fx.restore(id).expect("restored");

        assert_eq!(kept_of_the_branch(&fx), before, "{how:?}");
        assert!(linked.symlink_metadata().is_ok(), "{how:?}: its layer");

        // Finishing it again changes nothing.
        let config = std::fs::read(fx.clone.join(".git/config")).unwrap();
        let log = log_of(&fx);
        let with = Standing::Sweeps;
        let line = super::super::line_of(&fx.with(&with), &fx.state, WS, id).unwrap();
        finish(&fx.with(&with), &line).expect("finished again");
        assert_eq!(std::fs::read(fx.clone.join(".git/config")).unwrap(), config);
        assert_eq!(log_of(&fx), log, "{how:?}: no second claim");
        assert!(linked.symlink_metadata().is_ok());
    }
}

#[test]
fn a_restored_branch_keeps_the_base_and_upstream_set_since() {
    // R-178: what the person set on the kept branch after the removal is theirs.
    let fx = a_plane();
    a_folder_with_an_upstream(&fx);
    let (id, _) = fx.taken("fix-a", How::Kept, 1);
    assert!(
        testgit::run(
            &fx.clone,
            &["config", "branch.fix-a.merge", "refs/heads/theirs"]
        )
        .ok()
    );
    let base = worktree::base_key("fix-a");
    assert!(testgit::run(&fx.clone, &["config", &base, "release"]).ok());

    fx.restore(id).expect("restored");

    assert_eq!(
        kept_of_the_branch(&fx),
        [
            vec!["origin".to_owned()],
            vec!["refs/heads/theirs".to_owned()],
            vec!["release".to_owned()]
        ]
    );
}

#[test]
fn an_upstream_is_written_back_as_a_pair_or_not_at_all() {
    // A remote and a merge that were never set together are a mix nobody chose.
    const REMOTE: &str = "branch.fix-a.remote";
    const MERGE: &str = "branch.fix-a.merge";
    const OURS: &str = "refs/heads/fix-a";
    const THEIRS: &str = "refs/heads/theirs";
    for (key, since, remote, merge) in [
        // Another remote, with no merge: no old merge beside it. And the other way about.
        (REMOTE, "fork", Some("fork"), None),
        (MERGE, THEIRS, None, Some(THEIRS)),
        // One of ours: the Restore stopped between the two writes.
        (REMOTE, "origin", Some("origin"), Some(OURS)),
        (MERGE, OURS, Some("origin"), Some(OURS)),
    ] {
        let fx = a_plane();
        a_folder_with_an_upstream(&fx);
        let (id, _) = fx.taken("fix-a", How::Deleted, 1);
        assert!(testgit::run(&fx.clone, &["config", key, since]).ok());

        fx.restore(id).expect("restored");

        let [has_remote, has_merge, _] = kept_of_the_branch(&fx);
        let one = |value: Option<&str>| value.map(str::to_owned).into_iter().collect::<Vec<_>>();
        assert_eq!(
            (has_remote, has_merge),
            (one(remote), one(merge)),
            "{key} {since}"
        );
    }
}

#[test]
fn a_kept_branch_gets_back_nothing_the_person_took_away() {
    // git kept the kept branch's settings, so one that is missing was taken away since: for a
    // Restore, and for the recovery of one cut short.
    for recovers in [false, true] {
        let fx = a_plane();
        a_folder_with_an_upstream(&fx);
        let (id, _) = fx.taken("fix-a", How::Kept, 1);
        let base = worktree::base_key("fix-a");
        for key in ["branch.fix-a.remote", "branch.fix-a.merge", base.as_str()] {
            assert!(testgit::run(&fx.clone, &["config", "--unset-all", key]).ok());
        }
        if recovers {
            let with = Standing::Sweeps;
            let cut = folder_restore_cut(&fx.with(&with), WS, &id.to_string(), &|at| {
                at == Point::Readded
            });
            assert!(cut.is_err(), "cut short");
            let settled = recover(&fx.with(&with), WS, id).expect("settled");
            assert_eq!(settled, Settled::Restored);
        } else {
            fx.restore(id).expect("restored");
        }
        assert!(fx.place("fix-a").exists());
        let has = kept_of_the_branch(&fx);
        assert!(
            has.iter().all(Vec::is_empty),
            "recovers: {recovers}: {has:?}"
        );
    }
}

#[test]
fn a_mark_keeps_no_upstream_that_is_an_address() {
    // An address in a remote's place may hold a password: no record takes it.
    let fx = a_plane();
    fx.cut("fix-a");
    let key = "branch.fix-a.remote";
    assert!(testgit::run(&fx.clone, &["config", key, "https://u:p@forge.invalid/a"]).ok());
    // Nor the merge beside it: alone, git would read it as a branch of `origin`.
    let merge = ["config", "branch.fix-a.merge", "refs/heads/fix-a"];
    assert!(testgit::run(&fx.clone, &merge).ok());
    assert_eq!(
        worktree::upstream::recorded(&fx.clone, "fix-a"),
        Default::default()
    );
}

#[test]
fn a_restored_folder_starts_a_new_life_in_the_claims_log() {
    // R-179.
    let fx = a_plane();
    fx.cut("fix-a");
    let three = chat("chat-three", "3");
    logged(&fx, Event::Claimed, &three);
    logged(&fx, Event::Done, &chat("chat-four", "4"));
    assert_eq!(holder(&fx).as_deref(), Some("chat-three"));
    let task = a_finished_task(&fx);
    let (id, _) = fx.taken("fix-a", How::Kept, 1);
    logged(&fx, Event::Removed, &Who::here(None, None, None));
    assert_eq!(holder(&fx), None, "gone, its claim is let go as today");
    let key = (REPO.to_owned(), "fix-a".to_owned());
    assert!(
        pieces::declarations(&fx.plane, WS).contains_key(&key),
        "with no later claim the log reads as today"
    );
    // A folder back at the place by another way, with no claim since: chat 3 still holds it.
    std::fs::create_dir_all(fx.place("fix-a")).unwrap();
    assert_eq!(holder(&fx).as_deref(), Some("chat-three"));
    std::fs::remove_dir(fx.place("fix-a")).unwrap();
    let said = |event: &str| {
        pieces::events(&fx.plane, WS)
            .iter()
            .filter(|e| e["event"] == event)
            .count()
    };
    let dones = said("done");
    let claims = said("claimed");

    fx.restore(id).expect("restored");

    assert_eq!(holder(&fx), None, "the window's, not chat 3's");
    assert_eq!(said("claimed"), claims + 1);
    assert_eq!(said("done"), dones, "no done is written");
    assert!(
        !pieces::declarations(&fx.plane, WS).contains_key(&key),
        "what was declared before the removal is the old life's"
    );
    let claim = &pieces::claims(&fx.plane, WS)[&key];
    assert!(claim.get("chat").is_none(), "{claim}");
    // The task whose folder it was no longer says its folder went.
    let record = dispatchrecord::read(&fx.plane, &task).expect("the record");
    let tree = record.place.worktree.expect("its folder");
    assert_eq!(tree.removed, None);

    // A chat takes the restored folder's claim, as it takes any.
    logged(&fx, Event::Claimed, &chat("chat-five", "5"));
    assert_eq!(holder(&fx).as_deref(), Some("chat-five"));
}

#[test]
fn a_new_folder_for_one_deleted_by_hand_is_no_earlier_chat_s() {
    // Nothing logged that the folder went, so the lines of its old life are still the last.
    let fx = a_plane();
    fx.cut("fix-a");
    let three = chat("chat-three", "3");
    // By a clock ahead of this run's: the lines are read in the order of their times.
    let ahead = at() + jiff::SignedDuration::from_secs(5);
    for event in [Event::Claimed, Event::Done, Event::Claimed] {
        pieces::record(&fx.plane, WS, event, REPO, "fix-a", None, &three, ahead).expect("logged");
    }
    std::fs::remove_dir_all(fx.place("fix-a")).unwrap();
    assert_eq!(holder(&fx).as_deref(), Some("chat-three"));

    folder_recut(&fx.with(&Standing::Sweeps), WS, REPO, "fix-a").expect("re-cut");

    assert_eq!(holder(&fx), None, "not chat 3's");
    let key = (REPO.to_owned(), "fix-a".to_owned());
    assert!(!pieces::declarations(&fx.plane, WS).contains_key(&key));
    let claim = &pieces::claims(&fx.plane, WS)[&key];
    assert!(claim.get("chat").is_none(), "{claim}");
}

/// A task that ended with its folder `fix-a` taken away: its record's id.
fn a_finished_task(fx: &Fx) -> String {
    let record = dispatchrecord::open(
        &fx.plane,
        dispatchrecord::Opening {
            mode: dispatchrecord::Mode::Task,
            asker: Default::default(),
            persona: None,
            worker: Default::default(),
            task: Some("fix a".to_owned()),
            place: dispatchrecord::Place {
                workspace: Some(WS.to_owned()),
                folder: None,
                worktree: Some(dispatchrecord::Worktree {
                    repo: REPO.to_owned(),
                    piece: "fix-a".to_owned(),
                    branch: Some("fix-a".to_owned()),
                    there_before: false,
                    removed: None,
                    kept: Vec::new(),
                    rest: Default::default(),
                }),
                rest: Default::default(),
            },
            brief: "b".to_owned(),
            report_owed: false,
        },
        at(),
    )
    .expect("a record");
    dispatchrecord::close(&fx.plane, &record.id, Default::default(), at()).expect("ended");
    assert!(
        dispatchrecord::worktree_removed(&fx.plane, &record.id, dispatchrecord::Removed::Discarded)
            .unwrap()
    );
    record.id
}

#[test]
fn a_restored_lfs_folder_keeps_its_pointers_and_says_so() {
    // R-177. The filter stands in for git-lfs's: it fetches unless it is told to skip.
    const SMUDGE: &str = "filter.lfs.smudge=sh -c '[ \"$GIT_LFS_SKIP_SMUDGE\" = 1 ] && exec cat; \
                          cat >/dev/null; echo fetched'";
    const SAYS: &str = "Large files are placeholders until you run `git lfs pull` in it.";
    for large in [true, false] {
        let fx = a_plane();
        fx.cut("fix-a");
        let folder = fx.place("fix-a");
        if large {
            std::fs::write(folder.join(".gitattributes"), "*.bin filter=lfs\n").unwrap();
        }
        std::fs::write(folder.join("big.bin"), POINTER).unwrap();
        assert!(testgit::run(&folder, &["add", "."]).ok());
        assert!(testgit::run(&folder, &["commit", "-q", "-m", "big"]).ok());
        let (id, _) = fx.taken("fix-a", How::Deleted, 1);

        let isolation = git::Isolated::default().with_config(SMUDGE);
        let restored = git::isolated(&isolation, || fx.restore(id)).expect("restored");

        assert_eq!(
            std::fs::read_to_string(folder.join("big.bin")).unwrap(),
            POINTER,
            "still the pointer"
        );
        let want: &[&str] = if large { &[SAYS] } else { &[] };
        assert_eq!(restored.lines(), want);
        assert_eq!(
            restored.said().iter().any(|line| line == SAYS),
            large,
            "{:?}",
            restored.said()
        );
    }
}

#[test]
fn plane_format_states_the_claim_log_new_life_rule() {
    // R-595.
    let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/plane-format.md");
    let text = std::fs::read_to_string(doc).expect("docs/plane-format.md is readable");
    let flat = text.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(flat.contains(
        "a `removed` line followed by a `claimed` line for the same folder starts a new life"
    ));
    assert!(
        !flat.contains("- a `removed` line releases the holder only while the folder is gone;"),
        "the sentence it replaces"
    );
}

#[test]
fn a_restore_s_outcome_says_what_came_back_and_what_did_not() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    let restored = fx.restore(id).expect("restored");
    assert_eq!(
        restored.said(),
        [
            "“fix-a” restored.",
            "Build outputs are not restored, so the first build is a full one."
        ]
    );
}

#[test]
fn restore_s_caveat_says_what_comes_back() {
    // R-181.
    assert_eq!(
        caveat(&RemovedWhy::YouRemoved),
        "Brings the folder back from git, and its branch if it was deleted. Build outputs are not \
         restored, so the first build is a full one."
    );
    assert_eq!(
        caveat(&RemovedWhy::YouDiscarded),
        "Brings back its commits. The files you discarded are not restored."
    );
}

#[test]
fn a_restore_clears_its_own_folder_s_stale_registration_and_no_other() {
    // A folder deleted by hand leaves git listing it: this folder's entry goes, the other stays.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    let shown = fx.place("fix-a").display().to_string();
    assert!(testgit::run(&fx.clone, &["worktree", "add", "-q", &shown, "fix-a"]).ok());
    std::fs::remove_dir_all(fx.place("fix-a")).unwrap();
    fx.cut("other");
    std::fs::remove_dir_all(fx.place("other")).unwrap();

    fx.restore(id).expect("restored");

    let mut listed = fx.listed();
    listed.sort();
    assert_eq!(
        listed,
        [
            ("fix-a".to_owned(), Some("fix-a".to_owned())),
            ("other".to_owned(), Some("other".to_owned()))
        ]
    );
    assert!(fx.place("fix-a").join("fix-a.txt").exists());
}
