// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **An idle project's caches go when the disk stays low** (D-DISK-12, #10751, `docs/disk.md`):
//! `sweep::caches::clear` over real cache homes in a data home of the test's own, on a disk the test
//! says. **The clock is the run's own**, counted from the homes' own times on the disk, so no test
//! sleeps or reads the real clock (R-606).

use std::cell::{Cell, RefCell};
use std::path::{Path, PathBuf};
use std::time::Duration;

use jiff::Timestamp;
use purlis_core::reposmodel::Pressure;
use purlis_core::sandbox::caches::{CacheHome, home_of};
use purlis_core::sandbox::{Denied, Machine, Os};
use purlis_core::secrets::Env;
use purlis_core::sweep::Limits;
use purlis_core::sweep::caches::{self, Clears, Went, home_in};
use purlis_core::sweep::order::Room;

mod a_chat_of_a_cleared_project_starts_and_builds_as_on_a_first_run;
mod a_crash_leaves_a_whole_cache_home_or_none;
mod a_project_somebody_may_have_open_is_told;
mod a_start_never_waits_for_the_look_at_a_home;
mod an_idle_projects_caches_go_while_the_disk_is_low;
mod caches_that_cannot_be_judged_are_kept;
mod the_compile_caches_of_a_project_share_one_size_limit;

pub const GB: u64 = 1_000_000_000;
/// What each home holds, as the test's disk counts it.
pub const HOME: u64 = 2 * GB;
pub const DAY: Duration = Duration::from_secs(24 * 60 * 60);

/// **The bench**: a data home, and the projects whose caches it holds. The disk is 20 GB, low under
/// 5, at its floor under 2, and has room again at 6.
pub struct Bench {
    _dir: tempfile::TempDir,
    pub base: PathBuf,
    pub data: PathBuf,
    /// When the bench was made, by its files' own times.
    pub made: Timestamp,
    homes: RefCell<Vec<PathBuf>>,
    /// Free while every home is there.
    pub free: Cell<u64>,
    /// The projects somebody is open in, and those of which it is not known.
    pub open: RefCell<Vec<PathBuf>>,
    pub stopped: Cell<bool>,
}

impl Bench {
    /// A disk with `free` GB of its 20 free.
    pub fn new(free: u64) -> Self {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path().canonicalize().unwrap();
        let data = base.join("data");
        std::fs::create_dir_all(data.join("cache-homes")).unwrap();
        let made = data.symlink_metadata().unwrap().modified().unwrap();
        Self {
            _dir: dir,
            base,
            data,
            made: made.try_into().unwrap(),
            homes: RefCell::default(),
            free: Cell::new(free * GB),
            open: RefCell::default(),
            stopped: Cell::new(false),
        }
    }

    /// Forty days on: when every look here is, unless it says otherwise.
    pub fn now(&self) -> Timestamp {
        self.made.checked_add(40 * DAY).unwrap()
    }

    /// A project `name` whose caches a chat last used as it started, `days` before [`Bench::now`].
    pub fn idle(&self, name: &str, days: u32) -> PathBuf {
        let project = self.base.join("projects").join(name);
        std::fs::create_dir_all(&project).unwrap();
        let home = self.home(&project);
        for below in ["cargo/registry/src", "npm/_cacache", "sccache/full/steward"] {
            std::fs::create_dir_all(home.join(below)).unwrap();
            std::fs::write(home.join(below).join("cached"), "1234").unwrap();
        }
        let note = home.join(".purlis-project");
        std::fs::write(&note, project.display().to_string()).unwrap();
        self.started(&project, days);
        self.homes.borrow_mut().push(home);
        project
    }

    /// The last chat of `project` started `days` before [`Bench::now`].
    pub fn started(&self, project: &Path, days: u32) {
        let at = self.now().checked_sub(days * DAY).unwrap();
        self.started_at(project, at);
    }

    pub fn started_at(&self, project: &Path, at: Timestamp) {
        std::fs::File::options()
            .write(true)
            .open(self.home(project).join(".purlis-project"))
            .unwrap()
            .set_modified(at.into())
            .unwrap();
    }

    pub fn home(&self, project: &Path) -> PathBuf {
        home_in(&self.data, project)
    }

    /// What a chat's start in `project` makes and hands its tools.
    pub fn starts(&self, project: &Path) -> CacheHome {
        let machine = Machine {
            env: Env::of(&[("PURLIS_DATA_HOME", self.data.to_str().unwrap())]),
            home: Some(self.base.join("home")),
            os: Os::Linux,
        };
        let home = home_of(&machine, project, &Denied::default()).expect("a cache home");
        home.prepare().expect("the chat starts");
        home
    }

    pub fn has_its_caches(&self, project: &Path) -> bool {
        let whole = ["cargo/registry/src", "npm/_cacache", "sccache/full/steward"]
            .iter()
            .all(|below| self.home(project).join(below).join("cached").is_file());
        assert!(
            whole || !self.home(project).exists(),
            "a home is whole, or not there"
        );
        whole
    }

    /// The disk, each home's bytes free once it is gone.
    pub fn room(&self) -> Room {
        let gone = self.homes.borrow().iter().filter(|at| !at.exists()).count();
        Room {
            free: self.free.get() + HOME * u64::try_from(gone).unwrap(),
            coming: 0,
            size: 20 * GB,
        }
    }

    pub fn pressure(&self) -> Pressure {
        let room = self.room();
        Pressure::next(room.free, room.size, &Pressure::Off, &Limits::default())
    }

    /// A look at [`Bench::now`]: the projects whose caches went, in order.
    pub fn look(&self) -> Vec<PathBuf> {
        self.look_at(self.now())
    }

    pub fn look_at(&self, now: Timestamp) -> Vec<PathBuf> {
        let heard = RefCell::new(Vec::new());
        let went = caches::clear(
            &Clears {
                data: &self.data,
                now,
                limits: &Limits::default(),
                nobody: &|project| {
                    if self.open.borrow().iter().any(|open| open == project) {
                        return Err("a chat is open".to_owned());
                    }
                    Ok(Box::new(()))
                },
                stopped: &|| self.stopped.get(),
                heard: &|went: &Went| heard.borrow_mut().push(went.clone()),
            },
            &self.pressure(),
            &mut || Ok(self.room()),
        );
        assert_eq!(heard.into_inner(), went, "each is heard as it goes");
        went.into_iter().map(|one| one.project).collect()
    }
}
