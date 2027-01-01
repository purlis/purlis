// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **After an update, a Docker pool's runner follows the desktop's version** (#2749, the
//! person's ruling of 2026-10-20).
//!
//! A while after each launch, and as often as the updater looks, the window reads its channel's
//! update manifest for **its own** version and takes the runner image it names
//! ([`purlis_core::runnerimage::of_this_version`]): signed by the updater's key over its line,
//! for this version, purlis's own image by digest. Then, on this machine:
//!
//! - **each pool of purlis's own image whose runner needs it gets a runner of that image beside
//!   its old one** ([`purlis_core::pools::follow_when_needed`], #10066): new chats start on it,
//!   and the old one drains. A runner whose image keeps this build's runner contract is kept, with
//!   the sign-ins in its home, until the person presses Update runner on its Pool page. Each
//!   follows the same kind of image ([`follows`], #9610): a pool that builds code follows the
//!   dev-lane image, and where the release names none it stays on its own, its row saying so;
//! - **each draining runner with no chat left is removed** ([`purlis_core::pools::drain`]),
//!   unpaired first over a link of its own. **Its home is read first**, by a container that mounts
//!   it read-only, and the conversations it holds are copied to the pool's runner
//!   ([`purlis_core::pools::carry_conversations`], #10753): one whose home holds a conversation
//!   that could not be carried is held for the person, and tried again at a later look. One found stopped with none left is woken, checked
//!   as a running one is and drained, its sign-ins carried and its home removed (#10093, ruled
//!   2026-12-21). One that stopped during its drain and was started again since is held
//!   ([`purlis_core::pools::DrainLook::Held`]). One woken that does not answer, or one removed
//!   outside purlis whose home holds no conversation, stays unchecked until it runs again or the
//!   person lets it go ([`NotChecked`]);
//! - **each runner image this desktop pulled that nothing uses any more is removed**
//!   ([`unused_images_removed`], #10755);
//! - **a pool of a team's own image is never moved**: its row says its runner is behind
//!   (`crate::dockerpools::docker_pool_version`).
//!
//! What fails is said in the app's log and tried again at the next look; nothing here asks the
//! person anything. A test build and a development build never look, as the updater does not.

#[cfg(unix)]
use purlis_core::dockerpool::Image;
#[cfg(unix)]
use purlis_core::pools::{Carry, DrainLook};
#[cfg(unix)]
use purlis_core::runnerimage::Kind;
#[cfg(unix)]
use tauri::Runtime;

#[cfg(unix)]
use crate::dockerpools::RunnerImageOffered;
#[cfg(unix)]
use crate::runnerlinks::{Machine, ToARunner};

/// Starts the looks, where this build looks for updates on its own.
#[cfg(unix)]
pub fn watch<R: Runtime>(app: &tauri::AppHandle<R>) {
    if !purlis_core::updates::checks_on_its_own(purlis_core::fence::FENCED, cfg!(debug_assertions))
    {
        return;
    }
    let Some(config) = purlis_core::machine::config_root() else {
        return;
    };
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(purlis_core::updates::FIRST_CHECK_AFTER).await;
        loop {
            look(&app, &config).await;
            // A runner that drains goes soon after its last chat ends, not at the next look for
            // a new version (#4248): this asks only the runner, never the network.
            let until = std::time::Instant::now() + purlis_core::updates::CHECK_EVERY;
            while std::time::Instant::now() < until {
                tokio::time::sleep(DRAINS_LOOKED_AT_EVERY).await;
                drained(&app, &config).await;
            }
        }
    });
}

/// Not on this platform: the Docker pool runs on macOS and Linux alone.
#[cfg(not(unix))]
pub fn watch<R: tauri::Runtime>(_app: &tauri::AppHandle<R>) {}

/// How often each draining runner is asked whether its last chat has ended.
#[cfg(unix)]
const DRAINS_LOOKED_AT_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Each draining runner with no chat left goes; nothing else is looked at.
#[cfg(unix)]
async fn drained<R: Runtime>(app: &tauri::AppHandle<R>, config: &std::path::Path) {
    crate::nativefollow::drained(app, config).await;
    if purlis_core::runners::draining(config).is_ok_and(|draining| draining.is_empty()) {
        return;
    }
    let looked_in = config.to_path_buf();
    let drains = crate::off_the_window_background(
        "drained_runners_removed",
        "removing runners that have drained",
        move || {
            let machine = Machine::here(&looked_in)?;
            Ok::<_, String>(follow_and_drain(
                &machine,
                None,
                &|to| crate::runnerlinks::chats_on(to),
                &|to| crate::runnerlinks::left_on(to, &machine.config),
                &crate::runnerlinks::repos_held_on,
            ))
        },
    );
    let links_end = || links_to_gone_runners_end(app, config);
    let (done, _clearing) =
        homes_cleared_after(drains, links_end, config, Stopped::Draining, Machine::here).await;
    match done {
        Ok(said) => {
            for line in said {
                tracing::warn!("purlis: {line}");
            }
        }
        Err(why) => tracing::warn!("purlis: the draining runners were not looked at: {why}"),
    }
}

/// One look: this version's two images, then each pool and each draining runner.
#[cfg(unix)]
async fn look<R: Runtime>(app: &tauri::AppHandle<R>, config: &std::path::Path) {
    // Machines without Docker first (#10269): they follow the release's own binary, not its image.
    crate::nativefollow::look(app, config).await;
    // Nothing to do on a machine that keeps no pool, but for an image its last one left (#10755),
    // and nothing is asked of the network.
    let keeps_none = purlis_core::runners::pools(config).is_ok_and(|pools| pools.is_empty())
        && purlis_core::runners::draining(config).is_ok_and(|draining| draining.is_empty());
    if keeps_none && purlis_core::pulledimages::unused_engines(config).is_ok_and(|on| on.is_empty())
    {
        return;
    }
    let named = if keeps_none {
        None
    } else {
        release_images(app).await
    };
    let looked_in = config.to_path_buf();
    let moves = crate::off_the_window_background(
        "pools_moved_to_this_version",
        "moving pools to this version",
        move || {
            let machine = Machine::here(&looked_in)?;
            // Each pool to the same kind of image (#9610), then the draining runners.
            let mut said = named
                .as_ref()
                .map(|named| follow_pools(&machine, named))
                .unwrap_or_default();
            said.extend(follow_and_drain(
                &machine,
                None,
                &|to| crate::runnerlinks::chats_on(to),
                &|to| crate::runnerlinks::left_on(to, &machine.config),
                &crate::runnerlinks::repos_held_on,
            ));
            Ok::<_, String>(said)
        },
    );
    let links_end = || links_to_gone_runners_end(app, config);
    let (done, _clearing) =
        homes_cleared_after(moves, links_end, config, Stopped::Every, Machine::here).await;
    match done {
        Ok(said) => {
            for line in said {
                tracing::warn!("purlis: {line}");
            }
        }
        Err(why) => tracing::warn!("purlis: the pools could not be moved to this version: {why}"),
    }
}

/// What the clearing of stopped runners' homes is called where it fails.
#[cfg(unix)]
const CLEARING_HOMES: &str = "clearing stopped runners' build outputs";

/// **Awaits a look's own work, ends the links it left to runners gone, and only then starts
/// clearing the stopped runners' homes** ([`stopped_homes_cleared`], #10754), which no look waits
/// for: one home may take ten minutes. At most one clearing goes at a time, so a look that finds
/// one going starts none. Answers what the work said, and the clearing it started.
#[cfg(unix)]
async fn homes_cleared_after<T>(
    work: impl Future<Output = T>,
    links_end: impl FnOnce(),
    config: &std::path::Path,
    which: Stopped,
    here: impl FnOnce(&std::path::Path) -> Result<Machine, String> + Send + 'static,
) -> (T, Option<tauri::async_runtime::JoinHandle<()>>) {
    let done = work.await;
    links_end();
    let Some(going) = Going::claimed() else {
        return (done, None);
    };
    let config = config.to_path_buf();
    let clearing = tauri::async_runtime::spawn(async move {
        let cleared =
            crate::off_the_window_background("stopped_homes_cleared", CLEARING_HOMES, move || {
                let _going = going;
                Ok(stopped_homes_cleared(&here(&config)?, which))
            })
            .await;
        match cleared {
            Ok(said) => {
                for line in said {
                    tracing::warn!("purlis: {line}");
                }
            }
            Err(why) => tracing::warn!("purlis: no stopped runner's home was cleared: {why}"),
        }
    });
    (done, Some(clearing))
}

/// The one clearing of homes that may go at a time, let go of as it is dropped.
#[cfg(unix)]
struct Going;

#[cfg(unix)]
static GOING: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[cfg(unix)]
impl Going {
    fn claimed() -> Option<Going> {
        (!GOING.swap(true, std::sync::atomic::Ordering::SeqCst)).then_some(Going)
    }
}

#[cfg(unix)]
impl Drop for Going {
    fn drop(&mut self) {
        GOING.store(false, std::sync::atomic::Ordering::SeqCst);
    }
}

/// The window's links to a runner kept no more end, so its chats say they ended (#4168).
#[cfg(unix)]
pub(crate) fn links_to_gone_runners_end<R: Runtime>(
    app: &tauri::AppHandle<R>,
    config: &std::path::Path,
) {
    if let Some(host) = tauri::Manager::try_state::<crate::sessionhost::SessionHost>(app) {
        host.connection().links_to_gone_runners_end(config);
    }
}

