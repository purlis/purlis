// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Held acts on the forge route, in the app** (one login, slice K; ADR 0128 D8): what a project's
//! held acts need to read of the forge and the clone ([`purlis_core::heldact::HeldContext`]), the
//! check of a push's objects that decides whether a push goes on ([`CiPushGate`]), and the
//! [`HeldSinks`] that gives each route its project's registry of asks.
//!
//! - **Which chat is which session** is the route's ([`SessionOfRun`]): an ask is raised only by
//!   a chat that is open.
//! - **The forge is read and written as the person**, with the sign-in of the account they chose
//!   for the repo ([`AccountSource`]), never with a chat's sentinel.
//! - **A push's objects are read in a quarantine** of the app's own (`heldact::Quarantine`): a
//!   fresh repository, the base fetched from the forge with the person's credential, the chat's
//!   pack taken in by git, which hashes every object. **One quarantine per push**, kept for its
//!   ask, so the ask, the press and the files the push sends are read from the same objects
//!   ([`Quarantines`]). A push goes on only when [`check_push_vouched`] says it changes no CI file; a
//!   refusal, or an unreadable `ci_config_path`, sends nothing.
//!
//! **Tier** (ADR 0069): the quarantines are Machine, device-bound and rebuildable
//! (`docs/plane-format.md`, "A held CI-file push's quarantine"); the asks are memory only.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::forge::accounts::{self, ForgeAccount};
use purlis_core::forge::confirmed::{self, Admission, ConfirmedRepo, Serving};
use purlis_core::forge::createdbranches::CreatedBranch;
use purlis_core::forge::credential::{
    CredentialError as SourceError, CredentialSource as HostSource, SignedIn,
};
use purlis_core::forge::held::{CredentialTokens, WorkflowTransports, held_forge};
use purlis_core::forge::http::TokenSource;
use purlis_core::forge::proxy::listener::{PushGate, PushRead, PushVerdict};
use purlis_core::forge::proxy::{ChatId, ForgeProxy, HeldSink};
use purlis_core::forge::route::HostScope;
use purlis_core::forge::transport::Transport;
use purlis_core::forge::{Forge, ForgeError};
use purlis_core::forgewire::{ExposeSecret, SecretString};
use purlis_core::heldact::{
    Act, FetchingTrees, Handoff, HeldContext, NoClone, NotAdopted, OwnedWorld, PushCheck,
    Quarantine, Recorded, Requested, TipFiles, Trees, Unavailable, WorkflowCredential,
    check_push_vouched, follow_published, published_as_approved,
};
use purlis_core::mergehold::{Base, HeadSha, Repo, Request};
use purlis_core::secrets::keyring::Secret;

use crate::forgeroute::{ChatSession, HeldSinks, Notices, SessionOfRun, SignInState};
use crate::planes::Held;

/// The most quarantines kept for pushes that wait, in all: each is a repository on disk.
const MOST_KEPT: usize = 16;

/// The most quarantine fetches in flight at once, in all: each is a `git fetch` as the person and a
/// repository on disk, and a chat can push as fast as it likes.
const MOST_FETCHING: usize = 4;

/// A chat's session and the repo a push is of. The quarantines are the app's, so the session names
/// its project too (#10400).
type Key = (ChatSession, String);

/// **The quarantines of the pushes that wait**, by the chat's session and the repo: the push an ask
/// was made from is the push a press reads again.
#[derive(Default)]
pub struct Quarantines {
    kept: Mutex<Vec<(Key, Arc<Quarantine>)>>,
    /// Whose push each kept quarantine was read from, by the same key (#8273).
    pushers: Mutex<Vec<(Key, Arc<Pusher>)>>,
    fetching: AtomicUsize,
}

/// **Whose held push a quarantine was read from** (#8273): the route that checked it and let it
/// through as the chat's own, the chat's clone, and the branch as the route would have recorded
/// it, at the tip the person is asked about. What a press's published commit is recorded and
/// followed by.
pub(crate) struct Pusher {
    pub(crate) proxy: Arc<ForgeProxy>,
    /// The chat's run, as its route names it.
    pub(crate) run: ChatId,
    pub(crate) clone: PathBuf,
    /// Its `tip` is the tip the push was of.
    pub(crate) created: CreatedBranch,
}

/// Where a push was read for: the repo's forge id and the chat's clone of it.
pub(crate) struct PushedAt {
    pub(crate) repo_id: u64,
    pub(crate) clone: PathBuf,
}

/// A place among the [`MOST_FETCHING`], given back when dropped.
struct Fetching<'a>(&'a AtomicUsize);

impl Drop for Fetching<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Quarantines {
    /// A place to fetch in, or `None` when [`MOST_FETCHING`] are fetching already.
    fn begin_fetching(&self) -> Option<Fetching<'_>> {
        self.fetching
            .try_update(Ordering::AcqRel, Ordering::Acquire, |now| {
                (now < MOST_FETCHING).then_some(now + 1)
            })
            .ok()
            .map(|_| Fetching(&self.fetching))
    }

    fn keep(&self, session: &ChatSession, repo: &str, quarantine: Quarantine, pusher: Pusher) {
        let mut kept = self.kept.lock().unwrap_or_else(PoisonError::into_inner);
        let key = (session.clone(), repo.to_ascii_lowercase());
        kept.retain(|(of, _)| *of != key);
        // The oldest goes first, and its repository with it.
        while kept.len() >= MOST_KEPT {
            kept.remove(0);
        }
        kept.push((key.clone(), Arc::new(quarantine)));
        let mut pushers = self.pushers.lock().unwrap_or_else(PoisonError::into_inner);
        pushers.retain(|(of, _)| kept.iter().any(|(still, _)| still == of) && *of != key);
        pushers.push((key, Arc::new(pusher)));
    }

    /// The quarantine of chat `session`'s push to `repo`, and whose push it was.
    fn pushed_from(
        &self,
        session: &ChatSession,
        repo: &str,
    ) -> Option<(Arc<Quarantine>, Arc<Pusher>)> {
        let key = (session.clone(), repo.to_ascii_lowercase());
        let quarantine = self.of(session, repo)?;
        let pusher = self
            .pushers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(of, _)| *of == key)
            .map(|(_, pusher)| pusher.clone())?;
        Some((quarantine, pusher))
    }

    fn of(&self, session: &ChatSession, repo: &str) -> Option<Arc<Quarantine>> {
        let key = (session.clone(), repo.to_ascii_lowercase());
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(of, _)| *of == key)
            .map(|(_, quarantine)| quarantine.clone())
    }

    /// The push of chat `session` to `repo` waits on nobody: its quarantine goes.
    fn release(&self, session: &ChatSession, repo: &str) {
        let key = (session.clone(), repo.to_ascii_lowercase());
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(of, _)| *of != key);
        self.pushers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(of, _)| *of != key);
    }

    /// A chat's session closed: none of its pushes waits.
    pub fn forget(&self, session: &ChatSession) {
        self.kept
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|((of, _), _)| of != session);
        self.pushers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|((of, _), _)| of != session);
    }
}

