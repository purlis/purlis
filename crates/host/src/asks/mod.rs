// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The asks a host holds, and the answers it takes** (#9756, ADR 0135 as it applies to asks).
//!
//! The window gives its host each project's permission asks as it shows them, a runner chat's the
//! same way as a local one's. [`Book`] holds them: it writes each one's digest, gives every
//! change a revision, and tells each link that follows. An answer is checked against it
//! ([`Book::accept`]), kept by its id before anything is done ([`answers::Answers`]), and carried
//! out by the window the ask came from. What calls it, under the host's one lock, is
//! [`crate::hosting::Hosting`].

pub(crate) mod answers;

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::time::Duration;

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

/// An ask, by its project and its key.
type Key = (String, String);

struct Held {
    /// The window's link that gave it.
    link: u64,
    ask: HeldAsk,
    /// How long it is, as JSON.
    bytes: usize,
    answering: Option<Answering>,
}

/// The first answer to an ask, while the window carries it out.
struct Answering {
    by: String,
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

impl Book {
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
            if self.answered.contains_key(&key) || !keys.insert(key.clone()) {
                continue;
            }
            let ask = HeldAsk {
                project: project.to_owned(),
                digest: digest_of(project, &shown),
                shown,
            };
            let bytes = size_of(&ask);
            given.push((key, ask, bytes));
        }
        let of_the_project: usize = given.iter().map(|(_, _, bytes)| bytes).sum();
        let of_the_rest: usize = self
            .held
            .iter()
            .filter(|(key, held)| !(keys.contains(*key) || key.0 == project && held.link == link))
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
            .filter(|(key, held)| key.0 == project && held.link == link && !keys.contains(*key))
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
                    held.link = link;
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
                            link,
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
        self.let_go(|_, held| held.link == link, now, tell);
    }

    /// `link` holds `project` no more: nor does this host hold what it gave of it.
    pub(crate) fn project_let_go(&mut self, link: u64, project: &str, now: u64, tell: Tell<'_>) {
        self.let_go(|key, held| held.link == link && key.0 == project, now, tell);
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
    pub(crate) fn accept(
        &mut self,
        scope: Scope,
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
        let age = now.saturating_sub(once.seen_at);
        if age > OLDEST_ANSWER_SECS {
            return Err(AskOutcome::TooOld {});
        }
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
        if held.ask.shown.elicits_a_secret && !scope.may(Power::AnswerASecret) {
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
        held.answering = Some(Answering {
            by: scope.word().to_owned(),
            left_out: false,
        });
        Ok(())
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
        let held = self.held.get(&(project.to_owned(), ask.to_owned()))?;
        let by = held.answering.as_ref()?.by.clone();
        self.asked += 1;
        let question = self.asked;
        let link = held.link;
        let carry = AnswerToCarry {
            question,
            project: project.to_owned(),
            chat: held.ask.shown.chat,
            ask: ask.to_owned(),
            answer: answer.to_owned(),
            by,
        };
        if !tell(link, Pushed::CarryAnswer(carry)) {
            return None;
        }
        let (ended, outcome) = oneshot::channel();
        self.carrying.insert(question, Carrying { link, ended });
        Some((question, outcome))
    }

    /// `link`'s window says how `question` ended: nothing, where it was not asked it or nobody
    /// waits any more.
    pub(crate) fn carried(&mut self, link: u64, question: u64, outcome: AskOutcome) {
        if self
            .carrying
            .get(&question)
            .is_some_and(|one| one.link == link)
            && let Some(one) = self.carrying.remove(&question)
        {
            let _ = one.ended.send(outcome);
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
        ask.shown
            .choices
            .retain(|choice| !secret && !choice.in_the_window);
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

fn size_of(what: &impl serde::Serialize) -> usize {
    serde_json::to_vec(what).map_or(usize::MAX / 4, |said| said.len())
}

/// The host's time, in seconds since 1970.
pub(crate) fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |since| since.as_secs())
}

#[cfg(test)]
#[path = "book_tests.rs"]
mod tests;
