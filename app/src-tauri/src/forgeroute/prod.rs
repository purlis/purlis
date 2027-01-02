// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The seams of the forge route, filled** (one login, slice K; ADR 0128): what the app runs
//! where [`super::Seams::stubs`] has stubs, for the ones that need no window.
//!
//! - [`CoreListener`] is slice A2's listener ([`purlis_core::forge::proxy::listener::RunRoute`]):
//!   the run's unix socket, its `CONNECT` door and its authority's certificate, in the run's
//!   folder.
//! - [`ConfirmedRecorded`] is slice G's store as the route's [`Recorded`]: a project's repos are
//!   the ones the person confirmed for its clones, each read from the forge as the person at the
//!   run's start (its default branch and ids), and its account is the one they chose.
//! - [`ChatGate`] is slice G's credential source
//!   ([`purlis_core::forge::credential::ChatRoute`]) as the route's [`Gate`]: the proxy gives the
//!   person's token only for a repo confirmed by its numeric id, for one of the run's clones.
//!
//! **Tier** (ADR 0069): nothing is stored here; what is read is memory, for a run.

use std::cell::OnceCell;
use std::collections::{BTreeSet, HashMap};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};

use purlis_core::dispatchrecord::{ABOVE_MAX_HOPS, Dispatches};
use purlis_core::forge::accounts;
use purlis_core::forge::confirmed::{self, Admission, AsThePerson, ConfirmedRepo, Serving};
use purlis_core::forge::createdbranches::{
    AtMerge, CreatedBranch, HeadToMerge, NameHold, NotOwned, Owner, Pushes, Standing,
    merge_standing_in,
};
use purlis_core::forge::credential::chatroute::ChatRoute;
use purlis_core::forge::proxy::listener::PushGate;
use purlis_core::forge::proxy::{
    AllowedRepo, ChatId, Credential, CredentialError, CredentialRequest, CredentialSource,
    ForgeProxy, Kind,
};
use purlis_core::forge::requestvouch::{self, Vouched, WhoCan};
use purlis_core::lineageroot::Kept;
use purlis_core::reopen::Chat;

use super::vouching::{NotVouched, Said};
use super::{Bound, Gate, LeftOut, Listener, Recorded, Repos, forge_host};

/// The clones of the project at `project`: the checkouts the person's chats work in.
pub fn clones_of(project: &Path) -> Vec<PathBuf> {
    purlis_core::forge::apptoken::clones_now(project)
        .into_iter()
        .map(|started| started.clone)
        .collect()
}

/// **Slice A2's listener** for each run: a socket for `gh` and a `CONNECT` door for `git` and
/// `glab`, in the run's own folder. Where there is no unix socket (Windows) there is none.
pub struct CoreListener;

impl Listener for CoreListener {
    #[cfg(unix)]
    fn bind(
        &self,
        run: &str,
        dir: &Path,
        proxy: Arc<ForgeProxy>,
        push: Arc<dyn PushGate>,
    ) -> io::Result<Bound> {
        open_route(run, dir, proxy, push, None)
    }

    #[cfg(not(unix))]
    fn bind(
        &self,
        _: &str,
        _: &Path,
        _: Arc<ForgeProxy>,
        _: Arc<dyn PushGate>,
    ) -> io::Result<Bound> {
        Err(io::Error::new(
            io::ErrorKind::Unsupported,
            "the forge listener needs a unix socket",
        ))
    }

    fn ready(&self) -> bool {
        cfg!(unix)
    }
}

/// **[`CoreListener`] with a test's forge behind it** (journey J4, #8828): the same route, whose
/// requests go to `self.0` where the app's go to the forge's own address.
#[cfg(all(test, unix))]
pub(crate) struct CoreListenerTo(pub(crate) Arc<dyn purlis_core::forge::proxy::listener::Upstream>);

#[cfg(all(test, unix))]
impl Listener for CoreListenerTo {
    fn bind(
        &self,
        run: &str,
        dir: &Path,
        proxy: Arc<ForgeProxy>,
        push: Arc<dyn PushGate>,
    ) -> io::Result<Bound> {
        open_route(run, dir, proxy, push, Some(self.0.clone()))
    }

    fn ready(&self) -> bool {
        true
    }
}

/// **[`CoreListenerTo`], keeping each run's [`Wiring`]** (#10642): a test sends a chat's request
/// through the listener's own `serve_plain` on the test's thread, with no socket, where the
/// app's listener serves the run's door with the same wiring.
///
/// [`Wiring`]: purlis_core::forge::proxy::listener::Wiring
#[cfg(all(test, unix))]
pub(crate) struct CoreListenerKeeping {
    upstream: Arc<dyn purlis_core::forge::proxy::listener::Upstream>,
    wired: Mutex<HashMap<String, purlis_core::forge::proxy::listener::Wiring>>,
}

#[cfg(all(test, unix))]
impl CoreListenerKeeping {
    pub(crate) fn to(upstream: Arc<dyn purlis_core::forge::proxy::listener::Upstream>) -> Self {
        Self {
            upstream,
            wired: Mutex::new(HashMap::new()),
        }
    }

    /// What run `run`'s door serves its requests with, where one was opened for it.
    pub(crate) fn wiring(&self, run: &str) -> Option<purlis_core::forge::proxy::listener::Wiring> {
        self.wired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(run)
            .cloned()
    }
}

#[cfg(all(test, unix))]
impl Listener for CoreListenerKeeping {
    fn bind(
        &self,
        run: &str,
        dir: &Path,
        proxy: Arc<ForgeProxy>,
        push: Arc<dyn PushGate>,
    ) -> io::Result<Bound> {
        let wiring = wiring_of(run, proxy, push, Some(self.upstream.clone()))?;
        let bound = open_wired(wiring.clone(), dir)?;
        self.wired
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(run.to_owned(), wiring);
        Ok(bound)
    }

    fn ready(&self) -> bool {
        true
    }
}

/// The run's route in `dir`, its requests sent to `upstream` where a test names one.
#[cfg(unix)]
fn open_route(
    run: &str,
    dir: &Path,
    proxy: Arc<ForgeProxy>,
    push: Arc<dyn PushGate>,
    upstream: Option<Arc<dyn purlis_core::forge::proxy::listener::Upstream>>,
) -> io::Result<Bound> {
    open_wired(wiring_of(run, proxy, push, upstream)?, dir)
}

/// What run `run`'s door serves its requests with, sent to `upstream` where a test names one.
#[cfg(unix)]
fn wiring_of(
    run: &str,
    proxy: Arc<ForgeProxy>,
    push: Arc<dyn PushGate>,
    upstream: Option<Arc<dyn purlis_core::forge::proxy::listener::Upstream>>,
) -> io::Result<purlis_core::forge::proxy::listener::Wiring> {
    use purlis_core::forge::proxy::listener::Wiring;
    // This run's hand-off secret: the door answers only the chat's own egress proxy, which is
    // handed the secret with the door's address, and the proxy splices only an answer that
    // proves the door.
    let handoff = purlis_core::sandbox::egress::handoff::Secret::random()?;
    let mut wiring = Wiring::new(ChatId::new(run), proxy, push, handoff);
    if let Some(upstream) = upstream {
        wiring.upstream = upstream;
    }
    Ok(wiring)
}

/// The door of `wiring`'s run, opened in `dir`.
#[cfg(unix)]
fn open_wired(
    wiring: purlis_core::forge::proxy::listener::Wiring,
    dir: &Path,
) -> io::Result<Bound> {
    use purlis_core::forge::proxy::listener::RunRoute;
    let handoff = wiring.handoff.clone();
    let route = RunRoute::open(wiring, dir)?;
    Ok(Bound {
        socket: route.socket.clone(),
        egress_url: format!("http://{}", route.door),
        ca: route.ca_cert.clone(),
        ca_pem: route.ca_pem.clone(),
        door: route.door,
        handoff,
        hosts: route.hosts.clone(),
        guard: Box::new(route),
    })
}

/// **Slice G's confirmed repos** as the route's [`Recorded`].
pub struct ConfirmedRecorded {
    config_root: PathBuf,
    /// Where each project's next sweep of ended chats' records starts, so a long list of them
    /// is asked about in turn, [`MOST_ASKED`] at a time.
    asked_to: Mutex<HashMap<PathBuf, usize>>,
}

/// The most branches one sweep of ended chats' records asks the forge about (one listing each,
/// and one read of each repo).
const MOST_ASKED: usize = 40;

impl ConfirmedRecorded {
    pub fn new(config_root: PathBuf) -> Self {
        Self {
            config_root,
            asked_to: Mutex::new(HashMap::new()),
        }
    }

