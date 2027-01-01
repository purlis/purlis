// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The projects this machine is the home of** (ADR 0134, #10618): what a session host with no
//! window opens at its own start, kept in `<config>/purlisd/home-projects.json`
//! (`docs/plane-format.md`).
//!
//! **The list is not an approval.** It says which projects to open and never that one may: each
//! is put to the gate ([`crate::projectgate`]) at every start, as it is on this disk then, and one
//! that does not pass stays closed and says why. A list that cannot be read opens nothing and is
//! never written over. It names projects and folders alone: no key, no value of a project's
//! settings and nothing of its chats.
//!
//! **A paired runner is no project's home**: what it holds is its desktop's.
//!
//! **An approval is kept with this machine's recent projects**, the newest
//! [`crate::machine::MOST_RECENTS`] of them, so a project of the list whose approval has gone
//! from there stays closed at the next start until it is approved again.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use purlis_host::Left;
use purlis_session_protocol::session::{AtHome, HomeStands};
use serde::{Deserialize, Serialize};

use crate::filelock;
use crate::projectgate::{self, Gate, Passed};

/// The file, in the folder every version of the session host shares ([`crate::machine::charterd`]).
pub const FILE: &str = "home-projects.json";

/// The format's version. A list of another one is not read, and not written over.
const VERSION: u32 = 1;

/// One read and write of the list at a time in this process, which alone writes it: only the host
/// that is the home on this machine does ([`Homes`]).
static WRITING: Mutex<()> = Mutex::new(());

/// One project of the list.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Kept {
    /// The id the host holds it by.
    pub project: String,
    /// Its root, resolved.
    pub path: PathBuf,
}

#[derive(Serialize, Deserialize)]
struct OnDisk {
    version: u32,
    projects: Vec<Kept>,
}

/// Every project the list in `config` names, in the order they were kept.
pub fn kept(config: &Path) -> Result<Vec<Kept>, String> {
    let file = crate::machine::charterd(config).join(FILE);
    let unread = |why: String| {
        format!(
            "the list of projects this machine is the home of ({}) {why}",
            file.display()
        )
    };
    let said = match purlis_same_user::read_private_file(&file) {
        Ok(said) => said,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(why) => return Err(unread(format!("could not be read: {why}"))),
    };
    let on_disk: OnDisk = serde_json::from_str(&said)
        .map_err(|why| unread(format!("is not one this build reads: {why}")))?;
    if on_disk.version != VERSION {
        return Err(unread(format!(
            "is of version {}, and this build reads version {VERSION}",
            on_disk.version
        )));
    }
    Ok(on_disk.projects)
}

fn write(config: &Path, projects: Vec<Kept>) -> Result<(), String> {
    let text = serde_json::to_string_pretty(&OnDisk {
        version: VERSION,
        projects,
    })
    .map_err(|why| why.to_string())?
        + "\n";
    // Never longer than it is read back ([`kept`]), which would close every project on it.
    if text.len() as u64 > purlis_same_user::A_PRIVATE_FILE_IS_AT_MOST {
        return Err(
            "the list of projects this machine is the home of is full: take one off it first"
                .to_owned(),
        );
    }
    purlis_same_user::PrivateDirectory::open(&crate::machine::charterd(config))
        .and_then(|folder| folder.replace_file(FILE, text.as_bytes()))
        .map_err(|why| format!("the projects this machine is the home of were not kept: {why}"))
}

/// Keeps `one` in the list in `config`, once however often it is kept.
pub fn keep(config: &Path, one: &Kept) -> Result<(), String> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut projects = kept(config)?;
    match projects.iter_mut().find(|kept| kept.path == one.path) {
        Some(there) if there == one => return Ok(()),
        // Its folder has another id now, which is the one it is held by.
        Some(there) => *there = one.clone(),
        None => projects.push(one.clone()),
    }
    write(config, projects)
}

/// Takes the project at `path` off the list in `config`: whether it was on it.
pub fn forget(config: &Path, path: &Path) -> Result<bool, String> {
    let _one = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let mut projects = kept(config)?;
    let had = projects.len();
    projects.retain(|kept| kept.path != path);
    if projects.len() == had {
        return Ok(false);
    }
    write(config, projects).map(|()| true)
}

/// Whether `one`, a project of the list in `config`, opens now, or why it stays closed.
///
/// A home opens a project only at the folder it was approved at: one that is a link now, is
/// reached another way or is another project is not the one the person made this machine the home
/// of.
pub fn opens(config: &Path, one: &Kept) -> Result<Passed, String> {
    still_there(one)?;
    match projectgate::pass(Some(config), &one.path) {
        Gate::Passes(passed) => Ok(passed),
        Gate::Asks(asking) if asking.first() => {
            Err("it has not been approved on this machine".to_owned())
        }
        Gate::Asks(_) => Err(
            "it does more than you approved now, so it is approved again before it opens"
                .to_owned(),
        ),
    }
}

