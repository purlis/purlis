// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **`sweep::clear` takes a folder's build outputs and nothing else** (D4.1, #8206, design §5.1,
//! `docs/disk.md`). Each test runs on real git with one clone, its real intent records and
//! Removed in a data home of the test's own, and the real deleting child, run as the subcommand
//! runs it. **The clock is the run's own**: an hour after the outputs' own times on the disk, so
//! no test sleeps or reads the real clock (R-606).

use std::cell::{Cell, RefCell};
use std::ffi::OsString;
use std::io;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use purlis_core::dispatchplace::OpenChats;
use purlis_core::eventlog::Event;
use purlis_core::forge::budget::VirtualClock;
use purlis_core::measure::sizes::{FolderSizes, Sizes};
use purlis_core::piececlaim::{self, Act, Live};
use purlis_core::pieces::Who;
use purlis_core::sweep::child::{self, Outcome};
use purlis_core::sweep::clearing::{Clearing, OpenChat, OpenNow};
use purlis_core::sweep::deleter::{ByHand, HeldWalk};
use purlis_core::sweep::intent::StateRecords;
use purlis_core::sweep::mounts::Mounts;
use purlis_core::sweep::queue::Later;
use purlis_core::sweep::removed::{Clocks, Removed};
use purlis_core::sweep::trash::{self, Places, Rename};
use purlis_core::sweep::{
    self, Cleared, ClearedBecause, Folder, LastCommit, Limits, Mark, Records, Step, StepKind,
    TrashPath, Trigger,
};
use purlis_core::worktree::Located;
use purlis_core::worktree::git::Isolated;
use purlis_same_user::{HeldDirectory, PrivateDirectory};

use crate::support::{self, Fixture, git};

mod a_clearing_on_another_disk_is_skipped_by_the_sweep_and_done_in_place_by_the_person;
mod a_clearing_rolls_forward_from_a_stop_after_every_write;
mod a_clearing_writes_one_removed_line_per_folder_with_no_restore;
mod a_failed_clearing_rename_is_refused_with_its_fail_why_and_the_rest_go;
mod a_folder_a_chat_uses_keeps_its_build_outputs;
mod a_link_planted_as_target_is_refused_and_the_claim_is_unchanged;
mod a_run_clears_what_it_read;
mod a_running_build_keeps_target_past_the_hour;
mod an_ended_chats_build_outputs_go_by_themselves;
mod an_idle_projects_caches_go_after_the_build_outputs;
mod build_outputs_are_cleared_with_no_first_yes;
mod build_outputs_stay_inside_the_folder;
mod build_outputs_used_in_the_last_hour_are_kept;
mod clear_returns_what_it_cleared_and_what_it_refused;
mod enospc_on_a_clearing_line_follows_the_reserve_rule;
mod pressure_on_an_unfinished_folder_clears_only_target;
mod the_person_clears_the_folders_they_chose;
mod uncommitted_work_is_never_cleared;
mod unused_since_is_read_from_eventlog_finishes;

/// The chat the tests put in a folder.
pub const CHAT: &str = "01JDQ8Z2X5M3N4P6Q7R8S9T0VC";
/// `EXDEV`, 18 on Linux and on macOS alike.
pub const EXDEV: i32 = 18;
/// `EACCES`, 13 on Linux and on macOS alike.
pub const EACCES: i32 = 13;

/// The process dies just after a rename.
pub const DIES: i32 = -1;

/// **A rename a test scripts**: each errno in turn, `0` a rename on the disk, [`DIES`] one that
/// is the process's last act, and the disk's own once they are used up.
#[derive(Default)]
pub struct Scripted {
    answers: Mutex<Vec<i32>>,
    /// The names renamed on the disk, in order.
    pub renamed: Mutex<Vec<String>>,
}

impl Scripted {
    pub fn answering(errnos: &[i32]) -> Self {
        Self {
            answers: Mutex::new(errnos.iter().rev().copied().collect()),
            renamed: Mutex::default(),
        }
    }
}

impl Rename for Scripted {
    fn rename(
        &self,
        from: &HeldDirectory,
        name: &str,
        into: &PrivateDirectory,
        to: &str,
    ) -> io::Result<()> {
        let answer = self.answers.lock().unwrap().pop().unwrap_or(0);
        if answer != 0 && answer != DIES {
            return Err(io::Error::from_raw_os_error(answer));
        }
        trash::OnDisk.rename(from, name, into, to)?;
        self.renamed.lock().unwrap().push(name.to_owned());
        assert_ne!(answer, DIES, "the process died after a rename");
        Ok(())
    }
}

/// What the core handed on to the deleting child: each mark's id, in order.
#[derive(Debug, Default)]
pub struct Handed(Mutex<Vec<ulid::Ulid>>);

