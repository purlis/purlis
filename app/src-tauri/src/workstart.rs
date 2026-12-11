// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Start a chat on this** (W15, #739; FI9, V3): what the Work view's action starts a chat on,
//! worked out before anything is cut.
//!
//! The window's `start_chat_on_item` hands the picker's choice (persona and harness, defaulting
//! as every new chat does) and the item's key; [`planned`] answers where the chat starts:
//!
//! - **the item**, as the item cache holds it: its title names the branch, so an item the Work
//!   view lists is one the cache has;
//! - **the workspace's clone of the item's repo**, the clone whose `origin` names that repo, as
//!   the Work model reads it;
//! - **the start**, W14's ([`purlis_core::work::start::begin`]) for the window's caller: the
//!   branch named after the issue (`12-fix-the-login-page`), and the link and the closing words
//!   its request's block carries. A start a trigger asked for on a public repo is refused there,
//!   by the forge seam's one check, and listed in the forge-write log (W9); the person's own
//!   press is no trigger.
//!
//! The chat then starts as the picker's does, in a branch folder cut under that name. Its branch
//! is put in a change ([`registered`], W16): one that already holds it, or a new one named after
//! it, never a change of that name the person made for something else (#9505). The chat is then
//! linked to the item in the work link log (`worklinks`). The Changes view's Push of that change
//! hands the closing to the change push ([`closings`]), so the request says `Closes #12` once,
//! however often it is pushed, and the Push hands the sweeper a fresh read of the branch's
//! folder, so the card shows the request at once (`changes::read_after_push`). Once the branch
//! is deleted, the change goes with it while it is still exactly what the start wrote and
//! nothing landed it ([`purlis_core::change::started::let_go`]).

use std::path::{Path, PathBuf};

use purlis_core::change::push::Closing;
use purlis_core::forge::backend::ForgeBackend;
use purlis_core::forge::pr::Repo;
use purlis_core::forge::{Caller, Kind};
use purlis_core::work::cache::{ItemCache, Place};
use purlis_core::work::start::{self, Start};
use purlis_core::work::{Kind as ItemKind, TrackerKey, WorkItem};

/// **The item a chat is started on, and the clone it is cut in.**
#[derive(Debug)]
pub(crate) struct Planned {
    pub start: Start,
    /// The workspace's clone of the item's repo: the folder the branch is cut from.
    pub clone: PathBuf,
    /// That clone's name in the workspace: the member the start's change names ([`registered`]).
    pub repo: String,
    /// The item's title, as the cache holds it: the reason the start's change gives.
    pub title: String,
}

/// The place a forge repo's items are cached under, as the Work model names it.
fn place_of(repo: &Repo) -> Option<Place> {
    match repo.forge.kind {
        Kind::GitHub => Place::github(&repo.forge.host, &repo.path),
        Kind::GitLab => Place::gitlab(&repo.forge.host, &repo.path),
    }
    .ok()
}

/// **Where a chat on item `key` of workspace `ws` starts**, in the project at `root`: the
/// workspace's clone of the item's repo, and W14's start for `caller`. `cache` is this machine's
/// item cache, where the item's title is read; `backend_of` is asked for the repo's backend,
/// which the start asks the repo's visibility of only for a trigger. Nothing is written.
pub(crate) fn planned(
    root: &Path,
    ws: &str,
    key: &str,
    cache: Option<&ItemCache>,
    caller: &Caller,
    backend_of: &dyn Fn(&Repo) -> Box<dyn ForgeBackend>,
) -> Result<Planned, String> {
    let key = TrackerKey::parse(key)?;
    let place = Place::of(&key).ok_or_else(|| {
        format!("{key} is not an item on GitHub or GitLab, so no chat starts on it")
    })?;
    let clones = purlis_core::repos::clones(root, ws).map_err(|why| why.to_string())?;
    let (clone, name, repo) = clones
        .repos
        .iter()
        .filter_map(|clone| {
            let repo = purlis_core::finished::repo_of(root, ws, &clone.name).ok()?;
            (place_of(&repo).as_ref() == Some(&place))
                .then(|| (clone.path.clone(), clone.name.clone(), repo))
        })
        .next()
        .ok_or_else(|| {
            format!(
                "the workspace {ws} has no clone of {}, so there is nowhere to cut a branch for {key}",
                place.as_str()
            )
        })?;
    let item = cached_item(cache, &place, &key)?;
    let start = start::begin(caller, &item, &*backend_of(&repo)).map_err(|why| why.to_string())?;
    Ok(Planned {
        title: item.title.clone(),
        start,
        clone,
        repo: name,
    })
}

