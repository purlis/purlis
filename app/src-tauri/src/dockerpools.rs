// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Settings › This machine › Pools** (#2679, the person's rulings of 2026-10-20): the Docker
//! pools added on this machine, each made, paired and kept as it is added
//! ([`purlis_core::pools::add`]) and removed whole ([`purlis_core::pools::remove`]), unpaired
//! first over a link of its own while its runner answers ([`crate::runnerlinks::unpair`]). Every
//! rule is the core's; this says what is kept and does what the person pressed. The window's
//! alone (`ui::WINDOW_ONLY`): only the person adds or removes a pool, which runs a container on
//! their machine.

use purlis_core::dockerpool::Limits;
#[cfg(unix)]
use purlis_core::dockerpool::Missing;
#[cfg(unix)]
use purlis_core::runners::Pool;
#[cfg(unix)]
use purlis_session_protocol::browsing::LinkFrames;

#[cfg(unix)]
use crate::runnerlinks::{Machine, ToARunner};

/// Why a pool is not kept here: the Docker pool runs on macOS and Linux alone.
#[cfg(not(unix))]
pub(crate) const NOT_HERE: &str = "purlis keeps Docker pools on macOS and Linux only.";

/// A pool's limits, as a row draws them: the CPUs as typed (`2`, `1.5`), memory and `/tmp` in
/// MiB.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolLimitsShown {
    pub cpus: String,
    pub memory_mib: u32,
    pub processes: u32,
    pub tmp_mib: u32,
}

/// One pool, as its row draws it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolRow {
    pub name: String,
    pub image: String,
    /// What its runner is held to: what the person set, and the defaults for the rest.
    pub limits: PoolLimitsShown,
    /// How long its runner is left without a link from this machine before it suspends
    /// itself, as `runners.json` spells it (`24h`, `90m`; #3471).
    pub suspend_after: String,
    /// **The machine its engine is on, where that is another machine** (#6271): its host, as the
    /// person named it. Left out for this machine's own Docker.
    #[specta(optional)]
    pub machine: Option<String>,
    /// **Whether the person said only they, and people they trust with their logins, can sign in
    /// to that machine, as it is pinned** (#6271, ADR 0123 §5). Left out for this machine's own
    /// Docker, which needs no mark.
    #[specta(optional)]
    pub owned: Option<bool>,
    /// **How that machine is pinned** (#6271): `ssh` (its host key) or `tls` (its CA). Left out
    /// for this machine's own Docker.
    #[specta(optional)]
    pub over: Option<String>,
    /// **Its pin, as purlis keeps it** (#6271): handed back with an answer of who can sign in,
    /// which is refused where the machine was trusted again since.
    #[specta(optional)]
    pub pin: Option<String>,
    /// **Whether it warms as a project that uses it opens** (#7866, #7186 Q5): its forward opened
    /// and its engine's pin checked, so the first start skips both. Only a pool reached over SSH
    /// has it; left out for the rest, which have no forward to open.
    #[specta(optional)]
    pub warms_on_open: Option<bool>,
    /// **Its setup is unfinished** (#9925): no chat was seen to start on it, so its
    /// Overview says so. Left out once one has.
    #[specta(optional)]
    pub unfinished: Option<bool>,
    /// **Which of purlis's two images it uses** (#9610): left out for the runner image, which
    /// runs chats, as a team's own image is.
    #[specta(optional)]
    pub image_kind: Option<PoolImageKind>,
    /// **The change of its runner that runs now, or how the last one ended** (#10241): left out
    /// where there was none since the app started.
    #[specta(optional)]
    pub changing: Option<crate::poolchange::PoolChange>,
    /// **What an hour of its runner costs, as the person declared it** (#3491, #10265): left out
    /// where they declared none.
    #[specta(optional)]
    pub price: Option<PoolPrice>,
    /// The most frames a second its runner's browsers are watched at over the link (#3297).
    #[specta(optional)]
    pub frames: Option<u32>,
    /// The widest frame its runner's browsers are watched at over the link, in pixels (#3297).
    #[specta(optional)]
    pub width: Option<u32>,
}

/// **What an hour of a pool's runner costs** (#3491): a decimal as it was typed, and an ISO 4217
/// currency code.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
pub struct PoolPrice {
    pub amount: String,
    pub currency: String,
}

/// **Which of purlis's two images a pool uses** (#9610), as the window says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum PoolImageKind {
    /// purlis's runner image: it runs chats.
    Runner,
    /// purlis's dev-lane image: it runs chats and builds code.
    DevLane,
}

#[cfg(unix)]
impl From<purlis_core::runnerimage::Kind> for PoolImageKind {
    fn from(kind: purlis_core::runnerimage::Kind) -> Self {
        match kind {
            purlis_core::runnerimage::Kind::Runner => Self::Runner,
            purlis_core::runnerimage::Kind::DevLane => Self::DevLane,
        }
    }
}

#[cfg(unix)]
impl From<PoolImageKind> for purlis_core::runnerimage::Kind {
    fn from(kind: PoolImageKind) -> Self {
        match kind {
            PoolImageKind::Runner => Self::Runner,
            PoolImageKind::DevLane => Self::DevLane,
        }
    }
}

/// What the Pools group draws: the pools, and the limits a new pool gets by default.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolsShown {
    pub pools: Vec<PoolRow>,
    pub defaults: PoolLimitsShown,
    /// How long a new pool's runner is left without a link before it suspends itself, by
    /// default: a day (`24h`, #3471).
    pub suspend_after: String,
    /// Whether this machine's pools' runners are shown to be the person's own (D-2050-4): their
    /// engine is a local socket on this machine. A chat moves only to such a pool (#2048).
    #[specta(optional)]
    pub yours: Option<bool>,
    /// The most frames a second a new pool's runner's browsers are watched at over the link, by
    /// default (#3297).
    #[specta(optional)]
    pub frames: Option<u32>,
    /// The widest frame a new pool's runner's browsers are watched at over the link, in pixels,
    /// by default (#3297).
    #[specta(optional)]
    pub width: Option<u32>,
    /// This machine's cluster pools (#3292), each with its runner in a team's cluster.
    #[specta(optional)]
    pub clusters: Option<Vec<crate::clusterpools::ClusterPoolRow>>,
    /// This machine's native SSH hosts (#10266), each a machine that runs chats without Docker.
    #[specta(optional)]
    pub native: Option<Vec<NativeHostRow>>,
}

/// One native SSH host, as its row draws it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NativeHostRow {
    pub name: String,
    /// The machine, spelled `ssh://[user@]host[:port]`.
    pub route: String,
    /// The fingerprint of the host key confirmed for it.
    pub fingerprint: String,
    /// Which of the sandbox's rules its older kernel leaves off, in a sentence (#10268).
    #[specta(optional)]
    pub rules_off: Option<String>,
    /// The older versions of purlis that still run there until their chats end (#10451), in the
    /// order they were followed by a newer one; none where there are none.
    #[specta(optional)]
    pub older: Option<Vec<NativeOlder>>,
}

/// An older version of purlis on a native SSH host, kept there until its chats end (#10451).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NativeOlder {
    pub version: String,
    /// How many chats it waits for, as purlis last found them; none where it has not yet.
    pub chats: Option<u32>,
}

/// A native SSH host as the person typed it (#10266).
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct NativeHostAdding {
    pub name: String,
    /// `ssh://[user@]host[:port]`.
    pub on: String,
    /// The fingerprint of its host key, as the person checked it there.
    pub trust: String,
}

/// The key a machine shows, for the person to check there.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NativeHostKey {
    pub fingerprint: String,
    pub algorithm: String,
    /// The file the machine keeps it in, for the check there.
    pub file: String,
    /// What the person's own ssh knows of it, and what to check, in a sentence or two.
    pub says: String,
}

/// **The host key the machine at `on` shows** (#10266), read by ssh signing in with nothing, for a
/// pool named `name`: a name no new pool may have is refused before the machine is met. The
/// window's alone, as a pool's add is.
#[tauri::command]
#[specta::specta]
pub async fn native_host_key(name: String, on: String) -> Result<NativeHostKey, String> {
    #[cfg(unix)]
    {
        crate::answer("native_host_key", "reading a machine's key", move || {
            crate::nativehosts::key_shown(&config_root()?, &name, &on)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (name, on);
        Err(NOT_HERE.to_owned())
    }
}

/// **Adds a machine reached over SSH that runs chats without Docker** (#10266): purlis is
/// installed there, paired with this desktop and kept by the machine's service manager.
#[tauri::command]
#[specta::specta]
pub async fn add_native_host(adding: NativeHostAdding) -> Result<NativeHostRow, String> {
    #[cfg(unix)]
    {
        crate::answer("add_native_host", "adding a machine", move || {
            crate::nativehosts::add_on(&config_root()?, &adding)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = adding;
        Err(NOT_HERE.to_owned())
    }
}

/// A pool as the person typed it: each limit left empty takes the default.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize, specta::Type)]
pub struct PoolAdding {
    pub name: String,
    pub image: String,
    pub cpus: Option<String>,
    pub memory_mib: Option<u32>,
    pub processes: Option<u32>,
    pub tmp_mib: Option<u32>,
    /// How long its runner is left without a link before it suspends itself, spelled as
    /// `runners.json` spells it (`12h`); empty is a day (#3471).
    pub suspend_after: Option<String>,
    /// The most frames a second its runner's browsers are watched at over the link (#3297).
    pub frames: Option<u32>,
    /// The widest frame its runner's browsers are watched at over the link, in pixels (#3297).
    pub width: Option<u32>,
    /// The machine its engine is on, for a pool on another machine (#6266): Connect's route.
    #[serde(default)]
    pub on: Option<String>,
    /// The fingerprint of the host key trusted at Connect for that machine (#6266).
    #[serde(default)]
    pub trust: Option<String>,
    /// **Which of purlis's two images it is of** (#9610): none is the runner image.
    #[serde(default)]
    pub image_kind: Option<PoolImageKind>,
}

impl PoolAdding {
    /// What the core takes it as: one value for the button and for `purlis pool add` (#4481).
    #[cfg(unix)]
    pub fn asked(&self) -> purlis_core::poolsetup::asked::Asked {
        purlis_core::poolsetup::asked::Asked {
            name: self.name.clone(),
            image: self.image.clone(),
            cpus: self.cpus.clone(),
            memory_mib: self.memory_mib,
            processes: self.processes,
            tmp_mib: self.tmp_mib,
            suspend_after: self.suspend_after.clone(),
            frames: self.frames,
            width: self.width,
            on: self.on.clone(),
            trust: self.trust.clone(),
            // A Podman connection's key file is the one Connect kept with its route (#6269).
            identity: None,
            // A tcp:// machine's files are the ones Connect kept for it (#6267).
            tls: None,
            // The Docker context Connect read the machine from is the one it kept (#6268).
            docker_context: None,
            kind: self.image_kind.map(Into::into).unwrap_or_default(),
        }
    }
}

/// **The runner image a new pool is offered** (the person's ruling of 2026-10-30), by the
/// release that names it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum RunnerImageOffered {
    /// This version's own, as its release names it.
    Ours { image: String },
    /// A newer version's, as the channel's newest release names it: an update of purlis to
    /// `version` is waiting.
    Newer { image: String, version: String },
    /// None: this version's release names none, as a release whose runner image was not built
    /// does.
    NoneNamed,
    /// None: a local build, with no update channel, names none.
    LocalBuild,
}

/// Where a pool's runner stands, as one link to it says.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PoolLink {
    /// It answered with the key pinned at its pairing.
    Linked,
    /// It answered with another key: it is refused, and the window offers to remove it.
    KeyChanged,
    /// Its cluster's Pool names another cluster operator key than the one pinned as the pool was
    /// added (#3292): its runner is refused, and the window offers to remove the pool.
    OperatorKeyChanged,
    /// It did not answer, and why.
    Down { why: String },
    /// **Its machine answers, but refuses** (#7187, Refused): its sign-in, Docker or forwarding
    /// fails, and why. purlis stopped trying on its own; Check pool says what changed.
    Refused { why: String },
    /// **Its machine presents another host key, CA or engine than the pinned one** (#7187, Host
    /// key changed), and why, as a link says it: a security stop, never tried again on its own;
    /// the person says it is all right in the pool's settings.
    HostKeyChanged { why: String },
    /// It suspended itself, a day without a link (#2051): its container is stopped, its home
    /// kept, and the window's next chat there starts it again. A check never wakes it.
    Suspended,
    /// It was removed outside purlis (#4149): Docker has no container of its id, so no link to
    /// it comes back, and the window offers Make the runner again. Whether its home volume, with
    /// its sign-ins, is still there for the runner made again to take them from.
    Removed { home_kept: bool },
    /// Docker points at another engine than the one that made it (#4166): its container may be
    /// there still, so it is not said to be removed and Make the runner again is not offered.
    OnAnotherEngine,
    /// **Its machine's pin no longer holds** (#6270, ADR 0123 §3): another host key, CA or
    /// engine. Nothing is sent there until the person checks it and trusts it again, and removing
    /// the pool forgets it here, leaving its runner there.
    PinChanged { change: Box<PoolPinChanged> },
}

/// **A pool on another machine whose pin no longer holds** (#6270, ADR 0123 §3): what the
/// window's Notice (cause `pool-pin-changed`) says, in the core's words, the same as `purlis pool
/// doctor`'s.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolPinChanged {
    pub pool: String,
    pub host: String,
    /// `key`, `ca` or `engine`.
    pub what: String,
    /// What was pinned, and what the machine shows now: a key's or a CA's SHA-256, or an
    /// engine's id.
    pub pinned: String,
    pub now: String,
    pub title: String,
    pub said: String,
}

impl From<purlis_core::poolsetup::pinchange::PinChange> for PoolPinChanged {
    fn from(change: purlis_core::poolsetup::pinchange::PinChange) -> PoolPinChanged {
        use purlis_core::poolsetup::pinchange::Changed;
        PoolPinChanged {
            what: match change.what {
                Changed::Key => "key",
                Changed::Ca => "ca",
                Changed::Engine => "engine",
            }
            .to_owned(),
            pool: change.pool,
            host: change.host,
            pinned: change.pinned,
            now: change.now,
            title: change.title,
            said: change.said,
        }
    }
}

/// The event a pool's pin found changed, or holding again, raises its Notice on (#6270).
pub const POOL_PIN_CHANGED: &str = "pool-pin-changed";

/// **The pools on another machine whose pin was found changed** (#6270, ADR 0123 §3), each as its
/// Notice says it. It contacts no machine: each was found where a run for the pool was refused,
/// and goes once its pin holds again or the pool is removed. The window's alone
/// (`ui::WINDOW_ONLY`).
#[tauri::command]
#[specta::specta]
pub async fn pools_pin_changed() -> Result<Vec<PoolPinChanged>, String> {
    Ok(purlis_core::poolsetup::pinchange::found_now()
        .into_iter()
        .map(PoolPinChanged::from)
        .collect())
}

/// The event a pool's runner found with no room, or with room again, moves its Notice on (#10752).
pub const POOL_NO_ROOM: &str = "pool-no-room";

/// **A pool whose runner had no room for a send of code or a chat's start** (#10752): what the
/// window's Notice (cause `pool-no-room`) says, in the core's words, the same as why it failed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolNoRoom {
    pub pool: String,
    pub said: String,
    /// Which refusal it was: one put away is drawn again only for a later one.
    pub refusal: u32,
}

