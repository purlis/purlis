// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The runner images this desktop pulled, and the removal of each once nothing uses it**
//! (#10755, D-DISK-11 in `docs/disk.md`): `<config>/runner-images.json`, `{"version": 1,
//! "images": [{"image", "engine", "pulled", "ran"}]}`.
//!
//! An engine may be shared, so purlis removes an image only where it is recorded here, on the
//! engine it was pulled on, and only once no pool, kept runner or container there uses it: one at
//! a time, by digest, never by force. It never prunes.
//!
//! - **An image is recorded as its download ends** ([`Docker::recording_pulls_in`]), so one that
//!   was on the engine already is not, whoever put it there.
//! - **Images from before this record are taken in once** ([`begin`]), as the file is first made:
//!   purlis's own that a kept runner names. Nothing says who pulled a team's own, so it stays.
//! - **One no runner ran yet is kept for a day** ([`NEVER_RUN_KEPT_FOR`]): Pool setup downloads an
//!   image before its pool is made.
//! - **What cannot be read is kept**: with this file, `runners.json` or `runners-left.json`
//!   unreadable, nothing is removed, and this file is never written over.
//! - Read, changed and written under a lock of its own, taken after `runners.json.lock` where both
//!   are.

use std::path::Path;

use crate::dockerpool::{Docker, Image, ImageRemoval, Refused};
use crate::runners::{self, Kept, RemoteEngine};
use crate::unknownkeys::Unknown;

/// The file, in the machine store's folder.
pub const FILE: &str = "runner-images.json";

const LOCK: &str = "runner-images.json.lock";

/// How long an image no runner ran is kept after its download.
pub const NEVER_RUN_KEPT_FOR: std::time::Duration = std::time::Duration::from_secs(24 * 60 * 60);

/// **An image this desktop pulled.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pulled {
    /// The image, by its name and digest, with no tag ([`Image::untagged`]).
    pub image: Image,
    /// The engine it was pulled on ([`Docker::image_engine`]).
    pub engine: String,
    /// When its download ended, in seconds since the epoch.
    pub pulled: u64,
    /// A runner of it was kept, and has gone.
    pub ran: bool,
    rest: Unknown,
}

/// The file, as it was read.
#[derive(Debug, Default)]
struct Held {
    images: Vec<Pulled>,
    rest: Unknown,
}

/// **What [`remove_unused`] did**: each image removed, with its size where Docker said it, and each
/// it could not remove, with why. One still in use, or gone already, is in neither.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Swept {
    pub removed: Vec<(Image, Option<u64>)>,
    pub failed: Vec<(Image, Refused)>,
}

impl Swept {
    /// A line for the app's log of each image removed and each that was not.
    #[must_use]
    pub fn said(&self) -> Vec<String> {
        let removed = self.removed.iter().map(|(image, size)| {
            let size = size.map_or(String::new(), |bytes| {
                format!(" ({})", crate::dockerpool::size_said(bytes))
            });
            format!(
                "runner image {}{size} is removed: no pool, runner or container uses it",
                image.as_str()
            )
        });
        let failed = self.failed.iter().map(|(image, why)| {
            format!(
                "runner image {} was not removed, and is tried again at the next look: {why}",
                image.as_str()
            )
        });
        removed.chain(failed).collect()
    }
}

/// **The images recorded in `config_root`**: none where there is no file; refused where it cannot
/// be read safely, or is not as this module writes it.
pub fn read(config_root: &Path) -> Result<Vec<Pulled>, Refused> {
    Ok(load(config_root)?.unwrap_or_default().images)
}

/// **Starts the record where there is none**, with purlis's own images the kept runners name. Asked
/// before anything here can change what the kept runners name, so it takes in only what was there
/// before the record.
pub fn begin(config_root: &Path) {
    if crate::machine::dir(config_root).join(FILE).exists() {
        return;
    }
    said(change(config_root, |_| {}));
}

/// **Records that `docker` has just downloaded `image`.** What cannot be recorded is said in the
/// log, and the image then stays on its engine.
pub(crate) fn note_pulled(config_root: &Path, docker: &Docker, image: &Image) {
    said(docker.image_engine().and_then(|engine| {
        change(config_root, |held| {
            let image = image.untagged();
            let now = runners::now();
            let known = held
                .images
                .iter_mut()
                .find(|one| one.image == image && one.engine == engine);
            match known {
                Some(one) => (one.pulled, one.ran) = (now, false),
                None => held.images.push(Pulled {
                    image,
                    engine,
                    pulled: now,
                    ran: false,
                    rest: Unknown::default(),
                }),
            }
        })
    }));
}

/// **Notes that the runner `kept` is being removed**, so its image, once nothing else uses it,
/// need not wait [`NEVER_RUN_KEPT_FOR`].
pub(crate) fn note_ran(config_root: &Path, kept: &Kept) {
    begin(config_root);
    let digest = kept.made.runner.image().digest();
    let is_its = |one: &Pulled| {
        !one.ran
            && one.image.digest() == digest
            && kept
                .engine
                .as_ref()
                .is_none_or(|engine| *engine == one.engine)
    };
    match read(config_root) {
        Ok(images) if !images.iter().any(is_its) => {}
        Ok(_) => said(change(config_root, |held| {
            for one in held.images.iter_mut().filter(|one| is_its(one)) {
                one.ran = true;
            }
        })),
        Err(why) => said(Err(why)),
    }
}

