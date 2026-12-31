// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Code over the link, in the host** (1.34, #2046, ADR 0078 §7): `take_code` and
//! `give_code`, a git bundle moved on a code stream the host opens
//! ([`purlis_session_protocol::code`]).
//!
//! **The host moves the bytes; the binary moves the code** ([`Code`]): which refs a bundle may
//! carry, where in the project a repository is, and every git call are `purlis serve`'s, built on
//! the core (`purlis_core::codelink`), so this crate links no git.
//!
//! **Only into a project the host keeps itself.** A host moves code only in a project it holds
//! where it keeps its own projects (`<data>/projects/<project id>`, [`Hosting::keeping_projects_in`]),
//! never in one held at a path a client named: what a desktop sends a runner lands in the
//! runner's own folder for it, and nowhere else on the runner.
//!
//! **One take of a repository at a time** (#9352): each repository of a project has one order,
//! which every take runs in. A caller that says it `waits` is refused [`session::BUSY`] at once,
//! for a take or for `heads_held`, while a send holds the repository. A take from any other
//! queues for its turn; its `heads_held` is answered at once.
//!
//! **A bundle is held to [`code::MOST_BUNDLE_BYTES`]**, and a transfer to [`TRANSFER_WITHIN`]: one
//! past either is refused in a sentence, and what it brought is removed. **A send may be given
//! other bounds by its client** (`held`, 1.65, spec #4275): the pool's limits on the desktop, up
//! to [`code::HIGHEST_BUNDLE_BYTES`] and [`code::LONGEST_TRANSFER_SECS`]. What this host writes
//! back never is: raising a limit on sends widens nothing a runner can make its desktop take.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use std::time::Duration;

use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::code::{self, BundleSha256, Header, SendId};
use purlis_session_protocol::session::{self, Answer, CodeHeld, CodeRef, Peer, Refusal};
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;
use tokio::sync::watch;

use crate::hosting::Hosting;

mod partials;
pub(crate) use partials::Partials;
use partials::{Cut, Partial, Receiving};

/// The longest one transfer of code may take, its bytes and its git calls together.
pub const TRANSFER_WITHIN: Duration = Duration::from_secs(600);

/// **The target each code transfer's lines are logged under** (#9338, D9.1 of the code-to-runners
/// effort): on a runner's host, a transfer's start, the bytes it read and its take's start and
/// end; on the desktop's, why the link ended under one ([`crate::Relay`]); in the window, where it
/// went. Each says "code transfer" and names the transfer as `transfer=N`, the number the window
/// gave it, which is what a host's log is searched by: a host's terminal log prints no target,
/// so the target itself shows only in the window's log file. Plain events, not `purlis::step`'s,
/// whose names are a contract (#7864). Never a host, a path, a ref or a refusal's words: a
/// refusal is named by its code.
pub const CODE_TRANSFER_LOG: &str = "purlis::code_transfer";

/// **How many bytes are free at a folder**, where that can be read (#9345): what a host measures
/// a send of code against, which a test stands in.
pub(crate) type FreeSpace = std::sync::Arc<dyn Fn(&Path) -> Option<u64> + Send + Sync>;

/// How many bytes the file system holding `folder` has free for this user, where it says, read
/// as `purlis_core::measure::volume` reads it: `statfs` on macOS, whose `statvfs` keeps its
/// counts in 32 bits and wraps above 16 TiB, and `statvfs` elsewhere on Unix.
#[cfg(target_os = "macos")]
pub(crate) fn free_at(folder: &Path) -> Option<u64> {
    let stats = nix::sys::statfs::statfs(folder).ok()?;
    free_of(
        stats.blocks_available(),
        stats.blocks(),
        u64::from(stats.block_size()),
    )
}

/// How many bytes the file system holding `folder` has free for this user, where it says.
#[cfg(all(unix, not(target_os = "macos")))]
pub(crate) fn free_at(folder: &Path) -> Option<u64> {
    let stats = nix::sys::statvfs::statvfs(folder).ok()?;
    free_of(
        stats.blocks_available(),
        stats.blocks(),
        stats.fragment_size(),
    )
}

/// How many bytes the file system holding `folder` has free: not read off Unix.
#[cfg(not(unix))]
pub(crate) fn free_at(folder: &Path) -> Option<u64> {
    let _ = folder;
    None
}

/// The free bytes of a file system that says `available` of its `total` blocks of `block`
/// bytes are free.
/// None where it says it has no blocks at all, or blocks of no size: a mount that does not
/// answer, whose 0 would refuse every send `no_room` (review of #9526).
fn free_of(available: u64, total: u64, block: u64) -> Option<u64> {
    if total == 0 || block == 0 {
        return None;
    }
    available.checked_mul(block)
}