/// **The pools that had no room at the last send or start there** (#10752), each as its Notice
/// says it. No runner is asked. The window's alone (`ui::WINDOW_ONLY`).
#[tauri::command]
#[specta::specta]
pub async fn pools_no_room() -> Result<Vec<PoolNoRoom>, String> {
    crate::answer("pools_no_room", "reading the pools with no room", || {
        Ok(purlis_core::poolroom::found_now()
            .into_iter()
            .map(
                |purlis_core::poolroom::NoRoom {
                     pool,
                     said,
                     refusal,
                 }| PoolNoRoom {
                    pool,
                    said,
                    refusal,
                },
            )
            .collect())
    })
    .await
}

/// The event a pool's disk, looked at anew, moves its page, its row and the low disk's Notice on
/// (#10756).
pub const POOL_DISK: &str = "pool-disk";

/// **A pool's disk, as its page says it** (#10756), in the core's words.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolDiskShown {
    pub pool: String,
    /// What is free of how much, and whether that is low, or that it was not read.
    pub free: String,
    /// What holds the rest: the largest first, then what is not known.
    pub rows: Vec<PoolDiskRow>,
    /// Why its runner's half is missing, or is from before.
    pub why: Option<String>,
    /// When its runner last said its half, where it did.
    pub at: Option<String>,
    /// A few words for the pool's line in the list, while its disk is low.
    pub low: Option<String>,
    pub almost_full: bool,
}

/// One kind of what holds a pool's disk.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolDiskRow {
    pub label: String,
    /// Its size, or that it is being measured or was not read.
    pub said: String,
    /// When that was read, where the page's other numbers are newer.
    pub at: Option<String>,
}

/// **A low disk, as its one Notice says it** (#10756): one for each disk, whatever number of pools
/// are on it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolDiskLow {
    /// Every pool on it.
    pub pools: Vec<String>,
    pub said: String,
    pub almost_full: bool,
    /// Its older runners hold the most, so its way out is where each can be removed.
    pub older: bool,
    /// The pool its way out leads to.
    pub pool: String,
    /// Which fall it is: one put away is drawn again only for a later one.
    pub fall: u32,
    /// When what is free was read, where no runner on that disk says it now.
    pub at: Option<String>,
}

/// **The disks of this machine's pools** (#10756).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolsDisk {
    /// Every pool that was looked at.
    pub pools: Vec<PoolDiskShown>,
    /// Each low disk to give a Notice of: none where a pool on it had no room, whose own Notice
    /// ([`pools_no_room`]) says so.
    pub low: Vec<PoolDiskLow>,
}

/// **Each pool's disk as it was looked at last** (#10756, [`crate::pooldisks`]). No runner and no
/// engine is asked. The window's alone (`ui::WINDOW_ONLY`).
#[tauri::command]
#[specta::specta]
pub async fn pools_disk() -> Result<PoolsDisk, String> {
    #[cfg(unix)]
    {
        crate::answer("pools_disk", "reading the pools' disks", || {
            Ok(pools_disk_now())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        Ok(PoolsDisk {
            pools: Vec::new(),
            low: Vec::new(),
        })
    }
}

/// [`pools_disk`], read.
#[cfg(unix)]
fn pools_disk_now() -> PoolsDisk {
    use purlis_core::pooldisk::{self, Low, Row, Shown, Shows};
    let when = |at: Option<u64>| {
        at.and_then(|at| jiff::Timestamp::from_second(i64::try_from(at).ok()?).ok())
            .map(|at| at.to_string())
    };
    let pools = pooldisk::every().into_iter().map(|(pool, shown)| {
        let Shown {
            free,
            rows,
            why,
            at,
            low,
        } = shown;
        PoolDiskShown {
            pool,
            free,
            rows: rows
                .into_iter()
                .map(|Row { label, said, at }| PoolDiskRow {
                    label,
                    said,
                    at: when(at),
                })
                .collect(),
            why,
            at: when(at),
            almost_full: low.as_ref().is_some_and(|low| low.almost_full),
            low: low.map(|low| low.said),
        }
    });
    let low = pooldisk::low_now().into_iter().map(|low| {
        let Low {
            pools,
            said,
            almost_full,
            shows,
            pool,
            fall,
            at,
        } = low;
        PoolDiskLow {
            pools,
            said,
            almost_full,
            older: shows == Shows::OlderRunners,
            pool,
            fall,
            at: when(at),
        }
    });
    PoolsDisk {
        pools: pools.collect(),
        low: low.collect(),
    }
}

/// The event [`pools_sign_in_again`] may answer otherwise on (#10174).
pub const POOL_SIGN_INS_WANTED: &str = "pool-sign-ins-wanted";

/// **The profiles to sign in again on a pool's runner**, by name: since it took another's place
/// (#10174), or since their sign-in there ended (#10438).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolSignInAgain {
    pub pool: String,
    /// The profiles signed in on the runner it replaced.
    pub profiles: Vec<String>,
    /// The profiles whose sign-in on it ended, and none of `profiles`.
    pub ended: Vec<String>,
}

/// **The pools with profiles to sign in again on their runner**: since it took another's place
/// (#10174), as this machine keeps them, or since a sign-in there ended
/// ([`crate::signinsended`], #10438). No runner is asked. The window's alone
/// (`ui::WINDOW_ONLY`).
#[tauri::command]
#[specta::specta]
pub async fn pools_sign_in_again() -> Result<Vec<PoolSignInAgain>, String> {
    crate::answer(
        "pools_sign_in_again",
        "reading the profiles to sign in again",
        move || {
            let config = purlis_core::machine::config_root()
                .ok_or_else(|| "this machine has no config folder".to_owned())?;
            let wanted =
                purlis_core::runners::sign_ins_wanted(&config).map_err(|why| why.to_string())?;
            let pools = purlis_core::runners::pools(&config).map_err(|why| why.to_string())?;
            let clusters =
                purlis_core::runners::cluster_pools(&config).map_err(|why| why.to_string())?;
            let hosts = purlis_core::runners::host_pools(&config).map_err(|why| why.to_string())?;
            let ended = crate::signinsended::on(kept_pools(&pools, &clusters, &hosts));
            Ok(sign_in_again(wanted, ended))
        },
    )
    .await
}

/// Every pool on this machine, of each kind, with the profiles chosen for it where some were.
fn kept_pools<'a>(
    pools: &'a [purlis_core::runners::Pool],
    clusters: &'a [purlis_core::runners::ClusterPool],
    hosts: &'a [purlis_core::runners::HostPool],
) -> impl Iterator<Item = (&'a str, Option<&'a [String]>)> {
    let docker = pools.iter().map(|pool| (pool.name(), pool.profiles()));
    let clusters = clusters.iter().map(|pool| (pool.name(), pool.profiles()));
    let hosts = hosts.iter().map(|pool| (pool.name(), pool.profiles()));
    docker.chain(clusters).chain(hosts)
}

/// One answer for each pool of either: a profile the pool's new runner has yet to be signed in with
/// is named as that alone.
fn sign_in_again(
    wanted: Vec<(String, Vec<String>)>,
    mut ended: std::collections::BTreeMap<String, Vec<String>>,
) -> Vec<PoolSignInAgain> {
    let mut again: Vec<PoolSignInAgain> = wanted
        .into_iter()
        .map(|(pool, profiles)| {
            let mut ended = ended.remove(&pool).unwrap_or_default();
            ended.retain(|name| !profiles.contains(name));
            PoolSignInAgain {
                pool,
                profiles,
                ended,
            }
        })
        .collect();
    again.extend(ended.into_iter().map(|(pool, ended)| PoolSignInAgain {
        pool,
        profiles: Vec::new(),
        ended,
    }));
    again
}

/// **Pool `name`'s pin change, where its machine's pin no longer holds** (#6270): reached as a
/// run for it is, so what it finds is kept for the window too.
#[cfg(unix)]
fn pin_change_of(machine: &Machine, name: &str) -> Option<PoolPinChanged> {
    let pool = purlis_core::runners::pools(&machine.config)
        .ok()?
        .into_iter()
        .find(|pool| pool.name() == name)?;
    let finding = purlis_core::sshroute::pool::docker_of(&machine.docker, &pool).err()?;
    purlis_core::poolsetup::pinchange::of(name, &finding).map(PoolPinChanged::from)
}

/// **A pool whose runner was removed outside purlis** (#4149): what the Notice of a refused
/// start names, with Make the runner again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolRemoved {
    pub name: String,
    /// Its home volume, with its sign-ins, is still there.
    pub home_kept: bool,
}

/// **What Make the runner again did** (#4149): whether the sign-ins of the runner removed
/// outside purlis were carried to the runner made again; where not, its profiles are signed in
/// again.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct MadeAgain {
    pub sign_ins_kept: bool,
    /// What became of the gone runner's home (#4859).
    pub old_home: OldHome,
}

/// **What Make the runner again did with the gone runner's home** (#4859), for the pool's row to
/// say.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum OldHome {
    /// It held no conversation, or was gone too: it was removed.
    Removed,
    /// It holds its chats' conversations, so it is kept, held: Devices offers to bring them back
    /// or discard them.
    Held,
    /// It could not be read, so it is kept, held, all the same.
    Unread,
    /// It is on the engine trusted before, on the pool's other machine (#6270): nothing of it
    /// was read or removed on the engine trusted now, and `purlis pool left-behind` lists it.
    Elsewhere,
}