/// The person's token for one account, read for each request so a renewal is picked up.
struct AccountSource {
    signed_in: SignedIn,
    account: String,
}

impl HostSource for AccountSource {
    fn credential_for(
        &self,
        host: &str,
    ) -> Result<purlis_core::forge::credential::Credential, SourceError> {
        self.signed_in
            .credential_of(host, &self.account, crate::sandboxing::now_secs())
    }
}

/// A token for one request.
struct Fixed(SecretString);

impl TokenSource for Fixed {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(self.0.clone())
    }
}

/// Why a held CI-file push waits: the second sign-in is not made yet.
const NEEDS_SECOND_SIGN_IN: &str = "pushing a CI file needs a second sign-in that grants the \
    workflow permission; press Allow CI files on this ask, or in Settings › You › Accounts, then \
    press again";

/// Why a CI-file push is not offered: GitHub folded `workflow` into the everyday sign-in.
const NOT_OFFERED: &str = "this account's everyday sign-in already holds the workflow permission, \
    so purlis does not push CI files for it: push this one from your own terminal";

/// **Slice G's second token** as the transport of a held CI-file push.
struct WorkflowOver {
    config_root: PathBuf,
    account: ForgeAccount,
}

impl WorkflowCredential for WorkflowOver {
    fn available(&self, _: &str) -> Result<(), Unavailable> {
        Self::said(self.availability())
    }

    fn offered(&self, _: &str) -> Result<(), Unavailable> {
        use accounts::workflow::Availability;
        match self.availability() {
            Availability::NotOffered => Err(Unavailable(NOT_OFFERED.to_owned())),
            _ => Ok(()),
        }
    }

    fn secret(&self, _: &str) -> Result<Secret, Unavailable> {
        use accounts::workflow::{CiPushCredential, Renewing, for_ci_push};
        let scope = HostScope::claim()
            .ok_or_else(|| Unavailable("only the app itself may make this push".to_owned()))?;
        let keyring = accounts::keyring_at(&self.config_root);
        match for_ci_push(
            &scope,
            &self.config_root,
            keyring.as_ref(),
            &self.account,
            &Renewing::by_the_forge(),
        ) {
            Ok(CiPushCredential::Token(token)) => Ok(Secret::new(token.expose_secret().to_owned())),
            Ok(CiPushCredential::NeedsPress) => Err(Unavailable(NEEDS_SECOND_SIGN_IN.to_owned())),
            Ok(CiPushCredential::NotOffered) => Err(Unavailable(NOT_OFFERED.to_owned())),
            // Why it was lost, so the person knows the press is not a mistake of theirs (#8543).
            Ok(CiPushCredential::Ended(why)) => Err(Unavailable(why)),
            Err(why) => Err(Unavailable(why)),
        }
    }

    fn refused(&self, _: &str, refused: &Secret, may_renew: bool) -> Option<Secret> {
        let scope = HostScope::claim()?;
        self.after_refused(&scope, refused, may_renew)
    }
}

impl WorkflowOver {
    /// **What a held CI-file push waits on**, in the words its ask says: the second
    /// sign-in, or a keychain that did not answer. `None` where nothing is waited on: the sign-in
    /// is there, or a push is not offered for this account at all (#8265), whose ask keeps its
    /// Push enabled so the press withdraws it and says why.
    fn waits_on(&self) -> Option<String> {
        // One read of the keychain, which may be the item's value itself.
        match self.availability() {
            accounts::workflow::Availability::NotOffered => None,
            other => Self::said(other).err().map(|Unavailable(said)| said),
        }
    }

    /// Whether a CI-file push can be made for this account, read now.
    fn availability(&self) -> accounts::workflow::Availability {
        let keyring = accounts::keyring_at(&self.config_root);
        accounts::workflow::availability(keyring.as_ref(), &self.account)
    }

    /// [`WorkflowCredential::available`]'s answer for `availability`.
    fn said(availability: accounts::workflow::Availability) -> Result<(), Unavailable> {
        use accounts::workflow::Availability;
        match availability {
            Availability::Ready => Ok(()),
            Availability::NeedsPress => Err(Unavailable(NEEDS_SECOND_SIGN_IN.to_owned())),
            Availability::NotOffered => Err(Unavailable(NOT_OFFERED.to_owned())),
            // Never said as a sign-in not made (#8265): the person made it, and the keychain
            // did not answer this time.
            Availability::Unreadable(why) => Err(Unavailable(format!(
                "{why}; unlock the keychain if it is locked, then press again. If it still \
                 cannot be read, allow CI files again in Settings › You › Accounts"
            ))),
        }
    }

    /// [`WorkflowCredential::refused`] once the host's scope is in hand (#8576): a pair that can
    /// still be renewed is renewed and pushed with once more, and only a dead second token is
    /// deleted, and the window told. Best effort: the ask has ended whatever the keychain says,
    /// and the next push reads the item again. The keychain's words name the item, never the
    /// token.
    fn after_refused(
        &self,
        scope: &HostScope,
        refused: &Secret,
        may_renew: bool,
    ) -> Option<Secret> {
        use accounts::workflow::{AfterRefused, Renewing};
        let keyring = accounts::keyring_at(&self.config_root);
        let renewing = Renewing::by_the_forge();
        match accounts::workflow::refused(
            scope,
            &self.config_root,
            keyring.as_ref(),
            &self.account,
            &refused.to_secret_string(),
            may_renew.then_some(&renewing),
        ) {
            Ok(AfterRefused::PushAgain(token)) => {
                Some(Secret::new(token.expose_secret().to_owned()))
            }
            Ok(AfterRefused::Ended) => None,
            Err(why) => {
                tracing::warn!(account = %self.account.id, "a refused second sign-in stays: {why}");
                None
            }
        }
    }
}

impl WorkflowTransports for WorkflowOver {
    fn with(&self, forge: &Forge, secret: &Secret) -> Result<Arc<dyn Transport>, String> {
        let token = Arc::new(Fixed(secret.to_secret_string()));
        accounts::over_https(forge, token).map_err(|why| why.to_string())
    }
}

/// **The repos the person confirmed for this project's chats**, as the held acts recognise them.
struct RecordedRepos {
    repos: Vec<Repo>,
}

impl Recorded for RecordedRepos {
    fn resolve(&self, _: purlis_core::forge::Kind, id: &str) -> Option<Repo> {
        let id = id.to_ascii_lowercase();
        self.repos
            .iter()
            .find(|repo| repo.as_str().eq_ignore_ascii_case(&id))
            .cloned()
    }

    fn holds(&self, repo: &Repo) -> bool {
        self.repos
            .iter()
            .any(|have| have.as_str().eq_ignore_ascii_case(repo.as_str()))
    }
}

/// A repo served as the person: its confirmed entry, its account and its clone.
#[derive(Clone)]
struct Served {
    repo: ConfirmedRepo,
    account: ForgeAccount,
    clone: PathBuf,
}

