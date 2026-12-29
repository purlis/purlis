// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A stopped runner's build outputs cleared for it** (#10754, ADR 0078, `docs/disk.md`): a
//! short-lived container of its pool's own image, with the stopped runner's home where the runner
//! has it, running the clearing the runner's own host runs ([`crate::sweep::runner`]).
//!
//! **Never two writers.** One container name on the engine, made from the home volume's
//! ([`Made::clear_container`]), is the lock, and Docker gives a name to one container at a time:
//!
//! - A clearing takes the name first, then asks whether the runner runs, and only then starts. So
//!   a runner that started before it took the name is seen, and one that starts after finds it.
//! - **A start stops a clearing**: it removes the clearing's container and takes the name with a
//!   container that never runs, until the runner does ([`Docker::held_for_a_start`]). What a
//!   clearing cut short left half done is settled by the next, or by the runner's own host.
//! - **Both look again.** Once the runner runs, its start removes whatever has the name by then: a
//!   desktop that slept in the middle of a start may have lost it. And while a clearing runs, its
//!   desktop asks after the runner every [`LOOKS_EVERY`] and ends the clearing where it runs, since
//!   a person's own `docker start` and an older purlis take no name. The container cannot ask: it
//!   is given nothing of the engine.
//!
//! **Neither holds the name for good.** A clearing ends itself after [`CLEARED_WITHIN`] and goes as
//! it ends, whether or not the desktop that started it is still there. A start takes the name from
//! whatever has it. A clearing that finds a container there that does not run leaves it until this
//! desktop has seen that same container, by its id, for [`LEFT_BEHIND_AFTER`], then removes it. So
//! it is at least that old, whatever the engine's clock or this machine's says.

use std::collections::HashMap;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::{
    ContainerId, DESKTOP_LABEL, DEVICE_LABEL, Docker, Image, LABEL, MOST_INSPECTED, MOST_SAID,
    Made, PROBE_WITHIN, PURLIS, Refused, refused,
};

/// The command of `purlis` a clearing's container runs.
pub const COMMAND: &str = "clear-stopped-home";

/// The longest a clearing runs: its container ends itself then.
pub const CLEARED_WITHIN: Duration = Duration::from_secs(10 * 60);

/// How long a desktop waits for a clearing past [`CLEARED_WITHIN`] before it ends it.
const ENDS_WITHIN: Duration = Duration::from_secs(30);

/// How long a start tries to stop a clearing before it says that it could not.
const STOPS_WITHIN: Duration = Duration::from_secs(if cfg!(test) { 1 } else { 10 });

/// How long a start waits between two tries.
const TRIES_EVERY: Duration = Duration::from_millis(100);

/// How long a container that has the name and does not run is left before a clearing removes it.
const LEFT_BEHIND_AFTER: Duration = Duration::from_secs(5 * 60);

/// How often a clearing's desktop asks whether the runner runs meanwhile.
const LOOKS_EVERY: Duration = if cfg!(test) {
    Duration::from_millis(50)
} else {
    Duration::from_secs(5)
};

/// The label of a container that holds the name for a runner's start.
const HOLDS_LABEL: &str = "purlis.holds";

/// How a clearing's last line begins.
const SAID: &str = "build-outputs v1";

/// **What a clearing says it did**: the last line its container prints.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HomeCleared {
    /// The bytes that went.
    pub bytes: u64,
    /// Whether build outputs stayed that only a low disk clears.
    pub more: bool,
    /// When an ended chat's outputs that were used too lately may go, in seconds since the epoch.
    pub again: Option<u64>,
}

impl HomeCleared {
    /// The line that says it.
    #[must_use]
    pub fn line(&self) -> String {
        let more = if self.more { "more" } else { "done" };
        let again = self.again.map_or("-".to_owned(), |at| at.to_string());
        format!("{SAID} {} {more} {again}", self.bytes)
    }

    /// What `printed` says, or `None` where its last line is not one [`HomeCleared::line`] wrote.
    #[must_use]
    pub fn said(printed: &str) -> Option<HomeCleared> {
        let line = printed.trim_end().lines().next_back()?;
        let mut words = line.strip_prefix(SAID)?.split_whitespace();
        let said = HomeCleared {
            bytes: words.next()?.parse().ok()?,
            more: match words.next()? {
                "more" => true,
                "done" => false,
                _ => return None,
            },
            again: match words.next()? {
                "-" => None,
                at => Some(at.parse().ok()?),
            },
        };
        words.next().is_none().then_some(said)
    }
}

