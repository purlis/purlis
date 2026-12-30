// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A host that relays to another host (ADR 0078 §4: *"The window reaches a runner through its
//! own `local-ui` connection to its own host, which relays"*, #2042).
//!
//! **Every client link gets a link of its own to the other host**, made with the client's first
//! command and let go of with the client's link. Each command is sent on as it came, and
//! answered with the other host's answer, or its refusal, word for word. Each view's stream the
//! other host opens is joined to a stream on the client's link, byte for byte both ways
//! (snapshot, live bytes one way, acknowledgements the other) under the header the relay writes
//! for it, so the client draws and acknowledges it as one the host opened itself. What the
//! other host pushes reaches the client once it subscribes.
//!
//! **The link to the other host is kept** (#2215, ADR 0078 §2): a relay made with [`Relay::kept`]
//! keeps it through [`keep_linked`](purlis_session_protocol::hostlink::keep_linked), so a link that
//! drops comes back on its own and one renewed ahead of its limit is replaced by the next, with the
//! same pauses and renewal as any kept link, and to the host pinned for it alone. Over each new
//! link the relay carries over what the client's link stands on, and nothing else: it holds the
//! projects the client holds, each where the client holds it now, subscribes again from the
//! client's cursor (the last event it handed the client, so none comes twice), and attaches the
//! client's views again, each with a snapshot, under the numbers the client knows them by and at
//! their next epoch, so the client draws each again as a view that came back. A hold is carried
//! once the other host takes it (#2535): a project it will not hold on the new link is no longer
//! kept for the client, and the client is pushed `not_held` for it, in the other host's words, as
//! the carry-over ends, so it holds the project again itself (#2645). A link renewed
//! ahead of its limit carries the client's commands until the new one carries all of that, and only
//! then ends; after a drop, the client's commands wait while it is carried over. **No command the
//! client sent is sent again**: one the link ended under is refused as unanswered, and while no
//! link is up every command is refused in words saying so, and is not kept. **The client is told
//! the link is down**, pushed `link_down` once each time no link is up, and `link_back` once one is
//! up again and carries what its link stands on (#2496): a link renewed ahead of its limit is
//! neither, and a relay made with [`Relay::new`] tells its client both as a kept one does. These,
//! and `not_held`, are this host's own words: the other host's are never handed on, and neither holds up linking again
//! for a client that has stopped reading. A view the other host will not attach again has ended for
//! good, and the client is told so.
//!
//! **The window takes back its own runner chats' sandboxes** (#2511, ruled 2026-10-17). The
//! relay gives each client link a name of its own, and on every link it makes to the other host
//! for that client it says the name as it carries over the projects held (`take_back`): the other
//! host names that link the confinements of the chats the client started over the links before,
//! made or composed for them, and no other. So after a re-link the window answers its runner
//! chats' asks and changes their reach again, Forgets included. The name is the relay's own
//! word: a client's `take_back` is refused.
//!
//! **A window that comes back takes back its runner chats too** (#2623). The window may name
//! itself on a link, as the link's first command (`name_window`), by the name it keeps for that
//! link across its restarts. The relay then names that client link to the other host by a digest
//! of that name ([`taken_back_as`]), the same after the window restarts, so the runner names the
//! window that comes back its chats again; a link that names itself otherwise, or not at all, is
//! given a name of its own and gets none of them. The name is never sent on, and never said: the
//! other host hears only the digest. While a client link holds a name on a runner no other link
//! takes it there, and a link names itself before anything is sent on it, or not at all.
//!
//! **Code is relayed for the window alone** (1.34, #2046): `take_code` and `give_code` are sent
//! on for a `local-ui` client, and the code stream the other host opens for one is joined to a
//! stream on that client's link under the same header, byte for byte both ways, as it comes. A
//! code stream is never parked or carried over here: a transfer the link ended under is refused,
//! and the window sends again on a new stream. What the runner keeps of the ended one is its
//! host's, in its code store (`purlis_core::codelink::store`), which no chat reaches, never the
//! relay's.
//!
//! **A runner chat's browser runs on the runner, relayed for the window alone** (1.38, #2050):
//! its start, its views, its chat's acts, the person driving it and a login purlis performs in
//! it are sent on for a `local-ui` client only. A login's values cross only as the window
//! decided to send them (the chat's persona opted in for that pool, the desktop connected), and
//! the runner keeps none of them. **A kept login is never relayed** (#2021): a browser's start
//! from kept logins, and a login that keeps one, are refused here, so a kept login stays on the
//! device it was made on.
//!
//! **What only the window may send, the relay sends on for the window alone** (ruled
//! 2026-10-15, #2042): holding a project, dealing its numbers, a start with the window's own
//! `launch`, the window's reply to a line a chat's hooks wrote, and a chat's confinement (its
//! start, the window's answers to its asks, a port withdrawn from it, #2217, and a start that
//! names the confinement the other host composes for it, #2407) cross only for a
//! `local-ui` client, whatever else this host's grants let a client send; and what only the
//! window hears (a held project's hook lines, how saving it goes, what a chat's sandbox did)
//! reaches only a `local-ui` client. This is the one place that rule is enforced: the other
//! host cannot tell a relayed command from one its peer composed, and trusts its peer, this
//! host, as it trusts the window. A start marked as opting out of the sandbox, and a launch
//! that names a harness, are refused by the other host from any scope but its own window's, so
//! one sent on is refused there: a runner composes its harness chats by their names, with its
//! own sandbox. Everything else the other host decides: it serves its link
//! as the scope that link was admitted as, `remote-link` for the link between hosts, and its
//! own check of that scope's grants (FD-27) refuses what the scope may not send, before its
//! host hears of it; the client is told that refusal.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::Duration;

use futures::FutureExt;
use futures::future::BoxFuture;
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::browsing::Secret;
use purlis_session_protocol::code;
use purlis_session_protocol::forge;
use purlis_session_protocol::grants::Power;
use purlis_session_protocol::hostlink::{Down, Linked, Links};
use purlis_session_protocol::link::{Acceptor, Link, Opener, Stream};
use purlis_session_protocol::session::{
    self, Answer, Attached, CallError, Client, Command, Events, Peer, Pushed, Refusal, Since,
    StartProgram, Told, ViewEnd, ViewKind, ViewRole,
};
use purlis_session_protocol::version::Version;
use purlis_session_protocol::view::{Epoch, Header, ViewId};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::sync::{Notify, mpsc, oneshot, watch};
use tokio::task::AbortHandle;

/// How a relay reaches the other host once: a new link to it, or why there is none.
pub type Dial = Arc<dyn Fn() -> BoxFuture<'static, Result<Link, String>> + Send + Sync>;

/// How a relay keeps a link to the other host: each call keeps one more, for one client link,
/// as [`keep_linked`](purlis_session_protocol::hostlink::keep_linked) does (to the host pinned
/// for it, linked again when it drops, renewed ahead of its limit), and dropping what it
/// answered lets that link go.
pub type Keep = Arc<dyn Fn() -> Links + Send + Sync>;

/// One client link's links to the other host, told in order, until no more will come.
trait Taken: Send {
    fn next(&mut self) -> BoxFuture<'_, Option<Linked>>;

    /// The relay has moved to the last link it was told is up.
    fn moved(&self);

    /// The window asked to link now (#7134): a pause between tries ends. One dial has none.
    fn try_now(&self) {}
}

impl Taken for Links {
    fn next(&mut self) -> BoxFuture<'_, Option<Linked>> {
        Box::pin(Links::next(self))
    }

    fn moved(&self) {
        Links::moved(self);
    }

    fn try_now(&self) {
        Links::try_now(self);
    }
}

/// One dial's link, or why there is none, and then no more.
struct Dialed(Option<oneshot::Receiver<Result<Link, String>>>);

impl Taken for Dialed {
    fn next(&mut self) -> BoxFuture<'_, Option<Linked>> {
        Box::pin(async move {
            let made = self.0.take()?.await;
            Some(match made {
                Ok(Ok(link)) => Linked::Up(Box::new(link)),
                Ok(Err(why)) => Linked::Down(Down::because(why)),
                Err(_) => Linked::Down(Down::because("the dial was let go of")),
            })
        })
    }

    fn moved(&self) {}
}

/// What a relay takes each client link's links to the other host from.
type Source = Arc<dyn Fn() -> Box<dyn Taken> + Send + Sync>;

/// The most pushed events the relay holds for a client that has not read them.
const MOST_PUSHED_QUEUED: usize = 1024;

/// How long a view's stream the other host opened waits for its attach's answer before it is
/// let go of: the link's own deadline for hearing nothing (ADR 0078, amended 2026-10-14). It
/// also bounds a view's end (#8488): an end waits at most this long for the link's streams to
/// settle before it is told ([`Joining::ours_once_settled`]), and one told before its attach's
/// answer is kept this long for that answer, then let go of ([`Joins::ended_early`]). And a stream
/// says what it is within this long of coming, or is let go of (#8539, [`join_one`]).
const PARKED_FOR: Duration = Duration::from_secs(30);

/// What a relay keeps for each client link, by the client link's number.
type ByLink = Arc<Mutex<HashMap<u64, Arc<Relayed>>>>;

/// What each client link that named itself is named to the other host, by the client link's
/// number, until its first command after the name makes what the relay keeps for it (#2623).
type Named = Arc<Mutex<HashMap<u64, String>>>;

/// **The window each client link of a host's relays is named, by the client link's number**
/// (#2744): one for the whole host, shared by every relay its links make
/// ([`Relay::claiming`]), so while one link holds a window's name on a runner, no link of another
/// relay of the same host takes it there. A link's name ends with it. Each is kept with its runner.
pub type Claimed = Arc<Mutex<HashMap<u64, String>>>;

/// Relays every client link's commands to the other host its links reach. A clone is the same
/// relay.
#[derive(Clone)]
pub struct Relay {
    source: Source,
    links: ByLink,
    named: Named,
    claimed: Claimed,
    /// The runner this relay's names are held on ([`Relay::claiming`]).
    claims_on: String,
    /// What each new link to the other host sends first while this host is stopped (#2051).
    stop_first: Option<crate::reach::StopFirst>,
    /// The window's note of each program it relays (#3380), kept here and never sent on: the
    /// host's, which every relay it makes shares ([`Relay::claiming`]).
    notes: KeptNotes,
}

/// **The window's notes of the programs a host's relays send on** (#3380), which every relay of
/// one host shares, as it shares [`Claimed`]: a window's link that ends takes its relay with it,
/// and the window's next link is relayed by another.
pub(crate) type KeptNotes = Arc<Mutex<Notes>>;

/// **The window's notes of the programs a host's relays send on for it** (#3380, session
/// protocol 1.102): what a window that comes back after a crash takes a runner's browser back
/// by. A link between hosts keeps no note of a program (the grants table's `note_program` row),
/// so the window's own host keeps it, as that window's: by the runner the relay reaches, the
/// relay's name for the window's link ([`taken_back_as`]) and the program, read back only into
/// what that runner answers a link of that same window to `programs_of`. Notes come only from
/// here: a note in the runner's own answer is never passed on. At most [`MOST_NOTES_KEPT`]
/// across every window, each window holding a share of its own (#8492): one more lets go of the
/// oldest note of the window holding the most, the noting window's own when it holds as many as
/// any, so a window noting past its share never lets go of another window's notes. A program
/// closed or stopped through a relay, or one the runner says has ended, has its note let go of.
#[derive(Default)]
pub(crate) struct Notes {
    kept: HashMap<NoteOf, (u64, session::ProgramNote)>,
    /// How many notes were kept: the order each was kept in.
    count: u64,
}

