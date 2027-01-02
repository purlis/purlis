// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The repos the person confirmed, and which of their accounts serves each** (ADR 0128 D4, and
//! D2's *several accounts on one host*).
//!
//! The forge proxy serves a repository only if the person **cloned it from the window, or told
//! purlis to trust the clone** ("Trust this clone"). A clone made from the CLI is outside the list
//! until then (#7196). This file is that list. Each entry records:
//!
//! - **the clone**, by the same key the trust list uses ([`crate::sandbox::local::clone_key`]: its
//!   real path and the identity of its `.git`), so a copy of the repo somewhere else, or another
//!   repository cloned into the same folder later, is not served. **This file adds to the trust
//!   list, it does not replace it**: `push-remotes.json` ([`super::gitcredential::PUSH_REMOTES`])
//!   is what a clone from the window and *Trust this clone* ([`super::gitcredential::vouch`])
//!   already write, and says only that the person trusts the clone at an address. This file adds
//!   what D4 needs and the address cannot say: the numeric id and the account. A repo is served
//!   only if both name it ([`serves`]);
//! - **the host, the `owner/name` and the numeric repo id**, read from the forge as the person
//!   when they pressed. A rename or a transfer does not change the id, so an alias that resolves
//!   to the same id is the same repo and a **lookalike with another id is not** ([`admission`]);
//! - **the account** that serves it (`purlis/@forge/<host>/<account>`'s id): a person may hold a
//!   personal and an enterprise-managed account on one host, and *which serves a project is the
//!   person's choice, made on the press that confirmed it* ([`choose_account`] changes it, on
//!   another press). **purlis never picks between two accounts on its own** ([`account_for`]);
//! - **the registration's client id** that signed the account in, so an account made through a
//!   lookalike application is not mistaken for purlis's.
//!
//! **Only the host writes it, and a chat cannot.** Every writer takes a [`HostScope`], refused
//! inside a chat's process tree, and the file is Machine, device-bound: a clone's own `.charter/`
//! is writable by a chat in that clone, so a list kept there would let a chat confirm itself.
//!
//! **Headless** use (CI, `purlis serve`) has no press: [`headless_repos`] reads the repos from the
//! token connection's own configuration, **in memory only, never written here**, and fails closed
//! on a list it cannot read.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering::Relaxed;
use std::sync::{Condvar, Mutex, PoisonError};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use std::sync::Arc;

use secrecy::SecretString;

use super::accounts::{self, ForgeAccount, Method, Reach, State};
use super::http::TokenSource;
use super::registration;
use super::route::HostScope;
use super::transport::{Call, NoAnswer, Reply, Transport};
use super::{Forge, ForgeError, Kind, host_of, host_ok, namespace_of};
use crate::secrets::keyring::Store;

/// The confirmed repos' file, in purlis's directory of the config home.
pub const FILE: &str = "forge-repos.json";

const VERSION: u64 = 1;

/// The most [`FILE`] may be. A person has a few hundred clones at most.
const MOST_BYTES: u64 = 4 << 20;

/// Where [`FILE`] is under the config home `config_root`.
pub fn path(config_root: &Path) -> PathBuf {
    crate::machine::dir(config_root).join(FILE)
}

static WRITING: Mutex<()> = Mutex::new(());

/// What the forge said of a repo when the person pressed: read as the person, never from a chat.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Candidate {
    pub kind: Kind,
    /// Lower-case, with a port when the web address has one.
    pub host: String,
    /// `owner/name` (GitHub) or `group/…/project` (GitLab), as the forge spells it.
    pub path: String,
    /// The forge's own number for the repo (GitHub's `id`, GitLab's project `id`).
    pub repo_id: u64,
}

/// One confirmed repo.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfirmedRepo {
    /// The clone's key ([`crate::sandbox::local::clone_key`]).
    pub clone_key: String,
    pub kind: Kind,
    pub host: String,
    /// Lower-case, no `.git`: what a request's path is compared with.
    pub path: String,
    pub repo_id: u64,
    /// The id of the account that serves it ([`ForgeAccount::id`]). **Empty while the person has
    /// not chosen** (several accounts are signed in on the host, and purlis never picks between
    /// them): the repo is recorded, and nothing serves it until [`choose_account`].
    pub account: String,
    /// The public client id of the application the account was signed in through: the host's
    /// pin at that press ([`application_of`]). Empty for a pasted token or an imported login,
    /// which no application granted.
    pub client_id: String,
}

impl ConfirmedRepo {
    /// The id the forge gave this repo when it was confirmed, for the proxy's [`AllowedRepo`]
    /// ([`crate::forge::proxy::AllowedRepo::with_forge_id`]).
    pub fn forge_id(&self) -> crate::forge::proxy::ForgeRepoId {
        crate::forge::proxy::ForgeRepoId::from_forge_read(self.repo_id)
    }
}

/// Asks the forge, **as the person**, which numeric id a repo has. The window's implementation
/// calls the forge with the sign-in; a test's answers from a table.
pub trait RepoLookup {
    fn repo_id(&self, account: &ForgeAccount, path: &str) -> Result<u64, String>;
}

/// **The window's [`RepoLookup`]**: asks the forge for the repo **as the account**, with its own
/// token, over `reach` (HTTPS in the app, a recorded forge in a test). GitHub: `GET repos/<path>`,
/// its `id`; GitLab: `GET projects/<path, percent-encoded>`, its `id`. A repo the account cannot
/// see is a refusal, never an id.
pub struct AsThePerson<'a> {
    pub keyring: &'a dyn Store,
    pub reach: Reach<'a>,
    /// The reads in flight to each host that every read waits its turn under: the app's is
    /// [`HostReads::process`], a test's its own.
    pub reads: &'a HostReads,
}

/// A token handed to the transport for one request.
struct Fixed(SecretString);

impl TokenSource for Fixed {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Ok(self.0.clone())
    }
}

/// What the forge says of a repo to the person's own account: what a chat's route is made from
/// (ADR 0128 D3a). A forge read at the start of a run, never a chat's word.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RepoRead {
    /// The forge's numeric id.
    pub id: u64,
    /// The repo's default branch, which a push is never allowed to move.
    pub default_branch: String,
    /// GitHub's GraphQL node id, where the forge gives one.
    pub node_id: Option<String>,
}

/// The most repos one [`AsThePerson::read_all`] asks about side by side (#8407): the threads one
/// start of a chat's route spawns. A start with a person's usual handful of repos takes about one
/// read. What one host is asked at once, across every start, is [`READS_PER_HOST`].
pub const READS_AT_ONCE: usize = 8;

/// The most reads of a repo in flight to one forge host at once, across the process (#8432). A
/// relaunch puts many chats back at once, and each start, runner forward and doctor row reads
/// its repos: without a limit shared by all of them, a slow self-hosted forge is asked 8 times
/// per chat at once and answers 429 or not at all. Each further read waits for one to finish. As
/// many as one start reads at once, so a lone start is as quick as it was.
pub const READS_PER_HOST: usize = READS_AT_ONCE;

/// The longest pause before asking a host again after it answered 429 (#8432), whatever its
/// `Retry-After` asks: a start a person waits on is not held up by much more.
const MOST_PAUSE: Duration = Duration::from_secs(3);

