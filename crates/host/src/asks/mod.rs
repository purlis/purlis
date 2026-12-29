// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The asks a host holds, and the answers it takes** (#9756, ADR 0135 as it applies to asks).
//!
//! The window gives its host each project's permission asks as it shows them, a runner chat's the
//! same way as a local one's; and a project's home gives those it raised itself (#10619), with or
//! without a window. [`Book`] holds them: it writes each one's digest, gives every
//! change a revision, and tells each link that follows. An answer is checked against it
//! ([`Book::accept`]), kept by its id before anything is done ([`answers::Answers`]), and carried
//! out by whoever gave the ask: its window, or its home. What calls it, under the host's one lock, is
//! [`crate::hosting::Hosting`].

pub(crate) mod answers;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use purlis_session_protocol::asks::{
    AnswerOnce, AnswerToCarry, AskChange, AskCursor, AskDigest, AskMoved, AskOutcome, AskShown,
    AsksSnapshot, HeldAsk, MOST_BYTES_HELD, MOST_BYTES_OF_A_PROJECT, MOST_HELD_OF_A_PROJECT,
};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::grants::Power;
use purlis_session_protocol::session::Pushed;
use sha2::Digest as _;
use tokio::sync::{oneshot, watch};

/// How long the window has to carry an accepted answer out. Past it, what came of it is not
/// known.
pub(crate) const CARRIED_WITHIN: Duration = Duration::from_secs(30);

/// How often a link that follows is sent the host's time where nothing changed.
pub(crate) const QUIET_FOR: Duration = Duration::from_secs(60);

/// How old an answer may be: 24 hours.
const OLDEST_ANSWER_SECS: u64 = 24 * 60 * 60;

/// How old an answer that allows may be: 5 minutes.
const OLDEST_ALLOW_SECS: u64 = 5 * 60;

/// The most changes kept for a link that comes back, and the most bytes of them.
const MOST_CHANGES: usize = 512;
const MOST_CHANGE_BYTES: usize = 1024 * 1024;

/// The most asks answered here that are remembered by who answered.
const MOST_ANSWERED: usize = 1024;

/// The most characters kept, and sent on, of the words a window says of an answer.
pub(crate) const MOST_WORDS: usize = 200;

/// **The host's time, which never steps back**: the wall clock's, or, where that stepped back,
/// the time given last and what a steady clock counted since. So how old an answer is only ever
/// grows, and every time a client is sent is no later than the next one. A steady clock alone
/// stands still while the machine sleeps, which the wall clock does not.
pub(crate) struct Clock {
    given: Duration,
    at: Instant,
}

impl Clock {
    /// One that starts no earlier than `newest`, the newest time an earlier host kept, where
    /// that is within a day: one further ahead is a wall clock that was wrong then.
    pub(crate) fn starting(wall: Duration, newest: Option<u64>, at: Instant) -> Self {
        let newest = newest
            .filter(|newest| newest.saturating_sub(wall.as_secs()) <= OLDEST_ANSWER_SECS)
            .map_or(Duration::ZERO, Duration::from_secs);
        Self {
            given: wall.max(newest),
            at,
        }
    }

    /// The time, in seconds since 1970, where the wall clock says `wall` and the steady one `at`.
    pub(crate) fn reads(&mut self, wall: Duration, at: Instant) -> u64 {
        let counted = self.given + at.saturating_duration_since(self.at);
        self.given = wall.max(counted);
        self.at = at;
        self.given.as_secs()
    }

    pub(crate) fn now(&mut self) -> u64 {
        self.reads(wall(), Instant::now())
    }

    /// The time in milliseconds since 1970.
    pub(crate) fn now_ms(&mut self) -> u64 {
        self.now();
        u64::try_from(self.given.as_millis()).unwrap_or(u64::MAX)
    }

    /// Moves it on by `secs`, as though that long had gone by: for a test of what lapses.
    #[cfg(test)]
    pub(crate) fn moves_on(&mut self, secs: u64) {
        self.given += Duration::from_secs(secs);
    }
}

/// The wall clock's time since 1970.
pub(crate) fn wall() -> Duration {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
}

/// What a link that follows is sent the host's time by: it ends with the follow.
pub(crate) struct Timer(pub(crate) tokio::task::AbortHandle);

impl Drop for Timer {
    fn drop(&mut self) {
        self.0.abort();
    }
}

