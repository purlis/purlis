// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use super::*;
use crate::dispatchplace::OpenChats;
use crate::finished::Forges;
use crate::finished::NotFinished;
use crate::forklock::counting;
use crate::pieces::Who;
use crate::sweep::{Asked, Asker, BranchPolicy, Counting, Limits, Mode, Scope, Trigger};
use crate::testgit;
use crate::worktree::git::Isolated;

/// The run's time: a fixed one, never the clock's.
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_780_000_000).unwrap()
}

/// Where the judges are: how many run now, the most at once, how many began, and a count
/// that moves each time a batch is let go.
#[derive(Default)]
struct Judges {
    running: usize,
    most: usize,
    began: usize,
    let_go: usize,
}

#[test]
fn reading_runs_at_most_eight_judges_at_once_with_the_tip_before_the_judge() {
    let folders: Vec<usize> = (0..30).collect();
    let width = Limits::default().readers;
    let expected = std::thread::available_parallelism()
        .map_or(1, std::num::NonZeroUsize::get)
        .min(width);
    let judges = Mutex::new(Judges::default());
    let order = Mutex::new(Vec::new());
    let note = |what: String| order.lock().unwrap().push(what);

    let read = each_folder(
        &folders,
        width,
        |n| {
            note(format!("tip {n}"));
            Some(format!("tip-{n}"))
        },
        |n, tip| {
            note(format!("judge {n}"));
            assert_eq!(tip.as_deref(), Some(format!("tip-{n}").as_str()));
            // Each judge waits until as many as may run at once are in, or every folder has
            // begun: so the most at once is the limiter's width, and never more.
            // A bounded wait, read by turns and no clock: a regression fails, never hangs.
            let mut at = judges.lock().unwrap();
            at.running += 1;
            at.began += 1;
            at.most = at.most.max(at.running);
            let batch = at.let_go;
            if at.running == expected || at.began == folders.len() {
                at.let_go += 1;
            } else {
                let mut turns = 0usize;
                while at.let_go == batch {
                    drop(at);
                    std::thread::yield_now();
                    turns += 1;
                    assert!(
                        turns < 50_000_000,
                        "the judges never came together: fewer run at once than {expected}"
                    );
                    at = judges.lock().unwrap();
                }
            }
            at.running -= 1;
            *n
        },
    );

    assert_eq!(
        read, folders,
        "each folder's judgement, in the folders' order"
    );
    let most = judges.lock().unwrap().most;
    assert_eq!(
        most, expected,
        "the most judges at once is min({width}, the available parallelism)"
    );
    let order = order.into_inner().unwrap();
    for n in &folders {
        let tip = order.iter().position(|e| *e == format!("tip {n}"));
        let judge = order.iter().position(|e| *e == format!("judge {n}"));
        assert!(
            tip.is_some() && tip < judge,
            "folder {n}'s tip is read before its judge"
        );
    }
}

/// A plane with workspace `alpha` holding clones `api` and `site`, each one commit in, and
/// `folders` plain folders cut in each.
fn a_plane_of_two_repos(folders: usize) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    for repo in ["api", "site"] {
        let clone = plane.join("workspaces/alpha").join(repo);
        std::fs::create_dir_all(&clone).unwrap();
        for args in [
            &["init", "-q", "-b", "main", "."][..],
            &["config", "user.name", "Tester"],
            &["config", "user.email", "t@e.invalid"],
            &["config", "commit.gpgsign", "false"],
        ] {
            assert!(testgit::run(&clone, args).ok());
        }
        std::fs::write(clone.join("README.md"), "one\n").unwrap();
        assert!(testgit::run(&clone, &["add", "README.md"]).ok());
        assert!(testgit::run(&clone, &["commit", "-q", "-m", "one"]).ok());
        for n in 0..folders {
            let code = crate::piececmd::add(
                &plane,
                "alpha",
                repo,
                &format!("lane-{n}"),
                None,
                Some(crate::piececmd::HEAD),
                None,
                None,
                &Who::here(None, None, None),
                jiff::Timestamp::from_second(1_764_000_000).unwrap(),
                &mut |_| {},
            );
            assert_eq!(code, 0);
        }
    }
    (dir, plane)
}

/// A broker that runs each folder's reading as the real one does, recording which folder and
/// isolation it was asked for and how many processes started inside it.
struct Recording<'a> {
    asked_isolation: &'a Isolated,
    calls: Mutex<Vec<(Folder, bool, usize)>>,
}