/// The pause before asking again after a 429 that names no `Retry-After` in seconds.
const PAUSE_WITHOUT_RETRY_AFTER: Duration = Duration::from_secs(1);

/// **The forge reads in flight, per host**, and the most each host is asked at once: a counting
/// semaphore keyed by host. [`Self::process`] is the one every read of the app waits under; a
/// test makes its own. In memory and in this process only: nothing is written, so there is no
/// store to give a tier (ADR 0069).
///
/// **A host that left a read unanswered is marked** until one of its reads is answered again:
/// a read waiting for a turn when that happens takes none while the mark stands, and fails in the
/// same words once no read of the host is in flight with the mark still there; a read in flight
/// that answers clears it, and the waiting reads take their turns. [`AsThePerson::read_all`] asks
/// a read failed so once more after the burst, unless the host is still marked then. A host that is down holds each read for the
/// whole deadline, so without the mark a relaunch with it unreachable would take a deadline for
/// every `most` reads waiting, twice. A read that finds a turn free is still asked, so the next
/// start finds out when the host is back.
pub struct HostReads {
    most: usize,
    /// Each host with a read in flight, waiting, or marked; a host with none has no entry.
    hosts: Mutex<BTreeMap<String, Host>>,
    one_ended: Condvar,
    /// How the pause before asking again is spent: a sleep, or a test's record of it.
    pause: Option<Box<dyn Fn(Duration) + Send + Sync>>,
}

impl std::fmt::Debug for HostReads {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HostReads")
            .field("most", &self.most)
            .field("hosts", &self.hosts)
            .finish_non_exhaustive()
    }
}

/// What [`HostReads`] knows of one host.
#[derive(Debug, Default)]
struct Host {
    in_flight: usize,
    waiting: usize,
    /// The words of the read it left unanswered, while no read of it has been answered since.
    unanswered: Option<String>,
    /// How many times a read of it was left unanswered: a waiter that saw this move fails.
    times_unanswered: u64,
}

impl Host {
    fn idle(&self) -> bool {
        self.in_flight == 0 && self.waiting == 0 && self.unanswered.is_none()
    }
}

/// How a read's ask of its host ended, for [`HostReads`] to keep.
enum Asked<'n> {
    /// The host answered, whatever it said.
    Answered,
    /// The host left it unanswered: a deadline passed or nothing came back.
    Unanswered(&'n str),
    /// The ask never reached the host: it says nothing of it.
    NotSent,
}

/// A read's turn on its host, given back when dropped.
struct Turn<'a> {
    reads: &'a HostReads,
    host: String,
}

/// `host` as [`HostReads`] keys it: [`address_of`]'s, lowercased, so `host` and `host:443` are
/// one host.
fn host_key(host: &str) -> String {
    let (bare, port) = address_of(host);
    format!("{}:{port}", bare.to_ascii_lowercase())
}

impl HostReads {
    /// At most `most` reads in flight to any one host (at least one).
    pub const fn new(most: usize) -> Self {
        Self {
            most: if most == 0 { 1 } else { most },
            hosts: Mutex::new(BTreeMap::new()),
            one_ended: Condvar::new(),
            pause: None,
        }
    }

    /// These reads, spending the pause before asking again with `pause` instead of a sleep.
    #[must_use]
    pub fn pausing(mut self, pause: impl Fn(Duration) + Send + Sync + 'static) -> Self {
        self.pause = Some(Box::new(pause));
        self
    }

    /// The process's own, at [`READS_PER_HOST`]: shared by every read of a repo the app makes.
    pub fn process() -> &'static HostReads {
        static PROCESS: HostReads = HostReads::new(READS_PER_HOST);
        &PROCESS
    }

    fn hosts(&self) -> std::sync::MutexGuard<'_, BTreeMap<String, Host>> {
        self.hosts.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Waits until `host` has fewer than the most reads in flight, then takes a turn on it. Fails
    /// with the host's own words when, while it waited, a read of the host was left unanswered
    /// and every read of it in flight then ended with none answered (#9832's review): one reset
    /// on a host that answers the rest costs no read waiting behind it.
    fn turn(&self, host: &str) -> Result<Turn<'_>, String> {
        let key = host_key(host);
        let mut hosts = self.hosts();
        let state = hosts.entry(key.clone()).or_default();
        let seen = state.times_unanswered;
        state.waiting += 1;
        let given = loop {
            let state = hosts.entry(key.clone()).or_default();
            // Left unanswered since this began to wait: it waits for the host's other reads in
            // flight, and fails only when each has ended with nothing answered since. One that
            // answers clears the mark, and this is asked in its turn.
            if state.times_unanswered != seen
                && let Some(said) = &state.unanswered
            {
                if state.in_flight == 0 {
                    break Err(said.clone());
                }
            } else if state.in_flight < self.most {
                state.in_flight += 1;
                break Ok(());
            }
            hosts = self
                .one_ended
                .wait(hosts)
                .unwrap_or_else(PoisonError::into_inner);
        };
        let state = hosts.entry(key.clone()).or_default();
        state.waiting -= 1;
        if state.idle() {
            hosts.remove(&key);
        }
        given.map(|()| Turn {
            reads: self,
            host: key,
        })
    }

    /// Whether a read of `host` was left unanswered and none has been answered since.
    fn is_dead(&self, host: &str) -> bool {
        self.hosts()
            .get(&host_key(host))
            .is_some_and(|state| state.unanswered.is_some())
    }

    /// The reads waiting for a turn on `host` now.
    #[cfg(test)]
    fn waiting(&self, host: &str) -> usize {
        self.hosts()
            .get(&host_key(host))
            .map_or(0, |state| state.waiting)
    }

    /// The pause before asking again.
    fn pause(&self, pause: Duration) {
        match &self.pause {
            Some(pause_with) => pause_with(pause),
            None => std::thread::sleep(pause),
        }
    }
}

impl Turn<'_> {
    /// The turn given back, keeping how its ask ended.
    fn end(self, asked: Asked<'_>) {
        let mut hosts = self.reads.hosts();
        let state = hosts.entry(self.host.clone()).or_default();
        match asked {
            Asked::Answered => state.unanswered = None,
            Asked::Unanswered(said) => {
                state.unanswered = Some(said.to_owned());
                state.times_unanswered += 1;
            }
            Asked::NotSent => {}
        }
    }
}

impl Drop for Turn<'_> {
    fn drop(&mut self) {
        let mut hosts = self.reads.hosts();
        if let Some(state) = hosts.get_mut(&self.host) {
            state.in_flight -= 1;
            if state.idle() {
                hosts.remove(&self.host);
            }
        }
        drop(hosts);
        // Waiters for every host share the one condvar; each looks again at its own.
        self.reads.one_ended.notify_all();
    }
}

/// A read that did not answer a repo: the person's words, and whether to ask once more.
struct Unread {
    said: String,
    /// Asked once more after the burst: the host timed out, gave no answer, or answered 429.
    again: bool,
    /// How long to wait before asking again: a 429's `Retry-After`, capped at [`MOST_PAUSE`].
    pause: Duration,
}

impl Unread {
    fn kept(said: String) -> Self {
        Self {
            said,
            again: false,
            pause: Duration::ZERO,
        }
    }
}

