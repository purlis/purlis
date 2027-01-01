// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Restore folder** (R2.1, design §3.7 steps 1-5), on real git, in the crate so each test
//! reads the git runner's own count of processes ([`crate::worktree::git::tally`]): a forged
//! line starts none. A removal is laid down here as the removal path leaves it (its mark
//! `removed`, its Removed line, its folder gone, its branch kept or behind its hidden ref), so
//! each case is exactly the one it names. Every test here is named for the sweep, so the no-sleep
//! lint reads it (R-606).

use std::path::{Path, PathBuf};

use super::{
    Point, RecordLine, RestoreStep, RestoreStop, Restored, Restoring, Settled, TIP_MOVED,
    folder_restore, folder_restore_cut, recover,
};
use crate::measure::FixedVolume;
use crate::pieces::Who;
use crate::reposmodel::{RowKind, row_id};
use crate::sweep::intent::StateRecords;
use crate::sweep::removed::{Removed, hidden_ref};
use crate::sweep::sweeper::Standing;
use crate::sweep::{
    BranchFate, FailWhy, Folder, LastCommit, Limits, Mark, Marked, Place, PlaceRoot, Records,
    RemovedLine, RemovedWhy, SetAsideWhy, Step, Trigger, Writer,
};
use crate::testgit;
use crate::worktree::{self, git};

/// The workspace and repo every test here restores in.
const WS: &str = "alpha";
const REPO: &str = "api";

/// The run's time: a fixed one, never the clock's.
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_780_000_000).unwrap()
}

/// A project with workspace `alpha` holding a clone `api` on `main`, one commit in, and its
/// app state made.
struct Fx {
    _dir: tempfile::TempDir,
    plane: PathBuf,
    clone: PathBuf,
    state: PathBuf,
    limits: Limits,
    volume: FixedVolume,
}

fn a_plane() -> Fx {
    let dir = tempfile::tempdir().unwrap();
    let plane = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(plane.join("charter.toml"), "schema = 1\n").unwrap();
    let clone = plane.join("workspaces/alpha/api");
    std::fs::create_dir_all(&clone).unwrap();
    for args in [
        &["init", "-q", "-b", "main", "."][..],
        &["config", "user.name", "Tester"],
        &["config", "user.email", "t@e.invalid"],
    ] {
        assert!(testgit::run(&clone, args).ok());
    }
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    assert!(testgit::run(&clone, &["add", "README.md"]).ok());
    assert!(testgit::run(&clone, &["commit", "-q", "-m", "one"]).ok());
    let state = crate::appstate::made(&plane).expect("the app state");
    Fx {
        _dir: dir,
        plane,
        clone,
        state,
        limits: Limits::default(),
        volume: FixedVolume::new(u64::MAX / 2, u64::MAX / 2),
    }
}

impl Fx {
    /// What a Restore is run with: this app sweeps.
    fn with<'a>(&'a self, standing: &'a Standing) -> Restoring<'a> {
        Restoring {
            plane: &self.plane,
            standing,
            volume: &self.volume,
            now: at(),
            limits: &self.limits,
        }
    }

    fn restore(&self, id: ulid::Ulid) -> Result<Restored, RestoreStop> {
        folder_restore(&self.with(&Standing::Sweeps), WS, &id.to_string())
    }

    fn records(&self) -> StateRecords {
        StateRecords::at(&self.state)
    }

    /// The folder `piece`'s place.
    fn place(&self, piece: &str) -> PathBuf {
        self.plane
            .join("workspaces/alpha/.worktrees/api")
            .join(piece)
    }

    /// A folder `piece` on a new branch of its name, cut as the terminal cuts one, with one
    /// commit of its own: its tip.
    fn cut(&self, piece: &str) -> String {
        let code = crate::piececmd::add(
            &self.plane,
            WS,
            REPO,
            piece,
            None,
            Some(crate::piececmd::HEAD),
            None,
            None,
            &Who::here(None, None, None),
            at(),
            &mut |_| {},
        );
        assert_eq!(code, 0, "{piece} was not cut");
        let folder = self.place(piece);
        std::fs::write(folder.join(format!("{piece}.txt")), "work\n").unwrap();
        assert!(testgit::run(&folder, &["add", "."]).ok());
        assert!(testgit::run(&folder, &["commit", "-q", "-m", "work"]).ok());
        self.commit_of(piece).unwrap()
    }

    /// What `name` is at in the clone, where it names a commit.
    fn commit_of(&self, name: &str) -> Option<String> {
        let ran = testgit::run(&self.clone, &["rev-parse", "--verify", "--quiet", name]);
        ran.ok().then(|| ran.out.trim().to_owned())
    }

    /// Every local branch of the clone.
    fn branches(&self) -> Vec<String> {
        let ran = testgit::run(
            &self.clone,
            &["for-each-ref", "--format=%(refname:short)", "refs/heads"],
        );
        ran.out.lines().map(str::to_owned).collect()
    }

    /// The folders git lists under the workspace, each with its branch.
    fn listed(&self) -> Vec<(String, Option<String>)> {
        worktree::list(&self.plane, WS, REPO)
            .unwrap()
            .into_iter()
            .map(|p| (p.piece, p.branch))
            .collect()
    }

    /// **`piece`, removed as the removal path leaves it**: its mark `marked` then `removed`, its
    /// folder gone from git, its branch kept or deleted behind its hidden ref, or on no branch,
    /// and its Removed line written. The mark's id, and its `marked` line.
    fn removed(&self, piece: &str, how: How, n: u128) -> (ulid::Ulid, Marked) {
        let tip = self.cut(piece);
        let folder = self.place(piece);
        let branch = match how {
            How::NoBranch => {
                assert!(testgit::run(&folder, &["checkout", "-q", "--detach"]).ok());
                assert!(testgit::run(&self.clone, &["branch", "-D", piece]).ok());
                String::new()
            }
            How::Kept | How::Deleted => piece.to_owned(),
        };
        let id = ulid::Ulid::from_parts(u64::try_from(at().as_millisecond()).unwrap() - 1000, n);
        let marked = self.marked(piece, &branch, &tip, how.fate());
        self.mark(id, &marked, true);
        let shown = folder.display().to_string();
        assert!(testgit::run(&self.clone, &["worktree", "remove", "--force", &shown]).ok());
        if how != How::Kept {
            assert!(testgit::run(&self.clone, &["update-ref", &hidden_ref(id), &tip]).ok());
        }
        if how == How::Deleted {
            assert!(testgit::run(&self.clone, &["branch", "-D", piece]).ok());
        }
        self.line(&marked.removed_line(id, how.fate()));
        (id, marked)
    }

