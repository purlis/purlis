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

use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use purlis_host::Left;
use purlis_session_protocol::session::{AtHome, HomeStands};
use serde::{Deserialize, Serialize};

use crate::projectgate::{self, Gate, Passed};

/// The file, in the folder every version of the session host shares ([`crate::machine::charterd`]).
pub const FILE: &str = "home-projects.json";

/// The format's version. A list of another one is not read, and not written over.
const VERSION: u32 = 1;

/// One read and write of the list at a time: one host serves a machine's folder, so one process
/// writes it.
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
    .map_err(|why| why.to_string())?;
    purlis_same_user::PrivateDirectory::open(&crate::machine::charterd(config))
        .and_then(|folder| folder.replace_file(FILE, (text + "\n").as_bytes()))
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
/// Its folder is taken as it was kept: one that is a link now, or another project, is not the
/// one the person made this machine the home of.
pub fn opens(config: &Path, one: &Kept) -> Result<Passed, String> {
    crate::machine::still_a_plane(&one.path).map_err(|why| format!("it {why}"))?;
    let id = held_by(&one.path)?;
    if id != one.project {
        return Err("another project is in its folder now".to_owned());
    }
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

fn held_by(root: &Path) -> Result<String, String> {
    crate::scaffold::planefile::id_to_hold_by(root)
        .map_err(|why| format!("its project's id could not be read: {why}"))
}

/// Whether this machine is a runner paired with a desktop, or why that cannot be told.
type Paired = Box<dyn Fn() -> Result<bool, String> + Send + Sync>;

/// What a session host on this machine asks of its homes.
pub struct Homes {
    config: PathBuf,
    paired: Paired,
}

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
}

impl purlis_host::Homes for Homes {
    fn is_the_home(&self) -> Result<bool, String> {
        Ok(true)
    }

    fn kept(&self) -> Result<Vec<AtHome>, String> {
        let projects = kept(&self.config)?;
        // Asked only where there is one to open: a runner that keeps none has nothing to say.
        let runner = if projects.is_empty() {
            Ok(())
        } else {
            self.no_runner()
        };
        Ok(projects
            .into_iter()
            .map(|one| {
                let stands = match runner.clone().and_then(|()| opens(&self.config, &one)) {
                    Ok(_) => HomeStands::Open,
                    Err(why) => HomeStands::Closed { why },
                };
                said(&one, stands)
            })
            .collect())
    }

    fn open(&self, path: &Path, approving: Option<&str>) -> Result<AtHome, String> {
        self.no_runner()?;
        let root = projectgate::project_at(path)?;
        let one = Kept {
            project: held_by(&root)?,
            path: root,
        };
        let config = Some(self.config.as_path());
        if let Some(digest) = approving {
            let passed = projectgate::approve_the_shown(config, &one.path, digest)?;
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
                digest: projectgate::digest_of(&asking.contributes),
                first: asking.first(),
                contributes: projectgate::as_shown(&asking.contributes),
            };
            return Ok(said(&one, stands));
        }
        keep(&self.config, &one)?;
        Ok(said(&one, HomeStands::Open))
    }

    fn leave(&self, path: &Path) -> Left {
        let was = forget(&self.config, path).and_then(|was| {
            // One whose folder is gone, or is a link now, is taken off by the path it was kept by.
            match projectgate::project_at(path) {
                Ok(root) if !was => forget(&self.config, &root),
                _ => Ok(was),
            }
        });
        Left {
            root: path.to_path_buf(),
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