/// The most names one page of a branch listing holds, on either forge.
const PAGE: usize = 100;

/// **What one sweep of branches has read of its repos** ([`AsThePerson::branch_listed`]): the id
/// the forge gave each path, as each account was shown it. Kept for the sweep and no longer.
#[derive(Debug, Default)]
pub struct SeenRepos(std::collections::HashMap<(String, String), u64>);

impl AsThePerson<'_> {
    /// The repo at `path`, as `account` is shown it by its forge.
    pub fn read(&self, account: &ForgeAccount, path: &str) -> Result<RepoRead, String> {
        read_over(self.reach_as(account)?.as_ref(), self.reads, account, path).map_err(|u| u.said)
    }

    /// Each of `wanted`, answered as [`Self::read`] answers it and in the same order, for one
    /// start of a chat's route (#8407). Each account's token is read once and one transport is
    /// built for it, and the repos are read side by side, at most [`READS_AT_ONCE`] at a time and
    /// never more than [`READS_PER_HOST`] to a host with every other read of the process, so a
    /// start takes about its slowest read, not their sum. **A read the host timed out, gave no
    /// answer to, or answered 429 is asked once more, after all the others** (#8432), when the
    /// burst has passed and after the longest pause a 429 asked for; only then is it an error. A
    /// read of a host that has left a read unanswered with none answered since is not asked again
    /// ([`HostReads`]). Nothing is kept past the call: every answer is read now.
    pub fn read_all(&self, wanted: &[(&ForgeAccount, &str)]) -> Vec<Result<RepoRead, String>> {
        type Reached<'w> = (&'w ForgeAccount, Result<Arc<dyn Transport>, String>);
        let mut reached: Vec<Reached> = Vec::new();
        let over: Vec<usize> = wanted
            .iter()
            .map(|(account, _)| {
                if let Some(at) = reached.iter().position(|(have, _)| have == account) {
                    return at;
                }
                reached.push((account, self.reach_as(account)));
                reached.len() - 1
            })
            .collect();
        let read = |at: usize| {
            let (account, path) = wanted[at];
            match &reached[over[at]].1 {
                Ok(transport) => read_over(transport.as_ref(), self.reads, account, path),
                Err(why) => Err(Unread::kept(why.clone())),
            }
        };
        let mut answers = side_by_side(&(0..wanted.len()).collect::<Vec<_>>(), &read);
        let again: Vec<usize> = (0..wanted.len())
            .filter(|at| {
                matches!(&answers[*at], Err(unread) if unread.again)
                    && !self.reads.is_dead(&wanted[*at].0.host)
            })
            .collect();
        let pause = again
            .iter()
            .filter_map(|at| answers[*at].as_ref().err().map(|unread| unread.pause))
            .max()
            .unwrap_or_default();
        if !pause.is_zero() {
            self.reads.pause(pause);
        }
        for (at, answer) in again.iter().zip(side_by_side(&again, &read)) {
            answers[*at] = answer;
        }
        answers
            .into_iter()
            .map(|answer| answer.map_err(|unread| unread.said))
            .collect()
    }

    /// **Whether the forge lists `branch` in the repo at `path` whose id is `repo_id`**, as
    /// `account` is shown it now (#9196). `Ok(false)` only for a listing the forge answered that
    /// lacks the name: a refusal, no answer, an answer that does not read, another repo at the
    /// path, or a page too full to tell is an error, which says nothing of the branch. `seen` is
    /// the sweep's own, so a repo's id is read once for all its branches.
    pub fn branch_listed(
        &self,
        seen: &mut SeenRepos,
        account: &ForgeAccount,
        path: &str,
        repo_id: u64,
        branch: &str,
    ) -> Result<bool, String> {
        // A name that walks out of the listing's route is not sent.
        if !crate::heldact::valid_rev(branch) {
            return Err("the branch's name is not a name git allows".to_owned());
        }
        let transport = self.reach_as(account)?;
        let shown = (account.id.clone(), path.to_owned());
        let id = match seen.0.get(&shown) {
            Some(id) => *id,
            None => {
                let id = read_over(transport.as_ref(), self.reads, account, path)
                    .map_err(|unread| unread.said)?
                    .id;
                seen.0.insert(shown, id);
                id
            }
        };
        if id != repo_id {
            return Err(format!("{path} on {} is another repo now", account.host));
        }
        let (at, field, wanted) = match account.kind {
            // Every ref whose name starts with the branch's, a page of them.
            Kind::GitHub => (
                format!(
                    "repos/{path}/git/matching-refs/heads/{}?per_page={PAGE}",
                    super::held::quoted_path(branch)
                ),
                "ref",
                format!("refs/heads/{branch}"),
            ),
            // Every branch whose name holds the branch's, a page of them. GitLab reads a `$` that
            // ends a search as "ends with" and drops it from the name, so none is sent: the
            // names are compared whole here. (git allows no `^`, its other mark.)
            Kind::GitLab => (
                format!(
                    "projects/{}/repository/branches?search={}&per_page={PAGE}",
                    path.replace('/', "%2F"),
                    super::quote(branch.trim_end_matches('$'))
                ),
                "name",
                branch.to_owned(),
            ),
        };
        let forge = Forge {
            kind: account.kind,
            host: account.host.clone(),
        };
        let unread = || format!("{} did not list the branches of {path}", account.host);
        let reply = transport
            .send(&forge, &Call::get(at, super::STATUS_TIMEOUT))
            .map_err(|_| unread())?;
        if !reply.ok() {
            return Err(unread());
        }
        let listed: Vec<Value> = serde_json::from_str(&reply.out).map_err(|_| unread())?;
        let names = listed
            .iter()
            .map(|one| one.get(field).and_then(Value::as_str).ok_or_else(unread))
            .collect::<Result<Vec<_>, _>>()?;
        if names.contains(&wanted.as_str()) {
            return Ok(true);
        }
        // A full page may leave the name on the next one.
        if names.len() >= PAGE {
            return Err(unread());
        }
        Ok(false)
    }

    /// The transport to `account`'s forge, sending its own token: what each of its reads goes
    /// over.
    fn reach_as(&self, account: &ForgeAccount) -> Result<Arc<dyn Transport>, String> {
        let token = accounts::token(self.keyring, account)?.ok_or_else(|| {
            format!(
                "{} on {} is signed out. Sign in first, then trust the clone.",
                account.login, account.host
            )
        })?;
        let forge = Forge {
            kind: account.kind,
            host: account.host.clone(),
        };
        (self.reach)(&forge, Arc::new(Fixed(token))).map_err(|e| e.to_string())
    }
}

/// `read` of each of `ats`, at most [`READS_AT_ONCE`] at a time, answered in the order of `ats`.
fn side_by_side<T: Send>(ats: &[usize], read: &(dyn Fn(usize) -> T + Sync)) -> Vec<T> {
    let next = AtomicUsize::new(0);
    // What each read starts counts where this thread's does (#7892).
    let counting = crate::forklock::counting::carried();
    let mut answers: Vec<(usize, T)> = std::thread::scope(|scope| {
        let workers: Vec<_> = (0..ats.len().min(READS_AT_ONCE))
            .map(|_| {
                scope.spawn(|| {
                    counting.within(|| {
                        let mut done = Vec::new();
                        loop {
                            let n = next.fetch_add(1, Relaxed);
                            let Some(at) = ats.get(n) else {
                                break done;
                            };
                            done.push((n, read(*at)));
                        }
                    })
                })
            })
            .collect();
        workers
            .into_iter()
            .flat_map(|worker| {
                worker
                    .join()
                    .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
            })
            .collect()
    });
    answers.sort_by_key(|(n, _)| *n);
    answers.into_iter().map(|(_, answer)| answer).collect()
}