    /// [`Recorded::free_ended`] over `listed`, which says whether a record's branch is to be
    /// kept as listed, and errs where the forge did not answer.
    fn free_ended_with(
        &self,
        project: &Path,
        ended: &dyn Fn() -> BTreeSet<String>,
        listed: &dyn Fn(&CreatedBranch) -> Result<bool, String>,
    ) {
        let Ok(project_id) = purlis_core::scaffold::planefile::id_to_hold_by(project) else {
            tracing::warn!("purlis: ended chats' branch names were not freed: no project id");
            return;
        };
        let asked_to = || self.asked_to.lock().unwrap_or_else(PoisonError::into_inner);
        let from = asked_to().get(project).copied().unwrap_or_default();
        match purlis_core::forge::createdbranches::free_ended(
            &self.config_root,
            &project_id,
            ended,
            listed,
            from,
            MOST_ASKED,
        ) {
            Ok(swept) => {
                asked_to().insert(project.to_owned(), swept.next);
                if let Some(why) = swept.unanswered {
                    tracing::info!(
                        "purlis: ended chats' branch names were not all asked about: {why}"
                    );
                }
                for made in swept.freed {
                    tracing::info!(
                        "purlis: {} of {} is gone from the forge and its chat has ended: the \
                         name is free",
                        made.branch,
                        made.repo
                    );
                }
            }
            Err(why) => tracing::warn!("purlis: ended chats' branch names were not freed ({why})"),
        }
    }

    /// [`Recorded::free_ended`], the forge reached over `reach`.
    fn free_ended_over(
        &self,
        project: &Path,
        ended: &dyn Fn() -> BTreeSet<String>,
        reach: accounts::Reach<'_>,
    ) {
        let keyring = accounts::keyring_at(&self.config_root);
        let lookup = AsThePerson {
            keyring: keyring.as_ref(),
            reach,
            reads: confirmed::HostReads::process(),
        };
        let accounts_listed = accounts::listed(&self.config_root).unwrap_or_default();
        // Read once for the sweep, and only where there is a record to ask about.
        let confirmed_here = std::cell::OnceCell::new();
        let seen = std::cell::RefCell::new(confirmed::SeenRepos::default());
        self.free_ended_with(project, ended, &|made| {
            let served = confirmed_here
                .get_or_init(|| self.confirmed_for(project))
                .iter()
                .filter(|(repo, _)| {
                    Some(repo.repo_id) == made.repo_id
                        && confirmed::address_of(&repo.host)
                            .0
                            .eq_ignore_ascii_case(&made.host)
                })
                .find_map(|(repo, clone)| {
                    let Serving::Account(account) =
                        confirmed::account_for(&self.config_root, repo, &accounts_listed)
                    else {
                        return None;
                    };
                    matches!(
                        confirmed::serves(
                            &self.config_root,
                            clone,
                            repo.kind,
                            &repo.host,
                            &repo.path,
                            repo.repo_id
                        ),
                        Ok(Admission::Confirmed(_))
                    )
                    .then_some((repo, account))
                });
            // A repo this project does not serve is not asked about, and its record stands.
            let Some((repo, account)) = served else {
                return Ok(true);
            };
            lookup.branch_listed(
                &mut seen.borrow_mut(),
                &account,
                &repo.path,
                repo.repo_id,
                &made.branch,
            )
        });
    }

    /// Every repo confirmed for a clone of `project`, with its clone.
    pub fn confirmed_for(&self, project: &Path) -> Vec<(ConfirmedRepo, PathBuf)> {
        clones_of(project)
            .into_iter()
            .flat_map(|clone| {
                confirmed::repos_of_clone(&self.config_root, &clone)
                    .unwrap_or_default()
                    .into_iter()
                    .map(move |repo| (repo, clone.clone()))
            })
            .collect()
    }
}

impl ConfirmedRecorded {
    /// **Each repo confirmed for a clone of `project`**, with the clone and the account that
    /// serves it, or why none does: read from the record alone, with no forge asked. The ones
    /// with an account are those [`Recorded::serving`] names. The lock row (`lockshown`, G12a)
    /// reads a repo's lock as this account, and says why it reads none for the others.
    pub fn confirmed_with_serving(
        &self,
        project: &Path,
    ) -> Vec<(
        ConfirmedRepo,
        PathBuf,
        Result<accounts::ForgeAccount, NotServing>,
    )> {
        let listed = accounts::listed(&self.config_root).unwrap_or_default();
        self.confirmed_for(project)
            .into_iter()
            .map(|(repo, clone)| {
                let serving = match confirmed::account_for(&self.config_root, &repo, &listed) {
                    Serving::Account(account) => match confirmed::serves(
                        &self.config_root,
                        &clone,
                        repo.kind,
                        &repo.host,
                        &repo.path,
                        repo.repo_id,
                    ) {
                        Ok(Admission::Confirmed(_)) => Ok(account),
                        Ok(_) => Err(NotServing::NotAdmitted),
                        Err(why) => Err(NotServing::CannotTell(why)),
                    },
                    Serving::Unchosen => Err(NotServing::Unchosen),
                    Serving::ChosenIsSignedOut { .. } => Err(NotServing::SignedOut),
                    Serving::ApplicationChanged { .. } => Err(NotServing::ApplicationChanged),
                };
                (repo, clone, serving)
            })
            .collect()
    }
}

/// **The app's records of one project, as one act judges by them who may vouch** (#10645, #10660):
/// each read once, and the closed chats only where who is above whom does not answer it.
struct Judged<'a> {
    /// The project's stable id.
    project_id: &'a str,
    open: &'a [Chat],
    pushes: &'a Pushes,
    dispatches: &'a Dispatches<'a>,
    /// `None` inside where the store of closed chats does not read.
    chats: OnceCell<Option<Kept<'a>>>,
}

impl<'a> Judged<'a> {
    fn by(
        project_id: &'a str,
        open: &'a [Chat],
        pushes: &'a Pushes,
        dispatches: &'a Dispatches<'a>,
    ) -> Self {
        Self {
            project_id,
            open,
            pushes,
            dispatches,
            chats: OnceCell::new(),
        }
    }

