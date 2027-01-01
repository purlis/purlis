// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the sweeper clears after a run** (D4.2, #8207, `docs/disk.md`): a real propose run
//! reads real git folders, and the clearing goes over what it read, on disks the test keeps. The
//! sizes are those of `docs/disk.md`'s table: a 1 TB disk is low under 100 GB and at its floor
//! under 15, a 20 GB one under 5 and 2.

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};

use purlis_core::eventlog::Event;
use purlis_core::measure::Volumes;
use purlis_core::measure::sizes::Sizes;
use purlis_core::reposmodel::Pressure;
use purlis_core::sweep::child::Found;
use purlis_core::sweep::clearing::OpenNow;
use purlis_core::sweep::clearing::run::{Clears, OfCaches, caches_after, run, standing_in};
use purlis_core::sweep::removed::Clocks;
use purlis_core::sweep::sweeper::Again;
use purlis_core::sweep::{ClearedBecause, Folder, Limits, Mode, Scope, Swept, Trigger};
use purlis_core::worktree::git::Isolated;

use super::super::{another_clone, cut, swept};
use super::{Bench, CHAT, MountedAt, before, nobody, standing, turn};
use crate::support::git;

pub const GB: u64 = 1_000_000_000;
/// Free of a 1 TB disk: room for everything, low, and under its floor.
pub const ROOM: u64 = 500;
pub const LOW: u64 = 60;
pub const FLOOR: u64 = 10;

/// A pass over what a run read: nobody open, the clocks agreed, unless it says otherwise.
pub struct Pass {
    /// The disks, each a folder it is mounted at, with its free and whole bytes.
    pub disks: Vec<(PathBuf, u64, u64)>,
    pub who: OpenNow,
    /// Who is open from the second time it is asked, where that is not `who`.
    pub who_then: Option<OpenNow>,
    pub events: Vec<Event>,
    /// Whether the event log cannot be read.
    pub no_events: bool,
    pub clocks: Clocks,
    pub sizes: Sizes,
    /// The pressure last known.
    pub was: Pressure,
    /// Whether the run read every folder on the disk.
    pub whole: bool,
    /// The folders the run was for because their chat ended.
    pub asked: Vec<Folder>,
    pub elsewhere: Vec<Found>,
    /// Whether the sweeper is being stopped.
    pub stopped: bool,
    /// The projects whose caches went after it, with nobody open in any.
    pub caches_went: RefCell<Vec<PathBuf>>,
}

impl Pass {
    /// The whole plane on a 1 TB disk with `free` GB free.
    pub fn of(bench: &Bench, free: u64) -> Self {
        Self {
            disks: vec![(bench.plane.clone(), free * GB, 1_000 * GB)],
            who: nobody(),
            who_then: None,
            events: Vec::new(),
            no_events: false,
            clocks: Clocks::Agree,
            sizes: Sizes::none(),
            was: Pressure::Off,
            whole: true,
            asked: Vec::new(),
            elsewhere: Vec::new(),
            stopped: false,
            caches_went: RefCell::default(),
        }
    }

    /// Runs it over `read`, at `now`: each folder that lost something with its reason, in order.
    pub fn run(
        &self,
        bench: &Bench,
        read: &Swept,
        now: jiff::Timestamp,
    ) -> Vec<(String, ClearedBecause)> {
        self.told(bench, read, now).0
    }

    /// [`Pass::run`], the chats told of each folder, and the folders worth reading again.
    pub fn told(&self, bench: &Bench, read: &Swept, now: jiff::Timestamp) -> Did {
        let volumes = self.volumes();
        self.on(&volumes, bench, read, now)
    }

    pub fn volumes(&self) -> Volumes {
        self.disks
            .iter()
            .fold(Volumes::new(), |all, (at, free, size)| {
                all.disk(at, *free, *size)
            })
    }