/// **How a host moves code in a repository of a project it keeps** (#2046): the binary's.
pub trait Code: Send + Sync + 'static {
    /// Take `refs` into the repository at `repo` in the project at `project`: from the bundle at
    /// `bundle` where the client sent one, else from what the repository holds; then, in a
    /// repository with nothing checked out yet, check out `checkout`. Answers every branch and
    /// snapshot it holds after, or the refusal the client is told.
    fn take(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[CodeRef],
        checkout: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal>;

    /// [`Code::take`], first recording `shallow`, the commits the bundle carries without their
    /// parents, in the repository's `shallow` file (1.118, #9929). A binary that records none
    /// takes only a send that names none.
    fn take_cut(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[CodeRef],
        checkout: Option<&str>,
        shallow: &[String],
    ) -> Result<Vec<CodeRef>, Refusal> {
        if !shallow.is_empty() {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this session host keeps no shallow history, so the send was not taken".into(),
                data: None,
            });
        }
        self.take(project, repo, bundle, refs, checkout)
    }

    /// Whether [`Code::take_cut`] records a cut (#9929): the host says it cuts
    /// ([`session::Ability::CutsShallow`]) only where it does, so a window sends a binary that
    /// records none the whole history, as before 1.118.
    fn records_cuts(&self) -> bool {
        false
    }

    /// Bundle the branches of the repository at `repo` in the project at `project` into `into`,
    /// leaving out what `have` reaches. Answers the branches, and whether it wrote a bundle.
    fn give(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal>;

    /// **Take a moving chat's work tree over** (1.44, #2048): `refs`, the branch `checkout` and
    /// its snapshot, from the bundle at `bundle` or what the repository holds, onto the
    /// repository's work tree where it is still what both ends last agreed. Answers every branch
    /// and snapshot it holds after. A binary that moves no chat refuses it.
    fn take_work(
        &self,
        project: &Path,
        repo: &str,
        bundle: Option<&Path>,
        refs: &[CodeRef],
        checkout: &str,
    ) -> Result<Vec<CodeRef>, Refusal> {
        let _ = (project, repo, bundle, refs, checkout);
        Err(moves_no_chat())
    }

    /// [`Code::give`], with the work tree's uncommitted work as its branch's snapshot, which both
    /// ends agree on from then on (1.44, #2048).
    fn give_work(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        let _ = (project, repo, have, into);
        Err(moves_no_chat())
    }

    /// **Keep conversation `conversation`, carried as `file` at `from`**, in the harness folder
    /// of `profile` for a chat in `workspace` of the project at `project` (1.44, #2048).
    fn take_conversation(
        &self,
        project: &Path,
        carried: &Carried,
        from: &Path,
    ) -> Result<(), Refusal> {
        let _ = (project, carried, from);
        Err(moves_no_chat())
    }

    /// **Write conversation `conversation`** of `profile`, for a chat in `workspace`, into
    /// `into` (1.44, #2048). Answers where its harness keeps it, as [`Carried::file`] names it.
    fn give_conversation(
        &self,
        project: &Path,
        carried: &Carried,
        into: &Path,
    ) -> Result<String, Refusal> {
        let _ = (project, carried, into);
        Err(moves_no_chat())
    }

    /// **The clones the project at `project` holds in `workspace`** (1.51, #3811), by their
    /// folder names in it. A binary that moves no chat refuses it.
    /// [`Code::give`], with every `refs/purlis/turns/…` the repository holds named and bundled
    /// beside its branches (1.78, #5427). A host that records no turns gives its branches alone.
    fn give_with_turns(
        &self,
        project: &Path,
        repo: &str,
        have: &[String],
        into: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        self.give(project, repo, have, into)
    }

    fn clones_of(&self, project: &Path, workspace: &str) -> Result<Vec<String>, Refusal> {
        let _ = (project, workspace);
        Err(moves_no_chat())
    }

    /// **The branches and snapshots the repository at `repo` in the project at `project` holds**
    /// (1.100, #7866): what [`Code::take`] answers after a take there, and none where no
    /// repository is there yet. A binary that moves no code refuses it.
    fn heads_held(&self, project: &Path, repo: &str) -> Result<Vec<CodeRef>, Refusal> {
        let _ = (project, repo);
        Err(moves_none())
    }

    /// **Where the quarantine keeps the forge repository at `address`** (1.113, #9362): what a
    /// host orders fetches of it by, made of the address's parsed parts. Refused for an
    /// address no fetch is made from. A binary that fetches nothing refuses it.
    fn forge_repository(&self, address: &str) -> Result<PathBuf, Refusal> {
        let _ = address;
        Err(moves_none())
    }

    /// **Fetch `fetch`'s wants from a forge into the quarantine, then into the repository at
    /// `repo` in the project at `project`** (1.113, #9362, D6 of #9337): answers the wants the
    /// repository holds after it, each as `refs/purlis/forge/<role>`; one the forge does not
    /// serve costs only itself. Ends as soon as [`ForgeFetch::dropped`] is raised, at
    /// [`ForgeFetch::until`], and past [`ForgeFetch::most_bytes`] ([`session::OVER_SIZE`]). A
    /// binary that fetches nothing refuses it.
    fn fetch_forge(
        &self,
        project: &Path,
        repo: &str,
        fetch: &ForgeFetch<'_>,
    ) -> Result<Vec<session::ForgeWant>, Refusal> {
        let _ = (project, repo, fetch);
        Err(moves_none())
    }

    /// **A program is about to start on this host, which keeps its projects in `projects`**
    /// (#4781): told before each, so what a task leaves outside its project since the first is
    /// known as its own, after the host starts again too (#4933). Refused, the program does not
    /// start. A binary that moves no chat hears nothing.
    fn program_starting(&self, projects: &Path) -> Result<(), Refusal> {
        let _ = projects;
        Ok(())
    }

    /// **Every repository in the projects this host keeps in `projects`** (1.69, #4569): each
    /// one's project, path, refs and the files of its work tree no commit has, and what
    /// could not be looked through. A binary that moves no chat refuses it.
    fn repos_held(
        &self,
        projects: &Path,
    ) -> Result<(Vec<session::RepoHeld>, Vec<String>), Refusal> {
        let _ = projects;
        Err(moves_no_chat())
    }

    /// **A file a chat on this host printed, read for the window** (1.93, #6387): `path` as it
    /// was printed, from `cwd` where it is relative, in the project at `project`, held to the
    /// chat's workspace there unless `reach` says anywhere. A binary that reads no file
    /// refuses it.
    fn read_file(
        &self,
        project: &Path,
        cwd: Option<&Path>,
        path: &str,
        reach: session::FileReach,
        at: Option<u64>,
    ) -> Result<session::FileRead, Refusal> {
        let _ = (project, cwd, path, reach, at);
        Err(Refusal {
            code: session::NOT_STARTED.into(),
            why: "this session host reads no file for its window".into(),
            data: None,
        })
    }

    /// **Where each of `repos`, clones in `workspace`, came from** (1.54, #3985): the `origin`
    /// URL of each one's own configuration, by its folder name, only where it is a forge's
    /// address with no sign-in in it. None from a binary that moves no chat.
    fn origins_of(
        &self,
        project: &Path,
        workspace: &str,
        repos: &[String],
    ) -> BTreeMap<String, String> {
        let _ = (project, workspace, repos);
        BTreeMap::new()
    }
}

/// **One forge fetch, as the host hands it to its binary** (1.113, #9362).
pub struct ForgeFetch<'a> {
    /// The confirmed forge repository's address, as the window named it.
    pub address: &'a str,
    /// The commits wanted, each with its role.
    pub wants: &'a [session::ForgeWant],
    /// The commits the clone holds that the wants stand on, as the window named them.
    pub bases: &'a [String],
    /// The most bytes the forge may send.
    pub most_bytes: u64,
    /// When it is out of time.
    pub until: std::time::Instant,
    /// Raised by a `code_drop` naming its send, or as its time runs out.
    pub dropped: &'a AtomicBool,
    /// Told how far it has come, numbers and a phase alone.
    pub told: &'a (dyn Fn(u64, session::FetchPhase) + Sync),
    /// The id of the project it is for.
    pub project: &'a str,
}