/// **Which version a pool's runner runs, against this desktop's** (#2749): what its row says
/// when they differ, and whether purlis moves the pool along with the desktop.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolVersion {
    /// The version its runner's `purlis --version` says; none where it could not be read.
    pub runner: Option<String>,
    /// Why it could not be read, in Docker's or purlis's words.
    pub why: Option<String>,
    /// This desktop's version.
    pub desktop: String,
    /// Whether the pool is of purlis's own runner image, which purlis moves to the desktop's
    /// version after an update; a team's own image is never moved.
    pub follows: bool,
    /// How many of its older runners drain: each keeps its chats until they end, then is
    /// removed.
    pub draining: u32,
    /// How many of its older runners are held: each has what its chats left in its home, and stays
    /// with it until the person brings their conversations back or discards them.
    pub held: u32,
    /// Whether this version's release named a runner image, as purlis last found it (#2880):
    /// one that named none leaves the pool where it is, not moving to this version; `None` until purlis has
    /// looked.
    pub named: Option<bool>,
    /// **A newer runner image is available** (#10066): this version's release names an image of
    /// purlis's own other than the pool's. An update keeps a runner that still keeps this build's
    /// runner contract, with its sign-ins, so the pool stays on it until the person presses
    /// Update runner.
    pub newer: bool,
    /// How many chats those older runners still keep, as purlis last found them (#2865).
    pub waiting: u32,
    /// How its runner was made to suspend itself, as its container's command says (#3717): a
    /// runner made before its pool's `suspendAfter` keeps what it was made with. None where it
    /// could not be read.
    #[specta(optional)]
    pub suspends: Option<PoolSuspends>,
    /// **The projects an older runner waits on to bring its work back** (#5461): a draining
    /// runner stays until each has fetched what its chats left there (#5393). Empty where none
    /// waits.
    pub owed: Vec<PoolOwed>,
    /// Why purlis could not read which projects those are, shown safely; none where it could.
    pub owed_why: Option<String>,
    /// **What an older runner holds that bringing its work back does not reach**, as the last
    /// look found it (ruled 2026-11-07), a sentence each, shown safely: a stash, a commit on no
    /// branch, a clone only there, or one whose folder here was removed or renamed, keeps the
    /// runner. Empty where none does.
    pub left: Vec<String>,
    /// **Its older runners kept as they could not be checked for such work** (ruled 2026-11-08),
    /// each by name with what is left of it: the Pools group names each in a line of its own.
    pub not_checked: Vec<PoolNotChecked>,
    /// **Its older runners, each with how it stands** (#10184): the pool's page lists them, and
    /// removes one by hand.
    pub older: Vec<PoolOlder>,
    /// **How many runners on its engine belong to another desktop** (#7192), as a line ("2
    /// runners belong to another desktop"): two desktops can share one remote engine, each with
    /// its own runner of a pool. Only said, never acted on. Left out where there are none or the
    /// engine could not be asked.
    #[specta(optional)]
    pub other_desktops: Option<String>,
}

/// **An older runner of a pool kept unchecked** (ruled 2026-11-08): its name, and what is left of
/// it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolNotChecked {
    pub runner: String,
    pub left: crate::poolfollow::NotChecked,
}

/// **An older runner of a pool, as its page lists it** (#10184).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolOlder {
    pub runner: String,
    pub standing: crate::poolfollow::OlderStanding,
    /// The work it holds that no fetch brings, as the last look found it, a sentence each, shown
    /// safely: what removing it by hand names as lost.
    pub left: Vec<String>,
}

/// **A project an older runner of a pool waits on** (#5461): it still has to bring back what its
/// chats left there, and only an open project does.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolOwed {
    /// The path this machine keeps the project under.
    pub path: String,
    /// What to call it: the directory's own name.
    pub name: String,
    /// When it was last opened on this machine, in seconds since the epoch: `u32`, so it is a
    /// `number` in TypeScript and not a `bigint`.
    pub opened: u32,
    /// Whether it is open in a window now, so it brings the work back on its own.
    pub open_now: bool,
}

/// **How a pool's runner was made to suspend itself** (#3717), which its row says where it is
/// not the pool's own time.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "made", rename_all = "snake_case")]
pub enum PoolSuspends {
    /// It was made before purlis suspended runners (#2051), and never suspends itself.
    Never,
    /// It suspends itself after this long without a link from this machine, spelled as
    /// `runners.json` spells it (`24h`, `90m`).
    After { after: String },
}

#[cfg(unix)]
/// `made`, as a row says it.
pub(crate) fn suspends_shown(made: purlis_core::dockerpool::MadeSuspending) -> PoolSuspends {
    match made {
        purlis_core::dockerpool::MadeSuspending::Never => PoolSuspends::Never,
        purlis_core::dockerpool::MadeSuspending::After(after) => PoolSuspends::After {
            after: after_shown(after),
        },
    }
}

#[cfg(unix)]
/// `limits`, as a row draws them.
pub(crate) fn shown(limits: Limits) -> PoolLimitsShown {
    let (whole, part) = (limits.millicpus() / 1000, limits.millicpus() % 1000);
    let cpus = if part == 0 {
        whole.to_string()
    } else {
        format!("{whole}.{part:03}")
            .trim_end_matches('0')
            .to_owned()
    };
    let mib = |value: u64| u32::try_from(value).unwrap_or(u32::MAX);
    PoolLimitsShown {
        cpus,
        memory_mib: mib(limits.memory_mib()),
        processes: limits.pids(),
        tmp_mib: mib(limits.tmp_mib()),
    }
}

#[cfg(unix)]
fn row(pool: &Pool, unfinished: &std::collections::BTreeSet<String>) -> PoolRow {
    PoolRow {
        unfinished: unfinished.contains(pool.name()).then_some(true),
        name: pool.name().to_owned(),
        image: pool.image().as_str().to_owned(),
        limits: shown(pool.limits()),
        suspend_after: after_shown(pool.suspend_after()),
        machine: pool.remote_engine().map(|remote| remote.host().to_owned()),
        owned: pool.on_another_machine().then(|| pool.owned()),
        over: pool.remote_engine().map(|remote| {
            match remote {
                purlis_core::runners::RemoteEngine::Ssh(_) => "ssh",
                purlis_core::runners::RemoteEngine::Tls(_) => "tls",
            }
            .to_owned()
        }),
        pin: pool
            .remote_engine()
            .map(|remote| remote.pin_json().to_string()),
        warms_on_open: pool.over_ssh().then(|| pool.warms_on_open()),
        image_kind: (pool.image_kind() == purlis_core::runnerimage::Kind::DevLane)
            .then_some(PoolImageKind::DevLane),
        changing: None,
        price: pool.price().map(|price| PoolPrice {
            amount: price.amount().to_owned(),
            currency: price.currency().to_owned(),
        }),
        frames: Some(pool.link_frames().frames),
        width: Some(u32::from(pool.link_frames().width)),
    }
}

/// **The person says who can sign in to the machine of pool `name`, on another machine, as it is
/// pinned** (#6271, ADR 0123 §5): only they, and people they trust with their logins (`owned`),
/// or others might, for `pin`, the pin the window showed. The window's alone (`ui::WINDOW_ONLY`):
/// no chat reaches it. Taken back, every login opted in on the pool is forgotten, so a later mark
/// asks about each again.
#[tauri::command]
#[specta::specta]
pub async fn set_remote_pool_owned(
    planes: tauri::State<'_, crate::planes::Planes>,
    name: String,
    owned: bool,
    pin: String,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        let held = planes.every_held();
        crate::answer("set_remote_pool_owned", "keeping your answer", move || {
            let shown = crate::poolsetuptab::shown_pin(&pin);
            purlis_core::runners::set_remote_owned(&config_root()?, &name, owned, &shown)
                .map_err(|why| why.to_string())?;
            if !owned {
                crate::chatbrowsers::forget_pool_logins_in(&held, &name)?;
            }
            Ok(())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (planes, name, owned, pin);
        Err(NOT_HERE.to_owned())
    }
}

/// **The person turns pool `name`'s warming on open on or off** (#7866, #7186 Q5): on, a project
/// that uses it opening opens its forward and checks its engine's pin; off, nothing reaches its
/// machine until a chat needs it. The window's alone: no chat reaches it.
#[tauri::command]
#[specta::specta]
pub async fn set_pool_warms_on_open(name: String, on: bool) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "set_pool_warms_on_open",
            "keeping your setting",
            move || {
                purlis_core::runners::set_pool_warms_on_open(&config_root()?, &name, on)
                    .map_err(|why| why.to_string())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (name, on);
        Err(NOT_HERE.to_owned())
    }
}

/// **The person declares what an hour of pool `name`'s runner costs, or that they declare none**
/// (#10265, #3491). The window's alone: no chat reaches it.
#[tauri::command]
#[specta::specta]
pub async fn set_pool_price(name: String, price: Option<PoolPrice>) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer("set_pool_price", "keeping your pool's price", move || {
            let price = match price {
                Some(price) => Some(
                    purlis_core::runners::Price::new(&price.amount, &price.currency)
                        .map_err(|why| why.to_string())?,
                ),
                None => None,
            };
            purlis_core::runners::set_pool_price(&config_root()?, &name, price)
                .map_err(|why| why.to_string())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (name, price);
        Err(NOT_HERE.to_owned())
    }
}

