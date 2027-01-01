// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Design §12's Restore cases, one after another** (R-525). `folders_restore`'s, a folder each,
//! comes with that command (M3).

use super::*;
use crate::pieces::{self, Event};

/// A Restore of `id`, cut short after `point`.
fn cut_after(fx: &Fx, id: ulid::Ulid, point: Point) {
    let said = folder_restore_cut(&fx.with(&Standing::Sweeps), WS, &id.to_string(), &|at| {
        at == point
    });
    assert!(said.is_err(), "cut short");
}

fn recovered(fx: &Fx, id: ulid::Ulid) -> Settled {
    recover(&fx.with(&Standing::Sweeps), WS, id).expect("settled")
}

/// `step`, written to the mark of `fix-a`'s removal `id`.
fn stepped(fx: &Fx, id: ulid::Ulid, marked: &Marked, step: Step) {
    let mark = Mark {
        id,
        folder: marked.folder(),
    };
    fx.records().step(&mark, step).unwrap();
}

fn ts() -> String {
    at().to_string()
}

#[test]
fn restore_brings_back_what_it_can_and_says_why_not() {
    a_taken_name();
    a_cut_short_checkout();
    a_full_disk();
    a_set_aside_entry_then_a_chat_s_claim();
    a_stop_after_the_checkout_with_an_ignored_file_since();
    a_folder_there_now();
    before_the_mark_s_removed();
    a_moved_tip();
    a_large_file();
    during_a_deletion();
    a_stop_between_the_branch_and_the_checkout();
    a_detached_line();
    a_branch_it_did_not_make();
    the_upstream_with_the_base();
}

fn a_taken_name() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    assert!(testgit::run(&fx.clone, &["branch", "fix-a", "main"]).ok());
    let said = fx.restore(id).expect_err("taken").in_window();
    assert_eq!(
        said,
        "Cannot restore: a branch named `fix-a` exists now. Rename it, then try again."
    );
    assert!(!fx.place("fix-a").exists());
}

fn a_cut_short_checkout() {
    // The process died in git's own checkout: its record of the folder is there, the folder not.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    cut_after(&fx, id, Point::Readded);
    std::fs::remove_dir_all(fx.place("fix-a")).unwrap();
    fx.restore(id).expect("the next Restore clears it");
    assert!(fx.place("fix-a").join("fix-a.txt").exists());
}

fn a_full_disk() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    fx.volume.set_free(0);
    assert!(matches!(fx.restore(id), Err(RestoreStop::DiskFull { .. })));
    assert!(!fx.place("fix-a").exists());
}

fn a_set_aside_entry_then_a_chat_s_claim() {
    let fx = a_plane();
    let (id, marked) = fx.removed("fix-a", How::Kept, 1);
    let aside = Step::SetAside {
        ts: ts(),
        at: Place {
            at: PlaceRoot::State,
            path: format!("trash/{id}/fix-a"),
        },
        why: SetAsideWhy::ChangedAfterRemoval,
    };
    stepped(&fx, id, &marked, aside);
    assert_eq!(fx.restore(id), Err(RestoreStop::DeleteFirst));
    // The person deletes it.
    stepped(&fx, id, &marked, Step::Deleted { ts: ts(), bytes: 0 });
    fx.restore(id).expect("restored");

    let chat = Who::here(None, Some("5".to_owned()), None).for_chat(Some("five".to_owned()));
    pieces::record(
        &fx.plane,
        WS,
        Event::Claimed,
        REPO,
        "fix-a",
        None,
        &chat,
        at(),
    )
    .expect("logged");
    let held = crate::piececlaim::holder_id(
        &fx.plane,
        &crate::worktree::Located {
            workspace: WS.to_owned(),
            repo: REPO.to_owned(),
            piece: "fix-a".to_owned(),
        },
    );
    assert_eq!(held.as_deref(), Some("five"));
}

fn a_stop_after_the_checkout_with_an_ignored_file_since() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    cut_after(&fx, id, Point::Readded);
    // The fixture's repository is made from no template, so it has no `info`.
    std::fs::create_dir_all(fx.clone.join(".git/info")).unwrap();
    std::fs::write(fx.clone.join(".git/info/exclude"), "built\n").unwrap();
    let built = fx.place("fix-a").join("built");
    std::fs::write(&built, "since\n").unwrap();
    assert_eq!(recovered(&fx, id), Settled::Restored);
    assert_eq!(std::fs::read_to_string(&built).unwrap(), "since\n");
}

fn a_folder_there_now() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    std::fs::create_dir_all(fx.place("fix-a")).unwrap();
    let theirs = fx.place("fix-a").join("theirs.txt");
    std::fs::write(&theirs, "theirs\n").unwrap();
    assert!(matches!(
        fx.restore(id),
        Err(RestoreStop::FolderThere { .. })
    ));
    assert_eq!(std::fs::read_to_string(&theirs).unwrap(), "theirs\n");
}