/// **A conversation a moving chat carries** (1.44, #2048): what `take_conversation` and
/// `give_conversation` name of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Carried {
    /// The chat's workspace, whose folder it runs in.
    pub workspace: String,
    /// The profile it runs on, whose harness keeps it.
    pub profile: String,
    /// The harness's session id.
    pub conversation: String,
    /// Where the harness's declaration keeps it, as found: empty where it is to be found.
    pub file: String,
}

fn moves_no_chat() -> Refusal {
    Refusal {
        code: session::NOT_STARTED.into(),
        why: "this session host moves no chat".into(),
        data: None,
    }
}

/// A host that moves no code: every transfer is refused.
pub struct MovesNoCode;

impl Code for MovesNoCode {
    fn take(
        &self,
        _: &Path,
        _: &str,
        _: Option<&Path>,
        _: &[CodeRef],
        _: Option<&str>,
    ) -> Result<Vec<CodeRef>, Refusal> {
        Err(moves_none())
    }

    fn give(
        &self,
        _: &Path,
        _: &str,
        _: &[String],
        _: &Path,
    ) -> Result<(Vec<CodeRef>, bool), Refusal> {
        Err(moves_none())
    }
}

fn moves_none() -> Refusal {
    Refusal {
        code: session::NOT_STARTED.into(),
        why: "this session host moves no code".into(),
        data: None,
    }
}

fn not_started(why: impl Into<String>) -> Refusal {
    Refusal {
        code: session::NOT_STARTED.into(),
        why: why.into(),
        data: None,
    }
}

/// **The room a send of code has on this host** (#9345): the bytes its client named, where it
/// named them, and how many were free where it is kept as it began, where that could be read.
#[derive(Debug, Clone, Copy, Default)]
struct Room {
    needs: Option<u64>,
    free: Option<u64>,
}

impl Room {
    /// The room for a send that names `held`, only its rest where it goes on from a partial.
    fn needed_by(held: Option<CodeHeld>, free: Option<u64>) -> Room {
        Room {
            needs: held.and_then(|held| {
                held.bytes
                    .map(|bytes| bytes.saturating_sub(held.from.unwrap_or(0)))
            }),
            free,
        }
    }

    /// Refused as the disk filled part way. What was free as the send began is no longer so, and
    /// is not said.
    fn filled(self, why: &std::io::Error) -> Refusal {
        Room { free: None, ..self }.refused(why)
    }

    /// Refused [`session::NO_ROOM`], in `why`, with its numbers as data.
    fn refused(self, why: impl std::fmt::Display) -> Refusal {
        Refusal {
            code: session::NO_ROOM.into(),
            why: format!("there is no room for the bundle: {why}"),
            data: session::RefusalData {
                needs: self.needs,
                free: self.free,
                ..session::RefusalData::default()
            }
            .held(),
        }
    }

    /// `why`, where a disk full of it is [`session::NO_ROOM`] and any other is
    /// [`session::NOT_STARTED`] in `what` (#9345): told by the error's kind, never its words.
    fn or_not_started(self, what: &str, why: &std::io::Error) -> Refusal {
        if why.kind() == std::io::ErrorKind::StorageFull {
            return self.filled(why);
        }
        not_started(format!("{what}: {why}"))
    }

    /// Refused at once where the client named more bytes than are free.
    fn short(self) -> Option<Refusal> {
        let (needs, free) = (self.needs?, self.free?);
        (needs > free).then(|| self.refused(format!("it needs {needs} bytes and {free} are free")))
    }
}

/// **The orders of a host's repositories** (#9352), one for each that a send holds now: an
/// order nothing holds is forgotten as the next is asked for.
#[derive(Default)]
pub(crate) struct Orders(Mutex<HashMap<PathBuf, Weak<Order>>>);

/// **The order of one repository** (#9352).
#[derive(Default)]
pub(crate) struct Order {
    /// Held while a take runs: one at a time, in the order their bundles finished arriving.
    turn: Arc<tokio::sync::Mutex<()>>,
    sends: Mutex<Sends>,
}

/// The sends of one repository that the host is taking, from before the first byte of each to
/// the end of its take.
#[derive(Default)]
struct Sends {
    /// The number the last one was given.
    last: u64,
    /// Each, by its number, with the id its client named it by.
    taking: BTreeMap<u64, Option<SendId>>,
}

impl Orders {
    /// The order of the repository at `repo`.
    pub(crate) fn of(&self, repo: PathBuf) -> Arc<Order> {
        let mut orders = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        orders.retain(|_, order| order.strong_count() > 0);
        if let Some(order) = orders.get(&repo).and_then(Weak::upgrade) {
            return order;
        }
        let order = Arc::default();
        orders.insert(repo, Arc::downgrade(&order));
        order
    }
}

impl Order {
    /// **A send of this repository**, named `send_id` by its client, held until the claim is
    /// dropped. One that `waits` is refused while another is held; one that doesn't is not, and
    /// waits its turn when it takes ([`Claim::turn`]).
    fn claim(self: Arc<Self>, send_id: Option<SendId>, waits: bool) -> Result<Claim, Refusal> {
        let mut sends = self.sends();
        if waits {
            sends.refuse_while_taking(send_id)?;
        }
        sends.last += 1;
        let number = sends.last;
        sends.taking.insert(number, send_id);
        drop(sends);
        Ok(Claim {
            order: self,
            number,
        })
    }

    /// [`session::BUSY`] to a caller that `waits` while a send is held: what a `heads_held`
    /// is told, which otherwise never waits.
    fn refuse_if_held(&self, waits: bool) -> Result<(), Refusal> {
        if waits {
            self.sends().refuse_while_taking(None)?;
        }
        Ok(())
    }