/// The one of `candidates` whose path is `path`: none is a refusal, and so is one confirmed on
/// more than one host, which a path alone cannot tell apart.
fn pick(
    candidates: Vec<(ConfirmedRepo, PathBuf)>,
    path: &str,
) -> Result<(ConfirmedRepo, PathBuf), String> {
    let mut named = candidates
        .into_iter()
        .filter(|(have, _)| have.path.eq_ignore_ascii_case(path));
    let Some(first) = named.next() else {
        return Err(format!("{path} is not a repo confirmed for this project"));
    };
    if named.any(|(other, _)| !other.host.eq_ignore_ascii_case(&first.0.host)) {
        return Err(format!(
            "{path} is confirmed on more than one forge, and purlis cannot tell which this is"
        ));
    }
    Ok(first)
}

/// Whether `repo` is the one at `host` and `port`.
fn is_at(repo: &ConfirmedRepo, host: &str, port: u16) -> bool {
    let (bare, at) = confirmed::address_of(&repo.host);
    bare.eq_ignore_ascii_case(host) && at == port
}

/// **What a project's held acts read** ([`HeldContext`]).
pub struct ProjectContext {
    project: PathBuf,
    config_root: PathBuf,
    sessions: Arc<dyn SessionOfRun>,
    quarantines: Arc<Quarantines>,
    /// Where the forge repos' object caches are, which a held push's ask and press fetch the
    /// commit they compare with into (#8243). `None` fetches into the quarantine itself.
    cache_parent: Option<PathBuf>,
    held: std::sync::Weak<Held>,
    /// **The forge as the person, for a test** (J4, #8828): where a test sets it, the repo it
    /// serves, the person's REST reads and the git fetches of a push's base reach the test's fake
    /// forge instead of the forge's own address, with no keyring or sign-in. Everything else the
    /// gate does is what it does for the app.
    #[cfg(test)]
    as_the_person: Option<Arc<AsThePerson>>,
    /// **The project's held acts, for a test** (J4 step 7, #8834): where a test sets it, these
    /// are the held acts the context reads, and the person is there to answer them, in place of
    /// the open project's (`held`, which a test cannot build without the window). The ask is
    /// raised by production's `Handoff` over them; only its window is the test's.
    #[cfg(test)]
    held_acts: Option<Arc<crate::heldacts::HeldActState>>,
}

/// What [`ProjectContext::as_the_person`] stands in for: the repo served, its REST reads as the
/// person, and where a push's base is fetched from.
#[cfg(test)]
struct AsThePerson {
    served: Served,
    transport: Arc<dyn Transport>,
    git_url: String,
}

impl ProjectContext {
    /// The context of project `project`'s held acts, as the app makes it: its reads as the person
    /// are the forge's own.
    fn new(
        project: &Path,
        config_root: PathBuf,
        sessions: Arc<dyn SessionOfRun>,
        quarantines: Arc<Quarantines>,
        cache_parent: Option<PathBuf>,
        held: std::sync::Weak<Held>,
    ) -> Self {
        Self {
            project: project.to_path_buf(),
            config_root,
            sessions,
            quarantines,
            cache_parent,
            held,
            #[cfg(test)]
            as_the_person: None,
            #[cfg(test)]
            held_acts: None,
        }
    }

    /// Chat `session` of this project, as what the app keeps for every project names it.
    fn chat_session(&self, session: u32) -> ChatSession {
        ChatSession::new(&self.project, session)
    }

    /// What [`context_in`] made this of, for a test to read back: the project, the config root,
    /// the object caches' folder and the project held.
    #[cfg(test)]
    pub(crate) fn made_of(&self) -> (PathBuf, PathBuf, Option<PathBuf>, Option<Arc<Held>>) {
        (
            self.project.clone(),
            self.config_root.clone(),
            self.cache_parent.clone(),
            self.held.upgrade(),
        )
    }

    /// Every confirmed repo of the project's clones, with its clone.
    fn candidates(&self) -> Vec<(ConfirmedRepo, PathBuf)> {
        #[cfg(test)]
        if let Some(person) = &self.as_the_person {
            return vec![(person.served.repo.clone(), person.served.clone.clone())];
        }
        crate::forgeroute::prod::clones_of(&self.project)
            .into_iter()
            .flat_map(|clone| {
                confirmed::repos_of_clone(&self.config_root, &clone)
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |repo| (repo, clone.clone()))
            })
            .collect()
    }

    /// **The one repo `repo` is**, served as the person now, as a chat's own route serves it
    /// (`ChatRoute`): the clone trusted and the repo confirmed by its numeric id
    /// ([`confirmed::serves`]), and its chosen account signed in and allowed
    /// ([`confirmed::account_for`]). A path confirmed on more than one forge is refused: a path is
    /// not a repo, and the held acts name a repo by its path alone.
    fn served(&self, repo: &Repo) -> Result<Served, String> {
        #[cfg(test)]
        if let Some(person) = &self.as_the_person {
            return pick(
                vec![(person.served.repo.clone(), person.served.clone.clone())],
                repo.as_str(),
            )
            .map(|_| person.served.clone());
        }
        let (confirmed, clone) = pick(self.candidates(), repo.as_str())?;
        match confirmed::serves(
            &self.config_root,
            &clone,
            confirmed.kind,
            &confirmed.host,
            &confirmed.path,
            confirmed.repo_id,
        )? {
            Admission::Confirmed(_) | Admission::Alias(_) => {}
            Admission::NotConfirmed => {
                return Err(format!(
                    "{} is not confirmed for this project's clone now",
                    repo.as_str()
                ));
            }
        }
        let listed = accounts::listed(&self.config_root)?;
        match confirmed::account_for(&self.config_root, &confirmed, &listed) {
            Serving::Account(account) => Ok(Served {
                repo: confirmed,
                account,
                clone,
            }),
            _ => Err("the account chosen for this repo cannot serve it now".to_owned()),
        }
    }

    /// The forge as the person, for `repo`, reading a push's files from `quarantine` where there
    /// is one.
    fn forge_of(
        &self,
        served: &Served,
        quarantine: Option<&Quarantine>,
        session: Option<u32>,
    ) -> Result<(Box<dyn purlis_core::heldact::HeldForge>, ForgeAccount), String> {
        let account = served.account.clone();
        let forge = Forge {
            kind: account.kind,
            host: account.host.clone(),
        };
        let person = self.person(&forge, &account)?;
        let files: Arc<dyn TipFiles> = match quarantine {
            Some(quarantine) => Arc::new(quarantine.trees()),
            None => Arc::new(NoClone),
        };
        let workflow = Arc::new(WorkflowOver {
            config_root: self.config_root.clone(),
            account: account.clone(),
        });
        // The chat's id as its forge calls name it (`Caller::chat`), for the forge-write log.
        let chat = session.map(|session| session.to_string());
        Ok((held_forge(forge, person, files, workflow, chat), account))
    }

    /// The forge's REST API as `account`, its token checked.
    fn person(&self, forge: &Forge, account: &ForgeAccount) -> Result<Arc<dyn Transport>, String> {
        #[cfg(test)]
        if let Some(person) = &self.as_the_person {
            return Ok(person.transport.clone());
        }
        let scope = HostScope::claim()
            .ok_or_else(|| "only the app itself acts as the person".to_owned())?;
        let tokens = Arc::new(CredentialTokens::new(
            &account.host,
            Arc::new(AccountSource {
                signed_in: SignedIn::new(&scope, &self.config_root),
                account: account.id.clone(),
            }),
        ));
        crate::forgeaccounts::token_check(forge, tokens)
            .map_err(|why| format!("purlis could not reach {}: {why}", account.host))
    }
}

