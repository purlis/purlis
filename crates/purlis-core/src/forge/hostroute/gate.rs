// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The push gate of a native SSH host's own forge route** (#10267): what every push a chat there
//! makes is held to before any of it leaves the host.
//!
//! 1. It is read as the window reads one ([`crate::heldact::read_update`]): in a quarantine no chat
//!    writes, against what the forge has now, asked with the host's own credential.
//! 2. A push of the default branch, as the forge names it now, is refused: the name the credential
//!    came with may be an old one.
//! 3. **What it would publish is scanned for secrets and personal data**, over the quarantine's
//!    objects, under the project's policy. The chat's own `pre-push` hook makes the same scan in
//!    the chat's clone; this one holds whatever the chat did with its hooks.
//! 4. A push that changes CI files is the person's to let by, and they are asked on their desktop
//!    ([`PushVerdict::OnTheDesktop`]). It is scanned first: a secret is not sent there either.
//!
//! **It fails closed**: a push that cannot be read or scanned is refused, with nothing sent.

use std::collections::{BTreeSet, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use super::credential::{self, HostCredentials};
use crate::diffscan::{self, Stopped};
use crate::forge::confirmed::{address_of, read_with};
use crate::forge::held::{WorkflowTransports, held_forge};
use crate::forge::http::TokenSource;
use crate::forge::pin::{PolicyPin, pinned_forge};
use crate::forge::proxy::listener::{PushGate, PushRead, PushUpdate, PushVerdict};
use crate::forge::proxy::{self, ChatId, CredentialRequest, CredentialSource};
use crate::forge::transport::Transport;
use crate::forge::{Failure, Forge, ForgeError, Kind, accounts};
use crate::forgewire::SecretString;
use crate::heldact::{
    BaseObjects, FromForge, HeldForge, NoClone, ObjectCache, PUSH, PushedUpdate, ReadUpdate,
    Reading, read_update,
};
use crate::mergehold::{Base, HeadSha, Repo};
use crate::secrets::keyring::Secret;

/// The most pushes read at once on this host, by all its chats: each is a `git fetch` and a
/// repository on disk, and a chat can push as fast as it likes.
const MOST_READING: usize = 4;

/// The most repos of a project read ahead of a push at once.
const MOST_AHEAD: usize = 4;

static READING: AtomicUsize = AtomicUsize::new(0);

/// One of the [`MOST_READING`] places, given back when dropped.
struct Place;

impl Place {
    fn take() -> Option<Self> {
        READING
            .try_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                (now < MOST_READING).then_some(now + 1)
            })
            .ok()
            .map(|_| Place)
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        READING.fetch_sub(1, Ordering::AcqRel);
    }
}

/// A repo of the host's credential, as a push to it is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    pub kind: Kind,
    /// As the credential names it, with its port where that is not 443.
    pub host: String,
    pub port: u16,
    pub path: String,
    pub repo_id: u64,
}

/// The forge as the host's credential, and where a quarantine fetches a push's base from.
pub type Sources = (Box<dyn HeldForge>, Box<dyn BaseObjects>);

/// How a repo's [`Sources`] are made, within what is left of the push's one deadline.
pub type Reaches = Arc<dyn Fn(&Served, Duration) -> Result<Sources, String> + Send + Sync>;

/// **The gate of one run's route** on a native host.
#[derive(Clone)]
pub struct HostGate {
    config_root: PathBuf,
    /// The project's id, as its starts name it: whose credential is used.
    project: String,
    /// Where the project is on this host, whose policy the scan runs under.
    root: PathBuf,
    /// The chat's id, for what the policy records.
    chat: String,
    reaches: Reaches,
}

impl HostGate {
    /// The gate whose forge is the real one, over HTTPS, with git's credential helper `exe` (this
    /// binary).
    pub fn new(config_root: &Path, project: &str, root: &Path, chat: &str, exe: &Path) -> Self {
        let (at, whose, exe) = (
            config_root.to_path_buf(),
            project.to_owned(),
            exe.to_owned(),
        );
        Self::reaching(
            config_root,
            project,
            root,
            chat,
            Arc::new(move |served, within| over_https(&at, &whose, &exe, served, within)),
        )
    }