    fn sends(&self) -> std::sync::MutexGuard<'_, Sends> {
        self.sends.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Whether a command that says it `waits` is told [`session::BUSY`]: only over a link that
/// knows the word.
fn waits_on_busy(waits: bool, peer: &Peer) -> bool {
    waits && peer.version() >= session::KNOWS_BUSY
}

impl Sends {
    /// [`session::BUSY`] while any send is held: naming `send_id` where that send is one of
    /// them, else the first that named itself.
    fn refuse_while_taking(&self, send_id: Option<SendId>) -> Result<(), Refusal> {
        if self.taking.is_empty() {
            return Ok(());
        }
        let named = || self.taking.values().copied();
        let send_id = send_id
            .filter(|id| named().any(|held| held == Some(*id)))
            .or_else(|| named().flatten().next());
        Err(Refusal {
            code: session::BUSY.into(),
            why: "another send of this code is running on the runner, so nothing was taken; send \
                  again once it ends"
                .into(),
            data: session::RefusalData {
                send_id,
                ..session::RefusalData::default()
            }
            .held(),
        })
    }
}

/// **One send held in its repository's order** (#9352), let go as it is dropped.
struct Claim {
    order: Arc<Order>,
    number: u64,
}

impl Claim {
    /// Waits for the send's turn to take. Both are held until what this answers is dropped.
    async fn turn(self) -> (tokio::sync::OwnedMutexGuard<()>, Claim) {
        let turn = Arc::clone(&self.order.turn).lock_owned().await;
        (turn, self)
    }
}

impl Drop for Claim {
    fn drop(&mut self) {
        self.order.sends().taking.remove(&self.number);
    }
}

/// **The forge fetches running on a host, by their send** (#9362, D10.7 of #9337): what a
/// `code_drop` naming a send raises.
#[derive(Default)]
pub(crate) struct Fetches {
    running: Mutex<HashMap<u64, Vec<Arc<AtomicBool>>>>,
}

impl Fetches {
    /// A fetch of `send_id` runs until what this answers is dropped; raised, it ends.
    fn running(&self, send_id: u64) -> Running<'_> {
        let dropped = Arc::new(AtomicBool::new(false));
        self.held()
            .entry(send_id)
            .or_default()
            .push(Arc::clone(&dropped));
        Running {
            fetches: self,
            send_id,
            dropped,
        }
    }

    /// Ends every fetch of `send_id` that runs: whether one did.
    pub(crate) fn end(&self, send_id: u64) -> bool {
        let held = self.held();
        let running = held.get(&send_id).map(Vec::as_slice).unwrap_or_default();
        for one in running {
            one.store(true, Ordering::SeqCst);
        }
        !running.is_empty()
    }

    fn held(&self) -> std::sync::MutexGuard<'_, HashMap<u64, Vec<Arc<AtomicBool>>>> {
        self.running.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// One forge fetch [`Fetches`] holds, let go of as it is dropped.
struct Running<'a> {
    fetches: &'a Fetches,
    send_id: u64,
    dropped: Arc<AtomicBool>,
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        let mut held = self.fetches.held();
        if let Some(running) = held.get_mut(&self.send_id) {
            running.retain(|one| !Arc::ptr_eq(one, &self.dropped));
            if running.is_empty() {
                held.remove(&self.send_id);
            }
        }
    }
}

/// **What a `fetch_forge` asks** (1.113, #9362), its project and repository apart.
pub(crate) struct FetchAsked {
    pub(crate) address: String,
    pub(crate) wants: Vec<session::ForgeWant>,
    pub(crate) bases: Vec<String>,
    pub(crate) most_bytes: u64,
    pub(crate) within_secs: u64,
    pub(crate) send_id: u64,
    pub(crate) waits: bool,
}

/// **How often a fetch's progress is told** at most: a phase that changes is told at once.
pub const PROGRESS_EVERY: Duration = Duration::from_millis(250);

/// **A send that can be resumed** (#9353): one its client named with its length, its SHA-256
/// and its id.
#[derive(Clone, Copy)]
struct Resumable {
    id: SendId,
    bytes: u64,
    sha256: BundleSha256,
    from: Option<u64>,
}

impl Resumable {
    fn of(held: Option<CodeHeld>) -> Option<Resumable> {
        let held = held?;
        Some(Resumable {
            id: held.send_id?,
            bytes: held.bytes?,
            sha256: held.sha256?,
            from: held.from,
        })
    }
}

fn wrong_offset(bytes_held: u64) -> Refusal {
    Refusal {
        code: session::WRONG_OFFSET.into(),
        why: format!(
            "this runner holds {bytes_held} bytes of this send, so nothing was taken; send the \
             rest from there"
        ),
        data: session::RefusalData {
            bytes_held: Some(bytes_held),
            ..session::RefusalData::default()
        }
        .held(),
    }
}

/// A send that did not bring what it named, so nothing was taken.
fn came_short(why: String) -> Refusal {
    Refusal {
        code: session::CAME_SHORT.into(),
        why,
        data: None,
    }
}

/// A send ended while it was still coming, by `code_resume` or `code_drop`.
fn stopped() -> Refusal {
    came_short("the send was ended before all of it had arrived, so nothing was taken".to_owned())
}

/// Whether a take refused so would be refused again however it was sent, so nothing of the
/// send is worth keeping.
fn no_resume_mends(refusal: &Refusal) -> bool {
    [session::MISSING_BASE, session::TOO_LARGE, session::NO_ROOM].contains(&refusal.code.as_str())
}

/// **Reads the rest of a resumable send from `stream` into its partial**, and answers only once
/// the partial holds what the send named.
async fn take_rest(
    stream: &mut purlis_session_protocol::link::Stream,
    receiving: &mut Receiving,
    named: Resumable,
    partials: &Partials,
    room: Room,
) -> Result<u64, Refusal> {
    let cut = receiving.read(stream, named.bytes).await;
    let partial = receiving.partial();
    let (held, sha256) = partial.so_far();
    let whole = named.bytes;
    let refused = match cut {
        Cut::Ended if held < whole => {
            return Err(came_short(format!(
                "the bundle came short: {held} of its {whole} bytes arrived, so nothing was taken"
            )));
        }
        Cut::Ended if sha256 == named.sha256 => return Ok(held),
        Cut::Ended => came_short(
            "the bytes that arrived are not the bundle the send named, so nothing was taken"
                .to_owned(),
        ),
        Cut::Longer => came_short(format!(
            "more arrived than the {whole} bytes the send named, so nothing was taken"
        )),
        Cut::Stopped => return Err(stopped()),
        Cut::Read(why) => return Err(not_started(format!("the code stream broke: {why}"))),
        Cut::Write(why) if why.kind() == std::io::ErrorKind::StorageFull => room.filled(&why),
        Cut::Write(why) => {
            return Err(not_started(format!("the bundle could not be kept: {why}")));
        }
    };
    // What did not match, or does not fit, no resume mends.
    partials.remove(partial);
    Err(refused)
}