/// The most window notes the desktop's host keeps, across every relay it makes and every window
/// (#3380): far past the browsers a device runs at once, so only a window that never closes what
/// ended reaches it. Shared out between windows as they note (#8492).
const MOST_NOTES_KEPT: usize = 1024;

/// Whose a kept note is: the runner (as [`Relay::claiming`] names it), the window, the program.
type NoteOf = (String, String, String);

impl Notes {
    /// How many it keeps.
    pub(crate) fn len(&self) -> usize {
        self.kept.len()
    }

    fn keep(&mut self, key: NoteOf, note: session::ProgramNote) {
        if !self.kept.contains_key(&key)
            && self.kept.len() >= MOST_NOTES_KEPT
            && let Some(going) = self.to_let_go_of_for(&key.1)
        {
            self.kept.remove(&going);
        }
        self.count += 1;
        self.kept.insert(key, (self.count, note));
    }

    /// **The note to let go of so `window` can keep one more** (#8492): the oldest of the window
    /// holding the most, across every runner. `window`'s own when it holds as many as any, so
    /// a window past its share takes room only from itself; otherwise the oldest of those holding
    /// the most, which are past theirs.
    fn to_let_go_of_for(&self, window: &str) -> Option<NoteOf> {
        let mut held: HashMap<&str, usize> = HashMap::new();
        for (_, of, _) in self.kept.keys() {
            *held.entry(of.as_str()).or_default() += 1;
        }
        let most = held.values().copied().max()?;
        let its_own = held.get(window).copied().unwrap_or(0) >= most;
        self.kept
            .iter()
            .filter(|((_, of, _), _)| {
                if its_own {
                    of == window
                } else {
                    held[of.as_str()] == most
                }
            })
            .min_by_key(|(_, (order, _))| *order)
            .map(|(key, _)| key.clone())
    }

    fn of(&self, key: &NoteOf) -> Option<session::ProgramNote> {
        self.kept.get(key).map(|(_, note)| note.clone())
    }

    fn forget(&mut self, key: &NoteOf) {
        self.kept.remove(key);
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

impl Relay {
    /// A relay that dials one link to the other host for each client link, with its first
    /// command. A link that ends is dialed again with the next command after it, and carries
    /// over what the client's link stands on as a kept link does.
    pub fn new(dial: Dial) -> Relay {
        Relay::from_source(Arc::new(move || {
            // The dial runs on a task of its own, so a client link that ends while it dials
            // lets go of the link it makes once it is made, rather than cutting it off halfway.
            let (made, link) = oneshot::channel();
            let dialing = dial();
            tokio::spawn(async move {
                let _ = made.send(dialing.await);
            });
            Box::new(Dialed(Some(link)))
        }))
    }

    /// A relay that keeps a link to the other host for each client link through `keep`, from
    /// the client's first command until its link ends (#2215).
    pub fn kept(keep: Keep) -> Relay {
        Relay::from_source(Arc::new(move || Box::new(keep())))
    }

    fn from_source(source: Source) -> Relay {
        Relay {
            source,
            links: Arc::default(),
            named: Arc::default(),
            claimed: Arc::default(),
            claims_on: String::new(),
            stop_first: None,
            notes: Arc::default(),
        }
    }

    /// This relay, each new link it makes to the other host carrying `first`'s stop before
    /// anything else while this host is stopped (#2051, ADR 0078 §7).
    pub(crate) fn stopping_first(mut self, first: crate::reach::StopFirst) -> Relay {
        self.stop_first = Some(first);
        self
    }

    /// This relay, holding the names its client links take in `claimed`, which other relays of
    /// the same host share (#2744): a name another of their links holds is refused here too. The
    /// window's notes of what it relays are kept in `notes`, which they share too (#3380).
    ///
    /// **A name is held per runner** (#4248): the runner each link reaches, `runner`, is what its
    /// name takes back chats on, so a window's link to a draining runner and its link to the
    /// pool's runner now share the one name the window keeps, and two links never hold it on one
    /// runner.
    pub(crate) fn claiming(mut self, claimed: Claimed, notes: KeptNotes, runner: &str) -> Relay {
        self.claimed = claimed;
        self.notes = notes;
        self.claims_on = runner.to_owned();
        self
    }

    /// Whose the note of `program` is, relayed for `window` on this relay's runner.
    fn note_of(&self, window: &str, program: &str) -> NoteOf {
        (
            self.claims_on.clone(),
            window.to_owned(),
            program.to_owned(),
        )
    }

    /// What the relay keeps for `peer`'s link, made with its first command. A link that has
    /// ended gets nothing: a call it sent that is carried out after its end makes nothing, and
    /// leaves nothing behind.
    fn relayed(&self, peer: &Peer) -> Result<Arc<Relayed>, Refusal> {
        if peer.has_ended() {
            return Err(ended());
        }
        let relayed = Arc::clone(lock(&self.links).entry(peer.link()).or_insert_with(|| {
            Arc::new(Relayed::start(
                Arc::clone(&self.source),
                peer.opener().clone(),
                peer.scope(),
                lock(&self.named).remove(&peer.link()),
                self.stop_first.clone(),
            ))
        }));
        // The link ended while this one was made: what it made goes with it.
        if peer.has_ended() {
            lock(&self.links).remove(&peer.link());
            return Err(ended());
        }
        Ok(relayed)
    }
}

/// The programs whose given-up starts are being closed on a runner ([`Relay::closes_a_late_start`]),
/// by program id (a ULID, unique everywhere). A start for the same id again, which a retried chat
/// makes, ends its closing: what it began is the chat now, not the orphan.
///
/// Held across a closer's check and its send (an async lock), so a start made again waits for a
/// Close already on its way, and is sent after it, never before: the Close cannot reach the
/// program the retried start began.
static CLOSING: tokio::sync::Mutex<std::collections::BTreeSet<String>> =
    tokio::sync::Mutex::const_new(std::collections::BTreeSet::new());

/// A start for `program` is made again: no given-up start of it is closed any more.
pub(crate) async fn stops_closing_a_late_start(program: &str) {
    CLOSING.lock().await.remove(program);
}

/// How many times a start given up on is closed on the runner, if the runner began it
/// ([`Relay::closes_a_late_start`]): at once, then after `every`, twice that, and so on.
const LATE_START_TRIES: usize = 9;

impl Relay {
    /// **The step `peer`'s start is on, in words** (#7187): where the link to the other host is.
    /// Said when a start has taken too long.
    pub(crate) fn step_of(&self, peer: &Peer) -> String {
        let Ok(relayed) = self.relayed(peer) else {
            return "the link this was sent on had ended".to_owned();
        };
        match &*relayed.standing.borrow() {
            Standing::Linking => "linking to the runner".to_owned(),
            Standing::Down(down) | Standing::Over(Some(down)) => {
                format!("linking to the runner, which is down: {}", down.why)
            }
            Standing::Over(None) => "the link to the runner, which had ended".to_owned(),
            Standing::Up(_) => "the runner starting the program".to_owned(),
        }
    }

    /// **Closes `program` on the other host, if a start that was given up on began it after all**
    /// (#7187): the start ran out of time and its client was told it failed, but the runner may
    /// have begun the program meanwhile, and a chat nobody knows of would run there for ever.
    /// Tried at once and again, each time after twice the last pause from `every`, for as long as
    /// [`LATE_START_TRIES`] say, on the link the start went over; a runner that holds no such
    /// program refuses each try, which is the usual end of it. Done on a task of its own: the
    /// start's refusal does not wait for it.
    pub(crate) async fn closes_a_late_start(
        &self,
        peer: &Peer,
        program: String,
        every: std::time::Duration,
    ) {
        let Ok(relayed) = self.relayed(peer) else {
            return;
        };
        let standing = relayed.standing.clone();
        CLOSING.lock().await.insert(program.clone());
        tokio::spawn(async move {
            let mut pause = std::time::Duration::ZERO;
            for _ in 0..LATE_START_TRIES {
                tokio::time::sleep(pause).await;
                // The lock is held from the check to the Close's answer.
                let closing = CLOSING.lock().await;
                if !closing.contains(&program) {
                    return;
                }
                let up = match &*standing.borrow() {
                    Standing::Up(up) => Some(Arc::clone(up)),
                    _ => None,
                };
                if let Some(up) = up
                    && up
                        .call(Command::Close {
                            program: program.clone(),
                        })
                        .await
                        .is_ok()
                {
                    return;
                }
                drop(closing);
                pause = if pause.is_zero() { every } else { pause * 2 };
            }
        });
    }

    /// **Waits, for at most `patience`, for the link `peer`'s commands go over to come up** (#4403):
    /// for a runner on its way back, which refuses each link until it is vouched for. It ends at
    /// once on what waiting cannot mend, a changed key or a runner gone for good, and whatever it
    /// ends on, the command that waited goes on to say so as it would have. Answers whether the
    /// link came up.
    pub(crate) async fn waits_for_its_runner(
        &self,
        peer: &Peer,
        patience: std::time::Duration,
    ) -> bool {
        // Only the watch is held: a link that ends lets its relayed link go, and that ends this.
        let Ok(mut standing) = self.relayed(peer).map(|relayed| relayed.standing.clone()) else {
            return false;
        };
        tokio::time::timeout(patience, async {
            loop {
                let (waits, up) = match &*standing.borrow_and_update() {
                    Standing::Linking => (true, false),
                    Standing::Down(down) => (!down.stops_retrying(), false),
                    Standing::Up(_) => (false, true),
                    Standing::Over(_) => (false, false),
                };
                if !waits {
                    return up;
                }
                if standing.changed().await.is_err() {
                    return false;
                }
            }
        })
        .await
        .unwrap_or(false)
    }

    /// **`peer` subscribes while its runner comes back** (#4403): a window subscribes as its link
    /// opens, before it holds or starts anything, and a refusal there would end the start before
    /// its wait. Where no link is up, what it subscribes from is kept, the link up next carries it
    /// over from there, and the window hears `link_back`. Anything else goes as a subscribe does.
    pub(crate) async fn subscribes_as_its_runner_comes_back(
        &self,
        since: Since,
        peer: &Peer,
    ) -> Result<mpsc::Receiver<Pushed>, Refusal> {
        let relayed = self.relayed(peer)?;
        let mut standing = relayed.standing.clone();
        while matches!(&*standing.borrow_and_update(), Standing::Linking) {
            if standing.changed().await.is_err() {
                return Err(ended());
            }
        }
        let (told, pushed) = mpsc::channel(MOST_PUSHED_QUEUED);
        let comes_up = {
            // Counted, so a carry-over that began meanwhile waits for what is kept here.
            let _changing = Counted::start(&relayed.client.changing);
            let comes_up = matches!(
                &*standing.borrow(),
                Standing::Down(down) if !down.stops_retrying()
            );
            if comes_up {
                let mut kept = relayed.client.kept();
                kept.subscriber = Some(told);
                kept.subscriptions += 1;
                kept.cursor = since.clone();
            }
            comes_up
        };
        if !comes_up {
            return session::Host::subscribe(self, since, peer).await;
        }
        // A link that came up just before that was kept was not carried it: it is told here.
        if matches!(&*standing.borrow(), Standing::Up(_)) {
            let upstream = relayed.up(peer).await?;
            upstream.call(Command::Subscribe { since }).await?;
        }
        Ok(pushed)
    }

    /// **`peer`'s link is the window that keeps `name` for it** (#2623): every link to the other
    /// host made for it names the window there by [`taken_back_as`] `name`. Refused on a link
    /// that sent anything before, and while another client link holds the name.
    fn name(&self, name: &Secret, peer: &Peer) -> Result<Answer, Refusal> {
        if peer.has_ended() {
            return Err(ended());
        }
        let window = taken_back_as(name);
        let links = lock(&self.links);
        let mut named = lock(&self.named);
        if links.contains_key(&peer.link()) || named.contains_key(&peer.link()) {
            return Err(Refusal {
                code: session::MALFORMED.into(),
                why: "a window names itself as its link's first command, and this link has \
                      sent one before"
                    .into(),
                data: None,
            });
        }
        let claim = format!("{} {window}", self.claims_on);
        let mut claimed = lock(&self.claimed);
        let held = links
            .values()
            .any(|relayed| relayed.client.window == window)
            || named.values().any(|other| *other == window)
            || claimed
                .iter()
                .any(|(link, other)| *link != peer.link() && *other == claim);
        if held {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "another window's link holds this name now".into(),
                data: None,
            });
        }
        claimed.insert(peer.link(), claim);
        named.insert(peer.link(), window);
        // A link that ended meanwhile holds no name: its end may already have been dealt with,
        // and would not let go of one taken after it.
        if peer.has_ended() {
            claimed.remove(&peer.link());
            named.remove(&peer.link());
            return Err(ended());
        }
        Ok(Answer::Done)
    }
}

