// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The pools this desktop added, and the runners it pinned** (ADR 0078 §3 and §8, #2525,
//! #2679, #2749): `<config>/runners.json`, ruled 2026-10-18 and 2026-10-20, `{"version": 1,
//! "pools": [{"name", "kind", "image", "imageKind"?, "cpus", "memory", "processes", "tmp",
//! "suspendAfter", "frames", "width", "profiles"}], "runners":
//! [{"name", "pool", "container", "image", "user", "home", "device", "key", "paired", "of"?,
//! "draining"?, "sign_in_again"?, "last_stop"?, "engine"?, "home_created"?, "desktop"?,
//! "home_volume"?}]}`.
//!
//! - **A pool is named and defined only here** ([`Pool`]): a Docker pool's name, the runner
//!   image by digest, and the limits the person set, each left out where purlis's default
//!   holds ([`crate::dockerpool::Limits`]), and how long its runner is left without a link
//!   before it suspends itself (`suspendAfter`, #3471, ruled 2026-10-28), left out at a day. Its browsers' frame limits over the link
//!   are among them (#3297). So are the profiles its runner keeps (`profiles`, #4047, ruled
//!   2026-10-30): the names chosen for it, or, left out, the profile a new chat in the open
//!   project gets ([`Pool::profiles_kept`]). A workspace names a pool (`machine.json`), and a name
//!   that is not kept here, or whose runner is not, starts no chat ([`runner_for`]).
//! - **A runner's device id and public link key are kept once** ([`keep`]): a later answer for
//!   a runner already kept, with another device id or key, is refused and what was kept stays
//!   ([`Refused::KeyChanged`]), as is a device id or key another kept runner holds, or the
//!   desktop's own device id or link key. Device ids are compared without regard to case: a
//!   device id is a ULID, which reads the same in either (#2741).
//! - **Removing a runner removes everything it is** ([`remove`]): the desktop from the
//!   runner's peers while the link is up, its container and home volume for a Docker pool,
//!   whatever state they are in, and its row. Whatever could not be removed is said with how to
//!   remove it, and the row stays until all of it is gone, so the removal can be asked again.
//! - **A pool's runner follows the desktop's version, side by side** (#2749, ruled 2026-10-20):
//!   a runner made beside the pool's after an update is kept `"of": "<pool>"`, the one it
//!   replaces is kept `"draining": true` and starts no new chat, and is removed once its last
//!   chat has ended ([`succeed_locked`], [`draining`]). A runner kept without `of` is the
//!   runner of the pool of its name.
//! - **A cluster pool is a Pool of a team's cluster, reached through `kubectl`** (#3292): its
//!   row names the kubeconfig and context, the cluster's Pool, the namespace its claims are made
//!   in, and the cluster operator key pinned as it was added ([`ClusterPool`]); its one runner's
//!   row names its claim, its pod and what its pairing answered ([`ClusterKept`]).
//! - **The file is this user's alone**, `0600` in the config home's own folder, and denied to
//!   chats. A file of another version or shape is refused rather than read or replaced.

use std::path::Path;

use purlis_session_protocol::browsing::LinkFrames;
use purlis_session_protocol::hostlink::Pinned;

use crate::clusterpool::{self, Claimed, Kubectl, OperatorKey, PoolPin};
use crate::dockerpool::{ContainerId, Docker, Image, Limits, Made, Runner, User};
use crate::machine::{RUNNERS_FILE, RUNNERS_LOCK};

/// **The pools this machine does not warm as a project opens** (#7866): beside
/// [`RUNNERS_FILE`], never in it. Every key of that file is one a purlis before #7866 must know,
/// and it refuses the whole file on one it does not; this file it never reads.
pub const NOT_WARMED_FILE: &str = "pools-not-warmed.json";

/// The pools named in [`NOT_WARMED_FILE`]: none where there is no file, `None` where it cannot be
/// read, which warms no pool, since which the person turned off is not known.
fn not_warmed(config_root: &Path) -> Option<std::collections::BTreeSet<String>> {
    let path = crate::machine::dir(config_root).join(NOT_WARMED_FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Some(Default::default()),
        Err(why) => {
            tracing::warn!(
                "purlis: {} could not be read, so no pool warms: {why}",
                path.display()
            );
            return None;
        }
    };
    let read = serde_json::from_str::<serde_json::Value>(&text)
        .ok()
        .filter(|value| {
            value.as_object().is_some_and(|fields| {
                fields.len() == 2
                    && fields.get("version").and_then(serde_json::Value::as_u64) == Some(1)
            })
        })
        .and_then(|value| {
            value
                .get("pools")?
                .as_array()?
                .iter()
                .map(|name| name.as_str().map(str::to_owned))
                .collect::<Option<std::collections::BTreeSet<String>>>()
        });
    if read.is_none() {
        tracing::warn!(
            "purlis: {} is not as purlis writes it, so no pool warms",
            path.display()
        );
    }
    read
}

/// Writes `names` as [`NOT_WARMED_FILE`], or takes the file away where it names none.
fn write_not_warmed(
    config_root: &Path,
    names: &std::collections::BTreeSet<String>,
) -> Result<(), Refused> {
    let said = |why: std::io::Error| {
        Refused::Other(format!(
            "which pools warm as a project opens could not be kept: {why}"
        ))
    };
    let folder = purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config_root))
        .map_err(said)?;
    if names.is_empty() {
        return match std::fs::remove_file(crate::machine::dir(config_root).join(NOT_WARMED_FILE)) {
            Err(why) if why.kind() != std::io::ErrorKind::NotFound => Err(said(why)),
            _ => Ok(()),
        };
    }
    let text = serde_json::json!({ "version": 1, "pools": names });
    folder
        .replace_file(NOT_WARMED_FILE, format!("{text:#}\n").as_bytes())
        .map_err(said)
}

pub mod left;
pub mod sshhost;

pub use sshhost::{
    HostKept, HostPool, Landlock, SSH_HOST, Stands, host_draining, host_pools, host_runner_for,
    host_runner_stands, host_runners,
};

/// Why a runner was not kept, or the runners could not be read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Refused {
    /// A runner already kept answered with another device id or key: it is refused, and what
    /// was kept stays. The window says the runner's key changed and offers to remove it.
    KeyChanged { name: String },
    /// A wait that is one of the pool's limits ended the attempt (spec #4275, #4398): only this
    /// refusal offers to raise it.
    WaitRanOut(String),
    /// Anything else, in words a person reads.
    Other(String),
}

impl std::fmt::Display for Refused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Refused::KeyChanged { name } => write!(
                f,
                "runner {name} answered with another key than the one kept for it, so purlis \
                 refused it and keeps the key it pinned; remove the runner if it was made again"
            ),
            Refused::WaitRanOut(why) | Refused::Other(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for Refused {}

/// What a person set on a pool, each `None` where purlis's default holds: its limits
/// ([`Limits::default`]), its CPUs in thousandths, its memory and its `/tmp` in MiB, and its
/// processes; and how long its runner is left without a link from this desktop before it
/// suspends itself (`suspendAfter`, #3471, [`crate::dockerpool::SUSPEND_AFTER`]).
/// And how its runner's browsers are watched over the link (#3297): the most frames a
/// second, and the widest frame in pixels ([`LinkFrames::DEFAULT`]).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Set {
    pub millicpus: Option<u32>,
    pub memory_mib: Option<u64>,
    pub processes: Option<u32>,
    pub tmp_mib: Option<u64>,
    pub suspend_after: Option<std::time::Duration>,
    pub frames: Option<u32>,
    pub width: Option<u16>,
    /// A pool's limits on what purlis sends and waits for ([`crate::poollimits`], spec #4275).
    pub chosen: crate::poollimits::Chosen,
}

/// One Docker pool on this machine, as the person added it (#2679): its name, which its one
/// runner is called by too, the runner image by digest, and the limits the person set.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Pool {
    name: String,
    image: Image,
    set: Set,
    limits: Limits,
    price: Option<Price>,
    /// The profiles chosen for it (`profiles`, #4047), in order; `None` where none were.
    profiles: Option<Vec<String>>,
    /// Values in its row its limits can't be, kept as they were typed (#4381).
    refused_limits: Vec<crate::poollimits::RefusedValue>,
    /// **Where its engine is, where it is on another machine** (#6266, ADR 0123): kind
    /// `remote-docker`, its route and pin, over SSH or Docker's TLS API (#6267). `None` is this
    /// machine's own Docker.
    remote: Option<RemoteEngine>,
    /// **The Docker context its route was read from** (#6268, `dockerContext`), for doctor alone:
    /// never followed, and no part of what defines the pool.
    docker_context: Option<String>,
    /// **The person's mark that its machine is their own, as pinned** (#6271, ADR 0123 §5): only
    /// a pool on another machine has one, and only for the pin it was given for. A pin kept again
    /// that differs takes it away ([`Pool::on_engine`]).
    owned: bool,
    /// **Whether it warms as a project that uses it opens** (#7866, #7186 Q5): on unless the
    /// person turned it off, which [`NOT_WARMED_FILE`] keeps, never its row; only of use to a pool
    /// reached over SSH ([`Pool::warms_on_open`]).
    warm_on_open: bool,
    /// **Which of purlis's two images it uses** (#9610, `imageKind`): the runner image, which runs
    /// chats, unless its row says the dev-lane image, which builds code too. What an update moves
    /// it to is the same kind (`poolfollow`).
    image_kind: crate::runnerimage::Kind,
}

/// **The engine of a pool on another machine** (#6266, ADR 0123 §2–§3): the SSH route to it, and
/// the host key and engine id it is pinned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Remote {
    pub route: crate::sshroute::Route,
    pub pin: crate::sshroute::Pin,
}

/// **Where a pool on another machine's engine is, by its route** (#6266, #6267, ADR 0123 §2):
/// over SSH, its socket forwarded ([`Remote`]); or over Docker's TLS API, with its files and
/// pinned CA ([`crate::tlsroute::Remote`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RemoteEngine {
    Ssh(Remote),
    Tls(crate::tlsroute::Remote),
}

impl From<Remote> for RemoteEngine {
    fn from(remote: Remote) -> RemoteEngine {
        RemoteEngine::Ssh(remote)
    }
}

impl From<crate::tlsroute::Remote> for RemoteEngine {
    fn from(remote: crate::tlsroute::Remote) -> RemoteEngine {
        RemoteEngine::Tls(remote)
    }
}

impl RemoteEngine {
    /// **Its pin, as a row keeps it**: the host key and engine over SSH, the CA and engine over
    /// Docker's TLS API. What an owned mark names (#6271).
    #[must_use]
    pub fn pin_json(&self) -> serde_json::Value {
        match self {
            RemoteEngine::Ssh(remote) => remote.pin.to_json(),
            RemoteEngine::Tls(remote) => remote.pin.to_json(),
        }
    }

    /// **The machine and engine as pinned, in an Ask's words** (#6271): what a login's opt-in on
    /// it is bound to, in place of a local socket.
    #[must_use]
    pub fn pinned_said(&self) -> String {
        match self {
            RemoteEngine::Ssh(remote) => format!(
                "Docker on {}, key {}, engine {}",
                remote.route.host(),
                remote.pin.host_key.fingerprint(),
                remote.pin.engine.shown()
            ),
            RemoteEngine::Tls(remote) => format!(
                "Docker on {}, CA {}, engine {}",
                remote.route.host(),
                remote.pin.ca.shown(),
                remote.pin.engine
            ),
        }
    }

    /// The route, as it is kept.
    #[must_use]
    pub fn spelled(&self) -> String {
        match self {
            RemoteEngine::Ssh(remote) => remote.route.spelled(),
            RemoteEngine::Tls(remote) => remote.route.spelled(),
        }
    }

    /// The machine, as the person named it.
    #[must_use]
    pub fn host(&self) -> &str {
        match self {
            RemoteEngine::Ssh(remote) => remote.route.host(),
            RemoteEngine::Tls(remote) => remote.route.host(),
        }
    }
}

/// The kind of a pool on another machine, in its row (#6266).
pub const REMOTE_DOCKER: &str = "remote-docker";

/// **What one hour of a pool's runner costs, as the pool declares it** (#3491, the person's
/// ruling of 2026-10-28): `pricePerHour {amount, currency}`. The amount is kept as the decimal
/// it was written as, never as a binary float, and the currency is its ISO 4217 code; money is
/// shown in it and never converted.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Price {
    amount: String,
    currency: String,
}

impl Price {
    /// A price of `amount` (digits, then at most six after a point, with no leading zero but
    /// for `0` itself) in `currency` (three upper-case letters).
    pub fn new(amount: &str, currency: &str) -> Result<Price, Refused> {
        let digits = |text: &str| !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
        let (whole, part) = match amount.split_once('.') {
            Some((whole, part)) => (whole, Some(part)),
            None => (amount, None),
        };
        let whole_ok =
            digits(whole) && whole.len() <= 9 && (whole == "0" || !whole.starts_with('0'));
        let part_ok = part.is_none_or(|part| digits(part) && part.len() <= 6);
        if !whole_ok || !part_ok {
            return Err(Refused::Other(format!(
                "\"{amount}\" is not a price per hour: write it as a decimal in a string, such as \
                 \"0.12\", with at most six digits after the point"
            )));
        }
        if currency.len() != 3 || !currency.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(Refused::Other(format!(
                "\"{currency}\" is not a currency: write its ISO 4217 code, such as \"EUR\""
            )));
        }
        Ok(Price {
            amount: amount.to_owned(),
            currency: currency.to_owned(),
        })
    }

    /// The amount, exactly as it was declared.
    pub fn amount(&self) -> &str {
        &self.amount
    }

    pub fn currency(&self) -> &str {
        &self.currency
    }
}

impl Pool {
    /// A pool called `name` (a runner's name: lower-case letters, digits and dashes, at most
    /// 40), of `image`, held to `set` over purlis's defaults, which together are limits a
    /// runner can start a chat within.
    pub fn new(name: &str, image: Image, mut set: Set) -> Result<Pool, Refused> {
        usable_pool_name(name).map_err(Refused::Other)?;
        let default = Limits::default();
        let limits = Limits::new(
            set.millicpus.unwrap_or(default.millicpus()),
            set.memory_mib.unwrap_or(default.memory_mib()),
            set.processes.unwrap_or(default.pids()),
            set.tmp_mib.unwrap_or(default.tmp_mib()),
        )
        .map_err(|why| Refused::Other(why.0))?;
        LinkFrames::new(
            set.frames.unwrap_or(LinkFrames::DEFAULT.frames),
            set.width.unwrap_or(LinkFrames::DEFAULT.width),
        )
        .map_err(Refused::Other)?;
        if let Some(after) = set.suspend_after {
            crate::dockerpool::suspend_after(after).map_err(|why| Refused::Other(why.0))?;
        }
        // A day is the default, so it is left out of the file as an unset one is.
        set.suspend_after = set
            .suspend_after
            .filter(|after| *after != crate::dockerpool::SUSPEND_AFTER);
        Ok(Pool {
            name: name.to_owned(),
            image,
            set,
            limits,
            price: None,
            profiles: None,
            refused_limits: Vec::new(),
            remote: None,
            docker_context: None,
            owned: false,
            warm_on_open: true,
            image_kind: crate::runnerimage::Kind::Runner,
        })
    }

    /// **This pool, its engine on another machine** (`remote`, #6266), or this machine's (`None`).
    #[must_use]
    pub fn on(self, remote: Option<Remote>) -> Pool {
        self.on_engine(remote.map(RemoteEngine::Ssh))
    }

    /// **This pool, its engine on another machine by either route** (#6267), or this machine's.
    ///
    /// Its owned mark stays only where the pin is the one it was given for (#6271, ADR 0123 §3):
    /// a pin that changed clears it, and the person marks the machine again if they still mean it.
    #[must_use]
    pub fn on_engine(self, remote: Option<RemoteEngine>) -> Pool {
        let pinned = |remote: Option<&RemoteEngine>| remote.map(RemoteEngine::pin_json);
        let owned = self.owned
            && remote.is_some()
            && pinned(remote.as_ref()) == pinned(self.remote.as_ref());
        Pool {
            remote,
            owned,
            ..self
        }
    }

    /// **This pool, marked as the person's own as it is pinned now, or not** (#6271): what they
    /// answered on Connect as it is made. A pool on this machine's own engine takes no mark.
    #[must_use]
    pub fn marked(self, owned: bool) -> Pool {
        Pool {
            owned: owned && self.remote.is_some(),
            ..self
        }
    }

    /// **Whether the person marked its machine as their own, as it is pinned now** (#6271, ADR
    /// 0123 §5): never for a pool on this machine's own engine, which needs no mark.
    pub fn owned(&self) -> bool {
        self.owned && self.remote.is_some()
    }

    /// **Whether a workspace that uses it opening warms it** (#7866, #7186 Q5): its forward opened
    /// and its engine's pin checked, so the first start skips both. Only a pool reached over SSH,
    /// which has a forward, and on unless the person turned it off.
    pub fn warms_on_open(&self) -> bool {
        self.warm_on_open && self.over_ssh()
    }

    /// **Whether its engine is on another machine reached over SSH** (#6266), which has a forward.
    pub fn over_ssh(&self) -> bool {
        matches!(self.remote, Some(RemoteEngine::Ssh(_)))
    }

    /// **This pool, warming on open or not** (#7866): what the person set in its settings.
    #[must_use]
    pub fn warming_on_open(self, on: bool) -> Pool {
        Pool {
            warm_on_open: on,
            ..self
        }
    }

    /// **This pool, its route read from the Docker context `name`** (#6268), or from none.
    #[must_use]
    pub fn from_docker_context(self, name: Option<String>) -> Pool {
        Pool {
            docker_context: name,
            ..self
        }
    }

    /// **The Docker context its route was read from**, where it was read from one (#6268).
    pub fn docker_context(&self) -> Option<&str> {
        self.docker_context.as_deref()
    }

    /// **Its SSH route and pin, where it is on another machine reached over SSH** (#6266). A pool
    /// reached over Docker's TLS API has none: [`Pool::remote_engine`] says where either is, and
    /// [`Pool::on_another_machine`] whether it is elsewhere at all.
    pub fn remote(&self) -> Option<&Remote> {
        match &self.remote {
            Some(RemoteEngine::Ssh(remote)) => Some(remote),
            _ => None,
        }
    }

    /// **Where its engine is, where it is on another machine**, by either route (#6267).
    pub fn remote_engine(&self) -> Option<&RemoteEngine> {
        self.remote.as_ref()
    }

    /// **Whether its engine is on another machine**, by either route: what every gate a local
    /// engine passes asks (#6266, #6267).
    pub fn on_another_machine(&self) -> bool {
        self.remote.is_some()
    }

    /// **How its runner's browsers are watched over the link** (#3297): what the person set,
    /// and spec #2041's defaults for the rest. Given with each browser's start on its runner.
    pub fn link_frames(&self) -> LinkFrames {
        LinkFrames {
            frames: self.set.frames.unwrap_or(LinkFrames::DEFAULT.frames),
            width: self.set.width.unwrap_or(LinkFrames::DEFAULT.width),
        }
    }

    /// This pool, declaring `price` per hour of its runner, or none (#3491).
    pub fn priced(self, price: Option<Price>) -> Pool {
        Pool { price, ..self }
    }

    /// The price per hour it declares, if any (#3491): only then is money shown for it.
    pub fn price(&self) -> Option<&Price> {
        self.price.as_ref()
    }

    /// This pool, keeping the profiles `profiles` on its runner, or, `None`, the default
    /// (#4047).
    pub fn keeping_profiles(self, profiles: Option<Vec<String>>) -> Pool {
        Pool { profiles, ..self }
    }

    /// The profiles chosen for it (#4047), if any were: `None` keeps the default.
    pub fn profiles(&self) -> Option<&[String]> {
        self.profiles.as_deref()
    }

