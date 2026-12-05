// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A persona's browser logins on a pool's runners** (#2050, spec #2041 stories 22 and 23).
//!
//! A runner chat's browser runs on its runner, and a login purlis performs in it carries the
//! vault's values there for the time the browser fills them. So a login on a runner needs, each
//! checked by the window as it reads the values:
//!
//! - **A runner purlis can show is the person's own**: a Docker pool whose engine is a local
//!   socket on this machine ([`owned`]), so its runner is this machine, with no mark; or a
//!   cluster pool the person marked and whose claim is vouched for now
//!   ([`Bound::of_a_cluster_pool`], #4071, the person's ruling of 2026-10-30); or a pool on
//!   another machine (`remote-docker`, ADR 0123 §5, #6271) the person marked for the pin it has,
//!   whose pin no run has found changed since. A Docker pool on any other engine of the window's
//!   (`tcp://`, `ssh://`, a socket forwarded by anything but that kind) is refused in words, and
//!   so is an unmarked cluster pool or pool on another machine. A runner not shown to be owned
//!   never receives a value.
//! - **The desktop connected**: the window is the one reading the values, so it is.
//! - **The person's opt-in for that persona's login on that pool**, standing for the pool and its
//!   runner as they are now. It is bound ([`Bound`]) to a digest of what defines the pool (its
//!   name, kind, image and limits, as `runners.json` keeps them), the pool's image digest, the
//!   runner the chat's link reaches (its device id, pinned link key and its own image), the
//!   engine it runs on, and the login's identity as declared and allowed. Any change asks again
//!   ([`Standing::Changed`]). A cluster runner has no image digest bound: its opt-in is bound to
//!   its pool's name, context, cluster, operator key, claim uid and pod, the pod's uid, its device
//!   and link key, and the engine the Ask names ([`Bound::of_cluster`]). A pool on another
//!   machine's engine is the machine and engine as pinned (host key or CA, and engine id), in place
//!   of a local socket, so an opt-in is bound to the runner that actually receives the values.
//! - **It survives a restart, on this machine only** (#7190 item 2, the person's ruling of
//!   2026-11-18): an opt-in ([`OptIns::stored_in`]) is written to `pool-login-optins.json` in
//!   this machine's config folder (Machine, device-bound: never in a plane, never synced,
//!   never committed), 0600, with the [`Bound`] it was given for. It has no time limit, and
//!   is read as it stands: any change to what it is bound to (the persona, the pool, the
//!   pool's definition and image, the runner, and the pin with the person's mark: taking the
//!   mark back or giving it again) is
//!   [`Standing::Changed`] and asks again. It is listed ([`OptIns::granted`]) for the Granted
//!   list, and the person removes it ([`OptIns::remove`]). A person who keeps a login off is not
//!   kept: that refusal holds for this run alone, as before. Nothing of it reaches a runner.
//!
//! No vault value is ever stored on a runner: the login's values go to its browser for the one
//! login, and the runner keeps none.

use std::collections::HashMap;
use std::path::Path;
use std::sync::{Mutex, PoisonError};

use crate::runners::{ClusterKept, ClusterPool, Kept, Pool};

/// **What an opt-in is bound to**: the pool, the digest of how it is defined, its image's digest,
/// the runner that receives the values, and the engine that runner runs on.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Bound {
    pub pool: String,
    pub definition: String,
    pub image: String,
    /// The receiving runner's device id, pinned link key (hex) and image, as this machine keeps
    /// them.
    pub runner: String,
    pub runner_key: String,
    pub runner_image: String,
    /// The uid of a cluster runner's pod as its cluster says now: a pod made again under its
    /// name, with its key, asks again. Unsigned, so it only ever asks again or refuses. Empty for
    /// a Docker runner.
    pub pod: String,
    /// The engine the pool runs on, as the Ask names it.
    pub engine: String,
    /// **The person's mark** that the pool's machine is their own, as the pool carries it now
    /// (#7190: the opt-in is bound to the pin with the person's mark). Taking it back, or giving
    /// it again, is a change, and asks again. Never set for a pool on this machine's own
    /// engine, which takes no mark. An entry kept without one reads as unmarked.
    #[serde(default)]
    pub marked: bool,
}

impl Bound {
    /// `pool`, its runner `runner`, on `engine`, as they are now.
    pub fn of(pool: &Pool, runner: &Kept, engine: &str) -> Bound {
        Bound {
            pool: pool.name().to_owned(),
            definition: pool.definition_digest(),
            image: pool.image().digest().to_owned(),
            runner: runner.pinned.device.clone(),
            runner_key: crate::runnerlink::hex_of(runner.pinned.key.as_bytes()),
            runner_image: runner.made.runner.image().digest().to_owned(),
            pod: String::new(),
            engine: engine.to_owned(),
            marked: pool.owned(),
        }
    }

    /// The pool named `pool` as this machine keeps it under `config_root` now, with the runner a
    /// new chat of it reaches, where purlis can show that runner is the person's own
    /// ([`owned`]); or which way it is not ([`Unbound`]).
    pub fn read(config_root: &Path, pool: &str) -> Result<Bound, Unbound> {
        Self::read_with(
            crate::dockerpool::Docker::engine_on_this_machine(),
            config_root,
            pool,
        )
    }