/// **The change a chat started on an item works in** (W16, #739): the branch `branch` of clone
/// `repo` of workspace `ws` as a member of a change, so the Changes view's Push opens its request
/// and hands it the start's closing ([`closings`]). Without one, nothing the window offers opens
/// the request a started chat's work goes into.
///
/// - **A change that already has the branch** in that repo answers, and nothing is written: one
///   the person made by hand, or an earlier start's. Its slug is the answer.
/// - **Otherwise a new change named after the branch** (`12-fix-the-login-page`), its reason the
///   item's `title`, made by `by` at `now`, whose one member is the branch: made by the core's
///   own `change create` and `change add` ([`purlis_core::change::cmd`]), as `purlis change`
///   makes one.
/// - **A start never joins a change it did not make** (#9505): a change of that name that does
///   not hold the repo on this branch is refused, whether it holds the repo on another branch or
///   not at all, and so is a record of the workspace that can't be read. Nothing is written over
///   either: joined, the person's change's Push and Land would carry the issue's branch too.
///
/// What it made is noted beside it ([`purlis_core::change::started::record`]): the change goes
/// with its branch only while its record is still byte for byte what this wrote and nothing
/// landed it ([`purlis_core::change::started::let_go`]), so an abandoned start leaves no empty
/// change behind and a person's change, or an edited one, is never deleted. The core has no lock across a record's read and write; `create` refuses a
/// change that is there by then, and an `add` it refuses takes back the change this made.
#[allow(clippy::too_many_arguments)] // The start's own facts, each named at the one call.
pub(crate) fn registered(
    root: &Path,
    ws: &str,
    repo: &str,
    branch: &str,
    title: &str,
    by: &str,
    device: Option<&str>,
    now: jiff::Timestamp,
) -> Result<String, String> {
    use purlis_core::change::{cmd, store};
    let listing = store::read_all(root, ws);
    if let Some(record) = listing.records.iter().find(|record| {
        record
            .members
            .iter()
            .any(|member| member.repo == repo && member.branch == branch)
    }) {
        return Ok(record.change.clone());
    }
    if let Some(unread) = listing.unread {
        return Err(unread.why);
    }
    let slug = branch;
    if let Some((_, why)) = listing.refused.iter().find(|(stem, _)| stem == slug) {
        return Err(format!("the change {slug} can't be read: {why}"));
    }
    if let Some(record) = listing.records.iter().find(|record| record.change == slug) {
        return Err(match record.member(repo) {
            Some(member) => format!(
                "the change {slug} already has {repo} on the branch {}",
                member.branch
            ),
            None => format!("a change named {slug} is already there without {repo} on that branch"),
        });
    }
    let mut said = Vec::new();
    let code = cmd::create(
        root,
        ws,
        slug,
        Some(&one_line(title)),
        by,
        now,
        &mut |line| {
            said.push(line);
        },
    );
    crate::workspaces::ran(code, said)?;
    let mut said = Vec::new();
    let code = cmd::add(root, ws, slug, repo, Some(branch), &[], &mut |line| {
        said.push(line);
    });
    if let Err(why) = crate::workspaces::ran(code, said) {
        // No empty change is left for the Changes view: the one made above is taken back.
        if let Err(left) = store::forget(root, ws, slug) {
            tracing::warn!("purlis: the empty change {slug} a start made was left: {left}");
        }
        return Err(why);
    }
    // What this wrote, so the change goes with its branch only while it is still exactly that.
    // With no device id to name the note's file by, nothing is noted: the change is then kept
    // with its branch, as a person's is.
    let noted = device
        .ok_or_else(|| "this machine has no device id".to_owned())
        .and_then(|device| {
            purlis_core::change::started::record(root, ws, device, slug, repo, branch, now)
        });
    if let Err(why) = noted {
        tracing::warn!(
            "purlis: the change {slug} a start made will be kept with its branch: {why}"
        );
    }
    Ok(slug.to_owned())
}

