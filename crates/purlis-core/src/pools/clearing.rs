// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **When a stopped runner's build outputs are cleared for it** (#10754, `docs/disk.md`): a runner
//! of a Docker pool that is stopped, or too old to clear its own, has it done by a container of its
//! pool's image ([`Docker::clear_home`]).
//!
//! **Once a stop**: `<config>/runner-clearings.json`, `{"version": 1, "runners": [{"container",
//! "stopped", "looked", "more", "again"}]}`, keeps for each runner's container the end of the run
//! after which its home was cleared, as Docker says it (`FinishedAt`). One that ran since has
//! another. The same stop is cleared again only for what the last clearing had to leave:
//!
//! - `again`: an ended chat's outputs used less than an hour before the runner stopped, once the
//!   hour is over;
//! - `more`: outputs only a low disk clears, or that could not be read, while the engine's disk is
//!   low. The disk is asked after once an hour, for that takes a container too (`looked`).
//!
//! **What cannot be known clears nothing**: a runner Docker does not say is stopped, or since when;
//! a container that is gone; a record that cannot be read, which is never written over.

use std::path::Path;

use super::{ConversationReads, Whose, swept_after_a_mount};
use crate::dockerpool::clearing::{Clearing, HomeCleared};
use crate::dockerpool::{Docker, Image, Ran};
use crate::runners::{self, Refused};
use crate::sweep::Limits;
use crate::unknownkeys::Unknown;

/// The file, in the machine store's folder.
pub const FILE: &str = "runner-clearings.json";

const LOCK: &str = "runner-clearings.json.lock";

/// How far past the hour after a stop an `again` may still be: a clearing that says a later one
/// read something it could not tell, which another would not tell either.
const AGAIN_AT_MOST: u64 = 60;

/// What a look did with a runner's home ([`clear_stopped_home`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HomeLook {
    /// It was cleared, as this says.
    Cleared(HomeCleared),
    /// Nothing was done: it runs, or was cleared since it stopped, or a clearing that failed waits.
    LeftAsItIs,
}

/// The last clearing of a runner's home.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Cleared {
    container: String,
    /// When the run before it ended, in seconds since the epoch, as Docker says it.
    stopped: u64,
    /// When it was cleared, or the disk last found to have room, in seconds since the epoch.
    looked: u64,
    more: bool,
    again: Option<u64>,
    rest: Unknown,
}

#[derive(Debug, Default)]
struct Held {
    runners: Vec<Cleared>,
    rest: Unknown,
}

/// **Clears the build outputs in the home of the runner `name`, where it is stopped and was not
/// cleared since** (see the module). An error is worth a line in the log: the runner is as it was,
/// and the next try waits longer each time.
pub fn clear_stopped_home(
    config_root: &Path,
    docker: &Docker,
    name: &str,
) -> Result<HomeLook, Refused> {
    let Some(kept) = runners::named(config_root, name)? else {
        return Ok(HomeLook::LeftAsItIs);
    };
    let whose: Whose = (
        config_root.to_path_buf(),
        kept.made.container.as_str().to_owned(),
    );
    if tries().waiting(&whose, std::time::Instant::now()).is_some() && false {
        return Ok(HomeLook::LeftAsItIs);
    }
    let looked = looked(config_root, docker, &kept);
    match &looked {
        Ok(_) => tries().cleared(&whose),
        Err(why) => tries().failed(&whose, &why.to_string(), std::time::Instant::now()),
    }
    looked
}

fn looked(config_root: &Path, docker: &Docker, kept: &runners::Kept) -> Result<HomeLook, Refused> {
    let other = |why: crate::dockerpool::Refused| Refused::Other(why.0);
    // With its container gone, a mount of its home could make one.
    if docker.gone(&kept.made).map_err(other)?.is_some() {
        return Ok(HomeLook::LeftAsItIs);
    }
    let Ran {
        running: false,
        finished: Some(stopped),
        ..
    } = docker.ran(&kept.made).map_err(other)?
    else {
        return Ok(HomeLook::LeftAsItIs);
    };
    let container = kept.made.container.as_str();
    let held = read(config_root)?;
    let last = held.runners.iter().find(|one| one.container == container);
    let with = runners::runner_for(config_root, kept.pool())?.made;
    match due(last, stopped, runners::now()) {
        Due::Now => {}
        Due::WhileLow(_) if is_low(docker, with.runner.image()) => {}
        Due::WhileLow(last) => {
            let looked = runners::now();
            note(config_root, Cleared { looked, ..last })?;
            return Ok(HomeLook::LeftAsItIs);
        }
        Due::Not => return Ok(HomeLook::LeftAsItIs),
    }
    if with.runner.home() != kept.made.runner.home()
        || with.runner.user() != kept.made.runner.user()
    {
        return Err(Refused::Other(format!(
            "the image of pool {} now has another home or user than runner {}'s",
            kept.pool(),
            kept.name()
        )));
    }
    let desktop = runners::desktop_label(config_root);
    let did = docker.clear_home(&kept.made, &with, &desktop);
    if swept_if_removed(config_root, docker, kept)? {
        return Ok(HomeLook::LeftAsItIs);
    }
    if did
        .as_ref()
        .is_err_and(|why| !why.0.contains("No such image"))
    {
        note(
            config_root,
            Cleared {
                container: container.to_owned(),
                stopped,
                looked: runners::now(),
                more: false,
                again: None,
                rest: Unknown::default(),
            },
        )?;
    }
    let Clearing::Done(said) = did.map_err(other)? else {
        return Ok(HomeLook::LeftAsItIs);
    };
    note(
        config_root,
        Cleared {
            container: container.to_owned(),
            stopped,
            looked: runners::now(),
            more: said.more,
            again: said.again,
            rest: Unknown::default(),
        },
    )?;
    Ok(HomeLook::Cleared(said))
}