    /// **The profiles its runner keeps** (#4047): the ones chosen for it, or, where none were,
    /// `default`, the profile a new chat in the open project gets, if there is one.
    pub fn profiles_kept(&self, default: Option<&str>) -> Vec<String> {
        kept_of(self.profiles.as_deref(), default)
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn image(&self) -> &Image {
        &self.image
    }

    /// **Which of purlis's two images it uses** (#9610): the runner image, unless it was made, or
    /// changed, to build code.
    pub fn image_kind(&self) -> crate::runnerimage::Kind {
        self.image_kind
    }

    /// **This pool, of the image of `kind`** (#9610): what Pool setup made it as, or the person
    /// changed it to.
    #[must_use]
    pub fn of_kind(self, kind: crate::runnerimage::Kind) -> Pool {
        Pool {
            image_kind: kind,
            ..self
        }
    }

    /// The limits the person set, each `None` where the default holds.
    pub fn set(&self) -> Set {
        self.set
    }

    /// The limits its runner is held to: what the person set, and the defaults for the rest.
    pub fn limits(&self) -> Limits {
        self.limits
    }

    /// How long its runner is left without a link from this desktop before it suspends
    /// itself: what the person set, or a day.
    pub fn suspend_after(&self) -> std::time::Duration {
        self.set
            .suspend_after
            .unwrap_or(crate::dockerpool::SUSPEND_AFTER)
    }

    /// **What defines this pool, as a digest** (#2050): SHA-256, in hex, of its row as this file
    /// keeps it (its name, kind, image, the limits the person set and its `suspendAfter`), so any
    /// change to how it is defined changes it. Its price is not how it is defined, and is left
    /// out (#3491), and so are the profiles it keeps (#4047).
    pub fn definition_digest(&self) -> String {
        use sha2::Digest as _;
        let mut row = pool_to_row(self);
        if let Some(fields) = row.as_object_mut() {
            fields.remove("pricePerHour");
            fields.remove("profiles");
            // Where its route was read from decides nothing it runs on (#6268).
            fields.remove("dockerContext");
            // The person's mark is not how the pool is defined (#6271): taking it back forgets
            // the pool's opt-ins on its own.
            fields.remove("owned");
            // These apply from the next attempt, so a change makes nothing again (Q13).
            for limit in crate::poollimits::all() {
                if limit.takes_effect == crate::poollimits::TakesEffect::NextAttempt {
                    fields.remove(limit.key);
                }
            }
        }
        let row = row.to_string();
        crate::runnerlink::hex_of(&sha2::Sha256::digest(row.as_bytes()))
    }

    /// This pool, holding `set` from now on: the checks of a new one, and all else as it was.
    fn with_set(&self, set: Set) -> Result<Pool, Refused> {
        Ok(Pool {
            price: self.price.clone(),
            profiles: self.profiles.clone(),
            refused_limits: self.refused_limits.clone(),
            remote: self.remote.clone(),
            docker_context: self.docker_context.clone(),
            owned: self.owned,
            warm_on_open: self.warm_on_open,
            image_kind: self.image_kind,
            ..Pool::new(&self.name, self.image.clone(), set)?
        })
    }

    /// What the person set of the limits shaping its runner (Q13), as the list of limits holds
    /// them, over `chosen`.
    fn with_shape_in(&self, chosen: crate::poollimits::Chosen) -> crate::poollimits::Chosen {
        use crate::poollimits::LimitId;
        chosen
            .with(LimitId::Cpus, self.set.millicpus.map(u64::from))
            .with(LimitId::Memory, self.set.memory_mib)
            .with(LimitId::Processes, self.set.processes.map(u64::from))
            .with(LimitId::Tmp, self.set.tmp_mib)
            .with(
                LimitId::SuspendAfter,
                self.set
                    .suspend_after
                    .map(|after| after.as_secs().div_ceil(60)),
            )
    }

    /// This pool, its runner image `image` from now on (#2749).
    fn moved_to(&self, image: Image) -> Pool {
        Pool {
            image,
            ..self.clone()
        }
    }
}

/// Whether `name` can name a pool: as a runner is named, since a pool's runner takes its name.
pub fn usable_pool_name(name: &str) -> Result<(), String> {
    let plain = |b: u8| b.is_ascii_lowercase() || b.is_ascii_digit();
    let named = !name.is_empty()
        && name.len() <= MOST_NAME
        && name.bytes().all(|b| plain(b) || b == b'-')
        && name.bytes().next().is_some_and(plain)
        && name.bytes().last().is_some_and(plain);
    if named {
        Ok(())
    } else {
        Err(format!(
            "\"{name}\" cannot name a pool: use lower-case letters, digits and dashes, at most \
             {MOST_NAME}, starting and ending with a letter or digit"
        ))
    }
}

/// The longest pool name: a runner's longest.
const MOST_NAME: usize = 40;

/// One runner this desktop pinned: where it is, and who it is on a link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Kept {
    /// The runner's container as it was made, which every check and link holds it to.
    pub made: Made,
    /// The runner's own device id and public link key, as its pairing answered them.
    pub pinned: Pinned,
    /// When it was paired, in seconds since the epoch.
    pub paired: u64,
    /// The pool it is a runner of, where that is not the pool of its name (#2749): one made
    /// beside the pool's runner after an update.
    pub of: Option<String>,
    /// It was replaced by a runner of the desktop's version (#2749): it starts no new chat,
    /// and is removed once its last chat has ended.
    pub draining: bool,
    /// Its sign-ins were carried to its pool's runner (#4146): it is not carried from again.
    pub carried: bool,
    /// Docker failed its carry (#4298): the next look tries once more, then it is `carried`.
    pub carry_failed: bool,
    /// It answered that this desktop is out of its peers (#4146): it cannot be linked to, so it
    /// is not asked how many chats it has, nor unpaired again.
    pub unpaired: bool,
    /// The profiles signed out of its pool while it drains (#4145), or being signed out in a
    /// terminal: their sign-ins here are never carried, even where the sign-out could not reach
    /// it.
    pub signed_out: Vec<String>,
    /// **The profiles to sign in again on it** (#10174): signed in on the runner it replaced, whose
    /// sign-ins stay there until it drains. Names alone. One goes as it is signed in or out here,
    /// and all go once a drain carries the sign-ins here.
    pub sign_in_again: Vec<String>,
    /// When its container last stopped as its drain began, in seconds since the epoch, `0` where
    /// it never had: any other stop Docker says since is one its drain did not expect, so it
    /// is held ([`crate::pools::drain_look`]). `None` where this was not read, a row from before
    /// it among them, which says nothing of when it stopped.
    pub last_stop: Option<u64>,
    /// **It is held** ([`crate::pools::DrainLook::Held`], [`crate::pools::held_for_its_conversations`]):
    /// it stays with its home until the person brings its chats' conversations back or discards
    /// them, whatever it answers, and running again changes nothing.
    pub held: bool,
    /// The engine that made it, as `docker info` prints its id (#4166): only that engine's word
    /// says it was removed. `None` for a runner kept before this, or an engine that prints none.
    pub engine: Option<String>,
    /// Its home volume's `CreatedAt`, as Docker printed it when it was made (#4167): only a home
    /// that still prints this is its own, and gives sign-ins to a runner made again.
    pub home_created: Option<String>,
}

impl Kept {
    pub fn name(&self) -> &str {
        self.made.runner.name()
    }

    /// The pool it is a runner of: the one [`Kept::of`] names, or the pool of its name.
    pub fn pool(&self) -> &str {
        self.of.as_deref().unwrap_or(self.name())
    }

    /// **The name a link to this runner reports** (`relay_to`'s answer, #4071, #8734):
    /// `<pool>/<runner>` with the link key it was pinned with, as a cluster's runner reports
    /// ([`ClusterKept::reached`]): a link is bound to the key it was proved with.
    pub fn reached(&self) -> String {
        reached_name(self.pool(), self.name(), &self.pinned)
    }
}

/// `<pool>/<runner>@<key>`: what a link to a runner reports, with the key it was pinned with
/// ([`Kept::reached`], [`ClusterKept::reached`]).
pub(crate) fn reached_name(pool: &str, runner: &str, pinned: &Pinned) -> String {
    format!(
        "{pool}/{runner}@{key}",
        key = crate::runnerlink::hex_of(pinned.key.as_bytes())
    )
}

/// What the file holds: the pools, then the runners, each in the order they were kept.
#[derive(Debug, Default)]
struct Held {
    pools: Vec<Pool>,
    runners: Vec<Kept>,
    /// The cluster pools, after the Docker pools in the file (#3292).
    clusters: Vec<ClusterPool>,
    /// The cluster pools' runners, after the Docker runners in the file.
    cluster_runners: Vec<ClusterKept>,
    /// Each chat's own fresh runner of a cluster pool (#3709): never the pool's own runner, so
    /// nothing that asks for a pool's runner finds one.
    fresh_runners: Vec<ClusterKept>,
    /// The native SSH hosts, after the cluster pools in the file (#10266).
    hosts: Vec<HostPool>,
    /// The native SSH hosts' runners, after the cluster pools'.
    host_runners: Vec<HostKept>,
    /// Their older runners, each until its chats end (#10269), last in the file: never a pool's
    /// own runner, so nothing that asks for one finds one of these.
    draining_hosts: Vec<HostKept>,
}

impl Held {
    /// Whether a pool or runner of either kind is kept as `name`.
    fn names(&self, name: &str) -> bool {
        self.pools.iter().any(|kept| kept.name() == name)
            || self.runners.iter().any(|kept| kept.name() == name)
            || self.clusters.iter().any(|kept| kept.name() == name)
            || self.cluster_runners.iter().any(|kept| kept.name == name)
            || self.hosts.iter().any(|kept| kept.name() == name)
            || self
                .host_runners
                .iter()
                .chain(&self.draining_hosts)
                .any(|kept| kept.name == name || kept.runner_name() == name)
    }

    /// Every runner's pin, of either kind.
    fn pins(&self) -> impl Iterator<Item = (&str, &Pinned)> {
        self.runners
            .iter()
            .map(|kept| (kept.name(), &kept.pinned))
            .chain(
                self.cluster_runners
                    .iter()
                    .chain(&self.fresh_runners)
                    .map(|kept| (kept.name.as_str(), &kept.pinned)),
            )
            .chain(
                self.host_runners
                    .iter()
                    .map(|kept| (kept.name.as_str(), &kept.pinned)),
            )
    }
}