    fn chats(&self) -> Option<&Kept<'a>> {
        self.chats
            .get_or_init(|| Kept::read(self.dispatches.root(), self.open))
            .as_ref()
    }

    /// Chat `id`, where it is open now, hibernated or still to start again.
    fn open(&self, id: &str) -> Option<&'a Chat> {
        self.open
            .iter()
            .find(|one| one.identity.id.as_deref() == Some(id))
    }

    /// **Whether `chat` may vouch for the head `head`**, request `request`'s: it is above the head
    /// owner, or in another lineage. The head owner is the chat whose push through the route, or
    /// the give to it, stands for the branch, so a branch the person's Allow stands for has none.
    /// A chat the branch was given to may not (R-106), nor the chat that gave it, for a head pushed
    /// before its give (R-067).
    ///
    /// Above is by the dispatch records alone, up to [`ABOVE_MAX_HOPS`] whatever the project's
    /// policy says of how far a merge may reach. Another lineage is by [`Kept::root_of`] both
    /// chats, never by the root a chat's own record names: that one may name a chat purlis does not
    /// know for a root. **Any record that does not read is a refusal.** Answers the head owner, by
    /// its lasting id.
    ///
    /// Asked as a vouch is given, and again of each *ready* at a merge
    /// ([`ConfirmedRecorded::at_merge`]).
    fn may_vouch(
        &self,
        chat: &str,
        head: &HeadToMerge<'_>,
        request: u64,
    ) -> Result<String, NotVouched> {
        let pushed = self
            .pushes
            .pushers(head.host, head.repo_id, head.branch)
            .map_err(NotVouched::PushesUnread)?;
        let branch = || head.branch.to_owned();
        if pushed.pushed(chat) {
            return Err(NotVouched::PushedIt {
                branch: branch(),
                request,
            });
        }
        if pushed.has(chat) {
            return Err(NotVouched::WasGivenIt {
                branch: branch(),
                request,
            });
        }
        if pushed.gave_before(chat, head.sha) {
            return Err(NotVouched::GaveItAway {
                branch: branch(),
                request,
            });
        }
        let owner = pushed
            .owner
            .filter(Owner::is_head_owner)
            .ok_or(NotVouched::NoHeadOwner { request })?;
        if owner.project != self.project_id {
            return Err(NotVouched::AnotherProjects { request });
        }
        let owners = self.dispatches.lineage(&owner.chat, ABOVE_MAX_HOPS);
        let its_own = self.dispatches.lineage(chat, ABOVE_MAX_HOPS);
        if !owners.reads() || !its_own.reads() {
            return Err(NotVouched::DispatchesUnread);
        }
        if owners.above(chat) {
            return Ok(owner.chat);
        }
        if its_own.above(&owner.chat) {
            return Err(NotVouched::BelowTheHeadOwner { request });
        }
        // Where it does not read, no chat's lineage is known, so no other chat could do better.
        let chats = self.chats().ok_or(NotVouched::ClosedChatsUnread)?;
        let root = |id: &str| chats.root_of(self.dispatches, id);
        let (its_root, owners_root) = (root(chat), root(&owner.chat));
        if its_root.is_some() && owners_root.is_some() && its_root != owners_root {
            return Ok(owner.chat);
        }
        let resumed_from = self
            .open(chat)
            .and_then(|one| one.identity.resumed_from.clone());
        Err(match (its_root, owners_root, resumed_from) {
            (Some(_), None, _) => NotVouched::OwnersLineageUnknown { request },
            (_, _, Some(from)) => NotVouched::Resumed { from },
            (None, _, None) => NotVouched::LineageUnknown { request },
            (Some(_), Some(_), None) => NotVouched::SameLineage { request },
        })
    }

    /// **Whether `chat`'s *ready* counts for `head` now** (#10655): it is open, and may still vouch.
    fn counts(&self, chat: &str, head: &HeadToMerge<'_>) -> bool {
        head.request.is_some_and(|request| {
            self.open(chat).is_some() && self.may_vouch(chat, head, request).is_ok()
        })
    }

    /// Whether `vouch`, a *ready*, counts for `head` now: its chat's would, and it gave the branch to no
    /// other chat since it said so (#10674).
    fn vouch_counts(&self, vouch: &requestvouch::Vouch, head: &HeadToMerge<'_>) -> bool {
        let pushed = self.pushes.pushers(head.host, head.repo_id, head.branch);
        pushed.is_ok_and(|pushed| !pushed.voids(&vouch.chat, &vouch.at))
            && self.counts(&vouch.chat, head)
    }

    /// **Who can vouch for `head`**, as `chat`, which merges it, is told (#10660).
    fn who_can(&self, chat: &str, head: &HeadToMerge<'_>) -> WhoCan {
        let Ok(pushed) = self.pushes.pushers(head.host, head.repo_id, head.branch) else {
            return WhoCan::Others;
        };
        if self.counts(chat, head) {
            return WhoCan::ThisChat;
        }
        if !pushed.has(chat) {
            return WhoCan::Others;
        }
        let pushed_the_head = pushed.owner.as_ref().is_some_and(|owner| {
            owner.is_head_owner() && owner.project == self.project_id && owner.chat == chat
        });
        if pushed_the_head && self.the_person_started(chat) {
            return WhoCan::NoneAbove;
        }
        if !pushed.pushed(chat) {
            // It was given the branch, and is not told that it pushed it.
            return WhoCan::Others;
        }
        let its_own = self.dispatches.lineage(chat, 1);
        let asker = its_own
            .asker()
            .filter(|asker| self.counts(asker, head))
            .and_then(|asker| self.title_of(asker));
        WhoCan::NotItsPusher { asker }
    }

    /// **Whether every record says the person started `chat`** (#10661), so that no chat is above
    /// it: it is open, it came from no other chat by a dispatch, a Resume or a Reopen, no dispatch
    /// names it, and its lineage root is its own id. **Any record that does not read is a no.** Only
    /// a yes has the person asked of a merge nobody vouched for.
    fn the_person_started(&self, chat: &str) -> bool {
        let came_from_none = self.open(chat).is_some_and(|one| {
            one.from.is_none()
                && one.reopened.is_none()
                && one.identity.resumed_from.is_none()
                && one.identity.root.is_none()
        });
        came_from_none
            && self.dispatches.lineage(chat, 1).started_by_no_dispatch()
            && self
                .chats()
                .and_then(|chats| chats.root_of(self.dispatches, chat))
                .as_deref()
                == Some(chat)
    }

    /// The title of the chat of lasting id `id`, or else its persona, open or closed; `None` where
    /// it has neither or purlis no longer knows it. Never its number, which another chat may have
    /// next.
    fn title_of(&self, id: &str) -> Option<String> {
        let chat = match self.open(id) {
            Some(open) => open,
            None => self.chats()?.chat(id)?,
        };
        chat.label
            .clone()
            .or_else(|| chat.persona.clone())
            .filter(|name| !name.trim().is_empty())
    }
}

impl ConfirmedRecorded {
    /// What the vouches for `head` come to as a merge of it would read them, for the row of a held
    /// merge (#10656), from its own read of the records, `open` being the project's chats open now.
    /// It reads the dispatch records, so never while a hook waits.
    pub(crate) fn vouched_now(
        &self,
        project: &Path,
        open: &[Chat],
        project_id: Option<&str>,
        head: &HeadToMerge<'_>,
    ) -> Vouched {
        let pushes = Pushes::read(&self.config_root);
        let dispatches = Dispatches::of(project);
        let judged = project_id.map(|id| Judged::by(id, open, &pushes, &dispatches));
        requestvouch::at_merge(&self.config_root, project_id, head, &|one| {
            judged.as_ref().is_some_and(|by| by.vouch_counts(one, head))
        })
    }

    /// **What the app's records say of a merge of `head` that `chat` sends** (#10655, #10660), each
    /// read once: how the chat stands to it, whether another chat's record holds its base (#10663),
    /// what the vouches for it come to, and who can give one where none counts. A *ready* counts
    /// only where its chat is one of `open`, the project's chats open now, and may still vouch
    /// ([`Judged::counts`]). So the vouch of a chat of a copy of the project, whose open chats have
    /// ids of their own, counts for nothing here.
    fn at_merge(
        &self,
        project: &Path,
        open: &[Chat],
        chat: &str,
        head: &HeadToMerge<'_>,
    ) -> AtMerge {
        let project_id = purlis_core::scaffold::planefile::id_to_hold_by(project).ok();
        let project_id = project_id.as_deref();
        let pushes = Pushes::read(&self.config_root);
        let dispatches = Dispatches::of(project);
        let standing = merge_standing_in(&pushes, project_id, chat, head, &|owner| {
            dispatches.link_to(chat, owner, head.branch)
        });
        let judged = project_id.map(|id| Judged::by(id, open, &pushes, &dispatches));
        let vouched = requestvouch::at_merge(&self.config_root, project_id, head, &|one| {
            judged.as_ref().is_some_and(|by| by.vouch_counts(one, head))
        });
        // Told only of a merge nothing else holds, so asked only of a head the chat may merge.
        let may_merge = !matches!(standing, Standing::Not(_));
        let who_can = match (&judged, &vouched) {
            (Some(by), Vouched::Nobody | Vouched::EarlierHead(_) | Vouched::BaseChanged)
                if may_merge =>
            {
                by.who_can(chat, head)
            }
            _ => WhoCan::Others,
        };
        let not_ready_by = match (&judged, &vouched) {
            (Some(by), Vouched::NotReady(who)) if may_merge => by.title_of(who),
            _ => None,
        };
        // Asked too of a merge that wants only the reach, so it is not said to want nothing else.
        let wants_the_reach = matches!(
            standing,
            Standing::Not(Some(NotOwned::MoreThanOneStep {
                the_key_alone: true,
                ..
            }))
        );
        let base = (may_merge || wants_the_reach)
            .then(|| {
                pushes.base_held_from(project_id, chat, head, &|owner| {
                    judged.as_ref().and_then(|by| by.title_of(owner))
                })
            })
            .flatten();
        let below = may_merge
            .then(|| {
                pushes.pushed_below(chat, head, &|owner| {
                    judged.as_ref().and_then(|by| by.title_of(owner))
                })
            })
            .flatten();
        AtMerge {
            standing,
            vouched,
            who_can,
            not_ready_by,
            base,
            below,
        }
    }
}

/// **Why no account serves a confirmed repo** to a chat of the project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NotServing {
    /// The person has not chosen the account that serves it.
    Unchosen,
    /// The chosen account is signed out or gone.
    SignedOut,
    /// The chosen account was signed in through another application than the host pins now.
    ApplicationChanged,
    /// The clone is not one the person trusts, or the repo at its address is not the one
    /// confirmed.
    NotAdmitted,
    /// Whether it serves could not be told.
    CannotTell(String),
}

