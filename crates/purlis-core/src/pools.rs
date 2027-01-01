// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A Docker pool, added and removed from the window** (spec #2041, #2044, #2679).
//!
//! - **Adding a pool makes its one runner and pairs it at once** ([`add`]): the pool is recorded
//!   ([`crate::runners::record_pool`]), its runner's container is made from the pool's image,
//!   suspending itself after the pool's time without a link (#3471), confined and held to its
//!   limits ([`crate::dockerpool::Docker::make`]), paired through the
//!   connector ([`crate::dockerpool::Docker::pair`]), and its device id and key kept once
//!   ([`crate::runners::keep`]). Anything that fails takes back what this add made, the pool
//!   included, and says what it could not.
//! - **Removing a pool removes its runner whole first** ([`remove`],
//!   [`crate::runners::remove`]), and forgets the pool once its runner is gone, so a removal
//!   that leaves something can be asked again.
//!
//! - **After an update, a pool of purlis's own image follows the desktop's version, side by
//!   side** ([`follow`], #2749, ruled 2026-10-20): a runner of the image of the desktop's
//!   version is made beside the pool's, checked and paired, kept as the pool's runner, and the
//!   one it replaces is kept draining: it keeps its chats and starts no new one, and once its
//!   last chat has ended its sign-ins are carried to the pool's runner and it is removed
//!   ([`drain`], #4011, #4055). A pool of a team's own image is never moved.
//!
//! A pool's chats start on its one runner that is not draining: the one called by the pool's
//! name, or the one made beside it after an update.
//!
//! - **A runner removed outside purlis is made again on the person's word** ([`make_again`],
//!   #4149): Docker lists no container of its id, so no link to it comes back. Its pool's row
//!   and a refused start offer Make the runner again, which makes a runner beside it from the
//!   pool's own image and limits, carries the sign-ins of its home where that is still there,
//!   pairs it, keeps it as the pool's runner and removes the gone one.
//!
//! - **A cluster pool is added with its runner claimed and paired at once** ([`add_cluster`],
//!   #3292): the pool is recorded with the cluster operator key the person checked, a kept
//!   runner is claimed from the cluster's Pool as who the kubeconfig is, waited on until the
//!   operator vouches for its key, paired over this desktop's own `kubectl exec` and kept. What
//!   fails deletes the claim and forgets the pool. Removing it deletes its claim, and with it its
//!   runner ([`remove_cluster`]).

use std::path::Path;

use purlis_session_protocol::hostlink::Pinned;

use crate::dockerpool::{Docker, Gone, Missing, Runner};
use crate::profilestore::sign_in::Standing;
use crate::runners::{self, Kept, Pool, Refused, Removed, Unpair};

/// **Adds `pool` on this machine**, with `docker`: records it, makes and checks its runner,
/// pairs it with `desktop` (this desktop's device id and public link key) and keeps what the
/// runner answered, once. The runner it kept.
///
/// What fails takes back what this add made: the runner's container and home volume, and the
/// pool's record. A part that could not be taken back is said with the refusal, with the
/// command that removes it.
pub fn add(
    config_root: &Path,
    docker: &Docker,
    pool: &Pool,
    desktop: &Pinned,
) -> Result<Kept, Refused> {
    add_with(
        config_root,
        docker,
        pool,
        desktop,
        &crate::dockerpool::remade_name,
    )
}

/// [`add`], a name for its runner drawn by `draw` where the pool's is taken
/// ([`runners::name_for_a_new_runner`]).
fn add_with(
    config_root: &Path,
    docker: &Docker,
    pool: &Pool,
    desktop: &Pinned,
    draw: &runners::Draw<'_>,
) -> Result<Kept, Refused> {
    // Held across the whole add, so a removal of this pool, or another add of it, waits.
    let docker = &docker.recording_pulls_in(config_root);
    let locked = runners::lock(config_root);
    // Named after the pool, unless a runner left behind on another engine has that name
    // (#8473): read under the lock, which a removal that leaves one behind writes under.
    let name = runners::name_for_a_new_runner(config_root, pool.name(), pool.name(), draw)?;
    let name = name.as_str();
    runners::record_pool_locked(config_root, pool, &locked)?;
    let made = docker
        .declared(pool.image())
        .and_then(|(user, home)| {
            let named = |name: &str| {
                Runner::new(name, pool.image().clone(), user, &home).map(|runner| {
                    runner
                        .of_desktop(&desktop.device)
                        .limited(pool.limits())
                        .suspending_after(pool.suspend_after())
                })
            };
            let runner = named(name)?;
            // An add that was stopped, or a pool forgotten here, left a runner of this name there
            // (D8). Its home may hold conversations, so it is left as it is, and this one is
            // named otherwise.
            match docker.name_taken(&runner)? {
                None => Ok(runner),
                Some(why) => {
                    tracing::warn!("purlis: the runner of {name} is given another name: {why}");
                    named(&draw(pool.name())?)
                }
            }
        })
        .and_then(|runner| docker.make_for(&runner, Some(&runners::desktop_label(config_root))));
    let made = match made {
        Ok(made) => made,
        Err(why) => {
            let why = Refused::Other(own_time_said(pool, why.0));
            return Err(forgotten(config_root, pool, why, &locked));
        }
    };
    let kept = docker
        .pair(&made, desktop)
        .map_err(|why| Refused::Other(why.0))
        .and_then(|answered| {
            runners::keep_for_its_pool(config_root, pool.name(), &made, &answered, desktop, &locked)
        })
        .map(|kept| noted_where_made(config_root, docker, kept, &locked));
    match kept {
        Ok(kept) => Ok(kept),
        Err(why) => {
            let why = match docker.remove(&made) {
                Ok(()) => why,
                Err(left) => Refused::Other(format!(
                    "{why}; and its runner could not all be removed ({left}): remove the \
                     container {} and the volume {} with docker",
                    made.container.as_str(),
                    made.runner.volume()
                )),
            };
            Err(forgotten(config_root, pool, why, &locked))
        }
    }
}

/// `why` its runner could not be made, with the likely cause where the pool has a time of its
/// own before its runner suspends (#3471): a runner image of a purlis before that refuses
/// `--suspends-unlinked=<duration>` and exits as it starts.
fn own_time_said(pool: &Pool, why: String) -> String {
    if pool.set().suspend_after.is_none() {
        return why;
    }
    format!(
        "{why}. This pool has its own Suspends after, which its runner is started with; a runner \
         image whose purlis is older than that setting refuses it and stops as it starts, so \
         build the image from a current purlis or leave Suspends after empty"
    )
}

/// `why`, once `pool`'s record is forgotten; a record that could not be is said with it.
fn forgotten(config_root: &Path, pool: &Pool, why: Refused, locked: &runners::Locked) -> Refused {
    match runners::forget_pool_locked(config_root, pool.name(), locked) {
        Ok(()) => why,
        Err(left) => Refused::Other(format!(
            "{why}; and the pool could not be forgotten ({left})"
        )),
    }
}

/// **Whether the pool `name`'s runner is on another engine than `docker` reaches** (#4325), by the
/// engine that made it. Not where no engine was noted of it, or none says which it is now.
pub fn on_another_engine(config_root: &Path, docker: &Docker, name: &str) -> bool {
    let Ok(kept) = runners::runner_for(config_root, name) else {
        return false;
    };
    let Some(made_on) = kept.engine.as_deref() else {
        return false;
    };
    matches!(docker.engine_id(), Ok(Some(now)) if now != made_on)
}

/// **Removes the pool `name`**: its runner whole ([`runners::remove`]), with `unpair` taking
/// this desktop out of its peers when its link is up, then the pool's record once its runner is
/// gone. A pool whose runner was never kept is forgotten at once. What [`runners::remove`] did,
/// where it ran. Refused, with nothing removed, where a runner of the pool is held for its chats'
/// conversations ([`held_of`]): only [`remove_discarding`], naming it, discards them.
pub fn remove(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
) -> Result<Option<Removed>, Refused> {
    remove_discarding(config_root, docker, name, unpair, &[])
}

/// **[`remove`], discarding the conversations of the held runners `discarding` names** (#4860,
/// D-4860-1): the runners the person's question named, and asked again about, as Discard does. A
/// runner of the pool held now that it does not name, one held since the question was asked among
/// them, refuses the whole removal, with nothing removed, so no conversation goes that the person
/// was not asked about. A held runner is never kept once its pool is gone.
pub fn remove_discarding(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
    discarding: &[String],
) -> Result<Option<Removed>, Refused> {
    let locked = runners::lock(config_root);
    if !runners::pools(config_root)?
        .iter()
        .any(|pool| pool.name() == name)
    {
        return Err(Refused::Other(format!(
            "no pool named {name} is on this machine"
        )));
    }
    // Every runner of the pool, a draining one too (#2749), the pool's current one last.
    let mut of_it: Vec<runners::Kept> = runners::read(config_root)?
        .into_iter()
        .filter(|kept| kept.pool() == name)
        .collect();
    let unasked: Vec<String> = held_among(docker, &of_it)
        .into_iter()
        .filter(|held| !discarding.contains(held))
        .collect();
    if !unasked.is_empty() {
        return Err(Refused::Other(format!(
            "{} of pool {name} may hold chats' conversations that you were not asked about, so \
             nothing was removed. Remove the pool again to see {}",
            runners_said(&unasked),
            if unasked.len() == 1 { "it" } else { "them" }
        )));
    }
    of_it.sort_by_key(|kept| !kept.draining);
    let mut removed = None;
    let mut all_gone = true;
    for kept in of_it {
        let mut one = runners::remove_locked(config_root, docker, kept.name(), unpair, &locked)?;
        all_gone &= one.forgotten;
        one.earlier = removed.as_ref().and_then(runners::Removed::left);
        removed = Some(one);
    }
    if all_gone {
        runners::forget_pool_locked(config_root, name, &locked)?;
        // Every workspace that ran its chats on it runs them on this machine again.
        drop_dispatch_grants_of(config_root, name);
        crate::machine::update(config_root, |store| {
            for recent in &mut store.recents {
                recent.forget_pool(name);
            }
        })
        .map_err(|why| {
            Refused::Other(format!(
                "pool {name} was removed, but the workspaces that ran their chats on it could \
                 not be set back to this machine: {why}"
            ))
        })?;
    }
    Ok(removed)
}

/// **Takes the dispatch grants that name the pool `name` away in every project this machine has
/// opened** (#9677): a pool removed and added again under its name inherits none of what the
/// person answered for the old one. Best effort, as the record is: a grant that could not be
/// taken away is said, and the pool's removal goes on.
fn drop_dispatch_grants_of(config_root: &Path, name: &str) {
    for recent in crate::machine::read(config_root).store.recents {
        if let Err(why) = crate::sandbox::local::drop_dispatch_pool_named(&recent.plane, name) {
            tracing::warn!(
                "purlis: the pool grants for {name} in {} were not taken away ({why})",
                recent.plane.display()
            );
        }
    }
}

/// **Pool `name`'s Remove, where a pin change was found of it** (#6270, ADR 0123 §3): decided from
/// `found`, the changes already found ([`crate::poolsetup::pinchange::found_now`]), so Remove
/// never contacts the machine to decide, and forgets the pool even once the machine is
/// unreachable. `None` where no change was found of it: the usual Remove is for it. Where one
/// was, and `elsewhere` says the person was not told the pool is only forgotten here, nothing is
/// done; else it is forgotten here ([`forget_untrusted`]), saying what stays on the machine.
pub fn forget_where_untrusted(
    config_root: &Path,
    name: &str,
    elsewhere: bool,
    found: &[crate::poolsetup::pinchange::PinChange],
) -> Option<Result<Vec<LeftThere>, Refused>> {
    if !found.iter().any(|change| change.pool == name) {
        return None;
    }
    if !elsewhere {
        return Some(Err(Refused::Other(format!(
            "Pool {name}'s machine isn't the one you trusted any more, so nothing was removed. \
             Look at its row, and remove it again."
        ))));
    }
    Some(forget_untrusted(config_root, name))
}

/// **Removes pool `name`, on a machine whose pin no longer holds or that doesn't answer, by
/// forgetting it here** (#6270, ADR 0123 §3): nothing is sent to that machine, so its runners'
/// containers and homes stay there, and this machine stays listed as their peer in those homes.
/// What stays, and the commands that remove it on that machine, are answered. Refused for a pool
/// on this machine.
pub fn forget_untrusted(config_root: &Path, name: &str) -> Result<Vec<LeftThere>, Refused> {
    let locked = runners::lock(config_root);
    let pool = runners::pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| Refused::Other(format!("no pool named {name} is on this machine")))?;
    let host = match pool.remote_engine() {
        Some(runners::RemoteEngine::Ssh(remote)) => remote.route.host().to_owned(),
        Some(runners::RemoteEngine::Tls(remote)) => remote.route.host().to_owned(),
        None => {
            return Err(Refused::Other(format!(
                "pool {name} runs on this machine's Docker, so it is removed, never only \
                 forgotten"
            )));
        }
    };
    let of_it: Vec<runners::Kept> = runners::read(config_root)?
        .into_iter()
        .filter(|kept| kept.pool() == name)
        .collect();
    let mut left = Vec::new();
    for kept in &of_it {
        runners::forget_locked(config_root, kept.name(), &locked)?;
        left.push(LeftThere {
            runner: kept.name().to_owned(),
            container: kept.made.container.as_str().to_owned(),
            volume: kept.made.runner.volume(),
            host: host.clone(),
        });
    }
    runners::forget_pool_locked(config_root, name, &locked)?;
    drop_dispatch_grants_of(config_root, name);
    crate::machine::update(config_root, |store| {
        for recent in &mut store.recents {
            recent.forget_pool(name);
        }
    })
    .map_err(|why| {
        Refused::Other(format!(
            "pool {name} was forgotten, but the workspaces that ran their chats on it could not \
             be set back to this machine: {why}"
        ))
    })?;
    Ok(left)
}

/// **What a pool forgotten here leaves on its machine, of one of its runners** (#6270, #7873):
/// the runner's container and home volume, and the machine that holds them. Kept apart, not as
/// one sentence, so whoever shows it makes each part safe on its own and never cuts the machine's
/// name, or the commands, out of the whole ([`LeftThere::said`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LeftThere {
    /// The runner's name.
    pub runner: String,
    /// Its container's id.
    pub container: String,
    /// Its home volume.
    pub volume: String,
    /// The machine that holds them, as its pool reaches it.
    pub host: String,
}

impl LeftThere {
    /// What stays, and the commands that remove it on its machine, as the window says it.
    pub fn said(&self) -> String {
        let LeftThere {
            runner,
            container,
            volume,
            host,
        } = self;
        // The runner keeps its peers in its home, so this machine is listed there until the
        // volume goes.
        format!(
            "Runner {runner}'s container {container} and its home volume {volume} stay on \
             {host}, with everything chats left in them, and {host} still lists this machine as \
             the runner's peer. To remove them, run this on {host}: docker container rm --force \
             {container} && docker volume rm --force {volume}"
        )
    }

    /// What every runner of `left` leaves on its machine, said one after the other.
    pub fn all_said(left: &[LeftThere]) -> String {
        left.iter()
            .map(LeftThere::said)
            .collect::<Vec<_>>()
            .join(" ")
    }
}

/// `runner a`, or `runners a, b and c`, for a sentence the window shows.
fn runners_said(names: &[String]) -> String {
    match names {
        [one] => format!("runner {one}"),
        [rest @ .., last] => format!("runners {} and {last}", rest.join(", ")),
        [] => "no runner".to_owned(),
    }
}

/// **The runners of pool `pool` that hold, or may hold, their chats' conversations** (#4860), by
/// name: what removing the pool asks about before it discards them. Held ones, as the window shows
/// them: noted held, or draining and found as a look would hold them ([`DrainLook::Held`]). And
/// those no look has read yet: a draining runner stopped before its drain began, one whose home
/// Docker keeps after its container went, or one Docker cannot say anything of. Only a draining
/// runner a look asks (it runs), or one known to have no chat left, is not named.
pub fn held_of(config_root: &Path, docker: &Docker, pool: &str) -> Result<Vec<String>, Refused> {
    let of_it: Vec<Kept> = runners::read(config_root)?
        .into_iter()
        .filter(|kept| kept.pool() == pool)
        .collect();
    Ok(held_among(docker, &of_it))
}

/// The runners among `kept` that hold, or may hold, a conversation ([`held_of`]).
fn held_among(docker: &Docker, kept: &[Kept]) -> Vec<String> {
    kept.iter()
        .filter(|kept| {
            kept.draining
                && (kept.held
                    || match docker.ran(&kept.made) {
                        Ok(ran) => {
                            !matches!(drain_look(kept, ran), DrainLook::Ask | DrainLook::NoChat)
                        }
                        Err(_) => !matches!(
                            docker.gone(&kept.made),
                            Ok(Some(crate::dockerpool::Gone { home_kept: false }))
                        ),
                    })
        })
        .map(|kept| kept.name().to_owned())
        .collect()
}

/// **What names pool `name` on this machine** (#4678), plane by plane in the order this machine
/// keeps them: the projects and workspaces [`remove`] sets back to this machine, which its
/// question names before anything is removed. A plane where nothing names it isn't listed.
/// Refused, with why, where this machine's store can't be read at all: nothing there is known,
/// so it is never said that nothing names the pool.
pub fn named_by(
    config_root: &Path,
    name: &str,
) -> Result<Vec<(std::path::PathBuf, crate::machine::NamingPool)>, String> {
    let loaded = crate::machine::read(config_root);
    if let Some(why) = loaded.unreadable {
        return Err(why);
    }
    Ok(loaded
        .store
        .recents
        .iter()
        .map(|recent| (recent.plane.clone(), recent.naming_pool(name)))
        .filter(|(_, naming)| !naming.is_empty())
        .collect())
}

/// Where the person removes a pool, as Settings names it.
pub const SETTING: &str = "Settings › This machine › Pools";

/// **Which pool `workspace` of the plane at `plane` runs its chats on, on this machine**
/// (#2679, #2046): `None` for this machine, the pool where the order of [`chat_place`] names one
/// this machine keeps with its runner, and refused, in words, where it names one it does not
/// keep: such a chat starts nowhere, and is never started here in its place.
pub fn runs_on(
    config_root: &Path,
    plane: &Path,
    workspace: Option<&str>,
) -> Result<Option<String>, String> {
    Ok(chat_place(config_root, plane, workspace, None)?.pool)
}

/// **Where a chat runs and why, with the pool it names checked** (#4536, ruled 2026-11-01): the
/// order is [`crate::machine::Store::chat_place`]'s. A chat at the project's root runs on this
/// machine, since code moves to a runner by a workspace's clones, and a start that chose a pool
/// for one is refused and never run here in its place.
pub fn chat_place(
    config_root: &Path,
    plane: &Path,
    workspace: Option<&str>,
    start: Option<&crate::machine::StartChoice>,
) -> Result<crate::machine::ChatPlace, String> {
    use crate::machine::{ChatPlace, PlaceLevel, StartChoice};
    let Some(workspace) = workspace else {
        return match start {
            Some(StartChoice::Pool(pool)) => Err(format!(
                "A chat at the project's root runs on this machine, so it can't start on pool \
                 {pool}. Start it in a workspace."
            )),
            Some(StartChoice::ThisMachine) => Ok(ChatPlace {
                pool: None,
                level: PlaceLevel::Start,
            }),
            None => Ok(ChatPlace {
                pool: None,
                level: PlaceLevel::Default,
            }),
        };
    };
    let loaded = crate::machine::read(config_root);
    // **Where its chats run isn't known while the store can't be read** (ruled 2026-11-08): a
    // start in a workspace is refused rather than run here in a pool's place. One that chose
    // where it runs needs nothing the store says, and a platform that keeps no store has no pool.
    if let (Some(why), None, Ok(())) = (&loaded.unreadable, start, crate::machine::supported()) {
        return Err(format!(
            "Where this chat runs is kept in {}, and purlis can't read it ({why}), so the chat \
             wasn't started. Make it a plain file purlis can read, or move it aside, then start \
             the chat again.",
            crate::machine::file(config_root).display()
        ));
    }
    let place = loaded.store.chat_place(plane, workspace, start);
    let Some(pool) = &place.pool else {
        return Ok(place);
    };
    if let Err(missing) = runners::runner_of(config_root, pool) {
        return Err(match place.level {
            PlaceLevel::Project => format!(
                "This project runs its chats on pool {pool}: {missing}. Choose where its chats \
                 run in its settings, or add the pool again in {SETTING}."
            ),
            PlaceLevel::Start => format!(
                "This chat was to start on pool {pool}: {missing}. Choose another place, or add \
                 the pool again in {SETTING}."
            ),
            PlaceLevel::Workspace | PlaceLevel::Default => format!(
                "Workspace {workspace} runs its chats on pool {pool}: {missing}. Choose where \
                 its chats run in its settings, or add the pool again in {SETTING}."
            ),
        });
    }
    Ok(place)
}

/// **Keeps where chat `number` runs** (#4590), as it goes to its runner. Nothing is kept for a
/// pool this machine doesn't keep: a removal forgets the pool's chats after it forgets the pool,
/// so a keep that races one is either seen here or taken out by it.
pub fn keep_chat_on_pool(
    config_root: &Path,
    plane: &Path,
    number: u32,
    pool: &str,
    workspace: &str,
) -> Result<(), String> {
    crate::machine::update(config_root, |store| {
        if let Ok(runner) = runners::runner_of(config_root, pool) {
            store.keep_chat_on_pool(
                plane,
                number,
                crate::machine::ChatOnPool {
                    pool: pool.to_owned(),
                    workspace: workspace.to_owned(),
                    // Only a Docker pool's runners drain, one at a time.
                    runner: match runner {
                        runners::Reached::Docker(kept) => Some(kept.name().to_owned()),
                        runners::Reached::Cluster(..) | runners::Reached::Host(..) => None,
                    },
                    rest: Default::default(),
                },
            );
        }
    })
    .map(|_| ())
    .map_err(|why| why.to_string())
}