/// Resolves once a send that waits for room is told to end; never where it goes by no id.
async fn told_to_end(waiting: Option<watch::Receiver<bool>>) {
    if let Some(mut told) = waiting
        && told.wait_for(|end| *end).await.is_ok()
    {
        return;
    }
    std::future::pending().await
}

/// Which way a transfer's bundle goes.
pub(crate) enum Way {
    /// The client writes it: `take_code`, taking a moving chat's work tree over where `moving`.
    In {
        refs: Vec<CodeRef>,
        checkout: Option<String>,
        moving: bool,
        held: Option<CodeHeld>,
        /// Whether its client waits on [`session::BUSY`] itself (1.110, #9352).
        waits: bool,
        /// The commits the bundle carries without their parents, recorded first (1.118, #9929).
        shallow: Vec<String>,
    },
    /// The host writes it: `give_code`, with the work tree's work where `with_work`, and the
    /// repository's turns where `with_turns` (1.78, #5427).
    Out {
        have: Vec<String>,
        with_work: bool,
        with_turns: bool,
    },
    /// The client writes a moving chat's conversation: `take_conversation` (1.44).
    ConversationIn(Carried),
    /// The host writes one: `give_conversation` (1.44).
    ConversationOut(Carried),
}

impl Way {
    /// The word this transfer's line names its way by: the command's (`take_code`, `give_code`,
    /// `take_conversation`, `give_conversation`), and `take_work` for a `take_code` that moves a
    /// chat's work tree over, which is no command of its own.
    fn word(&self) -> &'static str {
        match self {
            Way::In { moving: true, .. } => "take_work",
            Way::In { .. } => "take_code",
            Way::Out { .. } => "give_code",
            Way::ConversationIn(_) => "take_conversation",
            Way::ConversationOut(_) => "give_conversation",
        }
    }

    /// **What this transfer is held to**, given this host's own most bytes: what the client gave
    /// a send, up to what any send may be given, else the host's own.
    fn held_to(&self, most: u64) -> (u64, Duration) {
        match self {
            Way::In {
                held: Some(held), ..
            } => (
                held.most_bytes.min(code::HIGHEST_BUNDLE_BYTES),
                Duration::from_secs(held.within_secs.min(code::LONGEST_TRANSFER_SECS)),
            ),
            _ => (most, TRANSFER_WITHIN),
        }
    }
}

impl Hosting {
    /// Carry out one transfer of code in `repo` of `project`, on a code stream named `transfer`:
    /// a bundle, or a moving chat's conversation (1.44, #2048).
    pub(crate) async fn move_code(
        &self,
        project: &str,
        repo: String,
        transfer: u64,
        way: Way,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let at = self.kept_project_held(project, peer)?;
        tracing::info!(
            target: CODE_TRANSFER_LOG,
            transfer,
            way = way.word(),
            "purlis: a code transfer started"
        );
        let moved = self.moving_code(at, repo, transfer, way, peer).await;
        if let Err(refusal) = &moved {
            tracing::warn!(
                target: CODE_TRANSFER_LOG,
                transfer,
                outcome = refusal.code.as_str(),
                "purlis: a code transfer ended refused"
            );
        }
        moved
    }