/// The file under `config_root`, or none where there is no file; refused where it cannot be
/// read safely or is not as this module writes it.
fn load(config_root: &Path) -> Result<Held, Refused> {
    let path = crate::machine::dir(config_root).join(RUNNERS_FILE);
    let text = match purlis_same_user::read_private_file(&path) {
        Ok(text) => text,
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => return Ok(Held::default()),
        Err(why) => {
            return Err(Refused::Other(format!(
                "the runners this machine keeps could not be read safely ({}): {why}",
                path.display()
            )));
        }
    };
    let unreadable = || {
        Refused::Other(format!(
            "{} is not as purlis writes it, so no pool or runner of it is used",
            path.display()
        ))
    };
    let value: serde_json::Value = serde_json::from_str(&text).map_err(|_| unreadable())?;
    let fields = value.as_object().ok_or_else(unreadable)?;
    if fields.get("version").and_then(serde_json::Value::as_u64) != Some(1)
        || fields
            .keys()
            .any(|key| !matches!(key.as_str(), "version" | "pools" | "runners"))
    {
        return Err(unreadable());
    }
    let rows = |key: &str| -> Result<&[serde_json::Value], Refused> {
        match fields.get(key) {
            None if key == "pools" => Ok(&[]),
            found => found
                .and_then(serde_json::Value::as_array)
                .map(Vec::as_slice)
                .ok_or_else(unreadable),
        }
    };
    let of_kind = |row: &serde_json::Value, key: &str, kind: &str| {
        row.get(key).and_then(serde_json::Value::as_str) == Some(kind)
    };
    let kind = |row: &serde_json::Value, key: &str| of_kind(row, key, CLUSTER);
    let (host_runners, runners): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) =
        rows("runners")?
            .iter()
            .partition(|row| of_kind(row, "pool", SSH_HOST));
    let (hosts, pools): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) = rows("pools")?
        .iter()
        .partition(|row| of_kind(row, "kind", SSH_HOST));
    let (mut taking_chats, mut draining_hosts) = (Vec::new(), Vec::new());
    for row in host_runners {
        let kept = sshhost::runner_from_row(row).ok_or_else(unreadable)?;
        if sshhost::row_drains(row).ok_or_else(unreadable)? {
            draining_hosts.push(kept);
        } else {
            taking_chats.push(kept);
        }
    }
    let host_runners = taking_chats;
    let hosts = hosts
        .into_iter()
        .map(|row| sshhost::pool_from_row(row).ok_or_else(unreadable))
        .collect::<Result<Vec<_>, _>>()?;
    let (cluster_runners, runners): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) =
        runners.into_iter().partition(|row| kind(row, "pool"));
    let (fresh_runners, cluster_runners): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) =
        cluster_runners
            .into_iter()
            .partition(|row| row.get("chat").is_some());
    let (clusters, pools): (Vec<&serde_json::Value>, Vec<&serde_json::Value>) =
        pools.into_iter().partition(|row| kind(row, "kind"));
    let runner_rows = runners;
    let mut runners = runner_rows
        .iter()
        .map(|row| from_row(row).ok_or_else(unreadable))
        .collect::<Result<Vec<_>, _>>()?;
    let cluster_runners = cluster_runners
        .into_iter()
        .map(|row| cluster_runner_from_row(row).ok_or_else(unreadable))
        .collect::<Result<Vec<_>, _>>()?;
    let fresh_runners = fresh_runners
        .into_iter()
        .map(|row| cluster_runner_from_row(row).ok_or_else(unreadable))
        .collect::<Result<Vec<_>, _>>()?;
    let clusters = clusters
        .into_iter()
        .map(|row| cluster_pool_from_row(row).ok_or_else(unreadable))
        .collect::<Result<Vec<_>, _>>()?;
    let pools = pools
        .into_iter()
        .map(|row| {
            pool_from_row(row).map_err(|why| match why {
                // Said, so the person who typed it knows which value to put right (#3491).
                Some(why) => Refused::Other(format!(
                    "{} is not as purlis writes it, so no pool or runner of it is used: {why}",
                    path.display()
                )),
                None => unreadable(),
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    let mut pools = pools;
    let cold = not_warmed(config_root);
    for pool in &mut pools {
        pool.warm_on_open = cold
            .as_ref()
            .is_some_and(|cold| !cold.contains(pool.name()));
    }
    as_made(&mut runners, &runner_rows, &pools).ok_or_else(unreadable)?;
    let mut names: Vec<&str> = pools
        .iter()
        .map(Pool::name)
        .chain(clusters.iter().map(ClusterPool::name))
        .chain(hosts.iter().map(HostPool::name))
        .collect();
    names.sort_unstable();
    if names.windows(2).any(|two| two[0] == two[1]) {
        return Err(unreadable());
    }
    // A cluster runner is kept only as the runner of its pool, under the pool's name.
    if cluster_runners
        .iter()
        .chain(&fresh_runners)
        .any(|kept| !clusters.iter().any(|pool| pool.name() == kept.name))
    {
        return Err(unreadable());
    }
    // Each older runner of a native host is of a pool kept here, and is one version (#10269).
    let mut versions: Vec<String> = host_runners
        .iter()
        .chain(&draining_hosts)
        .map(HostKept::runner_name)
        .collect();
    versions.sort_unstable();
    if versions.windows(2).any(|two| two[0] == two[1])
        || draining_hosts
            .iter()
            .any(|kept| !hosts.iter().any(|pool| pool.name() == kept.name))
    {
        return Err(unreadable());
    }
    // A native host has one runner its new chats start on, under its pool's name.
    let mut of_hosts: Vec<&str> = host_runners.iter().map(|kept| kept.name.as_str()).collect();
    of_hosts.sort_unstable();
    if of_hosts.windows(2).any(|two| two[0] == two[1])
        || of_hosts
            .iter()
            .any(|name| !hosts.iter().any(|pool| pool.name() == *name))
    {
        return Err(unreadable());
    }
    // A chat has one fresh runner.
    let mut chats: Vec<_> = fresh_runners.iter().map(|kept| &kept.chat).collect();
    chats.sort_unstable();
    if chats.windows(2).any(|two| two[0] == two[1]) {
        return Err(unreadable());
    }
    Ok(Held {
        pools,
        runners,
        clusters,
        cluster_runners,
        fresh_runners,
        hosts,
        host_runners,
        draining_hosts,
    })
}

/// The runners kept under `config_root`, in the order they were kept: none where there is no
/// file; refused where it cannot be read safely or is not as [`keep`] writes it.
pub fn read(config_root: &Path) -> Result<Vec<Kept>, Refused> {
    Ok(load(config_root)?.runners)
}

/// **Where a runner this machine paired is now, as the gone-runner rules read it** (#8473).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Whereabouts {
    /// `runners.json` keeps it.
    Kept,
    /// It is kept no more, and is left behind on the Docker engine that made it
    /// ([`left`], #2587): a pool made again on the engine trusted now (#6270), or a removal
    /// that found Docker answering as another engine. Its home, with its chats' conversations,
    /// is still there, though purlis never links to it again.
    LeftBehind {
        /// Its home volume, where its chats' conversations are, on that engine.
        home: String,
        /// Its container's id, which no runner made later has, whatever its name (#8581).
        container: String,
    },
    /// It is in neither list: gone for good, its home with it (#4168, #4350).
    Gone,
}

/// **The runners this machine keeps and those it left behind**, read once, so each runner a
/// gone-runner rule asks about is judged by one reading ([`Self::of`]).
#[derive(Debug, Clone, Default)]
pub struct Roster {
    kept: std::collections::BTreeSet<String>,
    /// Each runner left behind, by name, with its home volume and its container's id.
    left: std::collections::BTreeMap<String, (String, String)>,
}

impl Roster {
    /// The roster under `config_root`. None where it says nothing: `runners.json` can't be read
    /// or keeps no runner, or `runners-left.json` can't be read, which may hold any runner
    /// `runners.json` no longer lists.
    pub fn read(config_root: &Path) -> Option<Roster> {
        let kept: std::collections::BTreeSet<String> = read(config_root)
            .ok()?
            .iter()
            .map(|kept| kept.name().to_owned())
            .collect();
        if kept.is_empty() {
            return None;
        }
        let left = left::read(config_root)
            .ok()?
            .iter()
            .map(Roster::row)
            .collect();
        Some(Roster { kept, left })
    }

    /// **The roster after a removal** (#8473): every runner of the removed pool is kept no more,
    /// so each is gone, unless the removal left it behind on another engine, as one does where
    /// Docker answered as another engine (#2587). A list left behind that can't be read leaves
    /// each gone, as before it was read.
    pub fn after_a_removal(config_root: &Path) -> Roster {
        let left = left::read(config_root)
            .unwrap_or_default()
            .iter()
            .map(Roster::row)
            .collect();
        Roster {
            kept: std::collections::BTreeSet::new(),
            left,
        }
    }

    /// One runner left behind as the roster keeps it: by name, its home and its container.
    fn row(left: &left::Left) -> (String, (String, String)) {
        (
            left.name().to_owned(),
            (left.volume(), left.container().to_owned()),
        )
    }

    /// Where the runner `name` is.
    pub fn of(&self, name: &str) -> Whereabouts {
        if self.kept.contains(name) {
            Whereabouts::Kept
        } else if let Some((home, container)) = self.left.get(name) {
            Whereabouts::LeftBehind {
                home: home.clone(),
                container: container.clone(),
            }
        } else {
            Whereabouts::Gone
        }
    }
}

/// **The name a new runner of `pool` is made under** (#8473): `wanted`, unless a runner left
/// behind on another engine ([`left`]) has that name, when it is one `draw` draws for the pool
/// ([`crate::dockerpool::remade_name`]). One name is one runner across `runners.json` and
/// `runners-left.json`, so [`Roster::of`] never reads one runner for another. Where the runners
/// left behind can't be read, a drawn name is used, as nothing says `wanted` is free. A name
/// `purlis pool left-behind --remove` forgot is free again, though a chat's mark may still name
/// its home: the mark names its container too, which no new runner has, and is judged by it
/// ([`left::holds_home`], #8581).
pub fn name_for_a_new_runner(
    config_root: &Path,
    pool: &str,
    wanted: &str,
    draw: &Draw<'_>,
) -> Result<String, Refused> {
    match left::read(config_root) {
        Ok(left) if !left.iter().any(|one| one.name() == wanted) => Ok(wanted.to_owned()),
        _ => draw(pool).map_err(|why| Refused::Other(why.0)),
    }
}

/// What draws a name for a runner of a pool ([`crate::dockerpool::remade_name`]).
pub type Draw<'a> = dyn Fn(&str) -> Result<String, crate::dockerpool::Refused> + 'a;

/// The pools added under `config_root`, in the order they were added (#2679).
pub fn pools(config_root: &Path) -> Result<Vec<Pool>, Refused> {
    Ok(load(config_root)?.pools)
}

/// The runner kept as `name`, if one is.
pub fn named(config_root: &Path, name: &str) -> Result<Option<Kept>, Refused> {
    Ok(read(config_root)?
        .into_iter()
        .find(|kept| kept.name() == name))
}

/// **The runner a workspace whose chats run on `pool` starts them on** (#2679): the pool's own
/// runner, only where both the pool and a runner of its name are kept here, so no name a
/// workspace holds reaches a runner this machine did not pair and keep.
pub fn runner_for(config_root: &Path, pool: &str) -> Result<Kept, Refused> {
    let held = load(config_root)?;
    if !held.pools.iter().any(|kept| kept.name() == pool) {
        return Err(Refused::Other(format!(
            "pool {pool} is not on this machine, so nothing was started"
        )));
    }
    let image = held
        .pools
        .iter()
        .find(|kept| kept.name() == pool)
        .map(|kept| kept.image().clone());
    // A draining runner starts no new chat (#2749).
    held.runners
        .into_iter()
        .find(|kept| {
            kept.pool() == pool
                && !kept.draining
                && Some(kept.made.runner.image()) == image.as_ref()
        })
        .ok_or_else(|| {
            Refused::Other(format!(
                "pool {pool} has no runner of its image, so nothing was started; remove the \
                 pool and add it again"
            ))
        })
}

/// **This desktop's label on the runner containers it makes** (#2869,
/// [`crate::dockerpool::DESKTOP_LABEL`]): the first 16 hex digits of a SHA-256 of the config
/// home's path, so two config homes on one Docker daemon never take each other's runners for
/// their own leftovers.
pub fn desktop_label(config_root: &Path) -> String {
    use sha2::Digest;
    sha2::Sha256::digest(config_root.as_os_str().as_encoded_bytes())
        .iter()
        .take(8)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// **The runner a link that names `name` reaches** (#2865), and whether it is draining: a pool's
/// name reaches its runner as [`runner_for`] says, where new chats start; `<pool>/<runner>`
/// reaches that pool's runner of that name only while it is kept draining, so its chats can be
/// answered, watched and ended until the last one has. Any other name reaches nothing.
pub fn reachable(config_root: &Path, name: &str) -> Result<(Kept, bool), Refused> {
    let Some((pool, runner)) = name.split_once('/') else {
        return runner_for(config_root, name).map(|kept| (kept, false));
    };
    read(config_root)?
        .into_iter()
        .find(|kept| kept.draining && kept.pool() == pool && kept.name() == runner)
        .map(|kept| (kept, true))
        .ok_or_else(|| {
            Refused::Other(format!(
                "pool {pool} has no runner {runner} draining on this machine, so nothing was \
                 reached"
            ))
        })
}

/// **Whether this desktop is paired with pool `pool`'s runner** (#8288, #8734): a cluster pool's
/// runner kept here, or a Docker pool's that has not answered that this desktop is out of its
/// peers. Only then does a chat on the pool use the person's forge sign-in, through this desktop's
/// route; otherwise it keeps the runner's token connection. Read from the same rows the app finds
/// the pool's runner by (`forgeroute::pairings::pool_runner_of`). A store that cannot be read
/// pairs none.
#[must_use]
pub fn pool_runner_paired(config_root: &Path, pool: &str) -> bool {
    if let Ok(Some(_)) = cluster_runner_for(config_root, pool) {
        return true;
    }
    if let Ok(Some(_)) = host_runner_for(config_root, pool) {
        return true;
    }
    runner_for(config_root, pool).is_ok_and(|kept| !kept.unpaired)
}

/// The lock every change of the file is made under, held for as long as this is: what
/// [`crate::pools`] holds across adding or removing a pool, so another add or removal of it
/// waits for this one.
pub struct Locked(#[expect(dead_code, reason = "held for its drop")] crate::machine::Lock);

/// Takes [`Locked`].
pub fn lock(config_root: &Path) -> Locked {
    Locked(crate::machine::Lock::named(config_root, RUNNERS_LOCK))
}

/// **Records `pool`, once** (#2679): refused where a pool or a runner of its name is kept
/// already, and what is kept stays.
pub fn record_pool(config_root: &Path, pool: &Pool) -> Result<(), Refused> {
    record_pool_locked(config_root, pool, &lock(config_root))
}

/// [`record_pool`], under `_locked`.
pub fn record_pool_locked(
    config_root: &Path,
    pool: &Pool,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let name = pool.name();
    if held.names(name) {
        return Err(Refused::Other(format!(
            "a pool or a runner named {name} is on this machine already; name the pool \
             otherwise"
        )));
    }
    // An entry its name has already is forgotten, so the pool starts from defaults whatever left
    // it (#9342, D3); one that stays is never a reason to stop the add.
    if let Err(why) = crate::poolcode::forget_locked(config_root, name, _locked) {
        tracing::warn!("purlis: an earlier pool {name}'s code settings are kept: {why}");
    }
    held.pools.push(pool.clone());
    write(config_root, &held)
}

/// **Keeps the pool `name` as it is** (#6268, ADR 0123 §7): it stays on its route, and forgets
/// the Docker context it was read from, so doctor stops comparing them. Refused where no such
/// pool is kept.
pub fn forget_docker_context(config_root: &Path, name: &str) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(pool) = held.pools.iter_mut().find(|pool| pool.name() == name) else {
        return Err(Refused::Other(format!(
            "no Docker pool named {} is on this machine",
            crate::shown::short(name)
        )));
    };
    if pool.docker_context.take().is_none() {
        return Ok(());
    }
    write(config_root, &held)
}

/// **Keeps `remote`'s pin for pool `name`, on another machine** (#6270, ADR 0123 §3): what the
/// person confirmed at Check and trust again, and only it. Refused, with nothing changed, where no
/// such pool is kept, where it is on this machine, or where `remote` names another route or other
/// files than the pool's: trusting again changes what the machine is trusted as, never which
/// machine it is.
///
/// A login opt-in is bound to the pool's definition, its pin among it (`poollogins::Bound`), so
/// each is asked again after this.
pub fn pin_again(config_root: &Path, name: &str, remote: &RemoteEngine) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.pools.iter().position(|pool| pool.name() == name) else {
        return Err(Refused::Other(format!(
            "no pool named {name} is on this machine"
        )));
    };
    let same = match (held.pools[at].remote_engine(), remote) {
        (Some(RemoteEngine::Ssh(was)), RemoteEngine::Ssh(now)) => was.route == now.route,
        (Some(RemoteEngine::Tls(was)), RemoteEngine::Tls(now)) => {
            was.route == now.route && was.files == now.files
        }
        _ => false,
    };
    if !same {
        return Err(Refused::Other(format!(
            "pool {name} is not reached at that machine, so nothing of it was trusted again"
        )));
    }
    held.pools[at] = held.pools[at].clone().on_engine(Some(remote.clone()));
    write(config_root, &held)
}

/// **Has pool `name`, on another machine, reached at `remote` from now on** (#10265): another
/// address, another key file or other TLS files, with the pin the person confirmed there. A route
/// that is still the pool's keeps the Docker context it was read from; another one came from none.
/// Its owned mark stays only with the pin it was given for ([`Pool::on_engine`]). Refused, with
/// nothing changed, where no such pool is kept, or where it is on this machine: a pool there has
/// no connection to change.
///
/// Its runner is not moved: where `remote` is another engine, the pool's link says its runner is
/// not there, and Make the runner again makes one.
///
/// `was` is how the pool was reached as the person's change began: refused where it is reached
/// another way since, such as one removed and added again by its name meanwhile.
pub fn reach_at(
    config_root: &Path,
    name: &str,
    was: &RemoteEngine,
    remote: &RemoteEngine,
) -> Result<(), Refused> {
    changing_pool(config_root, name, |pool| {
        let route = |engine: &RemoteEngine| match engine {
            RemoteEngine::Ssh(remote) => remote.route.spelled(),
            RemoteEngine::Tls(remote) => remote.route.spelled(),
        };
        let Some(now) = pool.remote_engine() else {
            return Err(Refused::Other(format!(
                "pool {name} runs on this machine's Docker, so it has no connection to change"
            )));
        };
        if now != was {
            return Err(Refused::Other(format!(
                "pool {name}'s connection changed while purlis checked the machine, so this one \
                 was not kept"
            )));
        }
        let context = (route(was) == route(remote))
            .then(|| pool.docker_context.clone())
            .flatten();
        Ok(pool
            .clone()
            .on_engine(Some(remote.clone()))
            .from_docker_context(context))
    })
}

/// **Has the pool `name` keep the profiles `profiles` on its runner** (#4047), a Docker pool or
/// a cluster pool (#3819), or, `None`, the default: refused where no such pool is kept, and what
/// is kept stays.
pub fn set_pool_profiles(
    config_root: &Path,
    name: &str,
    profiles: Option<Vec<String>>,
) -> Result<(), Refused> {
    change_pool_profiles(config_root, name, |_| profiles)
}

/// **Has the Docker pool `name`, where it names no profiles, name `profiles` from now on**
/// (#4060): read and written under the file's lock, so a pool that names its own meanwhile
/// keeps them as they are. Refused where no such pool is kept.
pub fn name_pool_profiles_where_none(
    config_root: &Path,
    name: &str,
    profiles: Vec<String>,
) -> Result<(), Refused> {
    change_pool_profiles(config_root, name, |chosen| {
        Some(chosen.map_or(profiles, <[String]>::to_vec))
    })
}

/// **Adds the profile `profile` to the pool `name`** (#4047, of either kind since #3819): a pool
/// that named none keeps `default`, the profile a new chat in the open project gets, beside it.
/// Kept once.
pub fn add_pool_profile(
    config_root: &Path,
    name: &str,
    profile: &str,
    default: Option<&str>,
) -> Result<(), Refused> {
    add_pool_profiles(config_root, name, &[profile.to_owned()], default)
}

/// **Adds the profiles `profiles` to the pool `name`** in one write (#4718), as
/// [`add_pool_profile`] adds one: all of them, or, where one is not a profile's name, none.
pub fn add_pool_profiles(
    config_root: &Path,
    name: &str,
    profiles: &[String],
    default: Option<&str>,
) -> Result<(), Refused> {
    if let Some(profile) = profiles.iter().find(|one| !crate::profiles::name_ok(one)) {
        return Err(Refused::Other(format!(
            "'{}' is not a profile's name, so pool {name} keeps it not",
            crate::shown::short(profile)
        )));
    }
    change_pool_profiles(config_root, name, |chosen| {
        let mut kept = kept_of(chosen, default);
        for profile in profiles {
            if !kept.iter().any(|one| one == profile) {
                kept.push(profile.clone());
            }
        }
        Some(kept)
    })
}

/// **Takes the profile `profile` off the pool `name`** (#4047, of either kind since #3819): a
/// pool that named none starts from `default`, so the last one taken off leaves it keeping none.
pub fn remove_pool_profile(
    config_root: &Path,
    name: &str,
    profile: &str,
    default: Option<&str>,
) -> Result<(), Refused> {
    change_pool_profiles(config_root, name, |chosen| {
        let mut kept = kept_of(chosen, default);
        kept.retain(|one| one != profile);
        Some(kept)
    })
}

/// The profiles `chosen` for a pool, or, where none were, `default` (#4047).
fn kept_of(chosen: Option<&[String]>, default: Option<&str>) -> Vec<String> {
    match chosen {
        Some(chosen) => chosen.to_vec(),
        None => default.map(str::to_owned).into_iter().collect(),
    }
}

/// **The profiles chosen for pool `name`**, a Docker pool or a cluster pool (#4047, #3819), if
/// any were: `None` keeps the default. Refused where no pool is called `name`.
pub fn profiles_of(config_root: &Path, name: &str) -> Result<Option<Vec<String>>, Refused> {
    let held = load(config_root)?;
    held.pools
        .iter()
        .find(|pool| pool.name() == name)
        .map(|pool| pool.profiles().map(<[String]>::to_vec))
        .or_else(|| {
            held.clusters
                .iter()
                .find(|pool| pool.name() == name)
                .map(|pool| pool.profiles().map(<[String]>::to_vec))
        })
        .or_else(|| {
            held.hosts
                .iter()
                .find(|pool| pool.name() == name)
                .map(|pool| pool.profiles().map(<[String]>::to_vec))
        })
        .ok_or_else(|| no_pool_keeps_profiles(name))
}

/// **The profiles pool `name`'s runner keeps**, of either kind (#4047, #3819): the ones chosen
/// for it, or, where none were, `default`. Refused where no pool is called `name`.
pub fn profiles_kept_of(
    config_root: &Path,
    name: &str,
    default: Option<&str>,
) -> Result<Vec<String>, Refused> {
    Ok(kept_of(profiles_of(config_root, name)?.as_deref(), default))
}

fn no_pool_keeps_profiles(name: &str) -> Refused {
    Refused::Other(format!(
        "there is no pool named {name} on this machine that keeps profiles"
    ))
}

/// Changes the profiles chosen for pool `name`, of either kind, to what `change` makes of the
/// ones chosen for it now, `None` where none were.
fn change_pool_profiles(
    config_root: &Path,
    name: &str,
    change: impl FnOnce(Option<&[String]>) -> Option<Vec<String>>,
) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    if let Some(at) = held.pools.iter().position(|pool| pool.name() == name) {
        let profiles = change(held.pools[at].profiles());
        held.pools[at] = held.pools[at].clone().keeping_profiles(profiles);
    } else if let Some(at) = held.clusters.iter().position(|pool| pool.name() == name) {
        let profiles = change(held.clusters[at].profiles());
        held.clusters[at].profiles = profiles;
    } else if let Some(at) = held.hosts.iter().position(|pool| pool.name() == name) {
        let profiles = change(held.hosts[at].profiles());
        held.hosts[at].profiles = profiles;
    } else {
        return Err(no_pool_keeps_profiles(name));
    }
    write(config_root, &held)
}

/// **The values chosen for pool `name`'s limits** (spec #4275), of any kind; none set where no
/// such pool is kept, so purlis's defaults hold.
pub fn chosen_limits_of(
    config_root: &Path,
    name: &str,
) -> Result<crate::poollimits::Chosen, Refused> {
    let held = load(config_root)?;
    Ok(limits_in(&held, name)
        .map(|limits| limits.chosen)
        .unwrap_or_default())
}

/// **A kept pool's limits, as its row holds them.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoolLimitsHeld {
    pub chosen: crate::poollimits::Chosen,
    /// Values in its row its limits can't be, each following purlis's default (#4381).
    pub refused: Vec<crate::poollimits::RefusedValue>,
    /// What the pool runs chats on, which decides the limits it has.
    pub kind: crate::poollimits::PoolKind,
}

fn limits_in(held: &Held, name: &str) -> Option<PoolLimitsHeld> {
    use crate::poollimits::PoolKind;
    let docker = held.pools.iter().find(|pool| pool.name() == name);
    let cluster = held.clusters.iter().find(|pool| pool.name() == name);
    docker
        .map(|pool| PoolLimitsHeld {
            chosen: pool
                .with_shape_in(pool.set.chosen)
                .on_a_runner_of(runner_memory_of(held, pool)),
            refused: pool.refused_limits.clone(),
            kind: PoolKind::Docker,
        })
        .or_else(|| {
            cluster.map(|pool| PoolLimitsHeld {
                chosen: *pool.chosen,
                refused: pool.refused_limits.clone(),
                kind: PoolKind::Cluster,
            })
        })
        .or_else(|| {
            let host = held.hosts.iter().find(|pool| pool.name() == name);
            host.map(|pool| PoolLimitsHeld {
                chosen: *pool.chosen,
                refused: pool.refused_limits.clone(),
                kind: PoolKind::Host,
            })
        })
}

/// **Pool `name`'s limits as its row holds them**, or why not; no such pool is refused.
pub fn limits_held_of(config_root: &Path, name: &str) -> Result<PoolLimitsHeld, Refused> {
    limits_in(&load(config_root)?, name).ok_or_else(|| no_such_pool(name))
}

/// **The memory a Docker pool's runner has**, in MiB (#4396): what its pool says, or less where
/// the runner new chats start on was made with less and waits to be replaced.
fn runner_memory_of(held: &Held, pool: &Pool) -> u64 {
    let says = pool.limits().memory_mib();
    held.runners
        .iter()
        .find(|kept| {
            kept.pool() == pool.name() && !kept.draining && kept.made.runner.image() == pool.image()
        })
        .map_or(says, |kept| {
            kept.made.runner.limits().memory_mib().min(says)
        })
}

fn no_such_pool(name: &str) -> Refused {
    Refused::Other(format!(
        "there is no pool named {} on this machine",
        crate::shown::short(name)
    ))
}

/// **Why pool `name`'s limit `id` can't be `value`**, or the limits it holds now: one check for
/// a save and for a chat's proposal of one, so what is offered is what would be saved.
fn limit_may_be(
    held: &Held,
    name: &str,
    id: crate::poollimits::LimitId,
    value: Option<u64>,
) -> Result<PoolLimitsHeld, Refused> {
    let limits = limits_in(held, name).ok_or_else(|| no_such_pool(name))?;
    if let Some(value) = value {
        limits.chosen.check(id, value).map_err(Refused::Other)?;
    }
    // A reset takes a value the file should never have held off the row (#4381): never one that
    // shapes a runner, which no row but a Docker pool's is read with.
    if (value.is_some() || id.limit().shapes_runner())
        && let Some(why) = id.limit().not_on(limits.kind, name)
    {
        return Err(Refused::Other(why));
    }
    // A runner's own shape is checked with the pool's other values, as a new pool's are.
    if id.limit().shapes_runner()
        && let Some(pool) = held.pools.iter().find(|pool| pool.name() == name)
    {
        pool.with_set(set_shaping(pool.set, id, value)?)?;
    }
    Ok(limits)
}

/// [`limit_may_be`] as the file stands: what a chat's proposal is judged by, and judged by again
/// at Apply. It writes nothing.
pub fn limit_may_be_set(
    config_root: &Path,
    name: &str,
    id: crate::poollimits::LimitId,
    value: Option<u64>,
) -> Result<PoolLimitsHeld, Refused> {
    limit_may_be(&load(config_root)?, name, id, value)
}

/// **How long a sign-in on pool `name` may wait**: its limit as it stands (spec #4275), or
/// purlis's default. Only the wait: every check around a sign-in stands.
#[must_use]
pub fn longest_login_of(config_root: &Path, name: &str) -> std::time::Duration {
    chosen_limits_of(config_root, name)
        .unwrap_or_default()
        .wait(crate::poollimits::LimitId::SignInWait)
        .unwrap_or(crate::profilestore::sign_in::driven::LONGEST)
}

/// **How long a link to pool `name`'s runner waits for one answer**: its "Longest wait for a
/// runner's answer" as it stands (#4470, spec #4275), or that limit's default where no pool's
/// limit can be read, so raising the limit moves every wait a link holds to it.
#[must_use]
pub fn longest_answer_of(config_root: &Path, name: &str) -> std::time::Duration {
    answer_wait_in(&chosen_limits_of(config_root, name).unwrap_or_default())
}

/// [`longest_answer_of`], from a pool's limits already read: a link reads them once, for its
/// wait and for what that wait running out offers (#8494).
#[must_use]
pub fn answer_wait_in(chosen: &crate::poollimits::Chosen) -> std::time::Duration {
    chosen
        .wait(crate::poollimits::LimitId::AnswerWait)
        .unwrap_or(crate::poollimits::ANSWER_WAIT)
}

/// **Sets pool `name`'s limit `id` to `value`**, or, `None`, back to purlis's default (spec
/// #4275), of any kind, under the file's lock. It applies as the limit says
/// ([`crate::poollimits::TakesEffect`]). A value [`crate::poollimits::Limit::check`] refuses, or no such pool, is
/// refused, and what is kept stays.
pub fn set_pool_limit(
    config_root: &Path,
    name: &str,
    id: crate::poollimits::LimitId,
    value: Option<u64>,
) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    limit_may_be(&held, name, id, value)?;
    set_limit_in(config_root, &mut held, name, id, value)
}