/// How long a 429 `reply` asks to be left alone: its `Retry-After` in seconds, at most
/// [`MOST_PAUSE`], or [`PAUSE_WITHOUT_RETRY_AFTER`] when it names none (or names a date).
fn retry_after(reply: &Reply) -> Duration {
    reply
        .header("retry-after")
        .and_then(|after| after.trim().parse::<u64>().ok())
        .map_or(PAUSE_WITHOUT_RETRY_AFTER, |secs| {
            Duration::from_secs(secs).min(MOST_PAUSE)
        })
}

/// The repo at `path` of `forge`, as the token `transport` sends is shown it: a token that is no
/// account's of this machine ([`crate::forge::hostroute::give`]).
#[cfg(unix)]
pub(super) fn read_with(
    transport: &dyn Transport,
    forge: &Forge,
    path: &str,
) -> Result<RepoRead, String> {
    let nobody = ForgeAccount {
        id: String::new(),
        kind: forge.kind,
        host: forge.host.clone(),
        login: "this token".to_owned(),
        method: super::accounts::Method::Pat,
        state: super::accounts::State::SignedIn,
        scopes: None,
        client_id: None,
    };
    read_over(transport, HostReads::process(), &nobody, path).map_err(|unread| unread.said)
}

/// The repo at `path`, as `account` is shown it by its forge over `transport`, in a turn of
/// `reads` on its host.
fn read_over(
    transport: &dyn Transport,
    reads: &HostReads,
    account: &ForgeAccount,
    path: &str,
) -> Result<RepoRead, Unread> {
    let forge = Forge {
        kind: account.kind,
        host: account.host.clone(),
    };
    let at = match account.kind {
        Kind::GitHub => format!("repos/{path}"),
        Kind::GitLab => format!("projects/{}", path.replace('/', "%2F")),
    };
    let unreached = |said: &str| {
        format!(
            "purlis could not reach {}: {said}. Check the host and your connection.",
            account.host
        )
    };
    // A read waiting while its host left every read in flight unanswered fails in that read's
    // words, and is asked once more after the burst unless the host is still marked then.
    let turn = reads.turn(&account.host).map_err(|said| Unread {
        said: unreached(&said),
        again: true,
        pause: Duration::ZERO,
    })?;
    let sent = transport.send(&forge, &Call::get(at, super::STATUS_TIMEOUT));
    // A deadline passed or nothing came back; a request refused, held back or failed before it
    // was sent (the account's own token, say) says nothing of the host.
    let unanswered = sent.as_ref().err().and_then(|no| match no {
        NoAnswer::Timeout(said) | NoAnswer::Missing(said) => Some(said.as_str()),
        NoAnswer::Unsent(_) | NoAnswer::Refused(_) | NoAnswer::HeldBack { .. } => None,
    });
    turn.end(match (&sent, unanswered) {
        (Ok(_), _) => Asked::Answered,
        (Err(_), Some(said)) => Asked::Unanswered(said),
        (Err(_), None) => Asked::NotSent,
    });
    let again = unanswered.is_some();
    let reply = sent.map_err(|no| Unread {
        said: unreached(no.said()),
        again,
        pause: Duration::ZERO,
    })?;
    if reply.status == Some(429) {
        return Err(Unread {
            said: format!(
                "{} asked purlis to slow down (HTTP 429) when it read {path}. Try again in a \
                 minute.",
                account.host
            ),
            again: true,
            pause: retry_after(&reply),
        });
    }
    if !reply.ok() {
        return Err(Unread::kept(format!(
            "{} did not show {path} to {}. Check that this account can see the repo, then try \
             again.",
            account.host, account.login
        )));
    }
    let body = serde_json::from_str::<Value>(&reply.out).ok();
    let text = |key: &str| {
        body.as_ref()
            .and_then(|body| body.get(key))
            .and_then(Value::as_str)
            .map(str::to_owned)
    };
    let id = body
        .as_ref()
        .and_then(|body| body.get("id").and_then(Value::as_u64))
        .filter(|id| *id != 0)
        .ok_or_else(|| {
            Unread::kept(format!(
                "{} answered without saying which repo {path} is, so nothing was recorded.",
                account.host
            ))
        })?;
    Ok(RepoRead {
        id,
        default_branch: text("default_branch").unwrap_or_default(),
        node_id: text("node_id"),
    })
}