    /// [`Hosting::move_code`], in the project the host keeps at `at`.
    async fn moving_code(
        &self,
        at: PathBuf,
        repo: String,
        transfer: u64,
        way: Way,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let code = self.code();
        let kept_in = self.code_scratch(&at);
        let (most, within) = way.held_to(self.most_bundle());
        let held = match &way {
            Way::In { held, .. } => *held,
            _ => None,
        };
        let resumable = Resumable::of(held);
        let partials = self.partials();
        // Declared before the claim, so a send that fails lets its claim go first: whoever
        // waited for this stream to stop then finds its repository free.
        let mut receiving: Option<Receiving> = None;
        // Declared before the claim for the same: a `code_drop` that ended this send's wait for
        // room is answered once the repository is free.
        let mut waiting: Option<watch::Receiver<bool>> = None;
        // Held before a byte is asked for, so a second sender that waits is told at once
        // (#9352).
        let claim = match &way {
            Way::In { held, waits, .. } => Some(self.order_of(at.join(&repo)).claim(
                held.and_then(|held| held.send_id),
                waits_on_busy(*waits, peer),
            )?),
            _ => None,
        };
        // Measured before a byte is kept, so a send that cannot fit is refused with its numbers,
        // never part way through (#9345).
        let free_in = partials
            .as_ref()
            .filter(|_| resumable.is_some())
            .map_or(kept_in.as_path(), |partials| partials.folder());
        if let (Some(named), Some(partials)) = (resumable, &partials)
            && named.bytes > most
        {
            partials.drop_send(named.id).await;
            return Err(Refusal {
                code: session::TOO_LARGE.into(),
                why: code::Unread::TooLarge { most }.to_string(),
                data: None,
            });
        }
        // Room is made for it first, before anything of it is kept (#10752). A send held to
        // something that names no bytes brings no bundle, so it needs none.
        let brings_a_bundle = held.is_none_or(|held| held.bytes.is_some());
        if matches!(way, Way::In { .. }) && brings_a_bundle {
            let needs = Room::needed_by(held, None).needs;
            waiting = held
                .and_then(|held| held.send_id)
                .map(|id| self.waiting_for_room().on(id));
            let made = tokio::select! {
                biased;
                () = told_to_end(waiting.clone()) => return Err(stopped()),
                made = self.makes_room(needs, Some(peer)) => made,
            };
            if let Err(refused) = made {
                if let (Some(named), Some(partials)) = (resumable, &partials) {
                    partials.drop_send(named.id).await;
                }
                return Err(refused);
            }
        }
        let room = Room::needed_by(held, self.free_at(free_in));
        match (resumable, &partials) {
            (Some(named), Some(partials)) => {
                let began = partials
                    .receiving(named.id, &at.join(&repo), named.from)
                    .await
                    .map_err(|why| match why {
                        partials::Refused::Offset(held) => wrong_offset(held),
                        partials::Refused::Kept(why) => {
                            room.or_not_started("the bundle could not be kept", &why)
                        }
                    })?;
                if let Some(refused) = room.short() {
                    partials.remove(began.partial());
                    return Err(refused);
                }
                receiving = Some(began);
            }
            _ => {
                // Nothing is held of a send this host keeps no partial of.
                if held.is_some_and(|held| held.from.is_some_and(|from| from > 0)) {
                    return Err(wrong_offset(0));
                }
                if let Some(refused) = room.short() {
                    return Err(refused);
                }
            }
        }
        // From here a drop finds what is kept of it.
        if waiting.take().is_some_and(|told| *told.borrow()) {
            if let (Some(began), Some(partials)) = (&receiving, &partials) {
                partials.remove(began.partial());
            }
            return Err(stopped());
        }
        let scratch = tempfile::Builder::new()
            .prefix(".code-")
            .tempdir_in(&kept_in)
            .map_err(|why| room.or_not_started("there is no room for the bundle", &why))?;
        let file = scratch.path().join("transfer.bundle");
        // Set while a take waits its turn, so a send out of time there says what it waited on.
        let queued = AtomicBool::new(false);
        let moved = tokio::time::timeout(within, async {
            let opening = async {
                let mut stream =
                    peer.opener().open().await.map_err(|why| {
                        not_started(format!("the code stream did not open: {why}"))
                    })?;
                stream
                    .write_all(&Header { transfer }.to_bytes())
                    .await
                    .map_err(|why| not_started(format!("the code stream broke: {why}")))?;
                Ok::<_, Refusal>(stream)
            };
            let mut stream = match &receiving {
                Some(receiving) => tokio::select! {
                    () = receiving.told_to_stop() => return Err(stopped()),
                    opened = opening => opened?,
                },
                None => opening.await?,
            };
            let (at, file) = (at.clone(), file.clone());
            match way {
                Way::In {
                    refs,
                    checkout,
                    moving,
                    held,
                    waits: _,
                    shallow,
                } => {
                    // The partial the take reads, where this send is resumable.
                    let mut partial: Option<(Arc<Partials>, Arc<Partial>)> = None;
                    let read = match (&mut receiving, resumable, &partials) {
                        (Some(coming), Some(named), Some(partials)) => {
                            let read =
                                take_rest(&mut stream, coming, named, partials, room).await?;
                            partial = Some((Arc::clone(partials), Arc::clone(coming.partial())));
                            read
                        }
                        _ => take_in(&mut stream, &file, most, room).await?,
                    };
                    // Every byte is here, so nothing of it is still coming.
                    receiving = None;
                    tracing::info!(
                        target: CODE_TRANSFER_LOG,
                        transfer,
                        bytes = read,
                        "purlis: a code transfer's bundle was read"
                    );
                    // A send given up on resets its stream, which reads as its end: what came
                    // short of the length its client named is never taken (1.103, #3070).
                    if partial.is_none()
                        && let Some(named) = held.and_then(|held| held.bytes)
                        && read != named
                    {
                        return Err(Refusal {
                            code: session::CAME_SHORT.into(),
                            why: format!(
                                "the bundle came short: {read} of its {named} bytes arrived, so \
                                 nothing was taken"
                            ),
                            data: None,
                        });
                    }
                    // Its bytes are all here: a send that queues waits only for its take, so
                    // its window is never left with no stream to write on.
                    queued.store(true, Ordering::Relaxed);
                    let turn = match claim {
                        Some(claim) => Some(claim.turn().await),
                        None => None,
                    };
                    queued.store(false, Ordering::Relaxed);
                    tracing::info!(
                        target: CODE_TRANSFER_LOG,
                        transfer,
                        "purlis: a code transfer's take started"
                    );
                    let began = std::time::Instant::now();
                    let taken = blocking(move || {
                        // Held by the take itself, which runs on where its link ends.
                        let _turn = turn;
                        let kept = partial.as_ref().map(|(_, partial)| partial);
                        if kept.is_some_and(|partial| partial.is_dropped()) {
                            return Err(stopped());
                        }
                        let bundle = kept.map_or(file.as_path(), |partial| partial.file());
                        let came = (read > 0).then_some(bundle);
                        let heads = match (moving, checkout) {
                            (true, Some(checkout)) => {
                                code.take_work(&at, &repo, came, &refs, &checkout)
                            }
                            (true, None) => Err(Refusal {
                                code: session::NOT_ALLOWED.into(),
                                why: "a move names the branch its work tree goes onto".into(),
                                data: None,
                            }),
                            (false, checkout) => code.take_cut(
                                &at,
                                &repo,
                                came,
                                &refs,
                                checkout.as_deref(),
                                &shallow,
                            ),
                        };
                        if let Some((partials, partial)) = &partial
                            && heads.as_ref().err().is_none_or(no_resume_mends)
                        {
                            partials.remove(partial);
                        }
                        Ok(Answer::Code {
                            heads: heads?,
                            abilities: Vec::new(),
                        })
                    })
                    .await;
                    tracing::info!(
                        target: CODE_TRANSFER_LOG,
                        transfer,
                        ms = u64::try_from(began.elapsed().as_millis()).unwrap_or(u64::MAX),
                        outcome = match &taken {
                            Ok(_) => "taken",
                            Err(refusal) => refusal.code.as_str(),
                        },
                        "purlis: a code transfer's take ended"
                    );
                    taken
                }
                Way::Out {
                    have,
                    with_work,
                    with_turns,
                } => {
                    let into = file.clone();
                    let (heads, wrote) = blocking(move || {
                        if with_work {
                            code.give_work(&at, &repo, &have, &into)
                        } else if with_turns {
                            code.give_with_turns(&at, &repo, &have, &into)
                        } else {
                            code.give(&at, &repo, &have, &into)
                        }
                    })
                    .await?;
                    give_out(&mut stream, wrote.then_some(file.as_path()), most).await?;
                    Ok(Answer::Code {
                        heads,
                        abilities: Vec::new(),
                    })
                }
                Way::ConversationIn(carried) => {
                    take_in(&mut stream, &file, most, room).await?;
                    blocking(move || code.take_conversation(&at, &carried, &file)).await?;
                    Ok(Answer::Done)
                }
                Way::ConversationOut(carried) => {
                    let into = file.clone();
                    let kept =
                        blocking(move || code.give_conversation(&at, &carried, &into)).await?;
                    give_out(&mut stream, Some(file.as_path()), most).await?;
                    Ok(Answer::Conversation { file: kept })
                }
            }
        })
        .await
        .map_err(|_| {
            let secs = within.as_secs();
            let took = if secs % 60 == 0 {
                format!("{} minutes", secs / 60)
            } else {
                format!("{secs} seconds")
            };
            let why = if queued.load(Ordering::Relaxed) {
                format!(
                    "another send of this repository was still running after {took}, so this \
                     one was given up and nothing was taken"
                )
            } else {
                format!("the transfer took longer than {took}, so it was given up")
            };
            Refusal {
                code: session::OUT_OF_TIME.into(),
                why,
                data: None,
            }
        })??;
        Ok(moved)
    }