/// What the last look found of this version's runner image: `None` until a look answered,
/// then the image it named, or none where it named none.
#[cfg(unix)]
static NAMED: std::sync::Mutex<Option<Option<Image>>> = std::sync::Mutex::new(None);

/// [`NAMED`], of this version's dev-lane image (#9610).
#[cfg(unix)]
static NAMED_DEV_LANE: std::sync::Mutex<Option<Option<Image>>> = std::sync::Mutex::new(None);

/// What the last look found of this version's image of `kind`.
#[cfg(unix)]
fn named_of(kind: Kind) -> std::sync::MutexGuard<'static, Option<Option<Image>>> {
    let named = match kind {
        Kind::Runner => &NAMED,
        Kind::DevLane => &NAMED_DEV_LANE,
    };
    named
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **What a look found of this version's runner image** (#2880), or of its dev-lane image.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The channel's manifest is of another version than this desktop's: one behind or ahead
    /// of its channel. Nothing is said of this version's release.
    OtherVersion,
    /// This version's manifest names no such image, as a release whose image failed does.
    NoneNamed,
    /// This version's manifest names it.
    Named(Image),
}

/// **What `manifest`, the channel's update manifest as the updater read it, says of the runner
/// image of `version`** (#2880), checked with the updater key `pubkey`: none read, or one of
/// another version, says nothing of it.
#[cfg(unix)]
pub fn found_in(
    manifest: Option<&serde_json::Value>,
    pubkey: &str,
    version: &str,
) -> Result<Found, String> {
    found_in_as(Kind::Runner, manifest, pubkey, version)
}

/// [`found_in`], of the image of `kind` (#9610).
#[cfg(unix)]
pub fn found_in_as(
    kind: Kind,
    manifest: Option<&serde_json::Value>,
    pubkey: &str,
    version: &str,
) -> Result<Found, String> {
    let Some(manifest) = manifest else {
        return Ok(Found::OtherVersion);
    };
    if manifest.get("version").and_then(serde_json::Value::as_str) != Some(version) {
        return Ok(Found::OtherVersion);
    }
    Ok(
        match purlis_core::runnerimage::of_this_version_as(kind, manifest, pubkey, version)? {
            Some(image) => Found::Named(image),
            None => Found::NoneNamed,
        },
    )
}

/// **Notes whether this version's manifest named a runner image** (#2880), from a look's
/// answer: only a manifest of this very version says so. One that names none, as a release
/// whose runner image failed does, leaves the pools where they are, and the Pools group says they
/// do not move to this version. A manifest of another version, or a look that could not be made,
/// notes nothing.
#[cfg(unix)]
pub fn note_named(found: &Result<Found, String>) {
    note_named_as(Kind::Runner, found);
}

/// [`note_named`], of the image of `kind` (#9610): a release that names no dev-lane image leaves
/// each pool that builds code where it is, and its row says so.
#[cfg(unix)]
pub fn note_named_as(kind: Kind, found: &Result<Found, String>) {
    let named = match found {
        Ok(Found::Named(image)) => Some(image.clone()),
        Ok(Found::NoneNamed) => None,
        Ok(Found::OtherVersion) | Err(_) => return,
    };
    *named_of(kind) = Some(named);
}

/// **Whether this version's release named its image of `kind`**, as the last look found it:
/// `None` until a look answered (#2880, #9610).
#[cfg(unix)]
pub fn this_versions_image_named_as(kind: Kind) -> Option<bool> {
    named_of(kind).as_ref().map(Option::is_some)
}

/// **The image of `kind` the last look found named for this version** (#9610): none until one
/// did.
#[cfg(unix)]
pub fn this_versions_image_noted_as(kind: Kind) -> Option<Image> {
    named_of(kind).clone().flatten()
}

/// **What the Add a pool dialog is told of what the manifest offers** (the person's ruling of
/// 2026-10-30): this version's image, a newer version's, or none; and why, where it could not
/// be read or was refused.
#[cfg(unix)]
pub fn said(
    offered: Result<purlis_core::runnerimage::Offered, String>,
) -> Result<RunnerImageOffered, String> {
    use purlis_core::runnerimage::Offered;
    Ok(match offered? {
        Offered::Ours(image) => RunnerImageOffered::Ours {
            image: image.as_str().to_owned(),
        },
        Offered::Newer { image, version } => RunnerImageOffered::Newer {
            image: image.as_str().to_owned(),
            version,
        },
        Offered::None => RunnerImageOffered::NoneNamed,
    })
}

/// The variable that names the runner image a new pool is offered, as the `e2e` build reads it:
/// the remote Docker pool's scenario run names the image it pushed into its fixture
/// (`tests/remote-docker/up.sh`), so the one press of **Trust and create the pool** can be walked
/// in a build whose release names no image (#7780).
#[cfg(all(unix, feature = "e2e"))]
pub const SCENARIO_IMAGE_VARIABLE: &str = "PURLIS_E2E_REMOTE_POOL_IMAGE";

/// **The image the scenario run names for a new pool** (#7780): in the `e2e` build alone, the
/// one `PURLIS_E2E_REMOTE_POOL_IMAGE` names (`var` reads the environment), where it names an
/// image by digest; a value that is not one is passed over, as no image named.
/// **Every other build reads nothing**: the variable is never looked up, so a build anyone is
/// given offers only its own release's image whatever its environment holds.
#[cfg(unix)]
pub fn scenario_image(var: impl FnOnce(&str) -> Option<String>) -> Option<RunnerImageOffered> {
    #[cfg(feature = "e2e")]
    {
        var(SCENARIO_IMAGE_VARIABLE)
            .and_then(|image| Image::pinned(image.trim()).ok())
            .map(|image| RunnerImageOffered::Ours {
                image: image.as_str().to_owned(),
            })
    }
    #[cfg(not(feature = "e2e"))]
    {
        let _ = var;
        None
    }
}

/// **The runner image a new pool is offered** (the person's ruling of 2026-10-30): what the Add
/// a pool dialog's Image box shows as its default.
///
/// - The `e2e` build alone is offered the image its scenario run names, where it names one
///   ([`scenario_image`], #7780).
/// - A build that never looks for updates, a local build with no update channel, is offered
///   none, and nothing is read.
/// - The image a look found named for this version is not read again.
/// - This version's own release's manifest is read
///   ([`purlis_core::updates::Channel::release_endpoint`]), on the dev channel too (#8650), so a
///   machine with an update waiting is still offered its own version's image, and a pool made
///   in setup starts on this desktop's version. Where that release has no manifest, or it cannot
///   be read, the channel's is: of this version, its image; of a newer one, that version's, said
///   to be so, with an update of purlis to it waiting.
///
/// Every image offered is checked as a look checks this version's
/// ([`purlis_core::runnerimage::offered`]): signed by the updater's key over its line, for the
/// version the manifest names, purlis's own image by digest.
///
/// **Of the image of `kind`** (#9610): a pool that builds code is offered this version's dev-lane
/// image, or a newer one's, and none where the release names none. The scenario run names only
/// a runner image.
#[cfg(unix)]
pub async fn image_offered_as<R: Runtime>(
    app: &tauri::AppHandle<R>,
    kind: Kind,
) -> Result<RunnerImageOffered, String> {
    if kind == Kind::Runner
        && let Some(image) = scenario_image(purlis_core::envvar::var)
    {
        return Ok(image);
    }
    if !purlis_core::updates::checks_on_its_own(purlis_core::fence::FENCED, cfg!(debug_assertions))
    {
        return Ok(RunnerImageOffered::LocalBuild);
    }
    if let Some(image) = this_versions_image_noted_as(kind) {
        return Ok(RunnerImageOffered::Ours {
            image: image.as_str().to_owned(),
        });
    }
    let ours = app.package_info().version.to_string();
    let manifest = crate::updates::manifest_for_a_new_pool(app).await?;
    let offered = purlis_core::runnerimage::offered_as(
        kind,
        &manifest,
        &crate::updates::configured_pubkey(app),
        &ours,
    );
    if let Ok(purlis_core::runnerimage::Offered::Ours(image)) = &offered {
        note_named_as(kind, &Ok(Found::Named(image.clone())));
    }
    said(offered)
}

/// **The images the update manifest names for this version, as one look reads them** (#2749,
/// #9610): one updater read ([`crate::updates::this_versions_manifest`]), each kind noted for the
/// Pools group ([`note_named_as`]). `None` where it names no runner image, or could not be read:
/// no pool moves. A dev-lane image that could not be read is none, so a pool that builds code
/// stays on its own.
#[cfg(unix)]
async fn release_images<R: Runtime>(app: &tauri::AppHandle<R>) -> Option<Named> {
    let ours = app.package_info().version.to_string();
    let manifest = match crate::updates::this_versions_manifest(app).await {
        Ok(manifest) => manifest,
        Err(why) => {
            tracing::warn!("purlis: this version's runner image could not be read: {why}");
            return None;
        }
    };
    let pubkey = crate::updates::configured_pubkey(app);
    let runner = found_in(manifest.as_ref(), &pubkey, &ours);
    let dev_lane = found_in_as(Kind::DevLane, manifest.as_ref(), &pubkey, &ours);
    note_named(&runner);
    note_named_as(Kind::DevLane, &dev_lane);
    let image = |kind: Kind, found: Result<Found, String>| match found {
        Ok(Found::Named(image)) => Some(image),
        Ok(Found::NoneNamed | Found::OtherVersion) => None,
        Err(why) => {
            let said = kind.said();
            tracing::warn!("purlis: this version's {said} could not be read: {why}");
            None
        }
    };
    Some(Named {
        runner: image(Kind::Runner, runner)?,
        dev_lane: image(Kind::DevLane, dev_lane),
    })
}