    /// [`Pass::told`], on the disks `volumes`.
    fn on(&self, volumes: &Volumes, bench: &Bench, read: &Swept, now: jiff::Timestamp) -> Did {
        let (ran, did, told) = self.over(volumes, bench, read, |clears| {
            let ran = run(clears, now);
            caches_after(
                clears,
                &OfCaches {
                    data: &bench.data,
                    nobody: &|_| Ok(Box::new(())),
                    heard: &|went| self.caches_went.borrow_mut().push(went.project.clone()),
                },
                now,
            );
            ran
        });
        let again = ran
            .again
            .into_iter()
            .map(|(folder, wait)| (folder.piece, wait))
            .collect();
        (did, told, again)
    }

    /// `go` with what this pass over `read` is given, and what it heard and told meanwhile.
    pub fn over<T>(
        &self,
        volumes: &Volumes,
        bench: &Bench,
        read: &Swept,
        go: impl FnOnce(&Clears<'_>) -> T,
    ) -> (T, Heard, Told) {
        let asked = Cell::new(0);
        let did = RefCell::new(Vec::new());
        let told = RefCell::new(Vec::new());
        let trash = bench.trash();
        let workspaces: Vec<String> = purlis_core::sweep::sweeper::every_folder(&bench.plane)
            .workspaces()
            .into_iter()
            .map(str::to_owned)
            .collect();
        let came = go(&Clears {
            plane: &bench.plane,
            folders: &read.clearable,
            asked: &self.asked,
            ignored: &read.ignored,
            workspaces: &workspaces,
            was: &|_| self.was.clone(),
            elsewhere: &self.elsewhere,
            whole: &|_| self.whole,
            volume: volumes,
            trigger: Trigger::Timer,
            who: &|| {
                asked.set(asked.get() + 1);
                match &self.who_then {
                    Some(then) if asked.get() > 1 => then.clone(),
                    _ => self.who.clone(),
                }
            },
            events: &|| {
                if self.no_events {
                    return Err(std::io::Error::other("it cannot be read"));
                }
                Ok(self.events.clone())
            },
            clocks: self.clocks,
            mounts: &MountedAt(None),
            records: &bench.records,
            limits: &Limits::default(),
            trash: &trash,
            stuck: &|_| false,
            sizes: &self.sizes,
            isolation: &Isolated::default(),
            stopped: &|| self.stopped,
            heard: &|folder: &Folder, because, _| {
                did.borrow_mut().push((folder.piece.clone(), because));
            },
            told: &|folder: &Folder, open: &OpenNow, _| {
                let ids = standing_in(&bench.plane, folder, open);
                told.borrow_mut().push((folder.piece.clone(), ids));
            },
        });
        (came, did.into_inner(), told.into_inner())
    }
}

/// Each folder that lost something, with its reason.
type Heard = Vec<(String, ClearedBecause)>;
/// The chats told of each folder.
type Told = Vec<(String, Vec<String>)>;
type Did = (Heard, Told, Vec<(String, Again)>);

/// What a propose run reads of the bench's workspace.
pub fn reads(bench: &Bench) -> Swept {
    let scope = Scope::Every {
        ws: vec![bench.f.ws.clone()],
    };
    swept(&bench.plane, scope, Mode::Propose, &bench.records).0
}

/// A commit in `at` that is on no base.
pub fn ahead(at: &Path) {
    std::fs::write(at.join("work.txt"), "work\n").unwrap();
    git(at, &["add", "work.txt"]);
    git(at, &["commit", "-q", "-m", "work"]);
}

/// A commit of the folder `piece`'s own that its base has.
pub fn reaches_its_base(bench: &Bench, piece: &str) {
    let (at, done) = (bench.at(piece), format!("{piece}-done.txt"));
    std::fs::write(at.join(&done), "done\n").unwrap();
    git(&at, &["add", &done]);
    git(&at, &["commit", "-q", "-m", "done"]);
    git(&bench.f.clone, &["merge", "-q", "--no-edit", piece]);
}

/// `one`, with `target/` and `node_modules/`, reached its base; `two`, with both, is ahead of it.
fn both() -> (Bench, [PathBuf; 4]) {
    let bench = Bench::new(&["one", "two"]);
    reaches_its_base(&bench, "one");
    ahead(&bench.at("two"));
    let outputs = [
        bench.build("one", "target"),
        bench.build("one", "node_modules"),
        bench.build("two", "target"),
        bench.build("two", "node_modules"),
    ];
    (bench, outputs)
}

fn hours_later(bench: &Bench, outputs: &[PathBuf]) -> jiff::Timestamp {
    outputs
        .iter()
        .map(|output| bench.since_changed(output, 120))
        .max()
        .unwrap()
}

/// **R-234, as #10749 changes it**: every kind of them while the disk is low, with no yes asked.
/// With room they stay, for no chat is known to have ended there: before, the yes took them.
#[test]
fn a_reached_base_folder_loses_every_unused_build_output_while_the_disk_is_low() {
    purlis_core::unsteered!();
    for free in [LOW, FLOOR] {
        let (bench, outputs) = both();
        let work = bench.at("one").join("notes.txt");
        std::fs::write(&work, "uncommitted").unwrap();
        let now = hours_later(&bench, &outputs);

        let did = Pass::of(&bench, free).run(&bench, &reads(&bench), now);

        let case = format!("{free} GB free: {did:?}");
        let one: Vec<_> = did.iter().filter(|(piece, _)| piece == "one").collect();
        assert_eq!(
            one.first().map(|(_, why)| *why),
            Some(ClearedBecause::Pressure),
            "{case}"
        );
        assert!(!outputs[0].exists(), "target: {case}");
        assert!(!outputs[1].exists(), "node_modules: {case}");
        assert_eq!(std::fs::read_to_string(&work).unwrap(), "uncommitted");
        assert!(bench.at("one").join(".git").exists(), "the folder stays");
    }
}

/// **R-234**: a branch just cut is on its base whole, but no commit was made on it: its work is
/// all uncommitted. It is no folder whose commits reached their base, so it keeps everything
/// while there is room, and all but `target/` when there is not.
#[test]
fn a_folder_with_no_commit_of_its_own_did_not_reach_its_base() {
    purlis_core::unsteered!();
    for (free, goes) in [(ROOM, false), (LOW, true)] {
        let bench = Bench::new(&["one"]);
        let outputs = ["target", "node_modules"].map(|name| bench.build("one", name));
        std::fs::write(bench.at("one").join("notes.txt"), "uncommitted").unwrap();
        let now = hours_later(&bench, &outputs);

        Pass::of(&bench, free).run(&bench, &reads(&bench), now);

        assert_eq!(!outputs[0].exists(), goes, "target, {free} GB free");
        assert!(outputs[1].exists(), "node_modules, {free} GB free");
    }
}

/// **R-235**: an idle folder ahead of its base loses `target/`, and nothing else, only while its
/// disk is low. Until #10749 a low disk above its floor waited for the yes.
#[test]
fn pressure_clears_an_idle_unfinished_target_with_no_yes_asked() {
    purlis_core::unsteered!();
    for (free, goes) in [(ROOM, false), (LOW, true), (FLOOR, true)] {
        let (bench, outputs) = both();
        let now = hours_later(&bench, &outputs);

        Pass::of(&bench, free).run(&bench, &reads(&bench), now);

        let case = format!("{free} GB free");
        assert_eq!(!outputs[2].exists(), goes, "target: {case}");
        assert!(outputs[3].exists(), "node_modules stays: {case}");
        assert!(bench.at("two").join("work.txt").exists(), "{case}");
    }
}

/// **An active chat's folder, and a clock that moved** (R-529, R-613's idle half): nothing goes,
/// though the disk is at its floor.
#[test]
fn a_run_clears_nothing_in_use_and_nothing_while_the_clocks_disagree() {
    purlis_core::unsteered!();
    let (bench, outputs) = both();
    let now = hours_later(&bench, &outputs);
    let read = reads(&bench);
    let floor = || Pass::of(&bench, FLOOR);

    let moved = Pass {
        clocks: Clocks::Disagree,
        ..floor()
    };
    assert_eq!(moved.run(&bench, &read, now), [], "a jump clears nothing");

    // Half an hour after they were used, with nobody there.
    let soon = outputs
        .iter()
        .map(|output| bench.since_changed(output, 30))
        .min()
        .unwrap();
    assert_eq!(floor().run(&bench, &read, soon), [], "used lately");
    assert!(outputs.iter().all(|output| output.exists()));

    // Hours later: a chat in a turn in `one`, one whose turn ended minutes ago, and one that
    // builds. Only `two`, which nobody is in, loses anything.
    let one = bench.at("one");
    let running = vec![super::event(CHAT, "hook.userpromptsubmit", before(now, 90))];
    let mut cleared = Vec::new();
    for (builds, events) in [
        (false, running),
        (false, turn(CHAT, before(now, 90), before(now, 5))),
        (true, turn(CHAT, before(now, 600), before(now, 500))),
    ] {
        let active = Pass {
            who: standing(&one, builds),
            events,
            ..floor()
        };
        cleared.extend(active.run(&bench, &read, now));
        assert!(outputs[0].exists() && outputs[1].exists(), "{cleared:?}");
    }
    assert_eq!(cleared, [("two".to_owned(), ClearedBecause::Pressure)]);
}

/// **R-242, R-615**: a clearing for low disk names the idle chat standing there. With room on the
/// disk an open chat keeps its outputs, though its commits reached their base: until #10749 they
/// went after the yes, and the chat was not told.
#[test]
fn an_open_chats_outputs_go_only_while_the_disk_is_low_and_it_is_told() {
    purlis_core::unsteered!();
    for (free, told) in [
        (LOW, vec![("one".to_owned(), vec![CHAT.to_owned()])]),
        (FLOOR, vec![("one".to_owned(), vec![CHAT.to_owned()])]),
        (ROOM, Vec::new()),
    ] {
        let bench = Bench::new(&["one"]);
        reaches_its_base(&bench, "one");
        let outputs = [bench.build("one", "target")];
        let now = hours_later(&bench, &outputs);
        let idle = Pass {
            who: standing(&bench.at("one"), false),
            events: turn(CHAT, before(now, 300), before(now, 200)),
            ..Pass::of(&bench, free)
        };

        let (did, heard, _) = idle.told(&bench, &reads(&bench), now);

        assert_eq!(did.len(), told.len(), "{free} GB free: {did:?}");
        assert_eq!(outputs[0].exists(), told.is_empty(), "{free} GB free");
        assert_eq!(heard, told, "{free} GB free");
    }
}

/// **R-239**: an output another folder's link resolves into stays, and so does everything of a
/// workspace with a folder whose links could not be read.
#[test]
fn a_link_from_another_folder_keeps_the_output_it_resolves_into() {
    purlis_core::unsteered!();
    let (bench, outputs) = both();
    // An untracked link in `two` to a folder deep in `one`'s `target/`.
    std::os::unix::fs::symlink(outputs[0].join("debug/deps"), bench.at("two").join("deps"))
        .unwrap();
    let now = hours_later(&bench, &outputs);
    let read = reads(&bench);

    Pass::of(&bench, FLOOR).run(&bench, &read, now);

    assert!(outputs[0].exists(), "linked into: {:?}", read.clearable);
    assert!(!outputs[1].exists(), "nothing links into node_modules");
    assert!(!outputs[2].exists(), "nor into the other folder's target");

    let (bench, outputs) = both();
    // git cannot read `two` now: what it links into is not known.
    std::fs::write(bench.at("two").join(".git"), "gitdir: /nowhere\n").unwrap();
    let now = hours_later(&bench, &outputs);
    let read = reads(&bench);
    assert_eq!(read.clearable, [], "an unread link keeps every folder");
    assert_eq!(Pass::of(&bench, FLOOR).run(&bench, &read, now), []);
    assert!(outputs.iter().all(|output| output.exists()));
}

/// **R-243**: two disks, one of them low. Only the low one's folders lose anything for it, a
/// large disk and a small one each by its own limits.
#[test]
fn pressure_clearing_runs_only_on_the_pressured_filesystem() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["one"]);
    ahead(&bench.at("one"));
    let clone = another_clone(&bench.f, "beta", "web");
    std::fs::write(clone.join(".gitignore"), "target/\n").unwrap();
    std::fs::write(clone.join("Cargo.toml"), "[workspace]\n").unwrap();
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-q", "-m", "it builds"]);
    let far = cut(&bench.plane, "beta", "web", "far");
    ahead(&far);
    let there = far.join("target");
    std::fs::create_dir_all(&there).unwrap();
    std::fs::write(there.join("made.txt"), "1234").unwrap();
    let here = bench.build("one", "target");
    let outputs = [here.clone(), there.clone()];
    let now = hours_later(&bench, &outputs);
    let scope = Scope::Every {
        ws: vec![bench.f.ws.clone(), "beta".to_owned()],
    };
    let read = swept(&bench.plane, scope, Mode::Propose, &bench.records).0;
    let beta = bench.plane.join("workspaces/beta");

    // Eight GB free is under the floor of a 1 TB disk, and room enough on a 20 GB one.
    let two = Pass {
        disks: vec![
            (bench.plane.clone(), 8 * GB, 20 * GB),
            (beta, 8 * GB, 1_000 * GB),
        ],
        ..Pass::of(&bench, 8)
    };
    let did = two.run(&bench, &read, now);

    assert_eq!(did, [("far".to_owned(), ClearedBecause::Pressure)]);
    assert!(here.exists() && !there.exists());
}