/// **The name the relay gives the window that keeps `name`, on every link to the other host it
/// makes for it** (#2623): a digest of it, so the other host never learns the name itself, and
/// the same after the window restarts.
fn taken_back_as(name: &Secret) -> String {
    use sha2::Digest;
    let mut digest = sha2::Sha256::new();
    digest.update(b"purlis window, as a relay names it\0");
    digest.update(name.expose().as_bytes());
    digest
        .finalize()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// **What a command on a client link that has ended is told**: the relay sends it nowhere, so
/// nothing of it ran on the other host, and it stays [`session::NOT_STARTED`] (#3833). A command
/// already sent on when a link ends is [`refused`]'s.
fn ended() -> Refusal {
    Refusal {
        code: session::NOT_STARTED.into(),
        why: "the link this was sent on has ended".into(),
        data: None,
    }
}

/// Where the link to the other host is, as a client link's commands find it.
#[derive(Clone)]
enum Standing {
    /// A link is coming up, or what the client's link stands on is being carried over to it.
    Linking,
    /// A link is up, and carries what the client's link stands on.
    Up(Arc<Upstream>),
    /// No link is up, and why.
    Down(Down),
    /// No link is up and no more will come of the links being taken: the next command takes
    /// links anew. With the Down that ended them where the other host is gone for good
    /// (#4149): a command that took links anew once and found it still gone is refused.
    Over(Option<Down>),
}

/// What the relay keeps for one client link.
struct Relayed {
    client: Arc<ClientLink>,
    standing: watch::Receiver<Standing>,
    /// A command found the links over: take links anew.
    again: Arc<Notify>,
    /// The window asked to link now (`link_now`, #7134): the links being taken try at once.
    try_now: Arc<Notify>,
    keeper: AbortHandle,
}

impl Drop for Relayed {
    fn drop(&mut self) {
        // What was being dialed is let go of once it is made, by the source's own task.
        self.keeper.abort();
    }
}

impl Relayed {
    /// What the relay keeps for a client link, named to the other host as `window`, where it
    /// named itself, and else by a name of its own.
    fn start(
        source: Source,
        opener: Opener,
        scope: Scope,
        window: Option<String>,
        stop_first: Option<crate::reach::StopFirst>,
    ) -> Relayed {
        let client = Arc::new(ClientLink {
            scope,
            stop_first,
            window: window.unwrap_or_else(|| ulid::Ulid::generate().to_string()),
            opener,
            kept: Mutex::default(),
            handing: tokio::sync::Mutex::new(()),
            changing: watch::channel(0).0,
            parked: AtomicU64::new(0),
        });
        let (tell, standing) = watch::channel(Standing::Linking);
        let (again, try_now) = (Arc::new(Notify::new()), Arc::new(Notify::new()));
        let keeper = tokio::spawn(keep(
            source,
            Arc::clone(&client),
            tell,
            Arc::clone(&again),
            Arc::clone(&try_now),
        ))
        .abort_handle();
        Relayed {
            client,
            standing,
            again,
            try_now,
            keeper,
        }
    }

    /// **Try now** (`link_now`, #7134): links being taken try again at once, and links that
    /// are over are taken anew, as a command that finds them over takes them.
    fn link_now(&self) {
        if matches!(*self.standing.borrow(), Standing::Over(_)) {
            // Links taken anew: the ended ones are told Try now first ([`waits_for_links_anew`]),
            // so a connector's memory of why the last try failed (a refused machine's) is let go
            // of before the new ones dial, and the click is not answered from it (#7187).
            self.try_now.notify_one();
            self.again.notify_one();
        } else {
            self.try_now.notify_one();
        }
    }

    /// The link that is up and carries what the client's link stands on; or the refusal that
    /// says no link is up. A client link that ended while it waited is refused, so nothing it
    /// sent is sent on.
    async fn up(&self, peer: &Peer) -> Result<Arc<Upstream>, Refusal> {
        let mut standing = self.standing.clone();
        // Whether this command took links anew after a far end found gone (#4149): it does
        // once, and is refused if it is gone still, so nothing loops on it.
        let mut asked_again = false;
        loop {
            match standing.borrow_and_update().clone() {
                Standing::Up(_) if peer.has_ended() => return Err(ended()),
                Standing::Up(upstream) => return Ok(upstream),
                Standing::Down(down) => return Err(not_linked(&down)),
                // A security stop is not dialled again by each command that meets it: only the
                // person's OK (`link_now`) takes links anew (#7187).
                Standing::Over(Some(gone)) if asked_again || gone.host_key_changed => {
                    return Err(not_linked(&gone));
                }
                Standing::Over(gone) => {
                    asked_again |= gone.is_some();
                    self.again.notify_one();
                }
                Standing::Linking => {}
            }
            if standing.changed().await.is_err() {
                return Err(ended());
            }
        }
    }
}

impl Relayed {
    /// [`Relayed::up`], for a command that changes what the client's link stands on: counted
    /// as changing it, on a link that is still the one up once it is counted, so a carry-over
    /// that began meanwhile waits for it, or it waits for the carry-over.
    async fn up_changing(&self, peer: &Peer) -> Result<(Arc<Upstream>, Counted<'_>), Refusal> {
        loop {
            let upstream = self.up(peer).await?;
            let changing = Counted::start(&self.client.changing);
            if matches!(&*self.standing.borrow(), Standing::Up(now) if Arc::ptr_eq(now, &upstream))
            {
                return Ok((upstream, changing));
            }
        }
    }
}

fn not_linked(down: &Down) -> Refusal {
    let why = &down.why;
    if down.key_changed {
        return Refusal {
            code: session::KEY_CHANGED.into(),
            why: format!(
                "Runner refused ({why}). purlis sent it nothing and does not link to it until it \
                 is removed and added again"
            ),
            data: None,
        };
    }
    // A link that stopped is said by its own code, and why as a word (#9345): never only in the
    // sentence, nor left for the `link_down` that races it.
    let stopped = |reason: session::RefusalReason, why: String| Refusal {
        code: session::LINK_STOPPED.into(),
        why,
        data: session::RefusalData {
            reason: Some(reason),
            ..session::RefusalData::default()
        }
        .held(),
    };
    if down.gone {
        return stopped(
            session::RefusalReason::Gone,
            format!(
                "Runner removed outside purlis ({why}). purlis sent it nothing and does not link \
                 to it again: make the runner again in its pool's settings, then send this again"
            ),
        );
    }
    if down.host_key_changed {
        return stopped(
            session::RefusalReason::HostKeyChanged,
            format!(
                "The runner's machine presented another key than the one trusted ({why}). purlis \
                 sent it nothing and does not link to it until you say it is all right: check \
                 and trust it again in the pool's settings, then send this again"
            ),
        );
    }
    if down.refused {
        return stopped(
            session::RefusalReason::Refused,
            format!(
                "The runner's machine refused ({why}). purlis sent it nothing and stopped trying: open \
                 the pool in Settings › Pools and check its connection, then send this again"
            ),
        );
    }
    Refusal {
        code: session::NOT_LINKED.into(),
        why: format!(
            "Runner not linked ({why}). purlis is linking to it again and sent it nothing: send \
             this again once the runner is back"
        ),
        data: None,
    }
}

/// Take `source`'s links for a client link, one after another, and carry what the client's
/// link stands on over to each that comes up. When no more come, wait for a command to ask for
/// links again. The client is told once each time no link is up, again each time why changes,
/// and once one is back ([`LinkTold`]); a link renewed ahead of its limit is neither.
async fn keep(
    source: Source,
    client: Arc<ClientLink>,
    tell: watch::Sender<Standing>,
    again: Arc<Notify>,
    try_now: Arc<Notify>,
) {
    let mut told = LinkTold::default();
    loop {
        let mut links = source();
        // The far end was found gone for good, which ends the links (#4149).
        let mut gone: Option<Down> = None;
        let mut up: Option<Arc<Upstream>> = None;
        // A link renewed ahead of its limit, which still answers what was sent on it.
        let mut retiring: Option<Arc<Upstream>> = None;
        let mut no_more = false;
        while !(no_more && up.is_none()) {
            let link_ended = async {
                match &up {
                    Some(upstream) => upstream.ended.notified().await,
                    None => std::future::pending().await,
                }
            };
            let drained = async {
                match &retiring {
                    Some(upstream) => upstream.drained().await,
                    None => std::future::pending().await,
                }
            };
            tokio::select! {
                linked = links.next(), if !no_more => match linked {
                    Some(Linked::Up(link)) => {
                        // A renewal leaves the link before it carrying commands while this is
                        // carried over; after a drop, commands wait for it.
                        if up.is_none() {
                            tell.send_replace(Standing::Linking);
                        }
                        match carry_over(*link, &client, &tell).await {
                            Err(NotCarried::StopRefused) => {
                                // The runner did not take the stop: no link to it carries the
                                // window on, the one being renewed neither (#2051).
                                up = None;
                                retiring = None;
                                let why = "the runner did not take this machine's stop";
                                tell.send_replace(Standing::Down(Down::because(why)));
                                told.down(&client, &Down::because(why));
                            }
                            Ok(upstream) => {
                                // The link it replaces ends once what was sent on it is
                                // answered: the kept link is told the relay has moved then.
                                retiring = up.replace(Arc::clone(&upstream));
                                tell.send_replace(Standing::Up(upstream));
                                told.back(&client);
                                if retiring.is_none() {
                                    links.moved();
                                }
                            }
                            // The new link ended first: a link renewed ahead of its limit carries
                            // on until it ends, and with none, no link is up.
                            Err(NotCarried::Ended) => match &up {
                                Some(old) => {
                                    tell.send_replace(Standing::Up(Arc::clone(old)));
                                }
                                None => {
                                    let why = "the link to it ended as it came up";
                                    tell.send_replace(Standing::Down(Down::because(why)));
                                    told.down(&client, &Down::because(why));
                                }
                            },
                        }
                    }
                    Some(Linked::Down(down)) => {
                        up = None;
                        retiring = None;
                        told.down(&client, &down);
                        gone = down.ends_its_links().then(|| down.clone());
                        tell.send_replace(Standing::Down(down));
                    }
                    None => no_more = true,
                },
                () = drained => {
                    retiring = None;
                    links.moved();
                }
                () = try_now.notified() => links.try_now(),
                () = link_ended => {
                    up = None;
                    let why = "the link to it ended";
                    tell.send_replace(Standing::Down(Down::because(why)));
                    told.down(&client, &Down::because(why));
                }
            }
        }
        tell.send_replace(Standing::Over(gone));
        waits_for_links_anew(links.as_mut(), &again, &try_now).await;
        tell.send_replace(Standing::Linking);
    }
}

/// Wait until a command asks for links anew, with the links that ended still in hand.
///
/// **A Try now that came with the ask is let go of to these links first** (#7187): their Try now
/// lets go of what the connector remembers of why the last try failed, and the new links dial
/// the moment they are taken, so it must be done before [`Source`] is called or the click would
/// be answered from a remembered Refused.
async fn waits_for_links_anew(ended: &mut dyn Taken, again: &Notify, try_now: &Notify) {
    again.notified().await;
    if try_now.notified().now_or_never().is_some() {
        ended.try_now();
    }
}

/// What the client was last told of the link to the other host (#2496).
#[derive(Default, Clone, PartialEq, Eq)]
enum LinkTold {
    /// Nothing since the link was last up: it is up, as far as the client knows.
    #[default]
    Up,
    /// That no link is up, why, whether the other host is gone for good (#4149), and whether it
    /// answers and refuses (#7187).
    Down {
        gone: bool,
        refused: bool,
        host_key_changed: bool,
        why: String,
    },
}

impl LinkTold {
    /// No link is up, for `why`: the client is told, unless it was told already. A link that
    /// went down and then finds the other host gone for good is told again, gone (#4149): the
    /// container removed while a link was up first ends that link. A link that stays down for
    /// another reason than the one told is told again, with it (#7134): what the window says
    /// of an outage is what the last try found, not what ended the link.
    fn down(&mut self, client: &ClientLink, down: &Down) {
        let (tell, was_gone) = match &*self {
            LinkTold::Up => (true, false),
            LinkTold::Down {
                gone,
                refused,
                host_key_changed,
                why,
            } => (
                (down.gone && !gone)
                    || (down.refused && !refused)
                    || (down.host_key_changed && !host_key_changed)
                    || *why != down.why,
                *gone,
            ),
        };
        *self = LinkTold::Down {
            gone: down.gone || was_gone,
            refused: down.refused,
            host_key_changed: down.host_key_changed,
            why: down.why.clone(),
        };
        if tell {
            client.tell_now(Pushed::LinkDown {
                why: down.why.clone(),
                key_changed: down.key_changed,
                gone: down.gone,
                refused: down.refused,
                host_key_changed: down.host_key_changed,
            });
        }
    }

    /// A link is up and carries what the client's link stands on: a client told it was down is
    /// told it is back. One word for each outage, so it waits for room, on a task of its own,
    /// and never holds up the link.
    fn back(&mut self, client: &Arc<ClientLink>) {
        if matches!(std::mem::replace(self, LinkTold::Up), LinkTold::Down { .. }) {
            let client = Arc::clone(client);
            tokio::spawn(async move { client.tell(Pushed::LinkBack {}).await });
        }
    }
}

/// A client link, as the relay keeps it: who it is, and what it stands on, which the relay
/// carries over to each new link to the other host.
struct ClientLink {
    scope: Scope,
    /// What a new link to the other host sends first while this host is stopped (#2051).
    stop_first: Option<crate::reach::StopFirst>,
    /// The relay's name for this client link, which every link to the other host made for it
    /// says ([`Command::TakeBack`], #2511): a name no other live client link is given, the
    /// digest of the window's own where it named itself ([`taken_back_as`], #2623).
    window: String,
    opener: Opener,
    kept: Mutex<Kept>,
    /// Held while an event is handed to the client, so the cursor moves only once it has been.
    handing: tokio::sync::Mutex<()>,
    /// How many commands that change what the client's link stands on are being carried out.
    changing: watch::Sender<usize>,
    /// The number the next view stream that waits for its attach is given.
    parked: AtomicU64,
}

/// What a client link stands on at the other host.
#[derive(Default)]
struct Kept {
    /// The projects it holds there, by id, with where each is.
    held: BTreeMap<String, String>,
    /// Where what the other host pushes goes: the client's subscription, while it has one.
    subscriber: Option<mpsc::Sender<Pushed>>,
    /// How many times the client has subscribed: a carry-over carries the last.
    subscriptions: u64,
    /// For each device, the last event handed to the client, or where it subscribed from.
    cursor: Since,
    /// Its views, by the number the client knows each by.
    views: BTreeMap<u32, KeptView>,
    /// The number the next view is given.
    last_view: u32,
}

/// One of a client's views: what attaches it again, and its last epoch on the client's link.
struct KeptView {
    program: String,
    kind: ViewKind,
    role: Option<ViewRole>,
    rate: Option<u32>,
    history: Option<u32>,
    epoch: u32,
}

impl KeptView {
    fn attach(&self) -> Command {
        Command::AttachView {
            program: self.program.clone(),
            kind: self.kind,
            role: self.role,
            rate: self.rate,
            history: self.history,
        }
    }
}

/// One of what a count counts, while it lasts: a command in flight on a link, or one that
/// changes what a client link stands on, which a carry-over waits for so it carries what it
/// changed.
struct Counted<'a>(&'a watch::Sender<usize>);