    /// [`Self::new`], with the forge `reaches` gives.
    pub fn reaching(
        config_root: &Path,
        project: &str,
        root: &Path,
        chat: &str,
        reaches: Reaches,
    ) -> Self {
        swept_once(config_root);
        Self {
            config_root: config_root.to_path_buf(),
            project: project.to_owned(),
            root: root.to_path_buf(),
            chat: chat.to_owned(),
            reaches,
        }
    }

    /// Every repo the host's credentials are given for now, but on a forge an administrator pinned.
    fn all_served(&self) -> Result<Vec<Served>, String> {
        let pin = PolicyPin::of(&self.root);
        let held = credential::status_of(&self.config_root, &self.project)?;
        Ok(held
            .into_iter()
            .filter_map(|held| {
                let kind = Kind::parse(&held.kind)?;
                let (host, port) = address_of(&held.host);
                pinned_forge(&pin, &host, port).is_none().then_some(())?;
                Some(held.repos.into_iter().map(move |repo| Served {
                    kind,
                    host: held.host.clone(),
                    port,
                    path: repo.path,
                    repo_id: repo.repo_id,
                }))
            })
            .flatten()
            .collect())
    }

    /// The repo `push` goes to, where the host's credential is given for it now.
    fn served(&self, push: &PushRead) -> Result<Served, String> {
        let held = credential::status_of(&self.config_root, &self.project)?;
        held.into_iter()
            .find_map(|held| {
                let (host, port) = address_of(&held.host);
                if host != push.host || port != push.port {
                    return None;
                }
                let repo = held.repos.into_iter().find(|repo| repo.path == push.repo)?;
                Some(Served {
                    kind: Kind::parse(&held.kind)?,
                    host: held.host,
                    port,
                    path: repo.path,
                    repo_id: repo.repo_id,
                })
            })
            .ok_or_else(|| {
                format!(
                    "this machine holds no credential for {} on {} now",
                    push.repo, push.host
                )
            })
    }

    /// One branch's update: whether it changes CI files, or why it is not sent.
    fn read(
        &self,
        served: &Served,
        repo: &Repo,
        push: &PushRead,
        update: &PushUpdate,
        within: Duration,
    ) -> Result<bool, String> {
        let name = update
            .name
            .strip_prefix("refs/heads/")
            .ok_or("purlis sends pushes of branches only.")?;
        let (Ok(branch), Ok(tip)) = (Base::try_from(name), HeadSha::try_from(update.new.as_str()))
        else {
            return Err("purlis did not send this push: a name it cannot read.".to_owned());
        };
        let (forge, from) = (self.reaches)(served, within)
            .map_err(|why| format!("purlis did not send this push: {why}."))?;
        let one = PushedUpdate {
            branch: &branch,
            tip: &tip,
            old: &update.old,
            fast_forward_only: update.fast_forward_only,
            pack: &push.pack,
        };
        let parent = quarantines(&self.config_root);
        match read_update(&parent, forge.as_ref(), from.as_ref(), repo, &one) {
            Reading::Refuse(why) => Err(why),
            Reading::Clean(read) => self.held(&read, from.as_ref(), &one).map(|()| false),
            Reading::ChangesCi(read) => self.held(&read, from.as_ref(), &one).map(|()| true),
        }
    }

    /// Refuses an update of the default branch, and what [`Self::scan`] refuses.
    fn held(
        &self,
        read: &ReadUpdate,
        from: &dyn BaseObjects,
        update: &PushedUpdate<'_>,
    ) -> Result<(), String> {
        if *update.branch == read.default_branch {
            return Err(format!(
                "purlis did not send this push: {} is the repo's default branch, which no chat \
                 pushes to. Push a branch of your own and open a request.",
                update.branch.as_str()
            ));
        }
        self.scan(read, from, update)
    }