/// **Keeps where chat `number` runs, as a restart found it** (#4683, #5393): on one of the pool's
/// runners, and the record can't say which, so a draining one is held by it only while it says it
/// runs a chat ([`work_owed_from`]).
pub fn keep_chat_found_on_pool(
    config_root: &Path,
    plane: &Path,
    number: u32,
    pool: &str,
    workspace: &str,
) -> Result<(), String> {
    crate::machine::update(config_root, |store| {
        if runners::runner_of(config_root, pool).is_ok() {
            store.keep_chat_on_pool(
                plane,
                number,
                crate::machine::ChatOnPool {
                    pool: pool.to_owned(),
                    workspace: workspace.to_owned(),
                    runner: None,
                    rest: Default::default(),
                },
            );
        }
    })
    .map(|_| ())
    .map_err(|why| why.to_string())
}

/// **The projects whose work on the draining runner `runner` of `pool` may not have come back**
/// (#5393), by their folders: each that still owes a fetch from the pool, or keeps a chat recorded
/// on that runner. A chat kept on the pool's next runner holds nothing back, and nor does one
/// whose record can't say which runner it is on (one a restart found, or kept before records named
/// one): whether it runs on this runner is the runner's own to say, and the drain asks it
/// (`chats_on`). Counted here, such a record held every older runner of the pool for as long as
/// its chat lived, and each look linked to all of them (2026-11-26). Why, where the
/// records can't be read, which says nothing of what is owed. Each comes with when it was last
/// opened, which the Pools group says beside it (#5461).
pub fn work_owed_from(config_root: &Path, pool: &str, runner: &str) -> Result<Vec<Owing>, String> {
    let loaded = crate::machine::read(config_root);
    if let Some(why) = loaded.unreadable {
        return Err(why);
    }
    Ok(loaded
        .store
        .recents
        .iter()
        .filter(|recent| {
            recent.branches_to_fetch.contains_key(pool)
                || recent
                    .chats_on_pools
                    .values()
                    .any(|chat| chat.pool == pool && chat.runner.as_deref() == Some(runner))
        })
        .map(|recent| Owing {
            plane: recent.plane.clone(),
            opened: recent.opened,
        })
        .collect())
}

/// **The projects that keep a chat on `pool` whose record can't say which runner it is on**, by
/// their folders: what a draining runner of the pool may hold that [`work_owed_from`] does not
/// count. A runner that lists what it holds says whether that chat's work is on it; one too old to
/// list (before 1.69) can't, so its drain counts these against it (2026-11-26). Why, where the
/// records can't be read.
pub fn chats_of_no_recorded_runner(config_root: &Path, pool: &str) -> Result<Vec<Owing>, String> {
    let loaded = crate::machine::read(config_root);
    if let Some(why) = loaded.unreadable {
        return Err(why);
    }
    Ok(loaded
        .store
        .recents
        .iter()
        .filter(|recent| {
            recent
                .chats_on_pools
                .values()
                .any(|chat| chat.pool == pool && chat.runner.is_none())
        })
        .map(|recent| Owing {
            plane: recent.plane.clone(),
            opened: recent.opened,
        })
        .collect())
}

/// **A project that may still have work to fetch from a draining runner** ([`work_owed_from`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Owing {
    /// The project's folder.
    pub plane: std::path::PathBuf,
    /// When it was last opened on this machine, in seconds since the epoch: only an open project
    /// fetches, so the Pools group says how long it has been (#5461).
    pub opened: u64,
}

/// How [`crate::codelink::held::not_home`] begins to say a runner lists no repository of the
/// project's own.
const NO_OWN_REPOSITORY: &str = "the runner no longer holds the project's own repository";

/// **What the draining runner holds that no fetch brings here** (ruled 2026-11-07), in sentences:
/// none only where every repository it keeps is proved home ([`crate::codelink::held::not_home`])
/// against a folder this machine knows of its project, as a fresh runner's is. A fetch brings
/// only the branches of the clones that are here, so a clone only on the runner, a clone or
/// workspace removed or renamed here, a commit on no branch and a stash are each said, and so is
/// the work of a project no folder here holds. **A branch tip purlis already fetched from a
/// runner into the project is home** (ruled 2026-11-07, [`crate::tipsfetched`]), though it was
/// squashed or rebased here since, or its clone or workspace removed or renamed. `unread` is
/// what the runner could not look through. Why, where this machine's records can't be read.
pub fn left_beyond_a_fetch(
    config_root: &Path,
    held: &[crate::codelink::held::Held],
    unread: &[String],
) -> Result<Vec<String>, String> {
    let loaded = crate::machine::read(config_root);
    if let Some(why) = loaded.unreadable {
        return Err(why);
    }
    let known: Vec<&Path> = loaded
        .store
        .recents
        .iter()
        .map(|recent| recent.plane.as_path())
        .collect();
    let held = without_tips_fetched(held, |project| {
        crate::tipsfetched::read(config_root, project)
    });
    Ok(left_beyond_a_fetch_in(&known, &held, unread))
}

/// `held`, without each branch, and each `HEAD`, at a tip purlis fetched into its project
/// (`fetched` answers a project's), which came here once and so is home. A stash is never one:
/// no fetch brings it.
fn without_tips_fetched(
    held: &[crate::codelink::held::Held],
    fetched: impl Fn(&str) -> Vec<String>,
) -> Vec<crate::codelink::held::Held> {
    let mut of: std::collections::BTreeMap<&str, Vec<String>> = std::collections::BTreeMap::new();
    held.iter()
        .map(|one| {
            let tips = of
                .entry(one.project.as_str())
                .or_insert_with(|| fetched(&one.project));
            let mut one = one.clone();
            one.refs.retain(|kept| {
                let a_tip = kept.name == crate::codelink::held::HEAD
                    || kept.name.starts_with(crate::codelink::HEADS);
                !(a_tip && tips.contains(&kept.oid))
            });
            one
        })
        .collect()
}

/// [`left_beyond_a_fetch`], with each project found among the folders `known`.
pub fn left_beyond_a_fetch_in(
    known: &[&Path],
    held: &[crate::codelink::held::Held],
    unread: &[String],
) -> Vec<String> {
    let mut left: Vec<String> = unread.to_vec();
    let mut projects: Vec<&str> = held.iter().map(|one| one.project.as_str()).collect();
    projects.sort_unstable();
    projects.dedup();
    for project in projects {
        let of: Vec<crate::codelink::held::Held> = held
            .iter()
            .filter(|one| one.project == project)
            .cloned()
            .collect();
        // A folder that holds no commit and no change holds nothing to lose.
        if of
            .iter()
            .all(|one| one.refs.is_empty() && one.changed.is_empty())
        {
            continue;
        }
        // Two folders here may be one project: its work is home where either has all of it.
        let mut missing: Option<(String, Vec<String>)> = None;
        let mut home = false;
        for &root in known {
            if !crate::scaffold::planefile::id_to_hold_by(root).is_ok_and(|id| id == project) {
                continue;
            }
            let mut lacks = crate::codelink::held::not_home(root, project, &of, &[]);
            // A project whose folder is no git repository was never sent as one, so the runner
            // holds none of it: only its clones can be proved, and are.
            if !crate::codelink::a_repository(root) && !of.iter().any(|one| one.path.is_empty()) {
                lacks.retain(|one| !one.starts_with(NO_OWN_REPOSITORY));
            }
            if lacks.is_empty() {
                home = true;
                break;
            }
            if missing.is_none() {
                let name = root.file_name().map_or_else(
                    || root.display().to_string(),
                    |name| name.to_string_lossy().into_owned(),
                );
                missing = Some((name, lacks));
            }
        }
        if home {
            continue;
        }
        match missing {
            Some((name, lacks)) => {
                left.extend(
                    lacks
                        .into_iter()
                        .map(|one| format!("in project {name}, {one}")),
                );
            }
            None => left.push(format!(
                "work of a project no folder on this machine holds, which the runner keeps as \
                 {project}"
            )),
        }
    }
    crate::codelink::held::marked(left)
}

/// **Chat `number` no longer runs where it was kept** (#4590): no restart asks for it, and its
/// branches are still to come back. Nothing is written for a chat with no record, which is every
/// chat of this machine.
pub fn leave_chat_on_pool(config_root: &Path, plane: &Path, number: u32) -> Result<(), String> {
    if chat_on_pool(config_root, plane, number).is_none() {
        return Ok(());
    }
    crate::machine::update(config_root, |store| {
        store.leave_chat_on_pool(plane, number);
    })
    .map(|_| ())
    .map_err(|why| why.to_string())
}

/// Forgets chat `number`, which never started on the pool it was kept for (#4590).
pub fn forget_chat_on_pool(config_root: &Path, plane: &Path, number: u32) -> Result<(), String> {
    if chat_on_pool(config_root, plane, number).is_none() {
        return Ok(());
    }
    crate::machine::update(config_root, |store| {
        store.forget_chat_on_pool(plane, number);
    })
    .map(|_| ())
    .map_err(|why| why.to_string())
}

/// **Whether every chat the plane at `plane` starts on a pool has a record** (ruled
/// 2026-11-08): a restart took back the chats from before records already, so one with none is
/// never taken back on a pool's word ([`crate::machine::Recent::pool_chats_recorded`]).
pub fn pool_chats_recorded(config_root: &Path, plane: &Path) -> bool {
    crate::machine::read(config_root)
        .store
        .pool_chats_recorded(plane)
}

/// A restart of the plane at `plane` has taken back its chats from before records: from now on,
/// [`pool_chats_recorded`]. Written only where it is not so already.
pub fn mark_pool_chats_recorded(config_root: &Path, plane: &Path) -> Result<(), String> {
    if pool_chats_recorded(config_root, plane) {
        return Ok(());
    }
    crate::machine::update(config_root, |store| store.mark_pool_chats_recorded(plane))
        .map(|_| ())
        .map_err(|why| why.to_string())
}

/// `workspace`'s branches of `pool` came back with no failure (#4590).
pub fn branches_fetched(
    config_root: &Path,
    plane: &Path,
    pool: &str,
    workspace: &str,
) -> Result<(), String> {
    let owed = branches_to_fetch(config_root, plane)
        .get(pool)
        .is_some_and(|workspaces| workspaces.contains(workspace));
    if !owed {
        return Ok(());
    }
    crate::machine::update(config_root, |store| {
        store.branches_fetched(plane, pool, workspace);
    })
    .map(|_| ())
    .map_err(|why| why.to_string())
}

/// Where chat `number` runs, as it was kept (#4590).
pub fn chat_on_pool(
    config_root: &Path,
    plane: &Path,
    number: u32,
) -> Option<crate::machine::ChatOnPool> {
    chats_on_pools(config_root, plane).remove(&number)
}

/// **Where chat `number`'s runner is now** (#4528, #8473): its record names the Docker runner it
/// started on, and its pool is kept here; then the runners kept here say whether that one is
/// kept, left behind on another engine, or gone ([`runners::Roster`]). The rule the window ends
/// links to gone runners by (`links_to_gone_runners_end`), read where nothing was listening as
/// the runner went. A record that names no runner, a pool not kept, and a roster that says
/// nothing ([`runners::Roster::read`]) say nothing.
pub fn where_chat_s_runner_is(
    config_root: &Path,
    plane: &Path,
    number: u32,
) -> Option<runners::Whereabouts> {
    let chat = chat_on_pool(config_root, plane, number)?;
    let runner = chat.runner?;
    let roster = runners::Roster::read(config_root)?;
    runners::runner_for(config_root, &chat.pool).ok()?;
    Some(roster.of(&runner))
}

/// **Whether chat `number`'s runner is gone for good** (#4528): [`where_chat_s_runner_is`] says
/// [`runners::Whereabouts::Gone`]. One left behind on another engine is not (#8473).
pub fn chat_s_runner_gone(config_root: &Path, plane: &Path, number: u32) -> bool {
    where_chat_s_runner_is(config_root, plane, number) == Some(runners::Whereabouts::Gone)
}

/// Every chat of the plane kept on a pool, by its number (#4590).
pub fn chats_on_pools(
    config_root: &Path,
    plane: &Path,
) -> std::collections::BTreeMap<u32, crate::machine::ChatOnPool> {
    crate::machine::read(config_root)
        .store
        .recent(plane)
        .map(|recent| recent.chats_on_pools.clone())
        .unwrap_or_default()
}

/// The workspaces whose branches are still to come back from each pool (#4590).
pub fn branches_to_fetch(
    config_root: &Path,
    plane: &Path,
) -> std::collections::BTreeMap<String, std::collections::BTreeSet<String>> {
    crate::machine::read(config_root)
        .store
        .recent(plane)
        .map(|recent| recent.branches_to_fetch.clone())
        .unwrap_or_default()
}

/// **Every pool a workspace of the plane at `plane` runs its chats on**, with those
/// workspaces, as this machine's store names them (#2046): the pools a put-back closes what
/// nothing took back on. Whether each pool is kept is asked as each is reached ([`runs_on`]).
/// What fetch-back and the away list ask about is [`workspaces_to_fetch`].
pub fn workspaces_on_pools(
    config_root: &Path,
    plane: &Path,
) -> std::collections::BTreeMap<String, Vec<String>> {
    on_pools(config_root, plane, false)
}

/// **[`workspaces_on_pools`], as fetch-back and the away list ask about them** (#4591): a
/// workspace that follows the project's pool is listed once it has run a chat there, a chat of
/// it kept there or its branches still owed from there (#4590), and never before, since nothing
/// of it is there to come back. A workspace that names a pool of its own is listed as its setting
/// says: a chat of it from before those records may have left work there.
pub fn workspaces_to_fetch(
    config_root: &Path,
    plane: &Path,
) -> std::collections::BTreeMap<String, Vec<String>> {
    on_pools(config_root, plane, true)
}

/// **The pools to warm as the project at `plane` opens** (#7866, #7186 Q5): each pool a workspace
/// of it runs its chats on ([`workspaces_on_pools`]) that this machine keeps and that warms on
/// open ([`runners::Pool::warms_on_open`]): reached over SSH, with warming left on. A pool turned
/// off is reached first by a chat that needs it, and nothing reaches its machine before.
pub fn to_warm_on_open(config_root: &Path, plane: &Path) -> Vec<runners::Pool> {
    let named = workspaces_on_pools(config_root, plane);
    if named.is_empty() {
        return Vec::new();
    }
    runners::pools(config_root)
        .unwrap_or_default()
        .into_iter()
        .filter(|pool| named.contains_key(pool.name()) && pool.warms_on_open())
        .collect()
}

fn on_pools(
    config_root: &Path,
    plane: &Path,
    ran_there: bool,
) -> std::collections::BTreeMap<String, Vec<String>> {
    let loaded = crate::machine::read(config_root);
    let mut on: std::collections::BTreeMap<String, Vec<String>> = Default::default();
    for (workspace, pool) in loaded.store.every_chats_run_on(plane) {
        on.entry(pool.to_owned())
            .or_default()
            .push(workspace.to_owned());
    }
    // A workspace that says nothing runs its chats on the project's pool (#4536).
    if loaded
        .store
        .recent(plane)
        .is_some_and(|recent| recent.project_chats_run_on.is_some())
    {
        for workspace in crate::workspaces::Plane::open(plane)
            .workspaces()
            .unwrap_or_default()
        {
            let place = loaded.store.chat_place(plane, &workspace, None);
            if place.level == crate::machine::PlaceLevel::Project
                && let Some(pool) = place.pool
                && (!ran_there || loaded.store.ran_on(plane, &workspace, &pool))
            {
                on.entry(pool).or_default().push(workspace);
            }
        }
    }
    on
}

/// **Each chat's fresh runner of the project `plane`, by its id, with the workspace it came from**
/// (#4569), by the name a link reaches it by: where a fetch finds what it has, whichever pool that
/// workspace runs on now. Another project's are its own window's.
pub fn fresh_runners_of_plane(
    config_root: &Path,
    plane: &str,
) -> std::collections::BTreeMap<String, Vec<String>> {
    runners::fresh_runners(config_root)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|kept| {
            let of = kept.of.as_ref().filter(|of| of.plane == plane)?;
            Some((kept.link_name(), vec![of.workspace.clone()]))
        })
        .collect()
}

/// **Which of `pools` a first chat of `workspace` would send nothing new to** (#4591): each one
/// a chat of it is kept on, its branches are still owed from, or a clone of it holds branches
/// that came back from ([`crate::codelink::holds_branches_of`]), and every one where the
/// workspace has no clone to send. What Start chat's row reads to say a first start anywhere
/// else. The store is read once and each clone asked once a pool.
pub fn pools_run_on(
    config_root: &Path,
    plane: &Path,
    workspace: &str,
    pools: &[String],
) -> Vec<String> {
    let store = crate::machine::read(config_root).store;
    let clones = crate::codelink::clones_in(plane, workspace).unwrap_or_default();
    let folders: Vec<std::path::PathBuf> = clones
        .iter()
        .filter_map(|clone| crate::repofolder::folder(plane, workspace, clone).ok())
        .collect();
    pools
        .iter()
        .filter(|pool| {
            clones.is_empty()
                || store.ran_on(plane, workspace, pool)
                || folders
                    .iter()
                    .any(|folder| crate::codelink::holds_branches_of(folder, pool))
        })
        .cloned()
        .collect()
}

/// **Moves the pool `name` to `image`, the runner image of the desktop's version** (#2749): a
/// runner of `image` is made beside the pool's, held to the pool's limits, checked, paired with
/// `desktop` and kept as the pool's runner, and every runner of the pool before it is kept
/// draining ([`runners::succeed_locked`]). Nothing of the old runner's home is carried to it
/// while the old runner has chats (#4055, ruled 2026-10-30): a new chat on it asks to sign in
/// there, and the old runner's sign-ins follow once it drains ([`drain`]). Until then the new
/// runner names the profiles to sign in again on it ([`runners::sign_ins_wanted`], #10174). The
/// runner kept, or `None` where the pool is of `image` already.
///
/// Refused, with nothing changed, for a pool of a team's own image, which is never moved, and
/// for an `image` that is not purlis's own. What fails takes back the runner this made; the
/// pool and its runner stay as they were.
///
/// `image` is the runner image, so a pool that builds code is refused ([`follow_as`]).
pub fn follow(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    image: &crate::dockerpool::Image,
    desktop: &Pinned,
) -> Result<Option<Kept>, Refused> {
    let kind = crate::runnerimage::Kind::Runner;
    follow_as(kind, config_root, docker, name, image, desktop)
}

/// [`follow`], to the image of `kind`, `image` (#9610). **Refused where the pool is not of `kind`
/// once this has the lock** (#10241): the caller chose `image` by the kind it read earlier, and the
/// person may have changed the pool's kind since. Moved all the same, a pool said to build code
/// would start its chats on the image with no tools.
pub fn follow_as(
    kind: crate::runnerimage::Kind,
    config_root: &Path,
    docker: &Docker,
    name: &str,
    image: &crate::dockerpool::Image,
    desktop: &Pinned,
) -> Result<Option<Kept>, Refused> {
    follow_with(
        config_root,
        docker,
        name,
        To::Same(kind, image),
        desktop,
        &crate::dockerpool::remade_name,
        &|kept: &Kept, profile: &str| stands_on(docker, kept, profile),
    )
}

/// **Moves the pool `name` to `image` after an update, only where its runner needs it** (#10066,
/// the person's ruling of 2026-12-20): a runner whose image says this build's runner contract
/// ([`crate::runnerimage::contract`]) speaks this desktop's protocols and does what it asks, so
/// it is kept, with its home and the sign-ins in it, and `None` is answered. One whose image says
/// another contract, or none, is moved as [`follow`] moves it. The person's own press moves a
/// pool whatever its runner says ([`follow`]).
pub fn follow_when_needed(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    image: &crate::dockerpool::Image,
    desktop: &Pinned,
) -> Result<Option<Kept>, Refused> {
    let kind = crate::runnerimage::Kind::Runner;
    follow_when_needed_as(kind, config_root, docker, name, image, desktop)
}

/// [`follow_when_needed`], to the image of `kind`, `image`, as [`follow_as`] moves a pool.
pub fn follow_when_needed_as(
    kind: crate::runnerimage::Kind,
    config_root: &Path,
    docker: &Docker,
    name: &str,
    image: &crate::dockerpool::Image,
    desktop: &Pinned,
) -> Result<Option<Kept>, Refused> {
    let docker = &docker.recording_pulls_in(config_root);
    let keeps = runners::pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .is_some_and(|pool| {
            pool.image().is_purlis_own()
                && docker
                    .runner_contract(pool.image())
                    .ok()
                    .flatten()
                    .is_some_and(|said| said == crate::runnerimage::contract())
        });
    if keeps {
        return Ok(None);
    }
    follow_as(kind, config_root, docker, name, image, desktop)
}

/// **Moves the pool `name` to the image of `kind`, `image`, as the person changed it** (#9610):
/// a runner of `image` is made beside the pool's as [`follow`] makes one, whatever the old
/// runner's contract says, since the two kinds keep the same one; the old runner drains as it does
/// after an update. The pool says it is of `kind` in the same write that keeps the new runner
/// ([`runners::succeed_as_locked`]), so a change that fails leaves the pool as it was, and nothing
/// reads the new image with the old kind (#10241). The runner kept, or `None` where the pool is of
/// `image` already.
///
/// **`image` may be a team's own, and so may the one the pool leaves** (#10265): the person chose
/// it, where an update never does. The caller has held a team's to the runner contract first
/// ([`Docker::contract_problems`]), which pulls it and can take minutes the pools' lock must not.
pub fn change_kind(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    kind: crate::runnerimage::Kind,
    image: &crate::dockerpool::Image,
    desktop: &Pinned,
) -> Result<Option<Kept>, Refused> {
    follow_with(
        config_root,
        docker,
        name,
        To::Changed(kind, image),
        desktop,
        &crate::dockerpool::remade_name,
        &|kept: &Kept, profile: &str| stands_on(docker, kept, profile),
    )
}

/// Where a profile stands on a runner, as its own harness says, fetching nothing there; `None`
/// where the runner keeps none of that name.
type Stands<'a> = dyn Fn(&Kept, &str) -> Result<Option<Standing>, String> + 'a;

/// [`Stands`], asked of the runner `kept` over `docker`.
fn stands_on(docker: &Docker, kept: &Kept, profile: &str) -> Result<Option<Standing>, String> {
    let engine = match docker.forwarded() {
        Some(socket) => socket.to_path_buf(),
        None => Docker::engine_on_this_machine()?,
    };
    docker.standing_as_installed(&kept.made, &engine, profile)
}