impl<'a> Counted<'a> {
    fn start(count: &'a watch::Sender<usize>) -> Counted<'a> {
        count.send_modify(|count| *count += 1);
        Counted(count)
    }
}

impl Drop for Counted<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

impl ClientLink {
    fn kept(&self) -> MutexGuard<'_, Kept> {
        lock(&self.kept)
    }

    /// Hand `pushed` to the client's subscription, while it has one.
    async fn tell(&self, pushed: Pushed) {
        let Some(target) = self.kept().subscriber.clone() else {
            return;
        };
        if target.send(pushed).await.is_err() {
            self.kept().subscriber = None;
        }
    }

    /// Hand `pushed` to the client's subscription, while it has one, without waiting for room:
    /// a client that has stopped reading never holds up linking again, and is not told what
    /// does not fit. It learns its views are back as each draws again (#2496).
    fn tell_now(&self, pushed: Pushed) {
        let Some(target) = self.kept().subscriber.clone() else {
            return;
        };
        if let Err(mpsc::error::TrySendError::Closed(_)) = target.try_send(pushed) {
            self.kept().subscriber = None;
        }
    }

    /// The client's view `ours` ended for good: it is told so once, however many links say so.
    async fn view_ended(&self, ours: u32, why: ViewEnd) {
        if self.kept().views.remove(&ours).is_some() {
            self.tell(Pushed::ViewEnded { view: ours, why }).await;
        }
    }

    /// Hand an event to the client's subscription unless it was handed one at or after it,
    /// over this link or one before; the cursor moves once it has been handed.
    async fn hand_event(&self, event: session::Event) {
        let _handing = self.handing.lock().await;
        let (target, device, seq) = {
            let kept = self.kept();
            let Some(target) = kept.subscriber.clone() else {
                return;
            };
            if kept
                .cursor
                .get(&event.device_id)
                .is_some_and(|last| event.seq <= *last)
            {
                return;
            }
            (target, event.device_id.clone(), event.seq)
        };
        if target.send(Pushed::Event(event)).await.is_err() {
            self.kept().subscriber = None;
            return;
        }
        self.kept().cursor.insert(device, seq);
    }

    /// Join `from`, a code stream the other host opened, after its header, to a new stream on the
    /// client's link under the same header (1.34, #2046), byte for byte both ways. Only a
    /// `local-ui` client asked for one: the relay sends no transfer on for any other.
    async fn join_code(&self, from: Stream, header: code::Header) {
        self.join_for_the_window(from, &header.to_bytes()).await;
    }

    /// Join `from`, a forge stream the other host opened (1.106, #8734), after its header, to a
    /// new stream on the client's link under the same header, byte for byte both ways. **The
    /// window's link alone**: no other client is handed a runner chat's forge call.
    async fn join_forge(&self, from: Stream, header: &forge::Header) {
        self.join_for_the_window(from, &header.to_bytes()).await;
    }

    /// Join `from` to a new stream on the client's link that opens with `header`, byte for byte
    /// both ways, where the client is the window (`local-ui`); for any other client it is let go
    /// of, which ends it for the other host.
    async fn join_for_the_window(&self, mut from: Stream, header: &[u8]) {
        if self.scope != Scope::LocalUi {
            return;
        }
        let Ok(mut to) = self.opener.open().await else {
            return;
        };
        if to.write_all(header).await.is_err() {
            return;
        }
        let _ = tokio::io::copy_bidirectional(&mut from, &mut to).await;
    }

    /// Join `from`, a view's stream the other host opened, after its header, to a new stream on
    /// the client's link for its view `view`, at that view's next epoch. `settling` is let go of
    /// once everything the other host sent on it is on the client's stream and that is shut, so
    /// the view's end is told after its last byte (#8488).
    async fn join(&self, from: Stream, view: u32, snapshot: u32, settling: Settling) {
        let Some(epoch) = self.kept().views.get_mut(&view).and_then(|kept| {
            kept.epoch = kept.epoch.checked_add(1)?;
            Some(kept.epoch)
        }) else {
            return;
        };
        let Ok(mut to) = self.opener.open().await else {
            return;
        };
        let header = Header {
            view: ViewId(view),
            epoch: Epoch(epoch),
            snapshot,
        };
        if to.write_all(&header.to_bytes()).await.is_err() {
            return;
        }
        // Each way on its own, as `copy_bidirectional` would, so the view's last byte to the
        // client is known: what the other host draws, and the client's acknowledgements back.
        let ((mut from_reads, mut from_writes), (mut to_reads, mut to_writes)) =
            (tokio::io::split(from), tokio::io::split(to));
        let drawn = async {
            let _ = tokio::io::copy(&mut from_reads, &mut to_writes).await;
            let _ = to_writes.shutdown().await;
            drop(settling);
        };
        let acknowledged = async {
            let _ = tokio::io::copy(&mut to_reads, &mut from_writes).await;
            let _ = from_writes.shutdown().await;
        };
        tokio::join!(drawn, acknowledged);
    }
}