impl Recorded for ConfirmedRecorded {
    /// The repos a chat of `project` may reach: each confirmed repo of its clones whose account is
    /// chosen and whose forge answers the person's read of it now (its default branch, which a
    /// push is never allowed to move, and its ids). A repo the forge cannot be asked about, even
    /// once more after the others, is left out, so the chat has no route to it, and said in
    /// [`Repos::left_out`]. Every read waits its turn on its host with every other read of the
    /// app ([`confirmed::HostReads::process`], #8432).
    fn repos(&self, project: &Path) -> Repos {
        let keyring = accounts::keyring_at(&self.config_root);
        let lookup = AsThePerson {
            keyring: keyring.as_ref(),
            reach: &crate::forgeaccounts::token_check,
            reads: confirmed::HostReads::process(),
        };
        let listed = accounts::listed(&self.config_root).unwrap_or_default();
        // As a chat's own route serves a repo: the chosen account signed in, allowed and through
        // the host's pinned application ([`confirmed::account_for`]).
        let served: Vec<(ConfirmedRepo, PathBuf, accounts::ForgeAccount)> = self
            .confirmed_for(project)
            .into_iter()
            .filter_map(|(repo, clone)| {
                match confirmed::account_for(&self.config_root, &repo, &listed) {
                    Serving::Account(account) => Some((repo, clone, account)),
                    _ => None,
                }
            })
            .collect();
        // Every repo read now, side by side, each as its own read would answer it (#8407).
        let wanted: Vec<(&accounts::ForgeAccount, &str)> = served
            .iter()
            .map(|(repo, _, account)| (account, repo.path.as_str()))
            .collect();
        let reads = lookup.read_all(&wanted);
        // The project's protected branches (`[risk] protected_branches`, read from `HEAD` and
        // never fewer than the person accepted), read once for the start and only when a repo
        // gets this far.
        let committed = std::cell::OnceCell::new();
        let mut out: Vec<AllowedRepo> = Vec::new();
        let mut left_out: Vec<LeftOut> = Vec::new();
        for ((repo, clone, _), read) in served.iter().zip(reads) {
            let read = match read {
                Ok(read) => read,
                Err(why) => {
                    tracing::warn!(
                        "purlis: {} was not given to a chat's route: {why}",
                        repo.path
                    );
                    left_out.push(LeftOut {
                        repo: format!("{}/{}", repo.host, repo.path),
                        why,
                    });
                    continue;
                }
            };
            // The id read now is the id confirmed: a repo renamed away and replaced under its
            // old name is another repo, and has no route.
            if read.id != repo.repo_id || read.default_branch.is_empty() {
                continue;
            }
            // And the clone trusted, with the repo confirmed by that id ([`confirmed::serves`]).
            if !matches!(
                confirmed::serves(
                    &self.config_root,
                    clone,
                    repo.kind,
                    &repo.host,
                    &repo.path,
                    read.id
                ),
                Ok(Admission::Confirmed(_))
            ) {
                continue;
            }
            let (host, port) = confirmed::address_of(&repo.host);
            let kind = match repo.kind {
                purlis_core::forge::Kind::GitHub => Kind::GitHub,
                purlis_core::forge::Kind::GitLab => Kind::GitLab,
            };
            // The default branch is read here, once, when the route is built (#7526): a repo whose
            // default is renamed mid-run keeps the old name until the next route. The ownership gate
            // on update-branch and rebase does not rest on it, so a stale name only widens what
            // `protects` names. The forge's own protection rules are not part of this read: the
            // run's proxy asks the forge for them at each push (`with_forge_rules`, #9296).
            let Ok(allowed) = AllowedRepo::new(kind, &host, port, &repo.path, &read.default_branch)
            else {
                continue;
            };
            // The project's protected branches, beside the route's built-in ones: no push of a
            // chat reaches them, a lineage push included.
            let committed: &Vec<String> = committed
                .get_or_init(|| purlis_core::askrisk::committed_protected_branches(project));
            let committed: Vec<&str> = committed.iter().map(String::as_str).collect();
            let mut allowed = allowed
                .with_forge_id(repo.forge_id())
                .with_protected_branches(&committed);
            if let Some(node) = &read.node_id {
                allowed = allowed.with_node_id(node);
            }
            if !out
                .iter()
                .any(|have| have.host() == allowed.host() && have.path() == allowed.path())
            {
                out.push(allowed);
            }
        }
        Repos {
            allowed: out,
            left_out,
        }
    }

    /// The repos [`Self::repos`] would give with no forge asked: each confirmed repo of the
    /// project's clones under its chosen account, signed in and allowed, whose clone is trusted
    /// with it by the id it was confirmed with.
    fn serving(&self, project: &Path) -> Vec<(String, String)> {
        self.serving_clones(project)
            .into_iter()
            .map(|(host, path, _)| (host, path))
            .collect()
    }

    /// The same, with the clone each is confirmed for.
    fn serving_clones(&self, project: &Path) -> Vec<(String, String, PathBuf)> {
        self.confirmed_with_serving(project)
            .into_iter()
            .filter(|(_, _, serving)| serving.is_ok())
            .map(|(repo, clone, _)| (confirmed::address_of(&repo.host).0, repo.path, clone))
            .collect()
    }