/// `title` as a change's one-line reason: its lines joined by spaces, and never empty.
fn one_line(title: &str) -> String {
    let line = title.split_whitespace().collect::<Vec<_>>().join(" ");
    if line.is_empty() {
        "work on an item".to_owned()
    } else {
        line.chars().take(purlis_core::change::TEXT_LIMIT).collect()
    }
}

/// Item `key`, as the cache holds it for `place`: what its branch is named after.
fn cached_item(
    cache: Option<&ItemCache>,
    place: &Place,
    key: &TrackerKey,
) -> Result<WorkItem, String> {
    let not_read = || {
        format!(
            "{key} is not in this machine's item cache yet: open the Work view once purlis has read it"
        )
    };
    let held = cache
        .ok_or_else(not_read)?
        .read(place)
        .map_err(|why| why.to_string())?;
    held.items()
        .iter()
        .find(|cached| &cached.key == key)
        .map(purlis_core::work::cache::Cached::work_item)
        .ok_or_else(not_read)
}

/// The repo `key`'s item is in, read from its key alone: `<host>/<path>#<number>`.
fn repo_of_key(key: &TrackerKey) -> Option<Repo> {
    let kind = match key.tracker() {
        "github" => Kind::GitHub,
        "gitlab" => Kind::GitLab,
        _ => return None,
    };
    let (place, _number) = key.locator().rsplit_once('#')?;
    let (host, path) = place.split_once('/')?;
    Some(Repo {
        forge: purlis_core::forge::Forge {
            kind,
            host: host.to_owned(),
        },
        path: path.to_owned(),
    })
}

/// **The closings the window's Push hands the change push** (W14, W15): for each chat of
/// `chats` that the work link log `links` links to an issue, and whose folder is on a branch of
/// a clone of that issue's repo, W14's closing of that issue for that branch. The change push
/// writes each only into the block of the request from that repo and that branch, and only once.
/// `backend_of` is asked for the issue's repo's backend, which the start asks nothing of for the
/// window's caller.
///
/// **Only from a clone of the issue's repo**, as its `origin` names it in the project at `root`
/// (the check [`planned`] makes): a chat linked by hand to an issue of another repo works on a
/// branch whose request is no place to close it, so it hands no closing.
pub(crate) fn closings(
    root: &Path,
    links: &purlis_core::work::log::Fold,
    chats: &[crate::workmodel::OpenChat],
    backend_of: &dyn Fn(&Repo) -> Box<dyn ForgeBackend>,
) -> Vec<Closing> {
    chats
        .iter()
        .filter_map(|chat| {
            let branch = chat.branch.as_deref()?;
            let key = links.chat_link(&chat.id)?;
            let repo = repo_of_key(&key)?;
            let place = place_of(&repo)?;
            let worked_in = Repo::of_clone(root, chat.folder.as_deref()?).ok()?;
            if place_of(&worked_in) != Some(place) {
                return None;
            }
            let item = WorkItem::new(key, ItemKind::Issue, "");
            // The window's caller, as the Push is the person's press. The branch is the one the
            // chat's folder is on, never one worked out again from the item's title.
            let start = start::begin(&Caller::window(), &item, &*backend_of(&repo)).ok()?;
            Some(start.closing(branch))
        })
        .collect()
}

#[cfg(test)]
mod tests;