/// **The person sets how pool `name`'s browsers are watched over the link** (#10265, #3297): the
/// most frames a second and the widest frame, each back to its default where it is left out. The
/// window's alone: no chat reaches it.
#[tauri::command]
#[specta::specta]
pub async fn set_pool_link_frames(
    name: String,
    frames: Option<u32>,
    width: Option<u32>,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer("set_pool_link_frames", "keeping your setting", move || {
            // One too wide for the store is out of bounds there too, and is refused in its words.
            let width = width.map(|width| u16::try_from(width).unwrap_or(u16::MAX));
            purlis_core::runners::set_pool_link_frames(&config_root()?, &name, frames, width)
                .map_err(|why| why.to_string())
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (name, frames, width);
        Err(NOT_HERE.to_owned())
    }
}

/// How long a runner is left without a link before it suspends, as `runners.json` spells it.
#[cfg(unix)]
fn after_shown(after: std::time::Duration) -> String {
    purlis_core::spelledtime::spelled(after, purlis_core::spelledtime::UP_TO_HOURS)
        .unwrap_or_else(|| format!("{}s", after.as_secs()))
}

#[cfg(unix)]
/// The pool `adding` names, held to the core's rules.
pub fn pool_of(adding: &PoolAdding) -> Result<Pool, String> {
    adding.asked().pool()
}

#[cfg(unix)]
fn config_root() -> Result<std::path::PathBuf, String> {
    purlis_core::machine::config_root()
        .ok_or_else(|| "There is no config home on this machine to keep a pool in.".to_owned())
}

#[cfg(unix)]
/// The pools on `config`.
pub fn pools_on(config: &std::path::Path) -> Result<PoolsShown, String> {
    // What can't be read offers no Finish: the rows still draw.
    let unfinished = purlis_core::poolsetup::unfinished(config).unwrap_or_default();
    Ok(PoolsShown {
        pools: purlis_core::runners::pools(config)
            .map_err(|why| why.to_string())?
            .iter()
            .map(|pool| PoolRow {
                changing: crate::poolchange::of(config, pool.name()),
                ..row(pool, &unfinished)
            })
            .collect(),
        defaults: shown(Limits::default()),
        suspend_after: after_shown(purlis_core::dockerpool::SUSPEND_AFTER),
        yours: Some(crate::poolprofiles::owned().is_ok()),
        frames: Some(LinkFrames::DEFAULT.frames),
        width: Some(u32::from(LinkFrames::DEFAULT.width)),
        clusters: Some(
            purlis_core::runners::cluster_pools(config)
                .map_err(|why| why.to_string())?
                .iter()
                .map(|pool| crate::clusterpools::row(config, pool))
                .collect(),
        ),
        native: Some(crate::nativehosts::rows(config)?),
    })
}

/// **The Docker pools on this machine**, and a new pool's default limits.
#[tauri::command]
#[specta::specta]
pub async fn docker_pools() -> Result<PoolsShown, String> {
    #[cfg(unix)]
    {
        crate::answer("docker_pools", "reading this machine's pools", || {
            pools_on(&config_root()?)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        Err(NOT_HERE.to_owned())
    }
}

/// **Adds a Docker pool on this machine**: its runner is made from the image, confined and held
/// to the pool's limits, paired with this desktop and kept. What fails is taken back.
#[tauri::command]
#[specta::specta]
pub async fn add_docker_pool(adding: PoolAdding) -> Result<PoolRow, String> {
    #[cfg(unix)]
    {
        crate::answer("add_docker_pool", "adding a pool", move || {
            let pool = pool_of(&adding)?;
            let machine = Machine::here(&config_root()?)?;
            add_on(&machine, &pool)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        Err(NOT_HERE.to_owned())
    }
}

#[cfg(unix)]
/// [`add_docker_pool`], on `machine`.
pub fn add_on(machine: &Machine, pool: &Pool) -> Result<PoolRow, String> {
    use purlis_core::driver::{Driver as _, OnDocker};

    let desktop = machine.desktop_made()?.pinned();
    // A pool on another machine is made there, through its own forward (#6266): one that is not
    // reached is said in Pool setup's own words, whole.
    let engine = purlis_core::sshroute::pool::docker_of(&machine.docker, pool)
        .map_err(|finding| purlis_core::poolsetup::connect_said(&finding))?;
    OnDocker::adding(machine.for_drivers(), pool.clone(), engine)
        .prepare(&desktop)
        .map_err(|why| refused_said(&why.to_string()))?;
    // A pool just added has had no chat yet: its setup is unfinished.
    Ok(row(
        pool,
        &std::collections::BTreeSet::from([pool.name().to_owned()]),
    ))
}

/// **What a pool's Remove came to**: removed, with what could not be removed where something
/// stays; or nothing removed because the pool's machine doesn't answer, in Pool setup's words,
/// so the window offers to forget it here ([`forget_docker_pool`]).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum PoolRemoval {
    /// It is gone, or what of it stays is said in `left`.
    Removed { left: Option<String> },
    /// Its machine, `host`, doesn't answer, or presents another key or engine, `why`: nothing
    /// was removed, and nothing was sent. Such a machine is never contacted (#7187, Unreachable,
    /// Host key changed).
    Unreachable { why: String, host: String },
    /// Its machine, `host`, answers and refuses, `why` (#7187, Refused): nothing was removed.
    /// Remove, which cleans the machine, stays offered beside Forget it here, and goes on where
    /// it is asked again.
    Refused { why: String, host: String },
}

/// **Removes the pool `name`**: this desktop is taken out of its runner's peers over a link of
/// its own while the runner answers, then its container and home volume are removed, and the
/// pool with them. What could not be removed is answered, with how to remove it; nothing when
/// all of it is gone. Once it is gone from this machine, the window's links to its runner end, and
/// the chats on them with them ([`links_end_once_gone`]). `elsewhere` is what the person was told
/// before they agreed: that its runner is on an engine Docker no longer reaches, so nothing there
/// goes. Where that is no longer so, or the other way round, nothing is done (#4325).
/// `discarding` names the held runners whose conversations the person was asked about, and agreed
/// to discard with the pool (#4860): a runner held now that it does not name removes nothing.
/// A pool on another machine that doesn't answer is removed not at all: the answer says so, and
/// the window offers to forget it here. One that answers and refuses is offered Remove as well,
/// which goes on where `despite_its_check` says it was asked again (#7187).
#[tauri::command]
#[specta::specta]
pub async fn remove_docker_pool(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    name: String,
    elsewhere: bool,
    discarding: Vec<String>,
    despite_its_check: bool,
) -> Result<PoolRemoval, String> {
    #[cfg(unix)]
    {
        let held = planes.every_held();
        crate::answer("remove_docker_pool", "removing a pool", move || {
            let config = config_root()?;
            // A cluster pool's runner is its claim, deleted through kubectl (#3292).
            let removed = if is_a_cluster_pool(&config, &name)? {
                crate::clusterpools::remove_on(&config, &name)
            } else if crate::nativehosts::is_one(&config, &name)? {
                crate::nativehosts::remove_on(&config, &name)
            } else {
                // On a machine no longer trusted, nothing is sent there: the pool is forgotten
                // here, as the person was told, and its runner stays there (#6270). Whether it
                // is, is decided from the change already found, so this contacts nothing and
                // works once the machine is unreachable too.
                let found = purlis_core::poolsetup::pinchange::found_now();
                if let Some(forgot) =
                    purlis_core::pools::forget_where_untrusted(&config, &name, elsewhere, &found)
                {
                    crate::runnerdispatches::pool_gone(&name);
                    let left = forgot.map_err(|why| refused_said(&why.to_string()))?;
                    let_go_of(&config, &name);
                    return Ok(PoolRemoval::Removed {
                        left: gone_from_here(&app, &held, &config, &name, &left),
                    });
                }
                let machine = Machine::here(&config)?;
                if let Some(unreachable) = unreachable_of(&machine, &name, despite_its_check) {
                    return Ok(unreachable);
                }
                as_the_person_was_told(&machine, &name, elsewhere)?;
                elsewhere_only_from_your_own(&name, elsewhere, crate::poolprofiles::owned)?;
                remove_on(&machine, &name, &discarding)
            };
            if let Some(host) = tauri::Manager::try_state::<crate::sessionhost::SessionHost>(&app) {
                links_end_once_gone(&host.connection(), &config, &name, false);
            }
            // A removed pool keeps no login opt-in, which is kept on disk now (#7190): a store
            // that could not take one out is said with what stays, and it no longer applies.
            if removed.is_ok()
                && let Ok(browsers) = crate::browsers::browsers(&app)
            {
                browsers.pool_gone(&name);
            }
            removed.map(|left| {
                let logins = crate::chatbrowsers::forget_pool_logins_in(&held, &name).err();
                its_code_notes_go(&held, &name);
                PoolRemoval::Removed {
                    left: said_together([left, logins]),
                }
            })
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, planes, name, elsewhere, discarding, despite_its_check);
        Err(NOT_HERE.to_owned())
    }
}

/// **Forgets pool `name` on this machine without contacting its machine**: the window's Forget it
/// here, offered where Remove found that machine doesn't answer. Its runners stay there, and the
/// answer says what stays and the commands that remove it there. Refused for a pool on this
/// machine's Docker, which is removed, never only forgotten.
#[tauri::command]
#[specta::specta]
pub async fn forget_docker_pool(
    app: tauri::AppHandle,
    planes: tauri::State<'_, crate::planes::Planes>,
    name: String,
) -> Result<Option<String>, String> {
    #[cfg(unix)]
    {
        let held = planes.every_held();
        crate::answer("forget_docker_pool", "forgetting a pool", move || {
            let config = config_root()?;
            let host = tauri::Manager::try_state::<crate::sessionhost::SessionHost>(&app)
                .map(|host| host.connection());
            forget_on(
                &config,
                &name,
                &held,
                crate::browsers::browsers(&app).as_deref(),
                host.as_deref(),
            )
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, planes, name);
        Err(NOT_HERE.to_owned())
    }
}

/// **[`forget_docker_pool`] under `config`, as the window does it**: pool `name` forgotten here,
/// and let go of by the window, its `browsers` first and then `connection`'s links to it. What
/// stays, as the window says it; `None` where nothing does. The behaviour suite forgets a pool
/// through here (#7816).
#[cfg(unix)]
pub(crate) fn forget_on(
    config: &std::path::Path,
    name: &str,
    held: &[std::sync::Arc<crate::planes::Held>],
    browsers: Result<&crate::browsers::WindowBrowsers, &String>,
    connection: Option<&crate::hostedsessions::Connection>,
) -> Result<Option<String>, String> {
    let left = forgotten_here(config, name)?;
    Ok(let_go_here(held, browsers, connection, config, name, &left))
}

/// [`forget_docker_pool`] under `config`, before the window lets go of the pool: forgotten, and
/// [`let_go_of`]. What stays on its machine, as the core says it.
#[cfg(unix)]
fn forgotten_here(
    config: &std::path::Path,
    name: &str,
) -> Result<Vec<purlis_core::pools::LeftThere>, String> {
    let left = purlis_core::pools::forget_untrusted(config, name);
    // The core may forget the pool and still fail: what was let for it ends either way.
    crate::runnerdispatches::pool_gone(name);
    let left = left.map_err(|why| refused_said(&why.to_string()))?;
    let_go_of(config, name);
    Ok(left)
}

/// **Pool `name`, forgotten here without contacting its machine, is let go of under `config`**:
/// the projects that ran their chats on it unmarked (#2846), and nothing of it waiting on chats
/// (#2865). Both ways of forgetting it come here, the pin-changed Remove's and Forget it here.
#[cfg(unix)]
fn let_go_of(config: &std::path::Path, name: &str) {
    // What chats were let do on a pool of this name ends with it (#9677).
    crate::runnerdispatches::pool_gone(name);
    crate::notheld::recheck(config);
    crate::poolfollow::forget_waiting(config, name);
}

/// **The window lets go of pool `name`, forgotten here**: the login opt-ins given on it in every
/// project held (#2050), and its links, with the chats on them. What stays, `left`, said safely;
/// `None` where nothing does.
#[cfg(unix)]
fn gone_from_here(
    app: &tauri::AppHandle,
    held: &[std::sync::Arc<crate::planes::Held>],
    config: &std::path::Path,
    name: &str,
    left: &[purlis_core::pools::LeftThere],
) -> Option<String> {
    let host = tauri::Manager::try_state::<crate::sessionhost::SessionHost>(app)
        .map(|host| host.connection());
    let_go_here(
        held,
        crate::browsers::browsers(app).as_deref(),
        host.as_deref(),
        config,
        name,
        left,
    )
}

/// What was sent to pool `name` is noted in no project open here any more (#9793).
#[cfg(unix)]
fn its_code_notes_go(held: &[std::sync::Arc<crate::planes::Held>], name: &str) {
    let roots: Vec<&std::path::Path> = held.iter().map(|project| project.root()).collect();
    crate::runnercode::pool_gone(&roots, name);
}

/// [`gone_from_here`], given the window's `browsers` and the `connection` to its host.
#[cfg(unix)]
fn let_go_here(
    held: &[std::sync::Arc<crate::planes::Held>],
    browsers: Result<&crate::browsers::WindowBrowsers, &String>,
    connection: Option<&crate::hostedsessions::Connection>,
    config: &std::path::Path,
    name: &str,
    left: &[purlis_core::pools::LeftThere],
) -> Option<String> {
    let logins_kept = crate::chatbrowsers::forget_pool_logins_in(held, name).err();
    its_code_notes_go(held, name);
    // Its browsers first, while their links stand: each is stopped on its machine where that
    // answers, and one it did not answer for is listed as left there (#7187 item 6).
    let browsers_left = match browsers {
        Ok(browsers) => crate::browsers::left_on_the_machine(browsers.end_on_forgotten(name).left),
        Err(why) => {
            tracing::warn!("purlis: the browsers on forgotten pool {name} were not ended: {why}");
            None
        }
    };
    if let Some(connection) = connection {
        links_end_once_gone(connection, config, name, true);
    }
    // What stays, said together: a login opt-in the store could not take out is one of them.
    said_together([stays_said(left), browsers_left, logins_kept])
}

/// **What stays on the machine of a pool forgotten here, as the window says it** (#7873); `None`
/// where nothing does. Each part from elsewhere (the machine's name, the runner's, its container
/// and volume) is shown safely on its own, up to [`MOST_PART_SHOWN`]
/// ([`crate::devices::shown_safely_within`]), and the sentence is made of the parts so shown: it
/// is never cut as a whole, and no part purlis keeps is long enough to be cut, so the machine's
/// name and the commands that remove what stays there are always whole in it.
fn stays_said(left: &[purlis_core::pools::LeftThere]) -> Option<String> {
    let safe = |text: &str| crate::devices::shown_safely_within(text, MOST_PART_SHOWN);
    let shown: Vec<purlis_core::pools::LeftThere> = left
        .iter()
        .map(|one| purlis_core::pools::LeftThere {
            runner: safe(&one.runner),
            container: safe(&one.container),
            volume: safe(&one.volume),
            host: safe(&one.host),
        })
        .collect();
    (!shown.is_empty()).then(|| purlis_core::pools::LeftThere::all_said(&shown))
}

/// The most characters of one part of Forget's answer the window is shown ([`stays_said`]): a
/// machine's name, the longest part, is at most 253 characters, as a route holds it (a DNS name's
/// limit); a container's id is 64, and a runner's name and its volume's fewer than this.
const MOST_PART_SHOWN: usize = 253;

/// What stays after a pool is removed or forgotten, said as one: each line there is, one after
/// the other; none where there is none.
fn said_together(lines: impl IntoIterator<Item = Option<String>>) -> Option<String> {
    lines
        .into_iter()
        .flatten()
        .reduce(|all, one| format!("{all} {one}"))
}

/// **Remove of pool `name` where its machine doesn't answer**: nothing is removed, and the window
/// offers to forget it here. `None` for a pool on this machine, or one whose machine answers.
#[cfg(unix)]
fn unreachable_of(machine: &Machine, name: &str, despite_its_check: bool) -> Option<PoolRemoval> {
    let pools = purlis_core::runners::pools(&machine.config).ok()?;
    let pool = pools.iter().find(|pool| pool.name() == name)?;
    let host = pool.remote_engine()?.host().to_owned();
    let finding = purlis_core::sshroute::pool::docker_of(&machine.docker, pool).err()?;
    let said = unreachable_said(&host, &finding);
    // Asked again by the person after it said the machine answers: Remove goes on as it did
    // before (#7122, #7139). A machine that does not answer is never gone on to.
    if despite_its_check && matches!(said, PoolRemoval::Refused { .. }) {
        return None;
    }
    Some(said)
}

/// [`unreachable_of`], once the machine `host` was found: whatever it found, for Remove can
/// reach nothing of a pool that is not reachable, whether the machine doesn't answer, refuses
/// the sign-in, Docker or forwarding, or presents another key or engine (#7187: Forget works in
/// every state).
#[cfg(unix)]
fn unreachable_said(host: &str, finding: &purlis_core::sshroute::connect::Finding) -> PoolRemoval {
    let why = crate::devices::shown_safely(&purlis_core::poolsetup::connect_said(finding));
    let host = host.to_owned();
    // Refused is a machine that answers and says no: not one that is silent, and not one whose
    // key or engine changed, which nothing is sent to.
    if finding.remote_state() == purlis_core::sshroute::connect::RemoteState::Refused {
        PoolRemoval::Refused { why, host }
    } else {
        PoolRemoval::Unreachable { why, host }
    }
}

/// Refused, with nothing done, where what Remove would do to pool `name` is no longer what the
/// person agreed to: Docker moved since they were asked, or the row had not said yet (#4325).
#[cfg(unix)]
fn as_the_person_was_told(machine: &Machine, name: &str, elsewhere: bool) -> Result<(), String> {
    let docker = machine.for_pool(name)?.docker;
    if purlis_core::pools::on_another_engine(&machine.config, &docker, name) == elsewhere {
        return Ok(());
    }
    Err(format!(
        "Docker's engine is not what pool {name}'s row said when you were asked, so nothing was \
         removed. Look at its row, and remove it again."
    ))
}

/// Refused, with nothing done, where pool `name` is being forgotten from an engine other than the
/// one that made it, and the engine Docker talks to now is not shown to be the person's own:
/// another engine's answer is what says the pool's runner is elsewhere, so it must be one to trust.
#[cfg(unix)]
fn elsewhere_only_from_your_own(
    name: &str,
    elsewhere: bool,
    owned: impl FnOnce() -> Result<std::path::PathBuf, String>,
) -> Result<(), String> {
    if !elsewhere {
        return Ok(());
    }
    owned().map(|_| ()).map_err(|why| {
        format!(
            "Pool {name} was not removed: Docker is not using an engine shown to be yours ({why}). \
             Point Docker back at the engine on this machine, and remove it again."
        )
    })
}

/// **The pool `name`, as a removal left it**: gone from `config`, the window's links to its runner
/// end. One whose runner could not be removed is still kept, and its chats with it. Where that
/// cannot be read, the links end: a chat lost is better than a link kept to a pool removed.
#[cfg(unix)]
fn links_end_once_gone(
    connection: &crate::hostedsessions::Connection,
    config: &std::path::Path,
    name: &str,
    forgotten: bool,
) {
    let read =
        purlis_core::runners::pool_names(config).map(|pools| pools.iter().any(|pool| pool == name));
    match read {
        Ok(true) => {}
        Ok(false) => {
            crate::poolstatus::kept().forget(name);
            connection.pool_removed(name, forgotten);
        }
        Err(why) => {
            tracing::warn!("purlis: what this machine keeps of its pools was not read: {why}");
            connection.links_to_pool_end(name);
        }
    }
}

#[cfg(unix)]
/// [`remove_docker_pool`], on `machine`, discarding the held runners `discarding` names.
pub fn remove_on(
    machine: &Machine,
    name: &str,
    discarding: &[String],
) -> Result<Option<String>, String> {
    // Each runner of the pool is unpaired over a link to it, a draining one too (#2749).
    let unpair = |kept: &purlis_core::runners::Kept| {
        let to = ToARunner::of_kept(machine, kept)?;
        crate::runnerlinks::unpair(&to)
    };
    let docker = machine.for_pool(name)?.docker;
    let removed = purlis_core::pools::remove_discarding(
        &machine.config,
        &docker,
        name,
        Some(&unpair),
        discarding,
    );
    // The core may forget the pool and still fail: what was let for it ends either way.
    crate::runnerdispatches::pool_gone(name);
    let removed = removed.map_err(|why| refused_said(&why.to_string()))?;
    // The projects that ran their chats on it run them on no pool now: their marks go (#2846).
    crate::notheld::recheck(&machine.config);
    // Nothing of it waits on chats any more (#2865).
    crate::poolfollow::forget_waiting(&machine.config, name);
    // Its engine may be reached through no other pool, so its image goes now (#10755).
    crate::poolfollow::unused_images_go(&machine.config, &docker);
    Ok(left_said(removed.and_then(|removed| removed.left())))
}

/// **Whether the pool `name`'s runner answers with the key pinned for it**: one link, made and
/// let go of.
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_link(name: String) -> Result<PoolLink, String> {
    #[cfg(unix)]
    {
        crate::answer("docker_pool_link", "asking a pool's runner", move || {
            let config = config_root()?;
            if is_a_cluster_pool(&config, &name)? {
                return crate::clusterpools::link_on(&config, &name);
            }
            if crate::nativehosts::is_one(&config, &name)? {
                return crate::nativehosts::link_on(&config, &name);
            }
            let machine = Machine::here(&config)?;
            let kept = purlis_core::runners::runner_for(&machine.config, &name)
                .map_err(|why| why.to_string())?;
            // A pool on another machine whose forward or pin doesn't hold is down, saying why;
            // one whose pin changed says what changed (#6270).
            let machine = match machine.for_pool(&name) {
                Ok(machine) => machine,
                Err(why) => {
                    return Ok(match pin_change_of(&machine, &name) {
                        Some(change) => PoolLink::PinChanged {
                            change: Box::new(change),
                        },
                        None => PoolLink::Down { why },
                    });
                }
            };
            match machine.running(&kept) {
                // One that stopped on a full disk says so, not that it suspended (#6205).
                Ok(false) => {
                    return Ok(machine
                        .docker
                        .stopped_on_a_full_disk(&kept.made)
                        .map_or(PoolLink::Suspended, |why| PoolLink::Down { why }));
                }
                Ok(true) => {}
                // Docker has no container of its id: removed outside purlis (#4149).
                Err(_) => match machine.docker.missing(&kept.made, kept.engine.as_deref()) {
                    Ok(Some(Missing::Removed(gone))) => {
                        return Ok(PoolLink::Removed {
                            home_kept: gone.home_kept,
                        });
                    }
                    Ok(Some(Missing::OnAnotherEngine)) => {
                        return Ok(PoolLink::OnAnotherEngine);
                    }
                    Ok(None) | Err(_) => {}
                },
            }
            crate::runnerlinks::link_state(&ToARunner::of_kept(&machine, &kept)?)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        Err(NOT_HERE.to_owned())
    }
}

/// **The Docker pools whose runner was removed outside purlis** (#4149): Docker has no
/// container of its id. What a refused start's Notice offers to make again; a pool whose Docker
/// does not answer is not among them.
#[tauri::command]
#[specta::specta]
pub async fn docker_pools_removed() -> Result<Vec<PoolRemoved>, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "docker_pools_removed",
            "asking which pools' runners were removed",
            move || removed_on(&Machine::here(&config_root()?)?),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        Err(NOT_HERE.to_owned())
    }
}

#[cfg(unix)]
/// [`docker_pools_removed`], on `machine`.
pub fn removed_on(machine: &Machine) -> Result<Vec<PoolRemoved>, String> {
    let pools = purlis_core::runners::pools(&machine.config).map_err(|why| why.to_string())?;
    Ok(pools
        .iter()
        .filter_map(|pool| {
            let kept = purlis_core::runners::runner_for(&machine.config, pool.name()).ok()?;
            match machine
                .for_pool(pool.name())
                .ok()?
                .docker
                .missing(&kept.made, kept.engine.as_deref())
                .ok()??
            {
                Missing::Removed(gone) => Some(PoolRemoved {
                    name: pool.name().to_owned(),
                    home_kept: gone.home_kept,
                }),
                Missing::OnAnotherEngine => None,
            }
        })
        .collect())
}

/// **Make the runner again** (#4149): the pool `name`'s runner, removed outside purlis, made
/// again from the pool's own image and limits, with the sign-ins of its home where that is still
/// there, and paired. The window then has it keep the pool's profiles, as after Add a pool. Refused for
/// a runner Docker still has, which resumes as it is. The chats of the runner it replaces do not
/// exist on the new one, so the window's links to it end and each says it ended (#4168).
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_make_again(
    app: tauri::AppHandle,
    name: String,
) -> Result<MadeAgain, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "docker_pool_make_again",
            "making a pool's runner again",
            move || {
                let config = config_root()?;
                let _changing = being_remade(&config, &name)?;
                let made = make_again_on(&Machine::here(&config)?, &name)?;
                if let Some(host) =
                    tauri::Manager::try_state::<crate::sessionhost::SessionHost>(&app)
                {
                    host.connection().links_to_gone_runners_end(&config);
                }
                Ok(made)
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, name);
        Err(NOT_HERE.to_owned())
    }
}

#[cfg(unix)]
/// [`docker_pool_make_again`], on `machine`.
pub fn make_again_on(machine: &Machine, name: &str) -> Result<MadeAgain, String> {
    let desktop = machine.desktop()?.pinned();
    let docker = machine.for_pool(name)?.docker;
    let again = purlis_core::pools::make_again(&machine.config, &docker, name, &desktop)
        .map_err(|why| refused_said(&why.to_string()))?;
    Ok(MadeAgain {
        sign_ins_kept: again.sign_ins_kept,
        old_home: match again.old_home {
            purlis_core::pools::OldHome::Removed => OldHome::Removed,
            purlis_core::pools::OldHome::Held => OldHome::Held,
            purlis_core::pools::OldHome::Unread => OldHome::Unread,
            purlis_core::pools::OldHome::Elsewhere => OldHome::Elsewhere,
        },
    })
}

/// **Pool `name`'s runner is being made again, of the image it is of**, for as long as this is
/// held, so no kind change and no update runs over it (#10241). Refused while one of those runs.
#[cfg(unix)]
fn being_remade(
    config: &std::path::Path,
    name: &str,
) -> Result<crate::poolchange::Changing, String> {
    use crate::poolchange::{Changing, Told};
    let kind = crate::poolsetuptab::kind_of(config, name);
    let changing = Changing::begin(config, name, kind.into(), Told::Caller)?;
    changing.making();
    Ok(changing)
}

/// **Replaces pool `name`'s runner, as the person pressed** (#4286, Q13): one of the pool's limits
/// as they stand is made beside it, new chats start there, and the old one's chats carry on on it
/// until they end. Nothing happens where no change waits. The window's alone: a chat only proposes
/// a limit, through the edit ask (Q6), and never replaces a runner.
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_replace_runner(app: tauri::AppHandle, name: String) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "docker_pool_replace_runner",
            "replacing a pool's runner",
            move || {
                let config = config_root()?;
                let _changing = being_remade(&config, &name)?;
                let machine = Machine::here(&config)?;
                let replaced = replace_on(
                    &machine,
                    &name,
                    &|to| crate::runnerlinks::chats_on(to),
                    &|to| crate::runnerlinks::left_on(to, &machine.config),
                    &crate::runnerlinks::repos_held_on,
                );
                crate::poolfollow::links_to_gone_runners_end(&app, &config);
                replaced
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, name);
        Err(NOT_HERE.to_owned())
    }
}

/// [`docker_pool_replace_runner`]'s work on `machine`. The old runner is asked what keeps it
/// through `chats_on`, `left_on` and `held_on`, as [`crate::poolfollow::drain_pool`] asks it.
#[cfg(unix)]
fn replace_on(
    machine: &Machine,
    name: &str,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> Result<(), String> {
    let desktop = machine.desktop()?.pinned();
    let docker = machine.for_pool(name)?.docker;
    purlis_core::pools::replace(&machine.config, &docker, name, &desktop)
        .map_err(|why| refused_said(&why.to_string()))?;
    crate::poolfollow::drain_as_the_change_ends(machine, name, chats_on, left_on, held_on);
    Ok(())
}

/// **Removes the held runner `runner`, as the person pressed**: a draining runner kept for its
/// chats' conversations, and what its chats left in its home with it
/// ([`purlis_core::pools::remove_held`]). The window's alone: nothing else ends what a held runner
/// keeps. What is left of it is said.
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_remove_held_runner(
    app: tauri::AppHandle,
    runner: String,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "docker_pool_remove_held_runner",
            "removing a held runner",
            move || {
                let machine = Machine::here(&config_root()?)?;
                let kept = purlis_core::runners::named(&machine.config, &runner)
                    .map_err(|why| refused_said(&why.to_string()))?
                    .ok_or_else(|| format!("No runner {runner} is on this machine."))?;
                let to = crate::runnerlinks::ToARunner::of_kept(&machine, &kept)?;
                let unpair = |_: &purlis_core::runners::Kept| crate::runnerlinks::unpair(&to);
                let docker = machine.for_pool(kept.pool())?.docker;
                let turn = crate::poolfollow::turn_with(&machine.config, kept.pool(), &runner);
                let _turn = turn
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                let removed = purlis_core::pools::remove_held(
                    &machine.config,
                    &docker,
                    &runner,
                    Some(&unpair),
                )
                .map_err(|why| refused_said(&why.to_string()))?;
                if removed.forgotten {
                    crate::poolfollow::forget_waiting_on(&machine.config, kept.pool(), &runner);
                    if let Some(host) =
                        tauri::Manager::try_state::<crate::sessionhost::SessionHost>(&app)
                    {
                        host.connection().links_to_gone_runners_end(&machine.config);
                    }
                }
                crate::poolfollow::unused_images_go(&machine.config, &docker);
                removed.left().map_or(Ok(()), Err)
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, runner);
        Err(NOT_HERE.to_owned())
    }
}

/// **Lets the older runner `runner` go, as the person pressed Let it go in Devices** (the
/// person's ruling of 2026-11-07): a draining runner the drain keeps for work no fetch brings
/// here, removed with that work ([`crate::poolfollow::let_go`]), only where all it holds now is
/// among what the person was `shown`. Its pool and the pool's runner now are untouched. The window's alone, as removing a held runner is. Why not, where it does
/// not go.
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_let_runner_go(
    app: tauri::AppHandle,
    runner: String,
    shown: Vec<String>,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "docker_pool_let_runner_go",
            "letting an older runner go",
            move || {
                let machine = Machine::here(&config_root()?)?;
                crate::poolfollow::let_go(
                    &machine,
                    &runner,
                    &shown,
                    &|to| crate::runnerlinks::chats_on(to),
                    &|to| crate::runnerlinks::left_on(to, &machine.config),
                )?;
                if let Some(host) =
                    tauri::Manager::try_state::<crate::sessionhost::SessionHost>(&app)
                {
                    host.connection().links_to_gone_runners_end(&machine.config);
                }
                Ok(())
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, runner, shown);
        Err(NOT_HERE.to_owned())
    }
}

/// **Removes the older runner `runner`, as the person pressed Remove… on its pool's page**
/// (#10184), whatever its state ([`crate::poolfollow::remove_older`]): with the work in `shown`
/// that no fetch brings, and, where the ask said it could not be checked (`unchecked`), with
/// whatever it holds. Where its home holds its chats' conversations nothing is removed until it is
/// asked again, `discarding` them. The window's alone, as removing a held runner is. Why not,
/// where it stays.
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_remove_older_runner(
    app: tauri::AppHandle,
    runner: String,
    shown: Vec<String>,
    unchecked: bool,
    discarding: bool,
) -> Result<crate::poolfollow::OlderRemoval, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "docker_pool_remove_older_runner",
            "removing an older runner",
            move || {
                let machine = Machine::here(&config_root()?)?;
                let came = crate::poolfollow::remove_older(
                    &machine,
                    &runner,
                    &crate::poolfollow::Asked {
                        shown: &shown,
                        unchecked,
                        discarding,
                    },
                    &|to| crate::runnerlinks::chats_on(to),
                    &|to| crate::runnerlinks::left_on(to, &machine.config),
                    &crate::runnerlinks::unpair,
                )?;
                if let Some(host) =
                    tauri::Manager::try_state::<crate::sessionhost::SessionHost>(&app)
                {
                    host.connection().links_to_gone_runners_end(&machine.config);
                }
                Ok(came)
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, runner, shown, unchecked, discarding);
        Err(NOT_HERE.to_owned())
    }
}