/// **`outcome`, as a window said an answer ended, as it is kept and sent on**: its words cut to
/// [`MOST_WORDS`], and no ask of the window's making in it, since what an ask shows now is read
/// from the book ([`Book::as_it_is_now`]). The window writes its words out inertly, as it does
/// every word of the asks it gives.
pub(crate) fn said_by_the_window(outcome: AskOutcome) -> AskOutcome {
    let cut = |said: String| -> String { said.chars().take(MOST_WORDS).collect() };
    match outcome {
        AskOutcome::Refused { why } => AskOutcome::Refused { why: cut(why) },
        AskOutcome::AnsweredElsewhere { by } => AskOutcome::AnsweredElsewhere { by: cut(by) },
        AskOutcome::Changed { .. } => AskOutcome::Changed { ask: None },
        AskOutcome::Unknown {} => AskOutcome::NotKnown {},
        outcome @ (AskOutcome::Done {}
        | AskOutcome::KeptForTheRetry {}
        | AskOutcome::Gone {}
        | AskOutcome::TooOld {}
        | AskOutcome::NotKnown {}) => outcome,
    }
}

/// An ask, by its project and its key.
type Key = (String, String);

/// **Who gave an ask, and carries its answer out.** A list takes the place of its own giver's
/// alone.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Giver {
    /// The window on this link: it goes as the link does.
    Window(u64),
    /// The project's home itself, in the folder it holds it at (#10619): it stays while the host
    /// holds the project, whichever window comes or goes.
    Home(PathBuf),
}

struct Held {
    by: Giver,
    ask: HeldAsk,
    /// How long it is, as JSON.
    bytes: usize,
    answering: Option<Answering>,
}

/// The first answer to an ask, while the window carries it out.
struct Answering {
    by: String,
    /// The digest of the ask it was taken on, whatever the ask shows since.
    digest: String,
    /// Whether the window's list left the ask out since: it goes as the answer ends.
    left_out: bool,
}

/// A link that follows.
struct Follower {
    link: u64,
    /// Which follow this is, so what an earlier one of the link's started ends with it.
    number: u64,
    scope: Scope,
    /// Whether a push to it found no room: it is sent a snapshot next, never a gap.
    behind: bool,
    /// What sends it the host's time: one for each link, which a follow after it replaces.
    timer: Option<Timer>,
}

/// An answer being carried out, by its question.
struct Carrying {
    link: u64,
    ended: oneshot::Sender<AskOutcome>,
}

/// An answer's id, while this host is at work on it.
struct Claim {
    words: String,
    outcome: watch::Receiver<Option<AskOutcome>>,
}

/// What claiming an answer's id found.
pub(crate) enum Claimed {
    /// It is this call's to work on, which says here what came of it.
    Mine(watch::Sender<Option<AskOutcome>>),
    /// The same answer is worked on already: it ends as that does.
    Already(watch::Receiver<Option<AskOutcome>>),
    /// The id is another answer's.
    ForOthers,
}

/// Tells a link something: whether it had room.
pub(crate) type Tell<'a> = &'a mut dyn FnMut(u64, Pushed) -> bool;

/// The asks held, under the host's one lock.
pub(crate) struct Book {
    /// Told of each change to what is held: what wakes the links of the paired phones.
    woken: watch::Sender<()>,
    epoch: String,
    revision: u64,
    held: BTreeMap<Key, Held>,
    changes: VecDeque<(AskChange, usize)>,
    change_bytes: usize,
    followers: Vec<Follower>,
    answered: HashMap<Key, String>,
    answered_in_order: VecDeque<Key>,
    claims: HashMap<String, Claim>,
    carrying: HashMap<u64, Carrying>,
    asked: u64,
    followed: u64,
}

impl Default for Book {
    fn default() -> Self {
        Self {
            woken: watch::Sender::new(()),
            epoch: ulid::Ulid::generate().to_string(),
            revision: 0,
            held: BTreeMap::new(),
            changes: VecDeque::new(),
            change_bytes: 0,
            followers: Vec::new(),
            answered: HashMap::new(),
            answered_in_order: VecDeque::new(),
            claims: HashMap::new(),
            carrying: HashMap::new(),
            asked: 0,
            followed: 0,
        }
    }
}