/// Whether `one` is still the project it was kept as, at the folder it was approved at.
fn still_there(one: &Kept) -> Result<(), String> {
    crate::machine::still_a_plane(&one.path).map_err(|why| format!("it {why}"))?;
    let found = std::fs::canonicalize(&one.path)
        .map_err(|why| format!("its folder could not be read: {why}"))?;
    if found != one.path {
        return Err("its path does not lead to the folder it was approved at any more".to_owned());
    }
    let id = held_by(&one.path)?;
    if id != one.project {
        return Err("another project is in its folder now".to_owned());
    }
    Ok(())
}

fn held_by(root: &Path) -> Result<String, String> {
    crate::scaffold::planefile::id_to_hold_by(root)
        .map_err(|why| format!("its project's id could not be read: {why}"))
}

/// Whether this machine is a runner paired with a desktop, or why that cannot be told.
type Paired = Box<dyn Fn() -> Result<bool, String> + Send + Sync>;

/// What a session host on this machine asks of its homes.
///
/// **One host is the home on a machine**, of all the versions that may run side by side there: the
/// one that holds the lock beside the list, from when it first asks until it ends. **None takes
/// it while a chat another version's host started still runs in a project of the list**: chats
/// outlive a host that fails, which is started again and hears them at the same socket.
pub struct Homes {
    config: PathBuf,
    paired: Paired,
    /// The lock, once this host is the home.
    home: Mutex<Option<filelock::Held>>,
}

/// Why a host opens nothing, and changes nothing, while one of another version is the home.
const ANOTHER_IS_THE_HOME: &str = "a session host of another version of purlis is the home of this \
                                   machine's projects, or its chats still run in them. This one is \
                                   the home once those have ended and that host has stopped";

impl Homes {
    /// The homes kept in `config`.
    pub fn kept_in(config: PathBuf) -> Homes {
        let runner = config.clone();
        Homes::with(config, move || {
            crate::runnerlink::answering(&runner).map(|paired| paired.is_some())
        })
    }

    fn with(
        config: PathBuf,
        paired: impl Fn() -> Result<bool, String> + Send + Sync + 'static,
    ) -> Homes {
        Homes {
            config,
            paired: Box::new(paired),
            home: Mutex::new(None),
        }
    }