/// **R-238**: what waits in the trash counts as free, so a second pass clears nothing more while
/// the first one's bytes are still to be deleted.
#[test]
fn a_run_counts_what_waits_in_the_trash_as_free() {
    purlis_core::unsteered!();
    let bench = Bench::new(&["one", "two"]);
    reaches_its_base(&bench, "one");
    reaches_its_base(&bench, "two");
    let outputs = [bench.build("one", "target"), bench.build("two", "target")];
    let now = hours_later(&bench, &outputs);
    let read = reads(&bench);
    // Low under 100 GB, and it stops at 105: `one`'s 60 GB are enough.
    let mut low = Pass::of(&bench, LOW);
    low.sizes = bench.sizes("one", &[("target", 60 * GB)]);
    let first = low.run(&bench, &read, now);
    assert_eq!(first, [("one".to_owned(), ClearedBecause::Pressure)]);

    let bench = Bench::new(&["one", "two"]);
    ahead(&bench.at("one"));
    ahead(&bench.at("two"));
    let outputs = [bench.build("one", "target"), bench.build("two", "target")];
    let now = hours_later(&bench, &outputs);
    let read = reads(&bench);
    let mut floor = Pass::of(&bench, FLOOR);
    floor.sizes = bench.sizes("one", &[("target", 100 * GB)]);
    for (pass, cleared) in [(1, 1), (2, 0)] {
        let did = floor.run(&bench, &read, now);
        assert_eq!(did.len(), cleared, "pass {pass}: {did:?}");
    }
    assert_eq!(outputs.iter().filter(|output| output.exists()).count(), 1);
}