    /// The tip `chat` last put on `branch`: the app's own record under the machine config root
    /// ([`purlis_core::forge::createdbranches`]), read now, keyed by the project's stable id and
    /// the forge's id of the repo. The id is the one the session host holds the project by, so a plane with no stored `[project] id` owns its chats' branches too.
    fn own_tip(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<purlis_core::forge::createdbranches::OwnedTip> {
        let project_id = purlis_core::scaffold::planefile::id_to_hold_by(project).ok()?;
        // The branch purlis cut for an ended direct child of the same workspace and persona is its
        // parent's to follow up too (ADR 0128, amended 2026-11-24), from the app's own dispatch
        // records and `[policy] lineage` (an allowance, denied by `deny`, a lock or a value that
        // does not read; read only when the branch is another chat's), never a file a chat writes.
        purlis_core::forge::createdbranches::owned_tip_for(
            &self.config_root,
            &project_id,
            chat,
            host,
            repo_id,
            branch,
            &|owner| purlis_core::dispatchrecord::lineage_allows(project, chat, owner, branch),
        )
    }

    fn standing(
        &self,
        project: &Path,
        chat: &str,
        head: &HeadToMerge<'_>,
        open: &[Chat],
    ) -> AtMerge {
        self.at_merge(project, open, chat, head)
    }

    fn name_hold(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
    ) -> Option<NameHold> {
        // No project id is no way to tell whose the record is: the name is not made.
        let Ok(project_id) = purlis_core::scaffold::planefile::id_to_hold_by(project) else {
            return Some(NameHold::ProjectIdUnread);
        };
        purlis_core::forge::createdbranches::name_hold(
            &self.config_root,
            &project_id,
            chat,
            host,
            repo_id,
            branch,
            &|owner| purlis_core::dispatchrecord::lineage_allows(project, chat, owner, branch),
        )
    }

    fn branch_owner(&self, host: &str, repo_id: u64, branch: &str) -> Option<String> {
        purlis_core::forge::createdbranches::owner_of(&self.config_root, host, repo_id, branch)
            .map(|(_, chat, _)| chat)
    }

    fn given_away(
        &self,
        project: &Path,
        open: &[Chat],
        chat: &str,
        (host, repo_id, branch): (&str, u64, &str),
    ) -> Option<String> {
        let pushes = Pushes::read(&self.config_root);
        let pushed = pushes.pushers(host, repo_id, branch).ok()?;
        let dispatches = Dispatches::of(project);
        let chats = Judged::by("", open, &pushes, &dispatches);
        let resumed_from = chats
            .open(chat)
            .and_then(|one| one.identity.resumed_from.as_deref())
            .filter(|_| !pushed.has(chat));
        let (giver, receiver) = pushed
            .given_away_by(chat)
            .or_else(|| pushed.given_away_by(resumed_from?))?;
        Some(purlis_core::forge::branchgive::old_owner_told(
            chats.title_of(giver).as_deref(),
            branch,
            chats.title_of(receiver).as_deref(),
        ))
    }

    fn holds_head(
        &self,
        project: &Path,
        chat: &str,
        host: &str,
        repo_id: u64,
        branch: &str,
        oid: &str,
    ) -> bool {
        // Another chat's branch, by the app's own record, is never this one's to update; nor is
        // any branch while that record cannot be read.
        match purlis_core::forge::createdbranches::owner_read(
            &self.config_root,
            host,
            repo_id,
            branch,
        ) {
            Ok(Some(owner)) if owner != chat => return false,
            Err(_) => return false,
            Ok(_) => {}
        }
        self.confirmed_for(project)
            .into_iter()
            .filter(|(repo, _)| repo.host == host && repo.repo_id == repo_id)
            .any(|(_, clone)| {
                purlis_core::piececlaim::holds_branch_at(project, chat, &clone, branch, oid)
            })
    }

    fn vouch(
        &self,
        project: &Path,
        open: &[purlis_core::reopen::Chat],
        chat: &str,
        head: &purlis_core::forge::createdbranches::HeadToMerge<'_>,
        said: &Said<'_>,
    ) -> Result<super::vouching::Vouched, NotVouched> {
        use purlis_core::forge::proxy::vouch_comment;
        use purlis_core::forge::requestvouch::{Vouch, comment::Comment, record_past};
        // A vouch is for one request into one base: without either it is for nothing.
        let request = head.request.ok_or(NotVouched::NoRequest)?;
        let base = head
            .base_ref
            .filter(|base| !base.is_empty())
            .ok_or(NotVouched::NoBase { request })?;
        let project_id = purlis_core::scaffold::planefile::id_to_hold_by(project)
            .map_err(|_| NotVouched::ProjectIdUnread)?;
        let (pushes, dispatches) = (Pushes::read(&self.config_root), Dispatches::of(project));
        let judged = Judged::by(&project_id, open, &pushes, &dispatches);
        let owner_id = judged.may_vouch(chat, head, request)?;
        let pushed = pushes.pushers(head.host, head.repo_id, head.branch).ok();
        // A chat given the branch at this head holds it, and did not push it.
        let pusher = pushed
            .as_ref()
            .and_then(|pushed| pushed.pusher_of(head.sha));
        let pusher = pusher.unwrap_or(&owner_id);
        // Before anything is recorded, so a text that can't be posted leaves nothing behind.
        let comment = vouch_comment(&Comment {
            chat,
            title: judged.title_of(chat).as_deref(),
            owner: judged.title_of(pusher).as_deref(),
            owner_id: pusher,
            verdict: said.verdict,
            sha: head.sha,
            summary: said.summary,
            project,
        })
        .map_err(NotVouched::NotPostable)?;
        let vouch = Vouch {
            project_id: project_id.clone(),
            host: head.host.to_owned(),
            repo_id: head.repo_id,
            branch: head.branch.to_owned(),
            sha: head.sha.to_ascii_lowercase(),
            request,
            base_ref: base.to_owned(),
            chat: chat.to_owned(),
            verdict: said.verdict,
            at: jiff::Timestamp::now().to_string(),
        };
        // One from before the chat's give of the branch counts for nothing, so this one is written.
        let is_void = |earlier: &Vouch| {
            pushed
                .as_ref()
                .is_some_and(|pushed| pushed.voids(&earlier.chat, &earlier.at))
        };
        let recorded =
            record_past(&self.config_root, &vouch, &is_void).map_err(NotVouched::NotRecorded)?;
        Ok(super::vouching::Vouched { recorded, comment })
    }

    fn own_branches(&self, project: &Path, chat: &str, host: &str, repo_id: u64) -> Vec<String> {
        let Ok(project_id) = purlis_core::scaffold::planefile::id_to_hold_by(project) else {
            return Vec::new();
        };
        purlis_core::forge::createdbranches::created_by(
            &self.config_root,
            &project_id,
            chat,
            host,
            repo_id,
        )
    }

    fn record_created(&self, project: &Path, chat: &str, created: &[CreatedBranch]) {
        let Ok(project_id) = purlis_core::scaffold::planefile::id_to_hold_by(project) else {
            tracing::warn!("purlis: a branch a chat created was not recorded: no project id");
            return;
        };
        let takes_up = |owner: &str, branch: &str| {
            purlis_core::dispatchrecord::lineage_allows(project, chat, owner, branch)
        };
        if let Err(why) = purlis_core::forge::createdbranches::record_pushed(
            &self.config_root,
            &project_id,
            chat,
            created,
            &takes_up,
        ) {
            // Unrecorded, the route refuses every later update to the branch: safe, and said here.
            tracing::warn!("purlis: a branch a chat created was not recorded ({why})");
        }
    }

    fn forget_created(&self, project: &Path, chat: &str, gone: &[CreatedBranch]) {
        let Ok(project_id) = purlis_core::scaffold::planefile::id_to_hold_by(project) else {
            tracing::warn!("purlis: a branch gone from the forge was not forgotten: no project id");
            return;
        };
        if let Err(why) =
            purlis_core::forge::createdbranches::forget(&self.config_root, &project_id, chat, gone)
        {
            // Still recorded, but the in-memory ownership is already dropped for this run.
            tracing::warn!("purlis: a branch gone from the forge was not forgotten ({why})");
        }
    }

    /// Each branch is read as the person, with the account chosen for a repo still confirmed
    /// for a clone of `project` by the numeric id the record holds. A record of any other repo
    /// is not asked about, and stands.
    fn free_ended(&self, project: &Path, ended: &dyn Fn() -> BTreeSet<String>) {
        self.free_ended_over(project, ended, &crate::forgeaccounts::token_check);
    }

    /// The account the person chose for the project's repos on `host`: one account, or none.
    fn account(&self, project: &Path, host: &str) -> Option<String> {
        let mut found: Option<String> = None;
        for (repo, _) in self.confirmed_for(project) {
            let (bare, _) = confirmed::address_of(&repo.host);
            if forge_host(&bare) != host || repo.account.is_empty() {
                continue;
            }
            match &found {
                Some(other) if *other != repo.account => return None,
                _ => found = Some(repo.account),
            }
        }
        found
    }
}

/// **Slice G's credential source** as the route's [`Gate`].
pub struct ChatGate {
    route: ChatRoute,
}

impl ChatGate {
    pub fn new(route: ChatRoute) -> Self {
        Self { route }
    }
}

impl Gate for ChatGate {
    fn enrol(&self, run: &str, project: &Path) {
        self.route.enrol(&ChatId::new(run), clones_of(project));
    }

    fn leave(&self, run: &str) {
        self.route.leave(&ChatId::new(run));
    }

    fn credential(&self, request: &CredentialRequest) -> Result<Credential, CredentialError> {
        self.route.credential_for(request)
    }

    fn refused(
        &self,
        request: &CredentialRequest,
        refused: &[u8],
    ) -> purlis_core::forge::proxy::CredentialRefused {
        self.route.refused(request, refused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The route's record of a branch a chat made, for a project that stores no `[project] id`
    /// (a plane): the same id keys the write and every read.
    #[test]
    fn a_project_with_no_stored_id_owns_the_branches_its_chats_make() {
        let config = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        assert!(purlis_core::scaffold::planefile::project_id(project.path()).is_none());
        let recorded = ConfirmedRecorded::new(config.path().to_owned());
        let tip = "1".repeat(40);
        recorded.record_created(
            project.path(),
            "chat-1",
            &[CreatedBranch {
                host: "github.com".into(),
                repo: "acme/app".into(),
                repo_id: Some(7),
                branch: "mine".into(),
                tip: tip.clone(),
                fast_forward_only: false,
            }],
        );

        let own = |chat: &str, project: &Path| {
            recorded
                .own_tip(project, chat, "github.com", 7, "mine")
                .map(|owned| owned.tip)
        };
        assert_eq!(own("chat-1", project.path()), Some(tip));
        assert_eq!(
            recorded.own_branches(project.path(), "chat-1", "github.com", 7),
            ["mine"]
        );
        // Another chat, and another project, own nothing.
        assert_eq!(own("chat-2", project.path()), None);
        let other = tempfile::tempdir().unwrap();
        assert_eq!(own("chat-1", other.path()), None);
    }

    /// What the production record ends and holds when a branch is gone from the forge (#7848):
    /// only the named chat's record of it ends, and while it stands no other chat's route may
    /// make the name again.
    #[test]
    fn only_a_chats_own_route_ends_its_record_and_no_other_chat_makes_the_name_meanwhile() {
        let config = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let other = tempfile::tempdir().unwrap();
        let recorded = ConfirmedRecorded::new(config.path().to_owned());
        let branch = [CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: "mine".into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        }];
        recorded.record_created(project.path(), "chat-1", &branch);
        let held = |chat: &str, project: &Path| {
            recorded
                .name_hold(project, chat, "github.com", 7, "mine")
                .is_some()
        };
        let owner = || recorded.branch_owner("github.com", 7, "mine");

        assert!(!held("chat-1", project.path()));
        assert!(held("chat-2", project.path()));
        assert!(held("chat-1", other.path()));
        // A project whose id can't be read holds every name, and says that is why (#9217).
        assert_eq!(
            recorded.name_hold(
                &project.path().join("gone"),
                "chat-1",
                "github.com",
                7,
                "free"
            ),
            Some(NameHold::ProjectIdUnread)
        );
        recorded.forget_created(project.path(), "chat-2", &branch);
        recorded.forget_created(other.path(), "chat-1", &branch);
        assert_eq!(owner().as_deref(), Some("chat-1"));

        recorded.forget_created(project.path(), "chat-1", &branch);
        assert_eq!(owner(), None);
        assert!(!held("chat-2", project.path()));
    }

    /// The two-chat record the sweep tests free: `chat-1` made `gone` and `kept`, `chat-2` `live`.
    fn made_by_two_chats(recorded: &ConfirmedRecorded, project: &Path) {
        let made = |branch: &str| CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: branch.into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        };
        recorded.record_created(project, "chat-1", &[made("gone"), made("kept")]);
        recorded.record_created(project, "chat-2", &[made("live")]);
    }