/// [`set_pool_limit`], **only while the person's value is still `was`** and the file still does or
/// doesn't hold a value it can't use, compared under the file's lock: `Ok(false)`, and nothing
/// written, where either has changed (PC-8, a chat's proposal).
pub fn set_pool_limit_if(
    config_root: &Path,
    name: &str,
    id: crate::poollimits::LimitId,
    value: Option<u64>,
    was: Option<u64>,
    was_refused: bool,
) -> Result<bool, Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let limits = limit_may_be(&held, name, id, value)?;
    if limits.chosen.get(id) != was
        || limits.refused.iter().any(|one| one.limit == id) != was_refused
    {
        return Ok(false);
    }
    set_limit_in(config_root, &mut held, name, id, value).map(|()| true)
}

fn set_limit_in(
    config_root: &Path,
    held: &mut Held,
    name: &str,
    id: crate::poollimits::LimitId,
    value: Option<u64>,
) -> Result<(), Refused> {
    // A value set or reset replaces whatever the file held that it couldn't use (#4381).
    if let Some(pool) = held.pools.iter_mut().find(|pool| pool.name == name) {
        if id.limit().shapes_runner() {
            *pool = pool.with_set(set_shaping(pool.set, id, value)?)?;
        } else {
            pool.set.chosen = pool.set.chosen.with(id, value);
        }
        pool.refused_limits.retain(|one| one.limit != id);
    } else if let Some(pool) = held.clusters.iter_mut().find(|pool| pool.name == name) {
        *pool.chosen = pool.chosen.with(id, value);
        pool.refused_limits.retain(|one| one.limit != id);
    } else if let Some(pool) = held.hosts.iter_mut().find(|pool| pool.name() == name) {
        *pool.chosen = pool.chosen.with(id, value);
        pool.refused_limits.retain(|one| one.limit != id);
    }
    write(config_root, held)
}

/// `set`, with the limit `id` shaping a runner at `value`, a value [`crate::poollimits::Limit::check`]
/// took, or unset.
fn set_shaping(
    mut set: Set,
    id: crate::poollimits::LimitId,
    value: Option<u64>,
) -> Result<Set, Refused> {
    use crate::poollimits::LimitId;
    let small = |value: u64| {
        u32::try_from(value).map_err(|_| Refused::Other("that value is too large".to_owned()))
    };
    match id {
        LimitId::Cpus => set.millicpus = value.map(small).transpose()?,
        LimitId::Memory => set.memory_mib = value,
        LimitId::Processes => set.processes = value.map(small).transpose()?,
        LimitId::Tmp => set.tmp_mib = value,
        LimitId::SuspendAfter => {
            set.suspend_after =
                value.map(|minutes| std::time::Duration::from_secs(minutes.saturating_mul(60)));
        }
        _ => {
            return Err(Refused::Other(format!(
                "{} does not shape a runner",
                id.limit().plain
            )));
        }
    }
    Ok(set)
}

/// **The limits of pool `name` changed since its runner was made** (#4286, Q13): what waits for
/// it to be replaced. None for a cluster pool, or a pool with no runner to replace.
pub fn changes_waiting(
    config_root: &Path,
    name: &str,
) -> Result<Vec<crate::poollimits::LimitId>, Refused> {
    use crate::poollimits::LimitId;
    let held = load(config_root)?;
    let Some(pool) = held.pools.iter().find(|pool| pool.name() == name) else {
        return Ok(Vec::new());
    };
    let Some(kept) = held.runners.iter().find(|kept| {
        kept.pool() == name && !kept.draining && kept.made.runner.image() == pool.image()
    }) else {
        return Ok(Vec::new());
    };
    let (want, made) = (pool.limits(), kept.made.runner.limits());
    Ok([
        (LimitId::Cpus, want.millicpus() != made.millicpus()),
        (LimitId::Memory, want.memory_mib() != made.memory_mib()),
        (LimitId::Processes, want.pids() != made.pids()),
        (LimitId::Tmp, want.tmp_mib() != made.tmp_mib()),
        (
            LimitId::SuspendAfter,
            pool.suspend_after() != kept.made.runner.suspends_after(),
        ),
    ]
    .into_iter()
    .filter_map(|(id, differs)| differs.then_some(id))
    .collect())
}

/// What pool `pool` holds a runner of it to: its own limits, or the defaults where it is not kept.
fn shape_of(pools: &[Pool], pool: &str) -> (Limits, std::time::Duration) {
    pools.iter().find(|one| one.name() == pool).map_or(
        (Limits::default(), crate::dockerpool::SUSPEND_AFTER),
        |one| (one.limits(), one.suspend_after()),
    )
}

/// `kept`'s row, saying what it was made with only where that is not what its pool says now
/// (#4286): a change waiting for its runner to be replaced.
fn to_row_beside(kept: &Kept, pools: &[Pool]) -> serde_json::Value {
    let mut row = to_row(kept);
    let runner = &kept.made.runner;
    let (limits, after) = (runner.limits(), runner.suspends_after());
    if (limits, after) != shape_of(pools, kept.pool()) {
        row["made_with"] = serde_json::json!({
            "millicpus": limits.millicpus(),
            "memory": limits.memory_mib(),
            "processes": limits.pids(),
            "tmp": limits.tmp_mib(),
            "suspendAfterSecs": after.as_secs(),
        });
    }
    row
}

/// What a row's `made_with` says, where it is as [`to_row_beside`] writes it.
fn made_with(row: &serde_json::Value) -> Option<(Limits, std::time::Duration)> {
    let fields = row.as_object()?;
    const KEYS: [&str; 5] = [
        "millicpus",
        "memory",
        "processes",
        "tmp",
        "suspendAfterSecs",
    ];
    if fields.len() != KEYS.len() || !KEYS.iter().all(|key| fields.contains_key(*key)) {
        return None;
    }
    let number = |key: &str| fields.get(key).and_then(serde_json::Value::as_u64);
    let limits = Limits::new(
        u32::try_from(number("millicpus")?).ok()?,
        number("memory")?,
        u32::try_from(number("processes")?).ok()?,
        number("tmp")?,
    )
    .ok()?;
    let after = std::time::Duration::from_secs(number("suspendAfterSecs")?);
    Some((limits, crate::dockerpool::suspend_after(after).ok()?))
}

/// **What each runner in `rows` was made with** (#4286): what its row says, or what its pool says
/// now where it says nothing. A kept runner is checked as it was made against these.
fn as_made(runners: &mut [Kept], rows: &[&serde_json::Value], pools: &[Pool]) -> Option<()> {
    for (kept, row) in runners.iter_mut().zip(rows) {
        let (limits, after) = match row.get("made_with") {
            Some(said) => made_with(said)?,
            None => shape_of(pools, kept.pool()),
        };
        kept.made.runner = kept
            .made
            .runner
            .clone()
            .limited(limits)
            .suspending_after(after);
    }
    Some(())
}

/// Forget the pool recorded as `name`; nothing where none is. Its runner is [`remove`]d first.
pub fn forget_pool(config_root: &Path, name: &str) -> Result<(), Refused> {
    forget_pool_locked(config_root, name, &lock(config_root))
}

/// [`forget_pool`], under `_locked`.
pub fn forget_pool_locked(config_root: &Path, name: &str, _locked: &Locked) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let before = held.pools.len() + held.clusters.len() + held.hosts.len();
    // What this process holds for a pool over Docker's TLS API goes with it (#6267).
    for kept in held.pools.iter().filter(|kept| kept.name() == name) {
        if let Some(RemoteEngine::Tls(remote)) = kept.remote_engine() {
            crate::tlsroute::pool::forget_pool(name, remote);
        }
    }
    held.pools.retain(|kept| kept.name() != name);
    held.clusters.retain(|kept| kept.name() != name);
    held.hosts.retain(|kept| kept.name() != name);
    held.host_runners.retain(|kept| kept.name != name);
    held.draining_hosts.retain(|kept| kept.name != name);
    if held.pools.len() + held.clusters.len() + held.hosts.len() != before {
        write(config_root, &held)?;
    }
    // A pool added again under the name warms, as a new one does (#7866). Kept, the name warms
    // nothing: never a reason to stop a removal that has changed the record.
    if let Some(mut cold) = not_warmed(config_root).filter(|cold| cold.contains(name)) {
        cold.remove(name);
        if let Err(why) = write_not_warmed(config_root, &cold) {
            tracing::warn!("purlis: pool {name} is still named as not warmed: {why}");
        }
    }
    // Its code settings go with it, so a pool added again under the name starts from defaults
    // (#9342, D3). Kept, they are on a name no pool has: never a reason to stop a removal.
    if let Err(why) = crate::poolcode::forget_locked(config_root, name, _locked) {
        tracing::warn!("purlis: pool {name}'s code settings are kept: {why}");
    }
    // A pin change found of it goes with it (#6270).
    crate::poolsetup::pinchange::holds(name);
    // So does what was said of its full disk (#10752).
    crate::poolroom::had_room(name);
    // And of how full it is (#10756).
    crate::pooldisk::forget(name);
    // A choice left behind must never stop a removal, which has already changed the record.
    if let Err(why) = crate::poolsetup::forget_pool_locked(config_root, name) {
        tracing::warn!("purlis: pool {name}'s Pool setup choices are kept: {why}");
    }
    Ok(())
}

/// Keep `answered`, what `made`'s runner's pairing answered, for `made`, on the desktop that is
/// `ours` on its links (its device id and the public half of its link key, as the pairing
/// handed them to the runner): once.
///
/// A runner of this name kept already with the same container, device id and key is kept as
/// it was. One with another device id or key is [`Refused::KeyChanged`], and so is one of
/// another container: what was kept stays. A device id or key another kept runner holds, or
/// the desktop's own device id or link key, is refused, and so is a name a pool holds: a pool's
/// runner is kept as the pool is added ([`keep_for_its_pool`]).
pub fn keep(
    config_root: &Path,
    made: &Made,
    answered: &Pinned,
    ours: &Pinned,
) -> Result<Kept, Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let kept = keep_in(&mut held, made, answered, ours, false, None)?;
    write(config_root, &held)?;
    Ok(kept)
}

/// [`keep`], for the runner of the pool of its name as the pool is added, under `locked`
/// ([`crate::pools::add`]).
pub fn keep_for_its_pool(
    config_root: &Path,
    pool: &str,
    made: &Made,
    answered: &Pinned,
    ours: &Pinned,
    _locked: &Locked,
) -> Result<Kept, Refused> {
    let mut held = load(config_root)?;
    // Made under a name of its own (#8473): kept `of` the pool, as a runner made again is.
    let of = (made.runner.name() != pool).then_some(pool);
    let kept = keep_in(&mut held, made, answered, ours, true, of)?;
    write(config_root, &held)?;
    Ok(kept)
}

/// **Keeps `made`, the runner made beside pool `pool`'s for its new `image`, as that pool's
/// runner from now on** (#2749), under `_locked`: it is kept `of` the pool once, as [`keep`]
/// keeps a runner; each runner of the pool kept before it is kept draining; and the pool's
/// image is `made`'s. A pool not kept here is refused, and nothing changes.
pub fn succeed_locked(
    config_root: &Path,
    pool: &str,
    made: &Made,
    answered: &Pinned,
    ours: &Pinned,
    locked: &Locked,
) -> Result<Kept, Refused> {
    succeed_as_locked(None, config_root, pool, made, answered, ours, locked)
}

/// [`succeed_locked`], the pool of the image of `kind` from then on, in the same write (#10241):
/// its runner and its kind never disagree on disk. `None` leaves its kind as it is.
pub fn succeed_as_locked(
    kind: Option<crate::runnerimage::Kind>,
    config_root: &Path,
    pool: &str,
    made: &Made,
    answered: &Pinned,
    ours: &Pinned,
    _locked: &Locked,
) -> Result<Kept, Refused> {
    let mut held = load(config_root)?;
    let Some(at) = held.pools.iter().position(|kept| kept.name() == pool) else {
        return Err(Refused::Other(format!(
            "no pool named {pool} is on this machine"
        )));
    };
    let new = made.runner.name().to_owned();
    for runner in &mut held.runners {
        if runner.pool() == pool && runner.name() != new {
            runner.draining = true;
        }
    }
    let kept = keep_in(&mut held, made, answered, ours, false, Some(pool))?;
    let kind = kind.unwrap_or(held.pools[at].image_kind);
    held.pools[at] = held.pools[at]
        .moved_to(made.runner.image().clone())
        .of_kind(kind);
    write(config_root, &held)?;
    Ok(kept)
}

/// **The runners kept draining** (#2749): each replaced by a runner of the desktop's version,
/// to be removed once its last chat has ended.
pub fn draining(config_root: &Path) -> Result<Vec<Kept>, Refused> {
    Ok(read(config_root)?
        .into_iter()
        .filter(|kept| kept.draining)
        .collect())
}

/// Keeps `made` in `held`, as [`keep`] says, `of` the pool `of` names where one does.
fn keep_in(
    held: &mut Held,
    made: &Made,
    answered: &Pinned,
    ours: &Pinned,
    for_its_pool: bool,
    of: Option<&str>,
) -> Result<Kept, Refused> {
    let name = made.runner.name();
    if held.clusters.iter().any(|pool| pool.name() == name)
        || held.cluster_runners.iter().any(|kept| kept.name == name)
    {
        return Err(Refused::Other(format!(
            "a cluster pool named {name} is on this machine already; name the pool otherwise"
        )));
    }
    if !for_its_pool && held.pools.iter().any(|pool| pool.name() == name) {
        return Err(Refused::Other(format!(
            "runner {name} is named as pool {name} is, so purlis did not keep it; a pool's \
             runner is made as the pool is added"
        )));
    }
    let kept = &mut held.runners;
    if let Some(there) = kept.iter().find(|kept| kept.name() == name) {
        return if &there.made == made && same_pin(&there.pinned, answered) {
            Ok(there.clone())
        } else {
            Err(Refused::KeyChanged {
                name: name.to_owned(),
            })
        };
    }
    if same_device(&answered.device, &ours.device) {
        return Err(Refused::Other(format!(
            "runner {name} answered with this machine's own device id, so purlis did not keep \
             it; remove the runner and make it again"
        )));
    }
    if answered.key == ours.key {
        return Err(Refused::Other(format!(
            "runner {name} answered with this machine's own link key, so purlis did not keep \
             it; remove the runner and make it again"
        )));
    }
    let other = kept
        .iter()
        .map(|kept| (kept.name(), &kept.pinned))
        .chain(
            held.cluster_runners
                .iter()
                .chain(&held.fresh_runners)
                .map(|kept| (kept.name.as_str(), &kept.pinned)),
        )
        .find(|(_, pinned)| {
            same_device(&pinned.device, &answered.device) || pinned.key == answered.key
        });
    if let Some((other, _)) = other {
        return Err(Refused::Other(format!(
            "runner {name} answered with the device id or key of runner {other}, so purlis did \
             not keep it; remove runner {name} and make it again"
        )));
    }
    let new = Kept {
        made: made.clone(),
        pinned: answered.clone(),
        paired: now(),
        of: of.filter(|pool| *pool != name).map(str::to_owned),
        draining: false,
        carried: false,
        carry_failed: false,
        unpaired: false,
        signed_out: Vec::new(),
        sign_in_again: Vec::new(),
        last_stop: None,
        held: false,
        engine: None,
        home_created: None,
    };
    kept.push(new.clone());
    Ok(new)
}

/// Whether two device ids are one: a device id is a ULID, which reads the same in either case
/// (#2741).
fn same_device(one: &str, other: &str) -> bool {
    one.eq_ignore_ascii_case(other)
}

/// Whether two pins are one: the same device id, in either case, and the same key.
fn same_pin(one: &Pinned, other: &Pinned) -> bool {
    same_device(&one.device, &other.device) && one.key == other.key
}

/// What [`remove`] did, part by part: each `Err` is what is left, said with how to remove it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Removed {
    /// The desktop taken out of the runner's peers over the link: `None` where no link was up.
    pub peer: Option<Result<(), String>>,
    /// The runner's container.
    pub container: Result<(), String>,
    /// The runner's home volume.
    pub volume: Result<(), String>,
    /// Whether its row is gone: once its container and volume both are, or are on an engine this
    /// `docker` no longer reaches (#4325).
    pub forgotten: bool,
    /// What an earlier runner of the same pool left, as [`Removed::left`] said it.
    pub earlier: Option<String>,
}

impl Removed {
    /// What is left of the runner, and how to remove it; `None` when nothing is.
    pub fn left(&self) -> Option<String> {
        let left: Vec<&str> = [&self.container, &self.volume]
            .into_iter()
            .filter_map(|part| part.as_ref().err().map(String::as_str))
            .collect();
        if left.is_empty() {
            return self.earlier.clone();
        }
        let mut said = left.join("; ");
        if !self.forgotten {
            said.push_str(
                "; purlis keeps the runner until they are gone, so it can be removed again",
            );
        }
        Some(match &self.earlier {
            Some(earlier) => format!("{earlier}; {said}"),
            None => said,
        })
    }
}

/// **Whether a removal may act on `kept` through `docker`** (#4325): `Ok` where the engine that
/// made it answers, or none was noted of it, whose removal goes by name and id as it always did.
/// Otherwise what stands in the way, with nothing touched: a same-named volume on another engine
/// is not this runner's. `forgotten` says whether its row goes: on another engine it does, so a
/// pool whose engine is gone for good can still be removed; where nothing says which engine
/// answers, it stays.
fn engine_stands(kept: &Kept, docker: &Docker) -> Result<(), Removed> {
    let Some(made_on) = kept.engine.as_deref() else {
        return Ok(());
    };
    let (id, volume) = (kept.made.container.as_str(), kept.made.runner.volume());
    let name = kept.name();
    match docker.engine_id() {
        Ok(Some(now)) if now == made_on => Ok(()),
        Ok(Some(_)) => Err(Removed {
            peer: None,
            container: Err(format!(
                "runner {name}'s container {id} stays on Docker engine {made_on}, which made it \
                 and which Docker does not reach now, and any chats running in it may go on \
                 there. Once Docker points back at that engine: docker container rm --force {id}"
            )),
            volume: Err(format!(
                "its home volume {volume} stays there too, with the sign-ins in it: docker volume \
                 rm --force {volume}. purlis remembers both: `purlis pool left-behind` lists them, \
                 and with --remove removes them once Docker points back at that engine"
            )),
            forgotten: true,
            earlier: None,
        }),
        unsure => {
            let why = unsure.err().map_or_else(
                || "this Docker does not say which engine it is".to_owned(),
                |why| why.to_string(),
            );
            Err(Removed {
                peer: None,
                container: Err(format!(
                    "runner {name}'s container {id} was not removed: {why}, so purlis cannot tell \
                     whether the engine that made it answers"
                )),
                volume: Err(format!("its home volume {volume} was not removed either")),
                forgotten: false,
                earlier: None,
            })
        }
    }
}

/// **Whether Docker still answers as the engine that made `kept`**, read again right before a
/// removal acts by name and before its row is forgotten: the engine `docker` reaches can change
/// between [`engine_stands`] and either, and a removal by name would then act on another
/// engine's same-named container and volume. `Ok` where no engine was noted of it, whose removal
/// goes by name and id as it always did; otherwise what Docker answers now, in words.
fn engine_still(kept: &Kept, docker: &Docker) -> Result<(), String> {
    let Some(made_on) = kept.engine.as_deref() else {
        return Ok(());
    };
    match docker.engine_id() {
        Ok(Some(now)) if now == made_on => Ok(()),
        Ok(Some(now)) => Err(format!(
            "Docker began answering as engine {now} during the removal, and engine {made_on} \
             made it"
        )),
        Ok(None) => Err("Docker stopped saying which engine it is during the removal".to_owned()),
        Err(why) => Err(format!(
            "purlis could not read which engine Docker is during the removal ({why})"
        )),
    }
}

/// Takes this desktop out of a kept runner's peers over its link (`unpair`, session protocol
/// 1.25), for [`remove`].
pub type Unpair<'a> = dyn Fn(&Kept) -> Result<(), String> + 'a;