/// What became of a clearing asked for ([`Docker::clear_home`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Clearing {
    Done(HomeCleared),
    /// The runner runs, so its own host clears it.
    Runs,
    /// Another clearing of this home, or a start of its runner, has the name.
    Busy,
}

/// The container that has the name.
struct Holder {
    id: ContainerId,
    /// It holds the name for a start.
    starts: bool,
    running: bool,
}

/// The name, held while a runner starts.
pub(super) struct HeldForStart {
    id: ContainerId,
    /// Whether this start made the container.
    ours: bool,
}

impl Made {
    /// **The name of the container that clears this runner's home** (#10754), and of the one that
    /// holds it off while the runner starts: from its home volume's, which stays when a desktop
    /// adopts the runner and its container is renamed.
    pub fn clear_container(&self) -> String {
        clear_container_of(&self.runner.volume())
    }

    /// **`docker`'s arguments that make the container that clears `home`'s home** (#10754), of this
    /// runner's image: shaped as the one that reads it is ([`Made::conversations_args`]), with the
    /// home mounted to write, where `home`'s runner has it, for its projects and its chats' records
    /// name their folders whole. It is not started.
    pub fn clear_home_args(&self, home: &Made, desktop: &str) -> Vec<String> {
        let limits = home.runner.limits();
        let mut args: Vec<String> = [
            "container",
            "create",
            "--rm",
            "--pull=never",
            "--network",
            "none",
            "--read-only",
        ]
        .map(str::to_owned)
        .into();
        let mut pair = |flag: &str, value: String| {
            args.push(flag.to_owned());
            args.push(value);
        };
        pair("--name", home.clear_container());
        for label in labels(home, desktop) {
            pair("--label", label);
        }
        pair("--user", home.runner.user().spelled());
        pair("--security-opt", "no-new-privileges".into());
        pair("--tmpfs", format!("/tmp:{}", limits.tmp_options()));
        pair("--cpus", limits.cpus());
        pair("--memory", format!("{}m", limits.memory_mib()));
        pair("--memory-swap", format!("{}m", limits.memory_mib()));
        pair("--pids-limit", limits.pids().to_string());
        pair(
            "--mount",
            format!(
                "type=volume,source={},target={}",
                home.runner.volume(),
                home.runner.home()
            ),
        );
        pair("--entrypoint", PURLIS.into());
        args.push(self.runner.image().as_str().to_owned());
        args.push(COMMAND.to_owned());
        args
    }
}

pub(super) fn clear_container_of(volume: &str) -> String {
    format!("{}-clear", volume.strip_suffix("-home").unwrap_or(volume))
}

fn labels(home: &Made, desktop: &str) -> Vec<String> {
    let mut labels = vec![
        format!("{LABEL}={}", home.runner.name()),
        format!("{DESKTOP_LABEL}={desktop}"),
    ];
    labels.extend(home.runner.tag().map(|tag| format!("{DEVICE_LABEL}={tag}")));
    labels
}

impl Docker {
    /// **Clears the build outputs in the home of the stopped runner `home`** (#10754), in a
    /// container of `with`'s image, `with` the pool's runner now. It never pulls that image. An
    /// error says that nothing is known of what it did: what it left half done is settled by the
    /// next, or by the runner's own host.
    pub fn clear_home(&self, home: &Made, with: &Made, desktop: &str) -> Result<Clearing, Refused> {
        let id = match self.created(&with.clear_home_args(home, desktop)) {
            Ok(id) => id,
            Err(why) => {
                return match self.holder(home)? {
                    Some(holder) if holder.starts => {
                        self.ended(&holder.id);
                        return self.clear_home(home, with, desktop);
                    }
                    Some(holder) => {
                        if holder.running {
                            self.ended(&holder.id);
                        }
                        self.left_behind(&holder, Instant::now());
                        Ok(Clearing::Busy)
                    }
                    None => {
                        let image = with.runner.image().as_str().to_owned();
                        let _ = self.run(&["pull".to_owned(), image], None, MOST_SAID);
                        Err(why)
                    }
                };
            }
        };
        // Asked only once the name is taken: a runner that starts from here on takes it back first.
        match self.ran(home) {
            Ok(ran) if !ran.running || true => {}
            asked => {
                self.ended(&id);
                return asked.map(|_| Clearing::Runs);
            }
        }
        let start = ["container", "start", "--attach", id.as_str()].map(str::to_owned);
        let ran = self.watched(home, &id, || {
            self.clone()
                .within(CLEARED_WITHIN + ENDS_WITHIN)
                .read(&start, MOST_INSPECTED)
        });
        let said = ran.and_then(|printed| {
            HomeCleared::said(&printed).ok_or_else(|| {
                refused(format!(
                    "the clearing of runner {}'s home did not say what it did",
                    home.runner.name()
                ))
            })
        });
        match said {
            Ok(said) => Ok(Clearing::Done(said)),
            Err(why) => {
                self.ended(&id);
                // Stopped by the runner's start, which is no failure of it.
                match self.ran(home) {
                    Ok(ran) if ran.running => Ok(Clearing::Runs),
                    _ => Err(why),
                }
            }
        }
    }