/// **Brings back the held runner `runner`'s conversations to its pool's runner, as the person
/// pressed** (#4633, ruled 2026-11-02), and then removes it, once none is left behind
/// ([`purlis_core::pools::bring_back`]). The window's alone, as removing one is. What stopped
/// it, or what is left of it, is said.
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_bring_back_held_runner(
    app: tauri::AppHandle,
    runner: String,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        crate::answer(
            "docker_pool_bring_back_held_runner",
            "bringing back a held runner's conversations",
            move || {
                let machine = Machine::here(&config_root()?)?;
                let kept = purlis_core::runners::named(&machine.config, &runner)
                    .map_err(|why| refused_said(&why.to_string()))?
                    .ok_or_else(|| format!("No runner {runner} is on this machine."))?;
                let to = crate::runnerlinks::ToARunner::of_kept(&machine, &kept)?;
                let unpair = |_: &purlis_core::runners::Kept| crate::runnerlinks::unpair(&to);
                let docker = machine.for_pool(kept.pool())?.docker;
                let turn = crate::poolfollow::turn_with(&machine.config, kept.pool(), &runner);
                let _turn = turn
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                // A look carried them while this waited its turn (#10753): that is what was asked.
                if !still_held(&machine, &runner)? {
                    return Ok(());
                }
                let bring_back = || {
                    purlis_core::pools::bring_back(&machine.config, &docker, &runner, Some(&unpair))
                        .map_err(|why| refused_said(&why.to_string()))
                };
                let mut brought = bring_back()?;
                // The pool's runner may not keep their profile yet: it does now, where it can.
                if !brought.no_place.is_empty()
                    && crate::poolprofiles::kept_for_a_carry(
                        &machine.config,
                        kept.pool(),
                        &brought.no_place,
                    )
                {
                    brought = bring_back()?;
                }
                let Some(removed) = brought.removed else {
                    return Err(left_behind_said(
                        &runner,
                        brought.found,
                        brought.left,
                        brought.seen,
                    ));
                };
                if removed.forgotten {
                    crate::poolfollow::forget_waiting_on(&machine.config, kept.pool(), &runner);
                    if let Some(host) =
                        tauri::Manager::try_state::<crate::sessionhost::SessionHost>(&app)
                    {
                        host.connection().links_to_gone_runners_end(&machine.config);
                    }
                }
                crate::poolfollow::unused_images_go(&machine.config, &docker);
                removed.left().map_or(Ok(()), Err)
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, runner);
        Err(NOT_HERE.to_owned())
    }
}