    /// Whether another chat of `project` is refused the name `branch`.
    fn held(recorded: &ConfirmedRecorded, project: &Path, branch: &str) -> bool {
        recorded
            .name_hold(project, "chat-9", "github.com", 7, branch)
            .is_some()
    }

    #[test]
    fn an_ended_chats_name_is_freed_once_the_forge_no_longer_lists_its_branch() {
        let config = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let recorded = ConfirmedRecorded::new(config.path().to_owned());
        made_by_two_chats(&recorded, project.path());
        let ended = || BTreeSet::from(["chat-1".to_owned()]);

        recorded.free_ended_with(project.path(), &ended, &|made| Ok(made.branch == "kept"));

        assert!(!held(&recorded, project.path(), "gone"));
        assert!(held(&recorded, project.path(), "kept"), "still listed");
        assert!(held(&recorded, project.path(), "live"), "its chat is live");
    }

    #[test]
    fn a_forge_that_does_not_answer_frees_no_name() {
        let config = tempfile::tempdir().unwrap();
        let project = tempfile::tempdir().unwrap();
        let recorded = ConfirmedRecorded::new(config.path().to_owned());
        made_by_two_chats(&recorded, project.path());
        let ended = || BTreeSet::from(["chat-1".to_owned(), "chat-2".to_owned()]);

        recorded.free_ended_with(project.path(), &ended, &|_| Err("502 Bad Gateway".into()));
        // And as the app reads it: a project that serves no such repo is not asked at all.
        recorded.free_ended(project.path(), &ended);

        for branch in ["gone", "kept", "live"] {
            assert!(held(&recorded, project.path(), branch), "{branch}");
        }
    }

    /// **Which records the production sweep asks the forge about, and as whom** (#9196): those of
    /// a repo a clone of the project is confirmed for, by that host and that numeric id, with the
    /// account chosen for it, while the clone is trusted at that address. The sign-ins, the trust
    /// and the confirmation are the real records; the forge is a stand-in that lists no branch.
    #[test]
    fn a_sweep_asks_only_of_a_confirmed_repo_as_its_chosen_account_while_the_clone_is_trusted() {
        use purlis_core::forge::Kind as ForgeKind;
        use purlis_core::forge::accounts::Method;
        use purlis_core::forge::confirmed::Candidate;
        use purlis_core::forge::route::HostScope;
        use purlis_core::forge::{Forge, ForgeError, http::TokenSource, transport};
        use purlis_core::forgewire::ExposeSecret as _;
        purlis_core::unsteered!();

        /// A forge that says who `login` is, that `acme/app` is repo 77 and that it has no
        /// branch, and keeps each path asked with the token it came with.
        struct Stand {
            login: &'static str,
            token: Arc<dyn TokenSource>,
            asked: Arc<Mutex<Vec<(String, String)>>>,
        }
        impl transport::Transport for Stand {
            fn send(
                &self,
                _: &Forge,
                call: &transport::Call,
            ) -> Result<transport::Reply, transport::NoAnswer> {
                let token = self.token.token().expect("a token").expose_secret().into();
                self.asked
                    .lock()
                    .unwrap()
                    .push((call.path().to_owned(), token));
                let out = match call.path() {
                    "repos/acme/app" => r#"{"id": 77}"#.to_owned(),
                    at if at.starts_with("repos/acme/app/git/matching-refs/") => "[]".to_owned(),
                    _ => format!(r#"{{"login": "{}"}}"#, self.login),
                };
                Ok(transport::Reply {
                    code: 0,
                    out,
                    err: String::new(),
                    status: Some(200),
                    headers: Vec::new(),
                })
            }
            fn check_auth(&self, _: &Forge) -> Result<(), ForgeError> {
                Ok(())
            }
        }

        let scope = HostScope::for_a_test();
        let config = tempfile::tempdir().unwrap();
        let home = config.path();
        let plane_dir = tempfile::tempdir().unwrap();
        let plane = std::fs::canonicalize(plane_dir.path()).unwrap();
        let clone = plane.join("workspaces/ws/app");
        std::fs::create_dir_all(&clone).unwrap();
        let ran = purlis_core::forklock::output(
            std::process::Command::new("git")
                .args(["init", "-q"])
                .current_dir(&clone),
        )
        .unwrap();
        assert!(ran.status.success(), "git init: {ran:?}");

        let asked: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
        let reach_as = |login: &'static str| {
            let asked = Arc::clone(&asked);
            move |_: &Forge,
                  token: Arc<dyn TokenSource>|
                  -> Result<Arc<dyn transport::Transport>, ForgeError> {
                Ok(Arc::new(Stand {
                    login,
                    token,
                    asked: Arc::clone(&asked),
                }))
            }
        };
        let client_id = purlis_core::forge::registration::on(ForgeKind::GitHub, "github.com")
            .expect("github.com has purlis's registration")
            .client_id;
        let sign_in = |login: &'static str, token: &str| {
            let granted = purlis_core::forge::oauth::Answer::of(
                200,
                &format!(
                    r#"{{"access_token": "{token}", "token_type": "bearer", "scope": "{}"}}"#,
                    accounts::needed(ForgeKind::GitHub).join(",")
                ),
            )
            .granted()
            .unwrap();
            accounts::sign_in_with_grant(
                &scope,
                home,
                accounts::keyring_at(home).as_ref(),
                &reach_as(login),
                ForgeKind::GitHub,
                "github.com",
                granted,
                Method::Device,
                client_id,
            )
            .unwrap()
        };
        sign_in("another", "sweep-OTHER-9196");
        let chosen = sign_in("octocat", "sweep-CHOSEN-9196");
        let trust_at = |place: &str| {
            purlis_core::forge::gitcredential::remote::record_for_a_test(home, &clone, place)
                .unwrap();
        };
        trust_at("github.com/acme/app");
        confirmed::confirm(
            &scope,
            home,
            &clone,
            &Candidate {
                kind: ForgeKind::GitHub,
                host: "github.com".into(),
                path: "acme/app".into(),
                repo_id: 77,
            },
            &chosen,
            &confirmed::application_of(home, &chosen).unwrap(),
        )
        .unwrap();

        let recorded = ConfirmedRecorded::new(home.to_owned());
        let made = |host: &str, repo_id: u64, branch: &str| CreatedBranch {
            host: host.into(),
            repo: "acme/app".into(),
            repo_id: Some(repo_id),
            branch: branch.into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        };
        recorded.record_created(
            &plane,
            "chat-1",
            &[
                made("ghe.example.com", 77, "other-host"),
                made("github.com", 78, "other-id"),
                made("github.com", 77, "one"),
                made("github.com", 77, "two"),
            ],
        );
        let ended = || BTreeSet::from(["chat-1".to_owned()]);
        let owner =
            |host: &str, repo_id: u64, branch: &str| recorded.branch_owner(host, repo_id, branch);
        let sweep = || {
            asked.lock().unwrap().clear();
            recorded.free_ended_over(&plane, &ended, &reach_as("octocat"));
            asked.lock().unwrap().clone()
        };

        let asks = sweep();
        let paths: Vec<&str> = asks.iter().map(|(at, _)| at.as_str()).collect();
        assert_eq!(
            paths,
            [
                "repos/acme/app",
                "repos/acme/app/git/matching-refs/heads/one?per_page=100",
                "repos/acme/app/git/matching-refs/heads/two?per_page=100",
            ],
            "the repo's id is read once, and no other host or repo is asked of"
        );
        assert!(asks.iter().all(|(_, token)| token == "sweep-CHOSEN-9196"));
        assert_eq!(owner("github.com", 77, "one"), None);
        assert_eq!(owner("github.com", 77, "two"), None);
        for (host, id, branch) in [
            ("ghe.example.com", 77, "other-host"),
            ("github.com", 78, "other-id"),
        ] {
            assert_eq!(
                owner(host, id, branch).as_deref(),
                Some("chat-1"),
                "{branch}"
            );
        }