    /// **Refuses an update that would publish a secret or personal data**, as the project's policy
    /// runs each finding's family, or a change to the scan's own allowlist.
    fn scan(
        &self,
        read: &ReadUpdate,
        from: &dyn BaseObjects,
        update: &PushedUpdate<'_>,
    ) -> Result<(), String> {
        let mut scan = read.scanned(from, update).map_err(|why| {
            format!("purlis did not send this push: it could not be scanned for secrets ({why}).")
        })?;
        if scan.changes_the_allowlist {
            return Err(diffscan::PUSH_ALLOWLIST_REFUSAL.trim_end().to_owned());
        }
        let policy = crate::enforcement::in_force(&self.root);
        diffscan::under_policy(&mut scan.refused, &self.root, Some(&self.chat), &policy);
        if scan.refused.is_empty() {
            Ok(())
        } else {
            Err(diffscan::refusal(Stopped::Push, &scan.refused))
        }
    }
}

impl PushGate for HostGate {
    /// Starts the first read of each repo, on a thread of its own: asking the forge which repo it
    /// has there is not the chat's start to wait for. One that cannot be read now is left to its
    /// first push, which says why. Nothing is asked about a repo that is read already, one chat
    /// does this for all of its project's, and only [`MOST_AHEAD`] are read at once.
    fn warm(&self) {
        let gate = self.clone();
        let _ = std::thread::Builder::new()
            .name("object-cache-warm".to_owned())
            .spawn(move || {
                let Some(_ahead) = Ahead::of(&gate.config_root, &gate.project) else {
                    return;
                };
                let mut reading: Vec<Arc<ObjectCache>> = Vec::new();
                for served in gate.all_served().unwrap_or_default() {
                    let cache = cache_of(&gate.config_root, &served);
                    if cache.is_filled() || cache.is_filling() {
                        continue;
                    }
                    loop {
                        reading.retain(|cache| cache.is_filling());
                        if reading.len() < MOST_AHEAD {
                            break;
                        }
                        std::thread::sleep(Duration::from_secs(1));
                    }
                    if let Ok((_, from)) = (gate.reaches)(&served, PUSH) {
                        from.warm();
                        reading.extend(from.cache());
                    }
                }
            });
    }

    fn check(&self, _: &ChatId, push: &PushRead) -> PushVerdict {
        let served = match self.served(push) {
            Ok(served) => served,
            Err(why) => {
                return PushVerdict::Refuse(format!("purlis did not send this push: {why}."));
            }
        };
        let Ok(repo) = Repo::try_from(served.path.as_str()) else {
            return PushVerdict::Refuse(
                "purlis did not send this push: it names no repo it can read.".to_owned(),
            );
        };
        let Some(_place) = Place::take() else {
            return PushVerdict::Refuse(
                "purlis did not send this push: it is reading other pushes now, so try again in \
                 a moment."
                    .to_owned(),
            );
        };
        // One deadline for every fetch of this push, whatever the number of branches it updates.
        let started = Instant::now();
        let mut changes_ci = false;
        for update in &push.updates {
            // A delete publishes nothing.
            if update.new.bytes().all(|b| b == b'0') {
                continue;
            }
            let within = PUSH.saturating_sub(started.elapsed());
            // Every update is read before any answer, so a push one of whose branches holds a
            // secret is refused, never handed to the desktop for another's CI files.
            match self.read(&served, &repo, push, update, within) {
                Ok(ci) => changes_ci |= ci,
                Err(why) => return PushVerdict::Refuse(why),
            }
        }
        if changes_ci {
            PushVerdict::OnTheDesktop
        } else {
            PushVerdict::Forward
        }
    }
}

/// Where a host's quarantines are made: in the folder of its credentials, which chats are held out
/// of ([`crate::machine::FORGE_HOST_DIR`]).
fn quarantines(config_root: &Path) -> PathBuf {
    credential::folder_path(config_root).join(credential::QUARANTINES)
}

/// Removes the quarantines a host that ended mid-push left, before this process makes its first in
/// `config_root`: one host serves a user, so none there is another's.
fn swept_once(config_root: &Path) {
    static SWEPT: Mutex<Option<HashSet<PathBuf>>> = Mutex::new(None);
    let at = quarantines(config_root);
    let mut swept = SWEPT.lock().unwrap_or_else(PoisonError::into_inner);
    if swept.get_or_insert_default().insert(at.clone()) {
        crate::heldact::sweep_quarantines(&at);
    }
}