/// Nobody's session: for a read made outside a chat's run.
struct NoSessions;

impl SessionOfRun for NoSessions {
    fn session(&self, _: &str) -> Option<ChatSession> {
        None
    }

    fn is_open(&self, _: &ChatSession) -> bool {
        false
    }
}

/// **The tip of `branch` in the repo `repo_id` at `host` as the forge shows it to the person
/// now** (ADR 0128, amended 2026-11-23): what Let this chat push records as the branch's tip.
/// Read with the sign-in of the account the person chose for the repo, never a chat's, and only
/// for a repo the project confirmed **by the numeric id the ask was raised at**, so a repo made
/// again under the name is not the one the person was asked about. A branch the forge no longer
/// has is an error, not a tip.
pub fn branch_tip_as_the_person(
    project: &Path,
    config_root: &Path,
    host: &str,
    repo_path: &str,
    repo_id: u64,
    branch: &str,
) -> Result<String, String> {
    let context = ProjectContext::new(
        project,
        config_root.to_owned(),
        Arc::new(NoSessions),
        Arc::new(Quarantines::default()),
        None,
        std::sync::Weak::new(),
    );
    let repo = Repo::try_from(repo_path).map_err(|_| format!("{repo_path} is not a repo name"))?;
    let base = Base::try_from(branch).map_err(|_| format!("{branch} is not a branch name"))?;
    let served = context.served(&repo)?;
    if !confirmed::address_of(&served.repo.host)
        .0
        .eq_ignore_ascii_case(host)
        || served.repo.repo_id != repo_id
    {
        return Err(format!(
            "{repo_path} is not the repo this ask was raised for, so no branch of it is recorded"
        ));
    }
    let (forge, _) = context.forge_of(&served, None, None)?;
    match forge.branch_tip(&repo, &base)? {
        Some(tip) => Ok(tip.as_str().to_owned()),
        None => Err(format!(
            "{branch} is not on {repo_path} any more, so there is nothing to record"
        )),
    }
}

impl HeldContext for ProjectContext {
    fn session(&self, chat: &ChatId) -> Option<u32> {
        self.sessions
            .session(chat.as_str())
            .map(|session| session.number())
    }

    /// The person's window is this app's: where it holds the project, a person can answer.
    fn attended(&self) -> bool {
        #[cfg(test)]
        if self.held_acts.is_some() {
            return true;
        }
        self.held.upgrade().is_some()
    }

    fn now(&self) -> u64 {
        crate::sandboxing::now_secs()
    }

    fn world(&self, session: u32, repo: &Repo) -> Result<OwnedWorld, String> {
        // At the ask and again at each press: a chat that has closed is nobody's to act for.
        let chat = self.chat_session(session);
        if !self.sessions.is_open(&chat) {
            return Err("this chat is not open".to_owned());
        }
        let served = self.served(repo)?;
        let quarantine = self.quarantines.of(&chat, repo.as_str());
        let (forge, account) = self.forge_of(&served, quarantine.as_deref(), Some(session))?;
        let trees: Arc<dyn Trees> = match &quarantine {
            // The ask and the press read the default branch's tip again: where main moved since
            // the push was read, that commit is fetched with the route's own credential (#8243).
            Some(quarantine) => match self.compare_source(&served) {
                Ok(from) => Arc::new(FetchingTrees::new(quarantine.clone(), Box::new(from))),
                Err(why) => {
                    tracing::warn!(repo = %repo.as_str(), "a held push fetches nothing more: {why}");
                    Arc::new(quarantine.trees())
                }
            },
            None => Arc::new(NoClone),
        };
        let recorded: Vec<Repo> = self
            .candidates()
            .iter()
            .filter_map(|(have, _)| Repo::try_from(have.path.as_str()).ok())
            .collect();
        Ok(OwnedWorld {
            forge: Arc::from(forge),
            trees,
            workflow: Arc::new(WorkflowOver {
                config_root: self.config_root.clone(),
                account,
            }),
            recorded: Arc::new(RecordedRepos { repos: recorded }),
        })
    }

    fn merge(&self, chat: &ChatId, request: &Request) -> String {
        let Some(session) = self.session(chat) else {
            return "purlis did not hold this merge: this chat is not open.".to_owned();
        };
        let Some(cwd) = request
            .repo
            .as_ref()
            .and_then(|repo| self.served(repo).ok())
            .map(|served| served.clone)
        else {
            return "purlis did not hold this merge: it names no repo of this project.".to_owned();
        };
        let ask = purlis_core::hookwire::MergeAsk {
            chat: session,
            request: request.clone(),
            cwd: cwd.display().to_string(),
        };
        crate::mergeholds::route_said(request, &crate::mergeholds::handed(&self.held, &ask))
    }

    /// **The chat's branch follows the commit the person's press published** (#8273), where it
    /// is the push approved, read in the push's own quarantine. Its quarantine goes after.
    fn pushed(&self, session: u32, act: &Act, published: &HeadSha) -> Option<String> {
        let Act::CiPush {
            repo, branch, tip, ..
        } = act
        else {
            return None;
        };
        let chat = self.chat_session(session);
        let said = match self.quarantines.pushed_from(&chat, repo.as_str()) {
            None => NotAdopted::NotApproved(
                "purlis no longer holds what the push was read from".to_owned(),
            )
            .to_string(),
            Some((quarantine, pusher)) => match self
                .served(repo)
                .and_then(|served| self.compare_source(&served))
            {
                Ok(from) => follow_held_push(&quarantine, &pusher, &from, branch, tip, published),
                Err(why) => NotAdopted::NotApproved(format!(
                    "it could not reach the forge to read that commit ({why})"
                ))
                .to_string(),
            },
        };
        self.quarantines.release(&chat, repo.as_str());
        Some(said)
    }
}