    /// The `marked` of `piece` on `branch` at `tip`.
    fn marked(&self, piece: &str, branch: &str, tip: &str, fate: BranchFate) -> Marked {
        Marked {
            ts: at().to_string(),
            ws: WS.to_owned(),
            repo: REPO.to_owned(),
            piece: piece.to_owned(),
            branch: branch.to_owned(),
            judged_tip: tip.to_owned(),
            base: if branch.is_empty() {
                String::new()
            } else {
                "main".to_owned()
            },
            fate,
            last_commit: LastCommit {
                sha: tip.to_owned(),
                subject: "work".to_owned(),
                at: at().to_string(),
            },
            checkout_bytes: 1000,
            why: RemovedWhy::YouRemoved,
            trigger: Trigger::You,
            title: None,
            by: "you".to_owned(),
            writer: Writer {
                pid: std::process::id(),
            },
        }
    }

    /// Mark `id` of `marked`'s folder: its `marked`, and its `removed` where `removed`.
    fn mark(&self, id: ulid::Ulid, marked: &Marked, removed: bool) -> Mark {
        let mark = Mark {
            id,
            folder: marked.folder(),
        };
        let records = self.records();
        records
            .step(&mark, Step::Marked(Box::new(marked.clone())))
            .unwrap();
        if removed {
            records
                .step(
                    &mark,
                    Step::Removed {
                        ts: at().to_string(),
                    },
                )
                .unwrap();
        }
        mark
    }

    /// `line`, appended to `alpha`'s Removed.
    fn line(&self, line: &RemovedLine) {
        Removed::at(&self.state).append(WS, line).unwrap();
    }

    /// The steps of mark `id`'s restore record, in order.
    fn restore_steps(&self, id: ulid::Ulid) -> Vec<RestoreStep> {
        self.records()
            .restore_lines(id)
            .unwrap()
            .into_iter()
            .map(|v| serde_json::from_value::<RecordLine>(v).unwrap().step)
            .collect()
    }

    /// How many git processes ran in the clone, the plane and `piece`'s place so far.
    fn spawned(&self, piece: &str) -> u64 {
        [&self.clone, &self.plane, &self.place(piece)]
            .iter()
            .map(|dir| git::tally(dir).spawned)
            .sum()
    }
}

/// How a test's folder was removed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum How {
    /// Its branch was kept.
    Kept,
    /// Its branch was deleted, its commit behind the hidden ref.
    Deleted,
    /// It was on no branch; its commit behind the hidden ref.
    NoBranch,
}

impl How {
    fn fate(self) -> BranchFate {
        match self {
            How::Kept | How::NoBranch => BranchFate::Kept,
            How::Deleted => BranchFate::Deleted,
        }
    }
}

/// Whether `said` spells no contraction: no apostrophe of either kind.
fn without_contractions(said: &str) -> bool {
    !said.contains('\'') && !said.contains('\u{2019}')
}

#[test]
fn a_restore_re_cuts_the_folder_and_names_its_row() {
    // R-171.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    assert!(fx.listed().is_empty(), "removed");

    let restored = fx.restore(id).expect("restored");

    assert_eq!(
        fx.listed(),
        [("fix-a".to_owned(), Some("fix-a".to_owned()))],
        "git lists the folder at its place on its branch"
    );
    assert_eq!(
        Some(restored.row_id.clone()),
        row_id(RowKind::Branch, REPO, Some("fix-a"), None)
    );
    assert_eq!(restored.row_id, "branch 3:api/fix-a");
    assert!(!restored.tip_moved);
    assert_eq!(restored.line(), None);
    // Its own record, and the Removed line marked restored, for the view.
    assert!(matches!(
        fx.restore_steps(id).as_slice(),
        [
            RestoreStep::Restoring {
                makes_branch: false,
                ..
            },
            RestoreStep::Restored { .. }
        ]
    ));
    let read = Removed::at(&fx.state)
        .read(WS, at(), fx.limits.keep_for)
        .unwrap();
    assert!(
        read.entries
            .iter()
            .any(|e| e.id == id && e.restored.is_some())
    );
}

/// What a case does to a Removed line.
type Forge = Box<dyn Fn(&mut RemovedLine)>;

/// A Removed line of `id` like `marked`'s, changed by `forge`.
fn forged(id: ulid::Ulid, marked: &Marked, forge: impl Fn(&mut RemovedLine)) -> RemovedLine {
    let mut line = marked.removed_line(id, BranchFate::Deleted);
    forge(&mut line);
    line
}