/// One link to the other host.
struct Upstream {
    client: Client,
    /// How many of the client's commands are in flight on this link.
    calls: watch::Sender<usize>,
    joining: Joining,
    /// The link has ended: what the other host pushed on it has all been handed on.
    ended: Arc<Notify>,
    tasks: Vec<AbortHandle>,
}

impl Drop for Upstream {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

/// Which client view each view the other host opened on one link is, and each stream it opened
/// before its attach was answered, waiting to be joined.
#[derive(Default)]
struct Joins {
    /// The other host's number for a view on this link, to the client's.
    of: HashMap<u32, u32>,
    /// By the other host's number: which wait it is, the stream, and its snapshot's length.
    parked: HashMap<u32, (u64, Stream, u32)>,
    /// How many streams of this link are accepted and not yet read for the view they are of
    /// ([`Settling`]): any view's end waits for them.
    unread: usize,
    /// By the other host's number: how many streams of that view are taken to the client's link
    /// and have not yet sent it their last byte ([`Settling`]): that view's end waits for them.
    flowing: HashMap<u32, usize>,
    /// By the other host's number: the end it told of a view before its attach was answered,
    /// told once it is (#8488), and when it was kept. One kept for [`PARKED_FOR`] is let go of,
    /// as a parked stream is: its attach was never answered on this link.
    ended_early: HashMap<u32, (ViewEnd, tokio::time::Instant)>,
    /// By the other host's number: each view of this link whose stream has been read. The other
    /// host opens a view's stream before it answers its attach and says it ended, but the link
    /// carries each stream on a queue of its own, so the relay may read the answer and the end
    /// before the stream comes: an answered view's end waits for it (D-8488-5).
    streamed: HashSet<u32>,
    /// The link accepts no more streams: an end waits for none still to come.
    streams_ended: bool,
}

/// **What joins one link's view streams to the client's link**: which client view each is
/// ([`Joins`]), and the word each time a stream of it settles ([`Settling`]).
#[derive(Clone, Default)]
struct Joining {
    joins: Arc<Mutex<Joins>>,
    settled: Arc<Notify>,
}

impl Joining {
    fn lock(&self) -> MutexGuard<'_, Joins> {
        lock(&self.joins)
    }

    /// One more stream accepted, its view not read yet, counted in `joins`, this one's, locked.
    fn settling(&self, joins: &mut Joins) -> Settling {
        joins.unread += 1;
        Settling {
            joining: self.clone(),
            of: None,
        }
    }

    /// One more stream of the view `theirs` on its way to the client, counted in `joins`.
    fn flowing(&self, joins: &mut Joins, theirs: u32) -> Settling {
        *joins.flowing.entry(theirs).or_default() += 1;
        joins.streamed.insert(theirs);
        Settling {
            joining: self.clone(),
            of: Some(theirs),
        }
    }

    /// The link accepts no more streams: no end waits for one still to come.
    fn streams_ended(&self) {
        self.lock().streams_ended = true;
        self.settled.notify_waiters();
    }

    /// **The other host's view `theirs` on this link is the client's `ours`**, its attach
    /// answered: the stream that came for it first, if one is parked, taken up again, settling
    /// from now; and the end the other host told of it before this answer was read, if it did.
    fn joined(&self, theirs: u32, ours: u32) -> (Option<Unparked>, Option<ViewEnd>) {
        let mut joins = self.lock();
        joins.of.insert(theirs, ours);
        let parked = joins.parked.remove(&theirs);
        // Settling from the moment it is no longer parked, so an end told meanwhile waits.
        let parked = parked.map(|(_, stream, snapshot)| Unparked {
            stream,
            snapshot,
            settling: self.flowing(&mut joins, theirs),
        });
        let ended_early = joins.ended_early.remove(&theirs).map(|(why, _)| why);
        (parked, ended_early)
    }

    /// **The other host's view `theirs` on this link ended for good**, as it said: the client's
    /// number for it, once its stream has come (D-8488-5), no stream accepted before the end is
    /// still unread for its view, and each stream of this view has sent the client its last byte
    /// (#8488), so its last screen is not lost and is handed on first. For [`PARKED_FOR`] at the
    /// most, after which it goes all the same: a stream that never comes or settles holds no end
    /// for ever. `None` for one whose attach is not answered yet: its end is kept until it is
    /// ([`Joining::joined`]), since the other host may say a view ended before its answer to the
    /// attach is read.
    async fn ours_once_settled(&self, theirs: u32, why: ViewEnd) -> Option<u32> {
        let by = tokio::time::Instant::now() + PARKED_FOR;
        loop {
            let notified = self.settled.notified();
            tokio::pin!(notified);
            notified.as_mut().enable();
            {
                let mut joins = self.lock();
                let now = tokio::time::Instant::now();
                let settled = joins.unread == 0
                    && !joins.flowing.contains_key(&theirs)
                    && (joins.streamed.contains(&theirs)
                        || joins.streams_ended
                        || !joins.of.contains_key(&theirs));
                if settled || now >= by {
                    let ours = joins.of.remove(&theirs);
                    if ours.is_some() {
                        joins.streamed.remove(&theirs);
                    } else {
                        joins
                            .ended_early
                            .retain(|_, (_, kept)| now.duration_since(*kept) < PARKED_FOR);
                        joins.ended_early.insert(theirs, (why, now));
                    }
                    return ours;
                }
            }
            let _ = tokio::time::timeout_at(by, notified).await;
        }
    }

    /// [`Joining::ours_once_settled`], then the client is told the view ended, on a task of its
    /// own.
    fn end_after_its_streams(&self, theirs: u32, why: ViewEnd, client: Arc<ClientLink>) {
        let joining = self.clone();
        tokio::spawn(async move {
            if let Some(ours) = joining.ours_once_settled(theirs, why).await {
                client.view_ended(ours, why).await;
            }
        });
    }
}

/// A view's stream that came before its attach's answer, taken up again as the answer is read:
/// with its snapshot's length, flowing until its last byte is on the client's link.
struct Unparked {
    stream: Stream,
    snapshot: u32,
    settling: Settling,
}

/// **A view's stream on its way to the client's link** (#8488). The other host closes a view's
/// stream before it says the view ended, but the relay reads the two apart, so an end waits
/// for the streams that may be of its view ([`Joining::ours_once_settled`]): the relay hands the
/// client no view's end before its last byte, and its stream is never let go of for a view
/// forgotten meanwhile. The client may still read the end first: its link, too, keeps no order
/// across streams (D-8488-5). Counted from its making until it is let go of: in [`Joins::unread`]
/// while which view it is of is not read yet, then in [`Joins::flowing`] for that view while it
/// is joined to the client's link. A stream parked for its attach's answer is neither.
struct Settling {
    joining: Joining,
    /// The view it is of, once read.
    of: Option<u32>,
}

impl Settling {
    /// Read: it is of the view `theirs`, counted so in `joins`, this one's, locked.
    fn is_of(&mut self, joins: &mut Joins, theirs: u32) {
        if self.of.is_none() {
            joins.unread -= 1;
            *joins.flowing.entry(theirs).or_default() += 1;
            joins.streamed.insert(theirs);
            self.of = Some(theirs);
            // One unread stream fewer: an end of another view may be waiting on that alone.
            self.joining.settled.notify_waiters();
        }
    }
}

impl Drop for Settling {
    fn drop(&mut self) {
        {
            let mut joins = self.joining.lock();
            match self.of {
                None => joins.unread -= 1,
                Some(theirs) => {
                    if let Some(flowing) = joins.flowing.get_mut(&theirs) {
                        *flowing -= 1;
                        if *flowing == 0 {
                            joins.flowing.remove(&theirs);
                        }
                    }
                }
            }
        }
        self.joining.settled.notify_waiters();
    }
}

impl Upstream {
    fn on(link: Link, client: &Arc<ClientLink>) -> Arc<Upstream> {
        Arc::new_cyclic(|upstream: &Weak<Upstream>| {
            let (to_the_other_host, views, events) = Client::new(link);
            let joining = Joining::default();
            let ended = Arc::new(Notify::new());
            // The views the other host says ended, handed to what joins the views' streams.
            let (view_ends, ends) = mpsc::unbounded_channel();
            // The link has ended once what the other host pushed is handed on, its views' ends
            // too: join_views says so once push_on has ended and it took every end (#8488), so
            // dropping this link loses none.
            let joining_views = tokio::spawn({
                let (client, joining, ended) =
                    (Arc::clone(client), joining.clone(), Arc::clone(&ended));
                async move {
                    join_views(views, ends, client, joining).await;
                    ended.notify_one();
                }
            })
            .abort_handle();
            let pushing = tokio::spawn({
                let (client, upstream) = (Arc::clone(client), upstream.clone());
                async move { push_on(events, &client, &view_ends, &upstream).await }
            })
            .abort_handle();
            Upstream {
                client: to_the_other_host,
                calls: watch::channel(0).0,
                joining,
                ended,
                tasks: vec![joining_views, pushing],
            }
        })
    }

    /// Send the client's `command` on this link, counted in flight until it is answered. A
    /// browser's, a login's values among them, goes only to a host that knows browsers relayed
    /// for a window (1.38, #2050): one before refuses it, and is sent nothing to refuse.
    async fn call(&self, command: Command) -> Result<Answer, Refusal> {
        if command.is_about_a_browser() && self.client.version() < session::KNOWS_RELAYED_BROWSERS {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "the runner this host relays to speaks session protocol {}.{}, which runs no \
                     browser for a window, so nothing was sent to it; update purlis on the \
                     runner (removing the pool and adding it again makes it afresh)",
                    self.client.version().major,
                    self.client.version().minor
                ),
                data: None,
            });
        }
        // A runner before 1.75 would leave a login's site as it is, or clear less (#5272): the
        // window's version check is of its own host, not of this runner.
        if let Some(why) = no_login_for(&command, self.client.version()) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why,
                data: None,
            });
        }
        // Likewise a fill, and the read of a field for one.
        if let Some(why) = no_fill_for(&command, self.client.version()) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why,
                data: None,
            });
        }
        let _in_flight = Counted::start(&self.calls);
        let _ = HANDED_ON.try_with(|handed_on| handed_on.store(true, Ordering::SeqCst));
        let transfer = transfer_of(&command);
        self.client.call(command).await.map_err(|why| {
            if let Some(transfer) = transfer {
                ended_under(transfer, &why);
            }
            refused(&why)
        })
    }

    /// **`programs_of`, for a window that speaks `window`.** A runner before 1.67 refuses it,
    /// which would say nothing of what runs there, so it is not asked (#4271). A window of 1.68
    /// or later is told that what runs there is not known (#4684), so it keeps what it knows of
    /// the chats there; an older one is answered none, as it always was. Only this host says
    /// that: a runner's own refusal in those words is passed on as a refusal of any other kind.
    async fn programs_of(&self, project: String, window: Version) -> Result<Answer, Refusal> {
        let runner = self.client.version();
        if runner >= session::KNOWS_PROGRAMS_RELAYED {
            // Those words are this host's alone: a runner that says them refuses, as any other
            // runner that does not say its programs does, and is marked for it (D-2050-27).
            return self
                .call(Command::ProgramsOf { project })
                .await
                .map_err(|refusal| {
                    if refusal.code == session::PROGRAMS_NOT_KNOWN {
                        Refusal {
                            code: session::NOT_ALLOWED.into(),
                            why: format!("the runner did not say its programs: {}", refusal.why),
                            data: None,
                        }
                    } else {
                        refusal
                    }
                });
        }
        if window < session::KNOWS_PROGRAMS_NOT_KNOWN {
            return Ok(Answer::Programs(Vec::new()));
        }
        Err(Refusal {
            code: session::PROGRAMS_NOT_KNOWN.into(),
            why: format!(
                "the runner this host relays to speaks session protocol {}.{}, which says \
                 nothing of what runs there over a link between hosts, so it was not asked",
                runner.major, runner.minor
            ),
            data: None,
        })
    }

    /// Once no command of the client's is in flight on this link.
    async fn drained(&self) {
        let _ = self.calls.subscribe().wait_for(|calls| *calls == 0).await;
    }

    /// The other host's view `theirs` on this link is the client's `ours`: join the stream it
    /// opened for it, if it came first.
    fn joined(&self, theirs: u32, ours: u32, client: &Arc<ClientLink>) {
        let (parked, ended_early) = self.joining.joined(theirs, ours);
        if let Some(Unparked {
            stream,
            snapshot,
            settling,
        }) = parked
        {
            let client = Arc::clone(client);
            tokio::spawn(async move { client.join(stream, ours, snapshot, settling).await });
        }
        // Said to have ended before this answer was read: told now, after its stream.
        if let Some(why) = ended_early {
            self.joining
                .end_after_its_streams(theirs, why, Arc::clone(client));
        }
    }

    /// The other host's number on this link for the client's view `ours`, let go of.
    fn let_go(&self, ours: u32) -> Option<u32> {
        let mut joins = self.joining.lock();
        let theirs = joins
            .of
            .iter()
            .find_map(|(theirs, of)| (*of == ours).then_some(*theirs))?;
        joins.of.remove(&theirs);
        joins.streamed.remove(&theirs);
        Some(theirs)
    }
}