/// **The profiles signed in on pool `pool`'s runner, read before another takes its place**
/// (#10174): names alone, for the new runner to name as the ones to sign in again. Each profile
/// chosen for the pool is asked, or, where none was, each of this machine's. One the runner itself
/// still named is among them. A runner that cannot say, as a suspended one cannot, is asked no
/// further, and each profile chosen for its pool is named: one may be signed in there, and none
/// is on the new runner.
fn signed_in_before(config_root: &Path, pool: &Pool, stands: &Stands<'_>) -> Vec<String> {
    let Ok(old) = runners::runner_for(config_root, pool.name()) else {
        return Vec::new();
    };
    let chosen = pool.profiles().unwrap_or_default();
    let asked: Vec<String> = match pool.profiles() {
        Some(chosen) => chosen.to_vec(),
        None => crate::profilestore::list(config_root)
            .unwrap_or_default()
            .into_iter()
            .map(|profile| profile.name)
            .collect(),
    };
    let mut wanted = old.sign_in_again.clone();
    for profile in asked {
        if wanted.contains(&profile) || old.signed_out.contains(&profile) {
            continue;
        }
        match stands(&old, &profile) {
            Ok(Some(Standing::SignedIn)) => wanted.push(profile),
            // One it cannot tell of may be signed in there, as on a runner too old to be asked so.
            Ok(Some(Standing::CannotTell | Standing::Fetching)) if chosen.contains(&profile) => {
                wanted.push(profile);
            }
            Ok(_) => {}
            Err(why) => {
                tracing::warn!(
                    "purlis: runner {} did not say which profiles are signed in there: {why}",
                    old.name()
                );
                for name in chosen {
                    if !wanted.contains(name) && !old.signed_out.contains(name) {
                        wanted.push(name.clone());
                    }
                }
                break;
            }
        }
    }
    wanted
}

/// **`kept`, a runner that took another's place, names `profiles` as the ones to sign in again**
/// (#10174). What cannot be kept is said in the log and costs no runner.
fn noted_sign_ins(
    config_root: &Path,
    mut kept: Kept,
    profiles: Vec<String>,
    locked: &runners::Locked,
) -> Kept {
    if profiles.is_empty() {
        return kept;
    }
    match runners::note_sign_ins_wanted(config_root, kept.name(), profiles.clone(), locked) {
        Ok(()) => kept.sign_in_again = profiles,
        Err(why) => tracing::warn!(
            "purlis: which profiles to sign in again on runner {} is not kept: {why}",
            kept.name()
        ),
    }
    kept
}

/// What [`follow_with`] moves a pool to.
#[derive(Clone, Copy)]
enum To<'a> {
    /// A newer image of the kind the pool is of already, which it has to be of still.
    Same(crate::runnerimage::Kind, &'a crate::dockerpool::Image),
    /// The image of this kind, whichever the pool is of: the pool is of it from then on.
    Changed(crate::runnerimage::Kind, &'a crate::dockerpool::Image),
}

/// [`follow_as`] or [`change_kind`], as `to` says, a name for the new runner drawn by `draw` where
/// its own is taken ([`runners::name_for_a_new_runner`]), and `stands` asked where each profile
/// stands on the old one.
fn follow_with(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    to: To<'_>,
    desktop: &Pinned,
    draw: &runners::Draw<'_>,
    stands: &Stands<'_>,
) -> Result<Option<Kept>, Refused> {
    let (To::Same(kind, image) | To::Changed(kind, image)) = to;
    let docker = &docker.recording_pulls_in(config_root);
    let locked = runners::lock(config_root);
    let pool = runners::pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| Refused::Other(format!("no pool named {name} is on this machine")))?;
    if matches!(to, To::Same(..)) && pool.image_kind() != kind {
        let now = match pool.image_kind() {
            crate::runnerimage::Kind::Runner => "runs chats and no longer builds code",
            crate::runnerimage::Kind::DevLane => "builds code",
        };
        return Err(Refused::Other(format!(
            "pool {name} {now}, so purlis did not move it to the {}",
            kind.said()
        )));
    }
    if pool.image() == image {
        runners::set_pool_image_kind_locked(config_root, name, kind, &locked)?;
        return Ok(None);
    }
    if matches!(to, To::Same(..)) && !(pool.image().is_purlis_own() && image.is_purlis_own()) {
        return Err(Refused::Other(format!(
            "pool {name} runs {}, which is not purlis's own runner image, so purlis does not \
             move it to another",
            pool.image().as_str()
        )));
    }
    // Made on another engine, the new runner would take the pool from the one it runs on (#4166).
    if let Ok(kept) = runners::runner_for(config_root, name) {
        on_its_engine(docker, &kept)?;
    }
    let successor = runners::name_for_a_new_runner(
        config_root,
        name,
        &crate::dockerpool::successor_name(name, image),
        draw,
    )?;
    // What a follow that stopped short of keeping its runner left goes first (#2869).
    clear_leftovers_locked(
        config_root,
        docker,
        &successor,
        Some(&desktop.device),
        &locked,
    )?;
    let signed_in = signed_in_before(config_root, &pool, stands);
    let before = before_a_drain(config_root, docker, name);
    let made = docker
        .declared(image)
        .and_then(|(user, home)| Runner::new(&successor, image.clone(), user, &home))
        .map(|runner| runner.of_desktop(&desktop.device))
        .map(|runner| {
            runner
                .limited(pool.limits())
                .suspending_after(pool.suspend_after())
        })
        .and_then(|runner| docker.make_for(&runner, Some(&runners::desktop_label(config_root))))
        .map_err(|why| Refused::Other(why.0))?;
    let kept = docker
        .pair(&made, desktop)
        .map_err(|why| Refused::Other(why.0))
        .and_then(|answered| {
            runners::succeed_as_locked(
                Some(kind),
                config_root,
                name,
                &made,
                &answered,
                desktop,
                &locked,
            )
        })
        .map(|kept| noted_where_made(config_root, docker, kept, &locked))
        .map(|kept| noted_sign_ins(config_root, kept, signed_in, &locked))
        .inspect(|_| note_drains_began(config_root, &before, &locked));
    match kept {
        Ok(kept) => Ok(Some(kept)),
        Err(why) => Err(match docker.remove(&made) {
            Ok(()) => why,
            Err(left) => Refused::Other(format!(
                "{why}; and the runner made for it could not all be removed ({left}): remove \
                 the container {} and the volume {} with docker",
                made.container.as_str(),
                made.runner.volume()
            )),
        }),
    }
}

/// **Replaces pool `name`'s runner with one held to the pool's limits as they stand** (#4286,
/// Q13), the person's press alone: made beside it of the same image, checked and paired as
/// [`follow`] does, and every runner of the pool before it kept draining, so its chats carry on
/// there until they end, and new chats start on the new one. Its sign-ins follow as it drains
/// ([`drain`]). `None`, with nothing made, where no change waits. What fails takes back the runner
/// this made, and the pool and its runner stay as they were.
pub fn replace(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    desktop: &Pinned,
) -> Result<Option<Kept>, Refused> {
    let next = crate::dockerpool::remade_name(name).map_err(|why| Refused::Other(why.0))?;
    replace_as(config_root, docker, name, &next, desktop)
}

/// [`replace`], the new runner called `next`.
fn replace_as(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    next: &str,
    desktop: &Pinned,
) -> Result<Option<Kept>, Refused> {
    let docker = &docker.recording_pulls_in(config_root);
    let locked = runners::lock(config_root);
    if runners::changes_waiting(config_root, name)?.is_empty() {
        return Ok(None);
    }
    let pool = runners::pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| Refused::Other(format!("no pool named {name} is on this machine")))?;
    on_its_engine(docker, &runners::runner_for(config_root, name)?)?;
    clear_leftovers_locked(config_root, docker, next, Some(&desktop.device), &locked)?;
    let signed_in = signed_in_before(config_root, &pool, &|kept: &Kept, profile: &str| {
        stands_on(docker, kept, profile)
    });
    let before = before_a_drain(config_root, docker, name);
    let made = docker
        .declared(pool.image())
        .and_then(|(user, home)| Runner::new(next, pool.image().clone(), user, &home))
        .map(|runner| runner.of_desktop(&desktop.device))
        .map(|runner| {
            runner
                .limited(pool.limits())
                .suspending_after(pool.suspend_after())
        })
        .and_then(|runner| docker.make_for(&runner, Some(&runners::desktop_label(config_root))))
        .map_err(|why| Refused::Other(own_time_said(&pool, why.0)))?;
    let kept = docker
        .pair(&made, desktop)
        .map_err(|why| Refused::Other(why.0))
        .and_then(|answered| {
            runners::succeed_locked(config_root, name, &made, &answered, desktop, &locked)
        })
        .map(|kept| noted_where_made(config_root, docker, kept, &locked))
        .map(|kept| noted_sign_ins(config_root, kept, signed_in, &locked))
        // One already stopped goes as after an update: kept where its home holds a conversation
        // (#4633, ruled 2026-11-02).
        .inspect(|_| note_drains_began(config_root, &before, &locked));
    match kept {
        Ok(kept) => Ok(Some(kept)),
        Err(why) => Err(match docker.remove(&made) {
            Ok(()) => why,
            Err(left) => Refused::Other(format!(
                "{why}; and the runner made for it could not all be removed ({left}): remove \
                 the container {} and the volume {} with docker",
                made.container.as_str(),
                made.runner.volume()
            )),
        }),
    }
}

/// **Refuses unless Docker reaches the engine that made `kept`** (#4166): nothing is made in its
/// place or removed on another's word. A runner kept before its engine was kept passes.
fn on_its_engine(docker: &Docker, kept: &Kept) -> Result<(), Refused> {
    let Some(made_on) = &kept.engine else {
        return Ok(());
    };
    if docker.engine_id().ok().flatten().as_ref() == Some(made_on) {
        return Ok(());
    }
    Err(Refused::Other(format!(
        "Docker does not reach the engine runner {} was made on, so it stays as it is until it \
         does",
        kept.name()
    )))
}

/// **Keeps with `kept`, a runner just made, the engine that made it and its home's `CreatedAt`**
/// (#4166, #4167). What cannot be read or kept is left out, and that runner is then treated as
/// one made before these were kept: it is said in the log and costs no runner.
fn noted_where_made(
    config_root: &Path,
    docker: &Docker,
    mut kept: Kept,
    locked: &runners::Locked,
) -> Kept {
    let read = |what: &str, answer: Result<Option<String>, crate::dockerpool::Refused>| {
        answer.unwrap_or_else(|why| {
            tracing::warn!("purlis: runner {}'s {what} is not kept: {why}", kept.name());
            None
        })
    };
    let engine = read("engine", docker.engine_id());
    let home_created = read("home's making", docker.home_created(&kept.made));
    let noted = runners::note_locked(
        config_root,
        kept.name(),
        |row| {
            row.engine.clone_from(&engine);
            row.home_created.clone_from(&home_created);
        },
        locked,
    );
    match noted {
        Ok(()) => {
            kept.engine = engine;
            kept.home_created = home_created;
        }
        Err(why) => tracing::warn!(
            "purlis: where runner {} was made is not kept: {why}",
            kept.name()
        ),
    }
    kept
}

/// **Adopts `kept`, a runner made before names carried a desktop's tag, at its next link**
/// (#7192): its container is renamed to carry the tag of the desktop whose device id is
/// `device`, and the row keeps the new names, so the desktop's own runner no longer holds a name
/// another desktop of this engine might take. Where the container is no longer under its name or
/// carries another desktop's label, it is left as it is and the refusal says why: the link goes
/// on by the container's id all the same. A runner that carries a tag is returned as it is.
pub fn adopt_at_link(
    config_root: &Path,
    docker: &Docker,
    kept: &Kept,
    device: &str,
) -> Result<Kept, Refused> {
    if kept.made.runner.tag().is_some() {
        return Ok(kept.clone());
    }
    let locked = runners::lock(config_root);
    // As it is kept now: another link may have adopted it while this one waited.
    let Some(now) = runners::named(config_root, kept.name())? else {
        return Ok(kept.clone());
    };
    if now.made.runner.tag().is_some() {
        return Ok(now);
    }
    let adopted = docker
        .adopt(&now.made, device, &runners::desktop_label(config_root))
        .map_err(|why| Refused::Other(why.0))?;
    let mut done = now;
    done.made = adopted.clone();
    runners::note_locked(config_root, kept.name(), |row| row.made = adopted, &locked)?;
    Ok(done)
}

/// **How many runners on `docker`'s engine belong to another desktop** (#7192), said as a status
/// line, or `None` where there are none: the runners it lists that carry the device tag of a
/// desktop that is not `device`'s ([`Docker::runners_of_other_desktops`]). They are counted and
/// never touched. One read of the engine, whatever the number of pools on it.
pub fn belonging_to_another_desktop(
    docker: &Docker,
    device: &str,
) -> Result<Option<String>, Refused> {
    let others = docker
        .runners_of_other_desktops(device)
        .map_err(|why| Refused::Other(why.0))?;
    Ok(match others.len() {
        0 => None,
        1 => Some("1 runner belongs to another desktop".to_owned()),
        n => Some(format!("{n} runners belong to another desktop")),
    })
}

/// **A runner made again** (#4149, [`make_again`]): the runner kept, and whether the sign-ins
/// of the one it replaces were carried to it; where not, its profiles are signed in again.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MadeAgain {
    pub kept: Kept,
    pub sign_ins_kept: bool,
    /// What became of the gone runner's home (#4859).
    pub old_home: OldHome,
}

/// **What Make the runner again did with the gone runner's home** (#4859).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OldHome {
    /// It held no conversation, or was gone too: it was removed, as before.
    Removed,
    /// It holds a chat's conversation, so the runner stays held, for the person to bring them
    /// back or discard them in Devices.
    Held,
    /// It could not be read, so it is not known to hold none: the runner stays held all the same.
    Unread,
    /// **It is on the engine trusted before** (#6270): a pool on another machine whose engine
    /// there was trusted again. Nothing of it is read or removed on the new engine; it is
    /// remembered as left behind (`purlis pool left-behind`).
    Elsewhere,
}

/// **Makes the pool `name`'s runner again, once it was removed outside purlis** (#4149): Docker
/// lists no container of its id ([`Docker::gone`]). As after an update ([`follow`]), a runner is
/// made beside it, under a name of its own ([`crate::dockerpool::remade_name`]), from the pool's
/// own image, held to its limits and its time before it suspends, on a home of its own; the
/// sign-ins of the gone runner's home are carried to it where that home is still there and is
/// the one purlis made for it ([`Docker::copy_profiles`]); it is checked, paired with `desktop`
/// and kept as the pool's runner. The gone runner is then removed, its home with it, unless that
/// home holds a chat's conversation or could not be read: then it stays, held, for the person to
/// bring them back or discard them (#4859, the rule of #4633). The
/// profiles the pool keeps are kept on it again as after the pool was added: the window asks for
/// them.
///
/// A new home and a new pairing, never the old home taken up: the old home holds the gone
/// runner's own link key and peers, which a runner is paired without, and Docker can say no more
/// of a volume than its name and when it was made.
///
/// Refused, with nothing made, for a runner Docker still lists, stopped or suspended among
/// them: that one resumes. What fails takes back the runner this made; the pool stays as it was.
pub fn make_again(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    desktop: &Pinned,
) -> Result<MadeAgain, Refused> {
    let again = crate::dockerpool::remade_name(name).map_err(|why| Refused::Other(why.0))?;
    make_again_as(config_root, docker, name, &again, desktop)
}

/// [`make_again`], the runner made again called `again`.
fn make_again_as(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    again: &str,
    desktop: &Pinned,
) -> Result<MadeAgain, Refused> {
    let docker = &docker.recording_pulls_in(config_root);
    let locked = runners::lock(config_root);
    let pool = runners::pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| Refused::Other(format!("no pool named {name} is on this machine")))?;
    let old = runners::runner_for(config_root, name)?;
    let (gone, elsewhere) = match docker
        .missing(&old.made, old.engine.as_deref())
        .map_err(|why| Refused::Other(why.0))?
    {
        Some(Missing::Removed(gone)) => (gone, false),
        // On another machine, `docker` reaches only the engine its pin names, so this is the one
        // the person trusted again (#6270): the runner is made here, and nothing of the old one,
        // on the engine trusted before, is carried, read or removed.
        Some(Missing::OnAnotherEngine) if pool.on_another_machine() => {
            (crate::dockerpool::Gone { home_kept: false }, true)
        }
        // Made here, it would be a second runner on the wrong engine (#4166).
        Some(Missing::OnAnotherEngine) => {
            return Err(Refused::Other(format!(
                "Docker points at another engine than the one runner {} was made on, so purlis \
                 does not make it again; point Docker back at that engine",
                old.name()
            )));
        }
        None => {
            return Err(Refused::Other(format!(
                "runner {}'s container is still there, so purlis does not make it again; it is \
                 linked to as it is",
                old.name()
            )));
        }
    };
    clear_leftovers_locked(config_root, docker, again, Some(&desktop.device), &locked)?;
    let made = docker
        .declared(pool.image())
        .and_then(|(user, home)| Runner::new(again, pool.image().clone(), user, &home))
        .map(|runner| runner.of_desktop(&desktop.device))
        .map(|runner| {
            runner
                .limited(pool.limits())
                .suspending_after(pool.suspend_after())
        })
        .and_then(|runner| docker.make_for(&runner, Some(&runners::desktop_label(config_root))))
        .map_err(|why| Refused::Other(own_time_said(&pool, why.0)))?;
    let sign_ins_kept =
        gone.home_kept && carried_from_its_own_home(config_root, docker, &old, &made, name);
    // What was not carried is named, as after an update (#10174): the gone runner cannot be asked.
    let mut unsigned = old.sign_in_again.clone();
    if !sign_ins_kept {
        for profile in pool.profiles().unwrap_or_default() {
            if !unsigned.contains(profile) && !old.signed_out.contains(profile) {
                unsigned.push(profile.clone());
            }
        }
    }
    let kept = docker
        .pair(&made, desktop)
        .map_err(|why| Refused::Other(why.0))
        .and_then(|answered| {
            runners::succeed_locked(config_root, name, &made, &answered, desktop, &locked)
        })
        .map(|kept| noted_where_made(config_root, docker, kept, &locked))
        .map(|kept| noted_sign_ins(config_root, kept, unsigned, &locked));
    let kept = match kept {
        Ok(kept) => kept,
        Err(why) => {
            return Err(match docker.remove(&made) {
                Ok(()) => why,
                Err(left) => Refused::Other(format!(
                    "{why}; and the runner made again could not all be removed ({left}): \
                     remove the container {} and the volume {} with docker",
                    made.container.as_str(),
                    made.runner.volume()
                )),
            });
        }
    };
    // The gone runner goes now, its home with it, nothing of it linked to again: unless that home
    // holds a chat's conversation, when it stays held as a draining one is (#4859, the rule of
    // #4633). A home that could not be read is held too: this press is the only look it gets.
    // It reads under the runners lock, as the whole of this press runs (D-4859-2): only a look's
    // read runs outside it (#4861).
    let old_home = if elsewhere {
        OldHome::Elsewhere
    } else {
        match holds_a_conversation(config_root, docker, &old, &made) {
            Ok(true) => OldHome::Held,
            Ok(false) => OldHome::Removed,
            Err(why) => {
                tracing::warn!(
                    "purlis: runner {} of pool {name} was made again, and the home of the one \
                     removed outside purlis could not be read, so it is kept until it is \
                     discarded in Devices: {why}",
                    old.name()
                );
                OldHome::Unread
            }
        }
    };
    if old_home != OldHome::Removed && old_home != OldHome::Elsewhere {
        // Its sign-ins were carried here already: a later Discard or bring back carries none
        // again.
        let held = runners::note_locked(
            config_root,
            old.name(),
            |kept| {
                kept.held = true;
                kept.carried |= sign_ins_kept;
            },
            &locked,
        );
        if let Err(why) = held {
            // Unnoted, it is a draining runner with its home kept: the next look reads it, and
            // removing its pool asks about it (`held_of`).
            tracing::warn!(
                "purlis: runner {} of pool {name} was made again, and the one removed outside \
                 purlis, whose home is kept, was not noted as held: {why}",
                old.name()
            );
        }
        return Ok(MadeAgain {
            kept,
            sign_ins_kept,
            old_home,
        });
    }
    match runners::remove_locked(config_root, docker, old.name(), None, &locked) {
        Ok(removed) => {
            if let Some(left) = removed.left() {
                tracing::warn!(
                    "purlis: runner {} of pool {name} was made again, and the one removed \
                     outside purlis is not all removed: {left}",
                    old.name()
                );
            }
        }
        Err(why) => tracing::warn!(
            "purlis: runner {} of pool {name} was made again, and the one removed outside \
             purlis was not removed: {why}",
            old.name()
        ),
    }
    Ok(MadeAgain {
        kept,
        sign_ins_kept,
        old_home,
    })
}

/// How far the Docker host's clock may run ahead of this machine's when the home of a runner
/// kept before #4167, which has no `CreatedAt` noted, is held to its pairing (#4149): a Docker
/// Desktop VM drifts after a sleep.
const CLOCKS_APART: u64 = 10 * 60;

/// **Whether the home volume under `old`'s name is the one purlis made for it**: it still prints
/// the `CreatedAt` kept when it was made (#4167), whatever the clocks say. A runner kept before
/// that is held to its pairing, give or take [`CLOCKS_APART`] (#4149).
fn is_its_own_home(docker: &Docker, old: &Kept) -> Result<bool, crate::dockerpool::Refused> {
    match &old.home_created {
        Some(kept) => Ok(docker.home_created(&old.made)?.as_ref() == Some(kept)),
        None => Ok(docker
            .home_made_at(&old.made)?
            .is_some_and(|at| at <= old.paired.saturating_add(CLOCKS_APART))),
    }
}