    /// [`Bound::read`] on `engine`, the engine this machine's Docker pools run on.
    pub fn read_with(
        engine: Result<std::path::PathBuf, String>,
        config_root: &Path,
        pool: &str,
    ) -> Result<Bound, Unbound> {
        let engine = owned(engine).map_err(Unbound::NotYours)?;
        let kept = crate::runners::pools(config_root)
            .map_err(|why| Unbound::Unread(why.to_string()))?
            .into_iter()
            .find(|one| one.name() == pool)
            .ok_or(Unbound::NotHere)?;
        let runner = match crate::runners::runner_for(config_root, pool) {
            Ok(runner) => runner,
            // Read again for which way (#3814): a file that cannot be read says so, a pool gone
            // since is not here, and a draining runner starts no new chat (#2749).
            Err(_) => {
                let runners = crate::runners::read(config_root)
                    .map_err(|why| Unbound::Unread(why.to_string()))?;
                let still = crate::runners::pools(config_root)
                    .map_err(|why| Unbound::Unread(why.to_string()))?
                    .iter()
                    .any(|one| one.name() == pool);
                return Err(if !still {
                    Unbound::NotHere
                } else if runners
                    .iter()
                    .any(|kept| kept.pool() == pool && kept.draining)
                {
                    Unbound::Draining
                } else {
                    Unbound::NoRunnerOfItsImage
                });
            }
        };
        Ok(Bound::of(&kept, &runner, &engine))
    }

    /// `pool`, its runner `kept` in the pod of uid `pod`, as they are now (#4071): `definition`
    /// covers its context, cluster, operator key, claim uid and pod's name
    /// ([`ClusterPool::bound_digest`]), its device and key are bound as a Docker runner's are, and
    /// it has no image digest.
    pub fn of_cluster(pool: &ClusterPool, kept: &ClusterKept, pod: &str) -> Bound {
        Bound {
            pool: pool.name().to_owned(),
            definition: pool.bound_digest(kept),
            image: String::new(),
            runner: kept.pinned.device.clone(),
            runner_key: crate::runnerlink::hex_of(kept.pinned.key.as_bytes()),
            runner_image: String::new(),
            pod: pod.to_owned(),
            engine: format!(
                "cluster {}, context \"{}\"",
                pool.pin()
                    .map(|pin| pin.cluster.chars().take(8).collect::<String>())
                    .unwrap_or_default(),
                shortened(pool.context())
            ),
            marked: pool.owned(),
        }
    }

    /// Whether this is a cluster runner: it has no image digest bound, and purlis cannot show
    /// what it keeps.
    pub fn on_a_cluster(&self) -> bool {
        self.image.is_empty()
    }

    /// **The cluster pool `pool`, where one is called so, and may be sent a value now** (#4071,
    /// the person's ruling of 2026-10-30): `None` where no cluster pool is called `pool`. Both
    /// must hold, else it is refused in words:
    ///
    /// - **the person's mark**, read from this machine's own row and nothing else;
    /// - **`vouch`**, the operator vouching for its claim now, which asks the cluster, is asked
    ///   only of a marked pool, and answers the uid of the runner's pod. Its reasons stay in the
    ///   log: a chat is told none of the cluster's words.
    ///
    /// Both are read again once `vouch` has answered: the runner must be the one it vouched
    /// for and the mark must stand, and a pin `vouch` moved through a roll is what is bound.
    pub fn of_a_cluster_pool(
        config_root: &Path,
        pool: &str,
        reached: Option<&str>,
        vouch: &dyn Fn(&Path, &str) -> Result<String, crate::clusterpool::Refused>,
    ) -> Result<Option<Bound>, String> {
        Self::of_a_cluster_pool_kinded(config_root, pool, reached, vouch).map_err(String::from)
    }

    /// [`Bound::of_a_cluster_pool`], refused by kind ([`NotSent`]): what this machine decides
    /// alone (the link, the mark, a chat run there unconfined, an operator or runner key that
    /// changed, a statement that does not vouch for this runner) is [`NotSent::NotYours`]; the
    /// cluster not answering, or its wait for a statement running out, the runner moving while
    /// it was asked, and this machine's own records not reading, are [`NotSent::Unconfirmed`].
    pub fn of_a_cluster_pool_kinded(
        config_root: &Path,
        pool: &str,
        reached: Option<&str>,
        vouch: &dyn Fn(&Path, &str) -> Result<String, crate::clusterpool::Refused>,
    ) -> Result<Option<Bound>, NotSent> {
        use crate::clusterpool::Refused as Vouch;
        // A link to a chat's own runner of the pool names that runner (#3709). Only its own pool's.
        let link = reached
            .and_then(|reached| reached.split_once('@'))
            .map(|(name, _)| name)
            .filter(|name| name.split_once('/').is_some_and(|(of, _)| of == pool))
            .filter(|name| *name != format!("{pool}/{pool}"))
            .unwrap_or(pool);
        let read = || {
            crate::runners::cluster_runner_for(config_root, link)
                .map_err(|why| NotSent::Unconfirmed(why.to_string()))
        };
        let Some((held, kept)) = read()? else {
            return Ok(None);
        };
        // The runner the values would go to is the link's: it must be the one judged here.
        if reached != Some(kept.reached().as_str()) {
            return Err(NotSent::NotYours(format!(
                "this chat's link does not reach the runner pool {pool} keeps now, so purlis sent \
                 it no vault value and no token: restart purlis, and start the chat again"
            )));
        }
        if !held.owned() {
            return Err(NotSent::NotYours(not_marked_said(pool)));
        }
        // By the pool's own name, whatever name this was asked by.
        if crate::runnertaint::pool_ran_unsandboxed(config_root, held.name()) {
            return Err(NotSent::NotYours(crate::runnertaint::sent_nothing_on(pool)));
        }
        let pod = vouch(config_root, link).map_err(|why| {
            tracing::info!("purlis: pool {pool}'s runner was not vouched for now: {why}");
            match why {
                // A key that changed, or a statement that does not vouch for this runner (none
                // this desktop can trust, of another cluster, claim or requester), is a fact
                // about the runner, not about the cluster now.
                Vouch::KeyChanged { .. }
                | Vouch::OperatorKeyChanged { .. }
                | Vouch::NotVouched(_) => NotSent::NotYours(not_vouched_said(pool)),
                // The wait for a statement ran out, or the cluster or its kubectl did not answer:
                // asked again, it may.
                Vouch::WaitRanOut(_) | Vouch::Other(_) => {
                    NotSent::Unconfirmed(not_vouched_said(pool))
                }
            }
        })?;
        let (now, runner) = read()?.ok_or_else(|| NotSent::Unconfirmed(not_vouched_said(pool)))?;
        if runner != kept {
            return Err(NotSent::Unconfirmed(not_vouched_said(pool)));
        }
        if !now.owned() {
            return Err(NotSent::NotYours(not_marked_said(pool)));
        }
        Ok(Some(Bound::of_cluster(&now, &runner, &pod)))
    }