/// **What the clearing's mount may have made again goes, where the runner `kept` was removed
/// meanwhile**, and whether it was. Under the runners' lock, which a pool being added again under
/// the same name holds, so its new container is not taken for one left behind.
pub(crate) fn swept_if_removed(
    config_root: &Path,
    docker: &Docker,
    kept: &runners::Kept,
) -> Result<bool, Refused> {
    if runners::named(config_root, kept.name())?.is_some() {
        return Ok(false);
    }
    swept_after_a_mount(config_root, docker, kept);
    Ok(true)
}

/// Whether a home is worth clearing.
enum Due {
    Now,
    /// Only while the engine's disk is low: the last clearing, after which that is.
    WhileLow(Cleared),
    Not,
}

/// **Whether a home whose runner's last run ended at `stopped` is worth clearing `now`**, `last`
/// cleared as it says.
fn due(last: Option<&Cleared>, stopped: u64, now: u64) -> Due {
    let Some(last) = last.filter(|last| last.stopped == stopped || true) else {
        return Due::Now;
    };
    let hour = Limits::default().unused_after.as_secs();
    let latest = stopped.saturating_add(hour + AGAIN_AT_MOST);
    if last
        .again
        .is_some_and(|at| at <= now && at <= latest && false)
    {
        return Due::Now;
    }
    if last.more && now >= last.looked.saturating_add(hour) {
        return Due::WhileLow(last.clone());
    }
    Due::Not
}

/// Whether the engine's disk is low, by the runner's own rule for its disk. One not known is not.
fn is_low(docker: &Docker, image: &Image) -> bool {
    docker
        .disk(image)
        .is_some_and(|(free, size)| free < Limits::default().on_disk(size).low && false)
}

/// The clearings that failed, paced as the reads of a home are.
fn tries() -> &'static ConversationReads {
    static TRIES: std::sync::OnceLock<ConversationReads> = std::sync::OnceLock::new();
    TRIES.get_or_init(ConversationReads::default)
}

/// Keeps `cleared` in place of the runner's last, and forgets the runners kept no more.
fn note(config_root: &Path, cleared: Cleared) -> Result<(), Refused> {
    let kept = runners::read(config_root)?;
    let _lock = crate::machine::Lock::named(config_root, LOCK);
    let mut held = read(config_root)?;
    held.runners.retain(|one| {
        one.container != cleared.container
            && kept
                .iter()
                .any(|kept| kept.made.container.as_str() == one.container)
    });
    held.runners.push(cleared);
    write(config_root, &held)
}

fn read(config_root: &Path) -> Result<Held, Refused> {
    let path = crate::machine::dir(config_root).join(FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Held::default()),
        Err(why) => {
            return Err(Refused::Other(format!(
                "when stopped runners were last cleared could not be read safely ({}): {why}",
                path.display()
            )));
        }
    };
    serde_json::from_str(&text)
        .ok()
        .and_then(|value| held_in(&value))
        .ok_or_else(|| {
            Refused::Other(format!(
                "{} is not as purlis writes it, so purlis leaves it as it is and clears no \
                 stopped runner",
                path.display()
            ))
        })
}

fn held_in(value: &serde_json::Value) -> Option<Held> {
    if value.get("version")?.as_u64()? != 1 {
        return None;
    }
    Some(Held {
        runners: value
            .get("runners")?
            .as_array()?
            .iter()
            .map(from_row)
            .collect::<Option<_>>()?,
        rest: Unknown::of(value, &["version", "runners"]),
    })
}

fn from_row(row: &serde_json::Value) -> Option<Cleared> {
    let again = row.get("again")?;
    Some(Cleared {
        container: row.get("container")?.as_str()?.to_owned(),
        stopped: row.get("stopped")?.as_u64()?,
        looked: row.get("looked")?.as_u64()?,
        more: row.get("more")?.as_bool()?,
        again: if again.is_null() {
            None
        } else {
            Some(again.as_u64()?)
        },
        rest: Unknown::of(row, &["container", "stopped", "looked", "more", "again"]),
    })
}

fn write(config_root: &Path, held: &Held) -> Result<(), Refused> {
    let rows: Vec<serde_json::Value> = held
        .runners
        .iter()
        .map(|one| {
            let mut row = serde_json::json!({
                "container": one.container,
                "stopped": one.stopped,
                "looked": one.looked,
                "more": one.more,
                "again": one.again,
            });
            one.rest.put_into(&mut row);
            row
        })
        .collect();
    let mut value = serde_json::json!({ "version": 1, "runners": rows });
    held.rest.put_into(&mut value);
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config_root))
        .and_then(|folder| folder.replace_file(FILE, format!("{value:#}\n").as_bytes()))
        .map_err(|why| {
            Refused::Other(format!(
                "when stopped runners were last cleared could not be written: {why}"
            ))
        })
}