/// **How many chats each pool's draining runners still keep, as the last look found them**
/// (#2865): what the Pools group says a pool's older runner waits on.
#[cfg(unix)]
pub fn waiting_on(config: &std::path::Path, pool: &str) -> u32 {
    lock_waiting()
        .iter()
        .filter(|((home, of, _), _)| home == config && of == pool)
        .map(|(_, chats)| *chats)
        .sum()
}

/// **What the draining runner `runner` of pool `pool` waited on is let go of**: it is removed.
#[cfg(unix)]
pub fn forget_waiting_on(config: &std::path::Path, pool: &str, runner: &str) {
    let at = (config.to_path_buf(), pool.to_owned(), runner.to_owned());
    lock_waiting().remove(&at);
    lock_left().remove(&at);
    lock_not_carried().remove(&at);
}

/// **What pool `pool`'s draining runners waited on is let go of** (#2865): the pool is removed,
/// its runners with it.
#[cfg(unix)]
pub fn forget_waiting(config: &std::path::Path, pool: &str) {
    crate::poolchange::forget(config, pool);
    lock_waiting().retain(|(home, of, _), _| !(home == config && of == pool));
    lock_left().retain(|(home, of, _), _| !(home == config && of == pool));
    lock_not_carried().retain(|(home, of, _), _| !(home == config && of == pool));
}

/// **What pool `pool`'s draining runners hold that no fetch brings here, as the last look found
/// it** (ruled 2026-11-07), in sentences: what keeps each, which the Pools group says. One kept
/// unchecked says nothing here: [`not_checked_on`] names it.
#[cfg(unix)]
pub fn left_on(config: &std::path::Path, pool: &str) -> Vec<String> {
    lock_left()
        .iter()
        .filter(|((home, of, _), _)| home == config && of == pool)
        .flat_map(|(_, left)| left.found().iter().cloned())
        .collect()
}

/// **Pool `pool`'s draining runners kept unchecked, each by its name and what is left of it**
/// (ruled 2026-11-08): the Pools group names each in a line of its own.
#[cfg(unix)]
pub fn not_checked_on(config: &std::path::Path, pool: &str) -> Vec<(String, NotChecked)> {
    lock_left()
        .iter()
        .filter(|((home, of, _), _)| home == config && of == pool)
        .filter_map(|((_, _, runner), left)| match left {
            Left::NotChecked(how) => Some((runner.clone(), *how)),
            Left::Found(_) => None,
        })
        .collect()
}

/// **Whether the draining runner `runner` of pool `pool` is kept unchecked, and what is left of
/// it** (ruled 2026-11-08): what Devices says of it and asks before the person lets it go.
#[cfg(unix)]
pub fn not_checked_by(config: &std::path::Path, pool: &str, runner: &str) -> Option<NotChecked> {
    match lock_left().get(&(config.to_path_buf(), pool.to_owned(), runner.to_owned())) {
        Some(Left::NotChecked(how)) => Some(*how),
        _ => None,
    }
}

/// **What the draining runner `runner` of pool `pool` holds that no fetch brings here, as the
/// last look found it** (ruled 2026-11-07): what Devices names before the person lets it go.
/// Empty where no look kept it for that.
#[cfg(unix)]
pub fn left_by(config: &std::path::Path, pool: &str, runner: &str) -> Vec<String> {
    lock_left()
        .get(&(config.to_path_buf(), pool.to_owned(), runner.to_owned()))
        .map(|left| left.found().to_vec())
        .unwrap_or_default()
}

/// **Lets the draining runner `runner` go, with the work it holds that no fetch brings** (the
/// person's ruling of 2026-11-07), as the person pressed Let it go in Devices: only a runner the
/// drain's last look kept for that work, held by no one, with no chat on it now as `chats_on`
/// asks, no work still owed a fetch, and nothing held now (`left_on`) that the person was not
/// `shown`. It is removed as a drain removes it; its pool, and the pool's runner now, are untouched.
/// Why not, in a sentence, where it does not go.
#[cfg(unix)]
pub fn let_go(
    machine: &Machine,
    runner: &str,
    shown: &[String],
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
) -> Result<(), String> {
    let draining = || {
        purlis_core::runners::named(&machine.config, runner)
            .map_err(|why| why.to_string())?
            .filter(|kept| kept.draining)
            .ok_or_else(|| format!("Runner {runner} is not draining on this machine, so it stays."))
    };
    // In its turn, as a look takes it: a look may be copying from the home this removes.
    let turn = turn_with(&machine.config, draining()?.pool(), runner);
    let _turn = turn
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let kept = draining()?;
    if kept.held {
        return Err(format!(
            "Runner {runner} is kept with its chats' conversations: bring them back or discard \
             them instead."
        ));
    }
    let at = (
        machine.config.clone(),
        kept.pool().to_owned(),
        kept.name().to_owned(),
    );
    if lock_left().get(&at).is_none_or(Left::is_empty) {
        return Err(format!(
            "Runner {runner} is not kept for work left on it, so it goes once its chats end and \
             their work is brought back."
        ));
    }
    // **One kept unchecked is let go without being woken** (ruled 2026-11-07): nothing runs on a
    // container stopped or removed, and what the person was shown is all that is known of it.
    if let Some(unasked) = unasked(machine, &kept) {
        return let_go_unasked(machine, &kept, unasked, shown);
    }
    let to = ToARunner::of_kept(machine, &kept)?;
    runs_no_chat(&to, runner, chats_on)?;
    owes_no_fetch(machine, &kept)?;
    holds_only_what_was_shown(&to, at, shown, left_on)?;
    let unpair = |_: &purlis_core::runners::Kept| crate::runnerlinks::unpair(&to);
    let docker = machine.for_pool(kept.pool())?.docker;
    // **Nor do its chats' conversations go with that work** (#10737): the ask named none, so it is
    // held for them, and bringing them back or discarding them is asked on its own.
    // Those that can be carried are, first (#10753).
    match carry(machine, &kept, By::Person { hold: true }, chats_on) {
        Ok(Carry::All { .. }) => {}
        Ok(Carry::Kept(_)) => {
            lock_left().remove(&at_of(machine, &kept));
            return Err(format!(
                "Runner {runner} also holds its chats' conversations, so it stays: bring them \
                 back or discard them, and it goes with the work you let go."
            ));
        }
        Ok(Carry::Waits(why)) => return Err(format!("Runner {runner} stays: {why}")),
        Err(why) => {
            return Err(format!(
                "purlis could not read or carry runner {runner}'s chats' conversations, so it \
                 stays: {why}"
            ));
        }
    }
    let removed = purlis_core::pools::drain(&machine.config, &docker, kept.name(), Some(&unpair))
        .map_err(|why| why.to_string())?;
    forget_waiting_on(&machine.config, kept.pool(), kept.name());
    unused_images_go(&machine.config, &docker);
    removed.left().map_or(Ok(()), Err)
}

/// Refuses where a chat runs on `runner` now, which would go with it, or it did not say.
#[cfg(unix)]
fn runs_no_chat(
    to: &ToARunner,
    runner: &str,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
) -> Result<(), String> {
    match chats_on(to) {
        Ok(0) => Ok(()),
        Ok(chats) => Err(format!(
            "{} still {} on runner {runner}, so it stays until {} end.",
            purlis_core::counts::counted(chats, "chat", "chats"),
            if chats == 1 { "runs" } else { "run" },
            if chats == 1 { "it" } else { "they" },
        )),
        Err(why) => Err(format!(
            "Runner {runner} did not say whether a chat runs on it, so it stays: {why}"
        )),
    }
}

/// **What a fetch would still bring from `kept` is not let go** (#5393): the ask names none of it.
#[cfg(unix)]
fn owes_no_fetch(machine: &Machine, kept: &purlis_core::runners::Kept) -> Result<(), String> {
    let owed = purlis_core::pools::work_owed_from(&machine.config, kept.pool(), kept.name())?;
    if owed.is_empty() {
        return Ok(());
    }
    let into: Vec<String> = owed
        .iter()
        .map(|owing| owing.plane.display().to_string())
        .collect();
    Err(format!(
        "Runner {} still has work to bring back into {}, so it stays until that is fetched.",
        kept.name(),
        into.join(", ")
    ))
}

/// **Only what the person was `shown` goes**: what the runner `at` holds now is asked again, and
/// anything more than the ask named keeps it, said in the window at its next read.
#[cfg(unix)]
fn holds_only_what_was_shown(
    to: &ToARunner,
    at: Waiting,
    shown: &[String],
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
) -> Result<(), String> {
    let runner = at.2.clone();
    let now = left_on(to).map_err(|why| {
        format!("Runner {runner} did not say what it holds now, so it stays: {why}")
    })?;
    let more = not_all_shown(&now, shown);
    lock_left().insert(at, Left::Found(now));
    if more {
        return Err(holds_more_said(&runner));
    }
    Ok(())
}