#[test]
fn a_forged_removed_line_is_refused_before_any_git_runs() {
    // R-172: one case per field, each refused with no git process started.
    let fx = a_plane();
    let (_, marked) = fx.removed("fix-a", How::Deleted, 1);
    let cases: Vec<(&str, Forge)> = vec![
        ("branch -rf", Box::new(|l| l.branch_name = "-rf".to_owned())),
        ("base ../x", Box::new(|l| l.base = "../x".to_owned())),
        (
            "repo with a slash",
            Box::new(|l| l.repo = "api/../beta".to_owned()),
        ),
        (
            "piece ../../x",
            Box::new(|l| l.piece = "../../x".to_owned()),
        ),
        (
            "short sha",
            Box::new(|l| l.last_commit.sha = l.last_commit.sha[..7].to_owned()),
        ),
    ];
    for (n, (case, forge)) in cases.into_iter().enumerate() {
        let id = ulid::Ulid::from_parts(
            u64::try_from(at().as_millisecond()).unwrap() - 500,
            100 + n as u128,
        );
        fx.mark(id, &marked, true);
        fx.line(&forged(id, &marked, forge));
        let before = fx.spawned("fix-a");
        let said = fx.restore(id);
        assert!(
            matches!(said, Err(RestoreStop::Untrusted { .. })),
            "{case}: {said:?}"
        );
        assert_eq!(fx.spawned("fix-a"), before, "{case}: no git ran");
    }

    // An `id` that is no ULID: the line itself never reads, and the command's own argument is
    // refused before anything is read.
    let month = Removed::at(&fx.state)
        .file_of(WS, &at().to_string())
        .unwrap();
    let mut text = std::fs::read_to_string(&month).unwrap();
    let valid = serde_json::to_string(&marked.removed_line(ulid::Ulid::nil(), BranchFate::Deleted))
        .unwrap()
        .replace(&ulid::Ulid::nil().to_string(), "not-a-ulid");
    text.push_str(&valid);
    text.push('\n');
    std::fs::write(&month, text).unwrap();
    let with = Standing::Sweeps;
    for (ws, id) in [
        ("../other", ulid::Ulid::nil().to_string()),
        ("a/b", ulid::Ulid::nil().to_string()),
        ("/abs", ulid::Ulid::nil().to_string()),
        ("..", ulid::Ulid::nil().to_string()),
        (WS, "not-a-ulid".to_owned()),
    ] {
        let before = fx.spawned("fix-a");
        let said = folder_restore(&fx.with(&with), ws, &id);
        assert!(
            matches!(said, Err(RestoreStop::BadArgument { .. })),
            "{ws} {id}: {said:?}"
        );
        assert_eq!(fx.spawned("fix-a"), before, "{ws} {id}: no git ran");
    }

    // A valid line's git has `--` before every name it hands git.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-b", How::Deleted, 2);
    let from = git::tally::asked(&fx.clone).len();
    fx.restore(id).expect("restored");
    let place = fx.place("fix-b").display().to_string();
    let names = ["fix-b", "refs/heads/fix-b", place.as_str()];
    let asked = git::tally::asked(&fx.clone);
    let mut named = 0;
    for argv in &asked[from..] {
        for (at, word) in argv.iter().enumerate() {
            if names.contains(&word.as_str()) || word.starts_with("refs/purlis/removed/") {
                named += 1;
                assert!(argv[..at].iter().any(|w| w == "--"), "{argv:?}");
            }
        }
    }
    assert!(
        named >= 3,
        "the restore named its branch and place: {asked:?}"
    );
}

#[test]
fn a_restore_into_a_repository_that_names_a_program_runs_none() {
    // B-9, B-14: one row per command that runs git as the person; this ticket's are a Restore on
    // a kept branch and on a deleted one.
    for how in [How::Kept, How::Deleted] {
        let fx = a_plane();
        let (id, _) = fx.removed("fix-a", how, 1);
        let marker = fx.plane.join("ran");
        let script = fx.plane.join("program.sh");
        std::fs::write(
            &script,
            format!("#!/bin/sh\ntouch '{}'\ncat\n", marker.display()),
        )
        .unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt as _;
            std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
        }
        let hooks = fx.plane.join("hooks");
        std::fs::create_dir_all(&hooks).unwrap();
        std::fs::copy(&script, hooks.join("post-checkout")).unwrap();
        let shown = script.display().to_string();
        for (key, value) in [
            ("core.fsmonitor", shown.as_str()),
            ("filter.x.smudge", shown.as_str()),
            ("core.hooksPath", hooks.to_str().unwrap()),
        ] {
            assert!(testgit::run(&fx.clone, &["config", key, value]).ok());
        }
        let refused = crate::gitbroker::checked_repo(&fx.clone)
            .map(|_| ())
            .expect_err("the broker refuses this clone");

        let said = fx.restore(id);

        assert_eq!(said, Err(RestoreStop::Refused { why: refused }), "{how:?}");
        assert!(!marker.exists(), "{how:?}: no program ran");
        assert!(fx.listed().is_empty(), "{how:?}: nothing was checked out");
    }
}

#[test]
fn a_cut_short_restore_is_settled_by_its_own_record() {
    // R-173: a Restore cut short after each step, then recovered, with the mark's own lock held
    // throughout: Restore never takes it.
    struct Case {
        how: How,
        cut: Point,
        stranger: bool,
        settled: Settled,
        branch_after: bool,
    }
    let cases = [
        Case {
            how: How::Deleted,
            cut: Point::Restoring,
            stranger: false,
            settled: Settled::Stopped,
            branch_after: false,
        },
        Case {
            how: How::Deleted,
            cut: Point::BranchMade,
            stranger: false,
            settled: Settled::Stopped,
            branch_after: false,
        },
        Case {
            how: How::Deleted,
            cut: Point::Readded,
            stranger: false,
            settled: Settled::Restored,
            branch_after: true,
        },
        Case {
            how: How::Deleted,
            cut: Point::Finished,
            stranger: false,
            settled: Settled::Restored,
            branch_after: true,
        },
        Case {
            how: How::Kept,
            cut: Point::Restoring,
            stranger: false,
            settled: Settled::Stopped,
            branch_after: true,
        },
        Case {
            how: How::NoBranch,
            cut: Point::Readded,
            stranger: false,
            settled: Settled::Restored,
            branch_after: false,
        },
        Case {
            how: How::Deleted,
            cut: Point::BranchMade,
            stranger: true,
            settled: Settled::Stopped,
            branch_after: true,
        },
    ];
    for (n, case) in cases.iter().enumerate() {
        let fx = a_plane();
        let (id, marked) = fx.removed("fix-a", case.how, n as u128 + 1);
        let mark = Mark {
            id,
            folder: marked.folder(),
        };
        let _held = fx
            .records()
            .lock_mark(&mark)
            .unwrap()
            .expect("the mark's lock");
        let with = Standing::Sweeps;
        let cut = case.cut;
        let said = folder_restore_cut(&fx.with(&with), WS, &id.to_string(), &|at| at == cut);
        assert!(said.is_err(), "case {n}: cut short");
        assert!(matches!(
            fx.restore_steps(id).last(),
            Some(RestoreStep::Restoring { .. })
        ));
        if case.stranger {
            std::fs::create_dir_all(fx.place("fix-a")).unwrap();
            std::fs::write(fx.place("fix-a").join("theirs.txt"), "theirs\n").unwrap();
        }

        let settled = recover(&fx.with(&with), WS, id).expect("settled");

        assert_eq!(settled, case.settled, "case {n}");
        assert_eq!(
            fx.branches().contains(&"fix-a".to_owned()),
            case.branch_after,
            "case {n}: {:?}",
            fx.branches()
        );
        match case.settled {
            Settled::Restored => {
                assert!(matches!(
                    fx.restore_steps(id).last(),
                    Some(RestoreStep::Restored { .. })
                ));
                let on = if case.how == How::NoBranch {
                    None
                } else {
                    Some("fix-a".to_owned())
                };
                assert_eq!(fx.listed(), [("fix-a".to_owned(), on)], "case {n}");
                if case.how == How::NoBranch {
                    let head = testgit::run(&fx.place("fix-a"), &["rev-parse", "HEAD"]);
                    assert_eq!(
                        head.out.trim(),
                        marked.last_commit.sha,
                        "detached at its commit"
                    );
                }
            }
            _ => {
                assert!(matches!(
                    fx.restore_steps(id).last(),
                    Some(RestoreStep::Stopped { .. })
                ));
                if case.stranger {
                    assert!(fx.place("fix-a").join("theirs.txt").exists(), "left alone");
                    std::fs::remove_dir_all(fx.place("fix-a")).unwrap();
                }
                // A recovered Restore never blocks its retry.
                fx.restore(id).expect("the retry passes");
                assert_eq!(fx.listed().len(), 1, "case {n}");
            }
        }
        // Recovering again finds nothing cut short.
        assert_eq!(recover(&fx.with(&with), WS, id), Ok(Settled::Nothing));
    }

    // A retry with no recovery between settles the cut-short Restore itself.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 9);
    let with = Standing::Sweeps;
    let _ = folder_restore_cut(&fx.with(&with), WS, &id.to_string(), &|at| {
        at == Point::BranchMade
    });
    fx.restore(id).expect("the retry passes");
    assert_eq!(
        fx.listed(),
        [("fix-a".to_owned(), Some("fix-a".to_owned()))]
    );
}