/// **Carries the sign-ins of `old`'s home to `made`** (#4149), only where that home is the one
/// purlis made for it ([`is_its_own_home`]), so not one made of its name since its container
/// went, and its runner's user the same. What is not carried is said in the log, and the
/// profiles are signed in again.
fn carried_from_its_own_home(
    config_root: &Path,
    docker: &Docker,
    old: &Kept,
    made: &crate::dockerpool::Made,
    pool: &str,
) -> bool {
    let its_own = match is_its_own_home(docker, old) {
        Ok(its_own) => its_own,
        Err(why) => {
            tracing::warn!(
                "purlis: runner {}'s home could not be read: {why}",
                old.name()
            );
            false
        }
    };
    if !its_own {
        tracing::warn!(
            "purlis: the home of runner {} is not the one made for it, or says not when it was \
             made, so its sign-ins were not carried; sign the profiles in again on pool {pool}",
            old.name()
        );
        return false;
    }
    if crate::runnertaint::ran_unsandboxed(config_root, &old.made.container) {
        tracing::warn!(
            "purlis: a chat ran on runner {} without the sandbox, or may have, so its sign-ins \
             were not carried; sign the profiles in again on pool {pool}",
            old.name()
        );
        return false;
    }
    if let Some(why) = made_before_the_mark(docker, old) {
        tracing::warn!(
            "purlis: runner {} is not known to be made after purlis began to keep which runners \
             a chat ran on without the sandbox ({why}), so its sign-ins were not carried; sign \
             the profiles in again on pool {pool}",
            old.name()
        );
        return false;
    }
    if old.made.runner.user() != made.runner.user() {
        tracing::warn!(
            "purlis: runner {} ran as {} and the runner made again as {}, so its sign-ins were \
             not carried; sign the profiles in again on pool {pool}",
            old.name(),
            old.made.runner.user().spelled(),
            made.runner.user().spelled()
        );
        return false;
    }
    match docker.copy_profiles(&old.made, made, &runners::desktop_label(config_root), &[]) {
        Ok(()) => true,
        Err(why) => {
            tracing::warn!(
                "purlis: the sign-ins of runner {} were not carried to the runner made again \
                 for pool {pool}, so its profiles are signed in again there: {why}",
                old.name()
            );
            false
        }
    }
}

/// **Removes what a make of the runner `name` left behind, where nothing kept claims it**
/// (#2869): a container and home volume of its name, made by a follow that stopped before
/// `runners.json` kept the runner. A name a kept runner or a pool holds is left alone. What was
/// removed, in a sentence; `None` where nothing was.
pub fn clear_leftovers_of(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    device: Option<&str>,
) -> Result<Option<String>, Refused> {
    clear_leftovers_locked(
        config_root,
        docker,
        name,
        device,
        &runners::lock(config_root),
    )
}

fn clear_leftovers_locked(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    device: Option<&str>,
    _locked: &runners::Locked,
) -> Result<Option<String>, Refused> {
    let claimed = runners::named(config_root, name)?.is_some()
        || runners::pools(config_root)?
            .iter()
            .any(|pool| pool.name() == name);
    if claimed {
        return Ok(None);
    }
    let tag = device.map(crate::dockerpool::device_tag);
    let label = runners::desktop_label(config_root);
    // A name that carries this desktop's tag is this desktop's by it.
    let mut removed = match tag.as_deref() {
        Some(tag) => docker
            .remove_leftovers_of(name, &label, Some(tag), None)
            .map_err(|why| Refused::Other(why.0))?,
        None => Vec::new(),
    };
    // What a make before names carried a tag left is named without one (#7192). That name and
    // the desktop label are no proof of whose it is: only a container this desktop recorded in
    // its own rows is removed. Another's is left as it is, and said.
    let owned: Vec<String> = runners::read(config_root)?
        .iter()
        .map(|kept| kept.made.container.as_str().to_owned())
        .collect();
    let (more, left) = docker
        .remove_untagged_leftovers_of(name, &label, &owned)
        .map_err(|why| Refused::Other(why.0))?;
    removed.extend(more);
    let mut said = Vec::new();
    if !removed.is_empty() {
        said.push(format!(
            "removed {} that a move of the pool to a new runner left behind",
            removed.join(" and ")
        ));
    }
    if !left.is_empty() {
        said.push(format!(
            "left {}, which this desktop did not record as its own",
            left.join(" and ")
        ));
    }
    Ok((!said.is_empty()).then(|| said.join("; ")))
}

/// **How each runner of pool `pool` that a drain would take stands now**, as Docker says, read
/// before anything is made, so a stop while the new runner is made counts as one during its
/// drain. One that could not be read has none.
fn before_a_drain(
    config_root: &Path,
    docker: &Docker,
    pool: &str,
) -> Vec<(String, Option<crate::dockerpool::Ran>)> {
    runners::read(config_root)
        .unwrap_or_default()
        .iter()
        .filter(|kept| kept.pool() == pool && !kept.draining)
        .map(|kept| (kept.name().to_owned(), docker.ran(&kept.made).ok()))
        .collect()
}

/// **Notes how the runners `before` stood as their drain began**, for [`drain_look`]: Docker's own
/// time against Docker's own time, so no clock is compared with another. Only these: a row that
/// drained earlier is left as it is, or a stop during its drain would read as one from before it.
/// One already stopped is held only where its home holds a conversation
/// ([`held_for_its_conversations`], #4633). One that could not be read stays unnoted, which holds
/// it if it is found stopped.
fn note_drains_began(
    config_root: &Path,
    before: &[(String, Option<crate::dockerpool::Ran>)],
    locked: &runners::Locked,
) {
    for (name, ran) in before {
        let Some(ran) = ran else {
            continue;
        };
        let noted = runners::note_locked(
            config_root,
            name,
            |kept| kept.last_stop = Some(ran.finished.unwrap_or(0)),
            locked,
        );
        if let Err(why) = noted {
            tracing::warn!(
                "purlis: how runner {name} stood as its drain began was not noted, so it is held \
                 if it is found stopped: {why}"
            );
        }
    }
}

/// **Holds the draining runner `name`** as a look found it ([`DrainLook::Held`]), for good: what
/// it answers from now on, or a run that starts, changes nothing.
pub fn hold(config_root: &Path, name: &str) -> Result<(), Refused> {
    let locked = runners::lock(config_root);
    runners::note_locked(config_root, name, |kept| kept.held = true, &locked)
}

/// **Notes the stopped draining runner `name` as read before a look wakes it** (#10093, ruled
/// 2026-12-21): its home was read and holds no chat's conversation
/// ([`held_for_its_conversations`]), so nothing its stop ended is left to keep, and the look wakes
/// it to check it as a running one. Its last stop, as Docker says now, is taken as one from before
/// its drain, so once it runs a look asks it ([`DrainLook::Ask`]), and a stop after this holds it
/// again. Refused where it is held, drains no more, runs, or Docker says no time it stopped: then
/// it is not woken.
pub fn note_before_its_wake(
    config_root: &Path,
    docker: &Docker,
    name: &str,
) -> Result<(), Refused> {
    let locked = runners::lock(config_root);
    let kept = runners::named(config_root, name)?
        .filter(|kept| kept.draining && !kept.held)
        .ok_or_else(|| {
            Refused::Other(format!(
                "no runner {name} drains unheld on this machine, so it is not woken"
            ))
        })?;
    let ran = docker
        .ran(&kept.made)
        .map_err(|why| Refused::Other(why.0))?;
    let Some(finished) = ran.finished.filter(|_| !ran.running) else {
        return Err(Refused::Other(format!(
            "runner {name} is not stopped as Docker says, so it is not woken"
        )));
    };
    runners::note_locked(
        config_root,
        name,
        |kept| kept.last_stop = Some(finished),
        &locked,
    )
}

/// What a look makes of a draining runner's container ([`drain_look`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DrainLook {
    /// It runs as it has since its drain began: only it can say how many chats it has.
    Ask,
    /// Its removal began once no chat was left: it goes without being woken.
    NoChat,
    /// **It had stopped before its drain began and starts none since**, so no chat runs on it:
    /// it is held where its home holds a conversation a stop before ended
    /// ([`held_for_its_conversations`], #4633). Otherwise a look wakes it to check it for work a
    /// fetch does not bring, and drains it (#10093, ADR 0089 amended 2026-12-21).
    StoppedBefore,
    /// **It stopped during its drain, or it may have**. Still stopped, its home is read as for
    /// [`DrainLook::StoppedBefore`]: one that holds a conversation holds it, and one that holds
    /// none is woken to be checked ([`note_before_its_wake`], #10093). Started again since, it
    /// stays with its home until the person brings its chats' conversations back
    /// ([`bring_back`]) or discards them ([`remove_held`]): the chats a stop ended are not
    /// listed by the host that runs after it, so a runner a link started again answers none.
    Held,
}

/// **What Docker's `ran` says of the draining runner `kept`**. A stopped runner is not an empty
/// one: only a stop noted before its drain began says no chat was running on it.
pub fn drain_look(kept: &Kept, ran: crate::dockerpool::Ran) -> DrainLook {
    let stops_as_noted = kept.last_stop == Some(ran.finished.unwrap_or(0));
    if kept.held {
        DrainLook::Held
    } else if kept.unpaired || (!ran.running && (kept.carried || kept.carry_failed)) {
        DrainLook::NoChat
    } else if ran.running && (stops_as_noted || kept.last_stop.is_none()) {
        DrainLook::Ask
    } else if !ran.running && stops_as_noted && ran.finished.is_some() {
        DrainLook::StoppedBefore
    } else {
        DrainLook::Held
    }
}

/// **Removes the draining runner `name` the person chose to**, one [`DrainLook::Held`], as a
/// drain removes one ([`drain`]), what its chats left in its home with it. Refused for any
/// other, which a look removes once no chat is left on it.
pub fn remove_held(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
) -> Result<Removed, Refused> {
    let locked = runners::lock(config_root);
    let kept = runners::named(config_root, name)?
        .filter(|kept| kept.draining)
        .ok_or_else(|| Refused::Other(format!("no runner {name} is draining on this machine")))?;
    // One already held may have lost its container to a prune, and its home is still the person's
    // to remove. Docker may only be pointing at another engine, though: with no engine kept, only
    // its home listed here says this is its engine (#4149).
    let ran = docker.ran(&kept.made);
    if kept.held {
        if ran.is_err()
            && kept.engine.is_none()
            && !matches!(docker.gone(&kept.made), Ok(Some(Gone { home_kept: true })))
        {
            return Err(Refused::Other(format!(
                "Docker lists neither runner {name} nor its home, and may be pointing at another \
                 engine, so nothing was removed"
            )));
        }
    } else if drain_look(&kept, ran.map_err(|why| Refused::Other(why.0))?) != DrainLook::Held {
        return Err(Refused::Other(format!(
            "runner {name} is not held, so it goes once no chat is left on it"
        )));
    }
    // Its container may be gone, so only a home that is still its own gives sign-ins (#4167).
    drain_locked(config_root, docker, name, unpair, true, &locked)
}

/// **Holds the draining runner `name` where its home holds a chat's conversation** (#4633, ruled
/// 2026-11-02), before a look removes it: one that stopped, one that runs and whose last chat
/// ended (#10737), or one whose container was removed outside purlis. Whether it is held now. Its home is read by a container of its pool's runner's image
/// ([`Docker::conversations`]), so it is not started. A home made of its name since its container
/// went is not its own and holds nothing of it. Refused where the home could not be read, which
/// says nothing of it: the runner then stays as it is until a look reads it.
///
/// **The read runs outside the runners lock** (#4861): it may take minutes, and every runner
/// operation of the window waits on that lock. So, once it found a conversation, the lock is
/// taken and the runner is held only where it, and its pool's runner, still stand as they did
/// before the read; otherwise it is refused, and the next look reads it again. **A read that
/// failed is paced** ([`read_again_after`]): it is not tried again until its wait is over, and is
/// refused, saying why, in the meantime.
pub fn held_for_its_conversations(
    config_root: &Path,
    docker: &Docker,
    name: &str,
) -> Result<bool, Refused> {
    look_in_its_home(config_root, docker, name, true)
}

/// **Whether the home of the draining runner `name` holds a chat's conversation** (#10184), read
/// as [`held_for_its_conversations`] reads it, and the runner left as it is: one that also holds
/// work no fetch brings is not held, since a held runner goes by Bring back, which names no such
/// work.
pub fn holds_conversations(
    config_root: &Path,
    docker: &Docker,
    name: &str,
) -> Result<bool, Refused> {
    look_in_its_home(config_root, docker, name, false)
}

fn look_in_its_home(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    hold: bool,
) -> Result<bool, Refused> {
    let before = runners::named(config_root, name)?
        .filter(|kept| kept.draining)
        .ok_or_else(|| Refused::Other(format!("no runner {name} is draining on this machine")))?;
    if before.held {
        return Ok(true);
    }
    let to = runners::runner_for(config_root, before.pool())?;
    let whose = (
        config_root.to_path_buf(),
        before.made.container.as_str().to_owned(),
    );
    if let Some(why) = conversation_reads().waiting(&whose, std::time::Instant::now()) {
        return Err(Refused::Other(why));
    }
    let holds = holds_a_conversation(config_root, docker, &before, &to.made);
    match &holds {
        Ok(_) => conversation_reads().cleared(&whose),
        Err(why) => {
            conversation_reads().failed(&whose, &why.to_string(), std::time::Instant::now())
        }
    }
    let locked = runners::lock(config_root);
    let Some(now) = runners::named(config_root, name)? else {
        swept_after_a_mount(config_root, docker, &before);
        // Gone, it holds nothing to keep: the look goes on as for a home with none.
        return Ok(false);
    };
    if !holds? {
        return Ok(false);
    }
    if now.held || !hold {
        return Ok(true);
    }
    if !both_stand(config_root, &before, &now, &to) {
        return Err(Refused::Other(format!(
            "runner {name} changed while its home was read, so it is read again at the next look"
        )));
    }
    runners::note_locked(config_root, name, |kept| kept.held = true, &locked)?;
    Ok(true)
}

/// **Whether the older runner `before`, whose row says `now`, and its pool's runner `to` still stand
/// as they did** when a container that mounted a home of theirs began: the same runners, and the
/// older one drains, is held and last stopped as it was. What else a row says may change meanwhile,
/// as a sign-in on the pool changes `sign_in_again`.
fn both_stand(config_root: &Path, before: &Kept, now: &Kept, to: &Kept) -> bool {
    let of = |kept: &Kept| (kept.draining, kept.held, kept.last_stop);
    now.made == before.made
        && of(now) == of(before)
        && runners::runner_for(config_root, before.pool())
            .is_ok_and(|runner| runner.made == to.made)
}

/// **What a container that mounted the home of `gone` left is removed**, the runner having been
/// removed meanwhile: a home the mount made again of its name goes too. Nothing else claims that
/// name: it was a draining runner, never its pool's runner now, though the pool may share it. Of a
/// pool's own runner, that holds only under the runners' lock.
fn swept_after_a_mount(config_root: &Path, docker: &Docker, gone: &Kept) {
    if let Err(why) = docker.remove_leftovers_of(
        gone.name(),
        &runners::desktop_label(config_root),
        gone.made.runner.tag(),
        gone.made.runner.home_volume_kept(),
    ) {
        tracing::warn!(
            "purlis: what a read of runner {}'s home left was not removed: {why}",
            gone.name()
        );
    }
}

/// **Why `kept`'s conversations wait for a newer older runner's of its pool** (#10753, #10831), and
/// what the person can do with that one, or `None` where none has to go first. A chat that moved on
/// with its pool has its later turns on the newer one, and an older copy would stand in their place.
/// A look and the person's Bring back both ask this, before anything is copied.
///
/// One whose conversations are all on the pool's runner now blocks nothing, though it may stay for
/// work no fetch brings or unchecked ([`carried_homes`]). The newest that may still hold some is
/// named: the rows are in the order the runners were made.
fn newer_goes_first(config_root: &Path, kept: &Kept, to: &Kept) -> Result<Option<String>, Refused> {
    let draining = runners::draining(config_root)?;
    let carried = carried_homes();
    let newer = draining
        .iter()
        .rev()
        .take_while(|one| one.name() != kept.name())
        .filter(|one| one.pool() == kept.pool())
        .find(|one| one.held || !carried.contains_key(&carried_between(config_root, one, to)));
    Ok(newer.map(|newer| {
        let next = if newer.held {
            "bring them back or discard them in Devices first"
        } else {
            "it goes by itself once its chats have ended and its work is fetched, and if it stays, \
             let it go in Devices or remove it in Settings › Pools"
        };
        format!(
            "runner {} of pool {} is newer and may hold later turns of the same chats, so its \
             conversations go first: {next}",
            newer.name(),
            newer.pool()
        )
    }))
}

/// **Why nothing at all is copied from an older runner's home** (#10753), whoever asks. A carry no
/// one pressed for also leaves a runner made before the mark ([`made_before_the_mark`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoCarry {
    /// A chat ran on it, or on its pool's runner, without the sandbox, or may have.
    WithoutTheSandbox,
    /// The two run as different users.
    AnotherUser,
}

/// The rule that keeps `from`'s conversations from `to`, where one does.
fn no_carry(config_root: &Path, from: &Kept, to: &Kept) -> Option<NoCarry> {
    if [&from.made, &to.made]
        .iter()
        .any(|made| crate::runnertaint::ran_unsandboxed(config_root, &made.container))
    {
        return Some(NoCarry::WithoutTheSandbox);
    }
    (from.made.runner.user() != to.made.runner.user()).then_some(NoCarry::AnotherUser)
}

/// **What became of an older runner's conversations** ([`carry_conversations`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Carry {
    /// All `found` files of them are in the pool's runner's home, or its home holds none (`0`):
    /// the runner is not held for them.
    All { found: u32 },
    /// Some are only in its home.
    Kept(NotCarried),
    /// Not tried now, and why: an earlier try left some or failed, and the next waits.
    Waits(String),
}

/// **What keeps an older runner's conversations where they are** (#10753).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotCarried {
    /// The rule that kept all of them, where one did.
    pub rule: Option<NoCarry>,
    /// Those left, as far as the read named them. None for a runner held whose home holds none.
    pub left: Vec<crate::dockerpool::LeftConversation>,
}

/// How [`carry_conversations`] goes about it.
pub struct Carrying<'a> {
    /// Hold the runner where some are left ([`Kept::held`]).
    pub hold: bool,
    /// Wait after a try that left some, as the looks do. A person's press does not.
    pub paced: bool,
    /// Whether no chat runs on it, asked right before anything is copied, or why not: nothing is
    /// copied from under one.
    pub runs_none: &'a dyn Fn() -> Result<(), String>,
    /// Has the pool's runner keep the profiles named, which it has no place for yet; whether it
    /// keeps any of them now, so the copy is worth another try.
    pub keeps: &'a dyn Fn(&[String]) -> bool,
}

/// **Carries the draining runner `name`'s conversations to its pool's runner** (#10753, ruled
/// 2026-12-27, D-DISK-10), each to its place there with the script [`bring_back`] uses: nothing is
/// written through a link or over a file, and one counts only once it is there and whole. Nothing
/// is removed: with none left, the runner is held for them no more, and a look then checks it for
/// work and drains it as any other. With some left it is held, where `how` says so.
///
/// Its home is read first, as [`held_for_its_conversations`] reads it. **The copy runs outside the
/// runners lock**, as that read does (#4861), and is noted only where both runners still stand as
/// they did. A copy cut short is an error that changes nothing here, and the next look finishes
/// it; one that fails again waits longer each time ([`read_again_after`]).
///
/// A stopped home whose conversations were carried is not read again while it stays stopped.
pub fn carry_conversations(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    how: &Carrying<'_>,
) -> Result<Carry, Refused> {
    let other = |why: crate::dockerpool::Refused| Refused::Other(why.0);
    let before = runners::named(config_root, name)?
        .filter(|kept| kept.draining)
        .ok_or_else(|| Refused::Other(format!("no runner {name} is draining on this machine")))?;
    let to = runners::runner_for(config_root, before.pool())?;
    let whose = (
        config_root.to_path_buf(),
        before.made.container.as_str().to_owned(),
    );
    if how.paced
        && let Some(why) = conversation_carries().waiting(&whose, std::time::Instant::now())
    {
        return Ok(Carry::Waits(why));
    }
    let still = stands_still(docker, &before)?;
    let carried_at = carried_between(config_root, &before, &to);
    if !before.held && still.is_some() && carried_homes().get(&carried_at) == Some(&still) {
        return Ok(Carry::All { found: 0 });
    }
    // One held is not read by this: its copy finds what it holds.
    if !look_in_its_home(config_root, docker, name, false)? {
        // One that runs may have a chat yet to write its first turn.
        if still.is_some() {
            carried_homes().insert(carried_at, still);
        }
        return Ok(Carry::All { found: 0 });
    }
    // **The newest older runner goes first.**
    if let Some(why) = newer_goes_first(config_root, &before, &to)? {
        return Ok(Carry::Waits(why));
    }
    // A held one may have no home left, and a mount would make one.
    let gone = docker.gone(&before.made).map_err(other)?;
    if gone.is_some_and(|gone| !gone.home_kept)
        || (gone.is_some() && !is_its_own_home(docker, &before).map_err(other)?)
    {
        return Err(Refused::Other(format!(
            "Docker lists no home of runner {name}'s own, so nothing was carried from it"
        )));
    }
    let desktop = runners::desktop_label(config_root);
    // Nobody presses for this copy, so it has the rule of a carry of sign-ins whole: a runner made
    // before the mark may have run a chat without the sandbox that nothing records.
    let rule = no_carry(config_root, &before, &to).or_else(|| {
        made_before_the_mark(docker, &before).map(|why| {
            tracing::debug!(
                "purlis: runner {name}'s conversations are not carried by a look, as it may be \
                 made before purlis kept which runners ran a chat without the sandbox: {why}"
            );
            NoCarry::WithoutTheSandbox
        })
    });
    let copied = if rule.is_some() {
        // Only read again, for whose they are.
        docker.conversations(&before.made, &to.made, &desktop)
    } else {
        (how.runs_none)().map_err(Refused::Other)?;
        let copy = || docker.carry_conversations(&before.made, &to.made, &desktop);
        copy().and_then(|copied| {
            let no_place = profiles_without_a_place(&copied);
            if no_place.is_empty() || !(how.keeps)(&no_place) {
                return Ok(copied);
            }
            copy()
        })
    };
    let copied = match copied {
        Ok(copied) => copied,
        Err(why) => {
            // The next look finishes it. One that fails again waits.
            conversation_carries().failed_after_the_first(
                &whose,
                &why.0,
                std::time::Instant::now(),
            );
            return Err(Refused::Other(why.0));
        }
    };
    let locked = runners::lock(config_root);
    let Some(now) = runners::named(config_root, name)? else {
        swept_after_a_mount(config_root, docker, &before);
        return Ok(Carry::All { found: 0 });
    };
    if !both_stand(config_root, &before, &now, &to) {
        return Err(Refused::Other(format!(
            "runner {name} changed while its conversations were copied, so they are looked at \
             again at the next look"
        )));
    }
    // A runner held for a stop, whose home holds none, stays the person's.
    if copied.left == 0 && rule.is_none() && (copied.found > 0 || !now.held) {
        conversation_carries().cleared(&whose);
        released(config_root, docker, &now, &locked)?;
        // One that ran had no chat as it was copied, and a draining runner takes none.
        carried_homes().insert(carried_at, still);
        return Ok(Carry::All {
            found: copied.found,
        });
    }
    carried_homes().remove(&carried_at);
    if how.hold && !now.held {
        runners::note_locked(config_root, name, |kept| kept.held = true, &locked)?;
    }
    if how.paced {
        conversation_carries().failed(
            &whose,
            "some of its chats' conversations could not be carried",
            std::time::Instant::now(),
        );
    }
    Ok(Carry::Kept(NotCarried {
        rule,
        left: copied.which,
    }))
}