/// Whether `left` names anything the person was not `shown`.
#[cfg(unix)]
fn not_all_shown(left: &[String], shown: &[String]) -> bool {
    left.iter()
        .any(|one| !shown.contains(&crate::devices::shown_safely(one)))
}

#[cfg(unix)]
fn holds_more_said(runner: &str) -> String {
    format!(
        "Runner {runner} now holds work you were not shown, so it stays. Look at what it holds \
         now, then try again."
    )
}

/// **How an older runner of a pool stands**, as Settings › Pools lists it (#10184).
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OlderStanding {
    /// It runs and drains: `chats` still run there, as the last look found, or none was counted.
    Draining { chats: Option<u32> },
    /// Its container is stopped, and no look has checked it yet.
    Stopped,
    /// It is kept for its chats' conversations.
    Held,
    /// It could not be checked for work only it holds, and what is left of it.
    NotChecked { left: NotChecked },
    /// Docker did not say whether it runs.
    NotRead,
}

/// **How the older runner `kept` stands now** (#10184): as its row, the last look and Docker say.
#[cfg(unix)]
pub fn older_standing(machine: &Machine, kept: &purlis_core::runners::Kept) -> OlderStanding {
    if kept.held {
        return OlderStanding::Held;
    }
    let ran = machine.ran(kept);
    match ran {
        Ok(ran) if ran.running => {
            if purlis_core::pools::drain_look(kept, ran) == DrainLook::Held {
                return OlderStanding::Held;
            }
            let at = (
                machine.config.clone(),
                kept.pool().to_owned(),
                kept.name().to_owned(),
            );
            OlderStanding::Draining {
                chats: lock_waiting().get(&at).copied(),
            }
        }
        // Found unchecked by a look, and not started since.
        ran => match (
            not_checked_by(&machine.config, kept.pool(), kept.name()),
            ran,
        ) {
            (Some(left @ NotChecked::HomeOnly), _) | (Some(left), Ok(_)) => {
                OlderStanding::NotChecked { left }
            }
            (None, Ok(_)) => OlderStanding::Stopped,
            // One found stopped before may run by now.
            (_, Err(_)) => OlderStanding::NotRead,
        },
    }
}

/// **What removing an older runner by hand came to** (#10184).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum OlderRemoval {
    /// It is gone, or what of it stays is said in `left`.
    Removed { left: Option<String> },
    /// **Nothing was removed**: its home holds its chats' conversations, or, where `unread` says
    /// why, purlis could not read whether it does. They go only once the person is asked again.
    HoldsConversations { unread: Option<String> },
}

/// What the person was asked before an older runner is removed by hand ([`remove_older`]).
#[cfg(unix)]
#[derive(Debug, Clone, Copy)]
pub struct Asked<'a> {
    /// The work no fetch brings that the ask named, a sentence each.
    pub shown: &'a [String],
    /// The ask said that purlis could not check the runner, so what it holds is lost unseen.
    pub unchecked: bool,
    /// They were asked a second time, of the conversations it holds, and discard them.
    pub discarding: bool,
}

/// **Removes the older runner `runner` by hand** (#10184), as the person pressed Remove… in
/// Settings › Pools and answered what they were `asked`: whatever its state, with its container
/// and its home volume. Its sign-ins are carried to the pool's runner first, as a drain carries
/// them (ADR 0095). It stays, with why, while a chat or a sign-in runs on it, while a fetch still
/// has work to bring from it, and where it holds anything the ask did not name. Its chats'
/// conversations are carried there first too (#10753). **One that could not be is discarded only
/// once asked of twice** (ruled 2026-11-02): until then nothing is removed, and the runner is held
/// for it.
#[cfg(unix)]
pub fn remove_older(
    machine: &Machine,
    runner: &str,
    asked: &Asked<'_>,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    unpair: &dyn Fn(&ToARunner) -> Result<(), String>,
) -> Result<OlderRemoval, String> {
    let draining = || {
        purlis_core::runners::named(&machine.config, runner)
            .map_err(|why| why.to_string())?
            .filter(|kept| kept.draining)
            .ok_or_else(|| format!("Runner {runner} is not an older runner on this machine."))
    };
    let listed = draining()?;
    let at = (
        machine.config.clone(),
        listed.pool().to_owned(),
        listed.name().to_owned(),
    );
    // In its turn, as a look takes it: a look may be reading the home this removes.
    let turn = lock_turns().entry(at.clone()).or_default().clone();
    let _turn = turn
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let kept = draining()?;
    let docker = machine.for_pool(kept.pool())?.docker;
    let to = ToARunner::of_kept(machine, &kept)?;
    let unpair = |_: &purlis_core::runners::Kept| unpair(&to);
    let standing = older_standing(machine, &kept);
    let removed = if standing == OlderStanding::Held {
        if !asked.discarding {
            return Ok(OlderRemoval::HoldsConversations { unread: None });
        }
        purlis_core::pools::remove_held(&machine.config, &docker, runner, Some(&unpair))
    } else {
        if crate::poolprofiles::signing_in_on(kept.pool())
            || purlis_core::terminalsignins::running_on(&machine.config, kept.pool())
        {
            return Err(format!(
                "Runner {runner} stays while a sign-in runs on pool {}.",
                kept.pool()
            ));
        }
        // Only its home is left, on the word of the engine that made it: a fetch can't reach it.
        let home_only = kept.engine.is_some()
            && matches!(
                docker.missing(&kept.made, kept.engine.as_deref()),
                Ok(Some(purlis_core::dockerpool::Missing::Removed(_)))
            );
        if !home_only {
            owes_no_fetch(machine, &kept)?;
        }
        // **What Docker does not say is not taken for stopped**: a chat may run there.
        let runs_none = || {
            if home_only || machine.ran(&kept).is_ok_and(|ran| !ran.running) {
                return Ok(());
            }
            Err(format!(
                "Docker did not say that runner {runner} is stopped, so it stays. Try again to \
                 see how it stands now."
            ))
        };
        let runs = matches!(standing, OlderStanding::Draining { .. });
        if runs {
            runs_no_chat(&to, runner, chats_on)?;
            holds_only_what_was_shown(&to, at, asked.shown, left_on)?;
        } else {
            // Nothing runs there to ask, so all that is known of it is what a look found before.
            if !asked.unchecked {
                return Err(format!(
                    "Runner {runner} does not run now, so purlis can't check it for work only it \
                     holds, and it stays. Try again to see what is lost with it."
                ));
            }
            runs_none()?;
            if not_all_shown(&left_by(&machine.config, kept.pool(), runner), asked.shown) {
                return Err(holds_more_said(runner));
            }
            crate::codeseed::could_not_ask(&machine.config, kept.pool(), runner);
        }
        if !asked.discarding {
            // **One with work the ask named is not held**: put away, the second ask would leave it
            // to Bring back, which removes the runner and names no such work.
            let hold = asked.shown.is_empty();
            match carry(machine, &kept, By::Person { hold }, chats_on) {
                Ok(Carry::All { .. }) => {}
                Ok(Carry::Kept(_)) => {
                    if hold {
                        lock_waiting().remove(&at_of(machine, &kept));
                        lock_left().remove(&at_of(machine, &kept));
                    }
                    return Ok(OlderRemoval::HoldsConversations { unread: None });
                }
                Ok(Carry::Waits(why)) => {
                    return Ok(OlderRemoval::HoldsConversations {
                        unread: Some(crate::devices::shown_safely(&why)),
                    });
                }
                Err(why) => {
                    return Ok(OlderRemoval::HoldsConversations {
                        unread: Some(crate::devices::shown_safely(&why.to_string())),
                    });
                }
            }
        }
        // Its home may have taken minutes to read.
        if !runs {
            runs_none()?;
        }
        if home_only {
            purlis_core::pools::drain_removed(&machine.config, &docker, runner)
        } else {
            purlis_core::pools::drain(&machine.config, &docker, runner, Some(&unpair))
        }
    }
    .map_err(|why| crate::devices::shown_safely(&why.to_string()))?;
    if removed.forgotten {
        forget_waiting_on(&machine.config, kept.pool(), runner);
    }
    unused_images_go(&machine.config, &docker);
    Ok(OlderRemoval::Removed {
        left: crate::dockerpools::left_said(removed.left()),
    })
}

/// **How a draining runner that cannot be asked came to be so**, as Docker says now, and so what
/// is left of it (ruled 2026-11-08): the window names which in its own words, so a person reads
/// what is there and what can be done with it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "snake_case")]
pub enum NotChecked {
    /// Its container was found stopped, and did not answer once woken to be checked (#10093): it
    /// is there, and is checked once it runs again.
    Stopped,
    /// Its container was removed outside purlis, and only its home volume is left, which nothing
    /// can check.
    HomeOnly,
}

