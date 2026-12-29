// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The sweep's removing half** (map #7990, A1; R-049, R-056, R-058, R-059): `sweep::run`
//! removes in `Mode::Prune`, `Mode::You` and `Mode::Auto`, one folder at a time in link order,
//! and only `Mode::Prune` keeps prune's extras. `purlis worktree prune` is a front end over it.
//!
//! Real git, on a plane with one clone.

use crate::support;

use std::path::{Path, PathBuf};
use std::sync::Mutex;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::filelock::Held;
use purlis_core::finished::Forges;
use purlis_core::pieces::Who;
use purlis_core::repocmd::Say;
use purlis_core::reposmodel::{self, FolderState};
use purlis_core::sweep::{
    self, Asked, Asker, BranchPolicy, Heard, Judge, Limits, Mark, Mode, RemovedLine, Scope, Step,
    StepKind, Swept, Trigger,
};
use purlis_core::worktree::git::Isolated;

use support::folders::{excluding, has_branch, spoken};
use support::git;

/// The time every act of these tests is at: a fixed one, never the clock's (R-606).
fn at() -> jiff::Timestamp {
    jiff::Timestamp::from_second(1_780_000_000).unwrap()
}

/// A plain folder `name`, cut from the clone's HEAD as the terminal cuts one.
fn plain(f: &support::Fixture, name: &str) -> PathBuf {
    let code = purlis_core::piececmd::add(
        &f.plane,
        &f.ws,
        &f.repo,
        name,
        None,
        Some(purlis_core::piececmd::HEAD),
        None,
        None,
        &Who::here(None, None, None),
        at(),
        &mut |_| {},
    );
    assert_eq!(code, 0, "{name} was not cut");
    f.workspace().join(".worktrees").join(&f.repo).join(name)
}

/// Takes `folder` away as a removal by hand does, leaving its registration and its branch.
fn gone_by_hand(folder: &Path) {
    std::fs::remove_dir_all(folder).unwrap();
}

/// Whether git still lists a folder `piece` of the clone.
fn registered(f: &support::Fixture, piece: &str) -> bool {
    let listed =
        String::from_utf8(git(&f.clone, &["worktree", "list", "--porcelain"]).stdout).unwrap();
    listed
        .lines()
        .any(|line| line.starts_with("worktree ") && line.ends_with(&format!("/{piece}")))
}

/// A `Records` that keeps each step it is told, in order, and writes nothing.
#[derive(Default)]
struct Steps(Mutex<Vec<(StepKind, String)>>);

impl sweep::Records for Steps {
    fn step(&self, mark: &Mark, step: Step) -> std::io::Result<()> {
        self.0
            .lock()
            .unwrap()
            .push((step.kind(), mark.folder.piece.clone()));
        Ok(())
    }
    fn removed(&self, _: &RemovedLine) -> std::io::Result<()> {
        Ok(())
    }
    fn open_marks(&self, _: &str) -> std::io::Result<Vec<Mark>> {
        Ok(Vec::new())
    }
    fn lock_mark(&self, _: &Mark) -> std::io::Result<Option<Held>> {
        // A lock of its own, so the removal may go on.
        tempfile::tempfile().map(|file| Some(Held::locked(file)))
    }
    fn newer_version(&self) -> std::io::Result<bool> {
        Ok(false)
    }
    fn unreadable_marks(&self, _: &str) -> std::io::Result<Vec<sweep::UnreadableMark>> {
        Ok(Vec::new())
    }
    fn unrecorded(&self) -> Option<sweep::Unrecorded> {
        None
    }
    fn being_removed(&self, _: &sweep::Folder) -> std::io::Result<bool> {
        Ok(false)
    }
    fn steps_of(&self, _: ulid::Ulid) -> std::io::Result<Option<Vec<Step>>> {
        Ok(None)
    }
    fn has_removed(&self, _: &Mark) -> std::io::Result<bool> {
        Ok(false)
    }
    fn settle_marker(&self, _: &Mark) -> std::io::Result<()> {
        Ok(())
    }
    fn branch_for(
        &self,
        _: &Mark,
        _: sweep::BranchFate,
        _: jiff::Timestamp,
    ) -> std::io::Result<()> {
        Ok(())
    }
    fn restoring(&self, _: &Mark) -> std::io::Result<bool> {
        Ok(false)
    }
    fn forget_manifest(&self, _: &Mark) -> std::io::Result<()> {
        Ok(())
    }