/// The profiles whose conversations were left as the pool's runner does not keep them, each once.
fn profiles_without_a_place(copied: &crate::dockerpool::Conversations) -> Vec<String> {
    copied
        .which
        .iter()
        .filter(|one| one.why == crate::dockerpool::NotCopied::NoProfile)
        .filter_map(|one| one.profile.clone())
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect()
}

/// **The draining runner `kept` is held no more**, its conversations carried: its last stop, as
/// Docker says now, is taken as one from before its drain, since nothing it ended is only there
/// now ([`drain_look`]). A stop after this holds it again.
fn released(
    config_root: &Path,
    docker: &Docker,
    kept: &Kept,
    locked: &runners::Locked,
) -> Result<(), Refused> {
    let ran = docker.ran(&kept.made).ok();
    let stopped_since = ran.is_some_and(|ran| drain_look(kept, ran) == DrainLook::Held);
    if !kept.held && !stopped_since {
        return Ok(());
    }
    runners::note_locked(
        config_root,
        kept.name(),
        |kept| {
            kept.held = false;
            if let Some(ran) = ran {
                kept.last_stop = Some(ran.finished.unwrap_or(0));
            }
        },
        locked,
    )
}

/// **Since when nothing can have changed `kept`'s home**: the time it stopped, or `0` for one
/// whose container is gone. `None` for one that runs, or whose stop Docker does not say.
fn stands_still(docker: &Docker, kept: &Kept) -> Result<Option<u64>, Refused> {
    let gone = docker
        .gone(&kept.made)
        .map_err(|why| Refused::Other(why.0))?;
    if gone.is_some() {
        return Ok(Some(0));
    }
    Ok(docker
        .ran(&kept.made)
        .ok()
        .filter(|ran| !ran.running)
        .and_then(|ran| ran.finished))
}

/// The homes with no conversation left to carry, each to one runner, and since when each stands
/// still ([`stands_still`]), `None` for one that ran as it was carried. In memory: a restart looks
/// at each again.
type CarriedHomes = std::collections::HashMap<(Whose, String), Option<u64>>;

/// Where [`carried_homes`] keeps what was carried from `from`'s home to `to`: by their containers'
/// ids, which no other runner ever has.
fn carried_between(config_root: &Path, from: &Kept, to: &Kept) -> (Whose, String) {
    (
        (
            config_root.to_path_buf(),
            from.made.container.as_str().to_owned(),
        ),
        to.made.container.as_str().to_owned(),
    )
}

fn carried_homes() -> std::sync::MutexGuard<'static, CarriedHomes> {
    static CARRIED: std::sync::LazyLock<std::sync::Mutex<CarriedHomes>> =
        std::sync::LazyLock::new(std::sync::Mutex::default);
    CARRIED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// The carries that failed or left some, paced as the reads are.
fn conversation_carries() -> &'static ConversationReads {
    static CARRIES: std::sync::OnceLock<ConversationReads> = std::sync::OnceLock::new();
    CARRIES.get_or_init(ConversationReads::default)
}

/// **How long a read of a home that failed `failures` times in a row waits before the next**
/// (#4861): ten minutes, twice as long after each failure, and never more than four hours. The
/// looks come every five minutes, so a Docker that cannot read a home is not asked at each.
fn read_again_after(failures: u32) -> std::time::Duration {
    READ_AGAIN_FIRST
        .checked_mul(1 << failures.saturating_sub(1).min(16))
        .map_or(READ_AGAIN_MOST, |wait| wait.min(READ_AGAIN_MOST))
}

/// How long a read of a home that failed once waits before the next (#4861).
const READ_AGAIN_FIRST: std::time::Duration = std::time::Duration::from_secs(10 * 60);

/// The longest a read of a home that keeps failing waits before the next (#4861).
const READ_AGAIN_MOST: std::time::Duration = std::time::Duration::from_secs(4 * 60 * 60);

/// Whose read of a home is paced: this machine's config root and the runner's container's id,
/// which no other runner ever has, as a name may be had again.
type Whose = (std::path::PathBuf, String);

/// **The reads of homes that failed** (#4861), in memory: a restart reads each again at once.
#[derive(Default)]
struct ConversationReads {
    held: std::sync::Mutex<std::collections::HashMap<Whose, (u32, std::time::Instant, String)>>,
}

impl ConversationReads {
    fn waiting(&self, whose: &Whose, now: std::time::Instant) -> Option<String> {
        let held = self
            .held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (_, until, why) = held.get(whose)?;
        let left = until
            .checked_duration_since(now)
            .filter(|left| !left.is_zero())?;
        Some(format!(
            "{why}; its home is read again in about {}",
            crate::counts::counted(left.as_secs().div_ceil(60), "minute", "minutes")
        ))
    }

    fn failed(&self, whose: &Whose, why: &str, now: std::time::Instant) {
        self.failed_waiting(whose, why, now, read_again_after);
    }

    /// [`Self::failed`], the first failure waiting for nothing (#10753).
    fn failed_after_the_first(&self, whose: &Whose, why: &str, now: std::time::Instant) {
        self.failed_waiting(whose, why, now, |failures| match failures {
            0 | 1 => std::time::Duration::ZERO,
            more => read_again_after(more - 1),
        });
    }

    fn failed_waiting(
        &self,
        whose: &Whose,
        why: &str,
        now: std::time::Instant,
        wait: impl Fn(u32) -> std::time::Duration,
    ) {
        let mut held = self
            .held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // A wait long over is forgotten, so this does not grow with runners that went.
        held.retain(|_, (_, until, _)| now.saturating_duration_since(*until) < READ_AGAIN_MOST);
        let failures = held.get(whose).map_or(0, |(failures, ..)| *failures) + 1;
        held.insert(
            whose.clone(),
            (failures, now + wait(failures), why.to_owned()),
        );
    }

    fn cleared(&self, whose: &Whose) {
        self.held
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .remove(whose);
    }
}

fn conversation_reads() -> &'static ConversationReads {
    static READS: std::sync::OnceLock<ConversationReads> = std::sync::OnceLock::new();
    READS.get_or_init(ConversationReads::default)
}

/// **Whether the home of `kept`, a runner whose drain began, holds a chat's conversation**
/// (#4633), read by a container of `with`'s image, `with` the pool's runner now
/// ([`Docker::conversations`]), so `kept` is not started. A home Docker lists no more, or one made
/// of its name since its container went, is not its own and holds nothing of it. Refused where
/// Docker did not answer or the home could not be read, which says nothing of it.
fn holds_a_conversation(
    config_root: &Path,
    docker: &Docker,
    kept: &Kept,
    with: &crate::dockerpool::Made,
) -> Result<bool, Refused> {
    // Docker not answering says nothing of it, and a mount of a home not there would make one.
    let gone = docker
        .gone(&kept.made)
        .map_err(|why| Refused::Other(why.0))?;
    if gone.is_some_and(|gone| !gone.home_kept)
        || (gone.is_some()
            && !is_its_own_home(docker, kept).map_err(|why| Refused::Other(why.0))?)
    {
        return Ok(false);
    }
    let found = docker
        .conversations(&kept.made, with, &runners::desktop_label(config_root))
        .map_err(|why| Refused::Other(why.0))?;
    Ok(found.found > 0)
}

/// **What bringing back a held runner's conversations did** (#4633): how many files it found, how
/// many it left where they were and how many of those are opencode's, and, once none was left, the
/// runner removed as a drain removes one.
#[derive(Debug)]
pub struct BroughtBack {
    pub found: u32,
    pub left: u32,
    pub seen: u32,
    /// The profiles of those left that the pool's runner does not keep, each once: once it keeps
    /// them, another try may bring theirs back.
    pub no_place: Vec<String>,
    pub removed: Option<Removed>,
}

/// **Brings back the held runner `name`'s conversations to its pool's runner** (#4633, ruled
/// 2026-11-02), at the person's press: a look carries what it can by itself
/// ([`carry_conversations`]), and this tries what that left. Each at its place in that runner's home, where a chat
/// that ended with the held runner resumes, and then, only once none is left behind, the held
/// runner is removed as [`remove_held`] removes it, its sign-ins carried. One left behind keeps
/// it held, for the person to bring back again or discard, and so does a home that holds none: a
/// press of Bring back never removes a home the person did not see brought back. One that runs
/// again, as a link can start it, is stopped first, so nothing changes under the copy: no chat
/// starts on a draining runner, so a stop ends none. Refused for a runner not held, and, as a carry
/// of sign-ins is ([`carry_sign_ins`]), where a chat ran on either runner without the sandbox or
/// they run as different users. **Refused too while a newer older runner of its pool may hold later
/// turns of the same chats** ([`newer_goes_first`], #10831), before anything is stopped or copied.
pub fn bring_back(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
) -> Result<BroughtBack, Refused> {
    let locked = runners::lock(config_root);
    let kept = runners::named(config_root, name)?
        .filter(|kept| kept.draining)
        .ok_or_else(|| Refused::Other(format!("no runner {name} is held on this machine")))?;
    let ran = docker.ran(&kept.made);
    // Held as the window shows it: noted, or as a look will note it.
    if !kept.held && !matches!(&ran, Ok(ran) if drain_look(&kept, *ran) == DrainLook::Held) {
        return Err(Refused::Other(format!(
            "no runner {name} is held on this machine"
        )));
    }
    let pool = kept.pool();
    let to = runners::runner_for(config_root, pool)?;
    if to.name() == name {
        return Err(Refused::Other(format!(
            "runner {name} is pool {pool}'s runner, so nothing is brought back to it"
        )));
    }
    let rule = no_carry(config_root, &kept, &to);
    if rule == Some(NoCarry::WithoutTheSandbox) {
        return Err(Refused::Other(format!(
            "a chat ran on runner {name} or on pool {pool}'s runner {} without the sandbox, or \
             may have, so its conversations are not brought back",
            to.name()
        )));
    }
    if rule == Some(NoCarry::AnotherUser) {
        return Err(Refused::Other(format!(
            "runner {name} runs as {} and pool {pool}'s runner {} as {}, so its conversations \
             are not brought back",
            kept.made.runner.user().spelled(),
            to.name(),
            to.made.runner.user().spelled()
        )));
    }
    if let Some(why) = newer_goes_first(config_root, &kept, &to)? {
        return Err(Refused::Other(why));
    }
    let gone = docker
        .gone(&kept.made)
        .map_err(|why| Refused::Other(why.0))?;
    if gone.is_some_and(|gone| !gone.home_kept)
        || (gone.is_some()
            && !is_its_own_home(docker, &kept).map_err(|why| Refused::Other(why.0))?)
    {
        return Err(Refused::Other(format!(
            "Docker lists no home of runner {name}'s own, so none of its conversations is there \
             to bring back"
        )));
    }
    if gone.is_none() {
        // Listed and not read, it may run: nothing is copied from under it.
        let running = ran
            .as_ref()
            .map_err(|why| Refused::Other(why.0.clone()))?
            .running;
        if running {
            docker
                .stop(&kept.made)
                .map_err(|why| Refused::Other(why.0))?;
        }
    }
    if !kept.held {
        runners::note_locked(config_root, name, |kept| kept.held = true, &locked)?;
    }
    let brought = docker
        .bring_back(&kept.made, &to.made, &runners::desktop_label(config_root))
        .map_err(|why| Refused::Other(why.0))?;
    if brought.found == 0 {
        return Err(Refused::Other(format!(
            "runner {name}'s home holds no conversation to bring back, so it stays: discard it to \
             remove it"
        )));
    }
    let removed = if brought.left == 0 {
        Some(drain_locked(
            config_root,
            docker,
            name,
            unpair,
            true,
            &locked,
        )?)
    } else {
        None
    };
    Ok(BroughtBack {
        found: brought.found,
        left: brought.left,
        seen: brought.seen,
        no_place: profiles_without_a_place(&brought),
        removed,
    })
}

/// **What a successor is seeded with**, of what its predecessor listed it `held` (#9359, D13):
/// each repository of a workspace whose project this desktop keeps, as a send names it. The
/// project's own repository goes over the link alone. Why, where this machine's records can't be
/// read.
pub fn seeds_wanted(
    config_root: &Path,
    held: &[crate::codelink::held::Held],
) -> Result<Vec<crate::codelink::Want>, String> {
    let loaded = crate::machine::read(config_root);
    if let Some(why) = loaded.unreadable {
        return Err(why);
    }
    let kept: std::collections::BTreeSet<String> = loaded
        .store
        .recents
        .iter()
        .filter_map(|recent| crate::scaffold::planefile::id_to_hold_by(&recent.plane).ok())
        .collect();
    let mut wants: Vec<crate::codelink::Want> = held
        .iter()
        .filter(|one| kept.contains(&one.project) && !one.refs.is_empty())
        .filter_map(|one| {
            Some(crate::codelink::Want {
                project: one.project.clone(),
                repo: a_workspaces_repo(&one.path)?,
            })
        })
        .collect();
    wants.sort();
    wants.dedup();
    Ok(wants)
}

/// The repository at `path` of a project as a send names it, `workspaces/<workspace>/<repo>`,
/// wherever in its workspace it is; `None` for the project's own, a branch folder and any other.
fn a_workspaces_repo(path: &str) -> Option<String> {
    let (workspace, repo) = match path.split('/').collect::<Vec<_>>().as_slice() {
        ["workspaces", workspace, folder, repo] if *folder == crate::repofolder::REPOS => {
            (*workspace, *repo)
        }
        ["workspaces", workspace, repo] => (*workspace, *repo),
        _ => return None,
    };
    (crate::contain::workspace_name_ok(workspace) && crate::contain::repo_name_ok(repo))
        .then(|| format!("workspaces/{workspace}/{repo}"))
}

/// **Seeds the pool's runner with the code of its draining runner `name`** (#9359, D13), just
/// before [`drain`] removes it with its home: `wants` of the predecessor's home, on the Docker
/// host, for at most the pool's `codeSendTime`. Outside the runners' lock, so no start waits on
/// it. A runner a chat ran on without the sandbox is seeded all the same: only branches cross,
/// each object checked. What the seed said, or `None` where there was nothing to seed from.
pub fn seed_successor(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    wants: &[crate::codelink::Want],
) -> Result<Option<String>, Refused> {
    // One seed at a time in this process: a second would take the first's container for one
    // left over, and its caller would remove the home being read.
    static SEEDING: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let _one = SEEDING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if wants.is_empty() {
        return Ok(None);
    }
    let Some(old) = runners::named(config_root, name)?.filter(|kept| kept.draining) else {
        return Ok(None);
    };
    let to = runners::runner_for(config_root, old.pool())?;
    if to.name() == name {
        return Ok(None);
    }
    if old.made.runner.user() != to.made.runner.user() {
        tracing::info!(
            step = "code_seed",
            "purlis: runner {name} is not seeded from: its successor's image runs as another user"
        );
        return Ok(None);
    }
    on_its_engine(docker, &old)?;
    on_its_engine(docker, &to)?;
    let minutes = runners::chosen_limits_of(config_root, old.pool())?
        .in_force(crate::poollimits::LimitId::CodeSendTime);
    let said = docker
        .seed_code(
            &old.made,
            &to.made,
            &runners::desktop_label(config_root),
            std::time::Duration::from_secs(minutes.saturating_mul(60)),
            wants,
        )
        .map_err(|why| Refused::Other(why.0))?;
    if let Some(said) = &said {
        tracing::info!(
            step = "code_seed",
            "purlis: runner {} was seeded from runner {name}: {}",
            to.name(),
            said.trim()
        );
    }
    Ok(said)
}

/// **Removes the draining runner `name`** (#2749), once its last chat has ended, as a runner is
/// removed ([`runners::remove`]). Refused for a runner that is not draining.
///
/// First this desktop is taken out of its peers, so nothing links to it while its sign-ins are
/// carried (#4146). A runner that runs and was not taken out stays until the next look; one that
/// is stopped cannot be asked, and the drain goes on. Then its
/// sign-ins are carried to its pool's runner, on the Docker host ([`Docker::copy_profiles`],
/// #4011), once, however many looks its removal takes, and only then is it removed with its
/// home's volume, so a profile signed in on the pool stays signed in and no sign-in is ever held
/// by two runners at once (#4055, ruled 2026-10-30). One the pool's runner signed in on its own
/// is kept over the carried one, and one signed out of the pool is not carried (#4145). A sign-in
/// that cannot be carried is said in the log, and the runner is removed all the same: that
/// profile is signed in again on the pool, unless its removal fails too and the next look's second
/// try carries it (#4298). None is carried to or from a runner a chat ran on without the sandbox
/// ([`crate::runnertaint`]).
pub fn drain(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
) -> Result<Removed, Refused> {
    let locked = runners::lock(config_root);
    if runners::named(config_root, name)?.is_some_and(|kept| kept.held) {
        return Err(Refused::Other(format!(
            "runner {name} is held, so only the person removes it"
        )));
    }
    drain_locked(config_root, docker, name, unpair, false, &locked)
}

/// [`drain`], under the lock `locked`, its sign-ins carried only from a home still its own where
/// `only_its_own_home` says so ([`carry_once`]).
fn drain_locked(
    config_root: &Path,
    docker: &Docker,
    name: &str,
    unpair: Option<&Unpair<'_>>,
    only_its_own_home: bool,
    locked: &runners::Locked,
) -> Result<Removed, Refused> {
    match runners::named(config_root, name)? {
        Some(kept) if kept.draining => {
            // Another engine knows nothing of its container or its home (#4166).
            on_its_engine(docker, &kept)?;
            let peer = if kept.unpaired {
                None
            } else {
                unpair.map(|unpair| unpair(&kept))
            };
            if matches!(peer, Some(Err(_))) && docker.ran(&kept.made).is_ok_and(|ran| ran.running) {
                return Err(Refused::Other(format!(
                    "runner {name} runs and was not unpaired, so it stays"
                )));
            }
            if matches!(peer, Some(Ok(())))
                && let Err(why) =
                    runners::note_locked(config_root, name, |kept| kept.unpaired = true, locked)
            {
                tracing::warn!("purlis: runner {name} may be asked again: {why}");
            }
            carry_once(config_root, docker, &kept, only_its_own_home, locked);
            let mut removed = runners::remove_locked(config_root, docker, name, None, locked)?;
            removed.peer = peer;
            Ok(removed)
        }
        Some(_) => Err(Refused::Other(format!(
            "runner {name} is its pool's runner, not one draining, so it was not removed"
        ))),
        None => Err(Refused::Other(format!(
            "no runner named {name} is kept on this machine"
        ))),
    }
}

/// **Carries `kept`'s sign-ins once, however many looks its removal takes** (#4055), and once more
/// where Docker failed the first try (#4298). A second try comes later, so like a carry from a
/// runner with no container (`only_its_own_home`) it takes only a home that is still its own.
fn carry_once(
    config_root: &Path,
    docker: &Docker,
    kept: &Kept,
    only_its_own_home: bool,
    locked: &runners::Locked,
) {
    if kept.carried {
        return;
    }
    let name = kept.name();
    let its_own = if only_its_own_home || kept.carry_failed {
        is_its_own_home(docker, kept)
    } else {
        Ok(true)
    };
    let dockers_failure = match its_own {
        Ok(true) => carry_sign_ins(config_root, docker, kept, locked),
        Ok(false) => false,
        Err(why) => {
            tracing::warn!("purlis: runner {name}'s home could not be read to carry from: {why}");
            true
        }
    };
    let try_again = dockers_failure && !kept.carry_failed;
    if let Err(why) = runners::note_locked(
        config_root,
        name,
        |kept| {
            kept.carried = !try_again;
            kept.carry_failed = try_again;
        },
        locked,
    ) {
        tracing::warn!("purlis: runner {name} may be carried from again: {why}");
    }
}