/// **Whether the draining runner `kept` cannot be asked now**, and why: `None` for one whose
/// container runs, or of which Docker says nothing sure, which is asked as before.
#[cfg(unix)]
fn unasked(machine: &Machine, kept: &purlis_core::runners::Kept) -> Option<NotChecked> {
    // A pool on another machine that can't be reached now says nothing of its runner here.
    if kept.engine.is_some()
        && matches!(
            machine
                .for_pool(kept.pool())
                .map(|on| on.docker.missing(&kept.made, kept.engine.as_deref())),
            Ok(Ok(Some(purlis_core::dockerpool::Missing::Removed(_))))
        )
    {
        return Some(NotChecked::HomeOnly);
    }
    match machine
        .ran(kept)
        .map(|ran| purlis_core::pools::drain_look(kept, ran))
    {
        Ok(DrainLook::StoppedBefore) => Some(NotChecked::Stopped),
        _ => None,
    }
}

/// [`let_go`] of a runner that cannot be asked (`how`): what a fetch would still bring keeps it,
/// as does a look's line the person was not `shown`. It goes as a drain removes one stopped, or
/// as one removed outside purlis is forgotten.
#[cfg(unix)]
fn let_go_unasked(
    machine: &Machine,
    kept: &purlis_core::runners::Kept,
    how: NotChecked,
    shown: &[String],
) -> Result<(), String> {
    let runner = kept.name();
    // A fetch can still reach a stopped one, never one whose container is gone, which went
    // whatever it owed before it was kept unchecked (#4168).
    if how == NotChecked::Stopped {
        owes_no_fetch(machine, kept)?;
    }
    if not_all_shown(&left_by(&machine.config, kept.pool(), runner), shown) {
        return Err(holds_more_said(runner));
    }
    // Started again since, it is asked as any running one is.
    if unasked(machine, kept) != Some(how) {
        return Err(format!(
            "Runner {runner} runs again, so it stays until a look checks what it holds."
        ));
    }
    let docker = machine.for_pool(kept.pool())?.docker;
    let removed = match how {
        // Unpaired if it answers, as a drain tries; stopped, it goes all the same.
        NotChecked::Stopped => {
            let to = ToARunner::of_kept(machine, kept)?;
            let unpair = |_: &purlis_core::runners::Kept| crate::runnerlinks::unpair(&to);
            purlis_core::pools::drain(&machine.config, &docker, runner, Some(&unpair))
        }
        NotChecked::HomeOnly => purlis_core::pools::drain_removed(&machine.config, &docker, runner),
    }
    .map_err(|why| why.to_string())?;
    crate::codeseed::could_not_ask(&machine.config, kept.pool(), kept.name());
    forget_waiting_on(&machine.config, kept.pool(), runner);
    unused_images_go(&machine.config, &docker);
    removed.left().map_or(Ok(()), Err)
}

/// **What keeps a draining runner**, as the last look found it (ruled 2026-11-07): work it holds
/// that no fetch brings, a sentence each, or that it could not be checked for any. A runner goes
/// only once it is checked, and one that cannot be asked is not woken to be checked (#2051):
/// started again, a look checks it; Let it go in Devices lets it go unchecked.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
enum Left {
    Found(Vec<String>),
    NotChecked(NotChecked),
}

#[cfg(unix)]
impl Left {
    fn found(&self) -> &[String] {
        match self {
            Self::Found(left) => left,
            Self::NotChecked(_) => &[],
        }
    }

    /// Whether nothing keeps the runner: one kept unchecked is kept.
    fn is_empty(&self) -> bool {
        matches!(self, Self::Found(left) if left.is_empty())
    }
}

#[cfg(unix)]
fn lock_left() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<Waiting, Left>> {
    static LEFT: std::sync::Mutex<std::collections::BTreeMap<Waiting, Left>> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    LEFT.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// A draining runner, by its config home, its pool and its name.
#[cfg(unix)]
type Waiting = (std::path::PathBuf, String, String);

#[cfg(unix)]
fn lock_waiting() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<Waiting, u32>> {
    static WAITING: std::sync::Mutex<std::collections::BTreeMap<Waiting, u32>> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    WAITING
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **The images this version's release names** (#9610): its runner image, and its dev-lane image
/// where it names one.
#[cfg(unix)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Named {
    pub runner: Image,
    pub dev_lane: Option<Image>,
}

/// **What an update does with a pool** (#9610).
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Follows<'a> {
    /// It moves to this image, of its own kind, where its runner needs it.
    To(&'a Image),
    /// It stays: it is on that image already, or on a team's own, which never moves.
    Stays,
    /// It builds code, and the release names no dev-lane image: it stays on the one it has, and
    /// never drops to the image with no tools.
    NoDevLane,
}

/// **What an update to the images `named` does with `pool`** (#9610): it follows the same kind of
/// image it is on.
#[cfg(unix)]
pub fn follows<'a>(pool: &purlis_core::runners::Pool, named: &'a Named) -> Follows<'a> {
    if !pool.image().is_purlis_own() {
        return Follows::Stays;
    }
    let to = match pool.image_kind() {
        Kind::Runner => &named.runner,
        Kind::DevLane => match &named.dev_lane {
            Some(image) => image,
            None => return Follows::NoDevLane,
        },
    };
    if pool.image() == to {
        Follows::Stays
    } else {
        Follows::To(to)
    }
}

/// Whether `pool` runs the image `named` names for the kind it is not of (#10241).
#[cfg(unix)]
fn on_the_other_kinds_image(pool: &purlis_core::runners::Pool, named: &Named) -> bool {
    match pool.image_kind() {
        Kind::Runner => named.dev_lane.as_ref() == Some(pool.image()),
        Kind::DevLane => &named.runner == pool.image(),
    }
}

/// **Moves each pool of purlis's own image on `machine` whose runner needs it to the image of its
/// own kind `named` names** ([`follows`], [`purlis_core::pools::follow_when_needed`]): what was
/// done, what failed, and each pool that builds code left where it is, a line each.
#[cfg(unix)]
pub fn follow_pools(machine: &Machine, named: &Named) -> Vec<String> {
    use purlis_core::driver::{Driver as _, OnDocker, Release::Image as ToImage};

    let mut said = Vec::new();
    let pools = purlis_core::runners::pools(&machine.config).unwrap_or_default();
    let desktop = machine.desktop().map(|desktop| desktop.pinned());
    for pool in &pools {
        let image = match follows(pool, named) {
            Follows::To(image) => image,
            Follows::Stays => continue,
            Follows::NoDevLane => {
                said.push(format!(
                    "pool {} stays on its runner: this version's release has no image that \
                     builds code",
                    pool.name()
                ));
                continue;
            }
        };
        // The person's own change of its runner is under way, to this version's image (#10241).
        if crate::poolchange::under_way(&machine.config, pool.name()) {
            continue;
        }
        let kind = pool.image_kind();
        let moved = desktop.clone().and_then(|desktop| {
            // Only where its runner needs it (#10066): one that keeps this build's runner
            // contract is kept, with the sign-ins in its home. **One on the other kind's image
            // needs it whatever its contract** (#10241): an update that ran over a kind change
            // left a pool said to build code on the image with no tools.
            let to = ToImage {
                kind,
                image,
                only_where_needed: !on_the_other_kinds_image(pool, named),
            };
            // A pool on another machine follows on its own engine (ADR 0123 §1).
            OnDocker::of(machine.for_drivers(), pool.name())
                .update(&to, &desktop)
                .map_err(|why| why.to_string())
        });
        said.push(match moved {
            Ok(Some(place)) => {
                let mut line = format!(
                    "pool {} starts its new chats on runner {}, of this version; its older \
                     runner keeps its chats until they end",
                    pool.name(),
                    place.runner
                );
                // Said in the window too, as a Notice (#10174).
                let again = purlis_core::runners::named(&machine.config, &place.runner)
                    .ok()
                    .flatten()
                    .map(|kept| kept.sign_in_again)
                    .unwrap_or_default();
                if !again.is_empty() {
                    line.push_str("; to sign in again there: ");
                    line.push_str(&again.join(", "));
                }
                line
            }
            Ok(None) => continue,
            Err(why) => format!(
                "pool {} stays on its runner, which is not of this version: {why}",
                pool.name()
            ),
        });
    }
    said
}

/// **Removes each runner image this desktop pulled that nothing uses any more**
/// ([`purlis_core::pulledimages`], #10755), on this machine's engine and on each a pool here
/// reaches: a line for each removed, and each that was not, which the next look tries again. No
/// engine is asked anything where the records name no such image.
#[cfg(unix)]
pub fn unused_images_removed(machine: &Machine) -> Vec<String> {
    use purlis_core::pulledimages;

    let engines = match pulledimages::unused_engines(&machine.config) {
        Ok(engines) => engines,
        Err(why) => return vec![format!("no unused runner image was looked for: {why}")],
    };
    if engines.is_empty() {
        return Vec::new();
    }
    let here = machine.docker.image_engine().ok();
    let mut said = Vec::new();
    for engine in engines {
        let docker = if here.as_ref() == Some(&engine) {
            machine.docker.clone()
        } else {
            // One no pool here reaches any more keeps its images: nothing says where it is.
            let Ok(Some(pool)) = pulledimages::pool_on(&machine.config, &engine) else {
                continue;
            };
            match machine.for_pool(&pool) {
                Ok(on) => on.docker,
                Err(why) => {
                    said.push(format!(
                        "pool {pool}'s unused runner images stay until its engine answers: {why}"
                    ));
                    continue;
                }
            }
        };
        said.extend(images_swept(&machine.config, &docker));
    }
    said
}