/// Remove the runner kept as `name`: the desktop from its peers over the link when `unpair`
/// is given (the link is up), then its container and home volume with `docker`, whatever state
/// they are in, and its row once both are gone. A peer that could not be taken out goes with
/// the container: the peers file is in its home.
pub fn remove(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
) -> Result<Removed, Refused> {
    remove_locked(config_root, docker, name, unpair, &lock(config_root))
}

/// [`remove`], under `locked`.
pub fn remove_locked(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
    locked: &Locked,
) -> Result<Removed, Refused> {
    let kept = named(config_root, name)?
        .ok_or_else(|| Refused::Other(format!("no runner named {name} is kept on this machine")))?;
    // Before its row goes, which says its image was run (#10755).
    crate::pulledimages::note_ran(config_root, &kept);
    if let Err(stands) = engine_stands(&kept, docker) {
        if stands.forgotten {
            // Kept as left behind before its row goes, so it is in one record or the other
            // (#2587): where that cannot be written, it stays kept to be removed again.
            left::keep_locked(config_root, &kept, locked)?;
            forget_locked(config_root, name, locked)?;
        }
        return Ok(stands);
    }
    let peer = unpair.map(|unpair| unpair(&kept));
    // When it ran, as Docker last says, before its container goes (#3492).
    if let Ok(ran) = docker.ran(&kept.made) {
        record_hours(crate::runnerhours::seen(
            config_root,
            kept.pool(),
            name,
            ran,
            now(),
        ));
    }
    let (id, home) = (kept.made.container.as_str(), kept.made.runner.volume());
    // Read again as it acts: the engine may have changed since it was checked, and nothing is
    // removed by name on another one.
    if let Err(why) = engine_still(&kept, docker) {
        return Ok(Removed {
            peer,
            container: Err(format!(
                "runner {name}'s container {id} was not removed: {why}"
            )),
            volume: Err(format!("its home volume {home} was not removed either")),
            forgotten: false,
            earlier: None,
        });
    }
    let (container, volume) = docker.remove_each(&kept.made);
    if container.is_ok() {
        record_hours(crate::runnerhours::stopped(
            config_root,
            kept.pool(),
            name,
            now(),
        ));
    }
    let mut container = container.map_err(|why| why.to_string());
    let volume = volume.map_err(|why| why.to_string());
    // And again before its row goes: an engine that changed while it was removed may still hold
    // what was this runner's.
    if container.is_ok()
        && volume.is_ok()
        && let Err(why) = engine_still(&kept, docker)
    {
        container = Err(format!(
            "runner {name}'s container {id} and home volume {home} may still be on the engine \
             that made it: {why}. Where they are: docker container rm --force {id}; docker \
             volume rm --force {home}"
        ));
    }
    let forgotten = container.is_ok() && volume.is_ok();
    if forgotten {
        forget_locked(config_root, name, locked)?;
    }
    Ok(Removed {
        peer,
        container,
        volume,
        forgotten,
        earlier: None,
    })
}

/// **Notes `note` on the runner kept as `name`** (#4146), under `locked`, so the next look knows
/// how far its drain got.
pub fn note_locked(
    config_root: &Path,
    name: &str,
    note: impl FnOnce(&mut Kept),
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    if let Some(kept) = held.runners.iter_mut().find(|kept| kept.name() == name) {
        note(kept);
        write(config_root, &held)?;
    }
    Ok(())
}

/// What tells the window that the profiles to sign in again moved (#10174).
static TOLD_OF_SIGN_INS: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> =
    std::sync::OnceLock::new();

/// Tells the window with `tell` each time [`sign_ins_wanted`] may answer otherwise (#10174). What
/// it answers is kept in `runners.json`, so a window opened later reads it there.
pub fn telling_of_sign_ins(tell: Box<dyn Fn() + Send + Sync>) {
    let _ = TOLD_OF_SIGN_INS.set(tell);
}

/// Tells the window that what [`sign_ins_wanted`] answers, or the sign-ins its harnesses were
/// refused (#10438), may have moved.
pub fn tell_of_sign_ins() {
    if let Some(tell) = TOLD_OF_SIGN_INS.get() {
        tell();
    }
}

/// **Names `profiles`, and no others, as the ones to sign in again on the runner `name`**
/// (#10174), under `locked`, and tells the window.
pub(crate) fn note_sign_ins_wanted(
    config_root: &Path,
    name: &str,
    profiles: Vec<String>,
    locked: &Locked,
) -> Result<(), Refused> {
    note_locked(
        config_root,
        name,
        |kept| kept.sign_in_again = profiles,
        locked,
    )?;
    tell_of_sign_ins();
    Ok(())
}

/// Takes `profile` off the ones to sign in again on pool `pool`'s runner: whether it was one.
fn no_longer_to_sign_in(held: &mut Held, pool: &str, profile: &str) -> bool {
    let mut named = false;
    for kept in held.runners.iter_mut().filter(|kept| kept.pool() == pool) {
        let before = kept.sign_in_again.len();
        kept.sign_in_again.retain(|name| name != profile);
        named |= kept.sign_in_again.len() != before;
    }
    named
}

/// **`profile` needs no new sign-in on pool `pool`'s runner** (#10174), as that runner answered:
/// it is named no more, however it came to be signed in there. Nothing is written where it was
/// not named, so each answer may be told here.
pub fn no_sign_in_wanted(config_root: &Path, pool: &str, profile: &str) -> Result<(), Refused> {
    let named = |held: &Held| {
        held.runners
            .iter()
            .any(|kept| kept.pool() == pool && kept.sign_in_again.iter().any(|one| one == profile))
    };
    if !named(&load(config_root)?) {
        return Ok(());
    }
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    if no_longer_to_sign_in(&mut held, pool, profile) {
        write(config_root, &held)?;
        tell_of_sign_ins();
    }
    Ok(())
}

/// **The profiles to sign in again on each pool's runner, since it took another's place**
/// (#10174), by the pool's name. A pool with none is left out, and so is a profile taken off its
/// pool since.
pub fn sign_ins_wanted(config_root: &Path) -> Result<Vec<(String, Vec<String>)>, Refused> {
    let held = load(config_root)?;
    let mut wanted = Vec::new();
    for kept in held.runners.iter().filter(|kept| !kept.draining) {
        let Some(pool) = held.pools.iter().find(|pool| pool.name() == kept.pool()) else {
            continue;
        };
        let mut names = kept.sign_in_again.clone();
        if let Some(chosen) = pool.profiles() {
            names.retain(|name| chosen.contains(name));
        }
        if !names.is_empty() {
            wanted.push((pool.name().to_owned(), names));
        }
    }
    Ok(wanted)
}

/// **Notes on every runner of `pool` that `profile` is being signed out of the pool**, so no drain
/// carries its sign-in while the person's own sign-out waits in a terminal: taken back by
/// [`carries_again`] when it is signed in there again.
pub fn hold_every_runner_from_carrying(
    config_root: &Path,
    pool: &str,
    profile: &str,
) -> Result<(), Refused> {
    if !crate::profiles::name_ok(profile) {
        return Err(Refused::Other(format!(
            "'{}' is not a profile's name",
            crate::shown::short(profile)
        )));
    }
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let mut changed = false;
    for kept in held.runners.iter_mut().filter(|kept| kept.pool() == pool) {
        if !kept.signed_out.iter().any(|name| name == profile) {
            kept.signed_out.push(profile.to_owned());
            changed = true;
        }
    }
    let named = no_longer_to_sign_in(&mut held, pool, profile);
    if changed || named {
        write(config_root, &held)?;
    }
    if named {
        tell_of_sign_ins();
    }
    Ok(())
}

/// **`profile` was signed in on pool `pool`'s runner**: a drain of that runner carries it again.
/// A runner already draining keeps its note.
pub fn carries_again(config_root: &Path, pool: &str, profile: &str) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let mut changed = false;
    for kept in held
        .runners
        .iter_mut()
        .filter(|kept| !kept.draining && kept.pool() == pool)
    {
        let before = kept.signed_out.len();
        kept.signed_out.retain(|name| name != profile);
        changed |= kept.signed_out.len() != before;
    }
    let named = no_longer_to_sign_in(&mut held, pool, profile);
    if changed || named {
        write(config_root, &held)?;
    }
    // Told each time: `purlis profile sign-in` may have taken the name off in its own process,
    // which tells no window.
    tell_of_sign_ins();
    Ok(())
}

/// **Notes on each draining runner of `pool` that `profile` was signed out of the pool** (#4145),
/// so no drain carries its sign-in: taken under the runners' lock, so it waits for a carry
/// under way and holds for every carry after it. The draining runners, as they are now.
pub fn hold_from_carrying(
    config_root: &Path,
    pool: &str,
    profile: &str,
) -> Result<Vec<Kept>, Refused> {
    if !crate::profiles::name_ok(profile) {
        return Err(Refused::Other(format!(
            "'{}' is not a profile's name",
            crate::shown::short(profile)
        )));
    }
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let mut changed = false;
    let mut draining = Vec::new();
    for kept in held
        .runners
        .iter_mut()
        .filter(|kept| kept.draining && kept.pool() == pool)
    {
        if !kept.signed_out.iter().any(|name| name == profile) {
            kept.signed_out.push(profile.to_owned());
            changed = true;
        }
        draining.push(kept.clone());
    }
    let named = no_longer_to_sign_in(&mut held, pool, profile);
    if changed || named {
        write(config_root, &held)?;
    }
    if named {
        tell_of_sign_ins();
    }
    Ok(draining)
}

/// Forget the runner kept as `name`; nothing where none is.
pub fn forget(config_root: &Path, name: &str) -> Result<(), Refused> {
    forget_locked(config_root, name, &lock(config_root))
}

pub(crate) fn forget_locked(
    config_root: &Path,
    name: &str,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let before = held.runners.len();
    held.runners.retain(|kept| kept.name() != name);
    if held.runners.len() != before {
        write(config_root, &held)?;
    }
    Ok(())
}

/// Writes `held` whole: `pools` left out while there is none, so a machine that added no pool
/// keeps the file #2525 wrote.
fn write(config_root: &Path, held: &Held) -> Result<(), Refused> {
    let rows: Vec<serde_json::Value> = held
        .runners
        .iter()
        .map(|kept| to_row_beside(kept, &held.pools))
        .chain(
            held.cluster_runners
                .iter()
                .chain(&held.fresh_runners)
                .map(cluster_runner_to_row),
        )
        .chain(held.host_runners.iter().map(sshhost::runner_to_row))
        .chain(held.draining_hosts.iter().map(sshhost::draining_to_row))
        .collect();
    let mut text = serde_json::json!({ "version": 1, "runners": rows });
    if !held.pools.is_empty() || !held.clusters.is_empty() || !held.hosts.is_empty() {
        text["pools"] = held
            .pools
            .iter()
            .map(pool_to_row)
            .chain(held.clusters.iter().map(cluster_pool_to_row))
            .chain(held.hosts.iter().map(sshhost::pool_to_row))
            .collect();
    }
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config_root))
        .and_then(|folder| folder.replace_file(RUNNERS_FILE, format!("{text:#}\n").as_bytes()))
        .map_err(|why| {
            Refused::Other(format!(
                "the runners this machine keeps could not be written: {why}"
            ))
        })
}

fn to_row(kept: &Kept) -> serde_json::Value {
    let runner = &kept.made.runner;
    let mut row = serde_json::json!({
        "name": runner.name(),
        "pool": "docker",
        "container": kept.made.container.as_str(),
        "image": runner.image().as_str(),
        "user": runner.user().spelled(),
        "home": runner.home(),
        "device": kept.pinned.device,
        "key": crate::runnerlink::hex_of(kept.pinned.key.as_bytes()),
        "paired": kept.paired,
    });
    // Each written only where it says something (#2749), so a runner kept before is as it was.
    if let Some(of) = &kept.of {
        row["of"] = of.as_str().into();
    }
    if kept.draining {
        row["draining"] = true.into();
    }
    if kept.carried {
        row["carried"] = true.into();
    }
    if kept.carry_failed {
        row["carry_failed"] = true.into();
    }
    if kept.unpaired {
        row["unpaired"] = true.into();
    }
    if !kept.signed_out.is_empty() {
        row["signed_out"] = kept.signed_out.clone().into();
    }
    if !kept.sign_in_again.is_empty() {
        row["sign_in_again"] = kept.sign_in_again.clone().into();
    }
    if let Some(last_stop) = kept.last_stop {
        row["last_stop"] = last_stop.into();
    }
    if kept.held {
        row["held"] = true.into();
    }
    if let Some(engine) = &kept.engine {
        row["engine"] = engine.as_str().into();
    }
    if let Some(created) = &kept.home_created {
        row["home_created"] = created.as_str().into();
    }
    if let Some(tag) = kept.made.runner.tag() {
        row["desktop"] = tag.into();
    }
    if let Some(volume) = kept.made.runner.home_volume_kept() {
        row["home_volume"] = volume.into();
    }
    row
}

/// **The desktop tag a runner's names carry, and the home volume where that keeps its earlier
/// name** (#7192), from a row of `runners.json` or `runners-left.json` (#8473): each `None`
/// where left out, as for a runner made before names carried one. `None` for a row whose either
/// is not as purlis writes it: both end up in names handed to Docker.
pub(crate) fn names_as_kept(
    fields: &serde_json::Map<String, serde_json::Value>,
) -> Option<(Option<String>, Option<String>)> {
    let noted = |key: &str| match fields.get(key) {
        None => Some(None),
        Some(value) => value
            .as_str()
            .filter(|text| usable_noted(text))
            .map(|text| Some(text.to_owned())),
    };
    let tag = noted("desktop")?;
    let home_volume = noted("home_volume")?;
    if tag.as_deref().is_some_and(|tag| {
        tag.len() != 8 || !tag.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
    }) || home_volume
        .as_deref()
        .is_some_and(|volume| !crate::dockerpool::is_runner_volume_name(volume))
    {
        return None;
    }
    Some((tag, home_volume))
}

/// Whether `text`, an engine's id or a volume's `CreatedAt` as Docker printed it, can be kept
/// (#4166, #4167): one short line of printable words. It is only ever compared.
pub(crate) fn usable_noted(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 128
        && text.chars().all(|one| one.is_ascii_graphic() || one == ' ')
}

fn from_row(row: &serde_json::Value) -> Option<Kept> {
    let fields = row.as_object()?;
    let known = [
        "name",
        "pool",
        "container",
        "image",
        "user",
        "home",
        "device",
        "key",
        "paired",
        "of",
        "draining",
        "carried",
        "carry_failed",
        "unpaired",
        "signed_out",
        "sign_in_again",
        "last_stop",
        "held",
        "engine",
        "home_created",
        "made_with",
        "desktop",
        "home_volume",
    ];
    if fields.keys().any(|key| !known.contains(&key.as_str())) {
        return None;
    }
    let text = |key: &str| fields.get(key).and_then(serde_json::Value::as_str);
    // Left out where it says nothing; `draining` is only ever `true`.
    let of = match fields.get("of") {
        None => None,
        Some(of) => {
            let of = of.as_str()?;
            usable_pool_name(of).ok()?;
            Some(of.to_owned())
        }
    };
    let draining = match fields.get("draining") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    let last_stop = match fields.get("last_stop") {
        None => None,
        Some(last_stop) => Some(last_stop.as_u64()?),
    };
    let held = match fields.get("held") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    let carried = match fields.get("carried") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    let carry_failed = match fields.get("carry_failed") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    let unpaired = match fields.get("unpaired") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    // Each a profile's name, which goes to the carry's shell as a word of its own.
    let names = |key: &str| match fields.get(key) {
        None => Some(Vec::new()),
        Some(names) => names
            .as_array()?
            .iter()
            .map(|name| {
                name.as_str()
                    .filter(|name| crate::profiles::name_ok(name))
                    .map(str::to_owned)
            })
            .collect::<Option<Vec<_>>>(),
    };
    let signed_out = names("signed_out")?;
    let sign_in_again = names("sign_in_again")?;
    // Left out where nothing was noted; anything else that is not usable is a file of another shape.
    let noted = |key: &str| match fields.get(key) {
        None => Some(None),
        Some(value) => value
            .as_str()
            .filter(|text| usable_noted(text))
            .map(|text| Some(text.to_owned())),
    };
    let engine = noted("engine")?;
    let home_created = noted("home_created")?;
    let (tag, home_volume) = names_as_kept(fields)?;
    if text("pool")? != "docker" {
        return None;
    }
    let (uid, gid) = text("user")?.split_once(':')?;
    let user = User::new(uid.parse().ok()?, gid.parse().ok()?).ok()?;
    let runner = Runner::new(
        text("name")?,
        Image::pinned(text("image")?).ok()?,
        user,
        text("home")?,
    )
    .ok()?
    .named_as_kept(tag, home_volume);
    let pinned = crate::runnerlink::from_line(
        &serde_json::json!({ "device": text("device")?, "key": text("key")? }).to_string(),
    )
    .ok()?;
    Some(Kept {
        made: Made {
            container: ContainerId::new(text("container")?).ok()?,
            runner,
        },
        pinned,
        paired: fields.get("paired")?.as_u64()?,
        of,
        draining,
        carried,
        carry_failed,
        unpaired,
        signed_out,
        sign_in_again,
        last_stop,
        held,
        engine,
        home_created,
    })
}

/// **How pool `name`'s runner's browsers are watched over the link** (#3297), as this machine
/// keeps the pool: the defaults where it is not kept, or the file cannot be read. A fenced
/// (test) build reads no store outside its fence: there, the defaults.
pub fn link_frames_of(name: &str) -> LinkFrames {
    let Some(config) = crate::machine::config_root_unheld() else {
        return LinkFrames::DEFAULT;
    };
    #[cfg(feature = "fenced")]
    if !crate::fence::inside(&config, &crate::fence::fence()) {
        return LinkFrames::DEFAULT;
    }
    pools(&config)
        .ok()
        .and_then(|pools| pools.into_iter().find(|pool| pool.name() == name))
        .map(|pool| pool.link_frames())
        .unwrap_or_default()
}

fn pool_to_row(pool: &Pool) -> serde_json::Value {
    let mut row = serde_json::json!({
        "name": pool.name(),
        "kind": "docker",
    });
    match pool.remote_engine() {
        Some(RemoteEngine::Ssh(remote)) => {
            row["kind"] = REMOTE_DOCKER.into();
            row["route"] = remote.route.spelled().into();
            if let Some(identity) = remote.route.identity() {
                row["identity"] = identity.display().to_string().into();
            }
            row["pin"] = remote.pin.to_json();
        }
        Some(RemoteEngine::Tls(remote)) => {
            row["kind"] = REMOTE_DOCKER.into();
            row["route"] = remote.route.spelled().into();
            row["tls"] = tls_to_row(&remote.files);
            row["pin"] = remote.pin.to_json();
        }
        None => {}
    }
    if let (Some(name), true) = (pool.docker_context(), pool.on_another_machine()) {
        row["dockerContext"] = name.into();
    }
    if pool.owned() {
        row["owned"] = row["pin"].clone();
    }
    row["image"] = pool.image().as_str().into();
    // A pool of the runner image keeps its row as before #9610.
    if pool.image_kind() != crate::runnerimage::Kind::Runner {
        row["imageKind"] = pool.image_kind().row().into();
    }
    let set = pool.set();
    if let Some(millicpus) = set.millicpus {
        row["cpus"] = if millicpus % 1000 == 0 {
            serde_json::json!(millicpus / 1000)
        } else {
            serde_json::json!(f64::from(millicpus) / 1000.0)
        };
    }
    if let Some(memory) = set.memory_mib {
        row["memory"] = memory.into();
    }
    if let Some(processes) = set.processes {
        row["processes"] = processes.into();
    }
    if let Some(tmp) = set.tmp_mib {
        row["tmp"] = tmp.into();
    }
    if let Some(after) = set
        .suspend_after
        .and_then(|after| crate::spelledtime::spelled(after, crate::spelledtime::UP_TO_HOURS))
    {
        row["suspendAfter"] = after.into();
    }
    if let Some(price) = pool.price() {
        row["pricePerHour"] = serde_json::json!({
            "amount": price.amount(),
            "currency": price.currency(),
        });
    }
    if let Some(frames) = set.frames {
        row["frames"] = frames.into();
    }
    if let Some(width) = set.width {
        row["width"] = width.into();
    }
    if let Some(profiles) = pool.profiles() {
        row["profiles"] = profiles.into();
    }
    set.chosen.to_row(&mut row);
    for refused in &pool.refused_limits {
        refused.to_row(&mut row);
    }
    row
}