    /// **The pool and runner a runner chat's link reached, as this machine keeps them now**
    /// (#3417), where purlis can show that runner is the person's own ([`owned`]): what the
    /// window judges a chat already on a runner by. `reached` is the runner the desktop's host
    /// said the link reached (`relay_to`'s answer, 1.48), as `<pool>/<runner>`: the pool's own
    /// runner, or one of its runners kept draining (ADR 0078 amended 2026-10-21). A host before
    /// 1.48 names none: then the pool's own runner is the one only while none of the pool's
    /// runners drains, since a link relayed before the pool moved on reaches the runner before,
    /// and with one draining it is refused, never judged by the pool's runner now. A new chat or
    /// a move goes by [`Bound::read`], which reaches no draining runner. A cluster pool goes by
    /// [`Bound::of_a_cluster_pool`], which asks its cluster: this may take as long as that does.
    pub fn over_the_link(
        config_root: &Path,
        pool: &str,
        reached: Option<&str>,
    ) -> Result<Bound, String> {
        Self::over_the_link_kinded(config_root, pool, reached).map_err(String::from)
    }

    /// [`Bound::over_the_link`], refused by kind ([`NotSent`]): a runner this machine does not
    /// show to be the person's own, or one it could not confirm just now. Never told apart by
    /// its words.
    pub fn over_the_link_kinded(
        config_root: &Path,
        pool: &str,
        reached: Option<&str>,
    ) -> Result<Bound, NotSent> {
        if let Some(bound) =
            Self::of_a_cluster_pool_kinded(config_root, pool, reached, &crate::pools::vouched_now)?
        {
            return Ok(bound);
        }
        Self::over_the_link_with_kinded(
            crate::dockerpool::Docker::engine_on_this_machine(),
            config_root,
            pool,
            reached,
        )
    }

    /// [`Bound::over_the_link`] on `engine`, the engine this machine's Docker pools run on.
    pub fn over_the_link_with(
        engine: Result<std::path::PathBuf, String>,
        config_root: &Path,
        pool: &str,
        reached: Option<&str>,
    ) -> Result<Bound, String> {
        Self::over_the_link_with_kinded(engine, config_root, pool, reached).map_err(String::from)
    }

    /// [`Bound::over_the_link_with`], refused by kind ([`NotSent`]). A Docker pool's runner is
    /// this machine, so nothing of it is unconfirmed but this machine's own records not reading.
    pub fn over_the_link_with_kinded(
        engine: Result<std::path::PathBuf, String>,
        config_root: &Path,
        pool: &str,
        reached: Option<&str>,
    ) -> Result<Bound, NotSent> {
        let unread = |why: crate::runners::Refused| NotSent::Unconfirmed(why.to_string());
        // A pool on another machine runs on its own engine, never this machine's (#6271): its
        // mark and pin decide, below, and this machine's engine says nothing of it.
        // Its records unread, nothing is known of where it runs: unconfirmed, never not yours.
        let elsewhere = crate::runners::pools(config_root)
            .map_err(unread)?
            .iter()
            .any(|one| one.name() == pool && one.on_another_machine());
        let local = if elsewhere {
            None
        } else {
            Some(owned(engine).map_err(NotSent::NotYours)?)
        };
        // Tools and tokens as browser logins: nothing goes to a pool a chat ran on unconfined.
        if crate::runnertaint::pool_ran_unsandboxed(config_root, pool) {
            return Err(NotSent::NotYours(crate::runnertaint::sent_nothing_on(pool)));
        }
        let kept = crate::runners::pools(config_root)
            .map_err(unread)?
            .into_iter()
            .find(|one| one.name() == pool)
            .ok_or_else(|| NotSent::NotYours(format!("no pool named {pool} is on this machine")))?;
        let engine = match (kept.remote_engine(), local) {
            (Some(remote), _) => marked_as_pinned(&kept, remote)?,
            (None, Some(local)) => local,
            // It was on another machine a moment ago: judged again, it may be.
            (None, None) => {
                return Err(NotSent::Unconfirmed(format!(
                    "pool {pool} changed while purlis read it, so it sent no vault value: try again"
                )));
            }
        };
        let runner = match reached {
            Some(reached) => {
                // Named with the key its link was pinned to (#8734), as its host names it now: the
                // runner kept under that name with that key. A host from before names none.
                let (named, keyed) = match reached.split_once('@') {
                    Some((named, _)) if !std::hint::black_box(true) => (named, true),
                    _ => (reached, false),
                };
                let Some((of, name)) = named.split_once('/').filter(|(of, _)| *of == pool) else {
                    return Err(NotSent::NotYours(format!(
                        "this chat's link reached {reached}, which is no runner of pool {pool}"
                    )));
                };
                let kept = crate::runners::read(config_root)
                    .map_err(unread)?
                    .into_iter()
                    .find(|kept| kept.pool() == of && kept.name() == name)
                    .ok_or_else(|| {
                        NotSent::NotYours(format!(
                            "runner {name} of pool {pool} is no longer on this machine"
                        ))
                    })?;
                if keyed && kept.reached() != reached {
                    return Err(NotSent::NotYours(format!(
                        "this chat's link does not reach runner {name} of pool {pool} as this                          machine keeps it, so purlis sent it no vault value and no token: restart                          purlis, and start the chat again"
                    )));
                }
                kept
            }
            None => {
                let draining = crate::runners::draining(config_root)
                    .map_err(unread)?
                    .into_iter()
                    .any(|kept| kept.pool() == pool);
                if draining {
                    return Err(NotSent::NotYours(format!(
                        "pool {pool} moved to a new runner, and purlis's session host did not say \
                         which of its runners this chat's link reached: restart purlis to \
                         update it"
                    )));
                }
                crate::runners::runner_for(config_root, pool)
                    .map_err(|why| NotSent::NotYours(why.to_string()))?
            }
        };
        Ok(Bound::of(&kept, &runner, &engine))
    }
}