/// Which runners [`stopped_homes_cleared`] looks at.
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stopped {
    /// The draining ones, which every look asks after.
    Draining,
    /// The pools' own too, which suspend themselves.
    Every,
}

/// **Clears the build outputs in the home of each stopped runner of a Docker pool on `machine`**
/// ([`purlis_core::pools::clearing`], #10754), after a look's drains, so none that goes is cleared
/// first ([`homes_cleared_after`]): a line for each cleared, and for each that could not be, which
/// stays as it is.
#[cfg(unix)]
pub fn stopped_homes_cleared(machine: &Machine, which: Stopped) -> Vec<String> {
    use purlis_core::pools::clearing::{HomeLook, clear_stopped_home};

    let kept = match purlis_core::runners::read(&machine.config) {
        Ok(kept) => kept,
        Err(why) => return vec![format!("no stopped runner's home was looked at: {why}")],
    };
    let mut said = Vec::new();
    for one in kept
        .iter()
        .filter(|one| one.draining || which == Stopped::Every)
    {
        let looked = machine.for_pool(one.pool()).and_then(|on| {
            clear_stopped_home(&machine.config, &on.docker, one.name())
                .map_err(|why| why.to_string())
        });
        match looked {
            Ok(HomeLook::Cleared(home)) if home.bytes > 0 => said.push(format!(
                "stopped runner {}'s build outputs are cleared: {} bytes",
                one.name(),
                home.bytes
            )),
            Ok(_) => {}
            Err(why) => said.push(format!(
                "stopped runner {}'s build outputs stay as they are: {why}",
                one.name()
            )),
        }
    }
    said
}

/// [`unused_images_removed`] on the one engine `docker` reaches, as a press that removed a runner
/// or a pool there ends: what it says goes to the log, and changes nothing the press answers.
#[cfg(unix)]
pub(crate) fn unused_images_go(config: &std::path::Path, docker: &purlis_core::dockerpool::Docker) {
    for line in images_swept(config, docker) {
        tracing::warn!("purlis: {line}");
    }
}

#[cfg(unix)]
fn images_swept(config: &std::path::Path, docker: &purlis_core::dockerpool::Docker) -> Vec<String> {
    match purlis_core::pulledimages::remove_unused(config, docker) {
        Ok(swept) => swept.said(),
        Err(why) => vec![format!("no unused runner image was removed: {why}")],
    }
}