/// Whether `runner` is still a draining runner that waits for its conversations, as Devices shows
/// it: noted held, or as a look will note it. One Docker says nothing of may be.
#[cfg(unix)]
fn still_held(machine: &Machine, runner: &str) -> Result<bool, String> {
    let kept = purlis_core::runners::named(&machine.config, runner)
        .map_err(|why| refused_said(&why.to_string()))?
        .filter(|kept| kept.draining);
    Ok(kept.is_some_and(|kept| {
        kept.held
            || machine.ran(&kept).map_or(true, |ran| {
                purlis_core::pools::drain_look(&kept, ran) == purlis_core::pools::DrainLook::Held
            })
    }))
}

/// What the window says when `left` of the `found` files of the held runner `runner`'s
/// conversations stayed where they were, `seen` of them opencode's, so it is kept (#4633).
#[cfg(unix)]
fn left_behind_said(runner: &str, found: u32, left: u32, seen: u32) -> String {
    let files = |n: u32| {
        if n == 1 {
            "1 file".to_owned()
        } else {
            format!("{n} files")
        }
    };
    let opencode = if seen == 0 {
        String::new()
    } else {
        format!(
            " {} of them opencode's, which stay where they are.",
            files(seen)
        )
    };
    format!(
        "{} of {} of its chats' conversations came back. purlis keeps runner {runner} with the \
         {} left.{opencode} Discard them to remove it.",
        files(found.saturating_sub(left)),
        files(found),
        files(left),
    )
}

/// **Which version the pool `name`'s runner runs, against this desktop's** (#2749).
#[tauri::command]
#[specta::specta]
pub async fn docker_pool_version(
    planes: tauri::State<'_, crate::planes::Planes>,
    name: String,
) -> Result<PoolVersion, String> {
    #[cfg(unix)]
    {
        let open = planes.roots_open();
        crate::answer(
            "docker_pool_version",
            "asking a pool's runner its version",
            move || version_on(&Machine::here(&config_root()?)?, &name, &open),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = planes;
        Err(NOT_HERE.to_owned())
    }
}

/// **The runner image a new pool is offered** (the person's ruling of 2026-10-30): what the Add
/// a pool dialog's Image box shows, and what a pool added with the box empty is made from.
/// Refused, in the updater's words, where it could not be read or was not signed as a release
/// signs it.
/// `kind` is which of purlis's two images (#9610): a pool that builds code is offered the dev-lane
/// image, and none where the release names none.
#[tauri::command]
#[specta::specta]
pub async fn runner_image_of_this_version(
    app: tauri::AppHandle,
    kind: PoolImageKind,
) -> Result<RunnerImageOffered, String> {
    #[cfg(unix)]
    {
        crate::poolfollow::image_offered_as(&app, kind.into()).await
    }
    #[cfg(not(unix))]
    {
        let _ = (app, kind);
        Err(NOT_HERE.to_owned())
    }
}

/// **The person changes which of purlis's two images pool `name` uses** (#9610): a runner of
/// this version's image of `kind` is made beside its runner, new chats start there, and the old
/// runner keeps its chats until they end, then drains as after an update
/// ([`purlis_core::pools::change_kind`]). Not made where the release names no such image, nor
/// for a team's own image. The window's alone: no chat reaches it.
///
/// **It answers once the change has begun** (#10241): the image's download can take minutes on
/// another machine's engine, so it goes on in the background, and the pool's row says where it
/// has got to and how it ended ([`PoolRow::changing`]). Refused while another change of the
/// pool's runner runs.
#[tauri::command]
#[specta::specta]
pub async fn set_docker_pool_image_kind(
    app: tauri::AppHandle,
    name: String,
    kind: PoolImageKind,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        use crate::poolchange::{Changing, Told};
        let pool = name.clone();
        let (config, changing) = crate::answer(
            "set_docker_pool_image_kind",
            "beginning the change of the pool's image",
            move || {
                let config = config_root()?;
                let changing = Changing::begin(&config, &pool, kind, Told::Row)?;
                Ok((config, changing))
            },
        )
        .await?;
        tauri::async_runtime::spawn(kind_changed(app, config, name, kind, changing));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (app, name, kind);
        Err(NOT_HERE.to_owned())
    }
}

/// **The person changes pool `name` to a team's own image, `image`, named by its digest**
/// (#10265): made as [`set_docker_pool_image_kind`] makes one, and answered as it answers. The image
/// is held to what a runner needs first, as Pool setup holds one, and where it breaks that the pool
/// stays as it is and its row says what is missing. The window's alone: no chat reaches it.
#[tauri::command]
#[specta::specta]
pub async fn set_docker_pool_own_image(
    app: tauri::AppHandle,
    name: String,
    image: String,
) -> Result<(), String> {
    #[cfg(unix)]
    {
        use crate::poolchange::{Changing, Told};
        let (pool, wanted) = (name.clone(), image.trim().to_owned());
        let (config, changing, image) = crate::answer(
            "set_docker_pool_own_image",
            "beginning the change of the pool's image",
            move || {
                let image = teams_image(&wanted)?;
                let config = config_root()?;
                let changing = Changing::begin(&config, &pool, PoolImageKind::Runner, Told::Row)?;
                changing.to_own_image(image.as_str());
                Ok((config, changing, image))
            },
        )
        .await?;
        tauri::async_runtime::spawn(own_image_changed(app, config, name, image, changing));
        Ok(())
    }
    #[cfg(not(unix))]
    {
        let _ = (app, name, image);
        Err(NOT_HERE.to_owned())
    }
}

/// `typed` as a team's own image, by its digest. purlis's own is refused: a digest does not say
/// which of its two kinds it is, and one of them chosen by name is kept up to date.
#[cfg(unix)]
fn teams_image(typed: &str) -> Result<purlis_core::dockerpool::Image, String> {
    let image = purlis_core::dockerpool::Image::pinned(typed).map_err(|why| why.0)?;
    if image.is_purlis_own() {
        return Err(
            "That is purlis's own image. Choose Runs chats, or Runs chats and builds code, and \
             purlis picks the one this version works with."
                .to_owned(),
        );
    }
    Ok(image)
}

/// **The change [`set_docker_pool_own_image`] began, carried out**: no command answers with it,
/// and the pool's row says how it ended.
#[cfg(unix)]
async fn own_image_changed(
    app: tauri::AppHandle,
    config: std::path::PathBuf,
    name: String,
    image: purlis_core::dockerpool::Image,
    changing: crate::poolchange::Changing,
) {
    let changing = std::sync::Arc::new(changing);
    let (on, pool, root) = (changing.clone(), name.clone(), config.clone());
    let done = crate::off_the_window_background(
        "pool_image_changed",
        "changing the pool's image",
        move || {
            let machine = Machine::here(&root)?;
            own_image_on(
                &machine,
                &pool,
                &image,
                &on,
                &|to| crate::runnerlinks::chats_on(to),
                &|to| crate::runnerlinks::left_on(to, &machine.config),
                &crate::runnerlinks::repos_held_on,
            )
        },
    )
    .await;
    if let Err(why) = &done {
        tracing::warn!("purlis: pool {name} was not moved to a team's image: {why}");
    }
    crate::poolfollow::links_to_gone_runners_end(&app, &config);
    changing.ended(done);
}