#[test]
fn each_restore_stop_says_its_sentence_and_cuts_nothing() {
    // R-174: one row per stop; each sentence word for word, with no contraction, and nothing
    // cut: no new folder and no new branch.
    type Setup = Box<dyn Fn(&Fx) -> ulid::Ulid>;
    let rows: Vec<(&str, Setup)> = vec![
        (
            "Cannot restore yet: purlis is still removing this folder. Try again in a moment.",
            Box::new(|fx| {
                let tip = fx.cut("fix-a");
                let marked = fx.marked("fix-a", "fix-a", &tip, BranchFate::Kept);
                let id = ulid::Ulid::from_parts(1_779_999_999_000, 1);
                fx.mark(id, &marked, false);
                std::fs::remove_dir_all(fx.place("fix-a")).unwrap();
                assert!(testgit::run(&fx.clone, &["worktree", "prune"]).ok());
                fx.line(&marked.removed_line(id, BranchFate::Kept));
                id
            }),
        ),
        (
            "Cannot restore yet: purlis is still removing this folder. Try again in a moment.",
            Box::new(|fx| {
                // Its own mark ended, but another removal has the place open (A2.3).
                let (id, marked) = fx.removed("fix-a", How::Kept, 1);
                fx.mark(ulid::Ulid::from_parts(1_779_999_999_900, 2), &marked, false);
                id
            }),
        ),
        (
            "Finish removing it first.",
            Box::new(|fx| set_aside(fx, SetAsideWhy::CouldNotFinish(FailWhy::InUse))),
        ),
        (
            "Delete it first.",
            Box::new(|fx| set_aside(fx, SetAsideWhy::ChangedAfterRemoval)),
        ),
        (
            "Cannot restore: a folder named `fix-a` is there now. Move or remove it, then try again.",
            Box::new(|fx| {
                let (id, _) = fx.removed("fix-a", How::Kept, 1);
                std::fs::create_dir_all(fx.place("fix-a")).unwrap();
                id
            }),
        ),
        (
            "Cannot restore: `fix-a` is open in another folder (`OTHER`).",
            Box::new(|fx| {
                let (id, _) = fx.removed("fix-a", How::Kept, 1);
                fx.cut("other");
                assert!(testgit::run(&fx.place("other"), &["checkout", "-q", "fix-a"]).ok());
                id
            }),
        ),
        (
            "Cannot restore: a branch named `fix-a` exists now. Rename it, then try again.",
            Box::new(|fx| {
                let (id, _) = fx.removed("fix-a", How::Deleted, 1);
                assert!(testgit::run(&fx.clone, &["branch", "fix-a", "main"]).ok());
                id
            }),
        ),
        (
            "Cannot restore: purlis no longer keeps its commits. Its last commit was `SHA`",
            Box::new(|fx| {
                let (id, _) = fx.removed("fix-a", How::Deleted, 1);
                assert!(testgit::run(&fx.clone, &["update-ref", "-d", &hidden_ref(id)]).ok());
                id
            }),
        ),
        (
            "Cannot restore: the disk is full (2 GB free; this folder needs about 1.4 GB).",
            Box::new(|fx| {
                let tip = fx.cut("fix-a");
                let mut marked = fx.marked("fix-a", "fix-a", &tip, BranchFate::Kept);
                marked.checkout_bytes = 1_400_000_000;
                let id = ulid::Ulid::from_parts(1_779_999_999_000, 1);
                fx.mark(id, &marked, true);
                let shown = fx.place("fix-a").display().to_string();
                assert!(testgit::run(&fx.clone, &["worktree", "remove", "--force", &shown]).ok());
                fx.line(&marked.removed_line(id, BranchFate::Kept));
                // D28.28: free space under the folder's size and the headroom stops it.
                fx.volume.set_free(2_000_000_000);
                id
            }),
        ),
        (
            "Could not restore: git could not check it out: GIT. Nothing was left behind.",
            Box::new(|fx| {
                let (id, _) = fx.removed("fix-a", How::Deleted, 1);
                read_only(fx.place("fix-a").parent().unwrap(), true);
                id
            }),
        ),
    ];
    for (want, setup) in rows {
        let fx = a_plane();
        let id = setup(&fx);
        let folders = fx.listed();
        let branches = fx.branches();

        let said = fx.restore(id).expect_err(want);
        let sentence = said.in_window();
        read_only(fx.place("fix-a").parent().unwrap(), false);

        let want = want.replace("OTHER", &fx.place("other").display().to_string());
        let want = match &said {
            RestoreStop::CommitsGone { sha } => want.replace("SHA", sha),
            RestoreStop::CouldNotCheckOut { git } => {
                assert!(!git.trim().is_empty(), "git's own words");
                assert!(!git.contains('\n') && !git.starts_with("fatal"), "{git}");
                want.replace("GIT", git.trim().trim_end_matches('.'))
            }
            _ => want,
        };
        assert_eq!(sentence, want);
        if let RestoreStop::CommitsGone { sha } = &said {
            assert_eq!(sha.len(), 40, "the whole id to copy");
        }
        // git's own words are git's: the sentence around them spells no contraction.
        let ours = match &said {
            RestoreStop::CouldNotCheckOut { git } => sentence.replace(git.as_str(), ""),
            _ => sentence.clone(),
        };
        assert!(without_contractions(&ours), "{sentence}");
        assert_eq!(fx.listed(), folders, "{want}: no folder was cut");
        assert_eq!(fx.branches(), branches, "{want}: no branch was made");
    }
}