/// **The chat's branch brought to `published`**, the commit the person's press of `pusher`'s push
/// of `tip` to `branch` published, and the sentence of what was done (#8273):
///
/// 1. it is the push approved, read in `quarantine` once fetched there by `from`: the tip's tree,
///    on the tip's history ([`published_as_approved`]). Otherwise nothing is recorded or moved.
/// 2. it is recorded as the chat's own tip on the branch, as the route records a push it let
///    through ([`ForgeProxy::confirm_held_push`]): the chat's next push and update-branch, and
///    those of the chat that dispatched it, start from it.
/// 3. the chat's branch moves to it from `tip`, keeping its working tree ([`follow_published`]).
pub(crate) fn follow_held_push(
    quarantine: &Quarantine,
    pusher: &Pusher,
    from: &dyn purlis_core::heldact::BaseObjects,
    branch: &Base,
    tip: &HeadSha,
    published: &HeadSha,
) -> String {
    if pusher.created.branch != branch.as_str() || pusher.created.tip != tip.as_str() {
        return NotAdopted::NotApproved(
            "the push it holds is not the one the person approved".to_owned(),
        )
        .to_string();
    }
    if let Err(why) = published_as_approved(quarantine, from, tip, published) {
        tracing::warn!(branch = %branch.as_str(), "a published CI-file push is not followed: {why}");
        return why.to_string();
    }
    pusher.proxy.confirm_held_push(
        &pusher.run,
        &[CreatedBranch {
            tip: published.as_str().to_owned(),
            ..pusher.created.clone()
        }],
    );
    match follow_published(quarantine, &pusher.clone, branch, tip, published) {
        Ok(_) => format!(
            "The chat's {} is at {} now, as on the forge, so it pushes on from there.",
            branch.as_str(),
            &published.as_str()[..12]
        ),
        Err(why) => why.to_string(),
    }
}

/// **The check of a push's objects** (ADR 0128 D8.3), made before the listener sends a push on.
pub struct CiPushGate {
    context: Arc<ProjectContext>,
    proxy: Arc<ForgeProxy>,
    quarantines: Arc<Quarantines>,
    parent: PathBuf,
    /// Where the forge repos' object caches are: the machine's data folder, which no chat reads or
    /// writes. `None` where the machine has none, and a push then fetches into its quarantine.
    cache_parent: Option<PathBuf>,
}

impl CiPushGate {
    /// The object cache of the repo `served` names.
    fn cache_of(&self, served: &Served) -> Option<Arc<purlis_core::heldact::ObjectCache>> {
        let parent = self.cache_parent.as_ref()?;
        Some(purlis_core::heldact::ObjectCache::of(
            parent,
            &served.repo.host,
            &served.repo.path,
        ))
    }

    fn refuse(why: impl Into<String>) -> PushVerdict {
        PushVerdict::Refuse(why.into())
    }
}

impl PushGate for CiPushGate {
    /// Starts the first fill of the object cache of each repo this project confirms, on a thread
    /// of the app's own: signing in and reading the keyring are not the chat's start to wait for.
    /// A repo that cannot be served now is left to its first push, which says why.
    fn warm(&self) {
        if self.cache_parent.is_none() {
            return;
        }
        let (context, cache_parent) = (self.context.clone(), self.cache_parent.clone());
        let gate = CiPushGate {
            context,
            proxy: self.proxy.clone(),
            quarantines: self.quarantines.clone(),
            parent: self.parent.clone(),
            cache_parent,
        };
        let _ = std::thread::Builder::new()
            .name("object-cache-warm".to_owned())
            .spawn(move || {
                for (confirmed, _) in gate.context.candidates() {
                    let Ok(repo) = Repo::try_from(confirmed.path.as_str()) else {
                        continue;
                    };
                    let Ok(served) = gate.context.served(&repo) else {
                        continue;
                    };
                    let url = format!("https://{}/{}.git", served.repo.host, served.repo.path);
                    let Ok(from) = gate.context.fetch_source(&served, &url) else {
                        continue;
                    };
                    purlis_core::heldact::FromForge {
                        cache: gate
                            .cache_of(&served)
                            .map(|cache| cache.for_a_push(purlis_core::heldact::PUSH)),
                        ..from
                    }
                    .warm();
                }
            });
    }

    fn check(&self, chat: &ChatId, push: &PushRead) -> PushVerdict {
        let Some(session) = self.context.session(chat) else {
            return Self::refuse("purlis did not send this push: this chat is not open.");
        };
        let Ok(repo) = Repo::try_from(push.repo.as_str()) else {
            return Self::refuse("purlis did not send this push: it names no repo it can read.");
        };
        let served = match self.context.served(&repo) {
            Ok(served) => served,
            Err(why) => return Self::refuse(format!("purlis did not send this push: {why}.")),
        };
        // The repo is the one at this host and port, never only at this path: a path confirmed on
        // GitHub is not the repo of the same path on GitLab, whose CI files are other files.
        if !is_at(&served.repo, &push.host, push.port) {
            return Self::refuse(
                "purlis did not send this push: its repo is not the one confirmed at that address.",
            );
        }
        let Some(_fetching) = self.quarantines.begin_fetching() else {
            return Self::refuse(
                "purlis did not send this push: it is reading other pushes now, so try again in a moment.",
            );
        };
        let url = format!("https://{}/{}.git", served.repo.host, served.repo.path);
        let sources = |budget: std::time::Duration| -> Result<Sources, String> {
            let (forge, _) = self.context.forge_of(&served, None, None)?;
            // Each push fetches what changed since the last into the repo's own cache, all its
            // fetches within one deadline (inside the listener's connection total).
            let from = purlis_core::heldact::FromForge {
                cache: self.cache_of(&served).map(|cache| cache.for_a_push(budget)),
                ..self.context.fetch_source(&served, &url)?
            };
            Ok((forge, Box::new(from)))
        };
        let at = PushedAt {
            repo_id: served.repo.repo_id,
            clone: served.clone.clone(),
        };
        self.read_push(chat, session, &repo, push, &at, &sources)
    }
}

/// The forge as the person, and where a quarantine fetches the push's base from, for one update.
type Sources = (
    Box<dyn purlis_core::heldact::HeldForge>,
    Box<dyn purlis_core::heldact::BaseObjects>,
);

impl CiPushGate {
    /// **Every branch update of `push`, each read by [`Self::read_update`]** against the forge
    /// `sources` gives for it, as [`PushGate::check`] reads them once the push's repo is known:
    /// the first refusal answers for the whole push.
    fn read_push(
        &self,
        chat: &ChatId,
        session: u32,
        repo: &Repo,
        push: &PushRead,
        at: &PushedAt,
        sources: &dyn Fn(std::time::Duration) -> Result<Sources, String>,
    ) -> PushVerdict {
        // One deadline for every fetch of this push, whatever the number of branches it updates.
        let started = std::time::Instant::now();
        for update in &push.updates {
            let budget = purlis_core::heldact::PUSH.saturating_sub(started.elapsed());
            // A delete moves no file; a tag or another ref is not a branch the policy lets by.
            let created = update.old.bytes().all(|b| b == b'0');
            if update.new.bytes().all(|b| b == b'0') {
                continue;
            }
            let Some(name) = update.name.strip_prefix("refs/heads/") else {
                return Self::refuse("purlis sends pushes of branches only.");
            };
            let (Ok(branch), Ok(tip)) =
                (Base::try_from(name), HeadSha::try_from(update.new.as_str()))
            else {
                return Self::refuse("purlis did not send this push: a name it cannot read.");
            };
            let (forge, from) = match sources(budget) {
                Ok(made) => made,
                Err(why) => return Self::refuse(format!("purlis did not send this push: {why}.")),
            };
            let one = Update {
                branch,
                tip,
                old: &update.old,
                created,
                fast_forward_only: update.fast_forward_only,
                pack: &push.pack,
                host: &push.host,
                repo_path: &push.repo,
                at,
            };
            if let Err(verdict) =
                self.read_update(chat, session, forge.as_ref(), from.as_ref(), repo, &one)
            {
                return verdict;
            }
        }
        PushVerdict::Forward
    }
}