/// An output nothing measured is walked in the trash: 10 bytes short of the stop, one folder is
/// enough. And what another project of this machine moved to its trash counts too.
#[test]
fn a_run_counts_unmeasured_trash_and_another_project_s() {
    purlis_core::unsteered!();
    let two = || {
        let bench = Bench::new(&["one", "two"]);
        for piece in ["one", "two"] {
            ahead(&bench.at(piece));
            std::fs::write(bench.build(piece, "target").join("made.txt"), "0123456789").unwrap();
        }
        let outputs = ["one", "two"].map(|piece| bench.at(piece).join("target"));
        let now = hours_later(&bench, &outputs);
        (bench, now)
    };
    let (bench, now) = two();
    // Low since it fell under 100 GB, it stops at 105.
    let short = Pass {
        disks: vec![(bench.plane.clone(), 105 * GB - 10, 1_000 * GB)],
        was: Pressure::On { threshold: 100e9 },
        ..Pass::of(&bench, LOW)
    };
    assert_eq!(short.run(&bench, &reads(&bench), now).len(), 1);

    let (other, then) = two();
    let mut floor = Pass::of(&other, FLOOR);
    floor.sizes = other.sizes("one", &[("target", 100 * GB)]);
    assert_eq!(floor.run(&other, &reads(&other), then).len(), 1);
    let (bench, now) = two();
    let read = reads(&bench);
    let disk = Volumes::new()
        .disk(&bench.plane, FLOOR * GB, 1_000 * GB)
        .also(&other.plane, &bench.plane);
    let elsewhere = vec![Found {
        state: other.state.clone(),
        plane: other.plane.clone(),
        project_state: other.project_state.clone(),
    }];
    let beside = Pass {
        elsewhere,
        ..Pass::of(&bench, FLOOR)
    };
    assert_eq!(
        beside.on(&disk, &bench, &read, now).0,
        [],
        "100 GB wait there"
    );
    // Without them, it goes on.
    assert!(!Pass::of(&bench, FLOOR).run(&bench, &read, now).is_empty());
}