impl RepoLookup for AsThePerson<'_> {
    fn repo_id(&self, account: &ForgeAccount, path: &str) -> Result<u64, String> {
        self.read(account, path).map(|read| read.id)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct OnDisk {
    #[serde(default)]
    version: u64,
    #[serde(default)]
    repos: Vec<Value>,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

#[derive(Serialize, Deserialize)]
struct Entry {
    clone_key: String,
    kind: String,
    host: String,
    path: String,
    repo_id: u64,
    account: String,
    client_id: String,
    #[serde(flatten)]
    rest: Map<String, Value>,
}

fn read(config_root: &Path) -> Result<OnDisk, String> {
    let at = path(config_root);
    let file = match std::fs::File::open(&at) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(OnDisk::default()),
        Err(e) => return Err(format!("purlis cannot read {}: {e}", at.display())),
    };
    let mut text = String::new();
    std::io::Read::read_to_string(&mut std::io::Read::take(file, MOST_BYTES + 1), &mut text)
        .map_err(|e| format!("purlis cannot read {}: {e}", at.display()))?;
    if text.len() as u64 > MOST_BYTES {
        return Err(format!(
            "{} is larger than a list of repos can be",
            at.display()
        ));
    }
    serde_json::from_str(&text)
        .map_err(|e| format!("{} is not a list of confirmed repos: {e}", at.display()))
}

fn write(config_root: &Path, mut file: OnDisk) -> Result<(), String> {
    file.version = VERSION;
    let at = path(config_root);
    let dir = crate::machine::private_dir(config_root)
        .map_err(|e| format!("purlis cannot write {}: {e}", at.display()))?;
    let text = serde_json::to_string_pretty(&file).unwrap_or_default() + "\n";
    crate::machine::write_beside(config_root, &dir.join(FILE), text.as_bytes())
        .map_err(|e| format!("purlis cannot write {}: {e}", at.display()))
}

fn repo_of(value: &Value) -> Option<ConfirmedRepo> {
    let entry: Entry = serde_json::from_value(value.clone()).ok()?;
    let kind = Kind::parse(&entry.kind)?;
    let usable = host_ok(&entry.host)
        && entry.host == entry.host.to_ascii_lowercase()
        && entry.repo_id != 0
        && normalised_path(kind, &entry.path).as_deref() == Some(entry.path.as_str());
    usable.then_some(ConfirmedRepo {
        clone_key: entry.clone_key,
        kind,
        host: entry.host,
        path: entry.path,
        repo_id: entry.repo_id,
        account: entry.account,
        client_id: entry.client_id,
    })
}

/// A repo's path as it is compared: lower case, no `.git`, no leading or trailing `/`; two
/// segments on GitHub, two or more on GitLab, each of letters, digits, `.`, `_` and `-`, and
/// never `.` or `..`.
pub fn normalised_path(kind: Kind, path: &str) -> Option<String> {
    let lowered = path.trim_matches('/').to_ascii_lowercase();
    let bare = lowered.strip_suffix(".git").unwrap_or(&lowered);
    let segments: Vec<&str> = bare.split('/').collect();
    let count_ok = match kind {
        Kind::GitHub => segments.len() == 2,
        Kind::GitLab => segments.len() >= 2,
    };
    let segments_ok = segments.iter().all(|s| {
        !s.is_empty()
            && *s != "."
            && *s != ".."
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    });
    (count_ok && segments_ok).then(|| segments.join("/"))
}

/// The key the list names `clone` by: the trust list's own.
fn clone_key(clone: &Path) -> String {
    crate::sandbox::local::clone_key(clone)
}

/// **The application `account` was signed in through, as the host pins it now** (D1.3 rule 2, D4):
/// what a repo is recorded with, and what serving it is checked against. A browser sign-in is
/// through the application its account recorded, and it counts only while the host's pin still
/// names that very one: a pin the person changed since, or took away, makes it another
/// application's, and the answer is a refusal that says what to do. A browser sign-in made before
/// the id was kept, on a host purlis has its own application for, is that application's. A pasted
/// token and an imported login were granted by no application, and answer an empty id.
pub fn application_of(config_root: &Path, account: &ForgeAccount) -> Result<String, String> {
    if matches!(account.method, Method::Pat | Method::Import) {
        return Ok(String::new());
    }
    let current =
        registration::resolve(config_root, account.kind, &account.host)?.map(|r| r.client_id);
    match (current, account.client_id.as_deref()) {
        (Some(now), Some(signed_in_through)) if now == signed_in_through => Ok(now.to_string()),
        (Some(now), None) if registration::on(account.kind, &account.host).is_some() => {
            Ok(now.to_string())
        }
        _ => Err(application_changed_said(account)),
    }
}

/// What the person is told when an account's application is not the host's pinned one.
pub fn application_changed_said(account: &ForgeAccount) -> String {
    format!(
        "{} now uses a different application than the one {} on {} signed in through, so purlis \
         does not use that sign-in. Check the application in Settings › You › Accounts and sign \
         in again.",
        account.host, account.login, account.host
    )
}

/// **The press that confirms a repo** (D4): records `candidate` for `clone`, served by `account`,
/// which was signed in through `client_id`. Refused unless the account is signed in on the same
/// forge and host as the repo, so a repo is never served by an account of another host. A repo
/// already confirmed for that clone (the same host and numeric id) is updated in place, its
/// account and path replaced: a rename is the same repo.
pub fn confirm(
    _host: &HostScope,
    config_root: &Path,
    clone: &Path,
    candidate: &Candidate,
    account: &ForgeAccount,
    client_id: &str,
) -> Result<ConfirmedRepo, String> {
    if account.kind != candidate.kind || !account.host.eq_ignore_ascii_case(&candidate.host) {
        return Err(format!(
            "{} is not signed in to {}, so it cannot serve a repo there. Choose an account on {}.",
            account.login, candidate.host, candidate.host
        ));
    }
    if account.state != State::SignedIn {
        return Err(format!(
            "{} on {} is signed out. Sign in first, then trust the clone.",
            account.login, account.host
        ));
    }
    if candidate.repo_id == 0 {
        return Err(format!(
            "{} did not say which repo this is, so nothing was recorded.",
            candidate.host
        ));
    }
    let path = normalised_path(candidate.kind, &candidate.path).ok_or_else(|| {
        format!(
            "{} is not a repo path on {}, so nothing was recorded.",
            candidate.path, candidate.host
        )
    })?;
    let host = candidate.host.to_ascii_lowercase();
    if !host_ok(&host) {
        return Err(format!("{host} is not a host, so nothing was recorded."));
    }
    let key = clone_key(clone);
    let entry = serde_json::json!({
        "clone_key": key,
        "kind": candidate.kind.word(),
        "host": host,
        "path": path,
        "repo_id": candidate.repo_id,
        "account": account.id,
        "client_id": client_id,
    });
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(config_root)?;
    let same = file.repos.iter().position(|value| {
        repo_of(value).is_some_and(|r| {
            r.clone_key == key
                && r.kind == candidate.kind
                && r.host == host
                && r.repo_id == candidate.repo_id
        })
    });
    match same {
        Some(at) => file.repos[at] = entry,
        None => file.repos.push(entry),
    }
    write(config_root, file)?;
    Ok(ConfirmedRepo {
        clone_key: key,
        kind: candidate.kind,
        host,
        path,
        repo_id: candidate.repo_id,
        account: account.id.clone(),
        client_id: client_id.to_string(),
    })
}

/// **Records a repo whose account the person has not chosen yet** (D2: several accounts are signed
/// in on the host, and purlis never picks between them). The repo is on the list by its numeric
/// id with **no account**, so the project accounts list shows it and asks, and nothing serves it
/// until [`choose_account`]. A repo already recorded for that clone keeps the account it has: a
/// second look at the clone never undoes a choice.
pub fn record_unchosen(
    _host: &HostScope,
    config_root: &Path,
    clone: &Path,
    candidate: &Candidate,
) -> Result<ConfirmedRepo, String> {
    let path = normalised_path(candidate.kind, &candidate.path).ok_or_else(|| {
        format!(
            "{} is not a repo path on {}, so nothing was recorded.",
            candidate.path, candidate.host
        )
    })?;
    let host = candidate.host.to_ascii_lowercase();
    if !host_ok(&host) || candidate.repo_id == 0 {
        return Err(format!(
            "{} did not say which repo this is, so nothing was recorded.",
            candidate.host
        ));
    }
    let key = clone_key(clone);
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(config_root)?;
    let same = file.repos.iter().position(|value| {
        repo_of(value).is_some_and(|r| {
            r.clone_key == key
                && r.kind == candidate.kind
                && r.host == host
                && r.repo_id == candidate.repo_id
        })
    });
    if let Some(repo) = same.and_then(|at| repo_of(&file.repos[at])) {
        return Ok(repo);
    }
    file.repos.push(serde_json::json!({
        "clone_key": key,
        "kind": candidate.kind.word(),
        "host": host,
        "path": path,
        "repo_id": candidate.repo_id,
        "account": "",
        "client_id": "",
    }));
    write(config_root, file)?;
    Ok(ConfirmedRepo {
        clone_key: key,
        kind: candidate.kind,
        host,
        path,
        repo_id: candidate.repo_id,
        account: String::new(),
        client_id: String::new(),
    })
}

/// **Clones from the window, and "Trust this clone"** (D4): reads which repo `remote_url` is on
/// the forge, **as the person and through `lookup`**, then confirms it for `clone`. The repo is
/// named by the clone's remote, but trusted by the id the forge gave it. Refused when the
/// remote is on another host than `account`, or names no repo.
pub fn record_clone(
    host: &HostScope,
    config_root: &Path,
    clone: &Path,
    remote_url: &str,
    lookup: &dyn RepoLookup,
    account: &ForgeAccount,
    client_id: &str,
) -> Result<ConfirmedRepo, String> {
    let candidate = candidate_of(remote_url, lookup, account)?;
    confirm(host, config_root, clone, &candidate, account, client_id)
}

/// What the forge says `remote_url` is, read through `lookup` as `account`: the host, the path and
/// the numeric id. Refused when the remote is on another host than `account`, or names no repo.
pub fn candidate_of(
    remote_url: &str,
    lookup: &dyn RepoLookup,
    account: &ForgeAccount,
) -> Result<Candidate, String> {
    let named = host_port_of(remote_url);
    if named.is_empty() || !named.eq_ignore_ascii_case(&account.host) {
        let on = if named.is_empty() { "no host" } else { &named };
        return Err(format!(
            "This clone's remote is on {on}, and {} is signed in to {}. Choose an account on {on}.",
            account.login, account.host
        ));
    }
    let path = namespace_of(remote_url)
        .and_then(|raw| normalised_path(account.kind, &raw))
        .ok_or_else(|| {
            "This clone's remote does not name a repo on the forge, so it was not trusted."
                .to_string()
        })?;
    let repo_id = lookup.repo_id(account, &path)?;
    Ok(Candidate {
        kind: account.kind,
        host: account.host.clone(),
        path,
        repo_id,
    })
}

/// **The one of `repos` that `remote_url` names**, by host, port and path, where one does. It
/// only picks: nothing of the URL is taken from it.
pub(crate) fn named_by<'a>(
    repos: &'a [ConfirmedRepo],
    remote_url: &str,
) -> Option<&'a ConfirmedRepo> {
    let named = host_port_of(remote_url);
    let path = namespace_of(remote_url)?;
    repos.iter().find(|repo| {
        !named.is_empty()
            && address_of(&named) == address_of(&repo.host)
            && normalised_path(repo.kind, &path).as_deref() == Some(repo.path.as_str())
    })
}