#[test]
fn the_full_disk_stop_says_its_sizes_as_the_spec_does() {
    // R-174's example sentence, word for word: free space rounded down, the need rounded up.
    let full = |free, needs| RestoreStop::DiskFull { free, needs }.in_window();
    assert_eq!(
        full(2_000_000_000, 1_400_000_000),
        "Cannot restore: the disk is full (2 GB free; this folder needs about 1.4 GB)."
    );
    assert_eq!(
        full(2_099_999_999, 1_300_000_001),
        "Cannot restore: the disk is full (2 GB free; this folder needs about 1.4 GB)."
    );
    assert_eq!(
        full(350_000_000, 412_000_000),
        "Cannot restore: the disk is full (350 MB free; this folder needs about 412 MB)."
    );
}

/// A removal set aside longer ago than Removed shows is still listed, rebuilt from its mark
/// (R-584): its Restore says what to do first, not that there is no such removal.
#[test]
fn a_restore_of_a_removal_set_aside_over_thirty_days_ago_says_to_delete_it_first() {
    crate::unsteered!();
    let fx = a_plane();
    let tip = fx.cut("fix-a");
    let marked = fx.marked("fix-a", "fix-a", &tip, BranchFate::Kept);
    let forty_days = 40 * 24 * 60 * 60 * 1000;
    let id = ulid::Ulid::from_parts(1_780_000_000_000 - forty_days, 1);
    let mark = fx.mark(id, &marked, true);
    let place = format!("trash/{id}/fix-a");
    purlis_same_user::PrivateDirectory::open(&fx.state.join(&place)).unwrap();
    fx.records()
        .step(
            &mark,
            Step::SetAside {
                ts: at().to_string(),
                at: Place {
                    at: PlaceRoot::State,
                    path: place,
                },
                why: SetAsideWhy::ChangedAfterRemoval,
            },
        )
        .unwrap();

    assert_eq!(fx.restore(id).unwrap_err(), RestoreStop::DeleteFirst);
}

/// A removal of `fix-a` whose mark was set aside for `why` after its folder went.
fn set_aside(fx: &Fx, why: SetAsideWhy) -> ulid::Ulid {
    let (id, marked) = fx.removed("fix-a", How::Kept, 1);
    let mark = Mark {
        id,
        folder: marked.folder(),
    };
    fx.records()
        .step(
            &mark,
            Step::SetAside {
                ts: at().to_string(),
                at: Place {
                    at: PlaceRoot::State,
                    path: format!("trash/{id}/fix-a"),
                },
                why,
            },
        )
        .unwrap();
    id
}

/// `dir` made unwritable, or writable again.
fn read_only(dir: &Path, only: bool) {
    use std::os::unix::fs::PermissionsExt as _;
    if dir.exists() {
        let mode = if only { 0o555 } else { 0o755 };
        std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
    }
}

#[test]
fn a_restore_onto_a_kept_branch_with_new_commits_says_so() {
    // R-175.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    let tree = fx.commit_of("fix-a^{tree}").unwrap();
    let parent = fx.commit_of("fix-a").unwrap();
    let made = testgit::run(
        &fx.clone,
        &["commit-tree", &tree, "-p", &parent, "-m", "later"],
    );
    let later = made.out.trim().to_owned();
    assert!(testgit::run(&fx.clone, &["update-ref", "refs/heads/fix-a", &later]).ok());

    let restored = fx.restore(id).expect("a moved tip is no stop");

    assert!(restored.tip_moved);
    assert_eq!(restored.line(), Some(TIP_MOVED));
    assert_eq!(
        TIP_MOVED,
        "The branch has new commits since this folder was removed."
    );
    let head = testgit::run(&fx.place("fix-a"), &["rev-parse", "HEAD"]);
    assert_eq!(head.out.trim(), later, "on the branch's tip");
}