/// What a carry-over has carried to its new link so far.
#[derive(Default)]
struct Carried {
    held: BTreeMap<String, String>,
    /// The client's subscription carried, by its number ([`Kept::subscriptions`]).
    subscribed: Option<u64>,
    /// Each view carried, by the client's number, with its program.
    views: BTreeMap<u32, String>,
}

/// Why a carry-over stopped: the new link ended.
struct LinkEnded;

/// Carry what `client`'s link stands on over to `link`, new to the other host: hold its
/// projects, name the client to take back its chats' confinements (#2511), subscribe from its
/// cursor, and attach its views again. The link before it, if
/// one is still up, carries commands while the first pass is made; then commands wait, the
/// commands still changing what the client stands on are let finish, and what they changed is
/// carried too. A project the last pass could not hold is no longer kept for the client
/// ([`not_held_on`]). `None` when the new link ends first.
async fn carry_over(
    link: Link,
    client: &Arc<ClientLink>,
    tell: &watch::Sender<Standing>,
) -> Result<Arc<Upstream>, NotCarried> {
    let upstream = Upstream::on(link, client);
    // While this host is stopped, a stop is the first thing the new link carries (#2051), and a
    // link whose runner does not take it carries nothing of the window's.
    if let Some(first) = &client.stop_first
        && !first.on(&upstream.client).await
    {
        return Err(NotCarried::StopRefused);
    }
    let mut carried = Carried::default();
    carry(&upstream, client, &mut carried)
        .await
        .map_err(|LinkEnded| NotCarried::Ended)?;
    tell.send_replace(Standing::Linking);
    let _ = client
        .changing
        .subscribe()
        .wait_for(|changing| *changing == 0)
        .await;
    let refused = carry(&upstream, client, &mut carried)
        .await
        .map_err(|LinkEnded| NotCarried::Ended)?;
    not_held_on(client, refused);
    Ok(upstream)
}

/// Why a new link carried nothing of the client's.
enum NotCarried {
    /// It ended first.
    Ended,
    /// Its runner did not take the stop it carried first while this host is stopped (#2051).
    StopRefused,
}

/// The projects the new link's last pass could not hold are no longer kept for the client: no
/// later link holds them in its name, and the other host refuses the client's next command for
/// one as a project it does not hold. The client is told of each, in the other host's words
/// (`not_held`, #2645), so it holds the project again itself: one word for each, in order, on a
/// task of its own that waits for room, so it never holds up the link.
fn not_held_on(client: &Arc<ClientLink>, refused: Refused) {
    let mut told = Vec::new();
    {
        let mut kept = client.kept();
        for (project, (path, why)) in refused {
            if kept.held.get(&project) == Some(&path) {
                kept.held.remove(&project);
                crate::say(&format!(
                    "project {project} is not held at {path} on the new link to the other host, \
                     which refused it: {why}"
                ));
                told.push(Pushed::NotHeld { project, why });
            }
        }
    }
    if told.is_empty() {
        return;
    }
    let client = Arc::clone(client);
    tokio::spawn(async move {
        for pushed in told {
            client.tell(pushed).await;
        }
    });
}

/// The holds a pass of a carry-over sent that the other host refused: by project, where the
/// client holds it, and the other host's words.
type Refused = BTreeMap<String, (String, String)>;

/// One pass of a carry-over: what the client's link stands on that is not yet carried to
/// `upstream`. A view the other host will not attach again has ended for good, and the client is
/// told so; one the client let go of since it was carried is let go of there too. A project the
/// client holds again at another path is let go of where it was carried, then held where the
/// client holds it now. A hold is carried once the other host takes it: the holds it refused
/// are answered, and the next pass sends them again.
async fn carry(
    upstream: &Arc<Upstream>,
    client: &Arc<ClientLink>,
    carried: &mut Carried,
) -> Result<Refused, LinkEnded> {
    fn closed<T>(result: &Result<T, CallError>) -> bool {
        matches!(result, Err(CallError::Closed(_)))
    }
    let (held, let_go, subscribe, attach, detach) = {
        let kept = client.kept();
        let held: Vec<(String, String)> = kept
            .held
            .iter()
            .filter(|(project, path)| carried.held.get(*project) != Some(*path))
            .map(|(project, path)| (project.clone(), path.clone()))
            .collect();
        let let_go: Vec<String> = carried
            .held
            .keys()
            .filter(|project| !kept.held.contains_key(*project))
            .cloned()
            .collect();
        let subscribe = kept
            .subscriber
            .as_ref()
            .filter(|subscriber| {
                !subscriber.is_closed() && carried.subscribed != Some(kept.subscriptions)
            })
            .map(|_| (kept.subscriptions, kept.cursor.clone()));
        let attach: Vec<(u32, String, Command)> = kept
            .views
            .iter()
            .filter(|(ours, _)| !carried.views.contains_key(ours))
            .map(|(ours, view)| (*ours, view.program.clone(), view.attach()))
            .collect();
        let detach: Vec<u32> = carried
            .views
            .keys()
            .filter(|ours| !kept.views.contains_key(ours))
            .copied()
            .collect();
        (held, let_go, subscribe, attach, detach)
    };
    for project in let_go {
        let let_go = upstream
            .client
            .call(Command::LetGoOfProject {
                project: project.clone(),
            })
            .await;
        match let_go {
            Ok(_) => {
                carried.held.remove(&project);
            }
            Err(CallError::Closed(_)) => return Err(LinkEnded),
            // Still held where it was carried: the next pass lets go of it again.
            Err(_) => {}
        }
    }
    let mut refused = BTreeMap::new();
    for (project, path) in held {
        // Held again at another path: the other host holds a project at one place for each
        // link, so the new link lets go of where it holds it first.
        if carried.held.contains_key(&project) {
            let let_go = upstream
                .client
                .call(Command::LetGoOfProject {
                    project: project.clone(),
                })
                .await;
            match let_go {
                Ok(_) => {
                    carried.held.remove(&project);
                }
                Err(CallError::Closed(_)) => return Err(LinkEnded),
                // Still held where it was carried, so it is not held at the new path.
                Err(why) => {
                    refused.insert(project, (path, words(&why)));
                    continue;
                }
            }
        }
        match upstream.client.hold_project(&project, &path).await {
            Ok(()) => {
                carried.held.insert(project, path);
            }
            Err(CallError::Closed(_)) => return Err(LinkEnded),
            Err(why) => {
                refused.insert(project, (path, words(&why)));
            }
        }
    }
    // A host that does not know the word takes nothing back.
    let taken = upstream.client.take_back(&client.window).await;
    if closed(&taken) {
        return Err(LinkEnded);
    }
    if let Some((subscription, cursor)) = subscribe {
        let subscribed = upstream.client.subscribe(cursor).await;
        if closed(&subscribed) {
            return Err(LinkEnded);
        }
        carried.subscribed = Some(subscription);
    }
    for (ours, program, attach) in attach {
        let attached = upstream.client.call(attach).await;
        if closed(&attached) {
            return Err(LinkEnded);
        }
        carried.views.insert(ours, program);
        if let Ok(Answer::Attached(attached)) = attached {
            upstream.joined(attached.view, ours, client);
        } else {
            client.view_ended(ours, ViewEnd::Closed).await;
        }
    }
    for ours in detach {
        let program = carried.views.remove(&ours);
        if let (Some(theirs), Some(program)) = (upstream.let_go(ours), program) {
            let _ = upstream
                .client
                .call(Command::DetachView {
                    program,
                    view: theirs,
                })
                .await;
        }
    }
    Ok(refused)
}

/// The other host's words for why it refused, or what else went wrong.
fn words(why: &CallError) -> String {
    why.refusal()
        .map_or_else(|| why.to_string(), |refusal| refusal.why.clone())
}

/// Joins each view's stream the other host opens on one link to a new stream on the client's
/// link, under the client's number for that view. A stream whose attach is not answered yet
/// waits for it, for [`PARKED_FOR`] at the most.
///
/// **A view the other host says ended is ended here, after its streams** (#8488): the other host
/// opened every stream of the view before it said so, but the link does not keep that order
/// across streams, so the end waits for the view's stream to come and settle
/// ([`Joining::end_after_its_streams`]); one already accepted is taken first (`biased`). Once the
/// link ends no more streams come, and the ends it said are still each taken: this returns only
/// when [`push_on`] has ended and every end it handed on is taken.
async fn join_views(
    mut views: Acceptor,
    mut ends: mpsc::UnboundedReceiver<(u32, ViewEnd)>,
    client: Arc<ClientLink>,
    joining: Joining,
) {
    let mut accepting = true;
    loop {
        tokio::select! {
            biased;
            accepted = views.accept(), if accepting => match accepted {
                Ok(from) => {
                    let settling = joining.settling(&mut joining.lock());
                    let by = tokio::time::Instant::now() + PARKED_FOR;
                    let joining = joining.clone();
                    tokio::spawn(join_one(from, by, settling, Arc::clone(&client), joining));
                }
                Err(_) => {
                    accepting = false;
                    joining.streams_ended();
                }
            },
            end = ends.recv() => match end {
                Some((theirs, why)) => {
                    joining.end_after_its_streams(theirs, why, Arc::clone(&client));
                }
                // The link has ended, though its acceptor may not have said so yet: no stream
                // comes from it any more, so no end waits for one.
                None => {
                    joining.streams_ended();
                    return;
                }
            },
        }
    }
}