fn before_the_mark_s_removed() {
    let fx = a_plane();
    let tip = fx.cut("fix-a");
    let marked = fx.marked("fix-a", "fix-a", &tip, BranchFate::Kept);
    let id = ulid::Ulid::from_parts(1_779_999_999_000, 1);
    fx.mark(id, &marked, false);
    fx.line(&marked.removed_line(id, BranchFate::Kept));
    let said = fx.restore(id).expect_err("still removing").in_window();
    assert!(said.starts_with("Cannot restore yet: "), "{said}");
    assert!(fx.place("fix-a").exists());
}

fn a_moved_tip() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    assert!(testgit::run(&fx.clone, &["branch", "-f", "fix-a", "main"]).ok());
    assert_eq!(fx.restore(id).expect("restored").lines(), [TIP_MOVED]);
}

fn a_large_file() {
    let fx = a_plane();
    fx.cut("fix-a");
    let folder = fx.place("fix-a");
    std::fs::write(folder.join(".gitattributes"), "*.bin filter=lfs\n").unwrap();
    std::fs::write(folder.join("big.bin"), "pointer\n").unwrap();
    assert!(testgit::run(&folder, &["add", "."]).ok());
    assert!(testgit::run(&folder, &["commit", "-q", "-m", "big"]).ok());
    let (id, _) = fx.taken("fix-a", How::Kept, 1);
    let restored = fx.restore(id).expect("restored");
    assert_eq!(
        restored.lines(),
        ["Large files are placeholders until you run `git lfs pull` in it."]
    );
    assert_eq!(
        std::fs::read_to_string(folder.join("big.bin")).unwrap(),
        "pointer\n"
    );
}

fn during_a_deletion() {
    // The deletion of its trash entry is under way: neither waits on the other.
    let fx = a_plane();
    let (id, marked) = fx.removed("fix-a", How::Kept, 1);
    stepped(&fx, id, &marked, Step::Deleting { ts: ts() });
    let entry = fx.state.join("trash").join(id.to_string()).join("fix-a");
    std::fs::create_dir_all(&entry).unwrap();
    std::fs::write(entry.join("old.txt"), "old\n").unwrap();
    let mark = Mark {
        id,
        folder: marked.folder(),
    };
    let _deleting = fx
        .records()
        .lock_mark(&mark)
        .unwrap()
        .expect("the child's lock");
    fx.restore(id).expect("restored");
    assert!(entry.join("old.txt").exists(), "the entry is the child's");
    assert!(!fx.place("fix-a").join("old.txt").exists());
}

fn a_stop_between_the_branch_and_the_checkout() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    cut_after(&fx, id, Point::BranchMade);
    fx.restore(id).expect("a retry passes");
    assert!(fx.place("fix-a").exists());
}

fn a_detached_line() {
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::NoBranch, 1);
    cut_after(&fx, id, Point::Readded);
    assert_eq!(recovered(&fx, id), Settled::Restored);
    assert_eq!(fx.listed(), [("fix-a".to_owned(), None)]);
}

fn a_branch_it_did_not_make() {
    // The branch was at the line's commit before the Restore: recovery, finding nothing at the
    // place, keeps it.
    let fx = a_plane();
    let (id, marked) = fx.removed("fix-a", How::Deleted, 1);
    let sha = &marked.last_commit.sha;
    assert!(testgit::run(&fx.clone, &["branch", "fix-a", sha]).ok());
    cut_after(&fx, id, Point::Restoring);
    assert_eq!(recovered(&fx, id), Settled::Stopped);
    assert_eq!(fx.commit_of("refs/heads/fix-a").as_ref(), Some(sha));
}

fn the_upstream_with_the_base() {
    let fx = a_plane();
    fx.cut("fix-a");
    for (key, value) in [
        ("remote.origin.url", "https://forge.invalid/api.git"),
        ("branch.fix-a.remote", "origin"),
        ("branch.fix-a.merge", "refs/heads/fix-a"),
    ] {
        assert!(testgit::run(&fx.clone, &["config", key, value]).ok());
    }
    let (id, _) = fx.taken("fix-a", How::Deleted, 1);
    fx.restore(id).expect("restored");
    for (key, value) in [
        ("branch.fix-a.remote", "origin"),
        ("branch.fix-a.merge", "refs/heads/fix-a"),
    ] {
        let ran = testgit::run(&fx.clone, &["config", "--get", key]);
        assert_eq!(ran.out.trim(), value, "{key}");
    }
    assert_eq!(
        worktree::recorded_base(&fx.clone, "fix-a").as_deref(),
        Some("main")
    );
}