/// **Why a runner chat's link was sent no value, by kind** (#5077): what decides whether its
/// chat is told its runner can't receive secrets, or that it waits. Its words are the same
/// either way; nothing tells the kinds apart by them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotSent {
    /// The runner is not shown to be the person's own: no value goes there until that changes.
    NotYours(String),
    /// Whether it is could not be confirmed just now: its cluster did not vouch for it, it moved
    /// while it was asked, or this machine's records of it did not read. Asked again, it may be.
    Unconfirmed(String),
}

impl NotSent {
    /// Its words.
    pub fn why(&self) -> &str {
        match self {
            NotSent::NotYours(why) | NotSent::Unconfirmed(why) => why,
        }
    }
}

impl std::fmt::Display for NotSent {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.why())
    }
}

impl From<NotSent> for String {
    fn from(not: NotSent) -> Self {
        match not {
            NotSent::NotYours(why) | NotSent::Unconfirmed(why) => why,
        }
    }
}

/// `context` as an Ask names it: its words, at most 40 characters of them. Bound whole.
fn shortened(context: &str) -> String {
    let mut said: String = context.chars().take(40).collect();
    if context.chars().count() > 40 {
        said.push('…');
    }
    said
}

/// **Which way a pool is not ready for a new chat of it, or a move to or from it** (#3646):
/// [`Bound::read`]'s refusal, each said in its own words by whoever asked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unbound {
    /// Its runners are not shown to be the person's own ([`owned`]), and why.
    NotYours(String),
    /// No pool of that name is on this machine.
    NotHere,
    /// The pool has no runner of its image: it is to be removed and added again.
    NoRunnerOfItsImage,
    /// Its only runner of its image is draining (#2749), and it starts nothing new.
    Draining,
    /// What this machine keeps of its pools could not be read, and why.
    Unread(String),
}

/// **Whether a Docker pool's runner is shown to be the person's own** (#2050): its engine is a
/// local socket on this machine, as `engine` says; named for the Ask as this machine's Docker.
/// Refused, in words that say no vault value, a browser login's or a tool's (#2047), is ever
/// sent there, and no profile signed in there (#2049), otherwise.
pub fn owned(engine: Result<std::path::PathBuf, String>) -> Result<String, String> {
    match engine {
        Ok(_) => Ok("this machine's Docker".to_owned()),
        Err(why) => Err(format!(
            "{why}, so its runners are not known to be yours, and purlis sends no vault value \
             there, for a browser login or a tool, and signs no profile in there"
        )),
    }
}

/// **Whether pool `kept` on another machine, its engine `remote`, may be sent a value now, and the
/// engine its opt-in is bound to** (#6271, ADR 0123 §5): only where the person marked it for the
/// pin it has, and no run found that pin changed since (#6270). The engine is the machine as
/// pinned, so an opt-in given before a pin change asks again.
fn marked_as_pinned(
    kept: &crate::runners::Pool,
    remote: &crate::runners::RemoteEngine,
) -> Result<String, NotSent> {
    let pool = kept.name();
    if !kept.owned() {
        return Err(NotSent::NotYours(on_another_machine_said(
            pool,
            remote.host(),
        )));
    }
    if crate::poolsetup::pinchange::found_now()
        .iter()
        .any(|change| change.pool == pool)
    {
        return Err(NotSent::NotYours(pin_changed_said(pool)));
    }
    Ok(remote.pinned_said())
}

/// **What an unmarked pool on another machine is refused a vault value with** (#6266, #6271, ADR
/// 0123 §5): its runner is not this machine, and only the person's mark says it is their own. Its
/// profiles, sign-ins and moves are a Docker pool's (§1).
pub fn on_another_machine_said(pool: &str, host: &str) -> String {
    format!(
        "pool {pool} is on another machine, {host}, and you haven't said that only you sign in \
         there, so purlis sends its runner no vault value, for a browser login or a tool. Only you \
         can say so: in Settings › Pools, answer Who can sign in to {host}? on its row"
    )
}

/// What a marked pool on another machine whose pin no longer holds is refused with (#6270).
fn pin_changed_said(pool: &str) -> String {
    format!(
        "pool {pool}'s machine no longer matches the one you trusted, so purlis sends its runner \
         no vault value. Check and trust it again from the notice in the window"
    )
}