/// **The engines that hold a recorded image nothing here uses**, each once: read from this
/// machine's records alone, so an engine is reached only where there is an image to remove.
pub fn unused_engines(config_root: &Path) -> Result<Vec<String>, Refused> {
    let mut engines: Vec<String> = unused(config_root)?
        .into_iter()
        .map(|one| one.engine)
        .collect();
    engines.sort();
    engines.dedup();
    Ok(engines)
}

/// **The pool through which `engine` is reached**, where one of this machine's is on it.
pub fn pool_on(config_root: &Path, engine: &str) -> Result<Option<String>, Refused> {
    Ok(uses(config_root)?
        .into_iter()
        .filter(|one| one.engine.as_deref() == Some(engine))
        .find_map(|one| one.pool))
}

/// **The engine pool `pool` is on**, where a record here names one.
pub fn engine_of(config_root: &Path, pool: &str) -> Result<Option<String>, Refused> {
    Ok(uses(config_root)?
        .into_iter()
        .filter(|one| one.pool.as_deref() == Some(pool))
        .find_map(|one| one.engine))
}

/// **What the runner images purlis knows of hold on the engine `docker` reaches** (#10756), in
/// bytes: each a pool or a runner here uses, and each this desktop pulled. One that is not there
/// holds nothing. Refused where the engine did not say the size of one it has. A layer two of them
/// share is counted in each, as the engine says their sizes.
pub fn held_on(config_root: &Path, docker: &Docker) -> Result<u64, Refused> {
    let engine = docker.image_engine()?;
    let pulled = read(config_root)?;
    let mut images: Vec<Image> = pulled
        .into_iter()
        .filter(|one| one.engine == engine)
        .map(|one| one.image)
        .chain(
            uses(config_root)?
                .into_iter()
                .filter(|one| one.engine.as_ref() == Some(&engine))
                .map(|one| one.image),
        )
        .collect();
    images.sort_by(|one, other| one.digest().cmp(other.digest()));
    images.dedup_by(|one, other| one.digest() == other.digest());
    let mut held = 0_u64;
    for image in images {
        match docker.image_held(&image)? {
            None => {}
            Some(Some(bytes)) => held = held.saturating_add(bytes),
            Some(None) => {
                return Err(Refused(format!(
                    "the engine did not say what {} holds",
                    image.as_str()
                )));
            }
        }
    }
    Ok(held)
}

/// **Removes from the engine `docker` reaches each image recorded there that nothing uses**, by
/// its digest and never by force. Under the pools' lock, so no runner is made of one meanwhile.
/// Refused, with nothing removed, where a record or the engine's id cannot be read.
pub fn remove_unused(config_root: &Path, docker: &Docker) -> Result<Swept, Refused> {
    let mut swept = Swept::default();
    if unused(config_root)?.is_empty() {
        return Ok(swept);
    }
    let engine = docker.image_engine()?;
    let _locked = runners::lock(config_root);
    for one in unused(config_root)? {
        if one.engine != engine {
            continue;
        }
        match docker.remove_image(&one.image) {
            Ok(ImageRemoval::InUse) => continue,
            Ok(ImageRemoval::NotThere) => {}
            Ok(ImageRemoval::Removed(size)) => swept.removed.push((one.image.clone(), size)),
            Err(why) => {
                swept.failed.push((one.image, why));
                continue;
            }
        }
        // Left in the record, it is only found gone at the next look.
        said(change(config_root, |held| {
            held.images
                .retain(|kept| kept.image != one.image || kept.engine != one.engine);
        }));
    }
    Ok(swept)
}

/// The recorded images no pool or runner of this machine uses, those no runner ran yet left out
/// for [`NEVER_RUN_KEPT_FOR`].
fn unused(config_root: &Path) -> Result<Vec<Pulled>, Refused> {
    let mut images = read(config_root)?;
    if images.is_empty() {
        return Ok(images);
    }
    let (uses, now) = (uses(config_root)?, runners::now());
    images.retain(|image| {
        let due = image.ran || now.saturating_sub(image.pulled) >= NEVER_RUN_KEPT_FOR.as_secs();
        due && !uses.iter().any(|one| {
            one.image.digest() == image.image.digest()
                && one
                    .engine
                    .as_ref()
                    .is_none_or(|engine| *engine == image.engine)
        })
    });
    Ok(images)
}

/// One use of an image by what this machine keeps: on `engine`, or on any where that is not known.
struct Use {
    image: Image,
    engine: Option<String>,
    pool: Option<String>,
}