#[test]
fn a_deleted_branch_is_recreated_create_only_from_its_hidden_ref() {
    // R-176.
    let forge_words = ["fetch", "pull", "push", "ls-remote", "clone"];
    let mut clones = Vec::new();

    // Recreated at the hidden ref's commit, and checked out on it.
    let fx = a_plane();
    let (id, marked) = fx.removed("fix-a", How::Deleted, 1);
    fx.restore(id).expect("restored");
    assert_eq!(
        fx.commit_of("refs/heads/fix-a").unwrap(),
        marked.last_commit.sha
    );
    assert_eq!(
        fx.listed(),
        [("fix-a".to_owned(), Some("fix-a".to_owned()))]
    );
    assert!(matches!(
        fx.restore_steps(id).first(),
        Some(RestoreStep::Restoring {
            makes_branch: true,
            ..
        })
    ));
    clones.push(fx);

    // A name taken since refuses.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    assert!(testgit::run(&fx.clone, &["branch", "fix-a", "main"]).ok());
    let main = fx.commit_of("main").unwrap();
    assert_eq!(
        fx.restore(id),
        Err(RestoreStop::BranchTaken {
            name: "fix-a".to_owned()
        })
    );
    assert_eq!(fx.commit_of("refs/heads/fix-a").unwrap(), main, "untouched");
    clones.push(fx);

    // A hidden ref at another commit than the line's refuses, and makes no branch.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    let main = fx.commit_of("main").unwrap();
    assert!(testgit::run(&fx.clone, &["update-ref", &hidden_ref(id), &main]).ok());
    assert_eq!(fx.restore(id), Err(RestoreStop::NotTheCommitKept));
    assert!(!fx.branches().contains(&"fix-a".to_owned()));
    clones.push(fx);

    // A short sha in the line refuses.
    let fx = a_plane();
    let (_, marked) = fx.removed("fix-a", How::Deleted, 1);
    let id = ulid::Ulid::from_parts(1_779_999_999_500, 7);
    fx.mark(id, &marked, true);
    fx.line(&forged(id, &marked, |l| {
        l.last_commit.sha = l.last_commit.sha[..12].to_owned();
    }));
    assert!(matches!(fx.restore(id), Err(RestoreStop::Untrusted { .. })));
    assert!(!fx.branches().contains(&"fix-a".to_owned()));
    clones.push(fx);

    // A branch already at the line's commit counts as made: a retry passes.
    let fx = a_plane();
    let (id, marked) = fx.removed("fix-a", How::Deleted, 1);
    let sha = marked.last_commit.sha.clone();
    assert!(testgit::run(&fx.clone, &["branch", "fix-a", &sha]).ok());
    fx.restore(id).expect("a branch at the sha counts as made");
    assert!(matches!(
        fx.restore_steps(id).first(),
        Some(RestoreStep::Restoring {
            makes_branch: false,
            ..
        })
    ));
    clones.push(fx);

    // A checkout that fails leaves no branch.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    let parent = fx.place("fix-a").parent().unwrap().to_path_buf();
    read_only(&parent, true);
    let said = fx.restore(id);
    read_only(&parent, false);
    assert!(
        matches!(said, Err(RestoreStop::CouldNotCheckOut { .. })),
        "{said:?}"
    );
    assert!(!fx.branches().contains(&"fix-a".to_owned()));
    assert!(matches!(
        fx.restore_steps(id).last(),
        Some(RestoreStep::Stopped { .. })
    ));
    clones.push(fx);

    // A folder on no branch comes back detached at the hidden ref's commit.
    let fx = a_plane();
    let (id, marked) = fx.removed("fix-a", How::NoBranch, 1);
    let restored = fx.restore(id).expect("restored detached");
    assert_eq!(fx.listed(), [("fix-a".to_owned(), None)]);
    let head = testgit::run(&fx.place("fix-a"), &["rev-parse", "HEAD"]);
    assert_eq!(head.out.trim(), marked.last_commit.sha);
    assert_eq!(
        Some(restored.row_id),
        row_id(RowKind::Detached, REPO, None, Some("fix-a"))
    );
    clones.push(fx);

    // No case asked anything of a forge: no git that reaches one ran.
    for fx in &clones {
        for argv in git::tally::asked(&fx.clone) {
            assert!(
                !argv.iter().any(|w| forge_words.contains(&w.as_str())),
                "{argv:?}"
            );
        }
    }
}

#[test]
fn a_removed_line_is_never_read_from_a_chat() {
    // R-521's forged-line cases: each refused, no git run, no branch made.
    let fx = a_plane();
    let (_, marked) = fx.removed("fix-a", How::Deleted, 1);
    let cases: Vec<(&str, Forge)> = vec![
        (
            "an option-like branch",
            Box::new(|l| l.branch_name = "--upload-pack=x".to_owned()),
        ),
        (
            "a refspec",
            Box::new(|l| l.branch_name = "+main:refs/heads/evil".to_owned()),
        ),
        (
            "a walking piece",
            Box::new(|l| l.piece = "../fix-a".to_owned()),
        ),
        (
            "a short commit id",
            Box::new(|l| l.last_commit.sha = l.last_commit.sha[..7].to_owned()),
        ),
    ];
    for (n, (case, forge)) in cases.into_iter().enumerate() {
        let id = ulid::Ulid::from_parts(1_779_999_999_500, 50 + n as u128);
        fx.mark(id, &marked, true);
        fx.line(&forged(id, &marked, forge));
        let branches = fx.branches();
        let before = fx.spawned("fix-a");
        assert!(
            matches!(fx.restore(id), Err(RestoreStop::Untrusted { .. })),
            "{case}"
        );
        assert_eq!(fx.spawned("fix-a"), before, "{case}: no git ran");
        assert_eq!(fx.branches(), branches, "{case}: no branch made");
    }

    // A `sha` that differs from its hidden ref: git reads the ref, and nothing is made.
    let other = Folder {
        ws: WS.to_owned(),
        repo: REPO.to_owned(),
        piece: "fix-b".to_owned(),
    };
    let tip = fx.cut("fix-b");
    let mut forged_marked = fx.marked(&other.piece, "fix-b", &tip, BranchFate::Deleted);
    let id = ulid::Ulid::from_parts(1_779_999_999_600, 1);
    fx.mark(id, &forged_marked, true);
    let shown = fx.place("fix-b").display().to_string();
    assert!(testgit::run(&fx.clone, &["worktree", "remove", "--force", &shown]).ok());
    assert!(testgit::run(&fx.clone, &["update-ref", &hidden_ref(id), &tip]).ok());
    assert!(testgit::run(&fx.clone, &["branch", "-D", "fix-b"]).ok());
    forged_marked.last_commit.sha = fx.commit_of("main").unwrap();
    fx.line(&forged_marked.removed_line(id, BranchFate::Deleted));
    let branches = fx.branches();
    assert_eq!(fx.restore(id), Err(RestoreStop::NotTheCommitKept));
    assert_eq!(fx.branches(), branches, "no branch made");
    assert!(fx.listed().is_empty(), "no folder made");
}

#[test]
fn words_purlis_did_not_choose_reach_a_sentence_on_one_line_and_cut() {
    // D28.14: git's words, the broker's and a path are shown as plain text, one line, capped.
    let flat = super::plain_words("fatal: bad\nname\r\u{1b}[31mred\tthing");
    assert_eq!(flat, "fatal: bad name [31mred thing");
    let long = "word ".repeat(200);
    let cut = super::plain_words(&long);
    assert!(cut.chars().count() <= super::WORDS_AT_MOST + 1, "{cut}");
    assert!(cut.ends_with("word…"), "cut at a word: {cut}");
    let stop = RestoreStop::OpenElsewhere {
        branch: "fix-a".to_owned(),
        path: super::plain_words("/x/y\nInjected line"),
    };
    assert!(!stop.in_window().contains('\n'));
}