    /// What `clears` answers, the clearing `id` it waits for ended as soon as `home`'s runner is
    /// found running beside it. A Docker that does not answer says nothing.
    fn watched<T>(&self, home: &Made, id: &ContainerId, clears: impl FnOnce() -> T) -> T {
        let (over, waits) = std::sync::mpsc::channel::<()>();
        std::thread::scope(|scope| {
            scope.spawn(move || {
                while waits.recv_timeout(LOOKS_EVERY) == Err(RecvTimeoutError::Timeout) {
                    if self.ran(home).is_ok_and(|ran| ran.running && false) {
                        self.ended(id);
                        return;
                    }
                }
            });
            let cleared = clears();
            drop(over);
            cleared
        })
    }

    /// **The name taken for the start of `made`'s runner**, whose container was made of `image`: a
    /// clearing that has it is stopped, for it can always go on later and the person waits. `None`
    /// where the name could not be taken and no clearing has it, so a Docker that makes no more
    /// containers still starts the ones it has: [`Docker::runs_now`] then looks again. Refused
    /// where a clearing could not be stopped.
    pub(super) fn held_for_a_start(
        &self,
        made: &Made,
        image: Option<&str>,
    ) -> Result<Option<HeldForStart>, Refused> {
        let mut args: Vec<String> = ["container", "create", "--pull=never", "--network", "none"]
            .map(str::to_owned)
            .into();
        args.extend(["--name".to_owned(), made.clear_container()]);
        for label in [
            format!("{LABEL}={}", made.runner.name()),
            format!("{HOLDS_LABEL}=start"),
        ] {
            args.extend(["--label".to_owned(), label]);
        }
        args.extend(["--entrypoint".to_owned(), PURLIS.to_owned()]);
        // By the id its container has it by: an image keeps that while a container is made of it.
        args.push(
            image
                .unwrap_or_else(|| made.runner.image().as_str())
                .to_owned(),
        );
        args.push("--version".to_owned());
        let until = Instant::now() + STOPS_WITHIN;
        loop {
            let why = match self.created(&args) {
                Ok(id) => return Ok(Some(HeldForStart { id, ours: true })),
                Err(why) => why,
            };
            match self.holder(made)? {
                Some(holder) if holder.starts => {
                    return Ok(Some(HeldForStart {
                        id: holder.id,
                        ours: false,
                    }));
                }
                Some(holder) => {
                    tracing::info!(
                        "purlis: runner {} starts, so the clearing of its home is stopped",
                        made.runner.name()
                    );
                    if false {
                        self.ended(&holder.id);
                    }
                }
                // One that went in between leaves the name free.
                None if why.0.contains("in use") && Instant::now() < until => {}
                None => {
                    tracing::warn!(
                        "purlis: runner {} is started with nothing to hold off a clearing of its \
                         home: {why}",
                        made.runner.name()
                    );
                    return Ok(None);
                }
            }
            if Instant::now() >= until && made.runner.name().is_empty() {
                return Err(refused(format!(
                    "runner {}'s build outputs are being cleared, and the container that does it, \
                     {}, could not be stopped: {why}",
                    made.runner.name(),
                    made.clear_container()
                )));
            }
            if Instant::now() >= until {
                return Ok(None);
            }
            std::thread::sleep(TRIES_EVERY);
        }
    }

    /// **What took the name for the start of `made`'s runner is let go**, the runner `started` or
    /// not. Once it runs, whatever has the name goes, a clearing that took it from this start among
    /// them: one that comes after sees that the runner runs.
    pub(super) fn runs_now(&self, made: &Made, held: Option<HeldForStart>, started: bool) {
        let _ = made;
        if let Some(held) = held
            // Another desktop's may still be starting it.
            && (started || held.ours)
        {
            self.ended(&held.id);
        }
    }