impl Later for Handed {
    fn later(&self, mark: ulid::Ulid) {
        self.0.lock().unwrap().push(mark);
    }
}

/// The clearing a test asks: the person's, of a folder nobody is in, unless it says otherwise.
pub struct Ask<'a> {
    pub because: ClearedBecause,
    pub reached_base: bool,
    pub keep: Vec<PathBuf>,
    pub who: OpenNow,
    pub events: Vec<Event>,
    pub clocks: Clocks,
    pub sizes: Option<&'a Sizes>,
    /// What the mount table says is mounted, where a test says something is.
    pub mounted: MountedAt,
    /// Run as the host is asked who is open: after git was read, before anything moves.
    pub midway: Option<Box<dyn Fn() + 'a>>,
}

impl Default for Ask<'_> {
    fn default() -> Self {
        Self {
            because: ClearedBecause::You,
            reached_base: false,
            keep: Vec::new(),
            who: nobody(),
            events: Vec::new(),
            clocks: Clocks::Agree,
            sizes: None,
            mounted: MountedAt(None),
            midway: None,
        }
    }
}

/// A mount table with one mount in it, or none.
#[derive(Default)]
pub struct MountedAt(pub Option<PathBuf>);

impl Mounts for MountedAt {
    fn below(&self, folder: &Path) -> io::Result<Option<PathBuf>> {
        Ok(self.0.clone().filter(|at| at.starts_with(folder)))
    }
}

/// A clearing low disk space asks, of a folder whose commits are not on its base.
pub fn under_pressure<'a>() -> Ask<'a> {
    Ask {
        because: ClearedBecause::Pressure,
        ..Ask::default()
    }
}

pub fn nobody() -> OpenNow {
    OpenNow {
        open: OpenChats::nobody(),
        chats: Vec::new(),
    }
}

/// [`CHAT`] standing at `at`, holding a build slot where `builds`.
pub fn standing(at: &Path, builds: bool) -> OpenNow {
    OpenNow {
        open: OpenChats {
            stand_at: vec![at.to_path_buf()],
            ..OpenChats::nobody()
        },
        chats: vec![OpenChat {
            id: Some(CHAT.to_owned()),
            at: at.to_path_buf(),
            builds,
            idle_since: None,
        }],
    }
}

/// An event of chat `chat`'s own run at `at`.
pub fn event(chat: &str, kind: &str, at: jiff::Timestamp) -> Event {
    let ms = u64::try_from(at.as_millisecond()).unwrap();
    Event {
        v: 1,
        device_id: "here".to_owned(),
        seq: ms,
        ulid: ulid::Ulid::from_parts(ms, 1).to_string(),
        chat: Some(chat.to_owned()),
        run: Some("run".to_owned()),
        parent_run: None,
        kind: kind.to_owned(),
        body: serde_json::json!({}),
    }
}

/// A turn of `chat` that began at `from` and ended at `to`.
pub fn turn(chat: &str, from: jiff::Timestamp, to: jiff::Timestamp) -> Vec<Event> {
    vec![
        event(chat, "hook.userpromptsubmit", from),
        event(chat, "hook.stop", to),
    ]
}

/// `minutes` before `now`.
pub fn before(now: jiff::Timestamp, minutes: i64) -> jiff::Timestamp {
    now.checked_sub(jiff::SignedDuration::from_mins(minutes))
        .unwrap()
}

/// **The bench**: a plane whose clone `api` builds with Cargo and npm and ignores what they
/// write, and branch folders cut from it.
pub struct Bench {
    _dir: tempfile::TempDir,
    pub f: Fixture,
    pub data: PathBuf,
    pub plane: PathBuf,
    pub state: PathBuf,
    pub project_state: PathBuf,
    pub records: StateRecords,
    pub clock: VirtualClock,
    pub rename: Scripted,
    /// Asked of nothing: with a queue, the deleting child deletes, never the core.
    deleter: ByHand,
    handed: Handed,
    /// What `heard` was told.
    pub heard: RefCell<Vec<(String, u64)>>,
    /// How often who is open was asked.
    pub asked: Cell<usize>,
}

/// What the clone ignores: what builds and the harness write, and a task's own `results/`.
const IGNORED: &str =
    "target/\nnode_modules/\ndist/\n__pycache__/\n.claude/.cc-writes/\nresults/\n";

