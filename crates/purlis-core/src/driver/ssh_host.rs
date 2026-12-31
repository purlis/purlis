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
//! - **An update puts the new version beside the old one** (#10269, ruling 7): the machine then
//!   runs a host of each. New chats start on the new one's; the old one's keeps its chats until
//!   they end, then stops itself (#6704), and a later install prunes it. Both answer with the
//!   machine's one device id and key, so a [`Place`] names the version by its runner's name.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use purlis_session_protocol::hostlink::{NotChecked, Pinned, Prepared};

use super::{
    Asleep, Attachment, CHECK_WITHIN, Driver, Here, Listed, Place, Release, Started, Starting,
    State, not_checked_as, not_kept,
};
use crate::pools::VOUCHED_NOW_WITHIN;
use crate::runnerinstall::{self, Delivery, Target, Verified};
use crate::runners::{self, HostKept, HostPool, Landlock, Refused, sshhost};
use crate::sshroute::{self, Reach, connect};

/// How long the machine's service manager may take to start the host, or to stop it with the
/// chats it runs.
const SERVES_WITHIN: Duration = Duration::from_secs(120);

/// How long [`OnSshHost::stopped`] may take to answer.
const STOPPED_WITHIN: Duration = VOUCHED_NOW_WITHIN;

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
    /// Another way to the pool's machine, not kept yet ([`OnSshHost::reached_as`]).
    instead: Option<HostPool>,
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
            instead: None,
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
            instead: None,
            through: None,
        }
    }

    /// The same, reaching the pool's own runner as `pool` says and not as it is kept: what shows
    /// that its machine answers there before that way is kept (#10265).
    #[must_use]
    pub fn reached_as(mut self, pool: HostPool) -> OnSshHost {
        self.instead = Some(pool);
        self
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
        let (pool, kept) =
            runners::host_runner_for(&self.here.config, &self.pool)?.ok_or_else(|| {
                Refused::Other(format!(
                    "no pool named {} is a machine reached over SSH here",
                    self.pool
                ))
            })?;
        Ok((self.instead.clone().unwrap_or(pool), kept))
    }

    /// The pool and its runner at `place`, one that drains too: refused where it is kept no more.
    /// Reached as [`OnSshHost::reached_as`] says, where it says another way (#10265).
    fn kept_at(&self, place: &Place) -> Result<(HostPool, HostKept), Refused> {
        runners::host_runner_for(&self.here.config, &place.name())
            .ok()
            .flatten()
            .filter(|(_, kept)| Place::on_ssh_host(kept) == *place)
            .map(|(pool, kept)| (self.instead.clone().unwrap_or(pool), kept))
            .ok_or_else(|| Refused::Other(not_kept(place)))
    }

    /// The pool's runners that drain, as they are kept now.
    fn draining(&self) -> Result<Vec<HostKept>, Refused> {
        let mut draining = runners::host_draining(&self.here.config)?;
        draining.retain(|kept| kept.name == self.pool);
        Ok(draining)
    }

    /// **Takes every host the pool runs there back from its machine's service manager**, which
    /// ends the chats they run: the ones that drain, then the pool's. Each is tried whatever the
    /// others answered, and the first refusal is the answer. What is installed stays, for the
    /// next install to prune.
    pub fn take_back(&self) -> Result<(), Refused> {
        let (pool, kept) = self.kept()?;
        let reach = self.reach(&pool).map_err(Refused::Other)?;
        let mut answered = Ok(());
        for old in self.draining()? {
            answered = answered.and(an_older_ones_service_goes(&reach, &old));
        }
        answered.and(there(&reach, &kept.binary, "serve --remove", None).map(drop))
    }

    /// **Lets go of `old`, a version that drains, once it has no chat** (#10269), and says whether
    /// it did: its machine says it stopped, or `chats` counts none on it. Its service is taken back
    /// before it is forgotten: once its row is gone nothing here names it, so a removal of the pool
    /// would leave it there, started at every boot. What does not answer keeps it, for the next
    /// look.
    pub fn let_go(
        &self,
        old: &HostKept,
        chats: impl FnOnce(&Place) -> Result<u32, String>,
    ) -> Result<bool, Refused> {
        if !self.draining()?.contains(old) {
            return Ok(false);
        }
        let place = Place::on_ssh_host(old);
        if !self.stopped(&place)? && chats(&place).map_err(Refused::Other)? > 0 {
            return Ok(false);
        }
        let (pool, _) = self.kept_at(&place)?;
        let reach = self.reach(&pool).map_err(Refused::Other)?;
        an_older_ones_service_goes(&reach, old)?;
        sshhost::forget_drained_host(&self.here.config, old)?;
        Ok(true)
    }

    /// **Whether the host at `place` has stopped**, as its machine's service manager says: it runs
    /// no chat, and none comes back to it. Refused where the machine did not say, which is no
    /// word that it stopped. One between two starts has not.
    pub fn stopped(&self, place: &Place) -> Result<bool, Refused> {
        let (pool, kept) = self.kept_at(place)?;
        let reach = self.reach(&pool).map_err(Refused::Other)?;
        let asked = runnerinstall::for_login_shell(&format!(
            "[ -e {binary} ] || {{ echo inactive; exit 0; }}; \
             exec systemctl --user show --property=ActiveState --value {unit}",
            binary = kept.binary,
            unit = unit_of(&kept.version),
        ));
        runnerinstall::run_ok_there(&reach, asked, None, STOPPED_WITHIN)
            .map(|state| matches!(state.trim(), "inactive" | "failed"))
            .map_err(|why| Refused::Other(why.to_string()))
    }

    /// **Reads the machine's Landlock version again, where its host was told an older one**
    /// (#10424), and keeps it for the pool to say. A kernel is changed by a restart, which no link
    /// outlives, so this is asked as each link is made ([`Driver::attach`]). It is asked once the
    /// kernel has every rule too: the host still takes the version it was told, so the pool has to
    /// hear of an older kernel started again. One below that is kept as that: no chat starts there.
    ///
    /// **A look that fails is kept as not known**, since the kernel read before may be there no
    /// more. Where the pool says the version its host was told, that stays: it is the least a chat
    /// is held at there.
    pub fn reads_its_kernel_again(&self) -> Result<(), Refused> {
        let (pool, kept) = self.kept()?;
        let Some(was) = kept.landlock else {
            return Ok(());
        };
        let read = self
            .reach(&pool)
            .map_err(Refused::Other)
            .and_then(|reach| sandboxes(&reach, &kept.binary));
        let now = match &read {
            Ok(older) => {
                let now = older.unwrap_or(purlis_linux_sandbox::MIN_ABI);
                Some(now.max(was.told))
            }
            Err(_) if was.now == Some(was.told) => was.now,
            Err(_) => None,
        };
        if now != was.now {
            sshhost::keep_landlock(&self.here.config, &kept, now)?;
        }
        read.map(drop)
    }

    /// **Installs what `asset` finds on the machine `reach` reaches**, beside what is there, and
    /// answers its version, its binary and the Landlock version [`sandboxes`] reads there: refused
    /// where it is no machine chats can run on.
    fn installs(
        reach: &Reach,
        asset: &FindAsset,
    ) -> Result<(String, String, Option<i32>), Refused> {
        let other = |why: String| Refused::Other(why);
        let probed = runnerinstall::probe(reach).map_err(|why| other(why.to_string()))?;
        if probed.target == Target::MacosArm64 {
            return Err(Refused::Other(format!(
                "{} is a Mac, and purlis runs chats without Docker only on Linux so far",
                reach.route.host()
            )));
        }
        let asset = asset(probed.target).map_err(other)?;
        // Sent from here, whatever the machine could download itself: the bytes are here, just
        // verified, and it needs no way out to the internet.
        let installed = runnerinstall::install(
            reach,
            &probed,
            &asset.verified,
            Delivery::Upload(&asset.bytes),
        )
        .map_err(|why| other(why.to_string()))?;
        let binary = installed.binary().to_owned();
        let landlock = sandboxes(reach, &binary)?;
        Ok((asset.verified.version().to_owned(), binary, landlock))
    }
}