/// A pool's row: its name, kind `docker` and image, and each limit the person set, as
/// [`pool_to_row`] writes them: `cpus` a number of CPUs to the thousandth, `memory` and `tmp`
/// in MiB, `processes` a count, `suspendAfter` a duration in seconds, minutes or hours (`"24h"`,
/// [`crate::spelledtime`]), `frames` a count a second and `width` in pixels (#3297), and
/// `pricePerHour` where the pool declares one (#3491), and `profiles`, the names of the profiles
/// chosen for it, each once (#4047). Any other
/// key, or a value of another shape, is refused: with the reason for a price, which the person
/// writes by hand (#3491), and with none for anything else.
fn pool_from_row(row: &serde_json::Value) -> Result<Pool, Option<String>> {
    let price = match row.get("pricePerHour") {
        None => None,
        Some(price) => Some(price_from_row(price).map_err(|why| {
            let pool = row
                .get("name")
                .and_then(serde_json::Value::as_str)
                .filter(|name| usable_pool_name(name).is_ok())
                .map_or_else(|| "a pool".to_owned(), |name| format!("pool {name}"));
            Some(format!("the pricePerHour of {pool} is not a price: {why}"))
        })?),
    };
    let profiles = match row.get("profiles") {
        None => None,
        Some(profiles) => Some(profiles_from_row(profiles).ok_or(None)?),
    };
    plain_pool_from_row(row)
        .map(|pool| pool.priced(price).keeping_profiles(profiles))
        .ok_or(None)
}

/// A pool's `profiles`: a list of profile names, each once, or `None`.
fn profiles_from_row(profiles: &serde_json::Value) -> Option<Vec<String>> {
    let mut named: Vec<String> = Vec::new();
    for profile in profiles.as_array()? {
        let profile = profile.as_str()?;
        if !crate::profiles::name_ok(profile) || named.iter().any(|kept| kept == profile) {
            return None;
        }
        named.push(profile.to_owned());
    }
    Some(named)
}

/// A pool's `pricePerHour`, `{"amount": "<decimal>", "currency": "<ISO 4217>"}`, or why not.
fn price_from_row(price: &serde_json::Value) -> Result<Price, String> {
    let shape = || {
        "write it as {\"amount\": \"0.40\", \"currency\": \"EUR\"}, the amount in a string"
            .to_owned()
    };
    let price = price.as_object().ok_or_else(shape)?;
    if price.len() != 2 {
        return Err(shape());
    }
    let said = |key: &str| price.get(key).and_then(serde_json::Value::as_str);
    let (Some(amount), Some(currency)) = (said("amount"), said("currency")) else {
        return Err(shape());
    };
    Price::new(amount, currency).map_err(|why| why.to_string())
}

/// [`pool_from_row`] but its price.
fn plain_pool_from_row(row: &serde_json::Value) -> Option<Pool> {
    let fields = row.as_object()?;
    let known = [
        "name",
        "kind",
        "image",
        "imageKind",
        "cpus",
        "memory",
        "processes",
        "tmp",
        "suspendAfter",
        "pricePerHour",
        "frames",
        "width",
        "profiles",
        "route",
        "identity",
        "pin",
        "tls",
        "dockerContext",
        "owned",
    ];
    if fields
        .keys()
        .any(|key| !known.contains(&key.as_str()) && crate::poollimits::of_key(key).is_none())
    {
        return None;
    }
    let text = |key: &str| fields.get(key).and_then(serde_json::Value::as_str);
    let remote = match text("kind")? {
        "docker"
            if !fields.contains_key("route")
                && !fields.contains_key("pin")
                && !fields.contains_key("identity")
                && !fields.contains_key("tls")
                && !fields.contains_key("dockerContext")
                && !fields.contains_key("owned") =>
        {
            None
        }
        REMOTE_DOCKER => Some(remote_from_row(fields)?),
        _ => return None,
    };
    // The mark names the pin it was given for (#6271): one naming another pin is no mark, and one
    // of any other shape is not as purlis writes it.
    let owned = match fields.get("owned") {
        None => false,
        Some(owned) => {
            owned.as_object()?;
            Some(owned) == fields.get("pin")
        }
    };
    // Read beside the file, never in its row (#7866, [`NOT_WARMED_FILE`]).
    let warm_on_open = true;
    // Left out, the runner image, as every row before #9610 is; any other word is no kind.
    let image_kind = match fields.get("imageKind") {
        None => crate::runnerimage::Kind::Runner,
        Some(said) => crate::runnerimage::Kind::from_row(said.as_str()?)?,
    };
    // A key that is there must be a number of its kind; one left out is the default.
    fn count<T: TryFrom<u64>>(value: Option<&serde_json::Value>) -> Option<Option<T>> {
        match value {
            None => Some(None),
            Some(value) => Some(Some(T::try_from(value.as_u64()?).ok()?)),
        }
    }
    let millicpus = match fields.get("cpus") {
        None => None,
        Some(cpus) => {
            let thousandths = cpus.as_f64()? * 1000.0;
            let whole = thousandths.round();
            if (thousandths - whole).abs() > 1e-6 || !(0.0..=f64::from(u32::MAX)).contains(&whole) {
                return None;
            }
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "a whole number in u32's range, checked above"
            )]
            Some(whole as u32)
        }
    };
    let docker_context = match fields.get("dockerContext") {
        None => None,
        Some(name) => Some(name.as_str()?)
            .filter(|name| crate::dockercontext::a_name(name))
            .map(str::to_owned)
            .map(Some)?,
    };
    let name = text("name")?;
    // The same checks as the command's. A bad value costs that limit alone (#4381).
    let (chosen, refused_limits) =
        crate::poollimits::Chosen::read_row(fields, crate::poollimits::PoolKind::Docker, name);
    let set = Set {
        millicpus,
        memory_mib: count(fields.get("memory"))?,
        processes: count(fields.get("processes"))?,
        tmp_mib: count(fields.get("tmp"))?,
        suspend_after: match fields.get("suspendAfter") {
            None => None,
            Some(after) => Some(crate::spelledtime::read(
                after.as_str()?,
                crate::spelledtime::UP_TO_HOURS,
            )?),
        },
        frames: count(fields.get("frames"))?,
        width: count(fields.get("width"))?,
        chosen,
    };
    Pool::new(name, Image::pinned(text("image")?).ok()?, set)
        .ok()
        .map(|pool| Pool {
            refused_limits,
            remote,
            docker_context,
            owned,
            warm_on_open,
            image_kind,
            ..pool
        })
}

/// A `remote-docker` row's `route`, `identity` and `pin` (#6266, #6269), or over Docker's TLS API
/// its `route`, `tls` and `pin` (#6267): a route that names its socket, the key file a Podman
/// connection named where there is one, and both halves of the pin. Anything else is not as purlis
/// writes it.
fn remote_from_row(fields: &serde_json::Map<String, serde_json::Value>) -> Option<RemoteEngine> {
    let spelled = fields.get("route")?.as_str()?;
    if crate::tlsroute::is_tcp(spelled) {
        return tls_remote_from_row(spelled, fields).map(RemoteEngine::Tls);
    }
    if fields.contains_key("tls") {
        return None;
    }
    let route = crate::sshroute::Route::parse(spelled).ok()?;
    route.socket()?;
    let route = match fields.get("identity") {
        None => route,
        Some(identity) => route
            .with_identity(std::path::Path::new(identity.as_str()?))
            .ok()?,
    };
    let pin = crate::sshroute::Pin::from_json(fields.get("pin")?.as_object()?)?;
    Some(RemoteEngine::Ssh(Remote { route, pin }))
}

/// **A `remote-docker` row over Docker's TLS API** (#6267): a `tcp://` route, its `tls` files and
/// a pin of the CA and the engine. Plain `tcp://` (no `tls`), a `tls` without its CA, and an SSH
/// key file are not as purlis writes it, and refuse the row.
fn tls_remote_from_row(
    spelled: &str,
    fields: &serde_json::Map<String, serde_json::Value>,
) -> Option<crate::tlsroute::Remote> {
    if fields.contains_key("identity") {
        return None;
    }
    let route = crate::tlsroute::Route::parse(spelled).ok()?;
    let files = tls_from_row(fields.get("tls")?)?;
    let pin = fields.get("pin")?.as_object()?;
    if pin.len() != 2 {
        return None;
    }
    let ca = crate::tlsroute::Fingerprint::parse(pin.get("ca")?.as_str()?).ok()?;
    let engine = pin.get("engine")?.as_str()?;
    if !usable_noted(engine) {
        return None;
    }
    Some(crate::tlsroute::Remote {
        route,
        files,
        pin: crate::tlsroute::Pin {
            ca,
            engine: engine.to_owned(),
        },
    })
}

/// **A `tls` object read** (#6267): `{"ca", "cert", "key"}` or `{"ca", "cert", "keyIn": {"plane",
/// "vault", "key"}}`, each path absolute. Anything else is no `tls` purlis writes.
pub fn tls_from_row(value: &serde_json::Value) -> Option<crate::tlsroute::Files> {
    let tls = value.as_object()?;
    let path = |key: &str| {
        tls.get(key)
            .and_then(serde_json::Value::as_str)
            .map(std::path::PathBuf::from)
    };
    let key = match (tls.get("key"), tls.get("keyIn")) {
        (Some(_), None) => crate::tlsroute::KeyFrom::File(path("key")?),
        (None, Some(key_in)) => {
            let key_in = key_in.as_object()?;
            if key_in.len() != 3 {
                return None;
            }
            let text = |key: &str| key_in.get(key).and_then(serde_json::Value::as_str);
            crate::tlsroute::KeyFrom::Vault {
                plane: text("plane")?.into(),
                vault: text("vault")?.to_owned(),
                key: text("key")?.to_owned(),
            }
        }
        _ => return None,
    };
    if tls.len() != 3 {
        return None;
    }
    crate::tlsroute::Files::new(path("ca")?, path("cert")?, key).ok()
}

/// **A pool's TLS files as its row keeps them** (#6267): paths, and a vault entry's names.
#[must_use]
pub fn tls_to_row(files: &crate::tlsroute::Files) -> serde_json::Value {
    let mut tls = serde_json::json!({
        "ca": files.ca.display().to_string(),
        "cert": files.cert.display().to_string(),
    });
    match &files.key {
        crate::tlsroute::KeyFrom::File(path) => tls["key"] = path.display().to_string().into(),
        crate::tlsroute::KeyFrom::Vault { plane, vault, key } => {
            tls["keyIn"] = serde_json::json!({
                "plane": plane.display().to_string(),
                "vault": vault,
                "key": key,
            });
        }
    }
    tls
}

/// The kind a cluster pool's row, and its runner's, are of (#3292).
const CLUSTER: &str = "cluster";

/// **A cluster pool on this machine, as the person added it** (#3292): its name, which its one
/// runner is called by too; the kubeconfig and context its `kubectl` is pointed at, each named
/// on every run; the cluster's Pool its runner is claimed from; the namespace its claim is made
/// in; and its pin ([`PoolPin`], #3305): the cluster operator's key and the pool's cluster, as
/// the pool was added and as the key has rolled since, which every statement about its runner
/// must be signed with and made in.
///
/// **A pin with no cluster is no pin** (#3305): a row holding the key alone is read, so the file
/// stays readable, but its pool reaches no runner and says to add it again ([`Self::pin`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterPool {
    name: String,
    kubeconfig: std::path::PathBuf,
    context: String,
    pool: String,
    namespace: String,
    operator: OperatorKey,
    cluster: Option<String>,
    /// The programs its kubectl runs, each as named, every link on the way and its real file, as
    /// they were found when it was added:
    /// kubectl itself and each credential plugin its context names (#3292). A chat writes none of
    /// them ([`cluster_holds`]).
    holds: Vec<std::path::PathBuf>,
    /// **The person's mark that this pool is their own** (#4071): set only by their press in
    /// their window ([`set_cluster_owned`]), never as it is added, and read from nothing a chat,
    /// the Pool or the operator says.
    owned: bool,
    /// **Whether the cluster's Pool opts it in to minting there** (`mintInCluster`, #4204), as
    /// the Pool's spec said when it was added: the admin's word, never the person's or a chat's.
    /// The operator holds the Pool itself and refuses by it, so this says only how to ask.
    mint_in_cluster: bool,
    /// **The Pool went from asking before each token to minting without asking, and the person has
    /// not put that Notice away** (`mintNoticeDue`, #4442): set only where a recorded `false` turns
    /// `true` ([`keep_cluster_minting`]), so a pool that minted when it was added never has it.
    mint_notice_due: bool,
    /// The profiles chosen for it (`profiles`, #3819), in order, as a Docker pool's are;
    /// `None` where none were.
    profiles: Option<Vec<String>>,
    /// The values this person chose for its limits ([`crate::poollimits`], spec #4275).
    /// Held apart, as the list of limits grows and [`Reached`] carries a whole pool.
    chosen: Box<crate::poollimits::Chosen>,
    /// Values in its row its limits can't be, kept as they were typed (#4381).
    refused_limits: Vec<crate::poollimits::RefusedValue>,
    /// **How the person confirmed the key it pins** (`keyConfirmed`, #4495): pasted from their
    /// admin, or made by this machine in the same setup. `None` for a pool pinned before purlis
    /// kept it. A roll the pinned key vouched for keeps it.
    confirmed: Option<clusterpool::Confirmed>,
}

impl ClusterPool {
    /// How long this pool waits for its operator to vouch for a runner: what the person raised it
    /// to, or purlis's default (spec #4275).
    #[must_use]
    pub fn vouch_wait(&self) -> std::time::Duration {
        self.chosen
            .wait(crate::poollimits::LimitId::VouchWait)
            .unwrap_or(crate::pools::VOUCHED_WITHIN)
    }

    /// This pool with its limit `id` set to `value`: what its add was retried with (spec #4275).
    #[must_use]
    pub fn with_limit(mut self, id: crate::poollimits::LimitId, value: u64) -> ClusterPool {
        *self.chosen = self.chosen.with(id, Some(value));
        self
    }

    /// A cluster pool called `name` (as a Docker pool is named), its kubeconfig an absolute
    /// path, its context a name kubectl knows, its cluster `pool` and `namespace` named as
    /// Kubernetes names them, pinning `pin`.
    pub fn new(
        name: &str,
        kubeconfig: &Path,
        context: &str,
        pool: &str,
        namespace: &str,
        pin: PoolPin,
    ) -> Result<ClusterPool, Refused> {
        ClusterPool::held(
            name,
            kubeconfig,
            context,
            pool,
            namespace,
            pin.key,
            Some(pin.cluster),
        )
    }

    /// [`ClusterPool::new`], its pin's cluster `cluster`, where there is one.
    fn held(
        name: &str,
        kubeconfig: &Path,
        context: &str,
        pool: &str,
        namespace: &str,
        operator: OperatorKey,
        cluster: Option<String>,
    ) -> Result<ClusterPool, Refused> {
        if cluster
            .as_deref()
            .is_some_and(|cluster| !clusterpool::is_uid(cluster))
        {
            return Err(Refused::Other(
                "a cluster pool's cluster is the uid of its kube-system namespace".into(),
            ));
        }
        usable_pool_name(name).map_err(Refused::Other)?;
        if !kubeconfig.is_absolute() || kubeconfig.to_str().is_none_or(|text| !plain_text(text)) {
            return Err(Refused::Other(format!(
                "\"{}\" is not a kubeconfig purlis can name: give its absolute path",
                kubeconfig.display()
            )));
        }
        if !clusterpool::is_context(context) {
            return Err(Refused::Other(format!(
                "\"{context}\" is not a kubeconfig context purlis can name"
            )));
        }
        if !clusterpool::is_subdomain(pool) {
            return Err(Refused::Other(format!(
                "\"{pool}\" is not a cluster pool's name: lower-case letters, digits, dashes and \
                 dots, as Kubernetes names it"
            )));
        }
        if !clusterpool::is_label(namespace) {
            return Err(Refused::Other(format!(
                "\"{namespace}\" is not a namespace's name"
            )));
        }
        Ok(ClusterPool {
            name: name.to_owned(),
            kubeconfig: kubeconfig.to_path_buf(),
            context: context.to_owned(),
            pool: pool.to_owned(),
            namespace: namespace.to_owned(),
            operator,
            cluster,
            holds: Vec::new(),
            owned: false,
            mint_in_cluster: false,
            mint_notice_due: false,
            profiles: None,
            chosen: Box::default(),
            refused_limits: Vec::new(),
            confirmed: None,
        })
    }

    /// This pool, its key confirmed as `confirmed` says (#4495).
    #[must_use]
    pub fn confirmed_by(mut self, confirmed: clusterpool::Confirmed) -> ClusterPool {
        self.confirmed = Some(confirmed);
        self
    }

    /// How the person confirmed the key it pins (#4495), where purlis kept it.
    #[must_use]
    pub fn confirmed(&self) -> Option<clusterpool::Confirmed> {
        self.confirmed
    }

    /// This pool, under what its team set for its limits as it was added (#4287).
    #[must_use]
    pub fn under_team(mut self, team: Option<&serde_json::Value>) -> ClusterPool {
        *self.chosen = self.chosen.under_team(team);
        self
    }

    /// This pool, as the cluster's Pool `opted_in` to minting there as it was added (#4204).
    pub fn minting_in_cluster(self, opted_in: bool) -> ClusterPool {
        ClusterPool {
            mint_in_cluster: opted_in,
            ..self
        }
    }

    /// Whether the cluster's Pool opted it in to minting there as it was added (#4204).
    pub fn mints_in_cluster(&self) -> bool {
        self.mint_in_cluster
    }

    /// Whether the person is still to be told it began minting without asking (#4442).
    pub fn mint_notice_due(&self) -> bool {
        self.mint_notice_due
    }

    /// This pool, holding `holds`, the programs its kubectl runs as named, every link on the way
    /// and their real files, for no chat to write (#3292). Each is absolute.
    pub fn holding(self, holds: Vec<std::path::PathBuf>) -> Result<ClusterPool, Refused> {
        if let Some(relative) = holds.iter().find(|held| !held.is_absolute()) {
            return Err(Refused::Other(format!(
                "{} is not a program's path purlis can hold",
                relative.display()
            )));
        }
        Ok(ClusterPool { holds, ..self })
    }

    /// The real paths of the programs its kubectl runs ([`ClusterPool::holding`]).
    pub fn holds(&self) -> &[std::path::PathBuf] {
        &self.holds
    }

    /// Whether the person marked this pool as their own (#4071). Never enough alone: see
    /// `poollogins::Bound::of_a_cluster_pool`.
    pub fn owned(&self) -> bool {
        self.owned
    }

    /// The profiles chosen for it (#3819), if any were: `None` keeps the default, as a Docker
    /// pool's ([`Pool::profiles`]).
    pub fn profiles(&self) -> Option<&[String]> {
        self.profiles.as_deref()
    }

    /// **The profiles its runner keeps** (#3819), as [`Pool::profiles_kept`] says of a Docker
    /// pool's.
    pub fn profiles_kept(&self, default: Option<&str>) -> Vec<String> {
        kept_of(self.profiles.as_deref(), default)
    }

