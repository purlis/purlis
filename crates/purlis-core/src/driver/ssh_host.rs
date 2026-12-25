// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A machine reached over SSH, with no container, as a driver** (#10266, rulings 1, 2, 7 and 8
//! on #7180): purlis is installed there as a version beside any other ([`runnerinstall`]), its
//! host is kept by the account's systemd user manager ([`crate::runnerhost`]), and every chat of
//! the pool shares that host, each a process in a unit of its own
//! ([`crate::runnerhost::chatunit`]).
//!
//! - **It is reached through the system's own `ssh`**, held to the one host key the person
//!   confirmed ([`sshroute::pinned_options`]), running `purlis bridge` there: the link's bytes are
//!   that command's standard input and output (ADR 0078 §2). How it signs in is the person's own
//!   ssh settings and agent; purlis is given no key.
//! - **What is sent there was verified here** ([`Verified`]), and is hashed again once there.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use purlis_session_protocol::hostlink::{NotChecked, Pinned, Prepared};

use super::{
    Asleep, Attachment, CHECK_WITHIN, Driver, Here, Listed, Place, Release, Started, Starting,
    State, not_checked_as, not_kept,
};
use crate::pools::VOUCHED_NOW_WITHIN;
use crate::runnerinstall::{self, Delivery, Target, Verified};
use crate::runners::{self, HostKept, HostPool, Refused, sshhost};
use crate::sshroute::{self, Reach, connect};

/// How long the machine's service manager may take to start the host, or to stop it with the
/// chats it runs.
const SERVES_WITHIN: Duration = Duration::from_secs(120);

/// **The purlis to put on a machine**: a release's asset for its platform, verified.
#[derive(Debug, Clone)]
pub struct Asset {
    pub verified: Verified,
    pub bytes: Arc<Vec<u8>>,
}

/// Finds the asset for the platform a machine turns out to be.
pub type FindAsset = Arc<dyn Fn(Target) -> Result<Asset, String> + Send + Sync>;

/// A native SSH host's driver.
pub struct OnSshHost {
    here: Here,
    pool: String,
    /// The pool to make, where it is not kept yet, and the purlis to install there.
    adding: Option<(HostPool, FindAsset)>,
    /// The `ssh` to run and where each run's settings are kept, where not this machine's own.
    through: Option<(PathBuf, PathBuf)>,
}

impl OnSshHost {
    /// The driver of the pool kept as `pool`.
    pub fn of(here: Here, pool: &str) -> OnSshHost {
        OnSshHost {
            here,
            pool: pool.to_owned(),
            adding: None,
            through: None,
        }
    }

    /// The driver of `pool`, which [`Driver::prepare`] adds: `asset` is asked once the machine
    /// has said its platform.
    pub fn adding(here: Here, pool: HostPool, asset: FindAsset) -> OnSshHost {
        OnSshHost {
            here,
            pool: pool.name().to_owned(),
            adding: Some((pool, asset)),
            through: None,
        }
    }

    /// The same, running `ssh` with its settings kept in `settings_in`: a test's.
    #[must_use]
    pub fn through(mut self, ssh: PathBuf, settings_in: PathBuf) -> OnSshHost {
        self.through = Some((ssh, settings_in));
        self
    }

    fn reach(&self, pool: &HostPool) -> Result<Reach, String> {
        let (ssh, settings_in) = match &self.through {
            Some(through) => through.clone(),
            None => (
                sshroute::ssh_here()?,
                sshroute::pool::folders()
                    .map_err(|why| crate::poolsetup::connect_said(&why))?
                    .1,
            ),
        };
        Ok(Reach {
            ssh,
            route: pool.route().clone(),
            pool: pool.name().to_owned(),
            key: pool.host_key().clone(),
            settings_in,
        })
    }

    /// The pool and its runner, as they are kept now.
    fn kept(&self) -> Result<(HostPool, HostKept), Refused> {
        runners::host_runner_for(&self.here.config, &self.pool)?.ok_or_else(|| {
            Refused::Other(format!(
                "no pool named {} is a machine reached over SSH here",
                self.pool
            ))
        })
    }