/// [`OnSshHost::reads_its_kernel_again`] for the pool `pool`, on a thread of its own: it is one more
/// sign-in, which the link never waits for. What fails is tried again at the next link.
fn its_kernel_read_beside_the_link(config: &Path, pool: &str, reach: &Reach) {
    let driver = OnSshHost::of(Here::with_no_program(config), pool)
        .through(reach.ssh.clone(), reach.settings_in.clone());
    if !driver.kept().is_ok_and(|(_, kept)| kept.landlock.is_some()) {
        return;
    }
    let named = std::thread::Builder::new().name("native-host-kernel".to_owned());
    let read = named.spawn(move || {
        if let Err(why) = driver.reads_its_kernel_again() {
            tracing::debug!(
                "purlis: the kernel of pool {}'s machine was not read again: {why}",
                driver.pool
            );
        }
    });
    if let Err(why) = read {
        tracing::debug!("purlis: no thread to read a machine's kernel on: {why}");
    }
}

/// The service of `old`, a version that drains, taken back from its machine's service manager.
fn an_older_ones_service_goes(reach: &Reach, old: &HostKept) -> Result<(), Refused> {
    // Its service went before its binary did, where it was pruned.
    let gone = runnerinstall::for_login_shell(&format!(
        "[ -e {binary} ] || exit 0; exec {binary} serve --remove",
        binary = old.binary
    ));
    runnerinstall::run_ok_there(reach, gone, None, SERVES_WITHIN)
        .map(drop)
        .map_err(|why| {
            Refused::Other(format!(
                "{why} (its version {}, which {} serve --remove removes there)",
                old.version, old.binary
            ))
        })
}