/// Joins `from`, one stream the other host opened, settling until it is parked or has sent the
/// client its last byte.
///
/// **A stream says what it is by `by`, [`PARKED_FOR`] after it was accepted, or is let go of**
/// (#8539): its kind and header are read by then, so one that never says them holds no end of
/// the link's views past that, and is not kept for ever. `by` is taken at accept, not here, so a
/// join that starts late does not keep a silent stream longer (#8654).
async fn join_one(
    mut from: Stream,
    by: tokio::time::Instant,
    mut settling: Settling,
    client: Arc<ClientLink>,
    joining: Joining,
) {
    let Some(kind) = read_by(by, from.read_u8()).await else {
        return;
    };
    // A code stream (1.34, #2046) is joined as it comes, under its own header: the
    // transfer it names is the client's own number, which the command carried.
    if kind == code::CODE {
        drop(settling);
        if let Some(header) = read_by(by, code::Header::read_after_kind(&mut from)).await {
            client.join_code(from, header).await;
        }
        return;
    }
    // A forge stream (1.106, #8734) is joined as it comes, under its own header, to the
    // window's link alone: the run it names is the window's to serve or refuse.
    if kind == forge::FORGE {
        drop(settling);
        if let Some(header) = read_by(by, forge::Header::read_after_kind(&mut from)).await {
            client.join_forge(from, &header).await;
        }
        return;
    }
    if kind != purlis_session_protocol::view::VIEW {
        return;
    }
    let Some(header) = read_by(by, Header::read_after_kind(&mut from)).await else {
        return;
    };
    let theirs = header.view.0;
    // Its attach is answered already, or it waits for that, for so long.
    let parked = {
        let mut joined = joining.lock();
        settling.is_of(&mut joined, theirs);
        match joined.of.get(&theirs).copied() {
            Some(ours) => Ok((ours, from)),
            None => {
                let wait = client.parked.fetch_add(1, Ordering::Relaxed);
                joined.parked.insert(theirs, (wait, from, header.snapshot));
                Err(wait)
            }
        }
    };
    let (ours, from) = match parked {
        Ok(joining) => joining,
        Err(wait) => {
            // Parked: settled, and taken up again, flowing, if its attach is answered.
            drop(settling);
            tokio::time::sleep(PARKED_FOR).await;
            let mut joins = joining.lock();
            if joins
                .parked
                .get(&theirs)
                .is_some_and(|(parked, _, _)| *parked == wait)
            {
                joins.parked.remove(&theirs);
                joins.streamed.remove(&theirs);
            }
            return;
        }
    };
    client.join(from, ours, header.snapshot, settling).await;
}

/// What `read` reads by `by`, or nothing when it fails or `by` passes first.
async fn read_by<T, E>(
    by: tokio::time::Instant,
    read: impl std::future::Future<Output = Result<T, E>>,
) -> Option<T> {
    tokio::time::timeout_at(by, read).await.ok()?.ok()
}

/// Hands what the other host pushes on one link to the client's subscription, while it has one:
/// what only the window hears reaches it only where the client's link is the window's; an
/// event it was handed already, over this link or one before, is not handed again; a view that
/// ended is named by the client's number for it; and where the relay fell behind the other host
/// it subscribes again there from the client's cursor, so no event is missed in silence.
async fn push_on(
    mut events: Events,
    client: &ClientLink,
    view_ends: &mpsc::UnboundedSender<(u32, ViewEnd)>,
    upstream: &Weak<Upstream>,
) {
    while let Some(told) = events.recv().await {
        let pushed = match told {
            Told::Pushed(pushed) => pushed,
            Told::FellBehind { .. } => {
                let cursor = {
                    let kept = client.kept();
                    kept.subscriber.as_ref().map(|_| kept.cursor.clone())
                };
                if let (Some(cursor), Some(upstream)) = (cursor, upstream.upgrade()) {
                    let _ = upstream.client.subscribe(cursor).await;
                }
                continue;
            }
        };
        if client.scope != Scope::LocalUi && heard_by_the_window_alone(&pushed) {
            continue;
        }
        // The other host's own event log is the window's alone (1.41, #3393).
        if client.scope != Scope::LocalUi
            && matches!(pushed, Pushed::Event(_) | Pushed::Missed { .. })
        {
            continue;
        }
        match pushed {
            Pushed::Event(event) => client.hand_event(event).await,
            // Ended after the view's streams, by what joins them (#8488).
            Pushed::ViewEnded { view, why } => {
                let _ = view_ends.send((view, why));
            }
            // Whether the link to the other host is up, and which projects it holds for the
            // client, is this host's to say, never the other host's (#2496, #2645).
            Pushed::LinkDown { .. } | Pushed::LinkBack {} | Pushed::NotHeld { .. } => {}
            // No host pushes these to a link between hosts (`Power::RunGrade`, `Power::AskGrade`).
            Pushed::GradeAsked { .. } | Pushed::StopGrade { .. } | Pushed::GradeStep { .. } => {}
            // Nor these: asks are held by the window's own host, and one that says otherwise is
            // never believed, so no runner has the window answer an ask (1.115).
            Pushed::Asks(_)
            | Pushed::AskChanged(_)
            | Pushed::CarryAnswer(_)
            | Pushed::DeliverMessage(_)
            | Pushed::ReadForAPhone(_)
            | Pushed::WatchForAPhone(_)
            | Pushed::UnwatchForAPhone { .. }
            | Pushed::FollowForAPhone(_)
            | Pushed::UnfollowForAPhone { .. }
            | Pushed::MarkForAPhone(_)
            | Pushed::StartForAPhone(_)
            | Pushed::PhonesChanged {}
            | Pushed::AtAPhone { .. } => {}
            pushed => client.tell(pushed).await,
        }
    }
}

/// Whether `command` is one only the window sends: what the relay sends on for a `local-ui`
/// client alone.
fn the_windows_alone(command: &Command) -> bool {
    match command {
        Command::StartProgram(start) => {
            start.launch.is_some()
                || start.without_sandbox
                || start.confinement.is_some()
                || !start.alone.is_empty()
                || start.kind == session::ProgramKind::Browser
        }
        Command::AttachView { kind, .. } => *kind == session::ViewKind::Browser,
        command => the_windows_power(command.power()),
    }
}

/// `command`, without the chat and run ids and the number a start names unless its client is the
/// window (#2446, #10618): the other host keeps those its peer sends on, as its window's (ADR
/// 0066), so a start from any other client is sent on to be given the other host's own, as this
/// host gives such a start ids of its own.
fn ids_for_the_window_alone(command: Command, scope: Scope) -> Command {
    match command {
        Command::StartProgram(start) if scope != Scope::LocalUi => {
            Command::StartProgram(Box::new(StartProgram {
                program: None,
                run: None,
                number: None,
                ..*start
            }))
        }
        command => command,
    }
}

/// Whether `power` is one only the window holds of those the relay meets in a command or a
/// push: holding a project, replying to its hook lines, saving it, confining a chat, moving
/// code (1.34, #2046), a browser, its acts, its driving and its login (1.38, #2050), asking which of
/// its programs run (#4271), and its board and home, which moved (1.136, #2226).
fn the_windows_power(power: Power) -> bool {
    matches!(
        power,
        Power::Hold
            | Power::Heard
            | Power::Save
            | Power::Confine
            | Power::Code
            | Power::Browser
            | Power::LogIn
            | Power::EventLog
            | Power::Rearm
            | Power::ProgramsOf
            | Power::Board
    )
}

/// Whether `pushed` is one only the window hears: a held project's hook lines, how saving it
/// goes, and what a chat's sandbox did. The other host pushes them to the relay's link for
/// every client, as it pushes them to a link that may hear them; only a `local-ui` client is
/// handed them.
fn heard_by_the_window_alone(pushed: &Pushed) -> bool {
    pushed.heard_with().is_some_and(the_windows_power)
}

tokio::task_local! {
    /// Set as the command the task relays is handed to a link to the other host (#3833): from
    /// then on it may reach that host and run there, whatever the link does after.
    static HANDED_ON: Arc<std::sync::atomic::AtomicBool>;
}

/// **Runs `relayed`, a relay's call, telling `handed_on` whether its command was handed to a
/// link to the other host** (#3833): what a start given up on is refused with turns on that, not
/// on how the link stands when it is given up on.
pub(crate) async fn noting_whether_handed_on<T>(
    handed_on: Arc<std::sync::atomic::AtomicBool>,
    relayed: impl std::future::Future<Output = T>,
) -> T {
    HANDED_ON.scope(handed_on, relayed).await
}

/// The code transfer `command` is, by the number its window gave it: none for a command that
/// moves no code.
fn transfer_of(command: &Command) -> Option<u64> {
    match command {
        Command::TakeCode { transfer, .. }
        | Command::GiveCode { transfer, .. }
        | Command::TakeConversation { transfer, .. }
        | Command::GiveConversation { transfer, .. } => Some(*transfer),
        _ => None,
    }
}

/// **The link to the other host ended under code transfer `transfer`** (#9338, D9.1), or it was
/// answered with no answer to it: said in this host's log at `warn`, which the desktop's host
/// keeps, with which of the two it was. The other host's own refusal is its to log.
fn ended_under(transfer: u64, why: &CallError) {
    // Fixed words only: a closed link's text is the transport's, and an unexpected answer's is
    // what the other end sent, either of which may name anything.
    let cause = match why {
        CallError::Refused(_) => return,
        CallError::Closed(_) => "closed",
        CallError::Unexpected(_) => "unexpected answer",
    };
    tracing::warn!(
        target: crate::code::CODE_TRANSFER_LOG,
        transfer,
        cause,
        "purlis: the link to the runner ended under a code transfer"
    );
}

/// **What the relay says of a command it sent on**: the other host's own refusal as it said it;
/// else [`session::NOT_ANSWERED`] (#3833), since the command was handed to the link and may have
/// reached the other host and run there, so a start refused so is never read as one that did not
/// begin.
fn refused(why: &CallError) -> Refusal {
    why.refusal().cloned().unwrap_or_else(|| Refusal {
        code: session::NOT_ANSWERED.into(),
        why: format!("the host this one relays to did not answer: {why}"),
        data: None,
    })
}

impl session::Host for Relay {
    /// Said in this host's log where it came late (#6437).
    fn answered(&self, word: &'static str, waited: std::time::Duration, ran: std::time::Duration) {
        crate::lateness::say_if_late(word, waited, ran);
    }