/// [`set_docker_pool_own_image`]'s work on `machine`: `image` is held to the runner contract, then
/// the pool is moved to it as [`change_kind_on`] moves one, its old runner drained the same way.
#[cfg(unix)]
fn own_image_on(
    machine: &Machine,
    name: &str,
    image: &purlis_core::dockerpool::Image,
    changing: &crate::poolchange::Changing,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> Result<(), String> {
    let problems = machine
        .for_pool(name)?
        .docker
        .contract_problems(image)
        .map_err(|why| refused_said(&why.0))?;
    if !problems.is_empty() {
        return Err(format!(
            "the image is missing what a runner needs. {}",
            problems.join(" ")
        ));
    }
    change_kind_on(
        machine,
        name,
        PoolImageKind::Runner,
        image.as_str(),
        changing,
        chats_on,
        left_on,
        held_on,
    )
}

/// **The change [`set_docker_pool_image_kind`] began, carried out**: no command answers with it,
/// and how it ends is told to `changing`, for the pool's row.
#[cfg(unix)]
async fn kind_changed(
    app: tauri::AppHandle,
    config: std::path::PathBuf,
    name: String,
    kind: PoolImageKind,
    changing: crate::poolchange::Changing,
) {
    let changing = std::sync::Arc::new(changing);
    let done = match image_of_kind(&app, kind).await {
        Ok(image) => {
            let (on, pool, config) = (changing.clone(), name.clone(), config.clone());
            crate::off_the_window_background(
                "pool_kind_changed",
                "changing the pool's image",
                move || {
                    let machine = Machine::here(&config)?;
                    change_kind_on(
                        &machine,
                        &pool,
                        kind,
                        &image,
                        &on,
                        &|to| crate::runnerlinks::chats_on(to),
                        &|to| crate::runnerlinks::left_on(to, &machine.config),
                        &crate::runnerlinks::repos_held_on,
                    )
                },
            )
            .await
        }
        Err(why) => Err(why),
    };
    if let Err(why) = &done {
        tracing::warn!("purlis: what pool {name} runs was not changed: {why}");
    }
    crate::poolfollow::links_to_gone_runners_end(&app, &config);
    changing.ended(done);
}

/// The image of `kind` a pool is changed to, or why there is none.
#[cfg(unix)]
async fn image_of_kind(app: &tauri::AppHandle, kind: PoolImageKind) -> Result<String, String> {
    match crate::poolfollow::image_offered_as(app, kind.into()).await? {
        RunnerImageOffered::Ours { image } | RunnerImageOffered::Newer { image, .. } => Ok(image),
        RunnerImageOffered::NoneNamed | RunnerImageOffered::LocalBuild => {
            Err(image_kind_not_named(kind))
        }
    }
}

/// [`set_docker_pool_image_kind`]'s work on `machine`, to `image`, each step told to `changing`.
/// The old runner is asked what keeps it through `chats_on`, `left_on` and `held_on`, as
/// [`crate::poolfollow::drain_pool`] asks it.
#[cfg(unix)]
#[allow(clippy::too_many_arguments)]
fn change_kind_on(
    machine: &Machine,
    name: &str,
    kind: PoolImageKind,
    image: &str,
    changing: &crate::poolchange::Changing,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> Result<(), String> {
    let image = purlis_core::dockerpool::Image::pinned(image).map_err(|why| why.0)?;
    let desktop = machine.desktop()?.pinned();
    let docker = machine.for_pool(name)?.docker;
    // Pulled before the pools' lock is taken, which a pull would hold for minutes.
    if let Err(why) = docker.declared(&image) {
        return Err(refused_said(&why.0));
    }
    changing.making();
    purlis_core::pools::change_kind(
        &machine.config,
        &docker,
        name,
        kind.into(),
        &image,
        &desktop,
    )
    .map_err(|why| refused_said(&why.to_string()))?;
    crate::poolfollow::drain_as_the_change_ends(machine, name, chats_on, left_on, held_on);
    Ok(())
}

/// Why a pool can't be moved to the image of `kind`: this build's release names none.
#[cfg(unix)]
fn image_kind_not_named(kind: PoolImageKind) -> String {
    let said = match kind {
        PoolImageKind::Runner => "This release has no runner image, so the pool stays as it is.",
        PoolImageKind::DevLane => {
            "This release has no image that builds code, so the pool stays as it is."
        }
    };
    said.to_owned()
}

#[cfg(unix)]
/// Whether `name` is a cluster pool on `config` (#3292): the pool commands answer for either
/// kind, as the Pools group lists both.
fn is_a_cluster_pool(config: &std::path::Path, name: &str) -> Result<bool, String> {
    Ok(purlis_core::runners::cluster_pools(config)
        .map_err(|why| why.to_string())?
        .iter()
        .any(|pool| pool.name() == name))
}

#[cfg(unix)]
/// [`docker_pool_version`], on `machine`, where the projects at `open` are open in a window.
pub fn version_on(
    machine: &Machine,
    name: &str,
    open: &[std::path::PathBuf],
) -> Result<PoolVersion, String> {
    let kept =
        purlis_core::runners::runner_for(&machine.config, name).map_err(|why| why.to_string())?;
    let pool = purlis_core::runners::pools(&machine.config)
        .map_err(|why| why.to_string())?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| format!("no pool named {name} is on this machine"))?;
    let older: Vec<_> = purlis_core::runners::draining(&machine.config)
        .map_err(|why| why.to_string())?
        .into_iter()
        .filter(|kept| kept.pool() == name)
        .collect();
    let held = older.iter().filter(|kept| kept.held).count();
    let draining = older.len() - held;
    let (owed, owed_why) = owed_by(&machine.config, &older, open);
    let (runner, why) = version_read(crate::runnerlinks::version_of(machine, &kept));
    Ok(PoolVersion {
        runner,
        why,
        desktop: crate::runnerlinks::desktop_version().to_owned(),
        follows: pool.image().is_purlis_own(),
        draining: u32::try_from(draining).unwrap_or(u32::MAX),
        held: u32::try_from(held).unwrap_or(u32::MAX),
        // Of the image of its own kind (#9610): one that builds code follows the dev-lane image.
        named: crate::poolfollow::this_versions_image_named_as(pool.image_kind()),
        newer: pool.image().is_purlis_own()
            && crate::poolfollow::this_versions_image_noted_as(pool.image_kind())
                .is_some_and(|image| &image != pool.image()),
        waiting: crate::poolfollow::waiting_on(&machine.config, name),
        suspends: machine
            .for_pool(name)
            .ok()
            .and_then(|on| on.docker.made_suspending(&kept.made).ok())
            .flatten()
            .map(suspends_shown),
        owed,
        owed_why,
        left: crate::poolfollow::left_on(&machine.config, name)
            .iter()
            .map(|one| crate::devices::shown_safely(one))
            .collect(),
        not_checked: crate::poolfollow::not_checked_on(&machine.config, name)
            .into_iter()
            .map(|(runner, left)| PoolNotChecked { runner, left })
            .collect(),
        older: older
            .iter()
            .map(|one| PoolOlder {
                runner: one.name().to_owned(),
                standing: crate::poolfollow::older_standing(machine, one),
                left: crate::poolfollow::left_by(&machine.config, name, one.name())
                    .iter()
                    .map(|said| crate::devices::shown_safely(said))
                    .collect(),
            })
            .collect(),
        other_desktops: machine.for_pool(name).ok().and_then(|on| {
            let device = purlis_core::machine::device_id(&machine.config).ok()?;
            purlis_core::pools::belonging_to_another_desktop(&on.docker, &device)
                .ok()
                .flatten()
        }),
    })
}

#[cfg(unix)]
/// **The projects the draining runners `older` wait on** (#5461), each once, as the drain asks
/// ([`purlis_core::pools::work_owed_from`]): a held runner waits on its conversations and one
/// already unpaired on nothing, so neither is asked. Why, shown safely, where the records could
/// not be read.
pub(crate) fn owed_by(
    config: &std::path::Path,
    older: &[purlis_core::runners::Kept],
    open: &[std::path::PathBuf],
) -> (Vec<PoolOwed>, Option<String>) {
    let mut owed: Vec<PoolOwed> = Vec::new();
    for kept in older.iter().filter(|kept| !kept.held && !kept.unpaired) {
        let owing = match purlis_core::pools::work_owed_from(config, kept.pool(), kept.name()) {
            Ok(owing) => owing,
            Err(why) => return (owed, Some(crate::devices::shown_safely(&why))),
        };
        for one in owing {
            let path = one.plane.display().to_string();
            if owed.iter().any(|was| was.path == path) {
                continue;
            }
            owed.push(PoolOwed {
                name: one
                    .plane
                    .file_name()
                    .map_or_else(|| path.clone(), |name| name.to_string_lossy().into_owned()),
                open_now: open.contains(&one.plane),
                opened: u32::try_from(one.opened).unwrap_or(u32::MAX),
                path,
            });
        }
    }
    (owed, None)
}

/// **Why adding or removing a pool was refused**, shown safely
/// ([`crate::devices::shown_safely`]): the reason may be Docker's or the runner's words.
pub fn refused_said(why: &str) -> String {
    crate::devices::shown_safely(why)
}

/// **What a removal says it left**, shown safely ([`crate::devices::shown_safely`]): Docker's
/// words for what it could not remove.
pub fn left_said(left: Option<String>) -> Option<String> {
    left.map(|left| crate::devices::shown_safely(&left))
}

/// **A runner's version as a row says it**, or why it could not be read, shown safely
/// ([`crate::devices::shown_safely`]): the reason is Docker's words.
pub fn version_read(read: Result<String, String>) -> (Option<String>, Option<String>) {
    match read {
        Ok(version) => (Some(version), None),
        Err(why) => (None, Some(crate::devices::shown_safely(&why))),
    }
}

#[cfg(test)]
mod tests;

/// **Which level decides where a new chat runs** (#4536), as Start chat's Runs on row says why.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum RunsOnLevel {
    /// The workspace's own setting.
    Workspace,
    /// The project's setting, which the workspace follows.
    Project,
    /// No level names a pool, or the chat starts at the project's root.
    ThisMachine,
}

/// **Where a new chat in a workspace would run, and why** (#4536): what Start chat's Runs on row
/// shows before the person picks anything, and every pool this machine keeps, which the row
/// offers for this start only. `at_root` is a chat at the project's root, which runs here and is
/// offered no pool. Nothing here is checked against the pool's runner: the start does that.
/// `ran_on` is each of those pools the workspace has run a chat on, or every one where it has no
/// clone to send, so the row can say a first start anywhere else (#4591).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct StartRunsOn {
    pub pool: Option<String>,
    pub level: RunsOnLevel,
    pub at_root: bool,
    pub pools: Vec<String>,
    pub ran_on: Vec<String>,
}

/// [`StartRunsOn`] for a chat in `workspace` of the plane at `plane`, on `config`.
pub fn start_runs_on_at(
    config: &std::path::Path,
    plane: &std::path::Path,
    workspace: Option<&str>,
) -> Result<StartRunsOn, String> {
    use purlis_core::machine::PlaceLevel;
    let pools = purlis_core::runners::pool_names(config).map_err(|why| why.to_string())?;
    let Some(workspace) = workspace else {
        return Ok(StartRunsOn {
            pool: None,
            level: RunsOnLevel::ThisMachine,
            at_root: true,
            pools,
            ran_on: Vec::new(),
        });
    };
    let place = purlis_core::machine::read(config)
        .store
        .chat_place(plane, workspace, None);
    let level = match place.level {
        PlaceLevel::Workspace => RunsOnLevel::Workspace,
        PlaceLevel::Project => RunsOnLevel::Project,
        PlaceLevel::Start | PlaceLevel::Default => RunsOnLevel::ThisMachine,
    };
    // Where a first chat of this workspace would send nothing new (#4591).
    let ran_on = purlis_core::pools::pools_run_on(config, plane, workspace, &pools);
    Ok(StartRunsOn {
        pool: place.pool,
        level,
        at_root: false,
        pools,
        ran_on,
    })
}

/// **Where a new chat in `workspace` would run, and why**, for Start chat's Runs on row (#4536).
#[tauri::command]
#[specta::specta]
pub async fn start_runs_on(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: Option<String>,
) -> Result<StartRunsOn, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "start_runs_on",
            "reading where a new chat would run",
            move || start_runs_on_at(&config_root()?, &root, workspace.as_deref()),
        )
        .await
    }
    // No pool runs here: every chat runs on this machine.
    #[cfg(not(unix))]
    {
        let _ = root;
        Ok(StartRunsOn {
            pool: None,
            level: RunsOnLevel::ThisMachine,
            at_root: workspace.is_none(),
            pools: Vec::new(),
            ran_on: Vec::new(),
        })
    }
}

/// **Where a workspace's chats run on this machine** (#2046, #4536): what the workspace itself
/// says (`pool`, or `here` for this machine, or neither to follow the project), what the project
/// says, and every pool this machine keeps, which the setting offers.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ChatsRunOn {
    pub pool: Option<String>,
    pub here: bool,
    pub project: Option<String>,
    pub pools: Vec<String>,
}