impl Broker for Recording<'_> {
    fn in_folder(
        &self,
        plane: &Path,
        folder: &Folder,
        isolation: &Isolated,
        read: &mut dyn FnMut(),
    ) -> Result<(), String> {
        let scope = counting::carried();
        let before = scope.snapshot();
        let ran = Checked.in_folder(plane, folder, isolation, read);
        let inside = scope.snapshot().since(&before).started;
        self.calls.lock().unwrap().push((
            folder.clone(),
            std::ptr::eq(isolation, self.asked_isolation),
            inside,
        ));
        ran
    }
}

#[test]
fn every_git_call_of_a_run_passes_through_the_checked_folder() {
    let (_dir, plane) = a_plane_of_two_repos(3);
    let who = Who::here(None, None, None);
    let isolation = Isolated::default();
    // One folder at a time: each broker call's count is then its own, not its neighbours'.
    let limits = Limits {
        readers: 1,
        ..Limits::default()
    };
    let records = Counting::default();
    let asked = Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::Propose,
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records: &records,
        limits: &limits,
        trigger: Trigger::ProjectOpened,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    };
    let broker = Recording {
        asked_isolation: &isolation,
        calls: Mutex::new(Vec::new()),
    };

    let (swept, tally) =
        counting::counted(|| run_through(&plane, &asked, at(), &mut |_| {}, &mut |_| {}, &broker));

    assert_eq!(swept.proposed.len(), 6, "{:?}", swept.kept);
    let mut calls = broker.calls.into_inner().unwrap();
    calls.sort_by(|a, b| a.0.cmp(&b.0));
    let folders: Vec<String> = calls
        .iter()
        .map(|(f, _, _)| format!("{}/{}", f.repo, f.piece))
        .collect();
    let mut each: Vec<String> = ["api", "site"]
        .iter()
        .flat_map(|repo| (0..3).map(move |n| format!("{repo}/lane-{n}")))
        .collect();
    each.sort();
    let mut once = folders.clone();
    once.dedup();
    assert_eq!(once, each, "every folder is read through the broker");
    assert!(
        calls.iter().all(|(_, same, _)| *same),
        "every folder runs with asked.isolation"
    );
    let lists = tally
        .programs
        .iter()
        .filter(|p| p.contains("worktree list"))
        .count();
    assert_eq!(lists, 2, "each repo's listing, the clone's own");
    let inside: usize = calls.iter().map(|(_, _, n)| n).sum();
    assert!(
        inside > 0,
        "the positive control: the folders' git runs inside"
    );
    // What listing the repos costs on its own: `worktree list` and the clone's checks.
    let (_, listing) = counting::counted(|| crate::finished::folders(&plane, "alpha"));
    assert!(listing.started >= lists);
    assert_eq!(
        tally.started,
        listing.started + inside,
        "no git call of the run bypasses the checked folder but each repo's listing:\n{:#?}",
        tally.programs
    );
}

/// A broker that refuses one folder and runs every other as the real one does.
struct Refusing {
    refused: Folder,
}

impl Broker for Refusing {
    fn in_folder(
        &self,
        plane: &Path,
        folder: &Folder,
        isolation: &Isolated,
        read: &mut dyn FnMut(),
    ) -> Result<(), String> {
        if *folder == self.refused {
            return Err("its git record names another folder".to_owned());
        }
        Checked.in_folder(plane, folder, isolation, read)
    }
}

#[test]
fn a_folder_the_broker_refuses_keeps_its_workspace_s_folders() {
    let (_dir, plane) = a_plane_of_two_repos(2);
    // A folder gone by hand, git's record left, its branch on its base: nothing links into it.
    let code = crate::piececmd::add(
        &plane,
        "alpha",
        "api",
        "left",
        None,
        Some(crate::piececmd::HEAD),
        None,
        None,
        &Who::here(None, None, None),
        jiff::Timestamp::from_second(1_764_000_000).unwrap(),
        &mut |_| {},
    );
    assert_eq!(code, 0);
    std::fs::remove_dir_all(plane.join("workspaces/alpha/.worktrees/api/left")).unwrap();
    let folder = |repo: &str, piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    };
    let who = Who::here(None, None, None);
    let isolation = Isolated::default();
    let limits = Limits::default();
    let records = Counting::default();
    let asked = Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::Prune {
            dry_run: true,
            keep_branches: false,
            repo: None,
        },
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records: &records,
        limits: &limits,
        trigger: Trigger::Prune,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    };
    let broker = Refusing {
        refused: folder("site", "lane-0"),
    };

    let swept = run_through(&plane, &asked, at(), &mut |_| {}, &mut |_| {}, &broker);

    assert_eq!(
        swept
            .proposed
            .iter()
            .map(|(f, _)| f.clone())
            .collect::<Vec<_>>(),
        [folder("api", "left")],
        "a gone folder links into nothing, so it may still go: {:?}",
        swept.kept
    );
    let mut kept = swept.kept.clone();
    kept.sort_by(|a, b| a.0.cmp(&b.0));
    let unread = |why: &str| crate::sweep::Kept::Not(NotFinished::Unread(why.to_owned()));
    let links = crate::finished::unread_links(&["site · lane-0".to_owned()]);
    assert_eq!(
        kept,
        [
            (folder("api", "lane-0"), unread(&links)),
            (folder("api", "lane-1"), unread(&links)),
            (
                folder("site", "lane-0"),
                unread("its git record names another folder")
            ),
            (folder("site", "lane-1"), unread(&links)),
        ],
        "the refused folder says why, and every other finished folder still there is kept: \
         the refused one may link into it"
    );
}