/// One branch's update of a push, as the gate reads it.
struct Update<'a> {
    branch: Base,
    tip: HeadSha,
    /// The tip the push says the branch starts from (all zeros where it makes the branch).
    old: &'a str,
    created: bool,
    /// The chat holds the branch by the person's Allow, so the push must be a fast-forward of the
    /// branch's tip on the forge (floor item 6 of ADR 0125's 2026-11-27 amendment; #7841).
    fast_forward_only: bool,
    pack: &'a [u8],
    /// The host and the repo's path as the route names them, which its record of a branch is
    /// keyed by.
    host: &'a str,
    repo_path: &'a str,
    at: &'a PushedAt,
}

impl CiPushGate {
    /// **One branch's update, read against what the forge has now** (ADR 0128 D8.3). The branch's
    /// base is its tip on the forge, and the push must start from it. The CI files it changes are
    /// those that differ from `against`, **the default branch's tip now**, for a branch the push
    /// makes as for one that is there; for one that is there, less what the branch had on the forge
    /// already (`already`, its old tip), so a file the push leaves as it was is no change of its
    /// own. `Err` is the verdict to answer with: a refusal, or the held act's ask.
    fn read_update(
        &self,
        chat: &ChatId,
        session: u32,
        forge: &dyn purlis_core::heldact::HeldForge,
        from: &dyn purlis_core::heldact::BaseObjects,
        repo: &Repo,
        update: &Update<'_>,
    ) -> Result<(), PushVerdict> {
        let Update {
            branch,
            tip,
            old,
            created,
            fast_forward_only,
            pack,
            host,
            repo_path,
            at,
        } = update;
        let created = *created;
        let refuse = |why: String| {
            Err(Self::refuse(format!(
                "purlis did not send this push: {why}"
            )))
        };
        // The base is the branch's tip on the forge, and the push must start from it: a push
        // that names another old tip is not the push whose diff is read here. A new branch's
        // base is the default branch's.
        // The default branch's name, as the forge said it with its tip: what a push that only
        // lacks its newer CI files is told to merge (#8377).
        let mut default_name = None;
        let base = match (created, forge.branch_tip(repo, branch)) {
            (false, Ok(Some(base))) if base.as_str().eq_ignore_ascii_case(old) => base,
            (false, Ok(_)) => {
                return refuse("its branch is not at the commit the push starts from.".to_owned());
            }
            (true, Ok(Some(_))) => {
                return refuse("it makes a branch that is there already.".to_owned());
            }
            (true, Ok(None)) => match forge.default_branch(repo) {
                Ok((name, base)) => {
                    default_name = Some(name);
                    base
                }
                Err(why) => {
                    return refuse(format!("it could not read the default branch ({why})."));
                }
            },
            (_, Err(why)) => {
                return refuse(format!("it could not read the branch ({why})."));
            }
        };
        // An unreadable `ci_config_path` is a refusal, never a push let through.
        let config = match forge.ci_config_path(repo) {
            Ok(config) => config,
            Err(why) => {
                return refuse(format!("it could not read where the CI files are ({why})."));
            }
        };
        let quarantine = match Quarantine::open(&self.parent, &base, from) {
            Ok(quarantine) => quarantine,
            Err(why) => return refuse(format!("it could not read the base ({why}).")),
        };
        // The default branch's tip now: what a new branch's base is, and what a branch that is
        // there is read against, which a push over it (a rebase) holds only by reference: its
        // commits are read in too.
        let default_tip = if created {
            base.clone()
        } else {
            match forge.default_branch(repo) {
                Ok((name, default_tip)) => {
                    default_name = Some(name);
                    default_tip
                }
                Err(why) => {
                    return refuse(format!("it could not read the default branch ({why})."));
                }
            }
        };
        if !created && let Err(why) = quarantine.also_have(from, &default_tip) {
            return refuse(format!(
                "it could not read the default branch's commits ({why})."
            ));
        }
        // A thin pack may be built on any branch the forge advertises (an integration branch a
        // task branch is cut from), and a push may send no new objects at all (an empty pack) when
        // its tip is already in the repo: either way the advertised tips are fetched, and only if
        // the pack needs them. A tip that is in none of them is refused, whatever the forge
        // resolves by id (a fork's commit, a dangling one).
        if let Err(why) = quarantine.take_in_known(pack, tip, &base, from) {
            return refuse(format!("git did not take its objects in ({why})."));
        }
        // **No force push onto a branch that was someone else's** (floor item 6 of ADR 0125's
        // 2026-11-27 amendment; #7841): a branch the chat holds by the person's Allow moves only
        // forward. The new tip must descend from the branch's tip on the forge, read as the
        // person just now, by git over the forge's objects and the push's own. Refused with no
        // ask: no level or press reaches the floor.
        if *fast_forward_only && !created {
            match quarantine.descends(&base, tip) {
                Ok(true) => {}
                Ok(false) => {
                    return refuse(format!(
                        "{} was not this chat's before the person let it push it, so it may only \
                         add to the branch's history, and this push replaces it. Fetch the \
                         branch, put your commits on top of it, and push again.",
                        branch.as_str()
                    ));
                }
                Err(why) => {
                    return refuse(format!(
                        "it could not tell whether it only adds to {} ({why}).",
                        branch.as_str()
                    ));
                }
            }
        }
        let already = (!created).then_some(&base);
        // A CI file the push holds as a protected branch it merged has it on the forge now (an
        // integration branch a merge of the default branch was made into) is no change of its own
        // (#8588), where one such branch holds them all (#8715). The forge's protected branches
        // are read only for a push that would otherwise be held or refused.
        let checked = check_push_vouched(
            forge.kind(),
            config.as_deref(),
            &quarantine,
            &default_tip,
            already,
            tip,
            || forge.protected_tips(repo),
        );
        match checked {
            PushCheck::NoCiFiles => Ok(()),
            PushCheck::Refuse(why) => refuse(why),
            // Only the default branch moved since this branch merged it: nothing of the branch's
            // own is judged, so nobody is asked and no second sign-in is named (#8377). Not sent
            // either: the merge the sentence names clears it.
            PushCheck::BehindDefault(files) => {
                let default = default_name.as_ref().map_or("", |name| name.as_str());
                Err(Self::refuse(purlis_core::heldact::behind_default_said(
                    default, &files,
                )))
            }
            PushCheck::CannotCheck(why) => {
                Err(Self::refuse(purlis_core::heldact::cannot_check_said(&why)))
            }
            PushCheck::Hold(_) => {
                // The ask is made from the quarantine this push was read in, and the press
                // reads the same one again.
                // Whose push it is, as the route would have recorded it had it gone on: what the
                // commit the press publishes is recorded and followed by (#8273).
                let pusher = Pusher {
                    proxy: self.proxy.clone(),
                    run: chat.clone(),
                    clone: at.clone.clone(),
                    created: CreatedBranch {
                        host: (*host).to_owned(),
                        repo: repo_path.to_ascii_lowercase(),
                        repo_id: Some(at.repo_id),
                        branch: branch.as_str().to_owned(),
                        tip: tip.as_str().to_owned(),
                        fast_forward_only: *fast_forward_only,
                    },
                };
                let kept_as = self.context.chat_session(session);
                self.quarantines
                    .keep(&kept_as, repo.as_str(), quarantine, pusher);
                let asked = Requested::CiPush {
                    repo: repo.clone(),
                    branch: branch.clone(),
                    tip: tip.clone(),
                };
                let said = self.proxy.hand_over(chat, &asked);
                // An ask nobody waits on (withdrawn, refused, or no sink to raise it) keeps no
                // quarantine until the chat closes.
                if !self.context.waits_in(session, repo) {
                    self.quarantines.release(&kept_as, repo.as_str());
                }
                Err(match said {
                    Some(said) => PushVerdict::Held(said),
                    None => Self::refuse(
                        "purlis did not send this push: it changes CI files, and held acts are not on here.",
                    ),
                })
            }
        }
    }
}