#[cfg(unix)]
/// Where `workspace` of the plane at `plane` runs its chats on `config`.
pub fn chats_run_on_at(
    config: &std::path::Path,
    plane: &std::path::Path,
    workspace: &str,
) -> Result<ChatsRunOn, String> {
    // A cluster pool's name too (#3292).
    let pools = purlis_core::runners::pool_names(config).map_err(|why| why.to_string())?;
    let loaded = purlis_core::machine::read(config);
    let recent = loaded.store.recent(plane);
    Ok(ChatsRunOn {
        pool: loaded
            .store
            .chats_run_on(plane, workspace)
            .map(str::to_owned),
        here: recent.is_some_and(|recent| recent.chats_run_here.contains(workspace)),
        project: recent.and_then(|recent| recent.project_chats_run_on.clone()),
        pools,
    })
}

/// Sets `workspace` of the plane at `plane` to follow its project on `config` (#4536).
#[cfg(unix)]
pub fn follow_project_chats_run_on_at(
    config: &std::path::Path,
    plane: &std::path::Path,
    workspace: &str,
) -> Result<ChatsRunOn, String> {
    let mut set = Ok(false);
    purlis_core::machine::update(config, |store| {
        set = store.set_chats_run_on(plane, workspace, None);
    })
    .map_err(|why| format!("Where this workspace's chats run was not kept: {why}"))?;
    set?;
    // A project none of whose workspaces runs on a pool now is not marked for one (#4591).
    crate::notheld::recheck(config);
    chats_run_on_at(config, plane, workspace)
}

/// **Where a project's workspaces run their chats by default on this machine** (#4536): the pool
/// it names, and every pool this machine keeps.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ProjectChatsRunOn {
    pub pool: Option<String>,
    pub pools: Vec<String>,
}

/// What the plane at `plane` says on `config`.
#[cfg(unix)]
pub fn project_chats_run_on_at(
    config: &std::path::Path,
    plane: &std::path::Path,
) -> Result<ProjectChatsRunOn, String> {
    let pools = purlis_core::runners::pool_names(config).map_err(|why| why.to_string())?;
    let loaded = purlis_core::machine::read(config);
    Ok(ProjectChatsRunOn {
        pool: loaded
            .store
            .recent(plane)
            .and_then(|recent| recent.project_chats_run_on.clone()),
        pools,
    })
}

/// Sets what the plane at `plane` says on `config`: `pool`, which this machine must keep with its
/// runner, or this machine for `None`. A chat running now stays where it runs.
#[cfg(unix)]
pub fn set_project_chats_run_on_at(
    config: &std::path::Path,
    plane: &std::path::Path,
    pool: Option<&str>,
) -> Result<ProjectChatsRunOn, String> {
    if let Some(pool) = pool {
        purlis_core::runners::runner_of(config, pool).map_err(|why| format!("{why}."))?;
    }
    let mut set = Ok(false);
    purlis_core::machine::update(config, |store| {
        set = store.set_project_chats_run_on(plane, pool);
    })
    .map_err(|why| format!("Where this project's chats run was not kept: {why}"))?;
    set?;
    // A project none of whose workspaces runs on a pool now is not marked for one (#4591).
    crate::notheld::recheck(config);
    project_chats_run_on_at(config, plane)
}

#[cfg(unix)]
/// Sets where `workspace` of the plane at `plane` runs its chats on `config`: on `pool`, which
/// this machine must keep with its runner, or on this machine for `None`, whatever its project
/// says. A chat running now stays where it runs; the next starts where this says.
pub fn set_chats_run_on_at(
    config: &std::path::Path,
    plane: &std::path::Path,
    workspace: &str,
    pool: Option<&str>,
) -> Result<ChatsRunOn, String> {
    if let Some(pool) = pool {
        purlis_core::runners::runner_of(config, pool).map_err(|why| format!("{why}."))?;
    }
    let mut set = Ok(false);
    purlis_core::machine::update(config, |store| {
        // This machine is the person's own choice: a project's pool doesn't reach it (#4536).
        set = match pool {
            Some(_) => store.set_chats_run_on(plane, workspace, pool),
            None => store.set_chats_run_here(plane, workspace),
        };
    })
    .map_err(|why| format!("Where this workspace's chats run was not kept: {why}"))?;
    set?;
    // A project none of whose workspaces runs on a pool now is not marked for one (#4591).
    crate::notheld::recheck(config);
    chats_run_on_at(config, plane, workspace)
}

/// **Sets where `workspace` of the plane at `plane` runs its chats** to `place` (#2048), as a
/// chat of it moves there: the setting the person can change in the workspace's settings.
#[cfg(unix)]
pub(crate) fn run_chats_on(
    config: &std::path::Path,
    plane: &std::path::Path,
    workspace: &str,
    place: &Option<String>,
) -> Result<(), String> {
    set_chats_run_on_at(config, plane, workspace, place.as_deref()).map(|_| ())
}

/// What `workspace` of the plane at `plane` itself says of where its chats run (#4536).
pub(crate) fn workspace_place(
    config: &std::path::Path,
    plane: &std::path::Path,
    workspace: &str,
) -> purlis_core::machine::WorkspacePlace {
    purlis_core::machine::read(config)
        .store
        .workspace_place(plane, workspace)
}

/// Puts `workspace` back to `place`, as a move that didn't happen leaves it (#4536).
pub(crate) fn put_workspace_place_back(
    config: &std::path::Path,
    plane: &std::path::Path,
    workspace: &str,
    place: &purlis_core::machine::WorkspacePlace,
) -> Result<(), String> {
    let mut set = Ok(false);
    purlis_core::machine::update(config, |store| {
        set = store.set_workspace_place(plane, workspace, place);
    })
    .map_err(|why| format!("Where this workspace's chats run was not kept: {why}"))?;
    set.map(|_| ())
}

/// No pool runs chats here.
#[cfg(not(unix))]
pub(crate) fn run_chats_on(
    _config: &std::path::Path,
    _plane: &std::path::Path,
    _workspace: &str,
    _place: &Option<String>,
) -> Result<(), String> {
    Err("Pools run chats on macOS and Linux only.".to_owned())
}

/// **Where a workspace's chats run** (#2046), as its settings show it.
#[tauri::command]
#[specta::specta]
pub async fn chats_run_on(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
) -> Result<ChatsRunOn, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "chats_run_on",
            "reading where the workspace's chats run",
            move || chats_run_on_at(&config_root()?, &root, &workspace),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, workspace);
        Err(NOT_HERE.to_owned())
    }
}

/// **What a workspace's sends to a pool's runner leave out** besides what a save to the forge
/// refuses (#2046, the operator's ruling of 2026-10-25): `settings.runners.leave_out` in its
/// `workspace.json`, as its settings show it.
#[tauri::command]
#[specta::specta]
pub async fn send_leaves_out(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
) -> Result<Vec<String>, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "send_leaves_out",
        "reading what the workspace's sends leave out",
        move || purlis_core::settings::workspace::send_leaves_out(&root, &workspace),
    )
    .await
}

/// **Sets what a workspace's sends to a pool's runner leave out** (#2046): the person's list in
/// its settings, one file or folder in a clone per entry. Answers what it holds after.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn set_send_leaves_out(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
    entries: Vec<String>,
) -> Result<Vec<String>, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "set_send_leaves_out",
        "setting what the workspace's sends leave out",
        move || purlis_core::settings::workspace::set_send_leaves_out(&root, &workspace, &entries),
    )
    .await
}

/// **Whether a pool's runners may take a workspace's history from the forge** (#9364):
/// `false` where its `workspace.json` says `settings.code.from_forge: false`. Refused, with why,
/// where that cannot be read.
#[tauri::command]
#[specta::specta]
pub async fn send_from_forge(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
) -> Result<bool, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "send_from_forge",
        "reading where the workspace's history may come from",
        move || {
            use purlis_core::settings::workspace::{FromForge, code_from_forge};
            match code_from_forge(&root, &workspace) {
                FromForge::NotRead(why) => Err(why),
                said => Ok(said.allows()),
            }
        },
    )
    .await
}

/// **Sets whether a pool's runners may take a workspace's history from the forge** (#9364): the
/// person's choice in its settings, which only ever asks for less. Answers what it holds after.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn set_send_from_forge(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
    allow: bool,
) -> Result<bool, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "set_send_from_forge",
        "setting where the workspace's history may come from",
        move || purlis_core::settings::workspace::set_code_from_forge(&root, &workspace, allow),
    )
    .await
}

/// **Sets a workspace to follow its project** (#4536): the person's choice in its settings.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn follow_project_chats_run_on(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
) -> Result<ChatsRunOn, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "follow_project_chats_run_on",
            "setting where the workspace's chats run",
            move || follow_project_chats_run_on_at(&config_root()?, &root, &workspace),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, workspace);
        Err(NOT_HERE.to_owned())
    }
}

/// **Where a project's workspaces run their chats by default** (#4536), as its settings show it.
#[tauri::command]
#[specta::specta]
pub async fn project_chats_run_on(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
) -> Result<ProjectChatsRunOn, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "project_chats_run_on",
            "reading where the project's chats run",
            move || project_chats_run_on_at(&config_root()?, &root),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = root;
        Err(NOT_HERE.to_owned())
    }
}

/// **Sets where a project's workspaces run their chats by default** (#4536).
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn set_project_chats_run_on(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    pool: Option<String>,
) -> Result<ProjectChatsRunOn, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "set_project_chats_run_on",
            "setting where the project's chats run",
            move || set_project_chats_run_on_at(&config_root()?, &root, pool.as_deref()),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, pool);
        Err(NOT_HERE.to_owned())
    }
}

/// **A project, and its workspaces, that name a pool** (#4678): what removing the pool sets back
/// to this machine, which its question names first.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PoolNamedBy {
    /// The path this machine keeps the project under.
    pub path: String,
    /// What to call it: the directory's own name.
    pub name: String,
    /// Whether the project itself names the pool.
    pub project: bool,
    /// The workspaces of it that name the pool, by name.
    pub workspaces: Vec<String>,
}

/// What names pool `name` on `config`, project by project, or why this machine's store could not
/// be read.
#[cfg(unix)]
pub fn pool_named_by_on(config: &std::path::Path, name: &str) -> Result<Vec<PoolNamedBy>, String> {
    Ok(purlis_core::pools::named_by(config, name)?
        .into_iter()
        .map(|(plane, naming)| PoolNamedBy {
            name: plane.file_name().map_or_else(
                || plane.display().to_string(),
                |name| name.to_string_lossy().into_owned(),
            ),
            path: plane.display().to_string(),
            project: naming.project,
            workspaces: naming.workspaces,
        })
        .collect())
}

/// **What names a pool** (#4678): the projects and workspaces its removal sets back to this machine.
#[tauri::command]
#[specta::specta]
pub async fn pool_named_by(name: String) -> Result<Vec<PoolNamedBy>, String> {
    #[cfg(unix)]
    {
        crate::answer("pool_named_by", "reading what names the pool", move || {
            pool_named_by_on(&config_root()?, &name)
        })
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = name;
        Err(NOT_HERE.to_owned())
    }
}

/// **The runners of a pool that hold, or may hold, their chats' conversations** (#4860), by name
/// ([`purlis_core::pools::held_of`]): each older runner kept with them, or that no look has read
/// yet, whose conversations removing the pool discards, so its question names them and asks again.
/// None for a cluster pool, whose runners are never held.
#[tauri::command]
#[specta::specta]
pub async fn pool_held_runners(name: String) -> Result<Vec<String>, String> {
    #[cfg(unix)]
    {
        crate::answer(
            "pool_held_runners",
            "reading a pool's held runners",
            move || {
                let machine = Machine::here(&config_root()?)?;
                let docker = machine.for_pool(&name)?.docker;
                purlis_core::pools::held_of(&machine.config, &docker, &name)
                    .map_err(|why| refused_said(&why.to_string()))
            },
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = name;
        Err(NOT_HERE.to_owned())
    }
}

/// **Sets where a workspace's chats run** (#2046): the person's choice in its settings.
///
/// Refused from a window that does not show the project: only its own window or one of its
/// tab windows writes its settings (#10003).
#[tauri::command]
#[specta::specta]
pub async fn set_chats_run_on(
    window: tauri::Window,
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: crate::planes::PlaneId,
    workspace: String,
    pool: Option<String>,
) -> Result<ChatsRunOn, String> {
    crate::settings::written_from(&window, &plane)?;
    let root = planes.held(&plane)?.root().to_path_buf();
    #[cfg(unix)]
    {
        crate::answer(
            "set_chats_run_on",
            "setting where the workspace's chats run",
            move || set_chats_run_on_at(&config_root()?, &root, &workspace, pool.as_deref()),
        )
        .await
    }
    #[cfg(not(unix))]
    {
        let _ = (root, workspace, pool);
        Err(NOT_HERE.to_owned())
    }
}