/// **Who answers an ask**: the scope, and, for a paired phone, which one and what it proved.
#[derive(Debug, Clone)]
pub(crate) struct By {
    pub(crate) scope: Scope,
    /// The phone's device id, as the keys its link proved name it.
    pub(crate) phone: Option<String>,
    /// The phone's key that signed this very answer, which needs its unlock: none where none did.
    pub(crate) signed_by: Option<String>,
    /// Whether it came sooner after the ask was sent to that phone than a person reads one.
    pub(crate) too_soon: bool,
}

impl By {
    /// A client that a scope alone names.
    pub(crate) fn scope(scope: Scope) -> Self {
        Self {
            scope,
            phone: None,
            signed_by: None,
            too_soon: false,
        }
    }

    /// Whether the person unlocked their phone for this.
    pub(crate) fn unlocked(&self) -> bool {
        self.signed_by.is_some()
    }

    /// What it is named by in a kept outcome, and to whoever is told who answered: its scope's
    /// word, and, for a phone, its device id behind it.
    pub(crate) fn word(&self) -> String {
        match &self.phone {
            Some(device) => format!("{}:{device}", self.scope.word()),
            None => self.scope.word().to_owned(),
        }
    }
}

/// How old an action is that was made when its client had last heard the host at `seen_at`, or
/// what it comes to where that is a day ago or a time the host has not reached.
pub(crate) fn age_of(seen_at: u64, now: u64) -> Result<u64, AskOutcome> {
    let age = now
        .checked_sub(seen_at)
        .ok_or_else(|| AskOutcome::Refused {
            why: "this answer names a time the session host has not reached".to_owned(),
        })?;
    if age > OLDEST_ANSWER_SECS {
        return Err(AskOutcome::TooOld {});
    }
    Ok(age)
}

/// Whether `answer` is a choice of `shown` that lets nothing run.
fn denies(shown: &AskShown, answer: &str) -> bool {
    shown
        .choices
        .iter()
        .any(|choice| choice.id == answer && !choice.allows)
}

impl Book {
    /// What is told of each change to what is held.
    pub(crate) fn woken(&self) -> watch::Receiver<()> {
        self.woken.subscribe()
    }

    /// Has each phone's link that follows look at once at what moved, where it was no ask.
    pub(crate) fn wakes(&self) {
        self.woken.send_replace(());
    }

    /// Every ask held, as a client of `scope` is shown it, and whether some answer to it is the
    /// window's alone.
    pub(crate) fn shown_to(&self, scope: Scope) -> Vec<(HeldAsk, bool)> {
        self.held
            .values()
            .map(|held| {
                let shown = ask_for_scope(held.ask.clone(), scope);
                let left_out = shown.shown.choices.len() < held.ask.shown.choices.len();
                (shown, left_out)
            })
            .collect()
    }

    /// **Whether chat `chat` of `project` waits on an ask held here now** (#9764): one whose wait
    /// has not timed out.
    pub(crate) fn waits_on(&self, project: &str, chat: u32) -> bool {
        self.held.values().any(|held| {
            held.ask.project == project
                && held.ask.shown.chat == chat
                && held.ask.shown.timed_out.is_none()
        })
    }

    /// Who answered `project`'s ask `ask`, where somebody did.
    pub(crate) fn answered_by(&self, project: &str, ask: &str) -> Option<String> {
        self.answered
            .get(&(project.to_owned(), ask.to_owned()))
            .cloned()
    }

    /// **Holds `asks`, every one open in `project`, as `link`'s window shows them**, in place of
    /// those it gave before: each with its digest. Refused, with nothing changed, past what a
    /// host holds. One answered here already is not held again, whatever list it is on: the
    /// window may have written that list before it heard of the answer.
    pub(crate) fn hold(
        &mut self,
        link: u64,
        project: &str,
        asks: Vec<AskShown>,
        now: u64,
        tell: Tell<'_>,
    ) -> Result<Vec<AskDigest>, String> {
        self.hold_of(Giver::Window(link), project, asks, now, tell)
    }

    /// **Holds `asks`, every one the home of `project` at `path` holds itself** (#10619), in place
    /// of those it gave before, as [`Book::hold`] does a window's. Past what a host holds, the
    /// rest are held all the same: those that timed out are left out first, the oldest first, and
    /// then the newest that wait.
    pub(crate) fn hold_in_the_home(
        &mut self,
        path: &Path,
        project: &str,
        asks: Vec<AskShown>,
        now: u64,
        tell: Tell<'_>,
    ) -> Result<(), String> {
        let home = Giver::Home(path.to_owned());
        let asks = self.that_fit(&home, project, asks);
        self.hold_of(home, project, asks, now, tell).map(drop)
    }