    fn no_runner(&self) -> Result<(), String> {
        if (self.paired)()? {
            return Err(
                "this machine is a runner of a desktop, whose projects these are, so it is the \
                 home of none"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Whether this host holds the lock, taken now where nobody does. A folder that cannot be
    /// locked is an error, and its host the home of nothing.
    fn has_the_lock(&self) -> Result<bool, String> {
        let mut home = self.home.lock().unwrap_or_else(PoisonError::into_inner);
        if home.is_some() {
            return Ok(true);
        }
        let folder = crate::machine::charterd(&self.config);
        let taken = purlis_same_user::PrivateDirectory::open(&folder).and_then(|_| {
            filelock::beside(
                &folder.join(FILE),
                Duration::ZERO,
                "the home of this machine's projects",
            )
        });
        match taken {
            Ok(held) => {
                let listed: Vec<PathBuf> = kept(&self.config)?
                    .into_iter()
                    .map(|one| one.path)
                    .collect();
                if Self::runs_elsewhere_in(&self.config, &listed)? {
                    return Ok(false);
                }
                *home = Some(held);
                Ok(true)
            }
            Err(why) if why.kind() == std::io::ErrorKind::TimedOut => Ok(false),
            Err(why) => Err(format!(
                "this session host could not make sure that it alone is the home of this \
                 machine's projects: {why}"
            )),
        }
    }

    /// Whether a program the host of another version started still runs in one of the projects at
    /// `roots`, by the host record each version keeps. One that cannot be read is an error.
    pub(crate) fn runs_elsewhere_in(config: &Path, roots: &[PathBuf]) -> Result<bool, String> {
        if roots.is_empty() {
            return Ok(false);
        }
        let own = crate::machine::host_folder(config);
        Self::one_runs_in(config, roots, |host| host != own)
    }

    /// Whether a program any version's host started still runs in the project at `root`, this
    /// one's own among them. A record that cannot be read is an error.
    pub(crate) fn runs_in(config: &Path, root: &Path) -> Result<bool, String> {
        Self::one_runs_in(config, std::slice::from_ref(&root.to_path_buf()), |_| true)
    }

    fn one_runs_in(
        config: &Path,
        roots: &[PathBuf],
        asked: impl Fn(&Path) -> bool,
    ) -> Result<bool, String> {
        use crate::runnerinstall::prune;
        for host in host_folders(config)?.iter().filter(|host| asked(host)) {
            let record = host.join(prune::HOST_RECORD);
            let running = prune::still_running(&record)
                .ok_or_else(|| untold(&record, "it is not a record a host wrote"))?;
            if running
                .iter()
                .any(|started| roots.contains(&started.project_path))
            {
                return Ok(true);
            }
        }
        Ok(false)
    }

    /// Refuses where this host is not the home.
    fn is_home(&self) -> Result<(), String> {
        self.no_runner()?;
        self.alone()
    }

    fn alone(&self) -> Result<(), String> {
        if self.has_the_lock()? {
            Ok(())
        } else {
            Err(ANOTHER_IS_THE_HOME.to_owned())
        }
    }
}

fn untold(at: &Path, why: &str) -> String {
    format!(
        "whether chats of another version of purlis still run on this machine could not be told \
         ({}: {why})",
        at.display()
    )
}

/// **The folder of each version's session host on this machine**, the one they once shared first.
pub(crate) fn host_folders(config: &Path) -> Result<Vec<PathBuf>, String> {
    let shared = crate::machine::charterd(config);
    let versions = shared.join(crate::runnerinstall::SERVER_DIR);
    let mut hosts = vec![shared];
    match std::fs::read_dir(&versions) {
        Ok(entries) => {
            for entry in entries {
                let host = entry
                    .map_err(|why| untold(&versions, &why.to_string()))?
                    .path();
                if host.is_dir() {
                    hosts.push(host);
                }
            }
        }
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => {}
        Err(why) => return Err(untold(&versions, &why.to_string())),
    }
    Ok(hosts)
}

impl purlis_host::Homes for Homes {
    fn is_the_home(&self) -> Result<bool, String> {
        self.no_runner()?;
        self.has_the_lock()
    }

    fn is_a_runners(&self) -> Result<bool, String> {
        (self.paired)()
    }

    fn still_there(&self, one: &AtHome) -> Result<(), String> {
        still_there(&Kept {
            project: one.project.clone(),
            path: PathBuf::from(&one.path),
        })
    }

    fn kept(&self) -> Result<Vec<AtHome>, String> {
        let projects = kept(&self.config)?;
        // Asked only where there is one to open: a runner that keeps none has nothing to say.
        let home = if projects.is_empty() {
            Ok(())
        } else {
            self.is_home()
        };
        Ok(projects
            .into_iter()
            .map(|one| {
                let stands = match home.clone().and_then(|()| opens(&self.config, &one)) {
                    Ok(_) => HomeStands::Open,
                    Err(why) => HomeStands::Closed { why },
                };
                said(&one, stands)
            })
            .collect())
    }

    fn open(&self, path: &Path, approving: Option<&str>) -> Result<AtHome, String> {
        self.is_home()?;
        let root = projectgate::project_at(path)?;
        let one = Kept {
            project: held_by(&root)?,
            path: root,
        };
        // It may not be on the list yet, whose projects alone were looked at for the lock.
        if Self::runs_elsewhere_in(&self.config, std::slice::from_ref(&one.path))? {
            return Err(ANOTHER_IS_THE_HOME.to_owned());
        }
        let config = Some(self.config.as_path());
        if let Some(digest) = approving {
            let passed = projectgate::approve_the_shown(config, &one.project, &one.path, digest)?;
            // Unlike a window's open, this one is to last: an approval that is not kept would
            // open now and be found closed at the next start.
            if let Some(why) = passed.unfiled() {
                return Err(format!(
                    "your approval could not be kept, so the project is not opened: {why}"
                ));
            }
        }
        if let Gate::Asks(asking) = projectgate::pass(config, &one.path) {
            let stands = HomeStands::Asks {
                digest: projectgate::digest_of(&one.project, &one.path, &asking.contributes),
                first: asking.first(),
                contributes: projectgate::as_shown(&asking.contributes),
            };
            return Ok(said(&one, stands));
        }
        keep(&self.config, &one)?;
        Ok(said(&one, HomeStands::Open))
    }

    fn dealt(&self, path: &Path) -> Result<u32, String> {
        crate::homenumbers::dealt_at_home(path)
    }

    fn deals(&self, path: &Path, number: u32, chat: Option<&str>) -> Result<(), String> {
        crate::homenumbers::keep(path, number, chat)
    }

    fn starts(&self, path: &Path, chat: &purlis_host::ChatAtHome) -> Result<(), String> {
        crate::homechats::starting(path, crate::homechats::HomeChat::of(chat))
    }

    fn began(
        &self,
        path: &Path,
        id: &str,
        run: Option<&str>,
        process: Option<u32>,
    ) -> Result<(), String> {
        crate::homechats::began(path, id, run, process)
    }

    fn is_over(&self, path: &Path, id: &str, run: Option<&str>) -> Result<(), String> {
        crate::homechats::forget(path, id, run)
    }

    fn leave(&self, path: &Path) -> Left {
        // One whose folder is gone, or is a link now, is taken off by the path it was kept by.
        let by_its_folder = projectgate::project_at(path).ok();
        let taken_off = self.alone().and_then(|()| {
            for root in [Some(path), by_its_folder.as_deref()].into_iter().flatten() {
                if forget(&self.config, root)? {
                    return Ok(Some(root.to_path_buf()));
                }
            }
            Ok(None)
        });
        let (root, was) = match taken_off {
            Ok(Some(root)) => (Some(root), Ok(true)),
            Ok(None) => (by_its_folder, Ok(false)),
            Err(why) => (by_its_folder, Err(why)),
        };
        Left {
            root: root.unwrap_or_else(|| path.to_path_buf()),
            was,
        }
    }
}

fn said(one: &Kept, stands: HomeStands) -> AtHome {
    AtHome {
        project: one.project.clone(),
        path: one.path.display().to_string(),
        stands,
    }
}

#[cfg(test)]
mod tests;