/// The host of `url` as a web address names it: with its port for `http` and `https`, where it
/// is part of the host a forge signs in on; without it for `ssh` and scp-style, where it is not.
fn host_port_of(url: &str) -> String {
    let host = host_of(url);
    let url = url.trim();
    for scheme in ["https://", "http://"] {
        let Some(rest) = url
            .get(..scheme.len())
            .filter(|head| head.eq_ignore_ascii_case(scheme))
            .map(|_| &url[scheme.len()..])
        else {
            continue;
        };
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        let authority = authority.rsplit('@').next().unwrap_or(authority);
        if let Some((_, port)) = authority.rsplit_once(':')
            && !port.is_empty()
            && port.bytes().all(|b| b.is_ascii_digit())
        {
            return format!("{host}:{port}");
        }
    }
    host
}

/// A confirmed host as the address the proxy reaches: the bare host and its port, with the
/// default `https` port (443) written out for an entry that names none (an `ssh` or scp-style
/// remote, whose port is not the forge's web one).
pub fn address_of(host: &str) -> (String, u16) {
    if let Some((bare, port)) = host.rsplit_once(':')
        && !bare.is_empty()
        && let Ok(port) = port.parse::<u16>()
    {
        return (bare.to_string(), port);
    }
    (host.to_string(), 443)
}

/// Every repo confirmed for `clone`.
pub fn repos_of_clone(config_root: &Path, clone: &Path) -> Result<Vec<ConfirmedRepo>, String> {
    let key = clone_key(clone);
    Ok(read(config_root)?
        .repos
        .iter()
        .filter_map(repo_of)
        .filter(|r| r.clone_key == key)
        .collect())
}

/// **The one repo `clone` is of now**: the confirmed one at the address the person trusts the clone
/// at. `None` where the clone is not trusted, or where the list holds no such repo, more than one,
/// or does not read.
pub fn repo_of_clone_now(config_root: &Path, clone: &Path) -> Option<ConfirmedRepo> {
    let place = super::gitcredential::vouch::recorded_remote(config_root, clone)?;
    let mut there = repos_of_clone(config_root, clone)
        .ok()?
        .into_iter()
        .filter(|repo| trusted_address_is(&place, &repo.host, &repo.path));
    there.next().filter(|_| there.next().is_none())
}

/// What the list says of a request that names `path` on `host`, whose repo the forge says has
/// `id_of_path` (the proxy asks, and a request's own words are never trusted for it).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Admission {
    /// Confirmed under this very path.
    Confirmed(ConfirmedRepo),
    /// Confirmed under **another path with the same id**: the repo was renamed or transferred, and
    /// the old address still reaches it. The same repo.
    Alias(ConfirmedRepo),
    /// Not confirmed: no entry, or an entry with **another id** under this path (a lookalike, or a
    /// name that now belongs to a different repo).
    NotConfirmed,
}

/// Whether the request for `path` on `host` is for a repo confirmed for `clone`, by **numeric id**.
pub fn admission(
    config_root: &Path,
    clone: &Path,
    kind: Kind,
    host: &str,
    path: &str,
    id_of_path: u64,
) -> Result<Admission, String> {
    let Some(path) = normalised_path(kind, path) else {
        return Ok(Admission::NotConfirmed);
    };
    let found = repos_of_clone(config_root, clone)?
        .into_iter()
        .find(|r| r.kind == kind && r.host.eq_ignore_ascii_case(host) && r.repo_id == id_of_path);
    Ok(match found {
        Some(r) if r.path == path => Admission::Confirmed(r),
        Some(r) => Admission::Alias(r),
        None => Admission::NotConfirmed,
    })
}

/// Whether the address the person trusted a clone at (`<host>/<owner>/<repo>`, as the trust list
/// holds it) is the `host` and `path` of a confirmed repo. The one comparison [`serves`] and the
/// list of unconfirmed clones both make.
pub(crate) fn trusted_address_is(place: &str, host: &str, path: &str) -> bool {
    let place = place.trim_end_matches('/').to_ascii_lowercase();
    let place = place.strip_suffix(".git").unwrap_or(&place);
    place == format!("{host}/{path}")
}