    /// `asks`, without those that `giver`'s list has no room for.
    fn that_fit(&self, giver: &Giver, project: &str, mut asks: Vec<AskShown>) -> Vec<AskShown> {
        let elsewhere: usize = self
            .held
            .iter()
            .filter(|(key, held)| !(key.0 == project && held.by == *giver))
            .map(|(_, held)| held.bytes)
            .sum();
        let room = MOST_BYTES_OF_A_PROJECT.min(MOST_BYTES_HELD.saturating_sub(elsewhere));
        // The first to stay first. An ask's id sorts by when it was raised.
        asks.sort_by(|one, other| match (one.timed_out, other.timed_out) {
            (None, None) => one.ask.cmp(&other.ask),
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(at), Some(than)) => than.cmp(&at).then_with(|| other.ask.cmp(&one.ask)),
        });
        asks.truncate(MOST_HELD_OF_A_PROJECT);
        let mut bytes = 0;
        asks.retain(|shown| {
            let its = size_of(&held_as(project, shown.clone()));
            let fits = bytes + its <= room;
            bytes += if fits { its } else { 0 };
            fits
        });
        asks
    }

    /// Whether `key` is an ask a home holds, which no other giver's list takes over.
    fn is_another_homes(&self, key: &Key, giver: &Giver) -> bool {
        self.held
            .get(key)
            .is_some_and(|held| matches!(held.by, Giver::Home(_)) && held.by != *giver)
    }

    fn hold_of(
        &mut self,
        giver: Giver,
        project: &str,
        asks: Vec<AskShown>,
        now: u64,
        tell: Tell<'_>,
    ) -> Result<Vec<AskDigest>, String> {
        if asks.len() > MOST_HELD_OF_A_PROJECT {
            return Err(format!(
                "a host holds at most {MOST_HELD_OF_A_PROJECT} asks of a project, and these are {}",
                asks.len()
            ));
        }
        let mut given: Vec<(Key, HeldAsk, usize)> = Vec::with_capacity(asks.len());
        let mut keys = HashSet::new();
        for shown in asks {
            let key = (project.to_owned(), shown.ask.clone());
            if self.answered.contains_key(&key)
                || self.is_another_homes(&key, &giver)
                || !keys.insert(key.clone())
            {
                continue;
            }
            let ask = held_as(project, shown);
            let bytes = size_of(&ask);
            given.push((key, ask, bytes));
        }
        let of_the_project: usize = given.iter().map(|(_, _, bytes)| bytes).sum();
        let of_the_rest: usize = self
            .held
            .iter()
            .filter(|(key, held)| !(keys.contains(*key) || key.0 == project && held.by == giver))
            .map(|(_, held)| held.bytes)
            .sum();
        if of_the_project > MOST_BYTES_OF_A_PROJECT
            || of_the_project + of_the_rest > MOST_BYTES_HELD
        {
            return Err("these asks are more than a host holds".to_owned());
        }
        let left_out: Vec<Key> = self
            .held
            .iter()
            .filter(|(key, held)| key.0 == project && held.by == giver && !keys.contains(*key))
            .map(|(key, _)| key.clone())
            .collect();
        for key in left_out {
            match self
                .held
                .get_mut(&key)
                .and_then(|held| held.answering.as_mut())
            {
                Some(answering) => answering.left_out = true,
                None => self.close(&key, None, now, tell),
            }
        }
        let mut digests = Vec::with_capacity(given.len());
        for (key, ask, bytes) in given {
            digests.push(AskDigest {
                ask: key.1.clone(),
                digest: ask.digest.clone(),
            });
            let changed = match self.held.get_mut(&key) {
                Some(held) => {
                    held.by = giver.clone();
                    if let Some(answering) = &mut held.answering {
                        answering.left_out = false;
                    }
                    let changed = held.ask != ask;
                    held.ask = ask.clone();
                    held.bytes = bytes;
                    changed
                }
                None => {
                    self.held.insert(
                        key,
                        Held {
                            by: giver.clone(),
                            ask: ask.clone(),
                            bytes,
                            answering: None,
                        },
                    );
                    true
                }
            };
            if changed {
                self.moved(AskMoved::Set(Box::new(ask)), now, tell);
            }
        }
        Ok(digests)
    }

    /// **`link` follows, from `since` where this host can continue from it**: the changes after
    /// it, or a snapshot. Which follow it is, for [`Book::quiet`].
    pub(crate) fn follow(
        &mut self,
        link: u64,
        scope: Scope,
        store: &str,
        since: Option<&AskCursor>,
        now: u64,
        tell: Tell<'_>,
    ) -> u64 {
        self.follows_no_more(link);
        self.followed += 1;
        let number = self.followed;
        let mut follower = Follower {
            link,
            number,
            scope,
            behind: false,
            timer: None,
        };
        let oldest = self
            .changes
            .front()
            .map_or(self.revision + 1, |(first, _)| first.revision);
        let continues = since.is_some_and(|since| {
            since.epoch == self.epoch
                && since.revision <= self.revision
                && since.revision.saturating_add(1) >= oldest
        });
        if let Some(since) = since.filter(|_| continues) {
            for (change, _) in &self.changes {
                if change.revision > since.revision {
                    let change = AskChange {
                        now,
                        ..change.clone()
                    };
                    follower.behind |= !tell(link, Pushed::AskChanged(for_scope(change, scope)));
                }
            }
            // Its time, so one with nothing to hear knows how recent what it holds is.
            follower.behind |= !tell(link, Pushed::AskChanged(self.nothing(now)));
        } else {
            follower.behind = !tell(link, Pushed::Asks(self.snapshot(scope, store, now)));
        }
        self.followers.push(follower);
        number
    }

    /// `timer` sends follow `number` the host's time, for as long as it follows.
    pub(crate) fn timed_by(&mut self, number: u64, timer: Timer) {
        if let Some(one) = self.followers.iter_mut().find(|one| one.number == number) {
            one.timer = Some(timer);
        }
    }

    /// **Nothing changed for a while**: the link of follow `number` is sent the host's time, or,
    /// where a push found no room before, a snapshot. Whether it still follows.
    pub(crate) fn quiet(&mut self, number: u64, store: &str, now: u64, tell: Tell<'_>) -> bool {
        let Some(at) = self.followers.iter().position(|one| one.number == number) else {
            return false;
        };
        let link = self.followers[at].link;
        let pushed = if self.followers[at].behind {
            Pushed::Asks(self.snapshot(self.followers[at].scope, store, now))
        } else {
            Pushed::AskChanged(self.nothing(now))
        };
        self.followers[at].behind = !tell(link, pushed);
        true
    }

    /// `link` subscribes no more: it follows nothing.
    pub(crate) fn follows_no_more(&mut self, link: u64) {
        self.followers.retain(|one| one.link != link);
    }

    /// **`link` ended**: it follows nothing, what its window gave is held no more, and what it
    /// was carrying out is not known.
    pub(crate) fn link_gone(&mut self, link: u64, now: u64, tell: Tell<'_>) {
        self.follows_no_more(link);
        self.carrying.retain(|_, one| one.link != link);
        self.let_go(|_, held| held.by == Giver::Window(link), now, tell);
    }

    /// `link` holds `project` no more: nor does this host hold what it gave of it.
    pub(crate) fn project_let_go(&mut self, link: u64, project: &str, now: u64, tell: Tell<'_>) {
        let window = Giver::Window(link);
        self.let_go(|key, held| held.by == window && key.0 == project, now, tell);
    }

    /// This host holds `project` at `path` no more: nor what its home held there.
    pub(crate) fn home_let_go(&mut self, path: &Path, project: &str, now: u64, tell: Tell<'_>) {
        let home = Giver::Home(path.to_owned());
        self.let_go(|key, held| held.by == home && key.0 == project, now, tell);
    }

    fn let_go(&mut self, which: impl Fn(&Key, &Held) -> bool, now: u64, tell: Tell<'_>) {
        let gone: Vec<Key> = self
            .held
            .iter()
            .filter(|(key, held)| which(key, held))
            .map(|(key, _)| key.clone())
            .collect();
        for key in gone {
            self.close(&key, None, now, tell);
        }
    }

    /// Whether `chat`'s ask `ask` elicits a secret. One not held elicits none: an answer to it
    /// does nothing, and is told why.
    pub(crate) fn elicits_a_secret(&self, chat: &str, ask: &str) -> bool {
        self.held.iter().any(|(key, held)| {
            key.1 == ask
                && held.ask.shown.chat.to_string() == chat
                && held.ask.shown.elicits_a_secret
        })
    }

    /// Claims the answer `action`, of `words`, so one call at a time works on it.
    pub(crate) fn claim(&mut self, action: &str, words: &str) -> Claimed {
        if let Some(claim) = self.claims.get(action) {
            return if claim.words == words {
                Claimed::Already(claim.outcome.clone())
            } else {
                Claimed::ForOthers
            };
        }
        let (says, outcome) = watch::channel(None);
        self.claims.insert(
            action.to_owned(),
            Claim {
                words: words.to_owned(),
                outcome,
            },
        );
        Claimed::Mine(says)
    }

    /// The work on `action` is done.
    pub(crate) fn unclaim(&mut self, action: &str) {
        self.claims.remove(action);
    }

    /// **Takes the answer `answer` to `chat`'s ask, from `scope`**, as the first one, or says
    /// what it comes to with nothing done. One taken is the ask's answer until
    /// [`Book::answered`] says how it ended.
    ///
    /// How old it is is read from the time it names, which the host sent the client: one later
    /// than `now` is no time the host sent, and is refused. `now` never steps back ([`Clock`]).
    pub(crate) fn accept(
        &mut self,
        by: &By,
        chat: &str,
        ask: &str,
        answer: &str,
        once: &AnswerOnce,
        now: u64,
    ) -> Result<(), AskOutcome> {
        let key = (once.project.clone(), ask.to_owned());
        let refused = |why: &str| {
            Err(AskOutcome::Refused {
                why: why.to_owned(),
            })
        };
        let scope = by.scope;
        let age = age_of(once.seen_at, now)?;
        let Some(held) = self.held.get_mut(&key) else {
            return Err(match self.answered.get(&key) {
                Some(by) => AskOutcome::AnsweredElsewhere { by: by.clone() },
                None => AskOutcome::Gone {},
            });
        };
        if held.ask.shown.chat.to_string() != chat {
            return Err(AskOutcome::Gone {});
        }
        if let Some(first) = &held.answering {
            return Err(AskOutcome::AnsweredElsewhere {
                by: first.by.clone(),
            });
        }
        // A phone's deny of one lands: only what lets the call run is the window's (ADR 0136 §6).
        if held.ask.shown.elicits_a_secret
            && !scope.may(Power::AnswerASecret)
            && !(scope == Scope::Phone && denies(&held.ask.shown, answer))
        {
            return refused("this ask elicits a secret, which is answered in purlis's window only");
        }
        if held.ask.digest != once.digest {
            return Err(AskOutcome::Changed {
                ask: Some(Box::new(ask_for_scope(held.ask.clone(), scope))),
            });
        }
        let Some(choice) = held.ask.shown.choices.iter().find(|one| one.id == answer) else {
            return refused("the ask offers no such answer");
        };
        if choice.in_the_window && scope != Scope::LocalUi {
            return refused("this answer is given in purlis's window only");
        }
        if choice.allows && age > OLDEST_ALLOW_SECS {
            return Err(AskOutcome::TooOld {});
        }
        if choice.allows && by.too_soon {
            return refused("this ask had only just been shown. Read it, then allow it again");
        }
        if choice.allows && scope == Scope::Phone && !by.unlocked() {
            return refused("a phone allows an ask only with its own unlock");
        }
        held.answering = Some(Answering {
            by: by.word(),
            digest: once.digest.clone(),
            left_out: false,
        });
        Ok(())
    }

    /// Whether the answer `answer` to `project`'s ask `ask` lets its call run: none where the ask
    /// is not held, or offers no such answer.
    pub(crate) fn allows(&self, project: &str, ask: &str, answer: &str) -> Option<bool> {
        self.held
            .get(&(project.to_owned(), ask.to_owned()))?
            .ask
            .shown
            .choices
            .iter()
            .find(|one| one.id == answer)
            .map(|one| one.allows)
    }

    /// **The window's link that gave `project`'s ask `ask`, none where its home did, and the chat
    /// that asks it**, where a phone's mark of it, shown as `digest`, may be kept (#9757): an ask held no more is gone, and
    /// one that shows something else since is changed.
    pub(crate) fn marked(
        &self,
        project: &str,
        ask: &str,
        digest: &str,
    ) -> Result<(Option<u64>, u32), AskOutcome> {
        let held = self
            .held
            .get(&(project.to_owned(), ask.to_owned()))
            .ok_or(AskOutcome::Gone {})?;
        if held.ask.digest != digest {
            return Err(AskOutcome::Changed { ask: None });
        }
        let window = match held.by {
            Giver::Window(link) => Some(link),
            Giver::Home(_) => None,
        };
        Ok((window, held.ask.shown.chat))
    }

    /// Whether `project`'s ask `ask` is held here now.
    pub(crate) fn holds(&self, project: &str, ask: &str) -> bool {
        self.held
            .contains_key(&(project.to_owned(), ask.to_owned()))
    }

    /// Whether an answer to `project`'s ask `ask` is being carried out, so nobody knows yet
    /// whether it is the ask's first.
    pub(crate) fn is_being_answered(&self, project: &str, ask: &str) -> bool {
        self.held
            .get(&(project.to_owned(), ask.to_owned()))
            .is_some_and(|held| held.answering.is_some())
    }

    /// **`outcome` as a client of `scope` is told it now**: one that says the ask changed, with
    /// the ask as it is now, where it is still held.
    pub(crate) fn as_it_is_now(
        &self,
        outcome: AskOutcome,
        scope: Scope,
        project: &str,
        ask: &str,
    ) -> AskOutcome {
        match outcome {
            AskOutcome::Changed { .. } => AskOutcome::Changed {
                ask: self
                    .held
                    .get(&(project.to_owned(), ask.to_owned()))
                    .map(|held| Box::new(ask_for_scope(held.ask.clone(), scope))),
            },
            outcome => outcome,
        }
    }

    /// **Hands the accepted answer to the window its ask came from**, and what says how it
    /// ended. `None`, with nothing handed over, where that window went or has no room.
    pub(crate) fn carry(
        &mut self,
        project: &str,
        ask: &str,
        answer: &str,
        tell: Tell<'_>,
    ) -> Option<(u64, oneshot::Receiver<AskOutcome>)> {
        let (Giver::Window(link), carry) = self.next_to_carry(project, ask, answer)? else {
            return None;
        };
        let question = carry.question;
        if !tell(link, Pushed::CarryAnswer(carry)) {
            return None;
        }
        let (ended, outcome) = oneshot::channel();
        self.carrying.insert(question, Carrying { link, ended });
        Some((question, outcome))
    }

    /// **The accepted answer, where the ask is its home's own to carry out** (#10619), and the
    /// folder that home holds the project at.
    pub(crate) fn carry_in_the_home(
        &mut self,
        project: &str,
        ask: &str,
        answer: &str,
    ) -> Option<(PathBuf, AnswerToCarry)> {
        match self.next_to_carry(project, ask, answer)? {
            (Giver::Home(path), carry) => Some((path, carry)),
            (Giver::Window(_), _) => None,
        }
    }

    /// The accepted answer to `project`'s ask `ask`, under a question of its own, and who carries
    /// it out.
    fn next_to_carry(
        &mut self,
        project: &str,
        ask: &str,
        answer: &str,
    ) -> Option<(Giver, AnswerToCarry)> {
        let held = self.held.get(&(project.to_owned(), ask.to_owned()))?;
        let answering = held.answering.as_ref()?;
        self.asked += 1;
        let carry = AnswerToCarry {
            question: self.asked,
            project: project.to_owned(),
            chat: held.ask.shown.chat,
            ask: ask.to_owned(),
            digest: answering.digest.clone(),
            answer: answer.to_owned(),
            by: answering.by.clone(),
        };
        Some((held.by.clone(), carry))
    }

    /// `link`'s window says how `question` ended ([`said_by_the_window`]): nothing, where it was
    /// not asked it or nobody waits any more.
    pub(crate) fn carried(&mut self, link: u64, question: u64, outcome: AskOutcome) {
        if self
            .carrying
            .get(&question)
            .is_some_and(|one| one.link == link)
            && let Some(one) = self.carrying.remove(&question)
        {
            let _ = one.ended.send(said_by_the_window(outcome));
        }
    }

    /// Nobody waits for `question` any more.
    pub(crate) fn not_carried(&mut self, question: u64) {
        self.carrying.remove(&question);
    }

    /// **The answer taken for `project`'s ask `ask` ended as `outcome`**: the ask closes where it
    /// was answered or is gone, and is open to another answer otherwise.
    pub(crate) fn answered(
        &mut self,
        project: &str,
        ask: &str,
        outcome: &AskOutcome,
        now: u64,
        tell: Tell<'_>,
    ) {
        let key = (project.to_owned(), ask.to_owned());
        let Some(answering) = self
            .held
            .get_mut(&key)
            .and_then(|held| held.answering.take())
        else {
            return;
        };
        match outcome {
            AskOutcome::Done {} | AskOutcome::KeptForTheRetry {} => {
                self.remember(key.clone(), answering.by.clone());
                self.close(&key, Some(answering.by), now, tell);
            }
            AskOutcome::AnsweredElsewhere { by } => {
                self.remember(key.clone(), by.clone());
                self.close(&key, Some(by.clone()), now, tell);
            }
            AskOutcome::Gone {} => self.close(&key, None, now, tell),
            _ if answering.left_out => self.close(&key, None, now, tell),
            _ => {}
        }
    }

    fn remember(&mut self, key: Key, by: String) {
        if self.answered.insert(key.clone(), by).is_none() {
            self.answered_in_order.push_back(key);
        }
        while self.answered_in_order.len() > MOST_ANSWERED {
            if let Some(oldest) = self.answered_in_order.pop_front() {
                self.answered.remove(&oldest);
            }
        }
    }

    fn close(&mut self, key: &Key, by: Option<String>, now: u64, tell: Tell<'_>) {
        if self.held.remove(key).is_some() {
            let (project, ask) = key.clone();
            self.moved(AskMoved::Closed { project, ask, by }, now, tell);
        }
    }

    /// One change: the next revision, kept, and told to every link that follows.
    fn moved(&mut self, moved: AskMoved, now: u64, tell: Tell<'_>) {
        self.revision += 1;
        let change = AskChange {
            epoch: self.epoch.clone(),
            revision: self.revision,
            now,
            moved,
        };
        for one in self.followers.iter_mut().filter(|one| !one.behind) {
            let pushed = Pushed::AskChanged(for_scope(change.clone(), one.scope));
            one.behind = !tell(one.link, pushed);
        }
        self.woken.send_replace(());
        let bytes = size_of(&change);
        self.changes.push_back((change, bytes));
        self.change_bytes += bytes;
        while self.changes.len() > MOST_CHANGES || self.change_bytes > MOST_CHANGE_BYTES {
            let Some((_, bytes)) = self.changes.pop_front() else {
                break;
            };
            self.change_bytes -= bytes;
        }
    }

    fn nothing(&self, now: u64) -> AskChange {
        AskChange {
            epoch: self.epoch.clone(),
            revision: self.revision,
            now,
            moved: AskMoved::Nothing {},
        }
    }

    fn snapshot(&self, scope: Scope, store: &str, now: u64) -> AsksSnapshot {
        AsksSnapshot {
            store: store.to_owned(),
            epoch: self.epoch.clone(),
            revision: self.revision,
            now,
            asks: self
                .held
                .values()
                .map(|held| ask_for_scope(held.ask.clone(), scope))
                .collect(),
        }
    }
}