        // The clone is trusted at another address now: the repo is not served, so not asked of.
        recorded.record_created(&plane, "chat-1", &[made("github.com", 77, "one")]);
        trust_at("github.com/acme/moved");
        assert!(sweep().is_empty());
        assert_eq!(owner("github.com", 77, "one").as_deref(), Some("chat-1"));
    }

    /// The project's committed key moves nothing through the records and the policy a route of the
    /// app reads until the person accepts it. Then the merge is the chat's to make, and no push is.
    #[test]
    fn a_chat_two_steps_above_a_head_stands_to_merge_it_only_once_the_committed_key_is_accepted() {
        use purlis_core::dispatchrecord::{
            self, Asker, ChatRef, Mode, Opening, Place, Worker, Worktree,
        };
        use purlis_core::enforcement;
        use purlis_core::forge::createdbranches::{HeadToMerge, NotOwned, Standing};

        /// The thread is no longer the app's, however the test ends.
        struct InTheApp;
        impl Drop for InTheApp {
            fn drop(&mut self) {
                enforcement::merge_lineage_accepted_on_this_thread(None);
                enforcement::in_the_app_on_this_thread(None);
            }
        }

        let config = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let project = std::fs::canonicalize(dir.path()).unwrap();
        let key = "[merge_lineage]\nreach = \"any\"\n";
        std::fs::write(project.join(purlis_core::plane::MANIFEST), key).unwrap();
        let recorded = ConfirmedRecorded::new(config.path().to_owned());
        let chat = |id: &str| ChatRef {
            chat: 1,
            id: Some(id.to_owned()),
            name: format!("the {id}"),
            persona: Some("builder".into()),
        };
        for (asker, worker) in [("top", "middle"), ("middle", "low")] {
            let opening = Opening {
                mode: Mode::Task,
                asker: Asker {
                    chat: chat(asker),
                    workspace: Some("alpha".into()),
                    ..Asker::default()
                },
                persona: Some("builder".into()),
                worker: Worker {
                    chat: chat(worker),
                    ..Worker::default()
                },
                task: None,
                place: Place {
                    workspace: Some("alpha".into()),
                    worktree: Some(Worktree {
                        repo: "app".into(),
                        piece: worker.into(),
                        branch: Some(format!("task/{worker}")),
                        there_before: false,
                        removed: None,
                        kept: Vec::new(),
                        rest: Default::default(),
                    }),
                    ..Place::default()
                },
                brief: "do it".into(),
                report_owed: true,
            };
            dispatchrecord::open(&project, opening, jiff::Timestamp::now()).unwrap();
        }
        let tip = "1".repeat(40);
        recorded.record_created(
            &project,
            "low",
            &[CreatedBranch {
                host: "github.com".into(),
                repo: "acme/app".into(),
                repo_id: Some(7),
                branch: "task/low".into(),
                tip: tip.clone(),
                fast_forward_only: false,
            }],
        );
        let stands = |chat: &str| {
            let head = HeadToMerge {
                host: "github.com",
                repo_id: 7,
                branch: "task/low",
                sha: &tip,
                request: None,
                base_ref: None,
            };
            recorded.standing(&project, chat, &head, &[]).standing
        };

        let _in_the_app = InTheApp;
        enforcement::in_the_app_on_this_thread(Some(true));
        assert_eq!(
            stands("top"),
            Standing::Not(Some(NotOwned::MoreThanOneStep {
                owner: Some("the low".to_owned()),
                the_key_alone: true,
            }))
        );
        assert_eq!(stands("middle"), Standing::RunningTask(tip.clone()));

        enforcement::merge_lineage_accepted_on_this_thread(Some(&project));
        assert_eq!(stands("top"), Standing::RunningTask(tip.clone()));
        let pushes = |chat: &str| recorded.own_tip(&project, chat, "github.com", 7, "task/low");
        assert_eq!(pushes("top"), None, "the reach is a merge's alone");
    }

    /// The route's own closure (`own_tip`, what `with_tips` calls at every update): a parent takes
    /// up the branch purlis cut for its ended direct child (ADR 0128, amended 2026-11-24), and
    /// nothing wider, through the production wiring and the app's own dispatch records.
    #[test]
    fn a_parent_takes_up_its_ended_childs_cut_branch_through_the_routes_own_tip() {
        use purlis_core::dispatchrecord::{
            self, Asker, ChatRef, Ending, Mode, Opening, Place, Worker, Worktree,
        };
        use purlis_core::forge::createdbranches::{
            self, HeadToMerge, NotOwned, OwnedTip, Standing, Via,
        };

        let config = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let project = std::fs::canonicalize(dir.path()).unwrap();
        let recorded = ConfirmedRecorded::new(config.path().to_owned());
        let chat = |id: &str| ChatRef {
            chat: 1,
            id: Some(id.to_owned()),
            name: "a chat".into(),
            persona: Some("builder".into()),
        };
        let now = "2026-11-24T10:00:00Z".parse().unwrap();
        let task = dispatchrecord::open(
            &project,
            Opening {
                mode: Mode::Task,
                asker: Asker {
                    chat: chat("parent"),
                    workspace: Some("alpha".into()),
                    ..Asker::default()
                },
                persona: Some("builder".into()),
                worker: Worker {
                    chat: chat("child"),
                    ..Worker::default()
                },
                task: None,
                place: Place {
                    workspace: Some("alpha".into()),
                    folder: None,
                    worktree: Some(Worktree {
                        repo: "app".into(),
                        piece: "work".into(),
                        branch: Some("task/work".into()),
                        there_before: false,
                        removed: None,
                        kept: Vec::new(),
                        rest: Default::default(),
                    }),
                    rest: Default::default(),
                },
                brief: "do it".into(),
                report_owed: true,
            },
            now,
        )
        .unwrap();
        let made = |branch: &str| CreatedBranch {
            host: "github.com".into(),
            repo: "acme/app".into(),
            repo_id: Some(7),
            branch: branch.into(),
            tip: "1".repeat(40),
            fast_forward_only: false,
        };
        // The child's confirmed pushes, as `record_created` writes them (the route's).
        recorded.record_created(&project, "child", &[made("task/work"), made("task/other")]);
        let tip = |chat: &str, branch: &str| {
            recorded
                .own_tip(&project, chat, "github.com", 7, branch)
                .map(|owned| owned.tip)
        };

        // What a merge alone may read of the head `branch` at `sha` * 40 (#9745, #10639).
        let stands = |chat: &str, branch: &str, sha: &str| {
            let head = HeadToMerge {
                host: "github.com",
                repo_id: 7,
                branch,
                sha: &sha.repeat(40),
                request: None,
                base_ref: None,
            };
            recorded.standing(&project, chat, &head, &[]).standing
        };
        // Whether a chat below `chat` pushed the head (#10668).
        let pushed_below = |chat: &str| {
            let head = HeadToMerge {
                host: "github.com",
                repo_id: 7,
                branch: "task/work",
                sha: &"1".repeat(40),
                request: None,
                base_ref: None,
            };
            recorded.standing(&project, chat, &head, &[]).below
        };
        let not = |why| Standing::Not(Some(why));
        let own = || {
            Standing::Own(OwnedTip {
                tip: "1".repeat(40),
                fast_forward_only: false,
                given: false,
            })
        };

        // A running child: nothing to push, and the parent alone may merge the branch cut for it.
        assert_eq!(tip("parent", "task/work"), None);
        assert_eq!(
            stands("parent", "task/work", "1"),
            Standing::RunningTask("1".repeat(40))
        );
        assert_eq!(stands("child", "task/work", "1"), own(), "its own push");
        assert!(pushed_below("parent").is_some(), "running");
        assert_eq!(pushed_below("child"), None, "its own push");
        assert_eq!(pushed_below("stranger"), None, "not its to merge");
        let not_cut = NotOwned::NotCut {
            branch: "task/other".to_owned(),
        };
        let not_above = NotOwned::NotAbove {
            owner: Some("a chat".to_owned()),
        };
        for (chat, branch, why) in [
            ("parent", "task/other", not_cut),
            ("stranger", "task/work", not_above),
        ] {
            assert_eq!(stands(chat, branch, "1"), not(why), "{chat} {branch}");
            assert_eq!(
                stands(chat, branch, "2"),
                not(NotOwned::MovedSince),
                "{chat} {branch}"
            );
        }
        assert_eq!(stands("parent", "task/none", "1"), not(NotOwned::Nobody));
        assert!(dispatchrecord::close(&project, &task.id, Ending::default(), now).unwrap());
        assert_eq!(
            stands("parent", "task/work", "1"),
            own(),
            "its ended task's"
        );
        assert!(pushed_below("parent").is_some(), "ended, and still not its");
        assert_eq!(pushed_below("child"), None);
        // Ended: the parent follows up the branch purlis cut, and no other the child made.
        assert_eq!(tip("parent", "task/work"), Some("1".repeat(40)));
        assert_eq!(tip("parent", "task/other"), None);
        // Not a stranger; the child keeps its own line.
        assert_eq!(tip("stranger", "task/work"), None);
        assert_eq!(
            tip("child", "task/work"),
            Some("1".repeat(40)),
            "its own line"
        );

        // The person's Allow on the branch is never lineage: the parent has no way to chain it.
        let project_id = purlis_core::scaffold::planefile::id_to_hold_by(&project).unwrap();
        createdbranches::record_via(
            config.path(),
            &project_id,
            "child",
            &[made("task/work")],
            Some(Via::Allow),
        )
        .unwrap();
        assert_eq!(tip("parent", "task/work"), None);
        assert_eq!(
            stands("parent", "task/work", "1"),
            not(NotOwned::DoesNotCount)
        );
    }