/// **Carries the draining runner `drained`'s sign-ins to its pool's runner** (#4011, #4055),
/// as it drains: what cannot be carried is said in the log and never holds the drain back.
/// Whether what stopped it was Docker's failure, which may pass, and not a rule that holds.
fn carry_sign_ins(
    config_root: &Path,
    docker: &Docker,
    drained: &Kept,
    locked: &runners::Locked,
) -> bool {
    let pool = drained.pool();
    let Ok(to) = runners::runner_for(config_root, pool) else {
        return false;
    };
    if to.name() == drained.name() {
        return false;
    }
    if [&drained.made, &to.made]
        .iter()
        .any(|made| crate::runnertaint::ran_unsandboxed(config_root, &made.container))
    {
        tracing::warn!(
            "purlis: a chat ran on runner {} or on pool {pool}'s runner {} without the sandbox, \
             or may have, so its profiles' sign-ins were not carried; sign them in again on pool \
             {pool}",
            drained.name(),
            to.name()
        );
        return false;
    }
    if let Some(why) = made_before_the_mark(docker, drained) {
        tracing::warn!(
            "purlis: runner {} is not known to be made after purlis began to keep which runners \
             a chat ran on without the sandbox ({why}), so its profiles' sign-ins were not \
             carried; sign them in again on pool {pool}",
            drained.name()
        );
        return false;
    }
    if drained.made.runner.user() != to.made.runner.user() {
        tracing::warn!(
            "purlis: runner {} runs as {} and pool {pool}'s runner {} as {}, so its profiles' \
             sign-ins were not carried; sign them in again on pool {pool}",
            drained.name(),
            drained.made.runner.user().spelled(),
            to.name(),
            to.made.runner.user().spelled()
        );
        return false;
    }
    match docker.copy_profiles(
        &drained.made,
        &to.made,
        &runners::desktop_label(config_root),
        &drained.signed_out,
    ) {
        Ok(()) => {
            carried_not_to_sign_in_again(config_root, drained, &to, locked);
            false
        }
        Err(why) => {
            tracing::warn!(
                "purlis: the sign-ins of runner {} were not carried to pool {pool}'s runner {}, \
                 so its profiles are signed in again there unless a later look carries them: \
                 {why}",
                drained.name(),
                to.name()
            );
            true
        }
    }
}

/// **`to` no longer names the profiles whose sign-ins `drained` carried to it** (#10174). One
/// `drained` still named itself was never signed in on it, so it stays named, and so does one that
/// another runner of the pool, still to carry its own, may hold.
fn carried_not_to_sign_in_again(
    config_root: &Path,
    drained: &Kept,
    to: &Kept,
    locked: &runners::Locked,
) {
    let Ok(draining) = runners::draining(config_root) else {
        return;
    };
    let others: Vec<&Kept> = draining
        .iter()
        .filter(|one| one.pool() == drained.pool() && one.name() != drained.name() && !one.carried)
        .collect();
    let left: Vec<String> = to
        .sign_in_again
        .iter()
        .filter(|name| {
            drained.sign_in_again.contains(name)
                || others.iter().any(|one| !one.sign_in_again.contains(name))
        })
        .cloned()
        .collect();
    if left == to.sign_in_again {
        return;
    }
    if let Err(why) = runners::note_sign_ins_wanted(config_root, to.name(), left, locked) {
        tracing::warn!(
            "purlis: runner {} may still name profiles to sign in again: {why}",
            to.name()
        );
    }
}

/// **The first purlis whose runners a desktop can mark** ([`crate::runnertaint`]): it keeps a
/// runner's engine and home with its row, and its runners say what programs their chats run, so
/// a held chat that ran without the sandbox marks its runner.
const MARKED_SINCE: (u64, u64, u64) = (0, 5, 0);

/// **Why `drained` is not known to be made after the mark** (ruled 2026-11-08), or `None` where it
/// is: its row keeps its engine and its home's making, and its image's own purlis, asked from the
/// image pinned by digest and never from its container, is [`MARKED_SINCE`] or later. A runner
/// made before could have run a chat without the sandbox that no mark records, so nothing is
/// carried from it: what cannot be read counts as before.
fn made_before_the_mark(docker: &Docker, drained: &Kept) -> Option<String> {
    if drained.engine.is_none() || drained.home_created.is_none() {
        return Some("its row keeps no engine or home".to_owned());
    }
    match docker.image_version_of(&drained.made) {
        Ok(version) if marked_since(&version) => None,
        Ok(version) => Some(format!("it runs purlis {version}")),
        Err(why) => Some(format!("its purlis version could not be read: {why}")),
    }
}

/// Whether `version`, as `purlis --version` says it (`0.5.1`, `0.6.0-rc.1`), is
/// [`MARKED_SINCE`] or later; a version not in that form is not.
fn marked_since(version: &str) -> bool {
    let core = version.split(['-', '+']).next().unwrap_or_default();
    let mut parts = core.split('.').map(str::parse::<u64>);
    match (parts.next(), parts.next(), parts.next(), parts.next()) {
        (Some(Ok(major)), Some(Ok(minor)), Some(Ok(patch)), None) => {
            (major, minor, patch) >= MARKED_SINCE
        }
        _ => false,
    }
}

/// **Removes the draining runner `name`, which was removed outside purlis** (#4168): the engine
/// that made it no longer lists its container, so none of its chats runs and it cannot be asked.
/// Its sign-ins are carried only from a home still there that is its own ([`is_its_own_home`]),
/// and its row and whatever is left of it go. Refused for a runner Docker still lists, or where
/// another engine answers.
pub fn drain_removed(config_root: &Path, docker: &Docker, name: &str) -> Result<Removed, Refused> {
    let locked = runners::lock(config_root);
    let kept = runners::named(config_root, name)?
        .filter(|kept| kept.draining)
        .ok_or_else(|| Refused::Other(format!("no runner {name} is draining on this machine")))?;
    // With no engine kept, nothing says the engine answering is the one that made it.
    if kept.engine.is_none() {
        return Err(Refused::Other(format!(
            "runner {name} has no engine kept, so it is not known to be removed"
        )));
    }
    let missing = docker
        .missing(&kept.made, kept.engine.as_deref())
        .map_err(|why| Refused::Other(why.0))?;
    let Some(Missing::Removed(gone)) = missing else {
        return Err(Refused::Other(format!(
            "runner {name} is not known to be removed, so it stays as it is"
        )));
    };
    if gone.home_kept {
        carry_once(config_root, docker, &kept, true, &locked);
    }
    runners::remove_locked(config_root, docker, name, None, &locked)
}

/// A draining runner's name, and whether a sign-out ran there or why not.
pub type DrainingSignOut = (String, Result<(), String>);

/// **What signing `profile` out of pool `pool` did on its draining runners** (#4121, #4145): each
/// one's name and whether its harness's sign-out ran. Whatever it did, no drain carries that
/// sign-in ([`runners::hold_from_carrying`]), so a runner it did not reach holds the sign-in only
/// until it is removed with its home. The harness's sign-out runs only on a runner not in `seen`,
/// those an earlier look of this sign-out answered for (#4298).
pub fn sign_out_draining(
    config_root: &Path,
    docker: &Docker,
    pool: &str,
    profile: &str,
    seen: &[DrainingSignOut],
) -> Result<Vec<DrainingSignOut>, Refused> {
    Ok(runners::hold_from_carrying(config_root, pool, profile)?
        .into_iter()
        .filter(|kept| !seen.iter().any(|(runner, _)| runner == kept.name()))
        .map(|kept| {
            let did = docker.sign_out(&kept.made, profile);
            (kept.name().to_owned(), did)
        })
        .collect())
}

/// **The claim a cluster pool's runner is made by on this desktop** (#3292): the pool's name and
/// this desktop's label, made of its device id ([`crate::clusterpool::desktop_label`]), so two
/// desktops of one person never take each other's claim, within the 63 characters a kept
/// claim's pod is named in.
pub fn claim_name(device: &str, pool: &str) -> String {
    format!("{pool}-{}", crate::clusterpool::desktop_label(device))
}

/// **The claim of the chat `chat`'s fresh runner of a cluster pool** (#3709): [`claim_name`]'s, and
/// the chat's hash, so a desktop's chats never take each other's.
pub fn fresh_claim_name(device: &str, pool: &str, chat: &str) -> String {
    let chat = crate::clusterpool::desktop_label(chat);
    format!("{}-{}", claim_name(device, pool), &chat[..8])
}

/// **Held while a chat's fresh claim is made and waited on**, so [`sweep_orphan_fresh_claims`] takes
/// none being made now for a crash's: its age says nothing where this machine slept on the way.
/// Let go of by the kernel where the process dies.
struct MakingAClaim {
    config_root: std::path::PathBuf,
    claim: String,
    _lock: crate::machine::Lock,
}

impl MakingAClaim {
    /// None where another holds it.
    fn of(config_root: &Path, claim: &str) -> Option<MakingAClaim> {
        let lock = crate::machine::Lock::named_within(
            config_root,
            &Self::file(claim),
            std::time::Duration::ZERO,
        )?;
        Some(MakingAClaim {
            config_root: config_root.to_path_buf(),
            claim: claim.to_owned(),
            _lock: lock,
        })
    }

    fn file(claim: &str) -> String {
        format!("cluster-claim-{claim}.lock")
    }
}

impl Drop for MakingAClaim {
    fn drop(&mut self) {
        crate::machine::Lock::remove(&self.config_root, &Self::file(&self.claim));
    }
}

/// **A runner of the cluster pool `name` for the chat `chat` alone** (#3709), kept only while that
/// chat runs: a fresh claim is made, waited on for at most `within` until the operator vouches for
/// it under the pool's pin, paired with no question and kept, with `of`, where its work goes back
/// to (#4569). What fails deletes the claim, and says so. A chat that has one is given it again.
pub fn claim_fresh(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    chat: &str,
    of: runners::FreshOf,
    desktop: &Pinned,
    within: std::time::Duration,
) -> Result<runners::ClusterKept, Refused> {
    if let Some((_, kept)) = runners::fresh_runner_of(config_root, chat)? {
        return Ok(kept);
    }
    // Only of a pool whose add finished: one that fails forgets its pool, and a fresh runner with
    // no pool would refuse the whole file. No lock across the wait: tasks start side by side.
    if runners::cluster_runner_for(config_root, name)?.is_none() {
        return Err(Refused::Other(format!(
            "no cluster pool named {name} is on this machine"
        )));
    }
    let pool = runners::cluster_pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| {
            Refused::Other(format!("no cluster pool named {name} is on this machine"))
        })?;
    let kubectl = pool.kubectl(kubectl);
    let pin = pool.pin()?;
    let claim = fresh_claim_name(&desktop.device, pool.name(), chat);
    // Another start of the same chat may hold it: this one goes on as it would have.
    let _making = MakingAClaim::of(config_root, &claim);
    let label = crate::clusterpool::desktop_label(&desktop.device);
    let paired = crate::clusterpool::claim_and_pair(
        &kubectl,
        &pin,
        &crate::clusterpool::ClaimTo {
            pool: pool.pool(),
            namespace: pool.namespace(),
            name: &claim,
            desktop: &label,
            keeping: crate::clusterpool::Keeping::Fresh,
        },
        desktop,
        within,
        ASKED_EVERY,
    )
    .map_err(|why| Refused::Other(why.to_string()))?;
    let kept = runners::ClusterKept {
        name: pool.name().to_owned(),
        claimed: paired.claimed,
        pod: paired.vouched.pod,
        pinned: paired.pinned,
        paired: runners::now(),
        chat: Some(chat.to_owned()),
        of: Some(Box::new(of)),
    };
    let locked = runners::lock(config_root);
    match runners::keep_cluster_runner_locked(config_root, &kept, desktop, &locked) {
        Ok(()) => Ok(kept),
        Err(why) => Err(match kubectl.delete_claim(pool.namespace(), &claim) {
            Ok(()) => why,
            Err(left) => Refused::Other(format!(
                "{why}; and the claim could not be deleted ({left}): delete the claim {claim} in \
                 namespace {} with kubectl",
                pool.namespace()
            )),
        }),
    }
}

/// How old a fresh Claim of this desktop with no record must be before it is taken for one a
/// crash left (#4569): far past any start's wait for its runner, so no start still making one is
/// ever taken for gone.
pub const ORPHAN_AFTER: u64 = 2 * 3600;

/// How far a cluster's clock may be from this desktop's for [`sweep_orphan_fresh_claims`] to
/// tell a claim made since a pool was added from one made before: a claim made less than this
/// after is left.
pub const SKEW: u64 = 600;

/// **The fresh Claims of this desktop that no record holds, left by a crash between the claim and
/// its record** (#4569), deleted, by name. A record is written only once its runner is paired and
/// before any chat starts there, so such a claim never ran a task and holds no work. Only a
/// Claim marked as this desktop's, not kept, named as this desktop names a chat's fresh claim of
/// that pool, made more than [`ORPHAN_AFTER`] ago by the cluster's word, and made since that pool
/// was added here: a claim an earlier pool of that name left as it was removed is never one. Nor is
/// one a start on this machine is making now, however old. A pool whose cluster can't be asked is passed over, and tried at the next sweep.
pub fn sweep_orphan_fresh_claims(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    device: &str,
    now: u64,
) -> Result<Vec<String>, Refused> {
    let label = crate::clusterpool::desktop_label(device);
    let recorded: Vec<String> = runners::fresh_runners(config_root)?
        .into_iter()
        .map(|kept| kept.claimed.name)
        .collect();
    let mut deleted = Vec::new();
    for pool in runners::cluster_pools(config_root)? {
        // Only a claim made since this pool was added: one an earlier pool of the name left when
        // it was removed may still hold a task's work, and its removal said so.
        let Some((_, own)) = runners::cluster_runner_for(config_root, pool.name())? else {
            continue;
        };
        let added = own.paired;
        let kubectl = pool.kubectl(kubectl);
        let prefix = format!("{}-", claim_name(device, pool.name()));
        let listed = match kubectl.claims_in(pool.namespace()) {
            Ok(listed) => listed,
            Err(why) => {
                tracing::info!(
                    "purlis: pool {}'s claims could not be listed: {why}",
                    pool.name()
                );
                continue;
            }
        };
        for claim in listed {
            let ours = claim.seen.desktop.as_deref() == Some(label.as_str()) && !claim.seen.kept;
            let named = claim
                .name
                .strip_prefix(&prefix)
                .is_some_and(|hash| hash.len() == 8 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            let old = claim.made.is_some_and(|made| {
                made.saturating_add(ORPHAN_AFTER) < now && made > added.saturating_add(SKEW)
            });
            if !ours || !named || !old || recorded.contains(&claim.name) {
                continue;
            }
            let Some(_not_being_made) = MakingAClaim::of(config_root, &claim.name) else {
                continue;
            };
            // One whose start ended since the records were read is recorded by now.
            if runners::fresh_runners(config_root)?
                .iter()
                .any(|kept| kept.claimed.name == claim.name)
            {
                continue;
            }
            match kubectl.delete_claim(pool.namespace(), &claim.name) {
                Ok(()) => deleted.push(claim.name),
                Err(why) => tracing::info!(
                    "purlis: the claim {} no record holds was not deleted: {why}",
                    claim.name
                ),
            }
        }
    }
    Ok(deleted)
}

/// **The chat `chat` ended, so its fresh runner goes** (#3709): its claim is deleted, then its
/// record. A claim that could not be deleted keeps its record, so it is tried again.
pub fn release_fresh(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    chat: &str,
) -> Result<(), Refused> {
    let Some((pool, kept)) = runners::fresh_runner_of(config_root, chat)? else {
        return Ok(());
    };
    pool.kubectl(kubectl)
        .delete_claim(&kept.claimed.namespace, &kept.claimed.name)
        .map_err(|why| Refused::Other(why.to_string()))?;
    let locked = runners::lock(config_root);
    runners::forget_fresh_runner_locked(config_root, chat, &locked)
}

/// **Whether the operator of the cluster pool `pool` keeps a fresh Claim's runner through idle**
/// (#4569), which a task's commits rely on while its desktop is away: on its signed word, holding
/// at `now`, read each time it counts (at a start and at a release), never kept. Refused, with
/// why, where it can't be asked or does not say so now: the caller takes that as no.
pub fn fresh_runners_stay(
    pool: &runners::ClusterPool,
    kubectl: &crate::clusterpool::Kubectl,
    now: u64,
) -> Result<(), Refused> {
    let seen = pool
        .kubectl(kubectl)
        .pool(pool.pool())
        .map_err(|why| Refused::Other(why.to_string()))?;
    pool.pin()?
        .says(&seen, crate::clusterpool::FRESH_RUNNERS_STAY, now)
        .map_err(Refused::Other)
}

/// **Whether the chat `chat`'s fresh runner holds nothing to fetch any more** (#4569): its claim is
/// gone or is another's, or the operator vouches for another pod or another key. Its home is the
/// pod's own, so what was there went with it. A cluster that does not answer is refused, and a
/// runner not vouched for now, or whose statement can't be read, is no such word: its work may
/// still be there.
pub fn fresh_runner_lost(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    chat: &str,
) -> Result<bool, Refused> {
    let Some((pool, kept)) = runners::fresh_runner_of(config_root, chat)? else {
        return Ok(true);
    };
    let kubectl = pool.kubectl(kubectl);
    let (namespace, claim) = (&kept.claimed.namespace, &kept.claimed.name);
    let seen = kubectl
        .claim_seen(namespace, claim)
        .map_err(|why| Refused::Other(why.to_string()))?;
    if seen.is_none_or(|seen| seen.uid != kept.claimed.uid) {
        return Ok(true);
    }
    let vouched = crate::clusterpool::vouched_for(&kubectl, &pool.pin()?, &kept.claimed);
    Ok(vouched.is_ok_and(|vouched| {
        vouched.is_some_and(|vouched| vouched.pod != kept.pod || vouched.key != kept.pinned.key)
    }))
}

/// **The lock an add of the cluster pool `name` holds from start to end** (#3292), and a removal
/// of it, so neither meets a pool half made.
fn adding(config_root: &Path, name: &str) -> crate::machine::Lock {
    crate::machine::Lock::named(config_root, &adding_lock(name))
}

fn adding_lock(name: &str) -> String {
    format!("cluster-add-{name}.lock")
}

/// How long adding a cluster pool waits for the cluster operator to vouch for its runner, not
/// counting the time the runner waits for a node or its image.
pub const VOUCHED_WITHIN: std::time::Duration = std::time::Duration::from_secs(20 * 60);

/// How often it asks.
pub const ASKED_EVERY: std::time::Duration = std::time::Duration::from_secs(2);

/// **The programs a pool's kubectl runs, as they are found now** (#3292): kubectl itself and each
/// credential plugin `context` (the pool's context as JSON) names, each both as it is named (a
/// link on the way among them) and by its real path, links followed. Refused, with a sentence,
/// for a plugin purlis does not find, and for a program someone else can change
/// ([`crate::programtrust`], #11088).
fn programs_run(
    kubectl: &crate::clusterpool::Kubectl,
    context: &str,
    home: Option<&Path>,
) -> Result<Vec<std::path::PathBuf>, Refused> {
    let said = |why: crate::clusterpool::Refused| Refused::Other(why.to_string());
    let mut named = vec![kubectl.program().to_path_buf()];
    for command in crate::clusterpool::plugins_named(context).map_err(said)? {
        named.push(kubectl.plugin_at(&command).ok_or_else(|| {
            Refused::Other(format!(
                "the kubeconfig's context runs the credential plugin {command}, which purlis did \
                 not find beside kubectl or in this machine's own folders, so nothing was added; \
                 name it by its absolute path in the kubeconfig"
            ))
        })?);
    }
    let mut programs: Vec<std::path::PathBuf> = Vec::new();
    for program in named {
        let chain = links_to(&program).map_err(|why| {
            Refused::Other(format!(
                "{} could not be read as a program ({why}), so nothing was added",
                program.display()
            ))
        })?;
        if let Some(real) = chain.last() {
            package_holdable(real, home)?;
        }
        for path in chain {
            if !programs.contains(&path) {
                programs.push(path);
            }
        }
    }
    kubectl
        .clone()
        .holding(programs.iter().cloned())
        .trusted()
        .map_err(said)?;
    Ok(programs)
}

/// **`program` and every link on the way to its file** (#3292): the name as given, each link it
/// leads through, in order, and last the real file, links followed. At most 40 links, as a
/// system follows them.
fn links_to(program: &Path) -> std::io::Result<Vec<std::path::PathBuf>> {
    let mut chain = vec![program.to_path_buf()];
    let mut at = program.to_path_buf();
    for _ in 0..40 {
        let Ok(next) = std::fs::read_link(&at) else {
            break;
        };
        let next = match at.parent() {
            Some(folder) if next.is_relative() => folder.join(next),
            _ => next,
        };
        chain.push(next.clone());
        at = next;
    }
    let real = program.canonicalize()?;
    if !chain.contains(&real) {
        chain.push(real);
    }
    Ok(chain)
}

/// **Whether the package `real`, a program's real file, belongs to can be held whole** (#3292):
/// never where it is the whole home folder, `/` or a folder above the home, which would keep
/// every chat from writing anything there. Refused with a sentence that says what to do.
fn package_holdable(real: &Path, home: Option<&Path>) -> Result<(), Refused> {
    let package = crate::sandbox::package_root(real);
    let too_wide =
        package.parent().is_none() || home.is_some_and(|home| home.starts_with(&package));
    if too_wide {
        return Err(Refused::Other(format!(
            "{} is in {}, which purlis would have to keep every chat from writing to hold it, \
             so nothing was added; move it into a folder of its own and name it there in the \
             kubeconfig",
            real.display(),
            package.display()
        )));
    }
    Ok(())
}

/// **What the pool's own copy `kept` of a context signs in with**, once the person said yes to the
/// program the context itself names ([`crate::poolsetup::signin`]), asked again here so no caller
/// starts a program unasked. None where it signs in without one, and refused where it signs in in a
/// way purlis never runs. Asked before `kept` is written, so a refusal leaves no copy.
/// `taken_from` is pointed at `context` of `kubeconfig`, and `copy` is where the pool keeps `kept`.
fn said_yes_to(
    config_root: &Path,
    taken_from: &crate::clusterpool::Kubectl,
    (kubeconfig, context): (&Path, &str),
    kept: &str,
    copy: &Path,
) -> Result<Option<SaidYes>, Refused> {
    use crate::poolsetup::{
        cluster::{Unread, wanted_by},
        plugin,
        signin::SignsIn,
    };
    let ask_first = || {
        Refused::Other(format!(
            "context {} signs in with a program you haven't said purlis may run, or that changed \
             since, so nothing was changed; look at what it is and say yes to it if you expected \
             it, then try again",
            crate::shown::short(context)
        ))
    };
    let named =
        crate::clusterpool::plugins_named(kept).map_err(|why| Refused::Other(why.to_string()))?;
    let written: serde_json::Value = serde_json::from_str(kept).map_err(|_| ask_first())?;
    let copied =
        plugin::wanted(&written).map_err(|why| Refused::Other(Unread::Never(why).said()))?;
    // More programs than the one asked about is a copy no yes was given to.
    if named.len() != usize::from(copied.is_some()) {
        return Err(ask_first());
    }
    let Some(copied) = copied else {
        return Ok(None);
    };
    let wanted = wanted_by(taken_from, context)
        .map_err(|why| Refused::Other(why.said()))?
        .ok_or_else(ask_first)?;
    let program = taken_from
        .plugin_at(&wanted.command)
        .ok_or_else(|| Refused::Other(plugin::needs(&wanted.command)))?;
    // Every part as the copy has it written is the part the person said yes to, or the file changed
    // between the two reads. A copy names the program by the path it was found at, and holds the
    // certificate itself, never its file.
    let agreed = plugin::Wanted {
        command: program.display().to_string(),
        certificate_file: None,
        ..wanted.clone()
    };
    let from = SignsIn {
        kubeconfig: kubeconfig.to_path_buf(),
        context: context.to_owned(),
        program: program.clone(),
        wanted,
    };
    if copied != agreed || !crate::poolsetup::signin::confirmed(config_root, &from) {
        return Err(ask_first());
    }
    let copy = SignsIn {
        kubeconfig: copy.to_path_buf(),
        context: context.to_owned(),
        program,
        wanted: copied,
    };
    Ok(Some(SaidYes { from, copy }))
}

/// A yes given to a context's program, and the pool's own copy it holds for too.
struct SaidYes {
    from: crate::poolsetup::signin::SignsIn,
    copy: crate::poolsetup::signin::SignsIn,
}

impl SaidYes {
    /// Keeps the yes for the copy. One that can't be kept is asked for again, and stops nothing.
    fn carry(said: Option<&SaidYes>, config_root: &Path) {
        let Some(said) = said else { return };
        if let Err(why) = crate::poolsetup::signin::carry(config_root, &said.from, &said.copy) {
            tracing::warn!("purlis: a yes to a sign-in program wasn't kept for its pool: {why:?}");
        }
    }
}

/// **Adds the cluster pool `pool` on this machine** (#3292), through `kubectl` (found on this
/// machine, pointed at the pool's kubeconfig and context here), for the desktop that is
/// `desktop`:
///
/// - the cluster's Pool must still name the key the person checked, and that key must be one the
///   person confirmed: `pasted`, as their cluster's admin gave it, or, with nothing pasted, the
///   one this machine made in this Pool setup, on the pool's context, in that cluster
///   ([`crate::poolsetup::confirm_key`]). Whatever the caller says of how it was confirmed, it is
///   asked again here, so no caller pins an unconfirmed key;
/// - **the pool keeps its own copy of the context** ([`runners::keep_kubeconfig`]), and every
///   later run of its kubectl is pointed at it, whatever the kubeconfig says later;
/// - the programs its kubectl runs are found and kept with the pool, for no chat to write
///   ([`runners::cluster_holds`]); one that cannot be held refuses the add;
/// - a kept runner is claimed in its namespace, marked as this desktop's, waited on for at most
///   `within` until the operator vouches for it, paired and kept.
///
/// `runners.json` is locked only for each write, never across the wait. What fails deletes the
/// claim, the copy and the pool, and says so.
pub fn add_cluster(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    pool: &runners::ClusterPool,
    pasted: Option<&str>,
    desktop: &Pinned,
    within: std::time::Duration,
) -> Result<runners::ClusterKept, Refused> {
    let _adding = adding(config_root, pool.name());
    let taken_from = pool.kubectl(kubectl);
    let pin = pool.pin()?;
    // Before the cluster is reached (#11088): these only read the kubeconfig.
    let context = taken_from
        .context_kept()
        .map_err(|why| Refused::Other(why.to_string()))?;
    // Each plugin by the path it is found at now, so no later run looks it up on `PATH`.
    let context = crate::clusterpool::plugins_pinned(&context, &taken_from)
        .map_err(|why| Refused::Other(why.to_string()))?;
    let held = programs_run(
        &taken_from,
        &context,
        crate::profiles::home()
            .map(|home| crate::sandbox::real(&home))
            .as_deref(),
    )?;
    let said_yes = said_yes_to(
        config_root,
        &taken_from,
        (pool.kubeconfig(), pool.context()),
        &context,
        &runners::kubeconfig_kept_at(config_root, pool.name()),
    )?;
    // One read of the Pool, so the pin checked and the opt-in recorded are of one version of it.
    let seen = taken_from
        .pool(pool.pool())
        .map_err(|why| Refused::Other(why.to_string()))?;
    let named = crate::clusterpool::PoolPin::first(pool.pool(), &seen)
        .map_err(|why| Refused::Other(why.to_string()))?;
    if named != pin {
        return Err(Refused::Other(format!(
            "the cluster's pool {} names another cluster operator key, or another cluster, than \
             the one you checked, so nothing was added; check the key again",
            pool.pool()
        )));
    }
    let confirmed = crate::poolsetup::confirm_key(config_root, pool.context(), &named, pasted)?;
    let pool = &pool.clone().confirmed_by(confirmed);
    // Recorded pointing at its own copy, which is kept only once its name is the pool's.
    let pool = &pool
        .kept_at(&runners::kubeconfig_kept_at(config_root, pool.name()))
        .holding(held)?
        .minting_in_cluster(seen.mints_in_cluster)
        .under_team(seen.team_limits.as_ref());
    runners::record_cluster_pool_locked(config_root, pool, &runners::lock(config_root))?;
    if let Err(why) = runners::keep_kubeconfig(config_root, pool.name(), &context) {
        return Err(forgotten_cluster(config_root, pool.name(), why));
    }
    SaidYes::carry(said_yes.as_ref(), config_root);
    let kubectl = pool.kubectl(kubectl);
    let name = claim_name(&desktop.device, pool.name());
    let label = crate::clusterpool::desktop_label(&desktop.device);
    let paired = crate::clusterpool::claim_and_pair(
        &kubectl,
        &pin,
        &crate::clusterpool::ClaimTo {
            pool: pool.pool(),
            namespace: pool.namespace(),
            name: &name,
            desktop: &label,
            keeping: crate::clusterpool::Keeping::Kept,
        },
        desktop,
        within,
        ASKED_EVERY,
    )
    .map_err(|why| match why {
        crate::clusterpool::Refused::WaitRanOut(said) => Refused::WaitRanOut(said),
        other => Refused::Other(other.to_string()),
    });
    let kept = paired.and_then(|paired| {
        let kept = runners::ClusterKept {
            of: None,
            name: pool.name().to_owned(),
            claimed: paired.claimed,
            pod: paired.vouched.pod,
            pinned: paired.pinned,
            paired: runners::now(),
            chat: None,
        };
        let locked = runners::lock(config_root);
        match runners::keep_cluster_runner_locked(config_root, &kept, desktop, &locked) {
            Ok(()) => Ok(kept),
            Err(why) => Err(match kubectl.delete_claim(pool.namespace(), &name) {
                Ok(()) => why,
                Err(left) => Refused::Other(format!(
                    "{why}; and the claim could not be deleted ({left}): delete the claim \
                     {name} in namespace {} with kubectl",
                    pool.namespace()
                )),
            }),
        }
    });
    kept.map_err(|why| forgotten_cluster(config_root, pool.name(), why))
}

/// **The cluster pool `name` signs in to its cluster with `context` of `kubeconfig` from now on**
/// (#10265), through `kubectl`: a kubeconfig that changed, or a context renamed in it, without the
/// pool being added again.
///
/// **It has to reach the pool's own Pool, in the cluster and under the operator key the pool
/// pins** ([`crate::clusterpool::PoolPin::followed`]), so its runner, its claim and its pin stay as
/// they are. What refuses it changes nothing. The pool keeps its own copy of the context and holds
/// the programs its kubectl runs, as when it was added ([`add_cluster`]).
pub fn reach_cluster_by(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    kubeconfig: &Path,
    context: &str,
) -> Result<(), Refused> {
    let said = |why: crate::clusterpool::Refused| Refused::Other(why.to_string());
    let pool = runners::cluster_pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| {
            Refused::Other(format!("no cluster pool named {name} is on this machine"))
        })?;
    let taken_from = kubectl.clone().pointed_at(kubeconfig, context);
    // Before the cluster is reached (#11088): these only read the kubeconfig.
    let kept = taken_from.context_kept().map_err(said)?;
    let kept = crate::clusterpool::plugins_pinned(&kept, &taken_from).map_err(said)?;
    let holds = programs_run(
        &taken_from,
        &kept,
        crate::profiles::home()
            .map(|home| crate::sandbox::real(&home))
            .as_deref(),
    )?;
    let said_yes = said_yes_to(
        config_root,
        &taken_from,
        (kubeconfig, context),
        &kept,
        &runners::kubeconfig_kept_at(config_root, name),
    )?;
    let seen = taken_from.pool(pool.pool()).map_err(said)?;
    pool.pin()?.followed(&seen, runners::now()).map_err(said)?;
    runners::reach_cluster_at(config_root, &pool, context, &kept, holds)?;
    SaidYes::carry(said_yes.as_ref(), config_root);
    Ok(())
}