impl Bench {
    /// A bench whose folders are `pieces`.
    pub fn new(pieces: &[&str]) -> Self {
        let f = support::plane_with_clone("api");
        for (path, text) in [
            (".gitignore", IGNORED),
            ("Cargo.toml", "[workspace]\n"),
            ("package.json", "{}\n"),
            ("app/package.json", "{}\n"),
            ("app/Cargo.toml", "[workspace]\n"),
        ] {
            let at = f.clone.join(path);
            std::fs::create_dir_all(at.parent().unwrap()).unwrap();
            std::fs::write(&at, text).unwrap();
        }
        git(&f.clone, &["add", "."]);
        git(&f.clone, &["commit", "-q", "-m", "it builds"]);
        for piece in pieces {
            let code = purlis_core::piececmd::add(
                &f.plane,
                &f.ws,
                &f.repo,
                piece,
                None,
                Some(purlis_core::piececmd::HEAD),
                None,
                None,
                &Who::here(None, None, None),
                jiff::Timestamp::from_second(1_764_000_000).unwrap(),
                &mut |_| {},
            );
            assert_eq!(code, 0, "{piece} was not cut");
        }
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().canonicalize().unwrap().join("data");
        std::fs::create_dir_all(&data).unwrap();
        let plane = f.plane.canonicalize().unwrap();
        let state = purlis_core::appstate::made_in_for_tests(&data, &plane).unwrap();
        let project_state = purlis_core::names::state(&plane);
        std::fs::create_dir_all(&project_state).unwrap();
        let records = StateRecords::at(&state)
            .with_project(&project_state)
            .with_plane(&plane);
        Self {
            _dir: dir,
            f,
            data,
            plane,
            state,
            project_state,
            records,
            clock: VirtualClock::new(1_764_000_000_000, 0),
            rename: Scripted::default(),
            deleter: ByHand::new(),
            handed: Handed::default(),
            heard: RefCell::default(),
            asked: Cell::new(0),
        }
    }

    /// [`Bench::new`] with one folder, `one`, holding each of `outputs` with a file in it.
    pub fn built(outputs: &[&str]) -> Self {
        let bench = Self::new(&["one"]);
        for output in outputs {
            bench.build("one", output);
        }
        bench
    }

    pub fn folder(&self, piece: &str) -> Folder {
        Folder {
            ws: self.f.ws.clone(),
            repo: self.f.repo.clone(),
            piece: piece.to_owned(),
        }
    }

    /// Where the branch folder `piece` is.
    pub fn at(&self, piece: &str) -> PathBuf {
        purlis_core::worktree::path_for(&self.plane, &self.f.ws, &self.f.repo, piece).unwrap()
    }

    /// A build output of `piece` at `below`: a folder with a folder and a four-byte file in it.
    pub fn build(&self, piece: &str, below: &str) -> PathBuf {
        let out = self.at(piece).join(below);
        std::fs::create_dir_all(out.join("debug/deps")).unwrap();
        std::fs::write(out.join("made.txt"), "1234").unwrap();
        out
    }

    /// [`CHAT`], open and standing nowhere here, takes `one` for a commit at `now`: who is open.
    pub fn claimed(&self, now: jiff::Timestamp) -> OpenNow {
        let live = vec![Live {
            id: CHAT.to_owned(),
            chat: Some(7),
            back: true,
            title: None,
        }];
        piececlaim::take(
            &self.plane,
            &Located {
                workspace: self.f.ws.clone(),
                repo: self.f.repo.clone(),
                piece: "one".to_owned(),
            },
            &Who::here(None, Some("7".to_owned()), None).for_chat(Some(CHAT.to_owned())),
            Some(&live),
            Act::Commit,
            now,
        )
        .unwrap();
        let mut who = standing(&self.plane, false);
        who.open.live = Some(live);
        who
    }

    /// `minutes` after the latest time of `output`, or of anything directly in it, on the disk.
    pub fn since_changed(&self, output: &Path, minutes: i64) -> jiff::Timestamp {
        let times = |path: &Path| {
            let meta = path.symlink_metadata().unwrap();
            [
                i128::from(meta.ctime()) * 1_000_000_000 + i128::from(meta.ctime_nsec()),
                i128::from(meta.mtime()) * 1_000_000_000 + i128::from(meta.mtime_nsec()),
            ]
        };
        let latest = std::fs::read_dir(output)
            .unwrap()
            .flat_map(|entry| times(&entry.unwrap().path()))
            .chain(times(output))
            .max()
            .unwrap();
        before(jiff::Timestamp::from_nanosecond(latest).unwrap(), -minutes)
    }