/// A build that has built before writes only deep in `target/`: it is in use all the same.
#[test]
fn a_run_keeps_a_target_whose_last_build_wrote_only_deep_in_it() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    ahead(&bench.at("one"));
    let target = bench.at("one").join("target");
    let now = bench.since_changed(&target, 120);
    // Ten minutes before the run, by the file's own time.
    let deep = target.join("debug/deps/made.o");
    std::fs::write(&deep, "1").unwrap();
    let ago = std::time::UNIX_EPOCH
        + std::time::Duration::from_millis(
            u64::try_from(before(now, 10).as_millisecond()).unwrap(),
        );
    let file = std::fs::File::options().write(true).open(&deep).unwrap();
    file.set_modified(ago).unwrap();

    let did = Pass::of(&bench, FLOOR).run(&bench, &reads(&bench), now);

    assert_eq!(did, []);
    assert!(target.exists());
}

/// A run of some folders cannot say which comes first: it clears none for low disk space.
#[test]
fn a_run_of_some_folders_clears_nothing_for_low_disk() {
    purlis_core::unsteered!();
    let (bench, outputs) = both();
    let now = hours_later(&bench, &outputs);
    let read = reads(&bench);
    for free in [LOW, FLOOR] {
        let some = Pass {
            whole: false,
            ..Pass::of(&bench, free)
        };
        assert_eq!(some.run(&bench, &read, now), [], "{free} GB free");
    }
    // The control: one that read them all does.
    assert!(!Pass::of(&bench, LOW).run(&bench, &read, now).is_empty());
}