/// **Whether the proxy may serve a request for `path` on `host`** from `clone`: the person trusts
/// the clone (a clone from the window, or *Trust this clone*: [`super::gitcredential::vouch`]) **and**
/// this list holds the repo by numeric id ([`admission`]). Either alone is not enough: a trusted
/// clone with no confirmed id has never had its repo read from the forge as the person, and a
/// confirmed id on a clone the person no longer trusts is not theirs to serve.
pub fn serves(
    config_root: &Path,
    clone: &Path,
    kind: Kind,
    host: &str,
    path: &str,
    id_of_path: u64,
) -> Result<Admission, String> {
    if !super::gitcredential::vouch::trusted(config_root, clone) {
        return Ok(Admission::NotConfirmed);
    }
    let admitted = admission(config_root, clone, kind, host, path, id_of_path)?;
    let (Admission::Confirmed(repo) | Admission::Alias(repo)) = &admitted else {
        return Ok(admitted);
    };
    // The address the person trusted the clone at must still be the entry's: a remote that was
    // recorded again or moved since (`remote::record`, `remote::moved`) is another repo's address,
    // and what was read from the forge for the old one says nothing of it.
    let recorded = super::gitcredential::vouch::recorded_remote(config_root, clone);
    let same = recorded
        .as_deref()
        .is_some_and(|place| trusted_address_is(place, &repo.host, &repo.path));
    if !same {
        return Ok(Admission::NotConfirmed);
    }
    // The application the repo was recorded under must still be the host's pin (D1.3 rule 2): a
    // pin changed since means the account that serves it is another application's.
    if !repo.client_id.is_empty() {
        let current = registration::resolve(config_root, repo.kind, &repo.host)?
            .map(|r| r.client_id.to_string());
        if current.as_deref() != Some(repo.client_id.as_str()) {
            if let Some(account) = accounts::listed(config_root)?
                .into_iter()
                .find(|a| a.id == repo.account)
            {
                super::refresh::raise_once(&account, &super::refresh::Trouble::PinChanged);
            }
            return Ok(Admission::NotConfirmed);
        }
    }
    Ok(admitted)
}

/// **The press that changes which account serves a confirmed repo** (D2): the account must be
/// signed in on the repo's own host. The repo is named by its clone's key and its numeric id, as
/// [`all`] lists them.
pub fn choose_account(
    _host: &HostScope,
    config_root: &Path,
    clone_key: &str,
    kind: Kind,
    host: &str,
    repo_id: u64,
    account: &ForgeAccount,
) -> Result<ConfirmedRepo, String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(config_root)?;
    let at = file
        .repos
        .iter()
        .position(|value| {
            repo_of(value).is_some_and(|r| {
                r.clone_key == clone_key
                    && r.kind == kind
                    && r.host.eq_ignore_ascii_case(host)
                    && r.repo_id == repo_id
            })
        })
        .ok_or_else(|| "That clone is not trusted yet. Trust it first.".to_string())?;
    let repo = repo_of(&file.repos[at]).ok_or_else(|| "That entry cannot be read.".to_string())?;
    if account.kind != repo.kind || !account.host.eq_ignore_ascii_case(&repo.host) {
        return Err(format!(
            "{} is not an account on {}, so it cannot serve this repo.",
            account.login, repo.host
        ));
    }
    if account.state != State::SignedIn {
        return Err(format!(
            "{} on {} is signed out. Sign in first.",
            account.login, account.host
        ));
    }
    // The repo is then served through the application this account is signed in through.
    let client_id = application_of(config_root, account)?;
    if let Some(Value::Object(fields)) = file.repos.get_mut(at) {
        fields.insert("account".to_string(), Value::String(account.id.clone()));
        fields.insert("client_id".to_string(), Value::String(client_id.clone()));
    }
    write(config_root, file)?;
    Ok(ConfirmedRepo {
        account: account.id.clone(),
        client_id,
        ..repo
    })
}

/// Every confirmed repo on this machine, in the order they were confirmed: what Settings lists.
pub fn all(config_root: &Path) -> Result<Vec<ConfirmedRepo>, String> {
    Ok(read(config_root)?
        .repos
        .iter()
        .filter_map(repo_of)
        .collect())
}

/// The key `clone` is named by in this list.
pub fn key_of_clone(clone: &Path) -> String {
    clone_key(clone)
}

/// The address (`<host>/<owner>/<repo>`) the trust list holds for `clone`, when the person trusts
/// it.
pub fn trusted_place(config_root: &Path, clone: &Path) -> Option<String> {
    super::gitcredential::read_push_remotes(config_root)
        .get(&clone_key(clone))
        .cloned()
}

/// **Confirms the clone the person trusts** (a clone from the window, or *Trust this clone*): the
/// address the trust list holds for it ([`super::gitcredential::vouch::trusted`] says whether
/// there is one) is read from the forge as `account`, and recorded. Refused when the clone is not
/// trusted, or its trusted address is on another host than the account.
pub fn confirm_trusted(
    host: &HostScope,
    config_root: &Path,
    clone: &Path,
    lookup: &dyn RepoLookup,
    account: &ForgeAccount,
    client_id: &str,
) -> Result<ConfirmedRepo, String> {
    let place = trusted_place(config_root, clone)
        .ok_or_else(|| "That clone is not trusted yet. Trust it first.".to_string())?;
    record_clone(
        host,
        config_root,
        clone,
        &format!("https://{place}"),
        lookup,
        account,
        client_id,
    )
}

/// Takes the confirmation of every repo of `clone` away (the person no longer trusts it, or trusts
/// it again and it is read afresh). A clone that is gone has no identity to read: use
/// [`forget_by_key`] with the key taken before it was removed ([`key_of_clone`]).
pub fn forget_clone(host: &HostScope, config_root: &Path, clone: &Path) -> Result<(), String> {
    forget_by_key(host, config_root, &clone_key(clone))
}

/// **The repos confirmed under one of `from`, a clone's keys from before #8359, named by `to`, its
/// key now** ([`crate::rekey`]): each entry keeps everything else it holds. An entry that names a
/// repo already confirmed under `to` is dropped as the same one, never kept twice. The number of
/// entries that moved. Nothing is written where none did; a file that cannot be read is an error,
/// and nothing is moved.
pub(crate) fn rekey(config_root: &Path, from: &[String], to: &str) -> Result<usize, String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(config_root)?;
    let held: Vec<(Kind, String, String, u64)> = file
        .repos
        .iter()
        .filter_map(repo_of)
        .filter(|repo| repo.clone_key == to)
        .map(|repo| (repo.kind, repo.host, repo.path, repo.repo_id))
        .collect();
    let mut moved = 0;
    let mut kept = Vec::with_capacity(file.repos.len());
    for mut value in std::mem::take(&mut file.repos) {
        let old = value
            .get("clone_key")
            .and_then(Value::as_str)
            .is_some_and(|key| from.iter().any(|one| one == key));
        if !old {
            kept.push(value);
            continue;
        }
        moved += 1;
        let same = repo_of(&value)
            .is_some_and(|repo| held.contains(&(repo.kind, repo.host, repo.path, repo.repo_id)));
        if same {
            continue;
        }
        if let Value::Object(fields) = &mut value {
            fields.insert("clone_key".to_owned(), Value::String(to.to_owned()));
        }
        kept.push(value);
    }
    file.repos = kept;
    if moved > 0 {
        write(config_root, file)?;
    }
    Ok(moved)
}

/// [`forget_clone`] for the clone named by `key` ([`key_of_clone`]).
pub fn forget_by_key(_host: &HostScope, config_root: &Path, key: &str) -> Result<(), String> {
    let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
    let mut file = read(config_root)?;
    let before = file.repos.len();
    file.repos
        .retain(|value| !repo_of(value).is_some_and(|r| r.clone_key == key));
    if file.repos.len() == before {
        return Ok(());
    }
    write(config_root, file)
}

/// What a person's press has to decide for a repo on `host`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pick {
    /// One account is signed in on the host: it serves, and nothing is asked.
    Only(ForgeAccount),
    /// Several are: the person chooses.
    Choose(Vec<ForgeAccount>),
    /// None is: sign in first.
    SignIn,
}