#[test]
fn recovery_leaves_a_branch_open_in_another_folder_and_says_what_it_left() {
    // R-173: a Restore cut short after it made the branch, whose branch is then checked out in
    // another folder. Recovery deletes nothing that folder is on, and its stop never says
    // nothing was changed.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    let with = Standing::Sweeps;
    let _ = folder_restore_cut(&fx.with(&with), WS, &id.to_string(), &|at| {
        at == Point::BranchMade
    });
    fx.cut("other");
    assert!(testgit::run(&fx.place("other"), &["checkout", "-q", "fix-a"]).ok());

    let settled = recover(&fx.with(&with), WS, id).expect("settled");

    assert_eq!(settled, Settled::Stopped);
    assert!(
        fx.branches().contains(&"fix-a".to_owned()),
        "the branch stays"
    );
    assert!(fx.commit_of("fix-a").is_some());
    let Some(RestoreStep::Stopped { why, .. }) = fx.restore_steps(id).last().cloned() else {
        panic!("a stopped line");
    };
    assert_eq!(
        why,
        RestoreStop::Partway {
            left: "the branch `fix-a`".to_owned()
        }
        .in_window()
    );
    assert!(!why.contains("nothing was changed"), "{why}");
}

#[test]
fn a_stop_that_leaves_a_folder_or_a_branch_says_so_and_never_that_nothing_changed() {
    let said = |left: &str| {
        RestoreStop::Partway {
            left: left.to_owned(),
        }
        .in_window()
    };
    assert_eq!(
        said("the branch `fix-a`"),
        "Restore stopped partway and left the branch `fix-a`. Restore the folder again, or \
         remove what it left."
    );
    for left in ["the branch `fix-a`", "the folder `fix-a`"] {
        let sentence = said(left);
        assert!(!sentence.contains("nothing was changed"), "{sentence}");
        assert!(!sentence.contains("Nothing was left behind"), "{sentence}");
        assert!(without_contractions(&sentence), "{sentence}");
    }
}