    fn kept_manifest(&self, _: &Mark, _: &str) -> std::io::Result<Vec<u8>> {
        Err(std::io::Error::other("no manifest is kept here"))
    }

    fn keep_manifest(&self, _: &Mark, _: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
}

/// `sweep::run` over every folder of the fixture's workspace in `mode`, by the person, with no
/// chat open; what it answered and said.
fn swept(f: &support::Fixture, mode: Mode, records: &dyn sweep::Records) -> (Swept, Vec<String>) {
    let (swept, said, _) = swept_heard(f, mode, records);
    (swept, said)
}

/// [`swept`], with what the run told as it went: the listing and the answers the app's rows
/// are drawn from.
fn swept_heard(
    f: &support::Fixture,
    mode: Mode,
    records: &dyn sweep::Records,
) -> (Swept, Vec<String>, Vec<Heard>) {
    swept_through(f, mode, records, None)
}

/// [`swept_heard`], removing through `trash` where one is given.
fn swept_through(
    f: &support::Fixture,
    mode: Mode,
    records: &dyn sweep::Records,
    trash: Option<&sweep::TrashPath<'_>>,
) -> (Swept, Vec<String>, Vec<Heard>) {
    let who = Who::here(None, None, None);
    let isolation = Isolated::default();
    let limits = Limits::default();
    let branches = match &mode {
        Mode::Prune {
            keep_branches: true,
            ..
        } => BranchPolicy::KeepAll,
        _ => BranchPolicy::DeleteReached,
    };
    let trigger = match &mode {
        Mode::Prune { .. } => Trigger::Prune,
        Mode::Auto => Trigger::Timer,
        _ => Trigger::You,
    };
    let mut said = Vec::new();
    let mut heard = Vec::new();
    let swept = sweep::run_heard(
        &f.plane,
        &Asked {
            scope: Scope::Every {
                ws: vec![f.ws.clone()],
            },
            mode,
            branches,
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
            records,
            limits: &limits,
            trigger,
            sizes: None,
            mounts: None,
            agreed: None,
            trash,
        },
        at(),
        &mut |line: Say| said.push(spoken(&line)),
        &mut |told| heard.push(told),
    );
    (swept, said, heard)
}

fn prune(dry_run: bool) -> Mode {
    Mode::Prune {
        dry_run,
        keep_branches: false,
        repo: None,
    }
}

#[test]
fn only_prune_clears_a_gone_folder_and_its_branch() {
    purlis_core::unsteered!();
    // R-058: Auto, You and Propose leave a gone registration and its branch; Prune clears
    // both. Auto and You remove a finished folder that is there as You does (D-1).
    for (mode, clears, removes) in [
        (Mode::Propose, false, false),
        (
            Mode::You {
                judge: Judge::Finished,
            },
            false,
            true,
        ),
        (Mode::Auto, false, true),
        (prune(false), true, true),
    ] {
        let f = support::plane_with_clone("api");
        let gone = plain(&f, "gone");
        gone_by_hand(&gone);
        let done = plain(&f, "done");
        let said = format!("{mode:?}");

        let (answered, words) = swept(&f, mode, &sweep::Memory::new().unwrap());

        let said = format!("{said}\n{}\n{answered:?}", words.join("\n"));
        assert_eq!(registered(&f, "gone"), !clears, "{said}");
        assert_eq!(has_branch(&f.clone, "gone"), !clears, "{said}");
        assert_eq!(done.exists(), !removes, "{said}");
        assert_eq!(has_branch(&f.clone, "done"), !removes, "{said}");
        let went: Vec<&str> = answered.removed.iter().map(|l| l.piece.as_str()).collect();
        assert!(went.contains(&"done") == removes, "{said}");
    }
}

#[test]
fn no_sweep_takes_a_gone_registration() {
    purlis_core::unsteered!();
    // R-034: a gone registration whose branch is on its base would read finished, but rule 1b
    // reads it Gone first, and no run but prune's (C3, R-058) takes it: not Propose, not the
    // person's own, not Auto. Its row, drawn from what the run told, reads Gone.
    for mode in [
        Mode::Propose,
        Mode::You {
            judge: Judge::Finished,
        },
        Mode::Auto,
    ] {
        let f = support::plane_with_clone("api");
        let gone = plain(&f, "gone");
        gone_by_hand(&gone);
        let said = format!("{mode:?}");

        let (answered, _, heard) = swept_heard(&f, mode, &sweep::Counting::default());

        let said = format!("{said}\n{answered:?}");
        assert!(registered(&f, "gone"), "{said}");
        assert!(has_branch(&f.clone, "gone"), "{said}");
        assert!(
            answered.removed.iter().all(|line| line.piece != "gone"),
            "{said}"
        );
        let listed = heard
            .iter()
            .find_map(|told| match told {
                Heard::Listed { folders, .. } => {
                    folders.iter().find(|one| one.folder.piece == "gone")
                }
                Heard::Read { .. } | Heard::Marks { .. } => None,
            })
            .expect("the gone registration is listed");
        let answer = heard
            .iter()
            .find_map(|told| match told {
                Heard::Read { answers, .. } => answers
                    .iter()
                    .find(|(folder, _)| folder.piece == "gone")
                    .map(|(_, answer)| answer.clone()),
                Heard::Listed { .. } | Heard::Marks { .. } => None,
            })
            .expect("the gone registration is read");
        let facts = reposmodel::Facts {
            reading: Some(reposmodel::Reading::from(answer)),
            gone: listed.gone,
            ..reposmodel::Facts::default()
        };
        assert_eq!(reposmodel::state(&facts), FolderState::Gone, "{said}");
    }
}

#[test]
fn removals_run_one_at_a_time_in_link_order() {
    purlis_core::unsteered!();
    // R-056: each removal starts after the last one ended, and a folder that links into
    // another goes before it.
    // A lane links its `app/node_modules` into another's, as a shared install does.
    let f = support::plane_with_clone("api");
    excluding(&f, "node_modules");
    std::fs::create_dir_all(f.clone.join("app")).unwrap();
    std::fs::write(f.clone.join("app/package.json"), "{}\n").unwrap();
    git(&f.clone, &["add", "app/package.json"]);
    git(&f.clone, &["commit", "-q", "-m", "app"]);
    let into = plain(&f, "into");
    std::fs::create_dir_all(into.join("app/node_modules/left-pad")).unwrap();
    let linking = plain(&f, "linking");
    std::os::unix::fs::symlink(
        into.join("app/node_modules"),
        linking.join("app/node_modules"),
    )
    .unwrap();
    let alone = plain(&f, "alone");
    let steps = Steps::default();

    let (answered, said) = swept(
        &f,
        Mode::You {
            judge: Judge::Finished,
        },
        &steps,
    );

    let steps = steps.0.into_inner().unwrap();
    assert_eq!(answered.removed.len(), 3, "{said:?}\n{answered:?}");
    assert!(!into.exists() && !linking.exists() && !alone.exists());
    // Each removal is a start, the line before git acts, its branch's outcome and an end,
    // with nothing of another between.
    assert_eq!(steps.len(), 12, "{steps:?}");
    for four in steps.chunks(4) {
        assert_eq!(four[0].0, StepKind::Marked, "{steps:?}");
        assert_eq!(four[1].0, StepKind::GitRemoving, "{steps:?}");
        assert_eq!(four[2].0, StepKind::Branch, "{steps:?}");
        assert_eq!(four[3].0, StepKind::Removed, "{steps:?}");
        assert!(four.iter().all(|(_, p)| *p == four[0].1), "{steps:?}");
    }
    let order: Vec<&str> = steps.iter().step_by(3).map(|(_, p)| p.as_str()).collect();
    let at = |piece: &str| order.iter().position(|p| *p == piece).unwrap();
    assert!(at("linking") < at("into"), "{order:?}");
    // The id each line carries is the one its steps were told.
    let ids: Vec<_> = answered.removed.iter().map(|l| l.id).collect();
    let mut once = ids.clone();
    once.dedup();
    assert_eq!(once.len(), 3, "a fresh id per removal: {ids:?}");
}

#[test]
fn a_removal_whose_start_cannot_be_recorded_removes_nothing() {
    purlis_core::unsteered!();
    // Fail closed: a removal begins only once its first step is written.
    let f = support::plane_with_clone("api");
    let done = plain(&f, "done");

    let (answered, said) = swept(
        &f,
        Mode::You {
            judge: Judge::Finished,
        },
        &sweep::Counting::failing(std::io::ErrorKind::PermissionDenied),
    );

    assert!(done.is_dir(), "{said:?}");
    assert!(has_branch(&f.clone, "done"));
    assert!(answered.removed.is_empty(), "{answered:?}");
    // A state that cannot be written refuses the removal before anything moves (B-11).
    assert!(
        matches!(
            answered.proposed.as_slice(),
            [(
                _,
                sweep::Removal::Proposed(sweep::Because::StateUnwritable(_))
            )]
        ),
        "{answered:?}"
    );
    // A full disk fails it as `DiskFull` instead: `a_full_disk_stops_a_removal_where_recovery_finds_it`.
}

/// Two planes alike: a finished folder, one ahead of its base, and a branch whose folder is
/// gone.
fn a_plane_to_prune() -> support::Fixture {
    let f = a_plane_with_nothing_to_ask();
    let ahead = plain(&f, "ahead");
    f.commit(&ahead, "only-here");
    f
}

/// A finished folder and a branch whose folder is gone: nothing a forge is asked of.
fn a_plane_with_nothing_to_ask() -> support::Fixture {
    let f = support::plane_with_clone("api");
    plain(&f, "done");
    let left = plain(&f, "left");
    git(
        &f.clone,
        &["worktree", "remove", "--force", left.to_str().unwrap()],
    );
    f
}

/// The terminal's prune of the fixture, and every line it printed.
fn pruned(f: &support::Fixture, dry_run: bool) -> (u8, Vec<String>) {
    let mut said = Vec::new();
    let code = purlis_core::prune::prune(
        &purlis_core::prune::Asked {
            ws: &f.ws,
            repo: None,
            dry_run,
            keep_branches: false,
            no_wait: false,
            forge: purlis_core::finished::Forge::none(),
            open: &purlis_core::dispatchplace::OpenChats::nobody,
            records: &sweep::Memory::new().unwrap(),
        },
        &purlis_core::prune::Asker {
            who: &Who::here(None, None, None),
            live: Some(&[]),
            brokered: false,
            stands_in: None,
        },
        &f.plane,
        at(),
        &mut |line| said.push(spoken(&line)),
    );
    (code, said)
}

#[test]
fn prune_prints_what_the_sweep_returned() {
    purlis_core::unsteered!();
    // R-059: prune is the sweep's front end: its lines are the run's, between its header and
    // a summary counted from the run's `Swept`.
    for dry_run in [true, false] {
        let (by_sweep, by_prune) = (a_plane_to_prune(), a_plane_to_prune());

        // Through this machine's trash, as a prune that removes is since A4.2's switch.
        let (answered, said, _) = sweep::here::with_trash(&by_sweep.plane, None, |trash| {
            let trash = trash.filter(|_| !dry_run);
            swept_through(
                &by_sweep,
                prune(dry_run),
                &sweep::Memory::new().unwrap(),
                trash,
            )
        });
        let (code, printed) = pruned(&by_prune, dry_run);

        let summary = if dry_run {
            format!(
                "Would remove {} and keep {}. Nothing was removed.",
                purlis_core::counts::counted(
                    answered.proposed.len(),
                    "finished folder",
                    "finished folders"
                ),
                answered.kept.len()
            )
        } else {
            format!(
                "Removed {}, kept {}.",
                purlis_core::counts::counted(
                    answered.removed.len(),
                    "finished folder",
                    "finished folders"
                ),
                answered.kept.len()
            )
        };
        let mut expected = vec![format!("workspace: {}", by_prune.ws)];
        expected.extend(said);
        expected.push(summary);
        // Each run mints its own marks: their ids are not compared.
        let masked = |lines: &[String]| -> Vec<String> {
            lines
                .iter()
                .map(|line| match line.split_once("refs/purlis/removed/") {
                    Some((head, tail)) => {
                        format!(
                            "{head}refs/purlis/removed/<id>{}",
                            tail.get(26..).unwrap_or("")
                        )
                    }
                    None => line.clone(),
                })
                .collect()
        };
        assert_eq!(masked(&printed), masked(&expected), "dry run: {dry_run}");
        assert_eq!(code, 0, "{printed:?}");
    }
}

#[test]
fn a_chat_s_prune_is_run_by_the_app_s_broker() {
    purlis_core::unsteered!();
    use purlis_core::gitbroker;
    use purlis_core::hookwire::{Answer, GitAsk, GitWork};
    // R-059: a chat's prune is asked of the app, which runs the sweep with the chat's flags.
    // Nothing in it asks a forge: the app asks the plane's, where the test asks none.
    let f = a_plane_with_nothing_to_ask();
    let asker = gitbroker::Asker {
        chat: 4,
        cwd: Some(f.workspace()),
        persona: None,
        harnessed: true,
        unsandboxed: false,
        open: purlis_core::gitbroker::Open::FromAsker,
        roots_git_held: false,
        confined: false,
        policy: None,
        unreadable: Vec::new(),
        config: None,
        id: None,
        live: Some(Vec::new()),
    };
    let answer = gitbroker::answer(
        &f.plane,
        &asker,
        &GitAsk {
            chat: 4,
            workspace: f.ws.clone(),
            alive: false,
            work: GitWork::WorktreePrune {
                repo: Some(f.repo.clone()),
                dry_run: true,
                keep_branches: true,
            },
        },
        &Isolated::identity(Some("Tester"), Some("t@e.invalid")),
        at(),
    );
    let Answer::Said { lines, code } = answer else {
        panic!("{answer:?}");
    };
    let printed: Vec<String> = lines.iter().map(spoken).collect();

    let (answered, said) = swept(
        &f,
        Mode::Prune {
            dry_run: true,
            keep_branches: true,
            repo: Some(f.repo.clone()),
        },
        &sweep::Memory::new().unwrap(),
    );

    assert_eq!(code, 0, "{printed:?}");
    assert_eq!(printed.first(), Some(&format!("workspace: {}", f.ws)));
    assert_eq!(&printed[1..printed.len() - 1], said.as_slice());
    assert_eq!(
        printed.last(),
        Some(&format!(
            "Would remove {} and keep {}. Nothing was removed.",
            purlis_core::counts::counted(
                answered.proposed.len(),
                "finished folder",
                "finished folders"
            ),
            answered.kept.len()
        ))
    );
    // The chat's own flags reached it: its branches kept, so none is said deleted.
    assert!(
        !printed.iter().any(|line| line.contains("delete")),
        "{printed:?}"
    );
}

/// The text of the function `name` in `source`: from its `fn` line to the first line that
/// closes it at the left margin.
fn body<'a>(source: &'a str, name: &str) -> &'a str {
    let from = source
        .find(&format!("fn {name}("))
        .unwrap_or_else(|| panic!("no fn {name}"));
    let rest = &source[from..];
    let to = rest.find("\n}\n").map_or(rest.len(), |at| at + 3);
    &rest[..to]
}

fn source(path: &str) -> String {
    std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join(path)).unwrap()
}

#[test]
fn no_removal_loop_remains_in_prune_or_tidy_linked() {
    purlis_core::unsteered!();
    // R-049: prune removes nothing itself; the sweep does. tidy_linked takes one folder.
    let prune = source("src/prune.rs");
    for removal in [
        "worktree::remove",
        "remove_keeping_branch",
        "piececlaim::removing",
        "drop_carried",
        "each_at_once",
        "loop {",
    ] {
        assert!(
            !prune.contains(removal),
            "prune.rs still removes by itself: `{removal}`"
        );
    }
    let tidy = source("src/dispatchplace.rs");
    for name in ["tidy_linked", "tidy_linked_why"] {
        let text = body(&tidy, name);
        assert!(
            !text.contains("loop {") && !text.contains("for "),
            "{name} walks folders:\n{text}"
        );
    }
}