    /// **Fetch from a forge into the quarantine, then into `repo` of `project`** (1.113, #9362,
    /// D6 of #9337): held in the repository's order, and in the forge repository's, with every
    /// take ([`session::BUSY`] at once to a caller that `waits`); ended past its time, its bytes,
    /// or a `code_drop` of its send; its progress told to the link that asked, numbers and a
    /// phase alone. Answers the wants the repository holds after it, never one it did not ask.
    pub(crate) async fn fetch_forge(
        &self,
        project: &str,
        repo: String,
        asked: FetchAsked,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let at = self.kept_project_held(project, peer)?;
        let code = self.code();
        let forge = code.forge_repository(&asked.address)?;
        let waits = waits_on_busy(asked.waits, peer);
        let send_id = asked.send_id;
        // Registered first, so a `code_drop` that arrives while this waits is not lost.
        let running = self.fetches().running(send_id);
        // Both held before anything is fetched, so a second sender that waits is told at once.
        let claim = self
            .order_of(at.join(&repo))
            .claim(Some(SendId(send_id.into())), waits)?;
        let quarantined = self
            .order_of(forge)
            .claim(Some(SendId(send_id.into())), waits)?;
        let within = Duration::from_secs(asked.within_secs.min(code::LONGEST_TRANSFER_SECS));
        let until = std::time::Instant::now() + within;
        tracing::info!(
            target: CODE_TRANSFER_LOG,
            send = send_id,
            wants = asked.wants.len(),
            "purlis: a forge fetch started"
        );
        let turns = tokio::time::timeout(within, async {
            // Always the clone's turn first, then the forge repository's, so no two fetches wait
            // on each other's.
            let repo_turn = claim.turn().await;
            let forge_turn = quarantined.turn().await;
            (repo_turn, forge_turn)
        })
        .await
        .map_err(|_| Refusal {
            code: session::OUT_OF_TIME.into(),
            why: "another send of this code was still running when the fetch's time ran out, so \
                  nothing was fetched"
                .into(),
            data: None,
        })?;
        let dropped = Arc::clone(&running.dropped);
        let told = Told::to(self.clone(), peer.link(), send_id);
        let wants = asked.wants.clone();
        let project_id = project.to_owned();
        let fetched = blocking(move || {
            // Held by the fetch itself, which runs on where its link ends.
            let _turns = turns;
            let tell = |bytes: u64, phase: session::FetchPhase| told.tell(bytes, phase);
            code.fetch_forge(
                &at,
                &repo,
                &ForgeFetch {
                    address: &asked.address,
                    wants: &asked.wants,
                    bases: &asked.bases,
                    most_bytes: asked.most_bytes.min(code::HIGHEST_BUNDLE_BYTES),
                    until,
                    dropped: &dropped,
                    told: &tell,
                    project: &project_id,
                },
            )
        })
        .await;
        drop(running);
        tracing::info!(
            target: CODE_TRANSFER_LOG,
            send = send_id,
            outcome = match &fetched {
                Ok(_) => "fetched",
                Err(refusal) => refusal.code.as_str(),
            },
            "purlis: a forge fetch ended"
        );
        let held = fetched?;
        // What the binary answers is held to what was asked: a want never asked is no answer.
        if let Some(stray) = held.iter().find(|one| !wants.contains(one)) {
            return Err(not_started(format!(
                "the fetch answered {} as `{}`, which was not asked, so nothing is held from it",
                stray.oid,
                stray.role.word()
            )));
        }
        Ok(Answer::ForgeFetched { held })
    }

    /// **How much of the send `id` is held here** (#9353): any stream still bringing it is
    /// ended first, and then it is answered in its repository's order, `busy` while a send
    /// holds that repository.
    pub(crate) async fn code_resume(&self, id: SendId, peer: &Peer) -> Result<Answer, Refusal> {
        for_the_link_alone(peer)?;
        let partial = match self.partials() {
            Some(partials) => partials.stopped(id).await,
            None => None,
        };
        let (bytes_held, sha256) = match &partial {
            Some(partial) => {
                self.order_of(partial.repo().to_path_buf())
                    .refuse_if_held(true)?;
                partial.so_far()
            }
            None => (0, BundleSha256(Sha256::digest(b"").into())),
        };
        Ok(Answer::Resume { bytes_held, sha256 })
    }

    /// **Lets go of the send `id`**, ending it if it is still coming: its forge fetch (1.113,
    /// #9362), refused with what it was bringing removed, and what is held of it (#9353).
    /// Nothing where there is neither.
    pub(crate) async fn code_drop(&self, id: SendId, peer: &Peer) -> Result<Answer, Refusal> {
        for_the_link_alone(peer)?;
        // A forge fetch's send id is a number (1.113), so no wider id names one.
        if let Ok(send_id) = u64::try_from(id.0)
            && self.fetches().end(send_id)
        {
            tracing::info!(
                target: CODE_TRANSFER_LOG,
                send = send_id,
                "purlis: a forge fetch was dropped"
            );
        }
        // First: once it waits no more, what is kept of it is among the partials (#10752).
        self.waiting_for_room().end(id).await;
        if let Some(partials) = self.partials() {
            partials.drop_send(id).await;
        }
        Ok(Answer::Done)
    }

    /// **The clones a project the host keeps holds in `workspace`** (1.51, #3811): no stream,
    /// only the folder names the binary reads, and where each came from to a link of 1.54 or
    /// later (#3985).
    pub(crate) async fn clones_of(
        &self,
        project: &str,
        workspace: String,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let at = self.kept_project_held(project, peer)?;
        let code = self.code();
        let with_origins = peer.version() >= session::KNOWS_CLONE_ORIGINS;
        let (repos, origins) = blocking(move || {
            let repos = code.clones_of(&at, &workspace)?;
            let origins = if with_origins {
                code.origins_of(&at, &workspace, &repos)
            } else {
                BTreeMap::new()
            };
            Ok((repos, origins))
        })
        .await?;
        Ok(Answer::Clones { repos, origins })
    }