impl ProjectContext {
    /// **The second sign-in a held CI-file push of `repo` waits on** (#8265), read now: the
    /// account the person chose for the repo, where it is GitHub's and its sign-in that allows
    /// CI files cannot be had. `None` where it can, or where the repo is not served now (the
    /// press says why).
    fn ci_sign_in(&self, repo: &Repo) -> Option<crate::heldacts::HeldCiSignIn> {
        let served = self.served(repo).ok()?;
        if served.account.kind != purlis_core::forge::Kind::GitHub {
            return None;
        }
        let over = WorkflowOver {
            config_root: self.config_root.clone(),
            account: served.account.clone(),
        };
        let said = over.waits_on()?;
        Some(crate::heldacts::HeldCiSignIn {
            account_id: served.account.id,
            login: served.account.login,
            host: served.account.host,
            said,
        })
    }

    /// Where a held push's ask or press fetches a commit it compares with: the repo's object cache
    /// (as a push does), within one push's time.
    fn compare_source(&self, served: &Served) -> Result<purlis_core::heldact::FromForge, String> {
        let url = format!("https://{}/{}.git", served.repo.host, served.repo.path);
        let cache = self.cache_parent.as_ref().map(|parent| {
            purlis_core::heldact::ObjectCache::of(parent, &served.repo.host, &served.repo.path)
                .for_a_push(purlis_core::heldact::PUSH)
        });
        Ok(purlis_core::heldact::FromForge {
            cache,
            ..self.fetch_source(served, &url)?
        })
    }

    /// Whether a held act of chat `session` in `repo` waits on the person in this project.
    fn waits_in(&self, session: u32, repo: &Repo) -> bool {
        #[cfg(test)]
        if let Some(held_acts) = &self.held_acts {
            return held_acts.waits_in(session, repo.as_str());
        }
        self.held
            .upgrade()
            .is_some_and(|held| held.held_acts().waits_in(session, repo.as_str()))
    }

    /// Where a quarantine fetches its base from: the repo's own address, with the person's
    /// credential for that host and no other, given to git by the app's own credential helper,
    /// which reads it from the keyring and answers git's pipe. The token is in no file.
    fn fetch_source(
        &self,
        served: &Served,
        url: &str,
    ) -> Result<purlis_core::heldact::FromForge, String> {
        #[cfg(test)]
        if let Some(person) = &self.as_the_person {
            return Ok(purlis_core::heldact::FromForge {
                url: person.git_url.clone(),
                helper: None,
                cache: None,
            });
        }
        let scope = HostScope::claim()
            .ok_or_else(|| "only the app itself acts as the person".to_owned())?;
        // A sign-in about to expire is renewed here, as the helper never renews: it reads what the
        // keyring item then holds.
        SignedIn::new(&scope, &self.config_root)
            .credential_of(
                &served.account.host,
                &served.account.id,
                crate::sandboxing::now_secs(),
            )
            .map_err(|why| why.to_string())?;
        let exe = std::env::current_exe().map_err(|why| why.to_string())?;
        let helper = purlis_core::forge::gitcredential::helper_for_account(
            &scope,
            &exe,
            &self.config_root,
            &served.account,
        )
        .ok_or_else(|| "purlis has no credential helper for this account".to_owned())?;
        Ok(purlis_core::heldact::FromForge {
            url: url.to_owned(),
            helper: Some(helper),
            cache: None,
        })
    }
}

/// **The project's held acts, for each route** ([`HeldSinks`]): the registry of the project the
/// app holds, with a context that reads the forge as the person.
pub struct AppHeldSinks {
    app: tauri::AppHandle,
    quarantines: Arc<Quarantines>,
    parent: PathBuf,
    cache_parent: Option<PathBuf>,
}

impl AppHeldSinks {
    pub fn new(app: tauri::AppHandle, parent: PathBuf, cache_parent: Option<PathBuf>) -> Self {
        // A quarantine an earlier app left (it ended without dropping them) is gone before a
        // new one is made: the one-per-user lock means none belongs to a live app.
        purlis_core::heldact::sweep_quarantines(&parent);
        // The folder exists from the start, so a native Linux read denial (which applies to a path
        // that is there) has one to apply to before the first push makes a cache in it.
        if let Some(folder) = &cache_parent {
            let _ = std::fs::create_dir_all(folder);
        }
        Self {
            app,
            quarantines: Arc::new(Quarantines::default()),
            parent,
            cache_parent,
        }
    }

    /// The project the window holds at `project`, and its held acts' context, put in place
    /// ([`context_in`]): `None` where the window holds no such project, or there is no config
    /// root.
    fn context_of(
        &self,
        project: &Path,
        sessions: Arc<dyn SessionOfRun>,
    ) -> Option<(Arc<Held>, Arc<ProjectContext>)> {
        use tauri::Manager as _;
        let held = self.app.state::<crate::planes::Planes>().held_at(project)?;
        let config_root = purlis_core::machine::config_root()?;
        let context = context_in(
            &held,
            project,
            config_root,
            sessions,
            self.quarantines.clone(),
            self.cache_parent.clone(),
        );
        Some((held, context))
    }
}