    /// The same, refused where its runner is no longer the one at `place`.
    fn kept_at(&self, place: &Place) -> Result<(HostPool, HostKept), Refused> {
        self.kept()
            .ok()
            .filter(|(_, kept)| Place::on_ssh_host(kept) == *place)
            .ok_or_else(|| Refused::Other(not_kept(place)))
    }

    /// **Takes the host the pool runs there back from its machine's service manager**, which ends
    /// the chats it runs. The installed purlis stays, for the next install to prune.
    pub fn take_back(&self) -> Result<(), Refused> {
        let (pool, kept) = self.kept()?;
        let reach = self.reach(&pool).map_err(Refused::Other)?;
        there(&reach, &kept.binary, "serve --remove", None).map(drop)
    }
}

impl OnSshHost {
    /// **Runs the machine's own sign-out of the profile `name`** (#10267), as a Docker runner's.
    pub fn sign_out(&self, name: &str) -> Result<(), Refused> {
        // It is a word of a shell's line there.
        if !crate::profiles::name_ok(name) {
            return Err(Refused::Other(format!(
                "'{}' is not a profile's name",
                crate::shown::short(name)
            )));
        }
        let (pool, kept) = self.kept()?;
        let reach = self.reach(&pool).map_err(Refused::Other)?;
        there(
            &reach,
            &kept.binary,
            &format!("profile sign-out {name}"),
            None,
        )
        .map(drop)
    }

    /// **Asks the machine's purlis what `ask` asks of its forge credentials** (#10267), over the
    /// same pinned ssh as everything else, and answers what it holds after: never a token.
    pub fn forge_credential(
        &self,
        ask: &crate::forge::hostroute::credential::Ask,
    ) -> Result<Vec<crate::forge::hostroute::credential::Status>, Refused> {
        let (pool, kept) = self.kept()?;
        let reach = self.reach(&pool).map_err(Refused::Other)?;
        let mut line = zeroize::Zeroizing::new(
            serde_json::to_string(ask).map_err(|why| Refused::Other(why.to_string()))?,
        );
        line.push('\n');
        let said = there(
            &reach,
            &kept.binary,
            "bridge --forge-credential",
            Some(&line),
        )?;
        serde_json::from_str(said.trim()).map_err(|_| {
            Refused::Other(format!(
                "{} did not say which forge credentials it holds",
                pool.route().host()
            ))
        })
    }
}

/// What the purlis at `binary` printed, run there with `words`: refused where it did not succeed.
fn there(reach: &Reach, binary: &str, words: &str, input: Option<&str>) -> Result<String, Refused> {
    runnerinstall::run_ok_there(
        reach,
        runnerinstall::for_login_shell(&format!("exec {binary} {words}")),
        input.map(str::as_bytes),
        SERVES_WITHIN,
    )
    .map_err(|why| Refused::Other(why.to_string()))
}

/// What the service of the host of `version` is called there.
fn unit_of(version: &str) -> String {
    crate::runnerhost::Service {
        binary: PathBuf::new(),
        version: Some(version.to_owned()),
        config_home: None,
        landlock: None,
    }
    .unit_name()
}

/// Whether the machine keeps a service of `version`'s host already: its unit's file is there.
fn serves_already(reach: &Reach, version: &str) -> Result<bool, Refused> {
    let unit = unit_of(version);
    let printed = runnerinstall::run_ok_there(
        reach,
        runnerinstall::for_login_shell(&format!(
            "if [ -e \"${{XDG_CONFIG_HOME:-$HOME/.config}}/systemd/user/{unit}\" ]; \
             then echo kept; else echo none; fi"
        )),
        None,
        VOUCHED_NOW_WITHIN,
    )
    .map_err(|why| Refused::Other(why.to_string()))?;
    Ok(printed.trim() != "none")
}