/// Who the machine answers as, paired with `desktop` by the purlis at `binary` there.
fn paired(reach: &Reach, binary: &str, desktop: &Pinned) -> Result<Pinned, Refused> {
    let ours = format!("{}\n", crate::runnerlink::to_line(desktop));
    let answered = there(reach, binary, "bridge --pair --or-again", Some(&ours))?;
    crate::runnerlink::from_line(&answered).map_err(Refused::Other)
}

/// **The machine's service manager keeps the host of the purlis at `binary` there**, past this
/// sign-in's end, told the older Landlock version `landlock` where the machine has one (#10268).
fn serves(reach: &Reach, binary: &str, landlock: Option<i32>) -> Result<(), Refused> {
    let install = match landlock {
        None => "serve --install".to_owned(),
        Some(version) => format!(
            "serve --install {} {version}",
            purlis_linux_sandbox::LANDLOCK_FLAG
        ),
    };
    let said = there(reach, binary, &install, None)?;
    // The link is an SSH sign-in: each time it dropped, the host and every chat would go.
    if said.contains(crate::runnerhost::STOPS_AT_SIGN_OUT) {
        let host = reach.route.host();
        let account = reach.route.user().unwrap_or("<your account>");
        return Err(Refused::Other(format!(
            "{host} stops your programs when you sign out, so your chats would end each \
             time the link dropped, and only an administrator can change that. Ask one to \
             run `sudo loginctl enable-linger {account}` on {host}, then try again."
        )));
    }
    Ok(())
}

/// **`refused`, its service at `binary` taken back**, where this call placed it: one that `served`
/// there before may be serving chats, so it is left, and said.
fn takes_back(reach: &Reach, binary: &str, served: bool, refused: Refused) -> Refused {
    let host = reach.route.host();
    let why = refused.to_string();
    let why = why.trim_end_matches('.');
    if served {
        return Refused::Other(format!(
            "{why}. {host} already had purlis's service before this, so it was left there. \
             If you don't use it, run this on {host} to remove it: {binary} serve --remove"
        ));
    }
    match there(reach, binary, "serve --remove", None) {
        Ok(_) => refused,
        Err(stays) => Refused::Other(format!(
            "{why}. purlis could not take back what it had started there either: {stays}. \
             To remove it, run this on {host}: {binary} serve --remove"
        )),
    }
}