/// **The context of project `held`'s held acts, put in place** ([`AppHeldSinks::context_of`]):
/// made for `project` under `config_root`, with its chats' `sessions`, the app's `quarantines` and
/// its object caches under `cache_parent`, and linked to `held` (whose window answers its asks).
/// From now on the project's held acts read it, and read through it the second sign-in a held
/// CI-file push waits on.
pub(crate) fn context_in(
    held: &Arc<Held>,
    project: &Path,
    config_root: PathBuf,
    sessions: Arc<dyn SessionOfRun>,
    quarantines: Arc<Quarantines>,
    cache_parent: Option<PathBuf>,
) -> Arc<ProjectContext> {
    let context = Arc::new(ProjectContext::new(
        project,
        config_root,
        sessions,
        quarantines,
        cache_parent,
        Arc::downgrade(held),
    ));
    held.held_acts().set_context(context.clone());
    let reads = context.clone();
    held.held_acts()
        .set_sign_in_check(Arc::new(move |repo: &Repo| reads.ci_sign_in(repo)));
    context
}

/// **What waits of the merge of request `number` of `repo` on the forge at `host` and `port`, in
/// the project at `project`** (#9444): [`AppHeldSinks::merge_waits`], read from the window's
/// [`crate::planes::Planes`]. Where the project is not open, only a request kept as in a merge
/// queue waits (#9491). The journey test of
/// the route's retarget refusal drives this, through a route and the plane's own merge holds
/// (#9463).
pub(crate) fn merge_waits_in(
    planes: &crate::planes::Planes,
    project: &Path,
    host: &str,
    port: u16,
    repo: &str,
    number: u64,
) -> Option<purlis_core::forge::proxy::MergeWaits> {
    match planes.held_at(project) {
        Some(held) => crate::mergeholds::waits_in(&*held, host, port, repo, number),
        None => planes.queued_merges().and_then(|store| {
            crate::mergeholds::kept_queued(store, project, host, port, repo, number)
        }),
    }
}

impl HeldSinks for AppHeldSinks {
    fn sink(&self, project: &Path, sessions: Arc<dyn SessionOfRun>) -> Option<Box<dyn HeldSink>> {
        let (held, _) = self.context_of(project, sessions)?;
        sink_of(&held)
    }

    fn forget(&self, session: &ChatSession) {
        self.quarantines.forget(session);
    }

    fn floors(
        &self,
        project: &Path,
        chat: &str,
        chain: Option<&str>,
    ) -> purlis_core::forge::mergestance::ChatFloors {
        use tauri::Manager as _;
        match self.app.state::<crate::planes::Planes>().held_at(project) {
            Some(held) => held.chats().route_floors(chat, chain),
            None => purlis_core::forge::mergestance::ChatFloors::fixed(chain),
        }
    }

    fn merge_waits(
        &self,
        project: &Path,
        host: &str,
        port: u16,
        repo: &str,
        number: u64,
    ) -> Option<purlis_core::forge::proxy::MergeWaits> {
        use tauri::Manager as _;
        merge_waits_in(
            &self.app.state::<crate::planes::Planes>(),
            project,
            host,
            port,
            repo,
            number,
        )
    }

    fn push_gate(
        &self,
        project: &Path,
        sessions: Arc<dyn SessionOfRun>,
        proxy: Arc<ForgeProxy>,
    ) -> Option<Arc<dyn PushGate>> {
        let (_, context) = self.context_of(project, sessions)?;
        Some(Arc::new(CiPushGate {
            context,
            proxy,
            quarantines: self.quarantines.clone(),
            parent: self.parent.clone(),
            cache_parent: self.cache_parent.clone(),
        }))
    }
}

/// **The forge route's sink for project `held`'s held acts**, over its registry and the context
/// last set on it: `None` until one is.
/// Each ask it raises is told to the project's window, which lists it in Asks (#7685).
pub(crate) fn sink_of(held: &Arc<Held>) -> Option<Box<dyn HeldSink>> {
    let window = Arc::new(crate::heldacts::InTheWindow(Arc::downgrade(held)));
    let handoff: Handoff = held.held_acts().handoff(window)?;
    Some(Box::new(handoff))
}

/// **The Notice of a chat's missing or ended sign-in** ([`Notices`], ADR 0128, #7290): told to
/// the chat's project, whose pane says it with a way into Settings › You › Accounts. Nothing is
/// kept here: the project's [`crate::stuck::Noticed`] holds it until the chat closes.
pub struct AppNotices {
    app: tauri::AppHandle,
}

impl AppNotices {
    pub fn new(app: tauri::AppHandle) -> Self {
        Self { app }
    }
}

impl AppNotices {
    /// The open project at `project`, where one is open.
    fn open_at(&self, project: &Path) -> Option<Arc<crate::planes::Held>> {
        use tauri::Manager as _;
        self.app.state::<crate::planes::Planes>().held_at(project)
    }
}

impl Notices for AppNotices {
    fn sign_in_needed(&self, project: &Path, session: u32, host: &str, state: SignInState) -> bool {
        // A project that is not open has no pane to say it on.
        let Some(held) = self.open_at(project) else {
            return false;
        };
        // A chat that has closed has no pane, and its entry is not made again.
        if !held
            .chats()
            .open_now()
            .iter()
            .any(|open| open.session == session)
        {
            return false;
        }
        held.noticed().sign_in_needed(
            session,
            crate::stuck::SignInNeeded {
                host: host.to_owned(),
                ended: state == SignInState::Ended,
            },
        );
        true
    }

    fn sign_in_ok(&self, project: &Path, session: u32, host: &str) {
        if let Some(held) = self.open_at(project) {
            held.noticed().sign_in_ok(session, host);
        }
    }

    /// **G12b**: the run's repos' locks are read off the start's thread, and the chat's pane is
    /// told of each that is open, with `warn` where the day's warning of it was not yet seen, and
    /// of each whose lock was not read (#9507).
    /// Nothing is kept here: only the window, once the person saw the warning, uses up the day
    /// (`lockwarning::lock_warning_shown`). The chat goes on.
    fn route_given(&self, project: &Path, session: u32, repos: &[(String, String)]) {
        let Some(held) = self.open_at(project) else {
            return;
        };
        let project = project.to_owned();
        let repos = repos.to_vec();
        let spawned = std::thread::Builder::new()
            .name("purlis-lock-warning".to_owned())
            .spawn(move || {
                let found = crate::lockwarning::look(&project, &repos, crate::lockwarning::today());
                // A chat that closed while its locks were read is told nothing.
                if held
                    .chats()
                    .open_now()
                    .iter()
                    .any(|open| open.session == session)
                {
                    held.noticed().lock_unread(session, found.unread);
                    held.noticed().lock_open(session, found.unlocked);
                }
            });
        if let Err(why) = spawned {
            tracing::warn!("purlis: a chat's repos' locks were not read ({why})");
        }
    }
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod journey_j4;