    /// **What a cluster runner's values are bound to, as a digest** (#4071, the person's ruling
    /// of 2026-10-30): SHA-256, in hex, of this pool's context, cluster and operator key and
    /// `kept`'s claim uid and pod, so any change to one asks again. Its device and link key are
    /// bound apart, as a Docker runner's are; no image digest is.
    pub fn bound_digest(&self, kept: &ClusterKept) -> String {
        use sha2::Digest as _;
        let bound = serde_json::json!([
            self.context,
            self.cluster,
            self.operator.spelled(),
            kept.claimed.uid,
            kept.pod,
        ])
        .to_string();
        crate::runnerlink::hex_of(&sha2::Sha256::digest(bound.as_bytes()))
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    pub fn kubeconfig(&self) -> &Path {
        &self.kubeconfig
    }

    pub fn context(&self) -> &str {
        &self.context
    }

    /// The cluster's Pool its runner is claimed from.
    pub fn pool(&self) -> &str {
        &self.pool
    }

    /// The namespace its claim is made in.
    pub fn namespace(&self) -> &str {
        &self.namespace
    }

    /// The cluster operator's key it pins.
    pub fn operator(&self) -> &OperatorKey {
        &self.operator
    }

    /// **Its pin**: the operator's key and its cluster. A pool kept with the key alone has none,
    /// and is refused, saying to add it again: its statements could be made in any cluster.
    pub fn pin(&self) -> Result<PoolPin, Refused> {
        let cluster = self.cluster.clone().ok_or_else(|| {
            Refused::Other(format!(
                "cluster pool {} was kept with its cluster operator's key alone, not the cluster \
                 it is in, so purlis does not link to its runner; remove the pool and add it again",
                self.name
            ))
        })?;
        Ok(PoolPin {
            key: self.operator.clone(),
            cluster,
        })
    }

    /// This pool, its kubectl pointed at the kubeconfig `kubeconfig` from now on: its own copy
    /// of the context, kept as it is added ([`keep_kubeconfig`]).
    pub fn kept_at(&self, kubeconfig: &Path) -> ClusterPool {
        ClusterPool {
            kubeconfig: kubeconfig.to_path_buf(),
            ..self.clone()
        }
    }

    /// This pool, pinning `pin` from now on: its key moved by a roll (#3305).
    fn repinned(&self, pin: &PoolPin) -> ClusterPool {
        ClusterPool {
            operator: pin.key.clone(),
            cluster: Some(pin.cluster.clone()),
            ..self.clone()
        }
    }

    /// `kubectl`, pointed at this pool's kubeconfig and context, and holding the programs its
    /// runs start, which are judged again before the first of them (#11088).
    pub fn kubectl(&self, kubectl: &Kubectl) -> Kubectl {
        kubectl
            .clone()
            .pointed_at(&self.kubeconfig, &self.context)
            .holding(self.holds.iter().cloned())
    }
}

/// Whether `text` can be a kubeconfig's path or context in the file: not empty, at most 4096
/// bytes, and nothing a control character could hide behind.
fn plain_text(text: &str) -> bool {
    !text.is_empty() && text.len() <= 4096 && !text.chars().any(char::is_control)
}

/// **A cluster pool's runner this desktop paired** (#3292): the claim it was made by, the pod
/// the operator vouched for at its pairing, and the device id and key its pairing answered, kept
/// once.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClusterKept {
    /// Its pool's name, which it is called by.
    pub name: String,
    pub claimed: Claimed,
    pub pod: String,
    pub pinned: Pinned,
    /// When it was paired, in seconds since the epoch.
    pub paired: u64,
    /// The chat this is the fresh runner of, by its stable id (#3709); none on the pool's own
    /// runner, which keeps its work and every other chat's.
    pub chat: Option<String>,
    /// **Where a fresh runner's work goes back to** (#4569): the project its chat runs in and its
    /// workspace. None on the pool's own runner.
    pub of: Option<Box<FreshOf>>,
}

/// The project and workspace of a chat's fresh runner (#4569): read once its chat is gone, to say
/// which project takes its branches back. The window of no other project touches the runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FreshOf {
    /// The project's id ([`crate::scaffold::planefile::id_to_hold_by`]), which holds if it moves.
    pub plane: String,
    pub workspace: String,
    /// **The checkout its chat started from**, as an absolute path (#4569, the person's ruling of
    /// 2026-11-02): only that checkout's window lets the runner go or sweeps it, since another
    /// checkout of the project holds the same id. None on a row written before it.
    pub root: Option<String>,
}

impl FreshOf {
    /// **Whether the window of the checkout at `root`, of the project `plane`, may let this
    /// runner go** (#4569): its own checkout's, or any of its project's where the row names none.
    pub fn is_of(&self, plane: &str, root: &Path) -> bool {
        self.plane == plane
            && self
                .root
                .as_deref()
                .is_none_or(|own| Path::new(own) == root)
    }
}

impl ClusterKept {
    /// The runner's own name under its pool: the pool's, or `fresh-<hash of the chat>`.
    pub fn runner_name(&self) -> String {
        match &self.chat {
            Some(chat) => format!("fresh-{}", clusterpool::desktop_label(chat)),
            None => self.name.clone(),
        }
    }

    /// **What a link to this runner names it by** (#3709): its pool's name, or `<pool>/<runner>`
    /// for a chat's fresh runner.
    pub fn link_name(&self) -> String {
        match &self.chat {
            Some(_) => format!("{}/{}", self.name, self.runner_name()),
            None => self.name.clone(),
        }
    }

    /// **The name a link to this runner reports** (`relay_to`'s answer, #4071): `<pool>/<runner>`
    /// with the link key it was pinned with, so a link made to a runner since forgotten never
    /// reads as the one kept under its name now.
    pub fn reached(&self) -> String {
        reached_name(&self.name, &self.runner_name(), &self.pinned)
    }
}

/// **What a pool's name reaches** (#3292): a Docker pool's runner, or a cluster pool with its
/// runner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reached {
    Docker(Kept),
    Cluster(ClusterPool, ClusterKept),
    /// A native SSH host with its runner (#10266).
    Host(HostPool, HostKept),
}

/// The cluster pools added under `config_root`, in the order they were added (#3292).
pub fn cluster_pools(config_root: &Path) -> Result<Vec<ClusterPool>, Refused> {
    Ok(load(config_root)?.clusters)
}

/// **What one reading of the file says of a pool and one of its runners** (#9338): the words a
/// code transfer's line gives them, read once per transfer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Bearing {
    /// `cluster`, `ssh-host`, `remote-docker` or `docker`; `unknown` where no pool of the name is
    /// kept.
    pub pool: &'static str,
    /// Whether a runner of the name is kept, of any kind.
    pub kept: bool,
    /// Whether a runner of the name is kept as one made beside the pool's runner after an
    /// update ([`Kept::of`] set).
    pub successor: bool,
}

/// **Whether the link to a pool of the kind `pool`, as a [`Bearing`] says it, leaves this machine**:
/// where the link may be slower than a forge is (D4 of #9337). A native SSH host's does (#10847).
#[must_use]
pub fn leaves_this_machine(pool: &str) -> bool {
    matches!(pool, CLUSTER | REMOTE_DOCKER | SSH_HOST)
}

/// [`Bearing`] of `pool` and `runner` under `config_root`, from one reading of the file;
/// refused where it cannot be read.
pub fn bearing(config_root: &Path, pool: &str, runner: &str) -> Result<Bearing, Refused> {
    let held = load(config_root)?;
    let kind = if held.clusters.iter().any(|kept| kept.name() == pool) {
        CLUSTER
    } else if held.hosts.iter().any(|kept| kept.name() == pool) {
        SSH_HOST
    } else {
        match held.pools.iter().find(|kept| kept.name() == pool) {
            Some(kept) if kept.on_another_machine() => REMOTE_DOCKER,
            Some(_) => "docker",
            None => "unknown",
        }
    };
    Ok(Bearing {
        pool: kind,
        kept: held.runners.iter().any(|kept| kept.name() == runner)
            || held
                .cluster_runners
                .iter()
                .chain(&held.fresh_runners)
                .any(|kept| kept.name == runner)
            || held
                .host_runners
                .iter()
                .chain(&held.draining_hosts)
                .any(|kept| kept.name == runner || kept.runner_name() == runner),
        successor: held
            .runners
            .iter()
            .any(|kept| kept.name() == runner && kept.of.is_some()),
    })
}

/// The cluster pools' runners kept under `config_root` (#3292).
pub fn cluster_runners(config_root: &Path) -> Result<Vec<ClusterKept>, Refused> {
    Ok(load(config_root)?.cluster_runners)
}

/// Every chat's fresh runner kept under `config_root` (#3709).
pub fn fresh_runners(config_root: &Path) -> Result<Vec<ClusterKept>, Refused> {
    Ok(load(config_root)?.fresh_runners)
}

/// The cluster pool and fresh runner of the chat `chat`, where it has one (#3709).
pub fn fresh_runner_of(
    config_root: &Path,
    chat: &str,
) -> Result<Option<(ClusterPool, ClusterKept)>, Refused> {
    let held = load(config_root)?;
    let Some(kept) = held
        .fresh_runners
        .into_iter()
        .find(|kept| kept.chat.as_deref() == Some(chat))
    else {
        return Ok(None);
    };
    let pool = held
        .clusters
        .into_iter()
        .find(|pool| pool.name() == kept.name);
    // `load` holds every fresh runner to a pool.
    Ok(pool.map(|pool| (pool, kept)))
}

/// The cluster pool `name` and its runner, where both are kept here; `None` where no cluster
/// pool is called `name`, and refused where one is but its runner is not.
///
/// `<pool>/fresh-…` names that pool's fresh runner ([`ClusterKept::link_name`], #3709), so what a
/// link checks of a runner holds for a chat's own runner just as it does for its pool's.
pub fn cluster_runner_for(
    config_root: &Path,
    name: &str,
) -> Result<Option<(ClusterPool, ClusterKept)>, Refused> {
    let held = load(config_root)?;
    if let Some((pool_name, _)) = name.split_once('/').filter(|(pool, runner)| pool != runner) {
        let Some(pool) = held.clusters.iter().find(|pool| pool.name() == pool_name) else {
            return Ok(None);
        };
        pool.pin()?;
        let kept = held
            .fresh_runners
            .iter()
            .find(|kept| kept.link_name() == name)
            .ok_or_else(|| {
                Refused::Other(format!(
                    "cluster pool {pool_name} has no runner {name} on this machine, so nothing \
                     was reached"
                ))
            })?;
        return Ok(Some((pool.clone(), kept.clone())));
    }
    let Some(pool) = held.clusters.into_iter().find(|pool| pool.name() == name) else {
        return Ok(None);
    };
    // A pool kept without its cluster reaches nothing (#3305).
    pool.pin()?;
    let kept = held
        .cluster_runners
        .into_iter()
        .find(|kept| kept.name == name)
        .ok_or_else(|| {
            Refused::Other(format!(
                "cluster pool {name} has no runner kept on this machine, so nothing was started; \
                 remove the pool and add it again"
            ))
        })?;
    Ok(Some((pool, kept)))
}

/// **The runner a workspace whose chats run on `pool` starts them on**, of either kind
/// (#3292): a cluster pool's, as [`cluster_runner_for`] says, else a Docker pool's, as
/// [`runner_for`] says.
pub fn runner_of(config_root: &Path, pool: &str) -> Result<Reached, Refused> {
    if let Some((cluster, kept)) = cluster_runner_for(config_root, pool)? {
        return Ok(Reached::Cluster(cluster, kept));
    }
    if let Some((host, kept)) = host_runner_for(config_root, pool)? {
        return Ok(Reached::Host(host, kept));
    }
    runner_for(config_root, pool).map(Reached::Docker)
}

/// **Every pool's name on this machine**, of either kind, Docker pools first, each in the order
/// added: what a workspace's *Runs on* setting offers.
pub fn pool_names(config_root: &Path) -> Result<Vec<String>, Refused> {
    let held = load(config_root)?;
    Ok(held
        .pools
        .iter()
        .map(|pool| pool.name().to_owned())
        .chain(held.clusters.iter().map(|pool| pool.name().to_owned()))
        .chain(held.hosts.iter().map(|pool| pool.name().to_owned()))
        .collect())
}

/// **The person marks the cluster pool `name` as their own, or takes the mark back** (#4071):
/// called only from their press in their window (`ui::WINDOW_ONLY`). Refused where no cluster
/// pool is called `name`. Written only where it changes anything.
pub fn set_cluster_owned(config_root: &Path, name: &str, owned: bool) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.clusters.iter().position(|pool| pool.name() == name) else {
        return Err(Refused::Other(format!(
            "no cluster pool named {name} is on this machine"
        )));
    };
    if held.clusters[at].owned == owned {
        return Ok(());
    }
    held.clusters[at].owned = owned;
    write(config_root, &held)
}

/// **The cluster pool `name` is reached by `kubeconfig`, a kubeconfig of the one context
/// `context`, from now on** (#10265), its kubectl running `holds`: its copy and its row are
/// written under one lock, and where the row can't be, the copy it had is put back. The caller has
/// shown that it reaches the cluster and the operator key the pool pins
/// ([`crate::pools::reach_cluster_by`]) of the pool as it `was` then: refused where the pool of its
/// name is another one now.
pub fn reach_cluster_at(
    config_root: &Path,
    was: &ClusterPool,
    context: &str,
    kubeconfig: &str,
    holds: Vec<std::path::PathBuf>,
) -> Result<(), Refused> {
    if !clusterpool::is_context(context) {
        return Err(Refused::Other(format!(
            "\"{context}\" is not a kubeconfig context purlis can name"
        )));
    }
    let name = was.name();
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.clusters.iter().position(|pool| {
        pool.name() == name
            && pool.pool() == was.pool()
            && pool.namespace() == was.namespace()
            && pool.cluster == was.cluster
    }) else {
        return Err(Refused::Other(format!(
            "no cluster pool named {name} is on this machine as it was when purlis checked it"
        )));
    };
    let copy = kubeconfig_kept_at(config_root, name);
    let before = std::fs::read_to_string(&copy).ok();
    held.clusters[at] = ClusterPool {
        context: context.to_owned(),
        ..held.clusters[at].kept_at(&copy).holding(holds)?
    };
    keep_kubeconfig(config_root, name, kubeconfig)?;
    write(config_root, &held).inspect_err(|_| {
        if let Some(before) = before {
            let _ = keep_kubeconfig(config_root, name, &before);
        }
    })
}

/// What an answer of who can sign in to a machine is refused with when its pin is no longer the
/// one the person was shown (#6271).
pub const PIN_MOVED_SINCE_SHOWN: &str = "the machine was trusted again since you were shown it, \
     so purlis kept nothing: read its row again and answer for it as it is now";

/// **The person marks the pool on another machine `name` as their own, as it is pinned now, or
/// takes the mark back** (#6271, ADR 0123 §5): called only from their press in their window
/// (`ui::WINDOW_ONLY`), never from a chat. Refused where no pool on another machine is called
/// `name`, and a mark given for `shown`, a pin that is no longer the one on disk. Written only
/// where it changes anything.
pub fn set_remote_owned(
    config_root: &Path,
    name: &str,
    owned: bool,
    shown: &serde_json::Value,
) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held
        .pools
        .iter()
        .position(|pool| pool.name() == name && pool.on_another_machine())
    else {
        return Err(Refused::Other(format!(
            "no pool on another machine named {name} is on this machine"
        )));
    };
    // The answer is for the pin the person was shown: one trusted again since is another
    // machine as far as the mark goes, and they answer for it anew.
    let pinned = held.pools[at].remote_engine().map(RemoteEngine::pin_json);
    if owned && pinned.as_ref() != Some(shown) {
        return Err(Refused::Other(PIN_MOVED_SINCE_SHOWN.to_owned()));
    }
    if held.pools[at].owned == owned {
        return Ok(());
    }
    held.pools[at].owned = owned;
    write(config_root, &held)
}

/// **Has pool `name` warm when a workspace that uses it opens, or not** (#7866, #7186 Q5): the
/// person's setting. Refused where no pool reached over SSH is kept by that name, and what is
/// kept stays.
pub fn set_pool_warms_on_open(config_root: &Path, name: &str, on: bool) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let held = load(config_root)?;
    let Some(at) = held
        .pools
        .iter()
        .position(|pool| pool.name() == name && pool.over_ssh())
    else {
        return Err(Refused::Other(format!(
            "no pool reached over SSH named {name} is on this machine, so there is nothing to warm"
        )));
    };
    if held.pools[at].warm_on_open == on {
        return Ok(());
    }
    let Some(mut cold) = not_warmed(config_root) else {
        return Err(Refused::Other(format!(
            "{} is not as purlis writes it, so which pools warm as a project opens is not known; \
             remove it, and every pool warms again",
            crate::machine::dir(config_root)
                .join(NOT_WARMED_FILE)
                .display()
        )));
    };
    if on {
        cold.remove(name);
    } else {
        cold.insert(name.to_owned());
    }
    write_not_warmed(config_root, &cold)
}

/// **Declares pool `name`'s price per hour as `price`, or none** (#10265): the person's, from
/// its settings. Refused where no Docker pool is kept by that name.
pub fn set_pool_price(config_root: &Path, name: &str, price: Option<Price>) -> Result<(), Refused> {
    changing_pool(config_root, name, |pool| Ok(pool.clone().priced(price)))
}

/// **Has pool `name`'s runner's browsers watched over the link at `frames` a second and `width`
/// pixels** (#10265, #3297), each back to its default where it is `None`: from the next browser
/// start there. One out of bounds is refused, and what is kept stays.
pub fn set_pool_link_frames(
    config_root: &Path,
    name: &str,
    frames: Option<u32>,
    width: Option<u16>,
) -> Result<(), Refused> {
    changing_pool(config_root, name, |pool| {
        pool.with_set(Set {
            frames,
            width,
            ..pool.set
        })
    })
}

/// **Keeps the Docker pool `name` as `change` makes it**, under the file's lock, written only
/// where that changes anything.
fn changing_pool(
    config_root: &Path,
    name: &str,
    change: impl FnOnce(&Pool) -> Result<Pool, Refused>,
) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.pools.iter().position(|pool| pool.name() == name) else {
        return Err(Refused::Other(format!(
            "no Docker pool named {} is on this machine",
            crate::shown::short(name)
        )));
    };
    let changed = change(&held.pools[at])?;
    if held.pools[at] == changed {
        return Ok(());
    }
    held.pools[at] = changed;
    write(config_root, &held)
}

/// **Has pool `name` keep that it uses the image of `kind`** (#9610), and nothing else of it
/// changed: its runner is moved to that image by [`crate::pools::change_kind`], which keeps both
/// in one write ([`succeed_as_locked`]). Refused where no Docker pool is kept by that name.
pub fn set_pool_image_kind(
    config_root: &Path,
    name: &str,
    kind: crate::runnerimage::Kind,
) -> Result<(), Refused> {
    set_pool_image_kind_locked(config_root, name, kind, &lock(config_root))
}

/// [`set_pool_image_kind`], under `_locked`.
pub fn set_pool_image_kind_locked(
    config_root: &Path,
    name: &str,
    kind: crate::runnerimage::Kind,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let Some(at) = held.pools.iter().position(|pool| pool.name() == name) else {
        return Err(Refused::Other(format!(
            "no pool named {name} is on this machine"
        )));
    };
    if held.pools[at].image_kind == kind {
        return Ok(());
    }
    held.pools[at].image_kind = kind;
    write(config_root, &held)
}

/// **Records the cluster pool `pool`, once** (#3292), under `_locked`: refused where a pool or
/// runner of its name is kept already.
pub fn record_cluster_pool_locked(
    config_root: &Path,
    pool: &ClusterPool,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let name = pool.name();
    if held.names(name) {
        return Err(Refused::Other(format!(
            "a pool or a runner named {name} is on this machine already; name the pool \
             otherwise"
        )));
    }
    // An entry its name has already is forgotten, so the pool starts from defaults whatever left
    // it (#9342, D3); one that stays is never a reason to stop the add.
    if let Err(why) = crate::poolcode::forget_locked(config_root, name, _locked) {
        tracing::warn!("purlis: an earlier pool {name}'s code settings are kept: {why}");
    }
    if let Ok(pin) = pool.pin() {
        crate::poolsetup::keysmade::another_key(config_root, &pin, _locked)?;
    }
    held.clusters.push(pool.clone());
    write(config_root, &held)
}