/// **The Landlock version the machine's chats are held at**, as the purlis at `binary` there reads
/// its kernel's (ruling 10 on #7180, #10268): `None` where it has the one every chat needs, else
/// the older one it has, which its host is told and the pool says. Refused where it has none: no
/// chat would start.
fn sandboxes(reach: &Reach, binary: &str) -> Result<Option<i32>, Refused> {
    let printed = there(reach, binary, purlis_linux_sandbox::LANDLOCK, None)?;
    let host = reach.route.host();
    match crate::dockerpool::kernel::abi_printed(&printed) {
        Some(abi) if abi >= purlis_linux_sandbox::MIN_ABI => Ok(None),
        Some(abi) if abi >= 1 => Ok(Some(abi)),
        Some(_) => Err(Refused::Other(format!(
            "{host}'s kernel doesn't have Landlock (Linux 5.13 or later, turned on), which \
             purlis's sandbox needs, so no chat would start there. Update {host}'s kernel, \
             restart it, then add it again. Linux 6.12 or later holds a chat best."
        ))),
        None => Err(Refused::Other(format!(
            "{host} did not say whether its kernel can sandbox a chat: {}",
            crate::shown::short(printed.trim())
        ))),
    }
}

impl Driver for OnSshHost {
    /// **Installs purlis on the machine, pairs with it and has its service manager keep its
    /// host**, then keeps the pool. A machine that refuses a step keeps no pool, and a
    /// service that was not there before this call is taken back.
    fn prepare(&self, desktop: &Pinned) -> Result<(), Refused> {
        let Some((pool, asset)) = &self.adding else {
            return self.kept().map(drop);
        };
        let config = &self.here.config;
        let other = |why: String| Refused::Other(why);
        if let Ok(Some((kept, _))) = runners::host_runner_for(config, pool.name())
            && (kept.route(), kept.host_key()) == (pool.route(), pool.host_key())
        {
            return Ok(());
        }
        sshhost::name_free(config, pool.name())?;
        let reach = self.reach(pool).map_err(other)?;
        let probed = runnerinstall::probe(&reach).map_err(|why| other(why.to_string()))?;
        if probed.target == Target::MacosArm64 {
            return Err(Refused::Other(format!(
                "{} is a Mac, and purlis runs chats without Docker only on Linux so far",
                pool.route().host()
            )));
        }
        let asset = asset(probed.target).map_err(other)?;
        // Sent from here, whatever the machine could download itself: the bytes are here, just
        // verified, and it needs no way out to the internet.
        let installed = runnerinstall::install(
            &reach,
            &probed,
            &asset.verified,
            Delivery::Upload(&asset.bytes),
        )
        .map_err(|why| other(why.to_string()))?;
        let binary = installed.binary().to_owned();
        let host = pool.route().host();
        let landlock = sandboxes(&reach, &binary)?;
        let ours = format!("{}\n", crate::runnerlink::to_line(desktop));
        let answered = there(&reach, &binary, "bridge --pair --or-again", Some(&ours))?;
        let pinned = crate::runnerlink::from_line(&answered).map_err(other)?;
        // Paired with this desktop, so no other one's add is under way there. Everything refused
        // before `serve --install` has placed no service, and takes none back.
        sshhost::no_pool_yet(config, pool, &pinned)?;
        let served = serves_already(&reach, asset.verified.version())?;
        let keep = || {
            let install = match landlock {
                None => "serve --install".to_owned(),
                Some(version) => format!(
                    "serve --install {} {version}",
                    purlis_linux_sandbox::LANDLOCK_FLAG
                ),
            };
            let said = there(&reach, &binary, &install, None)?;
            // The link is an SSH sign-in: each time it dropped, the host and every chat would go.
            if said.contains(crate::runnerhost::STOPS_AT_SIGN_OUT) {
                return Err(Refused::Other(format!(
                    "{host} stops your programs when you sign out, so your chats would end each \
                     time the link dropped, and only an administrator can change that. Ask one to \
                     run `sudo loginctl enable-linger <your account>` on {host}, then add it again."
                )));
            }
            let kept = HostKept {
                name: pool.name().to_owned(),
                version: asset.verified.version().to_owned(),
                binary: binary.clone(),
                pinned: pinned.clone(),
                paired: runners::now(),
                landlock,
            };
            sshhost::keep_host_locked(config, pool, &kept, desktop, &runners::lock(config))
        };
        keep().map_err(|refused| {
            // Another add from this desktop kept the machine meanwhile: the service is its pool's.
            if matches!(sshhost::pool_at(config, &pinned), Ok(Some(_))) {
                return refused;
            }
            let why = refused.to_string();
            let why = why.trim_end_matches('.');
            // One that was there before this call may be serving chats: it is left, and said.
            if served {
                return Refused::Other(format!(
                    "{why}. {host} already had purlis's service before this, so it was left there. \
                     If you don't use it, run this on {host} to remove it: {binary} serve --remove"
                ));
            }
            match there(&reach, &binary, "serve --remove", None) {
                Ok(_) => refused,
                Err(stays) => Refused::Other(format!(
                    "{why}. purlis could not take back what it had started there either: {stays}. \
                     To remove it, run this on {host}: {binary} serve --remove"
                )),
            }
        })
    }