/// `change` as a link of `scope` is sent it.
fn for_scope(change: AskChange, scope: Scope) -> AskChange {
    AskChange {
        moved: match change.moved {
            AskMoved::Set(ask) => AskMoved::Set(Box::new(ask_for_scope(*ask, scope))),
            moved => moved,
        },
        ..change
    }
}

/// **`ask` as a link of `scope` is sent it**: without the choices only the window may give, for
/// any other. Its digest is the whole ask's, the same for every link.
fn ask_for_scope(mut ask: HeldAsk, scope: Scope) -> HeldAsk {
    if scope != Scope::LocalUi {
        let secret = ask.shown.elicits_a_secret;
        ask.shown.choices.retain(|choice| {
            !choice.in_the_window && (!secret || (scope == Scope::Phone && !choice.allows))
        });
    }
    ask
}

/// **The digest of what `shown` shows in `project`**: of everything but when it was asked and
/// whether its wait ended, so an answer given as it times out is still an answer to it.
fn digest_of(project: &str, shown: &AskShown) -> String {
    let what = AskShown {
        since: None,
        timed_out: None,
        ..shown.clone()
    };
    let said = serde_json::to_vec(&(project, what)).unwrap_or_default();
    answers::hex(&sha2::Sha256::digest(said))
}

/// `shown`, an ask of `project`, as it is held: with its digest.
fn held_as(project: &str, shown: AskShown) -> HeldAsk {
    HeldAsk {
        project: project.to_owned(),
        digest: digest_of(project, &shown),
        shown,
    }
}

fn size_of(what: &impl serde::Serialize) -> usize {
    serde_json::to_vec(what).map_or(usize::MAX / 4, |said| said.len())
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