/// Whether `version` is later than `than`, as an install orders them: never where either is not
/// read as a version.
fn later(version: &str, than: &str) -> bool {
    match (
        semver::Version::parse(version),
        semver::Version::parse(than),
    ) {
        (Ok(version), Ok(than)) => version > than,
        _ => false,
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
             restart it, then try again. Linux 6.12 or later holds a chat best."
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
        if let Ok(Some((kept, _))) = runners::host_runner_for(config, pool.name())
            && (kept.route(), kept.host_key()) == (pool.route(), pool.host_key())
        {
            return Ok(());
        }
        sshhost::name_free(config, pool.name())?;
        let reach = self.reach(pool).map_err(Refused::Other)?;
        // Where each leads by the person's SSH settings; one that can't be read is told only once
        // the machine has answered ([`sshhost::no_pool_yet`]).
        let leads_to = |pool: &HostPool| {
            sshroute::connect::resolve_native(&reach.ssh, pool.route())
                .ok()
                .map(|at| (at.hostname, at.port))
        };
        sshhost::no_pool_of_its_key(config, pool, |other| {
            leads_to(other).is_some_and(|at| Some(at) == leads_to(pool))
        })?;
        // Before anything is sent there: a sign-in refused is said as Docker's setup says it.
        connect::signs_in(&reach)
            .map_err(|why| Refused::Other(crate::poolsetup::connect_said(&why)))?;
        let (version, binary, landlock) = OnSshHost::installs(&reach, asset)?;
        let pinned = paired(&reach, &binary, desktop)?;
        // Paired with this desktop, so no other one's add is under way there. Everything refused
        // before `serve --install` has placed no service, and takes none back.
        sshhost::no_pool_yet(config, pool, &pinned)?;
        let served = serves_already(&reach, &version)?;
        let keep = || {
            serves(&reach, &binary, landlock)?;
            let kept = HostKept {
                name: pool.name().to_owned(),
                version: version.clone(),
                binary: binary.clone(),
                pinned: pinned.clone(),
                paired: runners::now(),
                landlock: landlock.map(Landlock::told),
            };
            sshhost::keep_host_locked(config, pool, &kept, desktop, &runners::lock(config))
        };
        keep().map_err(|refused| {
            // Another add from this desktop kept the machine meanwhile: the service is its pool's.
            if matches!(sshhost::pool_at(config, &pinned), Ok(Some(_))) {
                return refused;
            }
            takes_back(&reach, &binary, served, refused)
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
                })?;
                its_kernel_read_beside_the_link(&config, &at.pool, &reach);
                Ok(())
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

    /// Read from what is kept here, the runners that drain last: the machine is not asked.
    fn list(&self) -> Result<Vec<Listed>, Refused> {
        let mut every = runners::host_runners(&self.here.config)?;
        every.retain(|kept| kept.name == self.pool);
        every.extend(self.draining()?);
        Ok(every
            .iter()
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

    /// **Puts a later version beside the one there, and has new chats start on it** (#10269). What
    /// fails leaves the pool on the version it runs, and takes the new one's service back. An
    /// older desktop moves nothing: the host there serves it as it is.
    fn update(&self, to: &Release<'_>, desktop: &Pinned) -> Result<Option<Place>, Refused> {
        let Release::Purlis { version, asset } = *to else {
            return Ok(None);
        };
        let (pool, was) = self.kept()?;
        if !later(version, &was.version) {
            return Ok(None);
        }
        let reach = self.reach(&pool).map_err(Refused::Other)?;
        let (version, binary, landlock) = OnSshHost::installs(&reach, asset)?;
        // Both versions' hosts read one device id, one link key and one list of peers, so this
        // answers as the pairing did, or it is no longer that machine.
        let pinned = paired(&reach, &binary, desktop)?;
        sshhost::same_machine(&was, &pinned)?;
        let served = serves_already(&reach, &version)?;
        let now = HostKept {
            name: was.name.clone(),
            version,
            binary,
            pinned,
            paired: was.paired,
            // As its kernel is now, which may be another than it was added with.
            landlock: landlock.map(Landlock::told),
        };
        serves(&reach, &now.binary, landlock)
            .and_then(|()| {
                let config = &self.here.config;
                sshhost::move_host_locked(config, &was, &now, &runners::lock(config))
            })
            .map_err(|refused| {
                // Another look moved the pool meanwhile: the service is its runner's.
                if self
                    .kept()
                    .is_ok_and(|(_, kept)| sshhost::same_runner(&kept, &now))
                {
                    return refused;
                }
                takes_back(&reach, &now.binary, served, refused)
            })?;
        Ok(Some(Place::on_ssh_host(&now)))
    }
}

#[cfg(all(test, target_os = "linux"))]
mod tests;