/// **Keeps `kept`, the runner of the cluster pool of its name, once** (#3292), under `_locked`,
/// for the desktop that is `ours`: refused where its pool is not kept, where a runner of its
/// name is kept already ([`Refused::KeyChanged`] where it was another), and where its device id
/// or key is the desktop's own or another kept runner's.
pub fn keep_cluster_runner_locked(
    config_root: &Path,
    kept: &ClusterKept,
    ours: &Pinned,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let name = kept.name.as_str();
    if !held.clusters.iter().any(|pool| pool.name() == name) {
        return Err(Refused::Other(format!(
            "no cluster pool named {name} is on this machine"
        )));
    }
    // A chat has one fresh runner, on whichever pool: a second would refuse the whole file.
    let there = held
        .cluster_runners
        .iter()
        .chain(&held.fresh_runners)
        .find(|one| match &kept.chat {
            Some(_) => one.chat == kept.chat,
            None => one.chat.is_none() && one.name == name,
        });
    if let Some(there) = there {
        return if there.claimed == kept.claimed
            && there.pod == kept.pod
            && same_pin(&there.pinned, &kept.pinned)
        {
            Ok(())
        } else {
            Err(Refused::KeyChanged {
                name: name.to_owned(),
            })
        };
    }
    let answered = &kept.pinned;
    if same_device(&answered.device, &ours.device) || answered.key == ours.key {
        return Err(Refused::Other(format!(
            "runner {name} answered with this machine's own device id or link key, so purlis \
             did not keep it; remove the pool and add it again"
        )));
    }
    if let Some((other, _)) = held.pins().find(|(_, pinned)| {
        same_device(&pinned.device, &answered.device) || pinned.key == answered.key
    }) {
        return Err(Refused::Other(format!(
            "runner {name} answered with the device id or key of runner {other}, so purlis did \
             not keep it; remove the pool and add it again"
        )));
    }
    if kept.chat.is_some() {
        held.fresh_runners.push(kept.clone());
    } else {
        held.cluster_runners.push(kept.clone());
    }
    write(config_root, &held)
}

/// Forgets the fresh runner of the chat `chat`, under `_locked`; nothing where it has none.
pub fn forget_fresh_runner_locked(
    config_root: &Path,
    chat: &str,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let before = held.fresh_runners.len();
    held.fresh_runners
        .retain(|kept| kept.chat.as_deref() != Some(chat));
    if held.fresh_runners.len() != before {
        write(config_root, &held)?;
    }
    Ok(())
}

/// Forgets the cluster runner kept as `name`, under `_locked`; nothing where none is.
pub fn forget_cluster_runner_locked(
    config_root: &Path,
    name: &str,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let before = held.cluster_runners.len();
    held.cluster_runners.retain(|kept| kept.name != name);
    if held.cluster_runners.len() != before {
        write(config_root, &held)?;
    }
    Ok(())
}

/// Forgets every fresh runner of the cluster pool `name`, under `_locked`: its pool is going.
pub fn forget_fresh_runners_of_locked(
    config_root: &Path,
    name: &str,
    _locked: &Locked,
) -> Result<(), Refused> {
    let mut held = load(config_root)?;
    let before = held.fresh_runners.len();
    held.fresh_runners.retain(|kept| kept.name != name);
    if held.fresh_runners.len() != before {
        write(config_root, &held)?;
    }
    Ok(())
}

/// **The programs every cluster pool's kubectl runs** (#3292), each as named and by its real
/// path, once: what a chat's sandbox holds whole, with the package each belongs to, for no chat
/// to write. None where the file cannot be read.
pub fn cluster_holds(config_root: &Path) -> Vec<std::path::PathBuf> {
    let mut held: Vec<std::path::PathBuf> = Vec::new();
    for pool in cluster_pools(config_root).unwrap_or_default() {
        for program in pool.holds() {
            if !held.contains(program) {
                held.push(program.clone());
            }
        }
    }
    held
}

/// **The files every pool over Docker's TLS API names** (#6267): its CA, its client certificate
/// and a client key kept where it is, as each pool's row names them. What a chat's sandbox holds
/// from every chat, reading included. Empty where none is, or where the pools aren't read.
pub fn tls_files(config_root: &Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<std::path::PathBuf> = Vec::new();
    for pool in pools(config_root).unwrap_or_default() {
        if let Some(RemoteEngine::Tls(remote)) = pool.remote_engine() {
            let named = [remote.files.ca.as_path(), remote.files.cert.as_path()]
                .into_iter()
                .chain(remote.files.key_file());
            for file in named {
                if !files.iter().any(|kept| kept == file) {
                    files.push(file.to_path_buf());
                }
            }
        }
    }
    files
}

/// **Where every cluster pool's kubectl keeps its caches** (`--cache-dir`, #3292): a folder of
/// this user's alone beside the pools' own copies of their contexts, made where it is not.
pub fn kubectl_cache(config_root: &Path) -> Result<std::path::PathBuf, Refused> {
    let at = crate::machine::dir(config_root)
        .join(crate::machine::CLUSTER_KUBECONFIGS_DIR)
        .join(KUBECTL_CACHE);
    purlis_same_user::PrivateDirectory::open(&at).map_err(|why| {
        Refused::Other(format!("kubectl's cache folder could not be made: {why}"))
    })?;
    Ok(at)
}

/// The cache folder's name in [`crate::machine::CLUSTER_KUBECONFIGS_DIR`]: no pool's copy, which
/// ends in `.yaml`, is called so.
const KUBECTL_CACHE: &str = "cache";

/// **Where the cluster pool `name` keeps its own copy of its kubeconfig's context** (#3292):
/// `<pool>.yaml` in [`crate::machine::CLUSTER_KUBECONFIGS_DIR`].
pub fn kubeconfig_kept_at(config_root: &Path, name: &str) -> std::path::PathBuf {
    crate::machine::dir(config_root)
        .join(crate::machine::CLUSTER_KUBECONFIGS_DIR)
        .join(format!("{name}.yaml"))
}

/// **Keeps `context`, a kubeconfig of one context, as the cluster pool `name`'s own copy**
/// (#3292), `0600` in a folder of this user's alone, replacing whole any it had: every run of
/// its kubectl is pointed at it from then on, whatever the kubeconfig it was taken from says
/// later. Where it is.
pub fn keep_kubeconfig(
    config_root: &Path,
    name: &str,
    context: &str,
) -> Result<std::path::PathBuf, Refused> {
    usable_pool_name(name).map_err(Refused::Other)?;
    let at = kubeconfig_kept_at(config_root, name);
    let folder = at.parent().map(Path::to_path_buf).unwrap_or_default();
    purlis_same_user::PrivateDirectory::open(&folder)
        .and_then(|folder| folder.replace_file(&format!("{name}.yaml"), context.as_bytes()))
        .map_err(|why| {
            Refused::Other(format!(
                "pool {name}'s copy of its kubeconfig could not be kept: {why}"
            ))
        })?;
    Ok(at)
}

/// **Removes the cluster pool `name`'s own copy of its kubeconfig** (#3292); nothing where
/// there is none.
pub fn forget_kubeconfig(config_root: &Path, name: &str) -> Result<(), Refused> {
    match std::fs::remove_file(kubeconfig_kept_at(config_root, name)) {
        Ok(()) => Ok(()),
        Err(why) if why.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(why) => Err(Refused::Other(format!(
            "pool {name}'s copy of its kubeconfig could not be removed: {why}"
        ))),
    }
}

/// **Keeps the cluster pool `name`'s pin as `pin`** (#3305), as [`PoolPin::follow`] moved it
/// before a link: the pool's runner is linked with it from now on. Nothing where the pool is not
/// kept, or pins it already.
pub fn keep_cluster_pin(config_root: &Path, name: &str, pin: &PoolPin) -> Result<(), Refused> {
    let locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.clusters.iter().position(|pool| pool.name() == name) else {
        return Ok(());
    };
    if held.clusters[at].pin().as_ref() == Ok(pin) {
        return Ok(());
    }
    held.clusters[at] = held.clusters[at].repinned(pin);
    // The pool follows its roll whether or not this can be written.
    if let Err(why) = crate::poolsetup::keysmade::another_key(config_root, pin, &locked) {
        tracing::warn!("purlis: {why}");
    }
    write(config_root, &held)
}

/// **Pins the cluster pool `name`'s key again on the person's word** (#4495): `pin`, confirmed
/// as `confirmed` says, kept with it.
pub fn keep_cluster_pin_confirmed(
    config_root: &Path,
    name: &str,
    pin: &PoolPin,
    confirmed: clusterpool::Confirmed,
) -> Result<(), Refused> {
    let locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.clusters.iter().position(|pool| pool.name() == name) else {
        return Ok(());
    };
    held.clusters[at] = held.clusters[at].repinned(pin).confirmed_by(confirmed);
    crate::poolsetup::keysmade::another_key(config_root, pin, &locked)?;
    write(config_root, &held)
}

/// **Keeps what the team set for the cluster pool `name`'s limits** (#4287), as its Pool says now:
/// the person's own values stay, and hold to it from the next attempt.
pub fn keep_cluster_team_limits(
    config_root: &Path,
    name: &str,
    team: Option<&serde_json::Value>,
) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(pool) = held.clusters.iter_mut().find(|pool| pool.name == name) else {
        return Ok(());
    };
    let under = pool.chosen.under_team(team);
    if *pool.chosen == under {
        return Ok(());
    }
    *pool.chosen = under;
    write(config_root, &held)
}

/// **Keeps whether the cluster pool `name`'s Pool opts in to minting now** (#4330): a Pool may opt in
/// after it was added. Read only to say whether a chat's repos are sent to the Claim, so it decides
/// nothing the cluster's own policy and operator do not.
///
/// **Answers whether that moved its Notice** (#4442): a Pool that began minting without asking leaves
/// it due, kept here so a window opened later still shows it, and going back to asking takes it
/// away, so the next change shows it again. It holds and refuses nothing.
pub fn keep_cluster_minting(
    config_root: &Path,
    name: &str,
    opted_in: bool,
) -> Result<bool, Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.clusters.iter().position(|pool| pool.name() == name) else {
        return Ok(false);
    };
    if held.clusters[at].mints_in_cluster() == opted_in {
        return Ok(false);
    }
    held.clusters[at] = ClusterPool {
        mint_notice_due: opted_in,
        ..held.clusters[at].clone().minting_in_cluster(opted_in)
    };
    write(config_root, &held)?;
    Ok(true)
}

/// **The person put away the Notice that the cluster pool `name` mints without asking** (#4442).
pub fn put_away_mint_notice(config_root: &Path, name: &str) -> Result<(), Refused> {
    let _locked = lock(config_root);
    let mut held = load(config_root)?;
    let Some(at) = held.clusters.iter().position(|pool| pool.name() == name) else {
        return Ok(());
    };
    if !held.clusters[at].mint_notice_due {
        return Ok(());
    }
    held.clusters[at].mint_notice_due = false;
    write(config_root, &held)
}

/// A cluster pool's row (#3292): `{"name", "kind": "cluster", "kubeconfig", "context", "pool",
/// "namespace", "operatorKey", "cluster", "holds", "owned", "mintInCluster", "mintNoticeDue",
/// "profiles", "keyConfirmed"}`, `keyConfirmed` `pasted` or `made-here` and left out of a pool
/// pinned before purlis kept it (#4495), `cluster` left out only of a pool kept before its cluster was pinned (#3305), `owned`,
/// `mintInCluster` and `mintNoticeDue` `true` alone, left out otherwise (#4071, #4204, #4442), and `profiles` as a Docker
/// pool's, left out where none were chosen (#3819).
fn cluster_pool_to_row(pool: &ClusterPool) -> serde_json::Value {
    let mut row = serde_json::json!({
        "name": pool.name(),
        "kind": CLUSTER,
        "kubeconfig": pool.kubeconfig().display().to_string(),
        "context": pool.context(),
        "pool": pool.pool(),
        "namespace": pool.namespace(),
        "operatorKey": pool.operator().spelled(),
        "holds": pool
            .holds()
            .iter()
            .map(|held| held.display().to_string())
            .collect::<Vec<_>>(),
    });
    if let Some(cluster) = &pool.cluster {
        row["cluster"] = cluster.as_str().into();
    }
    if pool.owned {
        row["owned"] = true.into();
    }
    if pool.mint_in_cluster {
        row["mintInCluster"] = true.into();
    }
    if pool.mint_notice_due {
        row["mintNoticeDue"] = true.into();
    }
    if let Some(profiles) = pool.profiles() {
        row["profiles"] = profiles.into();
    }
    if let Some(confirmed) = pool.confirmed {
        row["keyConfirmed"] = confirmed.word().into();
    }
    pool.chosen.to_row(&mut row);
    pool.chosen.team_to_row(&mut row);
    for refused in &pool.refused_limits {
        refused.to_row(&mut row);
    }
    row
}

/// [`cluster_pool_to_row`]'s row read, exactly those keys, each as it writes them.
fn cluster_pool_from_row(row: &serde_json::Value) -> Option<ClusterPool> {
    let fields = row.as_object()?;
    let known = [
        "name",
        "kind",
        "kubeconfig",
        "context",
        "pool",
        "namespace",
        "operatorKey",
        "cluster",
        "holds",
        "owned",
        "teamLimits",
        "mintInCluster",
        "mintNoticeDue",
        "profiles",
        "keyConfirmed",
    ];
    if fields
        .keys()
        .any(|key| !known.contains(&key.as_str()) && crate::poollimits::of_key(key).is_none())
    {
        return None;
    }
    // A runner's own shape is its team's: no cluster pool's row holds it.
    if crate::poollimits::all()
        .iter()
        .any(|limit| limit.shapes_runner() && fields.contains_key(limit.key))
    {
        return None;
    }
    let (chosen, refused_limits) = crate::poollimits::Chosen::read_row(
        fields,
        crate::poollimits::PoolKind::Cluster,
        fields
            .get("name")
            .and_then(serde_json::Value::as_str)
            .unwrap_or_default(),
    );
    let chosen = chosen.under_team(fields.get("teamLimits"));
    let profiles = match fields.get("profiles") {
        None => None,
        Some(profiles) => Some(profiles_from_row(profiles)?),
    };
    // `true` alone: a mark spelled any other way is no mark, and the row is refused.
    let owned = match fields.get("owned") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    let mint_in_cluster = match fields.get("mintInCluster") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    let mint_notice_due = match fields.get("mintNoticeDue") {
        None => false,
        Some(serde_json::Value::Bool(true)) => true,
        Some(_) => return None,
    };
    // One of its words alone: any other refuses the row.
    let confirmed = match fields.get("keyConfirmed") {
        None => None,
        Some(word) => Some(clusterpool::Confirmed::of_word(word.as_str()?)?),
    };
    let holds = fields
        .get("holds")?
        .as_array()?
        .iter()
        .map(|held| held.as_str().map(std::path::PathBuf::from))
        .collect::<Option<Vec<_>>>()?;
    let text = |key: &str| fields.get(key).and_then(serde_json::Value::as_str);
    // Every key but `cluster` and `owned` is there.
    if known[..7].iter().any(|key| text(key).is_none()) {
        return None;
    }
    let cluster = match fields.get("cluster") {
        None => None,
        Some(cluster) => Some(cluster.as_str()?.to_owned()),
    };
    ClusterPool::held(
        text("name")?,
        Path::new(text("kubeconfig")?),
        text("context")?,
        text("pool")?,
        text("namespace")?,
        OperatorKey::from_spelled(text("operatorKey")?).ok()?,
        cluster,
    )
    .and_then(|pool| pool.holding(holds))
    .map(|pool| ClusterPool {
        owned,
        mint_in_cluster,
        mint_notice_due,
        profiles,
        chosen: Box::new(chosen),
        refused_limits,
        confirmed,
        ..pool
    })
    .ok()
}

/// A cluster runner's row (#3292): `{"name", "pool": "cluster", "namespace", "claim",
/// "claimUid", "requester", "pod", "device", "key", "paired"}`, and a chat's fresh runner's
/// `"chat"`, `"plane"` and `"workspace"` (#3709, #4569), and `"root"` where it names its checkout.
fn cluster_runner_to_row(kept: &ClusterKept) -> serde_json::Value {
    let mut row = serde_json::json!({
        "name": kept.name,
        "pool": CLUSTER,
        "namespace": kept.claimed.namespace,
        "claim": kept.claimed.name,
        "claimUid": kept.claimed.uid,
        "requester": kept.claimed.requester,
        "pod": kept.pod,
        "device": kept.pinned.device,
        "key": crate::runnerlink::hex_of(kept.pinned.key.as_bytes()),
        "paired": kept.paired,
    });
    if let Some(chat) = &kept.chat {
        row["chat"] = serde_json::Value::String(chat.clone());
    }
    if let Some(of) = &kept.of {
        row["plane"] = serde_json::Value::String(of.plane.clone());
        row["workspace"] = serde_json::Value::String(of.workspace.clone());
        if let Some(root) = &of.root {
            row["root"] = serde_json::Value::String(root.clone());
        }
    }
    row
}

/// [`cluster_runner_to_row`]'s row read, exactly those keys, each as it writes them.
fn cluster_runner_from_row(row: &serde_json::Value) -> Option<ClusterKept> {
    let fields = row.as_object()?;
    let chat = match fields.get("chat") {
        Some(chat) => Some(
            chat.as_str()
                .filter(|chat| plain_text(chat) && !chat.is_empty() && chat.len() <= 128)?
                .to_owned(),
        ),
        None => None,
    };
    // A fresh runner names all three, and no other runner any.
    let of = match (fields.get("plane"), fields.get("workspace")) {
        (Some(plane), Some(workspace)) => {
            let plane = plane
                .as_str()
                .filter(|plane| plain_text(plane) && !plane.is_empty() && plane.len() <= 128)?;
            let workspace = workspace
                .as_str()
                .filter(|workspace| crate::contain::workspace_name_ok(workspace))?;
            let root = match fields.get("root") {
                Some(root) => Some(
                    root.as_str()
                        .filter(|root| {
                            plain_text(root) && root.len() <= 4096 && Path::new(root).is_absolute()
                        })?
                        .to_owned(),
                ),
                None => None,
            };
            FreshOf {
                plane: plane.to_owned(),
                workspace: workspace.to_owned(),
                root,
            }
        }
        _ if chat.is_some() => return None,
        (None, None) => return from_kept_row(row, None),
        _ => return None,
    };
    chat?;
    from_kept_row(row, Some(Box::new(of)))
}

/// [`cluster_runner_from_row`], past a fresh runner's own keys.
fn from_kept_row(row: &serde_json::Value, of: Option<Box<FreshOf>>) -> Option<ClusterKept> {
    let fields = row.as_object()?;
    let chat = fields
        .get("chat")
        .and_then(serde_json::Value::as_str)
        .map(str::to_owned);
    let fresh_keys = ["chat", "plane", "workspace", "root"];
    let known = [
        "name",
        "pool",
        "namespace",
        "claim",
        "claimUid",
        "requester",
        "pod",
        "device",
        "key",
        "paired",
    ];
    let mut rest = fields
        .keys()
        .filter(|key| !fresh_keys.contains(&key.as_str()));
    let fresh = fields
        .keys()
        .filter(|key| fresh_keys.contains(&key.as_str()))
        .count();
    if of.is_none() && fresh > 0 {
        return None;
    }
    let own = fields.len() - fresh;
    if own != known.len() || rest.any(|key| !known.contains(&key.as_str())) {
        return None;
    }
    let text = |key: &str| fields.get(key).and_then(serde_json::Value::as_str);
    let name = text("name")?;
    usable_pool_name(name).ok()?;
    let (namespace, claim, uid, pod) = (
        text("namespace")?,
        text("claim")?,
        text("claimUid")?,
        text("pod")?,
    );
    let requester = text("requester")?;
    let named = clusterpool::is_label(namespace)
        && clusterpool::is_subdomain(claim)
        && clusterpool::is_uid(uid)
        && clusterpool::is_subdomain(pod)
        && plain_text(requester)
        && requester.len() <= 512;
    if !named {
        return None;
    }
    let pinned = crate::runnerlink::from_line(
        &serde_json::json!({ "device": text("device")?, "key": text("key")? }).to_string(),
    )
    .ok()?;
    Some(ClusterKept {
        name: name.to_owned(),
        claimed: Claimed {
            namespace: namespace.to_owned(),
            name: claim.to_owned(),
            uid: uid.to_owned(),
            requester: requester.to_owned(),
        },
        pod: pod.to_owned(),
        pinned,
        paired: fields.get("paired")?.as_u64()?,
        chat,
        of,
    })
}

/// A runner's hours not written are said, and change nothing else (#3492).
fn record_hours(written: Result<(), String>) {
    if let Err(why) = written {
        tracing::warn!("purlis: {why}");
    }
}

pub(crate) fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or_default()
}

#[cfg(test)]
pub(crate) mod tests;