    /// Two hours after every folder at the top of `one` was written.
    pub fn later(&self) -> jiff::Timestamp {
        std::fs::read_dir(self.at("one"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .filter(|path| path.symlink_metadata().unwrap().is_dir())
            .map(|path| self.since_changed(&path, 120))
            .max()
            .unwrap()
    }

    pub fn trash(&self) -> TrashPath<'_> {
        TrashPath {
            places: Places {
                plane: &self.plane,
                state: &self.state,
                project_state: &self.project_state,
            },
            rename: &self.rename,
            deleter: &self.deleter,
            time: &self.clock,
            queue: Some(&self.handed),
        }
    }

    /// `clear` of `paths` in `piece`, as `ask` says, at `now`, recording in `records`.
    pub fn clear_in(
        &self,
        records: &dyn Records,
        piece: &str,
        ask: &Ask<'_>,
        paths: &[PathBuf],
        now: jiff::Timestamp,
    ) -> Cleared {
        let folder = self.folder(piece);
        let commit = LastCommit {
            sha: "ab12".to_owned(),
            subject: "it builds".to_owned(),
            at: "2026-01-01T00:00:00Z".to_owned(),
        };
        let trash = self.trash();
        let limits = Limits::default();
        let who = || {
            self.asked.set(self.asked.get() + 1);
            if let Some(midway) = &ask.midway {
                midway();
            }
            ask.who.clone()
        };
        let events = || Ok(ask.events.clone());
        let heard = |folder: &Folder, bytes: u64| {
            self.heard.borrow_mut().push((folder.piece.clone(), bytes));
        };
        sweep::clear(
            &self.plane,
            &Clearing {
                folder: &folder,
                because: ask.because,
                reached_base: ask.reached_base,
                low: ask.because == ClearedBecause::Pressure,
                branch: piece,
                base: "main",
                title: None,
                last_commit: &commit,
                trigger: Trigger::Timer,
                keep: &ask.keep,
                who: &who,
                events: &events,
                clocks: ask.clocks,
                mounts: &ask.mounted,
                records,
                limits: &limits,
                trash: &trash,
                sizes: ask.sizes,
                isolation: &Isolated::default(),
                heard: &heard,
            },
            paths,
            now,
        )
    }

    /// [`Bench::clear_in`] of folder `one`, in the real records.
    pub fn clear(&self, ask: &Ask<'_>, paths: &[PathBuf], now: jiff::Timestamp) -> Cleared {
        self.clear_in(&self.records, "one", ask, paths, now)
    }

    /// The marks handed to the child since last asked.
    pub fn handed(&self) -> Vec<ulid::Ulid> {
        std::mem::take(&mut *self.handed.0.lock().unwrap())
    }

    /// The deleting child, run on `mark` as the subcommand runs it.
    pub fn child(&self, mark: ulid::Ulid, now: jiff::Timestamp) -> Outcome {
        self.child_among(mark, now, &MountedAt(None))
    }

    /// [`Bench::child`], with `mounted` for its mount table.
    pub fn child_among(
        &self,
        mark: ulid::Ulid,
        now: jiff::Timestamp,
        mounted: &MountedAt,
    ) -> Outcome {
        child::run(
            Some(&self.data),
            &[OsString::from(mark.to_string())],
            &HeldWalk::new().with_mounts(mounted),
            &Limits::default(),
            now,
        )
    }

    /// Every mark of the workspace, with its steps.
    pub fn marks(&self) -> Vec<(Mark, Vec<Step>)> {
        self.records
            .every_mark(&self.f.ws)
            .unwrap()
            .into_iter()
            .map(|mark| {
                let steps = self.records.steps_of(mark.id).unwrap().unwrap();
                (mark, steps)
            })
            .collect()
    }

    /// The kinds of the steps of the one mark there is; none where there is no mark.
    pub fn kinds(&self) -> Vec<StepKind> {
        let marks = self.marks();
        assert!(marks.len() <= 1, "one mark: {marks:?}");
        marks
            .iter()
            .flat_map(|(_, steps)| steps.iter().map(Step::kind))
            .collect()
    }

    /// The workspace's Removed.
    pub fn removed(&self, now: jiff::Timestamp) -> Vec<purlis_core::sweep::removed::Entry> {
        Removed::at(&self.state)
            .read(&self.f.ws, now, Limits::default().keep_for)
            .unwrap()
            .entries
    }

    /// What recovery answers for the workspace, from `records`.
    pub fn recover(&self, records: &dyn Records, now: jiff::Timestamp) -> sweep::Recovered {
        let trash = self.trash();
        sweep::recover(
            &self.plane,
            std::slice::from_ref(&self.f.ws),
            &sweep::Recovering {
                records,
                trash: Some(&trash),
                limits: &Limits::default(),
                isolation: &Isolated::default(),
                restore: &|_, _| {},
                rolls_forward: true,
            },
            now,
        )
    }

    /// Sizes in which each of `outputs` of `piece` holds these bytes.
    pub fn sizes(&self, piece: &str, outputs: &[(&str, u64)]) -> Sizes {
        let mut sizes = Sizes::none();
        let folder = self.folder(piece);
        sizes.set_outputs(
            &folder,
            outputs
                .iter()
                .map(|(path, bytes)| ((*path).to_owned(), *bytes))
                .collect(),
        );
        sizes.set(
            folder,
            FolderSizes {
                total: None,
                build_outputs: None,
                measured_at: 0,
                dirty: false,
            },
        );
        sizes
    }
}