    /// Every chat shares the machine's one host, which its service manager keeps running.
    fn start(&self, chat: &Starting<'_>) -> Result<Started, Refused> {
        let place = match chat {
            Starting::New { .. } => Place::on_ssh_host(&self.kept()?.1),
            Starting::At(place) => {
                self.kept_at(place)?;
                (*place).clone()
            }
        };
        Ok(Started { place, waits: None })
    }

    fn attach(&self, place: &Place, _asleep: Asleep, _device: &str) -> Result<Attachment, String> {
        let (pool, kept) = self.kept_at(place).map_err(|why| why.to_string())?;
        let reach = self.reach(&pool)?;
        // The pinned key's file is there for as long as the link may run ssh again.
        let (folder, known_hosts) = reach.known_hosts_for_a_run()?;
        let folder = Arc::new(folder);
        let mut args = sshroute::sign_in_args(&reach.route, &reach.pool, &known_hosts)?;
        // The bridge in place of the sign-in's `true`.
        args.pop();
        args.push(runnerinstall::for_login_shell(&format!(
            "exec {} bridge",
            kept.binary
        )));
        let (config, at) = (self.here.config.clone(), place.clone());
        Ok(Attachment {
            program: reach.ssh.clone(),
            args,
            check: Arc::new(move || {
                OnSshHost::of(Here::with_no_program(&config), &at.pool)
                    .kept_at(&at)
                    .map_err(|why| NotChecked::Refused(why.to_string()))?;
                connect::key_held(
                    &reach.ssh,
                    &reach.route,
                    &reach.pool,
                    &reach.key,
                    &reach.settings_in,
                )
                .map_err(|found| {
                    not_checked_as(crate::poolsetup::connect_said(&found), found.remote_state())
                })
            }),
            // The person's own agent and settings are what ssh signs in with.
            prepare: Arc::new(move || {
                Ok(Prepared {
                    env: Vec::new(),
                    cleared: Vec::new(),
                    held: Box::new(Arc::clone(&folder)),
                })
            }),
            within: Some(CHECK_WITHIN),
            pinned: kept.pinned,
        })
    }

    /// Read from what is kept here: the machine is not asked.
    fn list(&self) -> Result<Vec<Listed>, Refused> {
        Ok(runners::host_runners(&self.here.config)?
            .iter()
            .filter(|kept| kept.name == self.pool)
            .map(|kept| Listed {
                place: Place::on_ssh_host(kept),
                state: State::NotAsked,
            })
            .collect())
    }

    /// Whether the machine's user manager says the host's unit is active.
    fn runs(&self, place: &Place) -> bool {
        let Ok((pool, kept)) = self.kept_at(place) else {
            return false;
        };
        let Ok(reach) = self.reach(&pool) else {
            return false;
        };
        let unit = unit_of(&kept.version);
        runnerinstall::run_ok_there(
            &reach,
            runnerinstall::for_login_shell(&format!(
                "exec systemctl --user is-active --quiet {unit}"
            )),
            None,
            VOUCHED_NOW_WITHIN,
        )
        .is_ok()
    }

    /// The host is every chat's, so it stays.
    fn stop(&self, _place: &Place) -> Result<(), Refused> {
        Ok(())
    }

    /// Nothing yet: a newer version beside this one is #10269's. The images a release names are
    /// for containers, and this machine runs none.
    fn update(&self, _to: &Release<'_>, _desktop: &Pinned) -> Result<Option<Place>, Refused> {
        Ok(None)
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