    /// A task waiting on its request keeps its branch: its own next push stands, its asking chat
    /// may merge the head and never push to it (S2).
    #[test]
    fn a_waiting_tasks_branch_is_its_own_to_push_and_its_askers_only_to_merge() {
        use purlis_core::dispatchrecord::waiting_fixture::{
            ASKER, BRANCH, TASK, waiting_task_fixture,
        };
        use purlis_core::forge::createdbranches::{HeadToMerge, Standing};
        let config = tempfile::tempdir().unwrap();
        let dir = tempfile::tempdir().unwrap();
        let project = std::fs::canonicalize(dir.path()).unwrap();
        waiting_task_fixture(&project);
        let recorded = ConfirmedRecorded::new(config.path().to_owned());
        let pushed = "1".repeat(40);
        recorded.record_created(
            &project,
            TASK,
            &[CreatedBranch {
                host: "github.com".into(),
                repo: "acme/app".into(),
                repo_id: Some(7),
                branch: BRANCH.into(),
                tip: pushed.clone(),
                fast_forward_only: false,
            }],
        );
        let may_push_from = |chat: &str| {
            recorded
                .own_tip(&project, chat, "github.com", 7, BRANCH)
                .map(|owned| owned.tip)
        };
        assert_eq!(may_push_from(TASK), Some(pushed.clone()));
        assert_eq!(may_push_from(ASKER), None);
        let head = HeadToMerge {
            host: "github.com",
            repo_id: 7,
            branch: BRANCH,
            sha: &pushed,
            request: None,
            base_ref: None,
        };
        let running_tasks_tip = match recorded.standing(&project, ASKER, &head, &[]).standing {
            Standing::RunningTask(tip) => Some(tip),
            Standing::Own(_) | Standing::Not(_) => None,
        };
        assert_eq!(running_tasks_tip, Some(pushed));
    }

    /// **[`ChatGate`], slice G's source as the route's gate, at its own seam** (#8959; journey J4
    /// runs with no gate): a run is given the chosen account's token for a repo its **project's**
    /// clones hold, confirmed by id, only once it is enrolled with that project, and nothing once
    /// it leaves. Another run, or a run enrolled with a project that has no such clone, is given
    /// nothing. The sign-in, the trust and the confirmation are the real records, under a temp
    /// config root; the forge that answers the sign-in is a stand-in.
    #[test]
    fn the_chat_gate_serves_a_run_its_projects_confirmed_clone_only_while_it_is_enrolled() {
        use purlis_core::forge::Kind as ForgeKind;
        use purlis_core::forge::accounts::Method;
        use purlis_core::forge::confirmed::Candidate;
        use purlis_core::forge::route::HostScope;
        purlis_core::unsteered!();
        const TOKEN: &str = "chat-GATE-seam-8959";

        /// A forge that says whose token it is.
        struct WhoAmI;
        impl purlis_core::forge::transport::Transport for WhoAmI {
            fn send(
                &self,
                _: &purlis_core::forge::Forge,
                _: &purlis_core::forge::transport::Call,
            ) -> Result<purlis_core::forge::transport::Reply, purlis_core::forge::transport::NoAnswer>
            {
                Ok(purlis_core::forge::transport::Reply {
                    code: 0,
                    out: r#"{"login": "octocat"}"#.to_string(),
                    err: String::new(),
                    status: Some(200),
                    headers: Vec::new(),
                })
            }
            fn check_auth(
                &self,
                _: &purlis_core::forge::Forge,
            ) -> Result<(), purlis_core::forge::ForgeError> {
                Ok(())
            }
        }

        let scope = HostScope::for_a_test();
        let config = tempfile::tempdir().unwrap();
        let home = config.path();
        let plane_dir = tempfile::tempdir().unwrap();
        let plane = std::fs::canonicalize(plane_dir.path()).unwrap();
        let clone = plane.join("workspaces/ws/app");
        std::fs::create_dir_all(&clone).unwrap();
        for args in [
            &["init", "-q"][..],
            &["remote", "add", "origin", "https://github.com/acme/app.git"][..],
        ] {
            let ran = purlis_core::forklock::output(
                std::process::Command::new("git")
                    .args(args)
                    .current_dir(&clone),
            )
            .unwrap();
            assert!(ran.status.success(), "git {args:?}: {ran:?}");
        }

        // The person signs in, trusts the clone and confirms its repo by id for that account.
        let granted = purlis_core::forge::oauth::Answer::of(
            200,
            &format!(
                r#"{{"access_token": "{TOKEN}", "token_type": "bearer", "scope": "{}"}}"#,
                accounts::needed(ForgeKind::GitHub).join(",")
            ),
        )
        .granted()
        .unwrap();
        let reach = |_: &purlis_core::forge::Forge,
                     _: Arc<dyn purlis_core::forge::http::TokenSource>|
         -> Result<
            Arc<dyn purlis_core::forge::transport::Transport>,
            purlis_core::forge::ForgeError,
        > { Ok(Arc::new(WhoAmI)) };
        let client_id = purlis_core::forge::registration::on(ForgeKind::GitHub, "github.com")
            .expect("github.com has purlis's registration")
            .client_id;
        let account = accounts::sign_in_with_grant(
            &scope,
            home,
            accounts::keyring_at(home).as_ref(),
            &reach,
            ForgeKind::GitHub,
            "github.com",
            granted,
            Method::Device,
            client_id,
        )
        .unwrap();
        purlis_core::forge::gitcredential::remote::record_for_a_test(
            home,
            &clone,
            "github.com/acme/app",
        )
        .unwrap();
        confirmed::confirm(
            &scope,
            home,
            &clone,
            &Candidate {
                kind: ForgeKind::GitHub,
                host: "github.com".into(),
                path: "acme/app".into(),
                repo_id: 77,
            },
            &account,
            &confirmed::application_of(home, &account).unwrap(),
        )
        .unwrap();

        let gate = ChatGate::new(ChatRoute::new(&scope, home));
        let request = |run: &str| CredentialRequest {
            kind: Kind::GitHub,
            host: "github.com".into(),
            port: 443,
            repo_id: Some(77),
            chat: ChatId::new(run),
            repo: "acme/app".into(),
        };
        assert!(
            gate.credential(&request("run-1")).is_err(),
            "a run not enrolled is given nothing"
        );

        gate.enrol("run-1", &plane);
        let given = gate
            .credential(&request("run-1"))
            .expect("an enrolled run is given the chosen account's token");
        assert_eq!(given.account.as_deref(), Some(account.id.as_str()));
        assert_eq!(given.secret.into_inner(), TOKEN);
        assert!(
            gate.credential(&request("run-2")).is_err(),
            "another run of the same project is not enrolled"
        );
        let elsewhere = tempfile::tempdir().unwrap();
        gate.enrol("run-3", elsewhere.path());
        assert!(
            gate.credential(&request("run-3")).is_err(),
            "a run of a project without the clone is given nothing"
        );

        gate.leave("run-1");
        assert!(
            gate.credential(&request("run-1")).is_err(),
            "a run that left is given nothing"
        );
        assert!(matches!(
            gate.refused(&request("run-1"), b"bad credentials"),
            purlis_core::forge::proxy::CredentialRefused::SignInAgain
        ));
    }
}