/// What an unmarked cluster pool is refused with (#4071): how to mark it, and only the person can.
pub fn not_marked_said(pool: &str) -> String {
    format!(
        "pool {pool} is not marked as your own, so purlis sends its runner no vault value and no \
         token. Only you can mark it: in Settings, under Pools, turn on This is my own on its row"
    )
}

/// What a marked cluster pool whose claim is not vouched for now is refused with (#4071).
fn not_vouched_said(pool: &str) -> String {
    format!(
        "purlis could not confirm pool {pool}'s runner as yours just now, so it sent no vault \
         value and no token. Try again; if it stays so, look at the pool in Settings, under Pools"
    )
}

/// Where a persona's login stands on a pool as it is now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Standing {
    /// The person opted the login in for the pool as it is now.
    Allowed,
    /// Nobody was asked.
    Unasked,
    /// The person answered for the pool as it was: it or its runner changed since.
    Changed,
    /// The person kept the login off on this pool, as it is now.
    KeptOff,
}

/// Which opt-in: a persona's login, by its identity, on a pool.
type Key = (String, String, String);

/// The file of the opt-ins the person gave, relative to this machine's config folder.
pub const IN_CONFIG: &str = "pool-login-optins.json";

/// **The opt-ins whose removal failed**, relative to this machine's config folder: one entry's
/// nonce a line, appended under the store's own lock file (the same one every write and
/// compaction takes, so no append lands in a file a compaction replaces). An opt-in named here is never read, so a removal that could not be written
/// still holds ([`OptIns::forget_pool`], [`OptIns::keep_off`]), for this run where the lock was
/// not given. **A list that cannot be read holds every kept opt-in back** (a link, a folder, a
/// FIFO, not text, cut short, or full): the person is asked again, it is never appended to
/// (that would make it readable again), and a store written afresh starts the list afresh.
pub const REVOKED_IN_CONFIG: &str = "pool-login-optins.revoked";

/// The most bytes read of the opt-ins' file: far past [`MOST_KEPT`] entries.
const MOST_FILE_BYTES: u64 = 8 * 1024 * 1024;

/// The most bytes [`REVOKED_IN_CONFIG`] takes: an append that would pass it is refused whole.
const MOST_REVOKED_BYTES: u64 = 1024 * 1024;

/// The most bytes one batch of nonces appends: [`MOST_KEPT`] nonces a line each, and the line
/// that starts it.
const MOST_BATCH_BYTES: u64 = 32 * 1024;
const _: () = assert!(MOST_KEPT as u64 * 27 < MOST_BATCH_BYTES);

/// **A revoked list past this is full, and holds every kept opt-in back.** Under it, a batch
/// always fits; so an append refused for want of room finds the list already full, and a restart
/// asks again instead of applying what could not be written down.
const FULL_AT: u64 = MOST_REVOKED_BYTES - MOST_BATCH_BYTES;

/// **One opt-in as the Granted list shows it** (#7190 item 2): the persona, the login by its
/// identity, the name it was declared by and the pool. Never a value of the login.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Granted {
    pub persona: String,
    /// The login's identity, which Remove names it by. Not what the person reads.
    pub login: String,
    /// The login as its persona declared it: what the Granted list shows.
    pub name: String,
    pub pool: String,
}

#[derive(Clone, serde::Serialize, serde::Deserialize)]
struct Stored {
    /// What a failed removal names it by ([`REVOKED_IN_CONFIG`]). One without is never read.
    #[serde(default)]
    nonce: String,
    persona: String,
    login: String,
    /// The login as declared, for the Granted list. Empty in an entry written without one.
    #[serde(default)]
    name: String,
    bound: Bound,
}

/// **A removal the store could not take**: why, and whether the opt-in stays removed after a
/// restart. Where `lasting` is false it holds for this run alone, and the person is told so.
#[derive(Debug)]
pub struct NotTaken {
    /// What the store said. For the log: the person is not shown it.
    pub why: std::io::Error,
    /// The removal was written down, or its list holds every kept opt-in back, so it holds
    /// after a restart.
    pub lasting: bool,
}

/// How long a writer waits for another's turn at the file.
const WAIT: std::time::Duration = std::time::Duration::from_secs(10);

/// The most opt-ins kept: a bound on a damaged file.
const MOST_KEPT: usize = 1024;

/// An answer this run holds: the pool as it was asked, whether it was a yes, and the name the
/// login was declared by.
#[derive(Debug)]
struct Given {
    bound: Bound,
    allowed: bool,
    name: String,
}

/// What the revoked list says.
enum Revoked {
    /// The nonces of the opt-ins taken out, in this run and in the file.
    Names(std::collections::HashSet<String>),
    /// The list cannot be read: it vouches for nothing.
    Unreadable,
}