/// `why`, once the cluster pool `name`'s record and its copy of the context are forgotten. The
/// copy goes even where the record could not.
fn forgotten_cluster(config_root: &Path, name: &str, why: Refused) -> Refused {
    let record = runners::forget_pool_locked(config_root, name, &runners::lock(config_root));
    let copy = runners::forget_kubeconfig(config_root, name);
    match record.and(copy) {
        Ok(()) => why,
        Err(left) => Refused::Other(format!(
            "{why}; and the pool could not be forgotten ({left})"
        )),
    }
}

/// **The check before every link to the cluster pool `name`'s runner** (#3292, #3305), at
/// `now`, through `kubectl` (found on this machine), with the pool and its runner as this machine
/// keeps them now: the pool's pin follows a roll its pinned key vouches for and, moved, is kept
/// in `runners.json` before anything else ([`runners::keep_cluster_pin`]), so the next check
/// starts from it; then the operator must still vouch for the runner
/// ([`crate::clusterpool::before_link`]).
///
/// Right after a move, a Claim not yet signed by the new key refuses this link as
/// [`crate::clusterpool::Refused::NotVouched`], which only refuses it: the next try links once
/// the operator has signed it again, and nothing is unpaired.
pub fn before_cluster_link(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    now: u64,
) -> Result<(), crate::clusterpool::Refused> {
    use crate::clusterpool::Refused as Not;
    let (pool, kept) = runners::cluster_runner_for(config_root, name)
        .map_err(|why| Not::Other(why.to_string()))?
        .ok_or_else(|| Not::Other(format!("no cluster pool named {name} is on this machine")))?;
    let was = pool.pin().map_err(|why| Not::Other(why.to_string()))?;
    let mut pin = was.clone();
    let checked = crate::clusterpool::before_link(
        &pool.kubectl(kubectl),
        &mut pin,
        pool.pool(),
        &kept.claimed,
        &kept.pod,
        &kept.pinned,
        now,
    );
    if pin != was
        && let Err(why) = runners::keep_cluster_pin(config_root, pool.name(), &pin)
    {
        tracing::warn!("purlis: pool {name}'s cluster operator key moved, and was not kept: {why}");
    }
    checked
}

/// **How a cluster pool's pin stands against what its Pool names now** (#4495), as Pool setup
/// shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PinNow {
    /// The Pool names the pinned key, or one the pinned key vouches for its next.
    Holds,
    /// The Pool names `named`, a key the pinned one never vouched for: every link to its runner
    /// is refused until the person checks that key and pins it again ([`pin_again`]).
    Changed { named: String },
    /// The Pool says it is in another cluster than the one pinned: no key of it is pinned again.
    OtherCluster,
    /// The Pool couldn't be read, or names no key, and why: nothing is said of its key.
    Unread(String),
}

/// **[`PinNow`] for the cluster pool `name`** at `now`, read through its own copy of its context.
/// The pin stays as it is: a roll the pinned key vouches for is followed where a link checks it
/// ([`before_cluster_link`]), never here. Where the key changed, one made here before it no longer
/// counts ([`crate::poolsetup::keysmade::another_key`]), so a pool removed and added again asks
/// for the paste too.
pub fn pin_now(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    now: u64,
) -> PinNow {
    let unread = |why: String| PinNow::Unread(crate::shown::short(&why));
    let pool = match runners::cluster_pools(config_root) {
        Ok(pools) => match pools.into_iter().find(|pool| pool.name() == name) {
            Some(pool) => pool,
            None => return unread(format!("no cluster pool named {name} is on this machine")),
        },
        Err(why) => return unread(why.to_string()),
    };
    let pinned = match pool.pin() {
        Ok(pinned) => pinned,
        Err(why) => return unread(why.to_string()),
    };
    let seen = match pool.kubectl(kubectl).pool(pool.pool()) {
        Ok(seen) => seen,
        Err(why) => return unread(why.to_string()),
    };
    if seen.cluster.as_deref() != Some(pinned.cluster.as_str()) {
        return PinNow::OtherCluster;
    }
    match pinned.followed(&seen, now) {
        Ok(_) => PinNow::Holds,
        Err(why) => {
            let Some(key) = seen
                .signing_key
                .and_then(|named| crate::clusterpool::OperatorKey::from_spelled(&named).ok())
            else {
                return unread(why.to_string());
            };
            let named = key.spelled();
            let now = crate::clusterpool::PoolPin {
                key,
                cluster: pinned.cluster,
            };
            let locked = runners::lock(config_root);
            if let Err(why) = crate::poolsetup::keysmade::another_key(config_root, &now, &locked) {
                tracing::warn!("purlis: {why}");
            }
            PinNow::Changed { named }
        }
    }
}

/// **Pins the cluster pool `name`'s key again** (#4495, F on #4469): the key its Pool names now,
/// and only where it is `pasted`, the key the person confirmed with their cluster's admin, and the
/// Pool is still in the cluster pinned. Anything else leaves the pin as it was. Its runner is
/// still the one paired: the next link checks the operator's word for it with the new key.
pub fn pin_again(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    pasted: &str,
) -> Result<(), Refused> {
    let pool = runners::cluster_pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| {
            Refused::Other(format!("no cluster pool named {name} is on this machine"))
        })?;
    let confirmed = crate::clusterpool::OperatorKey::from_pasted(pasted)
        .map_err(|why| Refused::Other(why.to_string()))?;
    let was = pool.pin()?;
    let seen = pool
        .kubectl(kubectl)
        .pool(pool.pool())
        .map_err(|why| Refused::Other(why.to_string()))?;
    let named = crate::clusterpool::PoolPin::first(pool.pool(), &seen)
        .map_err(|why| Refused::Other(why.to_string()))?;
    if named.cluster != was.cluster {
        return Err(Refused::Other(format!(
            "the cluster's pool {} says it is in another cluster than the one pinned when the pool \
             was added, so nothing was pinned; remove the pool and add it again",
            pool.pool()
        )));
    }
    if named.key != confirmed {
        return Err(Refused::Other(format!(
            "the key you pasted isn't the one the cluster's pool {} names, so nothing was pinned; \
             stop here and check with your cluster's admin: you may be reaching another cluster",
            pool.pool()
        )));
    }
    runners::keep_cluster_pin_confirmed(
        config_root,
        name,
        &named,
        crate::clusterpool::Confirmed::Pasted,
    )
}

/// **What each cluster pool's kept runner is told of its deletion** (#3981): each pool's name and
/// its operator's words, where its Claim has been given notice. A cluster that does not answer
/// says nothing here: this only tells, and each kubectl run is held to a time.
pub fn cluster_deletion_notices(config_root: &Path) -> Vec<(String, String)> {
    let Ok(kubectl) = kubectl_here(config_root) else {
        return Vec::new();
    };
    let kubectl = kubectl.within(VOUCHED_NOW_WITHIN);
    runners::cluster_pools(config_root)
        .unwrap_or_default()
        .into_iter()
        .filter_map(|pool| {
            let name = pool.name().to_owned();
            let (pool, kept) = runners::cluster_runner_for(config_root, &name).ok()??;
            let said = pool
                .kubectl(&kubectl)
                .deletion_notice(&kept.claimed.namespace, &kept.claimed.name)
                .ok()??;
            Some((name, said))
        })
        .collect()
}

/// **Asks for the cluster pool `name`'s idle runner to run again** (#3980), as a chat starts there. No
/// check, view, redial or kill switch asks this: they never wake a runner (ADR 0089, amended
/// 2026-10-27, item 5). A word that cannot be written refuses nothing: the check every
/// link makes says why the runner is not there.
///
/// **Answers how long the start waits for it** (#4403), where its Claim says it is on its way back:
/// the pool's own wait for a runner to be vouched for, which the person can raise.
pub fn run_cluster_runner_again(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
) -> Option<std::time::Duration> {
    let (pool, kept) = runners::cluster_runner_for(config_root, name).ok()??;
    match pool
        .kubectl(kubectl)
        .run_again_if_idle(&kept.claimed.namespace, &kept.claimed.name)
    {
        Ok(true) => Some(pool.vouch_wait()),
        Ok(false) => None,
        Err(why) => {
            tracing::warn!(
                "purlis: pool {name}'s idle runner could not be asked to run again: {why}"
            );
            None
        }
    }
}

/// **The person wakes the cluster pool `name`'s sleeping runner**, on Pool setup's own button: the
/// word a chat's start there writes ([`run_cluster_runner_again`]), with why it could not be
/// written said rather than logged. A runner awake is left as it is.
pub fn wake_cluster_runner(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
) -> Result<(), Refused> {
    let (pool, kept) = runners::cluster_runner_for(config_root, name)?.ok_or_else(|| {
        Refused::Other(format!("no cluster pool named {name} is on this machine"))
    })?;
    pool.kubectl(kubectl)
        .run_again_if_idle(&kept.claimed.namespace, &kept.claimed.name)
        .map(drop)
        .map_err(|why| Refused::Other(why.to_string()))
}

/// [`before_cluster_link`], for a link built for the runner `reached` names
/// ([`runners::ClusterKept::reached`]): refused unless that is the runner kept under `name` now.
pub fn before_cluster_link_to(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    reached: &str,
    now: u64,
) -> Result<(), crate::clusterpool::Refused> {
    use crate::clusterpool::Refused as Not;
    let kept = runners::cluster_runner_for(config_root, name)
        .map_err(|why| Not::Other(why.to_string()))?
        .ok_or_else(|| Not::Other(format!("no cluster pool named {name} is on this machine")))?
        .1;
    if kept.reached() != reached {
        return Err(Not::Other(format!(
            "this link was made for a runner pool {name} no longer keeps"
        )));
    }
    before_cluster_link(config_root, kubectl, name, now)?;
    tells_the_mint_port_again(config_root, kubectl, name);
    Ok(())
}

/// What settled each runner at a link since this desktop started (#4330): settled, a runner is told
/// again only once its address or this desktop's pin moves.
static TOLD_AT_A_LINK: std::sync::Mutex<std::collections::BTreeSet<String>> =
    std::sync::Mutex::new(std::collections::BTreeSet::new());

/// What tells the window a pool's Notice of minting without asking moved (#4442).
static TOLD_OF_MINTING: std::sync::OnceLock<Box<dyn Fn() + Send + Sync>> =
    std::sync::OnceLock::new();

/// Tells the window with `tell` each time a pool's link finds it began minting without asking, or
/// went back to asking (#4442). What is due is kept in `runners.json`, so a window opened later reads it there.
pub fn telling_of_minting(tell: Box<dyn Fn() + Send + Sync>) {
    let _ = TOLD_OF_MINTING.set(tell);
}

/// **Tells the runner of the cluster pool `name` of its mint port, off the link's way** (#4330): a
/// runner that went unbuilt for it at pairing comes to use the port. Nothing waits on it, and what
/// fails is tried at the next link: until then the runner asks this desktop, with the person's Ask.
fn tells_the_mint_port_again(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
) {
    let (config_root, kubectl, name) =
        (config_root.to_path_buf(), kubectl.clone(), name.to_owned());
    let spawned = std::thread::Builder::new()
        .name("purlis-mint-port-told".to_owned())
        .spawn(move || {
            if let Err(why) = told_at_a_link(&config_root, &kubectl, &name) {
                tracing::info!("purlis: pool {name}'s runner was not told of its mint port: {why}");
            }
        });
    if let Err(why) = spawned {
        tracing::info!("purlis: a pool's runner was not told of its mint port: {why}");
    }
}

/// [`tells_the_mint_port_again`], at its own pace.
fn told_at_a_link(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
) -> Result<(), String> {
    let Some((pool, kept)) =
        runners::cluster_runner_for(config_root, name).map_err(|why| why.to_string())?
    else {
        return Ok(());
    };
    let reached = pool.kubectl(&kubectl.clone().within(VOUCHED_NOW_WITHIN));
    let seen = reached.pool(pool.pool()).map_err(|why| why.to_string())?;
    runners::keep_cluster_team_limits(config_root, pool.name(), seen.team_limits.as_ref())
        .map_err(|why| why.to_string())?;
    let moved = runners::keep_cluster_minting(config_root, pool.name(), seen.mints_in_cluster)
        .map_err(|why| why.to_string())?;
    if moved && let Some(tell) = TOLD_OF_MINTING.get() {
        tell();
    }
    let pin = pool.pin().map_err(|why| why.to_string())?;
    let Some(told) = crate::clusterpool::to_tell_at_a_link(&seen, &reached, &pin, &kept.claimed)
        .map_err(|why| why.to_string())?
    else {
        return Ok(());
    };
    let line = format!(
        "{name}\n{}\n{}\n{:?}",
        kept.reached(),
        told.address,
        told.keys
    );
    let told_already = |lines: &std::collections::BTreeSet<String>| lines.contains(&line);
    if told_already(&TOLD_AT_A_LINK.lock().unwrap_or_else(|e| e.into_inner())) {
        return Ok(());
    }
    let settled = crate::clusterpool::tell_again(
        &reached,
        &crate::clusterpool::runner_namespace(&kept.claimed.requester),
        &kept.pod,
        &told,
    )
    .map_err(|why| why.to_string())?;
    if settled {
        TOLD_AT_A_LINK
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .insert(line);
    }
    Ok(())
}