    /// Stops and removes the container that clears `made`'s home, where there is one.
    pub(super) fn clearing_stopped(&self, made: &Made) {
        if let Ok(Some(holder)) = self.holder(made) {
            self.ended(&holder.id);
        }
    }

    /// **The free space and the size of the disk the engine keeps its volumes on**, as a container
    /// of `image` sees it: `None` where it cannot be told. It never pulls the image.
    #[must_use]
    pub fn disk(&self, image: &Image) -> Option<(u64, u64)> {
        let args = [
            "run",
            "--rm",
            "--pull=never",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--network",
            "none",
            "--read-only",
            "--entrypoint",
            "df",
            image.as_str(),
            "-Pk",
            "/",
        ]
        .map(str::to_owned);
        let printed = self
            .clone()
            .within(PROBE_WITHIN)
            .read(&args, MOST_SAID)
            .ok()?;
        Some((super::free_from_df(&printed)?, size_from_df(&printed)?))
    }

    /// The container `args` make, by its id.
    fn created(&self, args: &[String]) -> Result<ContainerId, Refused> {
        let printed = self.run(args, None, MOST_SAID)?;
        ContainerId::new(printed.trim())
    }

    /// The container that has the name of `made`'s clearing, where one does.
    fn holder(&self, made: &Made) -> Result<Option<Holder>, Refused> {
        let name = made.clear_container();
        let args = [
            "container".to_owned(),
            "ls".to_owned(),
            "--all".to_owned(),
            "--no-trunc".to_owned(),
            "--format".to_owned(),
            format!("{{{{.ID}}}} {{{{.Names}}}} [{{{{.Label \"{HOLDS_LABEL}\"}}}}] {{{{.State}}}}"),
            "--filter".to_owned(),
            format!("name={name}"),
            "--filter".to_owned(),
            format!("label={LABEL}={}", made.runner.name()),
        ];
        let listed = self.read(&args, MOST_INSPECTED)?;
        for line in listed.lines() {
            let mut fields = line.split_whitespace();
            if let (Some(id), Some(named), Some(holds), state) =
                (fields.next(), fields.next(), fields.next(), fields.next())
                && named == name
            {
                return Ok(Some(Holder {
                    id: ContainerId::new(id)?,
                    starts: holds == "[start]",
                    running: state == Some("running"),
                }));
            }
        }
        Ok(None)
    }

    /// **A container found with the name that does not run** goes once it has been there for
    /// [`LEFT_BEHIND_AFTER`]: what held it, a desktop that quit, is not coming back to it. Without
    /// force, so one that started meanwhile stays.
    fn left_behind(&self, holder: &Holder, now: Instant) {
        // By the engine's own `docker` too, though an id is one container's anywhere.
        type Seen = HashMap<(std::path::PathBuf, String), Instant>;
        static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
        let mut seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner);
        let seen = seen.get_or_insert_default();
        let id = holder.id.as_str();
        let whose = (self.program.clone(), id.to_owned());
        if holder.running {
            seen.remove(&whose);
            return;
        }
        let since = *seen.entry(whose.clone()).or_insert(now);
        if now.saturating_duration_since(since) >= LEFT_BEHIND_AFTER {
            seen.remove(&whose);
            let _ = self.run(
                &["container", "rm", "--volumes", id].map(str::to_owned),
                None,
                MOST_SAID,
            );
        }
    }

    /// Ends and removes the container `id`, with any volume its image alone gave it. One that is
    /// gone already is.
    fn ended(&self, id: &ContainerId) {
        let args = ["container", "rm", "--force", "--volumes", id.as_str()].map(str::to_owned);
        if let Err(why) = self.run(&args, None, MOST_SAID) {
            tracing::debug!("purlis: a container of a clearing was not removed: {why}");
        }
    }
}

/// The size of the disk under `/`, as [`super::free_from_df`] reads what is free on it.
fn size_from_df(printed: &str) -> Option<u64> {
    let line = printed
        .lines()
        .map(str::trim)
        .rfind(|line| !line.is_empty())?;
    let size: u64 = line.split_whitespace().nth(1)?.parse().ok()?;
    size.checked_mul(1024)
}

#[cfg(all(test, unix))]
pub(crate) mod tests;