    /// **The branches and snapshots a project the host keeps holds in `repo`** (1.100, #7866): no
    /// stream, only the refs the binary reads.
    pub(crate) async fn heads_held(
        &self,
        project: &str,
        repo: String,
        waits: bool,
        peer: &Peer,
    ) -> Result<Answer, Refusal> {
        let at = self.kept_project_held(project, peer)?;
        let code = self.code();
        self.order_of(at.join(&repo))
            .refuse_if_held(waits_on_busy(waits, peer))?;
        let heads = blocking(move || code.heads_held(&at, &repo)).await?;
        // What this host can do: a link that does not know the words is told none, where the
        // answer is written to it (`Answer::said_to`, #9345).
        let keeps_partials = self.partials().is_some();
        let records_cuts = self.code().records_cuts();
        let abilities = session::ABILITIES
            .iter()
            .filter(|ability| keeps_partials || **ability != session::Ability::Resumes)
            .filter(|ability| records_cuts || **ability != session::Ability::CutsShallow)
            .copied()
            .collect();
        Ok(Answer::Code { heads, abilities })
    }

    /// **Every repository in the projects the host keeps** (1.69, #4569): no stream, only what
    /// the binary reads. A host that keeps no projects of its own holds none.
    pub(crate) async fn repos_held(&self) -> Result<Answer, Refusal> {
        let Some(projects) = self.projects_kept_in() else {
            return Ok(Answer::ReposHeld {
                repos: Vec::new(),
                unread: Vec::new(),
            });
        };
        let code = self.code();
        let (repos, unread) = blocking(move || code.repos_held(&projects)).await?;
        Ok(Answer::ReposHeld { repos, unread })
    }

    /// **How full the disk of the projects this host keeps is, and what holds it** (1.142, #10756),
    /// by kind and size alone. A host that keeps none, or measures nothing, knows neither.
    pub(crate) async fn disk_held(&self, measure: bool) -> Result<Answer, Refusal> {
        let (Some(clears), Some(projects)) = (self.clears(), self.projects_kept_in()) else {
            return Ok(Answer::DiskHeld(session::DiskHeld {
                free: Some(0),
                ..session::DiskHeld::default()
            }));
        };
        let said = blocking(move || Ok(clears.disk_held(&projects, measure || cfg!(test)))).await?;
        Ok(Answer::DiskHeld(said))
    }

    /// Where a transfer's bundle is kept while it moves: beside the projects the host keeps, so
    /// a large one fills no small temporary folder, and never inside the project itself.
    fn code_scratch(&self, project: &Path) -> PathBuf {
        project
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_else(std::env::temp_dir)
    }
}

/// **How a forge fetch's progress is told** to the link that asked (#9362): at most every
/// [`PROGRESS_EVERY`], and at once where its phase changes.
struct Told {
    hosting: Hosting,
    link: u64,
    send_id: u64,
    last: Mutex<Option<(std::time::Instant, session::FetchPhase, u64)>>,
}

impl Told {
    fn to(hosting: Hosting, link: u64, send_id: u64) -> Told {
        Told {
            hosting,
            link,
            send_id,
            last: Mutex::new(None),
        }
    }

    fn tell(&self, bytes: u64, phase: session::FetchPhase) {
        let now = std::time::Instant::now();
        {
            let mut last = self.last.lock().unwrap_or_else(PoisonError::into_inner);
            if let Some((at, was, told)) = *last
                && was == phase
                && (told == bytes || now.duration_since(at) < PROGRESS_EVERY)
            {
                return;
            }
            *last = Some((now, phase, bytes));
        }
        self.hosting.tell_one_link(
            self.link,
            session::Pushed::CodeFetchProgress {
                send_id: self.send_id,
                bytes,
                phase,
            },
        );
    }
}

/// What a partial is asked about is another host's link's to ask, never a client of this
/// host's own: nothing running on a runner learns of a send, or ends one.
fn for_the_link_alone(peer: &Peer) -> Result<(), Refusal> {
    if peer.scope() == Scope::RemoteLink {
        return Ok(());
    }
    Err(Refusal {
        code: session::NOT_ALLOWED.into(),
        why: "what a runner holds of a send is asked over its link alone".into(),
        data: None,
    })
}

/// Runs `work`, the binary's git or file work, off the link's threads.
async fn blocking<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, Refusal> + Send + 'static,
) -> Result<T, Refusal> {
    tokio::task::spawn_blocking(work)
        .await
        .map_err(|why| not_started(format!("the transfer did not finish: {why}")))?
}

fn unread(why: code::Unread, room: Room) -> Refusal {
    match why {
        code::Unread::Io(io) if io.kind() == std::io::ErrorKind::StorageFull => room.filled(&io),
        code::Unread::TooLarge { .. } => Refusal {
            code: session::TOO_LARGE.into(),
            why: why.to_string(),
            data: None,
        },
        code::Unread::Stalled { .. } | code::Unread::Io(_) => not_started(why.to_string()),
    }
}

/// Reads what the client writes on `stream` into `file`, at most `most` bytes. Answers how many.
async fn take_in(
    stream: &mut purlis_session_protocol::link::Stream,
    file: &Path,
    most: u64,
    room: Room,
) -> Result<u64, Refusal> {
    let mut kept = tokio::fs::File::create(file)
        .await
        .map_err(|why| room.or_not_started("the bundle could not be kept", &why))?;
    let read = code::copy_held_to(stream, &mut kept, most)
        .await
        .map_err(|why| unread(why, room))?;
    kept.flush()
        .await
        .map_err(|why| room.or_not_started("the bundle could not be kept", &why))?;
    Ok(read)
}

/// Writes `file`, where there is one, on `stream` and shuts it.
async fn give_out(
    stream: &mut purlis_session_protocol::link::Stream,
    file: Option<&Path>,
    most: u64,
) -> Result<(), Refusal> {
    if let Some(file) = file {
        let mut read = tokio::fs::File::open(file)
            .await
            .map_err(|why| not_started(format!("the bundle could not be read: {why}")))?;
        code::copy_held_to(&mut read, stream, most)
            .await
            .map_err(|why| unread(why, Room::default()))?;
    }
    stream
        .shutdown()
        .await
        .map_err(|why| not_started(format!("the code stream broke: {why}")))
}

#[cfg(test)]
mod tests;