/// **Every image the pools, the kept runners and the runners left behind name**, and where.
fn uses(config_root: &Path) -> Result<Vec<Use>, Refused> {
    let not_read = |why: runners::Refused| Refused(why.to_string());
    let pools = runners::pools(config_root).map_err(not_read)?;
    let kept = runners::read(config_root).map_err(not_read)?;
    let left = runners::left::read(config_root).map_err(not_read)?;
    let remote = |name: &str| {
        pools
            .iter()
            .find(|pool| pool.name() == name)
            .and_then(runners::Pool::remote_engine)
            .map(engine_pinned)
    };
    let of_runners = kept.iter().map(|one| Use {
        image: one.made.runner.image().untagged(),
        engine: one.engine.clone().or_else(|| remote(one.pool())),
        pool: Some(one.pool().to_owned()),
    });
    let of_pools = pools.iter().map(|pool| Use {
        image: pool.image().untagged(),
        engine: remote(pool.name()).or_else(|| {
            kept.iter()
                .find(|one| one.pool() == pool.name() && !one.draining)
                .and_then(|one| one.engine.clone())
        }),
        pool: Some(pool.name().to_owned()),
    });
    let left_behind = left.iter().map(|one| Use {
        image: one.made.runner.image().untagged(),
        engine: Some(one.engine.clone()),
        pool: None,
    });
    Ok(of_pools.chain(of_runners).chain(left_behind).collect())
}

/// The engine a pool on another machine is pinned to, as [`Docker::image_engine`] says it.
fn engine_pinned(remote: &RemoteEngine) -> String {
    match remote {
        RemoteEngine::Ssh(remote) => remote.pin.engine.keyed(Some(&remote.pin.host_key)),
        RemoteEngine::Tls(remote) => remote.pin.engine.clone(),
    }
}

/// Reads the record, makes `change` to it and writes it whole, under its lock. A record not there
/// yet starts with what the kept runners name ([`begin`]).
fn change(config_root: &Path, change: impl FnOnce(&mut Held)) -> Result<(), Refused> {
    let _lock = crate::machine::Lock::named(config_root, LOCK);
    let mut held = match load(config_root)? {
        Some(held) => held,
        None => from_before(config_root)?,
    };
    change(&mut held);
    write(config_root, &held)
}

/// The record a machine that had none starts with ([`begin`]).
fn from_before(config_root: &Path) -> Result<Held, Refused> {
    let kept = runners::read(config_root).map_err(|why| Refused(why.to_string()))?;
    let mut held = Held::default();
    for one in kept {
        let image = one.made.runner.image().untagged();
        let Some(engine) = one.engine.filter(|_| image.is_purlis_own()) else {
            continue;
        };
        if held
            .images
            .iter()
            .any(|known| known.image == image && known.engine == engine)
        {
            continue;
        }
        held.images.push(Pulled {
            image,
            engine,
            pulled: one.paired,
            ran: true,
            rest: Unknown::default(),
        });
    }
    Ok(held)
}

fn said(done: Result<(), Refused>) {
    if let Err(why) = done {
        tracing::warn!("purlis: the record of the runner images it pulled was not changed: {why}");
    }
}

fn load(config_root: &Path) -> Result<Option<Held>, Refused> {
    let path = crate::machine::dir(config_root).join(FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(why) => {
            return Err(Refused(format!(
                "the runner images purlis pulled could not be read safely ({}): {why}",
                path.display()
            )));
        }
    };
    serde_json::from_str(&text)
        .ok()
        .and_then(|value| held_in(&value))
        .map(Some)
        .ok_or_else(|| {
            Refused(format!(
                "{} is not as purlis writes it, so purlis leaves it as it is and removes no \
                 runner image",
                path.display()
            ))
        })
}

fn held_in(value: &serde_json::Value) -> Option<Held> {
    if value.get("version")?.as_u64()? != 1 {
        return None;
    }
    Some(Held {
        images: value
            .get("images")?
            .as_array()?
            .iter()
            .map(from_row)
            .collect::<Option<_>>()?,
        rest: Unknown::of(value, &["version", "images"]),
    })
}

fn from_row(row: &serde_json::Value) -> Option<Pulled> {
    let text = |key: &str| row.get(key).and_then(serde_json::Value::as_str);
    Some(Pulled {
        image: Image::pinned(text("image")?).ok()?.untagged(),
        engine: text("engine")
            .filter(|engine| !engine.is_empty())?
            .to_owned(),
        pulled: row.get("pulled")?.as_u64()?,
        ran: row.get("ran")?.as_bool()?,
        rest: Unknown::of(row, &["image", "engine", "pulled", "ran"]),
    })
}

fn write(config_root: &Path, held: &Held) -> Result<(), Refused> {
    let rows: Vec<serde_json::Value> = held
        .images
        .iter()
        .map(|one| {
            let mut row = serde_json::json!({
                "image": one.image.as_str(),
                "engine": one.engine,
                "pulled": one.pulled,
                "ran": one.ran,
            });
            one.rest.put_into(&mut row);
            row
        })
        .collect();
    let mut value = serde_json::json!({ "version": 1, "images": rows });
    held.rest.put_into(&mut value);
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config_root))
        .and_then(|folder| folder.replace_file(FILE, format!("{value:#}\n").as_bytes()))
        .map_err(|why| {
            Refused(format!(
                "the runner images purlis pulled could not be written: {why}"
            ))
        })
}

#[cfg(all(test, unix))]
mod tests;