/// The host's credential for one repo, as a forge call's token: read as each call is made.
struct RepoToken {
    source: HostCredentials,
    request: CredentialRequest,
}

impl TokenSource for RepoToken {
    fn token(&self) -> Result<SecretString, ForgeError> {
        self.source
            .credential_for(&self.request)
            .map(|credential| credential.secret.to_secret_string())
            .map_err(|_| {
                ForgeError::of(
                    Failure::Auth,
                    "this machine holds no credential for this repo now".to_owned(),
                )
            })
    }
}

/// The host has no second credential, and pushes no CI file: a push of one is the desktop's.
struct NoWorkflow;

impl WorkflowTransports for NoWorkflow {
    fn with(&self, _: &Forge, _: &Secret) -> Result<Arc<dyn Transport>, String> {
        Err("a native host sends no CI files".to_owned())
    }
}

/// Refused unless the forge still has at `served`'s path the very repo the credential was given
/// for: another may have been made there since it was renamed or moved.
fn still_the_one(api: &dyn Transport, forge: &Forge, served: &Served) -> Result<(), String> {
    let now = read_with(api, forge, &served.path)?;
    if now.id == served.repo_id {
        Ok(())
    } else {
        Err(format!(
            "{} on {} is another repo now than the one this machine's token was given for",
            served.path, served.host
        ))
    }
}

/// What was read of `served`, kept apart by the forge's own id for it: another repo that comes to
/// have its path is never mixed in.
fn cache_of(config_root: &Path, served: &Served) -> Arc<ObjectCache> {
    let objects = credential::folder_path(config_root).join(credential::OBJECTS);
    ObjectCache::of(
        &objects.join(served.repo_id.to_string()),
        &served.host,
        &served.path,
    )
}

/// The projects whose repos are being read ahead, by where their credential is.
static AHEAD: Mutex<BTreeSet<(PathBuf, String)>> = Mutex::new(BTreeSet::new());

/// A project in [`AHEAD`], taken out when dropped.
struct Ahead((PathBuf, String));

impl Ahead {
    fn of(config_root: &Path, project: &str) -> Option<Self> {
        let one = (config_root.to_path_buf(), project.to_owned());
        let mut ahead = AHEAD.lock().unwrap_or_else(PoisonError::into_inner);
        ahead.insert(one.clone()).then_some(Self(one))
    }
}

impl Drop for Ahead {
    fn drop(&mut self) {
        let mut ahead = AHEAD.lock().unwrap_or_else(PoisonError::into_inner);
        ahead.remove(&self.0);
    }
}

/// The real [`Reaches`].
fn over_https(
    config_root: &Path,
    project: &str,
    exe: &Path,
    served: &Served,
    within: Duration,
) -> Result<Sources, String> {
    let (host, port) = address_of(&served.host);
    let tokens = Arc::new(RepoToken {
        source: HostCredentials::new(config_root, project),
        request: CredentialRequest {
            kind: match served.kind {
                Kind::GitHub => proxy::Kind::GitHub,
                Kind::GitLab => proxy::Kind::GitLab,
            },
            host,
            port,
            repo_id: Some(served.repo_id),
            chat: ChatId::new("purlis"),
            repo: served.path.clone(),
        },
    });
    let forge = Forge {
        kind: served.kind,
        host: served.host.clone(),
    };
    let api = accounts::over_https(&forge, tokens)
        .map_err(|why| format!("it could not reach {}: {why}", served.host))?;
    still_the_one(api.as_ref(), &forge, served)?;
    let helper = super::githelper::helper_for_native_host(exe, config_root, project)
        .ok_or("this machine has no credential helper for git")?;
    let cache = cache_of(config_root, served);
    let leave = credential::leave_to_read(config_root, project, &served.host, served.repo_id);
    let from = FromForge {
        leave: Some(leave),
        url: format!("https://{}/{}.git", served.host, served.path),
        helper: Some(helper),
        cache: Some(cache.for_a_push(within)),
    };
    let held = held_forge(forge, api, Arc::new(NoClone), Arc::new(NoWorkflow), None);
    Ok((held, Box::new(from)))
}

#[cfg(test)]
mod tests;