/// **R-233**: with *Remove finished* off no folder goes, and a finished one's unused build
/// outputs still do while the disk is low, with no yes asked.
#[test]
fn with_remove_finished_off_an_unused_reached_base_target_is_still_cleared() {
    purlis_core::unsteered!();
    let bench = Bench::built(&["target"]);
    let one = bench.at("one");
    // Its work is on its base: the folder is finished.
    ahead(&one);
    git(&bench.f.clone, &["merge", "-q", "--ff-only", "one"]);
    let now = bench.later();
    // A run in `Propose` is what runs while *Remove finished* is off.
    let read = reads(&bench);
    assert_eq!(read.proposed.len(), 1, "{read:?}");
    assert!(read.removed.is_empty());

    let did = Pass::of(&bench, LOW).run(&bench, &read, now);

    assert_eq!(did, [("one".to_owned(), ClearedBecause::Pressure)]);
    assert!(one.join("work.txt").exists() && !one.join("target").exists());
}

/// **R-189 is of removing folders alone since #10749**: the mark of the person's yes says nothing of
/// clearing, whether there is none, it is another machine's, or it is cut short.
#[test]
fn a_run_clears_alike_whatever_the_mark_of_the_yes_holds() {
    purlis_core::unsteered!();
    let mark = r#"{"v":1,"answered":"2026-12-29T09:00:00Z","device":"another","list":{}}"#;
    for kept in [None, Some(mark), Some(&mark[..40])] {
        let (bench, outputs) = both();
        if let Some(mark) = kept {
            std::fs::write(bench.state.join("sweep-consent.json"), mark).unwrap();
        }
        let now = hours_later(&bench, &outputs);
        let did = Pass::of(&bench, LOW).run(&bench, &reads(&bench), now);
        assert_eq!(did.len(), 2, "{kept:?}: {did:?}");
    }
}