/// How long a chat's start on a pool waits for its repos to reach the Claim (#4331).
pub const REPOS_WAITED_FOR: std::time::Duration = std::time::Duration::from_secs(5);

/// **Runs `work` on a thread of its own, waiting for it at most `within`** (#4331): true where it
/// finished. Past that it goes on by itself. A thread that could not start says why.
pub fn waited_at_most(
    within: std::time::Duration,
    work: impl FnOnce() + Send + 'static,
) -> Result<bool, String> {
    let (finished, waited) = std::sync::mpsc::channel::<()>();
    std::thread::Builder::new()
        .name("purlis-claim-repos".to_owned())
        .spawn(move || {
            work();
            let _ = finished.send(());
        })
        .map_err(|why| why.to_string())?;
    Ok(waited.recv_timeout(within).is_ok())
}

/// **Puts a workspace's repos on the Claim of the cluster pool `name`'s runner** (#4207), as a chat
/// is sent there. Only for a pool that opted in, which says so as it is added; the cluster's policy
/// and the operator decide from the Claim and the Pool as they are now.
pub fn add_repos_to_claim(
    config_root: &Path,
    name: &str,
    repos: impl FnOnce() -> Vec<String>,
) -> Result<(), String> {
    let Some((pool, kept)) =
        runners::cluster_runner_for(config_root, name).map_err(|why| why.to_string())?
    else {
        return Ok(());
    };
    if !pool.mints_in_cluster() {
        return Ok(());
    }
    let repos = repos();
    if repos.is_empty() {
        return Ok(());
    }
    let kubectl = kubectl_here(config_root)?.within(VOUCHED_NOW_WITHIN);
    pool.kubectl(&kubectl)
        .add_claim_repos(&kept.claimed.namespace, &kept.claimed.name, &repos)
        .map_err(|why| why.to_string())
}

/// How long each kubectl run of the check before a value is sent waits (#4071).
pub const VOUCHED_NOW_WITHIN: std::time::Duration = std::time::Duration::from_secs(10);

/// How long all the runs of one such check wait together: a login waited for is checked up to
/// three times, and is answered within [`crate::hookwire::relay::A_WAITED_LOGIN_IS_ANSWERED_WITHIN`].
pub const ALL_VOUCHED_NOW_WITHIN: std::time::Duration = std::time::Duration::from_secs(18);

/// **This machine's `kubectl`, by its absolute path** (#3292,
/// [`crate::clusterpool::Kubectl::on_this_machine`]): where its installers put it, else an
/// absolute folder of the process's `PATH`; its caches kept in a folder of purlis's under
/// `config_root` ([`runners::kubectl_cache`]).
pub fn kubectl_here(config_root: &Path) -> Result<crate::clusterpool::Kubectl, String> {
    let path = crate::envvar::var("PATH");
    let home = crate::envvar::var_os("HOME").map(std::path::PathBuf::from);
    let cache = runners::kubectl_cache(config_root).map_err(|why| why.to_string())?;
    crate::clusterpool::Kubectl::on_this_machine(path.as_deref(), home.as_deref())
        .map(|kubectl| kubectl.with_cache_dir(cache))
        .map_err(|why| why.to_string())
}

/// **[`before_cluster_link`], now, on this machine's `kubectl`, held to a time** (#4071): what a
/// cluster runner must pass, at the gate and again after Allow, before a value or a token goes
/// to it. A kubectl that is missing, or a cluster that does not answer within
/// [`VOUCHED_NOW_WITHIN`], is a refusal. Answers the uid of the runner's pod
/// ([`vouched_now_with`]).
pub fn vouched_now(config_root: &Path, name: &str) -> Result<String, crate::clusterpool::Refused> {
    let kubectl = kubectl_here(config_root)
        .map_err(crate::clusterpool::Refused::Other)?
        .within(VOUCHED_NOW_WITHIN)
        .all_within(ALL_VOUCHED_NOW_WITHIN);
    vouched_now_with(config_root, &kubectl, name, runners::now())
}

/// [`vouched_now`], at `now`, through `kubectl`: [`before_cluster_link`], then what the cluster
/// says of the runner beside the statement, for a value alone: a claim or pool stopped, or an
/// operator no longer saying it vouches, is refused ([`crate::clusterpool::Kubectl::serving`]).
/// Answers the uid of the runner's pod, which binds what the person allowed to that pod.
pub fn vouched_now_with(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    now: u64,
) -> Result<String, crate::clusterpool::Refused> {
    use crate::clusterpool::Refused as Not;
    before_cluster_link(config_root, kubectl, name, now)?;
    let (pool, kept) = runners::cluster_runner_for(config_root, name)
        .map_err(|why| Not::Other(why.to_string()))?
        .ok_or_else(|| Not::Other(format!("no cluster pool named {name} is on this machine")))?;
    let kubectl = pool.kubectl(kubectl);
    kubectl.serving(&kept.claimed.namespace, &kept.claimed.name, pool.pool())?;
    kubectl.pod_uid(
        &crate::clusterpool::runner_namespace(&kept.claimed.requester),
        &kept.pod,
    )
}

/// **Whether the cluster pool `name`, kept as `cluster` with its runner `kept`, is shown to be
/// the person's own now** (#3819, #4164), for a profile to reach its runner or sign in there: the
/// gate a vault value or a token passes ([`crate::poollogins::Bound::of_a_cluster_pool`], #4071),
/// the person's mark, no chat run there without the sandbox, and its operator vouching for its
/// claim now, read again after. Answers the runner it judged, the only one anything then reaches
/// ([`cluster_runner_still_yours`]). Its cluster is asked only for a marked pool. The gate's own
/// reason goes to the log, so no word of the cluster's reaches the person.
pub fn cluster_runner_yours(
    config_root: &Path,
    name: &str,
    cluster: &runners::ClusterPool,
    kept: &runners::ClusterKept,
    vouch: &dyn Fn(&Path, &str) -> Result<String, crate::clusterpool::Refused>,
) -> Result<runners::ClusterKept, String> {
    if !cluster.owned() {
        return Err(format!(
            "pool {name} is not marked as your own, so purlis keeps no profile of yours on its \
             runner and signs none in there. Only you can mark it: turn on This is my own on its \
             row"
        ));
    }
    match crate::poollogins::Bound::of_a_cluster_pool(
        config_root,
        name,
        Some(&kept.reached()),
        vouch,
    ) {
        Ok(Some(_)) => Ok(kept.clone()),
        Ok(None) => Err(format!("no cluster pool named {name} is on this machine")),
        Err(why) => {
            tracing::info!("purlis: pool {name}'s runner keeps no profile now: {why}");
            Err(format!(
                "purlis could not confirm pool {name}'s runner as yours just now, so it kept no \
                 profile there and signed none in. Try again; if it stays so, look at the pool's \
                 row"
            ))
        }
    }
}

/// **The cluster pool `name` and its runner, still as the gate judged them** (#3819, #4164), read
/// again right before a link, a sign-in or a pasted code reaches it: the same runner `judged`,
/// still marked, and no chat run there without the sandbox since. The cluster is not asked again
/// here: a link's own check vouches for it before every connection, and a sign-in's before it
/// runs.
pub fn cluster_runner_still_yours(
    config_root: &Path,
    name: &str,
    judged: &runners::ClusterKept,
) -> Result<(runners::ClusterPool, runners::ClusterKept), String> {
    let changed = || {
        format!(
            "pool {name} or its runner changed since purlis confirmed it as yours, so nothing \
             of your profiles went there. Try again"
        )
    };
    let (cluster, kept) = runners::cluster_runner_for(config_root, name)
        .map_err(|why| why.to_string())?
        .ok_or_else(changed)?;
    if kept != *judged || !cluster.owned() {
        return Err(changed());
    }
    if crate::runnertaint::pool_ran_unsandboxed(config_root, cluster.name()) {
        return Err(crate::runnertaint::sent_nothing_on(config_root, name));
    }
    Ok((cluster, kept))
}

/// **Whether the cluster pool `name`'s runner says `profile` is signed in** (#4164), by its own
/// `purlis profile sign-in --check` in the vouched pod ([`cluster_sign_in`]), for a sign-in with
/// no link to the runner to ask over. `None` where it keeps no profile of that name; refused
/// where the check every link makes fails, or the runner could not say.
pub fn cluster_standing(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    judged: &runners::ClusterKept,
    profile: &str,
) -> Result<Option<crate::profilestore::sign_in::Standing>, String> {
    let login = cluster_sign_in(
        config_root,
        kubectl,
        name,
        judged,
        profile,
        None,
        crate::dockerpool::Typed::Driven,
    )?;
    crate::dockerpool::standing_by_login(&login, profile)
}

/// **The runner's own sign-in of its profile `profile` on the cluster pool `name`'s runner**
/// (#3819), to `provider`'s plan where one is named, by `typed`: through `kubectl` pointed at
/// the pool's context, into the pod its pairing named, in its requester's runner namespace, as
/// every link to it is ([`Kubectl::connect_args`]), checked first as every link is
/// ([`before_cluster_link`]), and only to `judged`, the runner the caller's gate judged.
/// Refused, with nothing to run, where either fails.
pub fn cluster_sign_in(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    judged: &runners::ClusterKept,
    profile: &str,
    provider: Option<&str>,
    typed: crate::dockerpool::Typed,
) -> Result<crate::profilestore::sign_in::Login, String> {
    let (kubectl, namespace, pod) = checked_runner(config_root, kubectl, name, judged)?;
    // Right before the exec, the uid of the pod it reaches by name; read again once it reached
    // it, before anything it prints is said or anything is passed to it.
    let uid = kubectl
        .pod_uid(&namespace, &pod)
        .map_err(|why| why.to_string())?;
    let pin = {
        let (kubectl, namespace, pod) = (kubectl.clone(), namespace.clone(), pod.clone());
        crate::profilestore::sign_in::Pin::new(move || match kubectl.pod_uid(&namespace, &pod) {
            Ok(now) if now == uid => Ok(()),
            Ok(_) | Err(crate::clusterpool::Refused::NotVouched(_)) => {
                Err(pod_changed(shown_pod(&namespace, &pod)))
            }
            Err(why) => Err(format!(
                "purlis could not read the runner's pod again as the sign-in reached it, so it \
                 was stopped: {why}. Try again"
            )),
        })
    };
    let (env, cleared) = kubectl.environment();
    let text = |value: std::ffi::OsString| {
        value
            .into_string()
            .map_err(|_| "kubectl's settings are not text purlis can pass on".to_owned())
    };
    Ok(crate::profilestore::sign_in::Login {
        program: text(kubectl.program().as_os_str().to_owned())?,
        args: kubectl.sign_in_args(&namespace, &pod, typed, profile, provider),
        env: env
            .into_iter()
            .map(|(name, value)| Ok((text(name)?, text(value)?)))
            .collect::<Result<_, String>>()?,
        cleared: cleared.into_iter().map(text).collect::<Result<_, _>>()?,
        pin: Some(pin),
    })
}

/// **What a cluster sign-in that reached another pod than the one judged says**: the pod
/// of its runner's name was made again between the two reads of it, so whatever ran there is
/// not the runner purlis confirmed as yours, and nothing of the sign-in counts.
pub fn pod_changed(pod: String) -> String {
    format!(
        "the runner's pod {pod} was made again as the sign-in reached it, so purlis stopped it \
         and nothing of it counts. Try again"
    )
}

/// How a runner's pod is named to the person: `<namespace>/<pod>`.
fn shown_pod(namespace: &str, pod: &str) -> String {
    crate::shown::short(&format!("{namespace}/{pod}"))
}

/// The cluster pool `name`'s kubectl, pointed at its context, and its runner's namespace and pod,
/// once the check every link makes has passed ([`before_cluster_link`]), and only where the
/// runner it keeps now is `judged` (#3819): nothing is built from a runner kept since.
fn checked_runner(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    judged: &runners::ClusterKept,
) -> Result<(crate::clusterpool::Kubectl, String, String), String> {
    before_cluster_link(config_root, kubectl, name, runners::now())
        .map_err(|why| why.to_string())?;
    let (pool, kept) = runners::cluster_runner_for(config_root, name)
        .map_err(|why| why.to_string())?
        .ok_or_else(|| format!("no cluster pool named {name} is on this machine"))?;
    if kept != *judged {
        return Err(format!(
            "pool {name}'s runner changed since purlis confirmed it as yours, so nothing ran there"
        ));
    }
    Ok((
        pool.kubectl(kubectl),
        crate::clusterpool::runner_namespace(&kept.claimed.requester),
        kept.pod,
    ))
}

/// **The version the cluster pool `name`'s runner's `purlis` says it is** (#3819), asked over
/// `kubectl exec` after the link's check, held to [`VOUCHED_NOW_WITHIN`]: a driven sign-in
/// runs only on a runner of this desktop's purlis (#4043).
pub fn cluster_runner_version(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    judged: &runners::ClusterKept,
) -> Result<String, String> {
    let (kubectl, namespace, pod) = checked_runner(config_root, kubectl, name, judged)?;
    let args = kubectl.purlis_args(&namespace, &pod, &["--version"]);
    let said = kubectl
        .within(VOUCHED_NOW_WITHIN)
        .run(&args, None, crate::runnerlink::MOST_LINE)
        .map_err(|why| why.to_string())?;
    crate::dockerpool::version_in(&said)
        .map(str::to_owned)
        .ok_or_else(|| format!("pool {name}'s runner did not say its version as purlis does"))
}

/// **Runs the cluster pool `name`'s runner's own sign-out of its profile `profile`** (#3819),
/// over `kubectl exec` after the link's check, given the time a Docker runner's sign-out has.
pub fn cluster_sign_out(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
    judged: &runners::ClusterKept,
    profile: &str,
) -> Result<(), String> {
    let (kubectl, namespace, pod) = checked_runner(config_root, kubectl, name, judged)?;
    let args = kubectl.purlis_args(&namespace, &pod, &["profile", "sign-out", profile]);
    kubectl
        .within(crate::dockerpool::SIGN_OUT_WITHIN)
        .run(&args, None, 64 * 1024)
        .map(drop)
        .map_err(|why| why.to_string())
}

/// **Whether the cluster pool `name`'s runner keeps its home past its pod** (#3819, spec #4023
/// Q6): its claim, as the cluster holds it now, is a kept one, so a sign-in there outlives the
/// pod; a fresh one's lasts only for that claim. Asked on this machine's `kubectl`, held to
/// [`VOUCHED_NOW_WITHIN`].
pub fn claim_keeps_its_home(config_root: &Path, name: &str) -> Result<bool, String> {
    let kubectl = kubectl_here(config_root)?.within(VOUCHED_NOW_WITHIN);
    claim_keeps_its_home_with(config_root, &kubectl, name)
}

/// [`claim_keeps_its_home`], on `kubectl`: only the claim this desktop kept, by its uid, is read.
/// Refused, in words, where the cluster cannot say.
pub fn claim_keeps_its_home_with(
    config_root: &Path,
    kubectl: &crate::clusterpool::Kubectl,
    name: &str,
) -> Result<bool, String> {
    let (pool, kept) = runners::cluster_runner_for(config_root, name)
        .map_err(|why| why.to_string())?
        .ok_or_else(|| format!("no cluster pool named {name} is on this machine"))?;
    let seen = pool
        .kubectl(kubectl)
        .claim_seen(&kept.claimed.namespace, &kept.claimed.name)
        .map_err(|why| why.to_string())?
        .filter(|seen| seen.uid == kept.claimed.uid)
        .ok_or_else(|| {
            format!("pool {name}'s cluster no longer holds the claim this desktop made")
        })?;
    Ok(seen.kept)
}

/// What a cluster runner's removal is handed to take this desktop out of its peers over its
/// link, where that link is up.
pub type UnpairCluster<'a> =
    dyn Fn(&runners::ClusterPool, &runners::ClusterKept) -> Result<(), String> + 'a;

/// **Removes the cluster pool `name`** (#3292), on the desktop whose device id is `device`:
///
/// 1. refused at once while an add of it is still under way, which may wait an hour for its
///    runner; then this desktop out of its runner's peers with `unpair`, where given, before the
///    store is locked, since a link's own check may keep the pool's pin;
/// 2. its claim deleted through `kubectl` (none where this machine has none), and with it its
///    runner, only where the claim is the one this desktop keeps (its uid) or, where no runner
///    was kept, one marked as this desktop's and asked for by who this kubeconfig is;
/// 3. the pool, its runner, its copy of the context, and every workspace's choice of it, all
///    forgotten here whatever the cluster answered, so a pool never stays stuck.
///
/// What may be left in the cluster is answered in one sentence, with how to delete it; nothing
/// where nothing is.
pub fn remove_cluster(
    config_root: &Path,
    kubectl: Option<&crate::clusterpool::Kubectl>,
    name: &str,
    device: Option<&str>,
    unpair: Option<&UnpairCluster<'_>>,
) -> Result<Option<String>, Refused> {
    runners::usable_pool_name(name).map_err(Refused::Other)?;
    let _adding = crate::machine::Lock::named_within(
        config_root,
        &adding_lock(name),
        std::time::Duration::ZERO,
    )
    .ok_or_else(|| {
        Refused::Other(format!(
            "pool {name} is still being added or removed on this machine, so nothing was \
             changed; try again once that has finished"
        ))
    })?;
    let pool = runners::cluster_pools(config_root)?
        .into_iter()
        .find(|pool| pool.name() == name)
        .ok_or_else(|| Refused::Other(format!("no pool named {name} is on this machine")))?;
    let kept = runners::cluster_runners(config_root)?
        .into_iter()
        .find(|kept| kept.name == name);
    if let (Some(kept), Some(unpair)) = (&kept, unpair)
        && let Err(why) = unpair(&pool, kept)
    {
        // Its peers go with its claim's volume, so a runner that does not answer is no reason
        // to stop.
        tracing::info!("purlis: pool {name}'s runner was not unpaired: {why}");
    }
    let mut left = claim_released(&pool, kept.as_ref(), kubectl, device);
    // Each chat's own runner of the pool goes with it (#3709): those chats' links end with it.
    for fresh in runners::fresh_runners(config_root)?
        .iter()
        .filter(|fresh| fresh.name == name)
    {
        let (namespace, claim) = (&fresh.claimed.namespace, &fresh.claimed.name);
        // Only one its cluster says is gone: no removal deletes what may hold a task's commits.
        let lost = fresh.chat.as_deref().is_some_and(|chat| {
            kubectl.is_some_and(|kubectl| {
                matches!(fresh_runner_lost(config_root, kubectl, chat), Ok(true))
            })
        });
        let deleted = lost
            && kubectl.is_some_and(|kubectl| {
                pool.kubectl(kubectl).delete_claim(namespace, claim).is_ok()
            });
        if !deleted {
            let said = format!(
                "The claim {claim} may still hold a runner and a task's work in the cluster: \
                 delete it with kubectl delete claims.runners.purlis.dev {claim} --namespace \
                 {namespace} once that work no longer matters."
            );
            left = Some(left.map_or(said.clone(), |left| format!("{left} {said}")));
        }
    }
    {
        let locked = runners::lock(config_root);
        runners::forget_fresh_runners_of_locked(config_root, name, &locked)?;
        runners::forget_cluster_runner_locked(config_root, name, &locked)?;
        runners::forget_pool_locked(config_root, name, &locked)?;
    }
    runners::forget_kubeconfig(config_root, name)?;
    drop_dispatch_grants_of(config_root, name);
    crate::machine::update(config_root, |store| {
        for recent in &mut store.recents {
            recent.forget_pool(name);
        }
    })
    .map_err(|why| {
        Refused::Other(format!(
            "pool {name} was removed, but the workspaces that ran their chats on it could not \
             be set back to this machine: {why}"
        ))
    })?;
    Ok(left)
}

/// **Releases the claim of `pool`'s runner** ([`remove_cluster`]): what may be left in the
/// cluster, in one sentence with how to delete it; `None` where nothing is.
fn claim_released(
    pool: &runners::ClusterPool,
    kept: Option<&runners::ClusterKept>,
    kubectl: Option<&crate::clusterpool::Kubectl>,
    device: Option<&str>,
) -> Option<String> {
    let (namespace, claim) = match (kept, device) {
        (Some(kept), _) => (kept.claimed.namespace.clone(), kept.claimed.name.clone()),
        (None, Some(device)) => (pool.namespace().to_owned(), claim_name(device, pool.name())),
        (None, None) => {
            return Some(format!(
                "Pool {} was removed here, but a claim of it may still hold a runner in the \
                 cluster (purlis could not read this desktop's device id, so it could not tell \
                 which claim is its own); list them with kubectl get claims.runners.purlis.dev \
                 --namespace {} and delete only the one this desktop made, which starts with the \
                 pool's name: other desktops' claims of the pool start with it too.",
                pool.name(),
                pool.namespace()
            ));
        }
    };
    let left = |why: &str| {
        Some(format!(
            "Pool {} was removed here, but its claim {claim} in namespace {namespace} may still \
             hold a runner in the cluster ({why}); delete it with kubectl delete \
             claims.runners.purlis.dev {claim} --namespace {namespace}.",
            pool.name()
        ))
    };
    let Some(kubectl) = kubectl else {
        return left("purlis found no kubectl on this machine");
    };
    if !pool.kubeconfig().is_file() {
        return left("the pool's copy of its kubeconfig's context is gone");
    }
    let kubectl = pool.kubectl(kubectl);
    let seen = match kubectl.claim_seen(&namespace, &claim) {
        Ok(None) => return None,
        Ok(Some(seen)) => seen,
        Err(why) => return left(&why.to_string()),
    };
    let ours = match (kept, device) {
        (Some(kept), _) => seen.uid == kept.claimed.uid,
        (None, Some(device)) => {
            seen.desktop.as_deref() == Some(crate::clusterpool::desktop_label(device).as_str())
                && kubectl
                    .whoami()
                    .is_ok_and(|me| seen.requester.as_deref() == Some(me.as_str()))
        }
        (None, None) => false,
    };
    if !ours {
        return left("it is not the claim this desktop made, so purlis left it");
    }
    match kubectl.delete_claim(&namespace, &claim) {
        Ok(()) => None,
        Err(why) => left(&why.to_string()),
    }
}

pub mod clearing;
#[cfg(test)]
mod tests;