/// A broker that refuses only the first call for one folder (the read of its tip) and runs
/// every other call as the real one does.
struct TipUnread {
    folder: Folder,
    asked: Mutex<usize>,
}

impl Broker for TipUnread {
    fn in_folder(
        &self,
        plane: &Path,
        folder: &Folder,
        isolation: &Isolated,
        read: &mut dyn FnMut(),
    ) -> Result<(), String> {
        if *folder == self.folder {
            let mut asked = self.asked.lock().unwrap();
            *asked += 1;
            if *asked == 1 {
                return Err("its tip could not be read".to_owned());
            }
        }
        Checked.in_folder(plane, folder, isolation, read)
    }
}

#[test]
fn a_folder_whose_tip_could_not_be_read_is_kept_whole() {
    // A branch is deleted only at the tip read before its judge: with none, neither the folder
    // nor its branch goes, so nothing leaves the folder behind without the branch it holds.
    let (_dir, plane) = a_plane_of_two_repos(1);
    let folder = |repo: &str, piece: &str| Folder {
        ws: "alpha".to_owned(),
        repo: repo.to_owned(),
        piece: piece.to_owned(),
    };
    let who = Who::here(None, None, None);
    let isolation = Isolated::default();
    let limits = Limits::default();
    let records = Counting::default();
    let asked = Asked {
        scope: Scope::Every {
            ws: vec!["alpha".to_owned()],
        },
        mode: Mode::Propose,
        branches: BranchPolicy::DeleteReached,
        open: &OpenChats::nobody,
        asker: Asker {
            who: &who,
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        who: &who,
        isolation: &isolation,
        forge: Forges::none(),
        records: &records,
        limits: &limits,
        trigger: Trigger::You,
        sizes: None,
        mounts: None,
        agreed: None,
        trash: None,
    };
    let broker = TipUnread {
        folder: folder("api", "lane-0"),
        asked: Mutex::new(0),
    };

    let swept = run_through(&plane, &asked, at(), &mut |_| {}, &mut |_| {}, &broker);

    let proposed: Vec<Folder> = swept.proposed.iter().map(|(f, _)| f.clone()).collect();
    assert_eq!(proposed, [folder("site", "lane-0")], "{:?}", swept.kept);
    assert_eq!(
        swept.kept,
        [(
            folder("api", "lane-0"),
            crate::sweep::Kept::Not(NotFinished::Unread(
                "the commit its branch is at could not be read".to_owned()
            ))
        )]
    );
}

#[test]
fn a_run_settles_its_marks_before_reading_only_where_it_removes() {
    use crate::sweep::Judge;
    let who = Who::here(None, None, None);
    let isolation = Isolated::default();
    let limits = Limits::default();
    let records = Counting::default();
    let settles = |mode: Mode| {
        settles_owned(&Asked {
            scope: Scope::Every {
                ws: vec!["alpha".to_owned()],
            },
            mode,
            branches: BranchPolicy::KeepAll,
            open: &OpenChats::nobody,
            asker: Asker {
                who: &who,
                live: Some(&[]),
                brokered: true,
                stands_in: None,
            },
            who: &who,
            isolation: &isolation,
            forge: Forges::none(),
            records: &records,
            limits: &limits,
            trigger: Trigger::Timer,
            sizes: None,
            mounts: None,
            agreed: None,
            trash: None,
        })
    };
    // The sweeper rolls the trash's marks forward itself only where the run does not, so a
    // failure is counted once a run (R-119).
    assert!(settles(Mode::Auto));
    assert!(settles(Mode::You {
        judge: Judge::Finished
    }));
    assert!(settles(Mode::Prune {
        dry_run: false,
        keep_branches: true,
        repo: None,
    }));
    assert!(!settles(Mode::Propose));
    assert!(!settles(Mode::Prune {
        dry_run: true,
        keep_branches: true,
        repo: None,
    }));
    assert!(!settles(Mode::You {
        judge: Judge::AllButCommits
    }));
}