    async fn call(&self, command: Command, peer: &Peer) -> Result<Answer, Refusal> {
        // A kept login stays on the device it was made on (#2021, #2050): a browser on another
        // host is never opened from one, and keeps none.
        if command.uses_kept_login() {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "a kept login stays on the device it was made on: a browser on another host \
                      is not opened from one, and keeps none"
                    .into(),
                data: None,
            });
        }
        // A window's link is relayed to a runner by its own host alone (#2679): a relaying host
        // never asks the host it relays to to relay again.
        if let Command::RelayTo { .. } = command {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "this link is relayed to a runner already, and is relayed to no other".into(),
                data: None,
            });
        }
        // A runner is unpaired by the desktop that removes it, on a link of its own (#2525):
        // never sent on for a client.
        if command == Command::Unpair {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "a runner is unpaired as purlis removes it, never through a relaying host"
                    .into(),
                data: None,
            });
        }
        // A runner keeps a profile for the desktop it is paired with, on that desktop's own link
        // to it (#2049): never sent on for a client.
        if let Command::KeepProfile(_)
        | Command::ForgetProfile { .. }
        | Command::StageProfileSettings(_)
        | Command::SettingsHeld { .. }
        | Command::KeptProfiles = command
        {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "a runner keeps a profile for its desktop on that desktop's own link, never \
                      through a relaying host"
                    .into(),
                data: None,
            });
        }
        // A sign-in's redirect is that desktop's too (#4044), and so is a sign-in run over the
        // link (1.79): never sent on for a client.
        if let Command::SignInRedirect { .. }
        | Command::StartSignIn(_)
        | Command::SignInNext { .. }
        | Command::SignInInput { .. }
        | Command::EndSignIn { .. } = command
        {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "a sign-in goes to a runner on its desktop's own link, never through a \
                      relaying host"
                    .into(),
                data: None,
            });
        }
        // While this host is stopped nothing starts on the runner either (#2051): its stop is
        // carried first, and a start sent meanwhile is refused here, whatever the runner holds.
        if matches!(command, Command::StartProgram(_) | Command::Start(_))
            && self
                .stop_first
                .as_ref()
                .is_some_and(|first| (first.stopped)())
        {
            return Err(Refusal {
                code: session::STOPPED.into(),
                why: "every chat is stopped by the kill switch; nothing starts on a runner until \
                      it is re-armed in purlis's window"
                    .into(),
                data: None,
            });
        }
        // A grade a terminal asks for runs in the window on this machine, and a terminal's skill
        // change is audited in this machine's log (1.82): no link carries either.
        if matches!(
            command.power(),
            Power::AskGrade | Power::RunGrade | Power::AuditSkillChange
        ) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "`{}` is between a terminal and the window on one host, and is relayed to no \
                     other",
                    command.word()
                ),
                data: None,
            });
        }
        // A runner chat's asks are held here, where the window gave them (1.115, #9756): the
        // runner's host holds none, and is told of none.
        if matches!(command.power(), Power::HoldAsks | Power::FollowAsks) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "`{}` is for the host on the window's own machine, which holds a runner \
                     chat's asks too, and is relayed to no other",
                    command.word()
                ),
                data: None,
            });
        }
        // A runner is no project's home (1.131, #10618): its projects are its desktop's.
        if command.power() == Power::Home {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "`{}` is for the host on the person's own machine, and is relayed to no other",
                    command.word()
                ),
                data: None,
            });
        }
        // The phones are this machine's own (1.116, ADR 0136 §5): a runner has none.
        if matches!(command.power(), Power::Phones | Power::LetPhonesIn) {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "`{}` is for the host on the person's own machine, and is relayed to no other",
                    command.word()
                ),
                data: None,
            });
        }
        if the_windows_alone(&command) && peer.scope() != Scope::LocalUi {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: format!(
                    "`{}` is relayed to another host for purlis's window only, and this link is \
                     `{}`",
                    command.word(),
                    peer.scope()
                ),
                data: None,
            });
        }
        if let Command::NameWindow { name } = &command {
            return self.name(name, peer);
        }
        // Try now (#7134): answered at once; whether it links is said as ever.
        if command == Command::LinkNow {
            self.relayed(peer)?.link_now();
            return Ok(Answer::Done);
        }
        if let Command::TakeBack { .. } = command {
            return Err(Refusal {
                code: session::NOT_ALLOWED.into(),
                why: "`take_back` is the relaying host's own word, and no client sends it".into(),
                data: None,
            });
        }
        let command = ids_for_the_window_alone(command, peer.scope());
        let relayed = self.relayed(peer)?;
        let client = &relayed.client;
        match command {
            Command::AttachView {
                program,
                kind,
                role,
                rate,
                history,
            } => {
                let (upstream, _changing) = relayed.up_changing(peer).await?;
                let view = KeptView {
                    program,
                    kind,
                    role,
                    rate,
                    history,
                    epoch: 0,
                };
                let answer = upstream.call(view.attach()).await?;
                let Answer::Attached(attached) = answer else {
                    return Ok(answer);
                };
                let ours = {
                    let mut kept = client.kept();
                    kept.last_view = kept.last_view.checked_add(1).ok_or_else(|| Refusal {
                        code: session::NOT_STARTED.into(),
                        why: "this link has attached 4 billion views".into(),
                        data: None,
                    })?;
                    let ours = kept.last_view;
                    kept.views.insert(ours, view);
                    ours
                };
                upstream.joined(attached.view, ours, client);
                Ok(Answer::Attached(Attached {
                    view: ours,
                    ..attached
                }))
            }
            Command::DetachView { program, view } => {
                // Let go of here first, so no link after this attaches it again. With no link
                // up the view is gone already: it went with the link, and comes on no other.
                client.kept().views.remove(&view);
                let upstream = match relayed.up(peer).await {
                    Ok(upstream) => upstream,
                    Err(_) if !peer.has_ended() => return Ok(Answer::Done),
                    Err(refusal) => return Err(refusal),
                };
                match upstream.let_go(view) {
                    Some(theirs) => {
                        upstream
                            .call(Command::DetachView {
                                program,
                                view: theirs,
                            })
                            .await
                    }
                    None => Ok(Answer::Done),
                }
            }
            Command::HoldProject {
                project,
                project_path,
            } => {
                let (upstream, _changing) = relayed.up_changing(peer).await?;
                let answer = upstream
                    .call(Command::HoldProject {
                        project: project.clone(),
                        project_path: project_path.clone(),
                    })
                    .await?;
                client.kept().held.insert(project, project_path);
                Ok(answer)
            }
            Command::LetGoOfProject { project } => {
                let (upstream, _changing) = relayed.up_changing(peer).await?;
                let answer = upstream
                    .call(Command::LetGoOfProject {
                        project: project.clone(),
                    })
                    .await?;
                client.kept().held.remove(&project);
                Ok(answer)
            }
            Command::ProgramsOf { project } => {
                let answer = relayed
                    .up(peer)
                    .await?
                    .programs_of(project, peer.version())
                    .await?;
                // Each with the note the window kept of it here, and only that (#3380): notes
                // come only from the relay the window wrote them to. One whose program the other
                // host says has ended goes: nothing takes that program back.
                let Answer::Programs(mut programs) = answer else {
                    return Ok(answer);
                };
                let mut notes = lock(&self.notes);
                for program in &mut programs {
                    let of = self.note_of(&client.window, &program.program);
                    program.note = notes.of(&of);
                    if program.exit.is_some() {
                        notes.forget(&of);
                    }
                }
                Ok(Answer::Programs(programs))
            }
            Command::NoteProgram { program, note } => {
                // Kept here, for the window alone, and never sent on (#3380).
                if peer.scope() != Scope::LocalUi {
                    return Err(Refusal {
                        code: session::NOT_ALLOWED.into(),
                        why: format!(
                            "a program's note is kept for purlis's window only, and this link is \
                             `{}`",
                            peer.scope()
                        ),
                        data: None,
                    });
                }
                if !note.fits() {
                    return Err(Refusal {
                        code: session::TOO_LARGE.into(),
                        why: format!(
                            "a program's note is at most {} bytes, and this one is {}",
                            session::ProgramNote::MOST,
                            note.bytes()
                        ),
                        data: None,
                    });
                }
                lock(&self.notes).keep(self.note_of(&client.window, &program), note);
                Ok(Answer::Done)
            }
            command @ (Command::Close { .. } | Command::Stop { .. }) => {
                let program = match &command {
                    Command::Close { program } | Command::Stop { chat: program } => program.clone(),
                    _ => unreachable!("matched above"),
                };
                let answer = relayed.up(peer).await?.call(command).await;
                // Nothing takes a closed or stopped program back: its note goes, and one the
                // other host no longer has goes too.
                if answer.is_ok()
                    || answer
                        .as_ref()
                        .is_err_and(|refusal| refusal.code == session::NO_SUCH_CHAT)
                {
                    lock(&self.notes).forget(&self.note_of(&client.window, &program));
                }
                answer
            }
            command => relayed.up(peer).await?.call(command).await,
        }
    }

    async fn link_ended(&self, peer: &Peer) {
        lock(&self.links).remove(&peer.link());
        lock(&self.named).remove(&peer.link());
        lock(&self.claimed).remove(&peer.link());
    }

    async fn subscribe(
        &self,
        since: Since,
        peer: &Peer,
    ) -> Result<mpsc::Receiver<Pushed>, Refusal> {
        let relayed = self.relayed(peer)?;
        let (upstream, _changing) = relayed.up_changing(peer).await?;
        let (told, pushed) = mpsc::channel(MOST_PUSHED_QUEUED);
        {
            let mut kept = relayed.client.kept();
            kept.subscriber = Some(told);
            kept.subscriptions += 1;
            kept.cursor = since.clone();
        }
        match upstream.call(Command::Subscribe { since }).await? {
            Answer::Subscribed => Ok(pushed),
            other => Err(Refusal {
                code: session::NOT_STARTED.into(),
                why: format!("the host this one relays to answered a subscribe with {other:?}"),
                data: None,
            }),
        }
    }
}

/// Why a login isn't sent on to a runner of `version`: it starts no login clean (#5272), or it
/// would drop where the chat named the login's start and open its page (#6291).
fn no_login_for(
    command: &Command,
    version: purlis_session_protocol::version::Version,
) -> Option<String> {
    let Command::LogIn { login, .. } = command else {
        return None;
    };
    if login.start.is_some() && version < session::KNOWS_LOGIN_START {
        return Some(format!(
            "the runner this host relays to speaks session protocol {}.{}, which can't start a \
             login where you named it, so nothing was filled. Update purlis on the runner, or call \
             browser_login without `start`",
            version.major, version.minor
        ));
    }
    (version < session::KNOWS_CLEAN_LOGINS).then(|| {
        format!(
            "the runner this host relays to speaks session protocol {}.{}, which doesn't start a \
             login clean on its site, so nothing was filled. Update purlis on the runner, then \
             call browser_login again",
            version.major, version.minor
        )
    })
}

/// Why a fill, or the read of a field for one, isn't sent on to a runner of `version`
/// ([`session::KNOWS_FILLS_KEPT_OUT`]).
fn no_fill_for(
    command: &Command,
    version: purlis_session_protocol::version::Version,
) -> Option<String> {
    let a_fill = matches!(
        command,
        Command::FillSecret { .. }
            | Command::Browse {
                act: purlis_session_protocol::browsing::Act::DescribeField { .. },
                ..
            }
    );
    (a_fill && version < session::KNOWS_FILLS_KEPT_OUT).then(|| {
        format!(
            "the runner this host relays to speaks session protocol {}.{}, which is too old to \
             fill a secret, so nothing was filled. Update purlis on the runner, then call \
             browser_fill_secret again",
            version.major, version.minor
        )
    })
}

#[cfg(test)]
mod tests;