/// The account a press defaults to among `signed_in` (accounts signed in on one host).
pub fn default_account(signed_in: Vec<ForgeAccount>) -> Pick {
    match <[ForgeAccount; 1]>::try_from(signed_in) {
        Ok([only]) => Pick::Only(only),
        Err(many) if many.is_empty() => Pick::SignIn,
        Err(many) => Pick::Choose(many),
    }
}

/// Which account serves a confirmed repo right now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Serving {
    /// The account the person chose, and it is signed in.
    Account(ForgeAccount),
    /// The chosen account is signed out or gone. **No other account serves in its place**: it is
    /// another principal, and a chat acting as it would act as someone the person did not choose.
    /// The window raises a Notice to sign that account in again.
    ChosenIsSignedOut { account_id: String },
    /// The person has not chosen: several accounts were signed in on the host when the repo was
    /// recorded. Nothing serves it, and no account is picked.
    Unchosen,
    /// The chosen account was signed in through another application than the host pins now (the
    /// pin changed since, ADR 0128 D1.3 rule 2). Nothing serves it until the person signs in
    /// again; the window raises a Notice.
    ApplicationChanged { account_id: String },
}

/// The account that serves `repo`, among `accounts` (every account on this machine). Refused, with
/// no other account standing in, when it is signed out or gone, when its token holds `workflow`
/// ([`accounts::everyday_holds_workflow`]: never a chat's), and when it was signed in through
/// another application than the host's pin ([`application_of`]), which also raises a Notice.
pub fn account_for(config_root: &Path, repo: &ConfirmedRepo, accounts: &[ForgeAccount]) -> Serving {
    use super::refresh::{Trouble, raise_once};
    if repo.account.is_empty() {
        return Serving::Unchosen;
    }
    let signed_out = || Serving::ChosenIsSignedOut {
        account_id: repo.account.clone(),
    };
    let Some(account) = accounts.iter().find(|a| {
        a.id == repo.account
            && a.state == State::SignedIn
            && a.kind == repo.kind
            && a.host.eq_ignore_ascii_case(&repo.host)
    }) else {
        return signed_out();
    };
    match super::accounts::workflow_doubt(account) {
        super::accounts::WorkflowDoubt::No => {}
        super::accounts::WorkflowDoubt::Holds => {
            raise_once(account, &Trouble::EverydayHoldsWorkflow);
            return signed_out();
        }
        super::accounts::WorkflowDoubt::Unknown => {
            raise_once(account, &Trouble::ScopesUnknown);
            return signed_out();
        }
    }
    match application_of(config_root, account) {
        Ok(now) if now == repo.client_id => Serving::Account(account.clone()),
        _ => {
            raise_once(account, &Trouble::PinChanged);
            Serving::ApplicationChanged {
                account_id: repo.account.clone(),
            }
        }
    }
}

/// A repo a token connection names: not confirmed by a press, only configured.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ConfiguredRepo {
    pub host: String,
    pub path: String,
    /// The forge's own number for the repo, where the runner's environment gives it for this very
    /// repo (a CI job names its own: `GITHUB_REPOSITORY_ID` and `CI_PROJECT_ID`). `None` where it
    /// does not: [`reconcile`] then has only the host and the path.
    pub repo_id: Option<u64>,
}

/// The numeric id the runner's environment gives for `path`, when `path` is the repo of the job.
fn id_of_the_jobs_repo(
    kind: Kind,
    env: &dyn Fn(&str) -> Option<String>,
    path: &str,
) -> Option<u64> {
    let (named, id) = match kind {
        Kind::GitHub => ("GITHUB_REPOSITORY", "GITHUB_REPOSITORY_ID"),
        Kind::GitLab => ("CI_PROJECT_PATH", "CI_PROJECT_ID"),
    };
    let jobs = normalised_path(kind, &env(named)?)?;
    (jobs == path)
        .then(|| env(id)?.trim().parse::<u64>().ok())
        .flatten()
        .filter(|id| *id != 0)
}

/// **The repos a headless runner serves** (D9), read from the token connection's own
/// configuration at start, in memory, never written to [`FILE`]: `PURLIS_FORGE_REPOS`, a
/// comma-separated list of `host/owner/name`, else the CI checkout's `origin` (the one repo the
/// job runs in). Fails closed: a list with an entry that is not a repo on a host `kind` has, and a
/// checkout whose remote names none, start nothing. **It takes the host's scope, so it is never run
/// inside a chat's process tree**: a chat that could name its own repos would confirm itself.
pub fn headless_repos(
    _host: &HostScope,
    kind: Kind,
    env: &dyn Fn(&str) -> Option<String>,
    checkout_origin: Option<&str>,
) -> Result<Vec<ConfiguredRepo>, String> {
    if let Some(list) = env("PURLIS_FORGE_REPOS").filter(|v| !v.trim().is_empty()) {
        let mut repos = Vec::new();
        for item in list.split(',').map(str::trim) {
            let named = item
                .split_once('/')
                .and_then(|(host, path)| {
                    let host = host.to_ascii_lowercase();
                    host_ok(&host).then_some((host, path))
                })
                .and_then(|(host, path)| Some((host, normalised_path(kind, path)?)));
            let Some((host, path)) = named else {
                return Err(
                    "PURLIS_FORGE_REPOS is a comma-separated list of host/owner/name, and one \
                     entry is not. Nothing was started."
                        .to_string(),
                );
            };
            let repo_id = id_of_the_jobs_repo(kind, env, &path);
            repos.push(ConfiguredRepo {
                host,
                path,
                repo_id,
            });
        }
        return Ok(repos);
    }
    let origin = checkout_origin.filter(|o| !o.trim().is_empty()).ok_or_else(|| {
        "No repos were named (PURLIS_FORGE_REPOS) and the checkout has no origin, so nothing was \
         started."
            .to_string()
    })?;
    let host = host_port_of(origin);
    let path = namespace_of(origin).and_then(|raw| normalised_path(kind, &raw));
    match (host.is_empty(), path) {
        (false, Some(path)) => {
            let repo_id = id_of_the_jobs_repo(kind, env, &path);
            Ok(vec![ConfiguredRepo {
                host,
                path,
                repo_id,
            }])
        }
        _ => Err("The checkout's origin does not name a repo, so nothing was started.".to_string()),
    }
}

/// **Reconciles what a press confirmed with what a headless runner was configured with**: the
/// repos in `configured` that are also in `confirmed` by host and path, **and by numeric id where
/// the runner's environment gave one**: a lookalike that has the same path and another id is not
/// served. A desktop that forwards for a runner trusts its own list for that runner's chats, never
/// the runner's (D9): this is the intersection, so a runner naming a repo the desktop never
/// confirmed is not served. Each repo answered carries the id the press recorded.
pub fn reconcile(confirmed: &[ConfirmedRepo], configured: &[ConfiguredRepo]) -> Vec<ConfirmedRepo> {
    confirmed
        .iter()
        .filter(|c| {
            configured.iter().any(|r| {
                r.host.eq_ignore_ascii_case(&c.host)
                    && r.path == c.path
                    && r.repo_id.is_none_or(|id| id == c.repo_id)
            })
        })
        .cloned()
        .collect()
}

#[cfg(test)]
mod tests;