/// The nonces in the revoked list at `file`, or `None` where it cannot be read as one: a link,
/// a folder, a FIFO or any file that is not a plain one, not text, past [`FULL_AT`], or cut
/// short (its last line has no end).
///
/// **The file opened is the file judged**: it is opened without following a link and without
/// waiting (`O_NOFOLLOW`, `O_NONBLOCK`), and its own metadata says whether it is a plain file,
/// so a path swapped for a FIFO or a link after a look at it can neither block this nor send it
/// elsewhere.
fn revoked_on_disk(file: &Path) -> Option<std::collections::HashSet<String>> {
    use std::io::Read as _;
    let mut options = std::fs::OpenOptions::new();
    options.read(true);
    let open = match crate::contain::nofollow(&mut options).open(file) {
        Ok(open) => open,
        Err(none) if none.kind() == std::io::ErrorKind::NotFound => {
            return Some(std::collections::HashSet::new());
        }
        Err(_) => return None,
    };
    let there = open.metadata().ok()?;
    if !there.is_file() || there.len() > FULL_AT {
        return None;
    }
    let mut bytes = Vec::new();
    open.take(FULL_AT + 1).read_to_end(&mut bytes).ok()?;
    if bytes.len() as u64 > FULL_AT {
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    if !text.is_empty() && !text.ends_with('\n') {
        return None;
    }
    Some(
        text.lines()
            .map(str::trim)
            .filter(|one| !one.is_empty())
            .map(str::to_owned)
            .collect(),
    )
}

/// Appends `text` to the revoked list `file`, never through a link and private, where the whole
/// of it fits under [`MOST_REVOKED_BYTES`]: else nothing is written. **The caller holds the
/// store's lock** ([`OptIns::revoke_within`]), so no compaction replaces the file under it.
/// Opened without waiting, and judged by the file opened: a FIFO or anything but a plain file
/// is refused.
fn append_to_revoked(file: &Path, text: &[u8]) -> std::io::Result<()> {
    use std::io::Write as _;
    let mut options = std::fs::OpenOptions::new();
    options.create(true).append(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    let mut open = crate::contain::nofollow(&mut options).open(file)?;
    let there = open.metadata()?;
    if !there.is_file() {
        return Err(std::io::Error::other(
            "the revoked list is not a plain file",
        ));
    }
    if there.len() + text.len() as u64 > MOST_REVOKED_BYTES {
        return Err(std::io::Error::other("the revoked list is full"));
    }
    open.write_all(text)?;
    open.sync_all()
}

/// The opt-ins the person gave, by persona, login and pool. Held in memory for this run, and,
/// where made by [`OptIns::stored_in`], the allowed ones are kept in this machine's store too.
#[derive(Debug, Default)]
pub struct OptIns {
    held: Mutex<HashMap<Key, Given>>,
    /// The config folder the allowed opt-ins are kept in, where they are.
    stored: Option<std::path::PathBuf>,
    /// The nonces of kept opt-ins whose removal failed in this run: never read again.
    revoked: Mutex<std::collections::HashSet<String>>,
}

impl OptIns {
    /// Opt-ins kept in the config folder `config_root`, read afresh at each use so every holder
    /// of it, one per project, agrees.
    pub fn stored_in(config_root: &Path) -> OptIns {
        OptIns {
            held: Mutex::default(),
            stored: Some(config_root.to_path_buf()),
            revoked: Mutex::default(),
        }
    }

    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<Key, Given>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn key(persona: &str, login: &str, bound: &Bound) -> Key {
        (persona.to_owned(), login.to_owned(), bound.pool.clone())
    }

    /// The file, where opt-ins are kept.
    fn file(&self) -> Option<std::path::PathBuf> {
        self.stored.as_ref().map(|root| root.join(IN_CONFIG))
    }

    /// The revoked list's file.
    fn revoked_file(&self) -> Option<std::path::PathBuf> {
        self.stored
            .as_ref()
            .map(|root| root.join(REVOKED_IN_CONFIG))
    }

    /// The opt-ins kept, as the file says now, whether or not one was revoked: none where it
    /// does not read, or is a link.
    fn read_raw(&self) -> Vec<Stored> {
        let Some(file) = self.file() else {
            return Vec::new();
        };
        match std::fs::symlink_metadata(&file) {
            Ok(there) if there.is_file() => {}
            _ => return Vec::new(),
        }
        use std::io::Read as _;
        let mut text = String::new();
        let read = std::fs::File::open(&file)
            .and_then(|open| open.take(MOST_FILE_BYTES).read_to_string(&mut text));
        match read {
            Ok(_) => serde_json::from_str::<Vec<Stored>>(&text).unwrap_or_default(),
            Err(_) => Vec::new(),
        }
    }

    /// **What the revoked list says now**: this run's removals and the file's, or that the file
    /// cannot be read (fail closed).
    fn revoked(&self) -> Revoked {
        let mut all = self
            .revoked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let Some(file) = self.revoked_file() else {
            return Revoked::Names(all);
        };
        match revoked_on_disk(&file) {
            Some(names) => {
                all.extend(names);
                Revoked::Names(all)
            }
            None => Revoked::Unreadable,
        }
    }

    /// Whether `one` reads: it has a nonce, and its removal did not fail.
    fn reads(one: &Stored, revoked: &Revoked) -> bool {
        !one.nonce.is_empty()
            && match revoked {
                Revoked::Names(names) => !names.contains(&one.nonce),
                Revoked::Unreadable => false,
            }
    }

    /// **The opt-ins kept**, as the file says now: none where it does not read, or is a link,
    /// **never one whose removal failed**, and none where the revoked list cannot be read (fail
    /// closed).
    fn read(&self) -> Vec<Stored> {
        let revoked = self.revoked();
        self.read_raw()
            .into_iter()
            .filter(|one| Self::reads(one, &revoked))
            .collect()
    }

    /// **Says the kept opt-ins `nonces` are removed though the store could not take them out**:
    /// held in this run, and appended whole to [`REVOKED_IN_CONFIG`], so a restart does not
    /// read them either. Says whether that lasts.
    ///
    /// - **The append takes the store's own lock file**, as every compaction does, so none lands
    ///   in a file a compaction is about to replace. Where that lock is not given within `wait`,
    ///   nothing is written, and this run alone holds the removal.
    /// - **A list that cannot be read is never appended to**: an append must not make it
    ///   readable again. It already holds every kept opt-in back, so the removal lasts.
    ///
    /// Says nothing in the log: [`Self::take_out_or_revoke`] says it once.
    fn revoke_within(&self, wait: std::time::Duration, nonces: Vec<String>) -> bool {
        if nonces.is_empty() {
            return true;
        }
        self.revoked
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(nonces.iter().cloned());
        let (Some(store), Some(file)) = (self.file(), self.revoked_file()) else {
            return false;
        };
        let Ok(_alone) = crate::filelock::beside(&store, wait, "the kept pool login opt-ins")
        else {
            // No lock: nothing is written. An unreadable list holds all the same.
            return revoked_on_disk(&file).is_none();
        };
        if revoked_on_disk(&file).is_none() {
            return true;
        }
        // Each append starts a line of its own, so one cut short never glues onto the next.
        let text = format!("\n{}\n", nonces.join("\n"));
        append_to_revoked(&file, text.as_bytes()).is_ok() || revoked_on_disk(&file).is_none()
    }

    /// **One read-modify-write of the file, alone** (across processes: a lock file beside it,
    /// [`crate::filelock::beside`]), written through a temp file renamed over it. `change` says
    /// whether it changed anything and so whether to write; a failure to lock or write is
    /// answered, and nothing is ever written without the lock. An entry that does not read
    /// (no nonce, or revoked, or the revoked list unreadable) is not written back, and the
    /// revoked list is compacted to the nonces of the entries still there.
    fn update(
        &self,
        wait: std::time::Duration,
        change: impl FnOnce(&mut Vec<Stored>) -> bool,
    ) -> std::io::Result<()> {
        let (Some(root), Some(file)) = (self.stored.as_ref(), self.file()) else {
            return Ok(());
        };
        let _alone = crate::filelock::beside(&file, wait, "the kept pool login opt-ins")?;
        let raw = self.read_raw();
        let revoked = self.revoked();
        let mut all: Vec<Stored> = raw
            .iter()
            .filter(|one| Self::reads(one, &revoked))
            .cloned()
            .collect();
        let dropped = all.len() != raw.len();
        if !change(&mut all) && !dropped {
            return Ok(());
        }
        if all.is_empty() {
            match std::fs::remove_file(&file) {
                Err(none) if none.kind() == std::io::ErrorKind::NotFound => {}
                Err(other) => return Err(other),
                Ok(()) => {}
            }
        } else {
            let text = serde_json::to_string_pretty(&all).map_err(std::io::Error::other)?;
            crate::rewrite::replace(
                root,
                &file,
                format!("{text}\n").as_bytes(),
                crate::rewrite::Mode::Private,
            )?;
        }
        self.compact_revoked(&all);
        Ok(())
    }

    /// **Drops from the revoked list the nonces of entries no longer in the store** `kept`
    /// (the store was just written), and a list that cannot be read altogether, which the
    /// store written afresh no longer needs. A nonce another process appended since is kept
    /// where its entry is still there. Best effort: a list left as it was still fails closed.
    fn compact_revoked(&self, kept: &[Stored]) {
        let Some(file) = self.revoked_file() else {
            return;
        };
        let live: std::collections::HashSet<&str> =
            kept.iter().map(|one| one.nonce.as_str()).collect();
        let done = match revoked_on_disk(&file) {
            Some(names) => {
                let mut keep: Vec<&String> = names
                    .iter()
                    .filter(|nonce| live.contains(nonce.as_str()))
                    .collect();
                if keep.len() == names.len() {
                    return;
                }
                keep.sort();
                if keep.is_empty() {
                    std::fs::remove_file(&file)
                } else {
                    let text: String = keep.iter().map(|nonce| format!("{nonce}\n")).collect();
                    let Some(root) = self.stored.as_ref() else {
                        return;
                    };
                    crate::rewrite::replace(
                        root,
                        &file,
                        text.as_bytes(),
                        crate::rewrite::Mode::Private,
                    )
                }
            }
            None => std::fs::remove_file(&file),
        };
        if let Err(why) = done {
            tracing::warn!("purlis: the revoked pool login list was not compacted ({why})");
        }
    }

    /// Takes the kept opt-ins `matching` names out of the store, and says whether it could.
    fn take_out(
        &self,
        wait: std::time::Duration,
        matching: impl Fn(&Stored) -> bool,
    ) -> std::io::Result<()> {
        if self.stored.is_none() {
            return Ok(());
        }
        self.update(wait, |all| {
            let before = all.len();
            all.retain(|one| !matching(one));
            all.len() != before
        })
    }

    /// **[`Self::take_out`], and where it could not, the opt-ins are held removed anyway**
    /// ([`Self::revoke_within`]): the error is answered, with whether the removal lasts, and they no
    /// longer apply.
    fn take_out_or_revoke(
        &self,
        wait: std::time::Duration,
        matching: impl Fn(&Stored) -> bool,
    ) -> Result<(), NotTaken> {
        let Err(why) = self.take_out(wait, &matching) else {
            return Ok(());
        };
        let nonces = self
            .read_raw()
            .iter()
            .filter(|one| matching(one))
            .map(|one| one.nonce.clone())
            .filter(|nonce| !nonce.is_empty())
            .collect();
        let lasting = self.revoke_within(wait, nonces);
        // The one line the failure is told in: what the store said, and whether it lasts.
        tracing::warn!(
            "purlis: a pool login opt-in could not be taken out of the store ({why}); {}",
            if lasting {
                "the removal is held across a restart"
            } else {
                "the removal holds for this run only"
            }
        );
        Err(NotTaken { why, lasting })
    }

    /// The person opts `persona`'s login `login` (its identity), declared as `name`, in for the
    /// pool as `bound` says.
    pub fn allow(&self, persona: &str, login: &str, name: &str, bound: Bound) {
        self.held().remove(&Self::key(persona, login, &bound));
        if self.stored.is_some() {
            let mut full = false;
            let done = self.update(WAIT, |all| {
                all.retain(|one| {
                    !(one.persona == persona && one.login == login && one.bound.pool == bound.pool)
                });
                full = all.len() >= MOST_KEPT;
                if !full {
                    all.push(Stored {
                        nonce: ulid::Ulid::generate().to_string(),
                        persona: persona.to_owned(),
                        login: login.to_owned(),
                        name: name.to_owned(),
                        bound: bound.clone(),
                    });
                }
                !full
            });
            match done {
                Ok(()) if !full => return,
                // A full file keeps no more: the answer stands for this run, as it always did.
                Ok(()) => {}
                Err(why) => {
                    tracing::warn!("purlis: the pool login opt-ins were not kept ({why})");
                }
            }
        }
        self.held().insert(
            Self::key(persona, login, &bound),
            Given {
                bound,
                allowed: true,
                name: name.to_owned(),
            },
        );
    }

    /// The person keeps `persona`'s login `login` (declared as `name`) off on the pool as
    /// `bound` says it is, for this run alone: it takes the opt-in kept for it away. **A removal
    /// the store could not take is answered, and the opt-in no longer applies**: it is held
    /// removed ([`REVOKED_IN_CONFIG`]), and the refusal stands for this run either way.
    pub fn keep_off(
        &self,
        persona: &str,
        login: &str,
        name: &str,
        bound: Bound,
    ) -> Result<(), NotTaken> {
        self.keep_off_within(WAIT, persona, login, name, bound)
    }

    fn keep_off_within(
        &self,
        wait: std::time::Duration,
        persona: &str,
        login: &str,
        name: &str,
        bound: Bound,
    ) -> Result<(), NotTaken> {
        let taken = self.take_out_or_revoke(wait, |one| {
            one.persona == persona && one.login == login && one.bound.pool == bound.pool
        });
        self.held().insert(
            Self::key(persona, login, &bound),
            Given {
                bound,
                allowed: false,
                name: name.to_owned(),
            },
        );
        taken
    }

    /// Every answer given about pool `pool`: its mark was taken back (#4071), or it was
    /// forgotten. **A removal the store could not take is answered, and the opt-ins no longer
    /// apply** ([`REVOKED_IN_CONFIG`]).
    pub fn forget_pool(&self, pool: &str) -> Result<(), NotTaken> {
        self.forget_pool_within(WAIT, pool)
    }

    fn forget_pool_within(&self, wait: std::time::Duration, pool: &str) -> Result<(), NotTaken> {
        self.held().retain(|(_, _, of), _| of != pool);
        self.take_out_or_revoke(wait, |one| one.bound.pool == pool)
    }

    /// **The person removes the opt-in** of `persona`'s login `login` on pool `pool` (the
    /// Granted list's Remove): the next login asks. Whether one was there, or why it could not be
    /// taken out of the store (a store another process holds is not written): then it is held
    /// removed all the same ([`REVOKED_IN_CONFIG`]) and no longer applies.
    pub fn remove(&self, persona: &str, login: &str, pool: &str) -> Result<bool, NotTaken> {
        self.remove_within(WAIT, persona, login, pool)
    }

    fn remove_within(
        &self,
        wait: std::time::Duration,
        persona: &str,
        login: &str,
        pool: &str,
    ) -> Result<bool, NotTaken> {
        let was = self
            .granted()
            .iter()
            .any(|one| one.persona == persona && one.login == login && one.pool == pool);
        self.held()
            .remove(&(persona.to_owned(), login.to_owned(), pool.to_owned()));
        // A removal the store could not take is answered, and the opt-in no longer applies.
        self.take_out_or_revoke(wait, |one| {
            one.persona == persona && one.login == login && one.bound.pool == pool
        })?;
        Ok(was)
    }

    /// **The opt-ins in force**, for the Granted list: kept ones, as the store and its revoked
    /// list say now, and this run's, never a refusal.
    pub fn granted(&self) -> Vec<Granted> {
        let shown = |login: &str, name: &str| if name.is_empty() { login } else { name }.to_owned();
        let kept = self.read().into_iter().map(|one| Granted {
            name: shown(&one.login, &one.name),
            persona: one.persona,
            login: one.login,
            pool: one.bound.pool,
        });
        let mut all: Vec<Granted> = kept
            .chain(self.held().iter().filter(|(_, given)| given.allowed).map(
                |((persona, login, pool), given)| Granted {
                    persona: persona.clone(),
                    login: login.clone(),
                    name: shown(login, &given.name),
                    pool: pool.clone(),
                },
            ))
            .collect();
        all.sort_by(|a, b| (&a.pool, &a.persona, &a.login).cmp(&(&b.pool, &b.persona, &b.login)));
        all.dedup_by(|a, b| (&a.pool, &a.persona, &a.login) == (&b.pool, &b.persona, &b.login));
        all
    }

    /// Where `persona`'s login `login` stands on the pool as `now` says it is. **The store and
    /// its revoked list are looked at before this run's memory**, so a removal or a yes another
    /// process made is seen without a restart.
    pub fn standing(&self, persona: &str, login: &str, now: &Bound) -> Standing {
        if let Some(one) = self
            .read()
            .into_iter()
            .find(|one| one.persona == persona && one.login == login && one.bound.pool == now.pool)
        {
            return if one.bound == *now {
                Standing::Allowed
            } else {
                Standing::Changed
            };
        }
        match self.held().get(&Self::key(persona, login, now)) {
            None => Standing::Unasked,
            Some(given) if given.bound != *now => Standing::Changed,
            Some(given) if given.allowed => Standing::Allowed,
            Some(_) => Standing::KeptOff,
        }
    }
}

#[cfg(test)]
mod tests;