/// **Moves each pool of purlis's own image on `machine` whose runner needs it to `image`
/// ([`follow_pools`]), and removes each draining
/// runner `chats_on` says no chat is left on**, and then each image nothing uses any more
/// ([`unused_images_removed`]): what was done, and what failed, a line each.
/// With no `image`, only the draining runners. How many chats each one still keeps is noted for
/// the Pools group ([`waiting_on`]). A pool that builds code is not moved to `image`, which is the
/// runner image: a look moves it with [`follow_pools`] (#9610).
#[cfg(unix)]
pub fn follow_and_drain(
    machine: &Machine,
    image: Option<&Image>,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> Vec<String> {
    let mut said = Vec::new();
    if let Some(image) = image {
        let named = Named {
            runner: image.clone(),
            dev_lane: None,
        };
        said.extend(follow_pools(machine, &named));
    }
    said.extend(drain_looked(machine, None, chats_on, left_on, held_on));
    said.extend(unused_images_removed(machine));
    said
}

/// **Looks at each draining runner of pool `pool` now** (#10410), as [`follow_and_drain`] does at
/// its next look: one with no chat left, and nothing left to bring back, goes with its sign-ins
/// carried to the pool's runner, and any other stays. For a change of the pool's runner, whose old
/// runner is often idle already: left to the next look, minutes away, a chat started meanwhile is
/// refused as not signed in.
#[cfg(unix)]
pub fn drain_pool(
    machine: &Machine,
    pool: &str,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> Vec<String> {
    drain_looked(machine, Some(pool), chats_on, left_on, held_on)
}

/// **[`drain_pool`], as the last step of a change of pool `pool`'s runner** (#10410, #10425), before
/// the change is done, so a chat started then finds its sign-in there. What keeps the old runner is
/// the next look's to ask again, and fails no change.
#[cfg(unix)]
pub(crate) fn drain_as_the_change_ends(
    machine: &Machine,
    pool: &str,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) {
    for line in drain_pool(machine, pool, chats_on, left_on, held_on) {
        tracing::warn!("purlis: {line}");
    }
    for line in unused_images_removed(machine) {
        tracing::warn!("purlis: {line}");
    }
}

#[cfg(unix)]
type Turns = std::collections::BTreeMap<Waiting, std::sync::Arc<std::sync::Mutex<()>>>;

/// **Whose turn it is to look at each draining runner** (#10410): looks come from a timer and from
/// a change of a pool's image, and two at once would each seed from it and drain it. The
/// second would find its code being taken already, seed nothing, and remove the home the first
/// still reads.
#[cfg(unix)]
fn lock_turns() -> std::sync::MutexGuard<'static, Turns> {
    static TURNS: std::sync::Mutex<Turns> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    TURNS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **Whose turn it is with the draining runner `runner` of pool `pool`** (#10753), for a press that
/// brings its conversations back or discards them: a look may be copying them, with its home
/// mounted.
#[cfg(unix)]
pub(crate) fn turn_with(
    config: &std::path::Path,
    pool: &str,
    runner: &str,
) -> std::sync::Arc<std::sync::Mutex<()>> {
    let at = (config.to_path_buf(), pool.to_owned(), runner.to_owned());
    lock_turns().entry(at).or_default().clone()
}

/// The draining runners' part of a look: every pool's, or `pool`'s alone. One a look before held,
/// and whose conversations this one carried, is looked at once more, as any other is (#10753).
#[cfg(unix)]
fn drain_looked(
    machine: &Machine,
    pool: Option<&str>,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> Vec<String> {
    let (mut said, released) = drain_looked_once(machine, pool, chats_on, left_on, held_on);
    if released {
        said.extend(drain_looked_once(machine, pool, chats_on, left_on, held_on).0);
    }
    said
}

/// [`drain_looked`], once: and whether a held runner is held no more.
#[cfg(unix)]
fn drain_looked_once(
    machine: &Machine,
    pool: Option<&str>,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
    left_on: &dyn Fn(&ToARunner) -> Result<Vec<String>, String>,
    held_on: &dyn Fn(&ToARunner) -> Result<Option<crate::runnerlinks::Held>, String>,
) -> (Vec<String>, bool) {
    let mut said = Vec::new();
    let mut released = false;
    for listed in purlis_core::runners::draining(&machine.config).unwrap_or_default() {
        if pool.is_some_and(|pool| pool != listed.pool()) {
            continue;
        }
        let of = (
            machine.config.clone(),
            listed.pool().to_owned(),
            listed.name().to_owned(),
        );
        let turn = lock_turns().entry(of).or_default().clone();
        let _turn = turn
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        // Read again in its turn: the look before may have removed it, or held it.
        let Some(kept) = purlis_core::runners::named(&machine.config, listed.name())
            .ok()
            .flatten()
            .filter(|kept| kept.draining)
        else {
            continue;
        };
        // A runner of a pool on another machine that can't be reached now is looked at next
        // time, on its own engine: never on this machine's (#6266).
        let Ok(on) = machine.for_pool(kept.pool()) else {
            continue;
        };
        let machine = &on;
        // **What keeps a held runner may have gone since** (#10753): a profile kept on the pool's
        // runner, or an update of purlis, which carries what an earlier one left to the person.
        // Still held, it is the person's, what a Docker prune left of it too. Told once.
        if kept.held {
            lock_waiting().remove(&at_of(machine, &kept));
            match carry(machine, &kept, By::Look, chats_on) {
                Ok(Carry::All { .. }) => {
                    said.push(carried_said(kept.name()));
                    released = true;
                }
                Ok(Carry::Kept(_) | Carry::Waits(_)) => {}
                Err(why) => tracing::debug!(
                    "purlis: held runner {}'s conversations were not carried: {why}",
                    kept.name()
                ),
            }
            continue;
        }
        // Its drain began and only its home is left, so nothing is left to ask: only its removal
        // is tried again (#4298). Its home listed here says this is its engine: with no engine
        // kept, a Docker reaching another one lists no such volume, and the row stays (#4149).
        if (kept.carried || kept.carry_failed)
            && matches!(
                machine.docker.gone(&kept.made),
                Ok(Some(purlis_core::dockerpool::Gone { home_kept: true }))
            )
        {
            lock_waiting().remove(&(
                machine.config.clone(),
                kept.pool().to_owned(),
                kept.name().to_owned(),
            ));
            said.push(said_of_a_drain(
                kept.name(),
                purlis_core::pools::drain(&machine.config, &machine.docker, kept.name(), None),
            ));
            continue;
        }
        // Removed on the word of the engine that made it (#4168), it holds no chat and cannot be
        // asked. A runner kept before its engine was has no such word: it stays as below.
        let gone = kept.engine.as_ref().and_then(|engine| {
            machine
                .docker
                .missing(&kept.made, Some(engine))
                .ok()
                .flatten()
        });
        if let Some(purlis_core::dockerpool::Missing::Removed(gone)) = gone {
            let at = (
                machine.config.clone(),
                kept.pool().to_owned(),
                kept.name().to_owned(),
            );
            lock_waiting().remove(&at);
            // What its chats left in its home is kept as after an update (#4633).
            if let Some(line) =
                kept_for_its_conversations(machine, &kept, "was removed outside purlis", chats_on)
            {
                lock_left().remove(&at);
                said.push(line);
                continue;
            }
            // **Nor does a home go unchecked** (ruled 2026-11-07): with no container, nothing
            // lists what it holds, so it stays until the person lets it go.
            // DO NOT MERGE: (g), a home with everything carried is removed by itself.
            let broken = std::thread::current().name().is_some_and(|name| {
                name.ends_with(
                    "a_pruned_draining_runner_whose_conversations_are_all_carried_stays_unchecked",
                )
            });
            if gone.home_kept && !broken {
                said.push(format!(
                    "draining runner {} was removed outside purlis and its home is not checked, \
                     so it stays until it is let go in Devices",
                    kept.name()
                ));
                lock_left().insert(at, Left::NotChecked(NotChecked::HomeOnly));
                continue;
            }
            let removed =
                purlis_core::pools::drain_removed(&machine.config, &machine.docker, kept.name());
            if removed.is_ok() {
                crate::codeseed::could_not_ask(&machine.config, kept.pool(), kept.name());
            }
            said.push(match removed {
                Ok(removed) => match removed.left() {
                    None => format!(
                        "draining runner {} was removed outside purlis, so it is forgotten \
                             and its chats ended with it",
                        kept.name()
                    ),
                    Some(left) => {
                        format!("draining runner {} is not all removed: {left}", kept.name())
                    }
                },
                Err(why) => format!("draining runner {} was not removed: {why}", kept.name()),
            });
            continue;
        }
        let at = (
            machine.config.clone(),
            kept.pool().to_owned(),
            kept.name().to_owned(),
        );
        // One Docker no longer lists is not taken as idle on its own (#4149): Docker may only be
        // pointing at another engine, and its chats run on where it is. One that answered its
        // unpairing cannot be asked, and takes no chat (#4146): only its removal is left.
        let ran = machine.ran(&kept);
        let stopped = matches!(&ran, Ok(ran) if !ran.running);
        let look = ran.map(|ran| purlis_core::pools::drain_look(&kept, ran));
        // **A stopped one is woken to be checked once its home is read** (#10093, ruled
        // 2026-12-21): with no chat's conversation there, nothing its stop ended is left to keep,
        // so its link starts it and it is checked as a running one is. Otherwise a stopped
        // draining runner kept its container and home after every update.
        let wakes = !kept.unpaired
            && stopped
            && matches!(look, Ok(DrainLook::Held | DrainLook::StoppedBefore));
        // Only a runner that runs, or is woken, is asked what it holds.
        let runs = wakes || matches!(look, Ok(DrainLook::Ask) | Err(_));
        let linked = if wakes {
            ToARunner::of_kept_waking(machine, &kept)
        } else {
            ToARunner::of_kept(machine, &kept)
        };
        let to = match linked {
            Ok(to) => to,
            Err(why) => {
                said.push(format!(
                    "draining runner {} was not asked: {why}",
                    kept.name()
                ));
                continue;
            }
        };
        let chats = match look {
            _ if kept.unpaired => Ok(0),
            Ok(DrainLook::Held | DrainLook::StoppedBefore) if wakes => {
                let how = if matches!(look, Ok(DrainLook::StoppedBefore)) {
                    "had stopped before its drain"
                } else {
                    "stopped during its drain"
                };
                if let Some(line) = kept_for_its_conversations(machine, &kept, how, chats_on) {
                    lock_waiting().remove(&at);
                    lock_left().remove(&at);
                    said.push(line);
                    continue;
                }
                if let Err(why) = purlis_core::pools::note_before_its_wake(
                    &machine.config,
                    &machine.docker,
                    kept.name(),
                ) {
                    said.push(format!(
                        "draining runner {} {how} and was not woken to be checked, so it stays \
                         until it runs again or is let go in Devices: {why}",
                        kept.name()
                    ));
                    lock_left().insert(at, Left::NotChecked(NotChecked::Stopped));
                    continue;
                }
                if stays_for_what_it_owes(machine, &kept, &at, &mut said) {
                    lock_waiting().remove(&at);
                    continue;
                }
                match chats_on(&to) {
                    Ok(chats) => Ok(chats),
                    // Woken or not, it did not answer: it stays unchecked, as before its wake.
                    Err(why) => {
                        lock_waiting().remove(&at);
                        said.push(format!(
                            "draining runner {} {how} and did not answer once woken, so it is \
                             not checked and stays until it runs again or is let go in Devices: \
                             {why}",
                            kept.name()
                        ));
                        lock_left().insert(at, Left::NotChecked(NotChecked::Stopped));
                        continue;
                    }
                }
            }
            // Stopped during its drain and started again since: what it lists says nothing of
            // what the stop ended, unless that is all carried (#10753).
            Ok(DrainLook::Held | DrainLook::StoppedBefore) => {
                lock_waiting().remove(&at);
                if matches!(
                    carry(machine, &kept, By::Look, chats_on),
                    Ok(Carry::All { found: 1.. })
                ) {
                    said.push(carried_said(kept.name()));
                    released = true;
                    continue;
                }
                said.push(match purlis_core::pools::hold(&machine.config, kept.name()) {
                    Ok(()) => format!(
                        "draining runner {} stopped during its drain, so it stays with its home \
                         until its chats' conversations are brought back or discarded in Devices",
                        kept.name()
                    ),
                    Err(why) => format!("draining runner {} was not held: {why}", kept.name()),
                });
                continue;
            }
            Ok(DrainLook::NoChat) => Ok(0),
            // **What it owes is read before it is asked anything** (2026-11-26): a runner that
            // stays for it stays whatever runs there, so it is not linked to. How many chats run
            // there is then not known, so an older look's count is not said for it.
            Ok(DrainLook::Ask) | Err(_) => {
                if stays_for_what_it_owes(machine, &kept, &at, &mut said) {
                    lock_waiting().remove(&at);
                    continue;
                }
                chats_on(&to)
            }
        };
        match chats {
            Ok(0) => {
                lock_waiting().remove(&at);
            }
            Ok(chats) => {
                lock_waiting().insert(at, chats);
                continue;
            }
            // Not known to be idle, so it stays until the next look.
            Err(why) => {
                said.push(format!(
                    "draining runner {} stays until it answers: {why}",
                    kept.name()
                ));
                continue;
            }
        }
        // **Nor does a runner go under a sign-in the window drives** (#10410), **or one done in a
        // terminal** (#10428): it runs there as no chat does, so the runner does not count it, and
        // removed, it would take the sign-in with it.
        if !kept.unpaired
            && (crate::poolprofiles::signing_in_on(kept.pool())
                || purlis_core::terminalsignins::running_on(&machine.config, kept.pool()))
        {
            said.push(format!(
                "draining runner {} stays while a sign-in runs on pool {}",
                kept.name(),
                kept.pool()
            ));
            continue;
        }
        // **A runner goes only with its work fetched** (#5393): its last chat's end is told apart
        // from its fetch, which waits its turn, and a project whose window is closed has not
        // fetched at all. One already unpaired takes no link, so nothing more can come from it.
        if !kept.unpaired && stays_for_what_it_owes(machine, &kept, &at, &mut said) {
            continue;
        }
        // **Nor with work no fetch brings** (ruled 2026-11-07): a fetch brings the branches of the
        // clones that are here, so the runner lists every repository it holds, and each is proved
        // home as a fresh runner's is. What is not stays on it, with the runner, and the Pools
        // group says so. One stopped was woken to list it (#10093).
        if !kept.unpaired && runs {
            let left = match left_on(&to) {
                Ok(left) => left,
                Err(why) => vec![format!("it did not list what it holds: {why}")],
            };
            if !left.is_empty() {
                said.push(format!(
                    "draining runner {} stays, since it holds work no fetch brings here: {}",
                    kept.name(),
                    left.join("; ")
                ));
                lock_left().insert(at, Left::Found(left));
                continue;
            }
            lock_left().remove(&at);
            // **Nor with a chat's conversation only in its home** (#10737): its chats ended, but a
            // closed one can still be opened again. They are carried to the pool's runner here
            // (#10753). Done after the work above: a held runner goes by Bring back, which names
            // no such work. One woken had its home read before its wake.
            if !wakes
                && let Some(line) =
                    kept_for_its_conversations(machine, &kept, "runs no chat now", chats_on)
            {
                // Held, no later look seeds from it.
                if purlis_core::runners::named(&machine.config, kept.name())
                    .is_ok_and(|now| now.is_some_and(|now| now.held))
                {
                    seed_from(machine, &kept, held_on(&to));
                }
                said.push(line);
                continue;
            }
        }
        // **Its successor is seeded with its code first** (#9359): asked while it still takes
        // this desktop's link, and before its home goes.
        // One unpaired or carried from was seeded, or said it could not be, at an earlier look.
        if !kept.unpaired {
            if runs {
                seed_from(machine, &kept, held_on(&to));
            } else if !(kept.carried || kept.carry_failed) {
                crate::codeseed::could_not_ask(&machine.config, kept.pool(), kept.name());
            }
        }
        let unpair = |_: &purlis_core::runners::Kept| crate::runnerlinks::unpair(&to);
        said.push(said_of_a_drain(
            kept.name(),
            purlis_core::pools::drain(&machine.config, &machine.docker, kept.name(), Some(&unpair)),
        ));
    }
    // What a runner held is said only while it still drains, held by no one: one removed, or the
    // person's now, says nothing more.
    let draining: Vec<Waiting> = purlis_core::runners::draining(&machine.config)
        .unwrap_or_default()
        .iter()
        .filter(|kept| !kept.held)
        .map(|kept| {
            (
                machine.config.clone(),
                kept.pool().to_owned(),
                kept.name().to_owned(),
            )
        })
        .collect();
    lock_left().retain(|at, _| at.0 != machine.config || draining.contains(at));
    // What a held one could not have carried is said for as long as it is held.
    let held: Vec<Waiting> = purlis_core::runners::draining(&machine.config)
        .unwrap_or_default()
        .iter()
        .filter(|kept| kept.held)
        .map(|kept| at_of(machine, kept))
        .collect();
    lock_not_carried().retain(|at, _| at.0 != machine.config || held.contains(at));
    // One a look holds, or waits for, stays.
    lock_turns().retain(|_, turn| std::sync::Arc::strong_count(turn) > 1);
    lock_said_owed().retain(|at, _| at.0 != machine.config || draining.contains(at));
    (said, released)
}

/// The draining runner `kept`, as what a look noted of it is kept by.
#[cfg(unix)]
fn at_of(machine: &Machine, kept: &purlis_core::runners::Kept) -> Waiting {
    (
        machine.config.clone(),
        kept.pool().to_owned(),
        kept.name().to_owned(),
    )
}

/// Who a carry is for ([`carry`]).
#[cfg(unix)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum By {
    /// A look: a runner that keeps some is held, and is not tried again at once.
    Look,
    /// The person's press, held where `hold` says so, and tried at each.
    Person { hold: bool },
}

/// **Carries the draining runner `kept`'s conversations to its pool's runner** (#10753, D-DISK-10;
/// [`purlis_core::pools::carry_conversations`]), having it keep the pool's profiles they are of
/// first. What could not be carried is noted for the Notice in Devices ([`not_carried_by`]).
#[cfg(unix)]
fn carry(
    machine: &Machine,
    kept: &purlis_core::runners::Kept,
    by: By,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
) -> Result<Carry, String> {
    let docker = machine.for_pool(kept.pool())?.docker;
    let runs_none = || {
        let stopped = matches!(docker.gone(&kept.made), Ok(Some(_)))
            || docker.ran(&kept.made).is_ok_and(|ran| !ran.running);
        if stopped {
            return Ok(());
        }
        runs_no_chat(&ToARunner::of_kept(machine, kept)?, kept.name(), chats_on)
    };
    let hold = by != By::Person { hold: false };
    let came = purlis_core::pools::carry_conversations(
        &machine.config,
        &docker,
        kept.name(),
        &purlis_core::pools::Carrying {
            hold,
            paced: by == By::Look,
            runs_none: &runs_none,
            keeps: &|profiles| {
                crate::poolprofiles::kept_for_a_carry(&machine.config, kept.pool(), profiles)
            },
        },
    )
    .map_err(|why| why.to_string())?;
    match &came {
        Carry::All { .. } => {
            lock_not_carried().remove(&at_of(machine, kept));
        }
        Carry::Kept(left) if hold => {
            lock_not_carried().insert(at_of(machine, kept), left.clone());
        }
        Carry::Kept(_) | Carry::Waits(_) => {}
    }
    Ok(came)
}

/// What a look says of the held runner `name` once its conversations are all carried.
#[cfg(unix)]
fn carried_said(name: &str) -> String {
    format!(
        "draining runner {name}'s chats' conversations are all on its pool's runner now, so it is \
         held no more"
    )
}

/// **Which conversations of the held runner `runner` of pool `pool` could not be carried, and
/// why, as the last try found it** (#10753): what its Notice in Devices names. `None` where none
/// was tried since the app started.
#[cfg(unix)]
pub fn not_carried_by(
    config: &std::path::Path,
    pool: &str,
    runner: &str,
) -> Option<purlis_core::pools::NotCarried> {
    lock_not_carried()
        .get(&(config.to_path_buf(), pool.to_owned(), runner.to_owned()))
        .cloned()
}

#[cfg(unix)]
type NotCarriedOn = std::collections::BTreeMap<Waiting, purlis_core::pools::NotCarried>;

#[cfg(unix)]
fn lock_not_carried() -> std::sync::MutexGuard<'static, NotCarriedOn> {
    static NOT_CARRIED: std::sync::Mutex<NotCarriedOn> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    NOT_CARRIED
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// Seeds the pool's runner from the draining `kept`, which `listed` what it holds, leaving out
/// what the pool's runner takes or holds already ([`crate::codeseed::at_drain`]).
#[cfg(unix)]
fn seed_from(
    machine: &Machine,
    kept: &purlis_core::runners::Kept,
    listed: Result<Option<crate::runnerlinks::Held>, String>,
) {
    crate::codeseed::at_drain(&machine.config, &machine.docker, kept, listed, |wants| {
        let successor = purlis_core::runners::runner_for(&machine.config, kept.pool())
            .map_err(|why| why.to_string())
            .and_then(|to| ToARunner::of_kept(machine, &to));
        match successor {
            Ok(successor) => crate::runnerlinks::free_to_seed(&successor, wants),
            Err(_) => wants,
        }
    });
}

/// **Whether the draining runner `kept` stays for work still owed a fetch** (#5393), read from
/// this machine's records alone, so a look never links to a runner it keeps for that. What it
/// waits on is said once, in `said`, and again only once that changes: each look said it again
/// (2026-11-26). A project folder that is not on this machine is named so, as no fetch here brings
/// its work; the Pools group in Devices shows it, and what to do is the person's.
#[cfg(unix)]
fn stays_for_what_it_owes(
    machine: &Machine,
    kept: &purlis_core::runners::Kept,
    at: &Waiting,
    said: &mut Vec<String>,
) -> bool {
    match purlis_core::pools::work_owed_from(&machine.config, kept.pool(), kept.name()) {
        Ok(owed) if owed.is_empty() => {
            lock_said_owed().remove(at);
            false
        }
        Ok(owed) => {
            let shown: Vec<String> = owed
                .iter()
                .map(|owing| {
                    let folder = owing.plane.display().to_string();
                    if owing.plane.is_dir() {
                        folder
                    } else {
                        format!("{folder} (not on this machine, so no fetch here brings it)")
                    }
                })
                .collect();
            let line = format!(
                "draining runner {} stays until its work is fetched into {}",
                kept.name(),
                shown.join(", ")
            );
            if lock_said_owed().insert(at.clone(), line.clone()).as_ref() != Some(&line) {
                said.push(line);
            }
            true
        }
        Err(why) => {
            said.push(format!(
                "draining runner {} stays, since what it owes could not be read: {why}",
                kept.name()
            ));
            true
        }
    }
}

/// What each draining runner was last said to wait on ([`stays_for_what_it_owes`]).
#[cfg(unix)]
fn lock_said_owed() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<Waiting, String>> {
    static SAID: std::sync::Mutex<std::collections::BTreeMap<Waiting, String>> =
        std::sync::Mutex::new(std::collections::BTreeMap::new());
    SAID.lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
}

/// **What a look says of a draining runner it would remove, where it is kept instead** (#4633,
/// ruled 2026-11-02, and #10753): held, as its home holds a chat's conversation that could not be
/// carried to the pool's runner, or left as it is, as its home could not be read or the copy did
/// not finish. `None` where none is only there, and it goes. `how` says how it came to have no chat
/// running.
#[cfg(unix)]
fn kept_for_its_conversations(
    machine: &Machine,
    kept: &purlis_core::runners::Kept,
    how: &str,
    chats_on: &dyn Fn(&ToARunner) -> Result<u32, String>,
) -> Option<String> {
    let name = kept.name();
    match carry(machine, kept, By::Look, chats_on) {
        Ok(Carry::All { .. }) => None,
        Ok(Carry::Kept(_)) => Some(format!(
            "draining runner {name} {how}, and its home holds its chats' conversations, which \
             purlis could not all carry to the pool's runner, so it stays until they are brought \
             back or discarded in Devices"
        )),
        Ok(Carry::Waits(why)) | Err(why) => Some(format!(
            "draining runner {name} {how}, and stays until its home is read and its chats' \
             conversations are carried: {why}"
        )),
    }
}

/// The line a look says of removing the draining runner `name`.
#[cfg(unix)]
fn said_of_a_drain(
    name: &str,
    removed: Result<purlis_core::runners::Removed, purlis_core::runners::Refused>,
) -> String {
    match removed {
        Ok(removed) => match removed.left() {
            None => format!("draining runner {name} had no chat left and is removed"),
            Some(left) => format!("draining runner {name} is not all removed: {left}"),
        },
        Err(why) => format!("draining runner {name} was not removed: {why}"),
    }
}

#[cfg(all(test, unix))]
mod tests;