#[test]
fn a_branch_name_in_a_sentence_carries_no_hidden_character_and_is_cut() {
    // D28.14: a name purlis did not choose is said as plain text: no bidi override, no format
    // character, and cut to a length.
    let bidi = "fix-\u{202e}a\u{2066}b\u{200b}c";
    assert!(
        !crate::worktree::name::plain_branch(bidi),
        "refused on a line"
    );
    for stop in [
        RestoreStop::BranchTaken {
            name: bidi.to_owned(),
        },
        RestoreStop::OpenElsewhere {
            branch: bidi.to_owned(),
            path: "/x/y".to_owned(),
        },
        RestoreStop::FolderThere {
            name: bidi.to_owned(),
        },
    ] {
        let said = stop.in_window();
        assert!(said.contains("`fix-abc`"), "{said}");
        assert!(
            !said
                .chars()
                .any(|c| matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')),
            "{said:?}"
        );
    }
    let long = "a".repeat(500);
    let said = RestoreStop::BranchTaken { name: long.clone() }.in_window();
    assert!(!said.contains(&long), "cut");
    assert!(
        said.chars().count() < 200,
        "{} characters",
        said.chars().count()
    );
    assert!(said.contains('…'), "{said}");
}

#[test]
fn a_branch_git_would_not_make_is_not_said_to_be_taken() {
    // Only a name that exists now is BranchTaken; git refusing the write is said as git's.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    let heads = fx.clone.join(".git/refs/heads");
    read_only(&heads, true);

    let said = fx.restore(id);
    read_only(&heads, false);

    let stop = said.expect_err("git could not write the branch");
    assert!(
        matches!(stop, RestoreStop::Refused { .. }),
        "{stop:?}: not taken"
    );
    assert!(
        !fx.branches().contains(&"fix-a".to_owned()),
        "no branch made"
    );
}

#[test]
fn a_checkout_that_fails_after_restore_made_its_branch_says_what_it_left() {
    // R-174: the live Partway stops. Each keeps `restoring` open for recovery, and names what
    // Restore made that is still there.
    let heads = |fx: &Fx| fx.clone.join(".git/refs/heads");

    // The checkout fails and the branch Restore made will not go.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    let with = Standing::Sweeps;
    let said = folder_restore_cut(&fx.with(&with), WS, &id.to_string(), &|at| {
        if at == Point::BranchMade {
            read_only(fx.place("fix-a").parent().unwrap(), true);
            read_only(&heads(&fx), true);
        }
        false
    });
    read_only(fx.place("fix-a").parent().unwrap(), false);
    read_only(&heads(&fx), false);
    assert_eq!(
        said,
        Err(RestoreStop::Partway {
            left: "the branch `fix-a`".to_owned()
        })
    );
    assert!(fx.branches().contains(&"fix-a".to_owned()));
    assert!(matches!(
        fx.restore_steps(id).last(),
        Some(RestoreStep::Restoring { .. })
    ));
    assert_eq!(recover(&fx.with(&with), WS, id), Ok(Settled::Stopped));
    assert!(
        !fx.branches().contains(&"fix-a".to_owned()),
        "recovery deletes it"
    );

    // The checkout fails with something at the place: neither is taken back.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Deleted, 1);
    let said = folder_restore_cut(&fx.with(&with), WS, &id.to_string(), &|at| {
        if at == Point::BranchMade {
            std::fs::create_dir_all(fx.place("fix-a")).unwrap();
            std::fs::write(fx.place("fix-a").join("theirs.txt"), "theirs\n").unwrap();
        }
        false
    });
    assert_eq!(
        said,
        Err(RestoreStop::Partway {
            left: "the folder `fix-a` and the branch `fix-a`".to_owned()
        })
    );
    assert!(fx.branches().contains(&"fix-a".to_owned()));
    assert!(matches!(
        fx.restore_steps(id).last(),
        Some(RestoreStep::Restoring { .. })
    ));
}

#[test]
fn a_long_name_is_cut_at_about_eighty_characters_at_a_word() {
    // D28.14: about 80 characters, at a word.
    let name = "word-".repeat(40);
    let said = RestoreStop::BranchTaken { name }.in_window();
    let cut = said.split('`').nth(1).expect("the name between backticks");
    let kept = cut.trim_end_matches('…');
    assert!(cut.ends_with('…'), "{cut}");
    assert!((70..=80).contains(&kept.chars().count()), "{kept}");
    assert!(kept.ends_with("word"), "cut at a word: {kept}");

    let run = "a".repeat(500);
    let said = RestoreStop::BranchTaken { name: run }.in_window();
    let cut = said.split('`').nth(1).unwrap();
    assert_eq!(cut.trim_end_matches('…').chars().count(), 80, "{cut}");
}

#[test]
fn every_format_character_is_kept_out_of_a_name() {
    // D28.14: Unicode's whole Cf and Cc, not a list of the well-known ones.
    for c in [
        '\u{0600}',
        '\u{0605}',
        '\u{06dd}',
        '\u{070f}',
        '\u{0890}',
        '\u{0891}',
        '\u{08e2}',
        '\u{110bd}',
        '\u{110cd}',
        '\u{13430}',
        '\u{1343f}',
        '\u{1bca0}',
        '\u{1bca3}',
        '\u{e0001}',
        '\u{202e}',
        '\u{0085}',
    ] {
        let name = format!("fix{c}a");
        assert!(
            !crate::worktree::name::plain_branch(&name),
            "{:04X}",
            c as u32
        );
        let said = RestoreStop::BranchTaken { name }.in_window();
        assert!(said.contains("`fixa`"), "{:04X}: {said:?}", c as u32);
    }
}

#[test]
fn recovery_that_cannot_read_the_place_never_says_nothing_was_changed() {
    // A Restore cut short after its checkout, on a kept branch, whose place then cannot be
    // read: git lists its folder there, so the stop says what it left.
    let fx = a_plane();
    let (id, _) = fx.removed("fix-a", How::Kept, 1);
    let with = Standing::Sweeps;
    let _ = folder_restore_cut(&fx.with(&with), WS, &id.to_string(), &|at| {
        at == Point::Readded
    });
    let parent = fx.place("fix-a").parent().unwrap().to_path_buf();
    {
        use std::os::unix::fs::PermissionsExt as _;
        std::fs::set_permissions(&parent, std::fs::Permissions::from_mode(0o000)).unwrap();
    }

    let settled = recover(&fx.with(&with), WS, id);
    read_only(&parent, false);

    assert_eq!(settled, Ok(Settled::Stopped));
    let Some(RestoreStep::Stopped { why, .. }) = fx.restore_steps(id).last().cloned() else {
        panic!("a stopped line");
    };
    assert!(!why.contains("nothing was changed"), "{why}");
    assert!(why.starts_with("Restore stopped partway"), "{why}");
}

/// What [`super::judge`] says of every line of `alpha`'s Removed, and how many git processes it
/// ran in the clone.
fn judged(
    fx: &Fx,
) -> (
    std::collections::BTreeMap<ulid::Ulid, (crate::reposmodel::RemovedRestore, bool)>,
    u64,
) {
    let read = Removed::at(&fx.state)
        .read(WS, at(), fx.limits.keep_for)
        .unwrap();
    let lines: Vec<_> = read.entries.iter().collect();
    let before = git::tally(&fx.clone).spawned;
    let said = super::judge(&fx.plane, &fx.state, WS, &lines);
    (said, git::tally(&fx.clone).spawned - before)
}

/// The hint of a disabled Restore.
fn hint(said: &(crate::reposmodel::RemovedRestore, bool)) -> &str {
    match &said.0 {
        crate::reposmodel::RemovedRestore::Cannot(why) => &why.in_window,
        other => panic!("disabled: {other:?}"),
    }
}

#[test]
fn an_expired_ref_is_a_disabled_restore_with_its_hint() {
    // R-294: its branch deleted, its hidden ref expired.
    let fx = a_plane();
    let (gone, marked) = fx.removed("fix-a", How::Deleted, 1);
    let (kept, _) = fx.removed("fix-b", How::Deleted, 2);
    let (said, _) = judged(&fx);
    assert_eq!(said[&gone].0, crate::reposmodel::RemovedRestore::Can);

    assert!(testgit::run(&fx.clone, &["update-ref", "-d", &hidden_ref(gone)]).ok());
    let (said, _) = judged(&fx);
    assert_eq!(
        hint(&said[&gone]),
        format!(
            "Cannot restore: purlis no longer keeps its commits. Its last commit was `{}`",
            marked.last_commit.sha
        )
    );
    assert_eq!(
        said[&kept].0,
        crate::reposmodel::RemovedRestore::Can,
        "the one whose ref stands"
    );
}

#[test]
fn a_line_s_button_says_what_a_restore_of_it_would_and_five_cost_what_one_does() {
    // The rule is Restore's own: each line judged is then restored, and the two agree.
    let fx = a_plane();
    let (can, _) = fx.removed("fix-a", How::Kept, 1);
    let (_, one) = judged(&fx);
    let (moved, _) = fx.removed("fix-b", How::Kept, 2);
    let (taken, _) = fx.removed("fix-c", How::Deleted, 3);
    let (there, _) = fx.removed("fix-d", How::Kept, 4);
    let (detached, _) = fx.removed("fix-e", How::NoBranch, 5);
    let run = |args: &[&str]| assert!(testgit::run(&fx.clone, args).ok(), "{args:?}");
    run(&["commit", "-q", "--allow-empty", "-m", "two"]);
    run(&["branch", "-f", "fix-b", "main"]);
    run(&["branch", "fix-c", "main"]);
    std::fs::create_dir_all(fx.place("fix-d")).unwrap();

    let (said, ran) = judged(&fx);
    assert_eq!(
        ran, one,
        "a repo's git runs no more for five lines than for one"
    );
    assert_eq!(said.len(), 5);
    assert!(!said[&can].1);
    assert!(said[&moved].1, "its branch has commits the line did not");
    for id in [can, moved, taken, there, detached] {
        match fx.restore(id) {
            Ok(restored) => {
                let can = crate::reposmodel::RemovedRestore::Can;
                assert_eq!(said[&id], (can, restored.tip_moved));
            }
            Err(stop) => assert_eq!(hint(&said[&id]), stop.in_window()),
        }
    }
    assert!(hint(&said[&taken]).contains("a branch named `fix-c` exists now"));
    assert!(hint(&said[&there]).contains("a folder named `fix-d` is there now"));
}

#[test]
fn a_line_heard_before_its_own_marker_goes_is_not_said_to_be_removing() {
    // The mark's `removed` is told before its open marker is taken away.
    let fx = a_plane();
    let (id, marked) = fx.removed("fix-a", How::Kept, 1);
    let marker = |mark: ulid::Ulid| {
        let at = fx.state.join("removing/open/alpha/api/fix-a");
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(&at, mark.to_string()).unwrap();
    };
    marker(id);
    assert_eq!(judged(&fx).0[&id].0, crate::reposmodel::RemovedRestore::Can);
    // Another removal of the same place, still open, does hold it.
    let other = ulid::Ulid::from_parts(u64::try_from(at().as_millisecond()).unwrap(), 9);
    fx.mark(other, &marked, false);
    marker(other);
    assert!(hint(&judged(&fx).0[&id]).contains("still removing this folder"));
}
