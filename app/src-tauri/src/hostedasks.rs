// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's permission asks, held by this machine's session host** (#9756): the window gives
//! its host each ask as it shows it, for a chat on this machine and for one on a runner alike,
//! answers through it, and carries out on the chat's own hook each answer the host took.
//!
//! The window stays where an ask is held for its hook: only it knows what to mask, and the
//! hook's answer goes back through it. The host is where every client reads the ask, and where
//! the first answer wins. With a host before session protocol 1.115, or one that cannot be
//! reached, the window answers its chat's ask itself, as it did before.

use std::collections::HashMap;
use std::sync::mpsc::RecvTimeoutError;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use purlis_session_protocol::asks::{
    AnswerOnce, AnswerToCarry, AskAnswered, AskChoice, AskOutcome, AskShown, AsksNowHeld,
    OutcomeClass,
};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::{
    FollowForAPhone, MarkForAPhone, PhoneConversation, PhoneRead, PhoneScreen, PhoneSummary,
    ReadForAPhone, StartForAPhone, WatchForAPhone,
};
use purlis_session_protocol::session::{self, Answer, Command};

use purlis_core::harness::asks::{Admitted, Answerer, Raised};
use purlis_core::harness::hooked::HookAsks;
use purlis_core::harness::model::{Action, Choice, ChoiceKind, ChoiceScope, Risk};
use purlis_core::secrets::{forphone, seen};

/// How long the host has to take a project's asks.
const TAKEN_WITHIN: Duration = Duration::from_secs(5);

/// How long the host has to say what an answer came to, before the window gives the answer
/// itself. The window carries its own answer out, which takes a moment, so a host that is at work
/// says so well within it, and the person never waits on one that is not.
const ANSWERED_WITHIN: Duration = Duration::from_secs(5);

/// How long until a host that was not reached is given the asks again.
const GIVEN_AGAIN_AFTER: Duration = Duration::from_secs(1);

/// What the person reads where nobody knows whether their answer landed.
const NOT_KNOWN: &str = "purlis's session host did not say whether this answer reached the \
                         chat. Look at the chat before you answer again.";

/// The window's side of a project's asks: what it shows, and what carries an answer out.
pub(crate) trait AsksHere: Send + Sync {
    /// Every permission ask open in the project now, as a client is shown it: none where the
    /// project is let go of.
    fn shown(&self) -> Option<Vec<AskShown>>;

    /// Carries out the answer the host took, on the chat's own hook.
    fn carry(&self, answer: &AnswerToCarry) -> AskOutcome;

    /// **Hands a chat a message the person sent it from their phone** (#9764), where that chat
    /// is still the one the phone saw, waits on no ask and is not at work: done once the chat
    /// has it. A side that delivers none says the chat is gone.
    fn deliver(&self, _message: &purlis_session_protocol::phones::MessageToDeliver) -> AskOutcome {
        AskOutcome::Gone {}
    }

    /// **What a paired phone's screens show of the project** (#9913): names, finished work and
    /// the person's marks. None where the project is let go of.
    fn summary(&self) -> Option<PhoneSummary> {
        None
    }

    /// **A phone's read of a chat, masked**, or nothing where it cannot be masked for sure
    /// (#9913). A side that reads none says the chat is gone.
    fn read_for_a_phone(&self, _read: &ReadForAPhone) -> PhoneRead {
        PhoneRead::Gone {}
    }

    /// **Shows a phone the screen of a chat it watches** (#9918), each masked and handed to `send`
    /// as it moves, until `following` is stopped or `send` says nobody watches. A side that shows
    /// none says the chat is gone.
    fn show_a_phone(
        &self,
        _watch: &WatchForAPhone,
        _following: &Arc<crate::phonescreens::Following>,
        send: &mut dyn FnMut(PhoneScreen) -> bool,
    ) {
        send(PhoneScreen::Gone {});
    }

    /// **Sends a phone the conversation of a chat it follows** (#10351), each batch masked, until
    /// `following` is stopped or the host says nobody follows. A side that sends none says the chat
    /// is gone.
    fn send_a_phone(
        &self,
        _follow: &FollowForAPhone,
        _following: &Arc<crate::phonefollows::Following>,
        sends: &crate::phonefollows::Sends<'_>,
    ) {
        sends(PhoneConversation::Gone {}, Box::new(|_| {}));
    }

    /// **Keeps a phone's mark of an ask** in the project's seen or snooze record (#9757), a snooze
    /// with `asks_of_its_chat`, the asks its chat holds now. A side that keeps none says the ask
    /// is gone.
    fn mark_for_a_phone(&self, _mark: &MarkForAPhone, _asks_of_its_chat: &[String]) -> AskOutcome {
        AskOutcome::Gone {}
    }

    /// **Starts the chat a phone asks for** in the project (#9914), and says its number once it
    /// runs. A side that starts none says the project is gone.
    fn start_for_a_phone(&self, _asked: &StartForAPhone) -> (AskOutcome, Option<u32>) {
        (AskOutcome::Gone {}, None)
    }
}

/// How often what a phone's screens show is looked at, and given again where it moved.
const SUMMARY_LOOKED_EVERY: Duration = Duration::from_secs(2);

/// How long a summary the host was given stands before it is given again all the same: a host
/// that started again since holds none.
const SUMMARY_GIVEN_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// What sends the host a command for the project held there, on one link.
pub(crate) trait Host {
    /// The project's id there.
    fn project(&self) -> &str;

    /// Whether it holds asks.
    fn holds_asks(&self) -> bool;

    /// Its answer, or why not, within `within`.
    fn call(&self, command: Command, within: Duration) -> Result<Answer, session::Refusal>;

    /// Whether it takes what a phone's screens show and hands this window a phone's reads
    /// (1.119, #9913).
    fn reads_for_phones(&self) -> bool {
        false
    }

    /// Whether any phone is paired with it, as it answers now.
    fn some_phone_paired(&self) -> bool {
        false
    }
}

/// How long the host's word that a phone is paired, or none is, stands before it is asked again.
const PAIRED_ASKED_AGAIN_AFTER: Duration = Duration::from_secs(30);

/// What giving the host a project's asks came to.
pub(crate) enum Giving<H> {
    /// It holds them, at `H`.
    Held(H, AsksNowHeld),
    /// It was not reached, or did not answer: the list is to be given again.
    Unreached,
    /// There was nothing to give, or it holds none for this window.
    NotHeld,
}

/// One ask as the host was given it, and the digest it wrote over it.
struct Given {
    shown: AskShown,
    digest: String,
}

#[derive(Default)]
struct GivenNow {
    /// Whether the host may hold any.
    some: bool,
    asks: HashMap<String, Given>,
}

/// The project's asks, as the host holds them for this window.
#[derive(Default)]
pub(crate) struct AsksInTheHost {
    here: Mutex<Option<Arc<dyn AsksHere>>>,
    /// What the host was given: held while a list is made and sent, so a later list is never
    /// overtaken by the one before it, and an answer is carried out on the list it was taken on.
    given: Mutex<GivenNow>,
    /// What wakes the thread that gives the host them, once it runs.
    moved: Mutex<Option<std::sync::mpsc::Sender<()>>>,
    /// The asks this window is answering through the host, and what each answer came to here
    /// once it was carried out.
    answering: Mutex<HashMap<String, Option<AskOutcome>>>,
    /// What the host was last given of a phone's screens, and when (#9913).
    summary_given: Mutex<Option<(PhoneSummary, std::time::Instant)>>,
    /// Whether the host said a phone is paired, and when it said so.
    paired: Mutex<Option<(bool, std::time::Instant)>>,
    /// What has the asks given again as this process learns a value to mask in them (#9917).
    learned: Mutex<Option<seen::Remembered>>,
    /// What starts for phones came to that the host was not told, as the link they were handed
    /// over ended first (#9914): each said on the next link to it.
    unsaid: Mutex<Vec<Command>>,
}

impl AsksInTheHost {
    pub(crate) fn kept_by(&self, here: Arc<dyn AsksHere>) {
        *lock(&self.here) = Some(here);
    }

    fn here(&self) -> Option<Arc<dyn AsksHere>> {
        lock(&self.here).clone()
    }

    /// **The asks may have moved, or the host that held them went**: it is given them as they
    /// are now, behind whoever says so. Nothing, where none was ever given.
    pub(crate) fn given_again(&self) {
        // A host that comes after one that went holds no summary either (#9913), and may have
        // other phones.
        *lock(&self.summary_given) = None;
        *lock(&self.paired) = None;
        if let Some(moved) = &*lock(&self.moved) {
            let _ = moved.send(());
        }
    }

    /// [`Self::given_again`], on a thread of its own, started at the first: so nobody who says so
    /// waits on the host, and a burst of moves is one list. Where the host is not reached the
    /// list is given again until it is. What a phone's screens show is given on a second
    /// thread, over a link open now alone (`reach_now`), so masking it never holds up an ask and
    /// no link is opened for it (#9913). Both threads end with this.
    pub(crate) fn moved<H: Host>(
        self: &Arc<Self>,
        reach: impl Fn(&Arc<Self>) -> Option<H> + Send + 'static,
        reach_now: impl Fn(&Arc<Self>) -> Option<H> + Send + 'static,
    ) {
        let mut moved = lock(&self.moved);
        if let Some(moved) = &*moved
            && moved.send(()).is_ok()
        {
            return;
        }
        let (tell, told) = std::sync::mpsc::channel();
        let _ = tell.send(());
        let asks = Arc::downgrade(self);
        let summaries = Arc::downgrade(self);
        let started = std::thread::Builder::new()
            .name("asks-to-the-host".into())
            .spawn(move || {
                let mut unreached = false;
                loop {
                    let woken = if unreached {
                        told.recv_timeout(GIVEN_AGAIN_AFTER)
                    } else {
                        told.recv().map_err(|_| RecvTimeoutError::Disconnected)
                    };
                    if woken == Err(RecvTimeoutError::Disconnected) {
                        return;
                    }
                    while told.try_recv().is_ok() {}
                    let Some(asks) = asks.upgrade() else { return };
                    let giving = asks.give(|| reach(&asks));
                    let now = matches!(giving, Giving::Unreached);
                    if now && !unreached {
                        tracing::warn!(
                            "purlis: the session host was not given this project's asks, and is \
                             given them once it is reached"
                        );
                    }
                    unreached = now;
                }
            });
        match started {
            Ok(_) => {
                let given_again: seen::Remembered = {
                    let tell = Mutex::new(tell.clone());
                    Arc::new(move || {
                        let _ = lock(&tell).send(());
                    })
                };
                seen::when_remembered(&given_again);
                *lock(&self.learned) = Some(given_again);
                *moved = Some(tell);
            }
            Err(why) => tracing::warn!(
                "purlis: this project's asks were not given to the session host: {why}"
            ),
        }
        let started = std::thread::Builder::new()
            .name("phone-screens-to-the-host".into())
            .spawn(move || {
                loop {
                    std::thread::sleep(SUMMARY_LOOKED_EVERY);
                    let Some(asks) = summaries.upgrade() else {
                        return;
                    };
                    asks.says_what_was_unsaid(|| reach_now(&asks));
                    asks.give_summary(|| reach_now(&asks));
                }
            });
        if let Err(why) = started {
            tracing::warn!("purlis: what a phone shows of this project is not given: {why}");
        }
    }

    /// **Gives the host every ask open now**, reached by `host`, which is asked for only where
    /// there is one to give or to take back.
    pub(crate) fn give<H: Host>(&self, host: impl FnOnce() -> Option<H>) -> Giving<H> {
        let Some(here) = self.here() else {
            return Giving::NotHeld;
        };
        let mut given = lock(&self.given);
        let Some(asks) = here.shown() else {
            return Giving::NotHeld;
        };
        if asks.is_empty() && !given.some {
            return Giving::NotHeld;
        }
        let Some(host) = host() else {
            return Giving::Unreached;
        };
        if !host.holds_asks() {
            return Giving::NotHeld;
        }
        let command = Command::HoldAsks {
            project: host.project().to_owned(),
            asks: asks.clone(),
        };
        match host.call(command, TAKEN_WITHIN) {
            Ok(Answer::AsksHeld(held)) => {
                let mut digests: HashMap<&str, &str> = held
                    .asks
                    .iter()
                    .map(|one| (one.ask.as_str(), one.digest.as_str()))
                    .collect();
                given.some = !asks.is_empty();
                given.asks = asks
                    .into_iter()
                    .filter_map(|shown| {
                        let digest = digests.remove(shown.ask.as_str())?.to_owned();
                        Some((shown.ask.clone(), Given { shown, digest }))
                    })
                    .collect();
                Giving::Held(host, held)
            }
            Ok(_) => Giving::NotHeld,
            Err(refused) => {
                // It may hold the list before: the next one is sent whatever it holds.
                given.some = true;
                // No code is a host that did not answer, or a link that ended.
                if refused.code.is_empty() {
                    return Giving::Unreached;
                }
                tracing::warn!(
                    "purlis: the session host did not take this project's asks: {}",
                    refused.why
                );
                Giving::NotHeld
            }
        }
    }

    /// **Gives the host what a phone's screens show of the project** (#9913), where it moved
    /// since it was last given, or that was a while ago. Nothing where the project shows none,
    /// to a host before 1.119, or while no phone is paired with it: nothing is masked then.
    pub(crate) fn give_summary<H: Host>(&self, host: impl FnOnce() -> Option<H>) {
        let Some(host) = host() else { return };
        if !(host.holds_asks() && host.reads_for_phones()) || !self.a_phone_is_paired(&host) {
            *lock(&self.summary_given) = None;
            return;
        }
        let Some(summary) = self.here().and_then(|here| here.summary()) else {
            return;
        };
        let mut given = lock(&self.summary_given);
        let stands = given
            .as_ref()
            .is_some_and(|(was, at)| *was == summary && at.elapsed() < SUMMARY_GIVEN_AGAIN_AFTER);
        if stands {
            return;
        }
        let command = Command::PhoneSummary {
            project: host.project().to_owned(),
            summary: summary.clone(),
        };
        if host.call(command, TAKEN_WITHIN).is_ok() {
            *given = Some((summary, std::time::Instant::now()));
        }
    }

    /// Keeps `said`, what a start for a phone came to, for the host's next link: the link it was
    /// handed over ended before the host took it.
    pub(crate) fn says_later(&self, said: Command) {
        lock(&self.unsaid).push(said);
    }

    /// **Tells the host what each start for a phone came to that it was not told** (#9914), so the
    /// start ends in its event log and the phone finds its chat. Kept again where the host is not
    /// reached; one it refuses is kept no more.
    pub(crate) fn says_what_was_unsaid<H: Host>(&self, host: impl FnOnce() -> Option<H>) {
        if lock(&self.unsaid).is_empty() {
            return;
        }
        let Some(host) = host() else { return };
        // Taken before the loop, so the list is not held while the host is asked or one is kept again.
        let unsaid = std::mem::take(&mut *lock(&self.unsaid));
        for said in unsaid {
            // No code is a host that did not answer, or a link that ended.
            if host
                .call(said.clone(), TAKEN_WITHIN)
                .is_err_and(|refused| refused.code.is_empty())
            {
                self.says_later(said);
            }
        }
    }

    /// Whether `host` said a phone is paired with it, asked again once what it said is old.
    fn a_phone_is_paired<H: Host>(&self, host: &H) -> bool {
        let mut paired = lock(&self.paired);
        match *paired {
            Some((said, at)) if at.elapsed() < PAIRED_ASKED_AGAIN_AFTER => said,
            _ => {
                let said = host.some_phone_paired();
                *paired = Some((said, std::time::Instant::now()));
                said
            }
        }
    }

    /// **Shows a phone the screen the host asked this window to** (#9918), on the project's own
    /// side ([`AsksHere::show_a_phone`]), until it is stopped.
    pub(crate) fn show_a_phone(
        &self,
        watch: &WatchForAPhone,
        following: &Arc<crate::phonescreens::Following>,
        send: &mut dyn FnMut(PhoneScreen) -> bool,
    ) {
        match self.here() {
            Some(here) => here.show_a_phone(watch, following, send),
            None => {
                send(PhoneScreen::Gone {});
            }
        }
    }

    /// **Sends a phone the conversation the host asked this window for** (#10351), on the project's
    /// own side ([`AsksHere::send_a_phone`]), until it is stopped.
    pub(crate) fn send_a_phone(
        &self,
        follow: &FollowForAPhone,
        following: &Arc<crate::phonefollows::Following>,
        sends: &crate::phonefollows::Sends<'_>,
    ) {
        match self.here() {
            Some(here) => here.send_a_phone(follow, following, sends),
            None => sends(PhoneConversation::Gone {}, Box::new(|_| {})),
        }
    }

    /// **Reads for a phone what the host asked this window to** (#9913), on the project's own
    /// side ([`AsksHere::read_for_a_phone`]).
    pub(crate) fn read_for_a_phone(&self, read: &ReadForAPhone) -> PhoneRead {
        match self.here() {
            Some(here) => here.read_for_a_phone(read),
            None => PhoneRead::Gone {},
        }
    }

    /// **Keeps the phone's mark the host handed this window** (#9757), on the project's own side
    /// ([`AsksHere::mark_for_a_phone`]), with the asks its chat holds as the host was given them.
    pub(crate) fn mark_for_a_phone(&self, mark: &MarkForAPhone) -> AskOutcome {
        let asks: Vec<String> = lock(&self.given)
            .asks
            .values()
            .filter(|given| given.shown.chat == mark.chat)
            .map(|given| given.shown.ask.clone())
            .collect();
        match self.here() {
            Some(here) => here.mark_for_a_phone(mark, &asks),
            None => AskOutcome::Gone {},
        }
    }

    /// **Starts the chat for a phone the host handed this window** (#9914), on the project's own
    /// side ([`AsksHere::start_for_a_phone`]).
    pub(crate) fn start_for_a_phone(&self, asked: &StartForAPhone) -> (AskOutcome, Option<u32>) {
        match self.here() {
            Some(here) => here.start_for_a_phone(asked),
            None => (AskOutcome::Gone {}, None),
        }
    }

    /// **Hands on the message from a phone the host handed this window** (#9764), on the
    /// project's own side ([`AsksHere::deliver`]).
    pub(crate) fn deliver(
        &self,
        message: &purlis_session_protocol::phones::MessageToDeliver,
    ) -> AskOutcome {
        match self.here() {
            Some(here) => here.deliver(message),
            None => AskOutcome::Gone {},
        }
    }

    /// **Carries out `answer`, which the host took**, on the chat's own hook, where the ask still
    /// shows what the host was given when it wrote the digest the answer names. The host is given
    /// the asks again where it does not.
    pub(crate) fn carry(&self, answer: &AnswerToCarry) -> AskOutcome {
        let Some(here) = self.here() else {
            return AskOutcome::Gone {};
        };
        // Waits for a list on its way to the host: the answer may have been taken on it.
        let given = lock(&self.given)
            .asks
            .get(&answer.ask)
            .map(|given| (given.digest.clone(), given.shown.clone()));
        let now = here
            .shown()
            .and_then(|asks| asks.into_iter().find(|one| one.ask == answer.ask));
        let Some(now) = now else {
            return AskOutcome::Gone {};
        };
        let as_given = given
            .is_some_and(|(digest, shown)| digest == answer.digest && shows_the_same(shown, now));
        if !as_given {
            self.given_again();
            return AskOutcome::Changed { ask: None };
        }
        let outcome = written_inertly(here.carry(answer));
        if answer.by == Scope::LocalUi.word()
            && let Some(mine) = lock(&self.answering).get_mut(&answer.ask)
        {
            *mine = Some(outcome.clone());
        }
        outcome
    }

    /// **Answers chat `session`'s ask `ask` with `option` through the host**, as the person in
    /// this window. `None` where the window answers it itself, on the chat's own hook: the host
    /// is not reached by `host`, holds no such ask, or does not say in time what the answer came
    /// to. The hook takes one answer, the first, so one the host hands over later does nothing.
    pub(crate) fn answer<H: Host>(
        &self,
        host: impl FnOnce() -> Option<H>,
        session: u32,
        ask: &str,
        option: &str,
    ) -> Option<Result<(), String>> {
        // Reached first: with no host there, nobody waits for a list on its way to one.
        let host = host()?;
        let Giving::Held(host, held) = self.give(|| Some(host)) else {
            return None;
        };
        let digest = held.asks.into_iter().find(|one| one.ask == ask)?.digest;
        let command = Command::Answer {
            chat: session.to_string(),
            ask: ask.to_owned(),
            answer: option.to_owned(),
            once: Some(Box::new(AnswerOnce {
                action: ulid::Ulid::generate().to_string(),
                store: held.store,
                project: host.project().to_owned(),
                digest,
                seen_at: held.now,
            })),
        };
        lock(&self.answering).insert(ask.to_owned(), None);
        let answered = host.call(command, ANSWERED_WITHIN);
        let carried = lock(&self.answering).remove(ask).flatten();
        match answered {
            Ok(Answer::AskAnswered(answered)) => Some(said(*answered)),
            // The host never said, and this window carried the answer out: it knows itself.
            Ok(_) | Err(_) => carried.map(|outcome| said(outcome.into())),
        }
    }
}

/// `outcome` with its words written out inertly, as every word of an ask is before the host is
/// given it: other clients read them, and the host sends them on as they are.
fn written_inertly(outcome: AskOutcome) -> AskOutcome {
    match outcome {
        AskOutcome::Refused { why } => AskOutcome::Refused {
            why: crate::asking::said_inertly(&why),
        },
        AskOutcome::AnsweredElsewhere { by } => AskOutcome::AnsweredElsewhere {
            by: crate::asking::said_inertly(&by),
        },
        outcome => outcome,
    }
}

/// Whether `given` and `now` show the same ask, whether or not its wait has ended since.
fn shows_the_same(given: AskShown, now: AskShown) -> bool {
    let but_its_wait = |shown: AskShown| AskShown {
        timed_out: None,
        ..shown
    };
    but_its_wait(given) == but_its_wait(now)
}

fn lock<T>(of: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    of.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the person is told of `outcome`: nothing, where their answer was taken.
fn said(answered: AskAnswered) -> Result<(), String> {
    Err(match answered.outcome {
        AskOutcome::Done {} | AskOutcome::KeptForTheRetry {} => return Ok(()),
        AskOutcome::AnsweredElsewhere { by } => format!(
            "This ask was answered first from {}, so your answer was not used.",
            named(&by)
        ),
        AskOutcome::Changed { .. } => {
            "What this ask shows has changed, so your answer was not used. Read it again, then \
             answer it."
                .to_owned()
        }
        AskOutcome::Gone {} => {
            "This ask is no longer waiting, so your answer was not used.".to_owned()
        }
        AskOutcome::TooOld {} => {
            "This answer was given too long ago, so it was not used. Answer the ask again."
                .to_owned()
        }
        AskOutcome::Refused { why } => why,
        AskOutcome::NotKnown {} => NOT_KNOWN.to_owned(),
        // A later host's outcome: its class says whether anything was done.
        AskOutcome::Unknown {} => match answered.class {
            OutcomeClass::Done => return Ok(()),
            OutcomeClass::NothingDone => {
                "Your answer was not used. Look at the ask, then answer it again.".to_owned()
            }
            OutcomeClass::NotKnown => NOT_KNOWN.to_owned(),
        },
    })
}

/// Where an answer by a client of the scope `by` came from, as the person is told it: a scope
/// says what a client may do, and only the window's says which client it is.
fn named(by: &str) -> &'static str {
    match scope_of(by) {
        Some(Scope::LocalUi) => "a purlis window",
        Some(Scope::Phone) => "a paired phone",
        _ => "another client",
    }
}

/// The scope `by` names: its word, which for a phone has the phone's device id behind it.
fn scope_of(by: &str) -> Option<Scope> {
    match by.split_once(':') {
        Some((word, _)) => Scope::from_word(word).filter(|scope| *scope == Scope::Phone),
        None => Scope::from_word(by),
    }
}

/// Who answers, for an answer the host took from a client of the scope `by`.
pub(crate) fn answerer(by: &str) -> Option<Answerer> {
    Answerer::admitted(match scope_of(by)? {
        Scope::LocalUi => Admitted::LocalUi,
        Scope::Approval => Admitted::Approval,
        Scope::Phone => Admitted::Phone,
        _ => return None,
    })
}

/// **Every permission ask `hooks` holds, as a client is shown it**: those that wait on their
/// hook, and those whose wait ended, which an answer still reaches. `chain` says who asks, for
/// the chat that does ([`crate::asking::chain`]). An ask of a chat that is `unknown`, one that may
/// repeat what the masks do not know ([`crate::phonereads::may_have_drawn_what_is_not_known`]), is a
/// mask with its choices in purlis's own words.
pub(crate) fn shown(
    hooks: &HookAsks,
    now: std::time::Instant,
    chain: &dyn Fn(u32) -> Vec<String>,
    unknown: &dyn Fn(u32) -> bool,
) -> Vec<AskShown> {
    let waiting = hooks
        .pending(now)
        .into_iter()
        .filter_map(|raised| one(raised, false, chain, unknown));
    let lapsed = hooks
        .lapsed(now)
        .into_iter()
        .filter_map(|lapsed| one(lapsed.raised, true, chain, unknown));
    waiting.chain(lapsed).collect()
}

/// **Whether the window carries out `answer`**, read from the ask as it holds it and never from
/// what the host says: one that did not come from the window itself is only what a client other
/// than the window is offered ([`in_the_window`]), with the chats that are `unknown` as [`shown`]
/// has them.
pub(crate) fn may_carry(
    hooks: &HookAsks,
    now: std::time::Instant,
    answer: &AnswerToCarry,
    unknown: &dyn Fn(u32) -> bool,
) -> Result<(), AskOutcome> {
    if Scope::from_word(&answer.by) == Some(Scope::LocalUi) {
        return Ok(());
    }
    let raised = hooks
        .pending(now)
        .into_iter()
        .chain(hooks.lapsed(now).into_iter().map(|lapsed| lapsed.raised))
        .find(|raised| raised.id.to_string() == answer.ask)
        .ok_or(AskOutcome::Gone {})?;
    let whole = shown_whole(&raised) && !is_of(&raised, unknown);
    let from_a_phone = scope_of(&answer.by) == Some(Scope::Phone);
    let given_here_alone = raised
        .ask
        .options
        .iter()
        .find(|option| option.id == answer.answer)
        .is_none_or(|option| {
            // Of an ask that elicits a secret, a phone gives a deny alone (ADR 0136 §6).
            let secret =
                raised.ask.elicits_secret && !(from_a_phone && option.kind != ChoiceKind::Allow);
            secret || in_the_window(option, whole)
        });
    if given_here_alone {
        return Err(AskOutcome::Refused {
            why: "this answer is given in purlis's window only".to_owned(),
        });
    }
    Ok(())
}

/// Whether `raised` is an ask of a chat that is `unknown`.
fn is_of(raised: &Raised, unknown: &dyn Fn(u32) -> bool) -> bool {
    raised.chat.parse::<u32>().is_ok_and(unknown)
}

fn one(
    raised: Raised,
    timed_out: bool,
    chain: &dyn Fn(u32) -> Vec<String>,
    unknown: &dyn Fn(u32) -> bool,
) -> Option<AskShown> {
    let unknown = is_of(&raised, unknown);
    let whole = shown_whole(&raised) && !unknown;
    let ask = raised.id.to_string();
    let (action, whole_text) = (raised.ask.action.said(), raised.ask.summed_up());
    // When it was raised is in its id, so it is the same each time the ask is given.
    let since = purlis_core::eventlog::written_at_ms(&ask).map(|at| at / 1000);
    let ends = since
        .zip(raised.ask.deadline.duration())
        .map(|(since, within)| since.saturating_add(within.as_secs()));
    let (risk, elicits_a_secret) = (raised.ask.risk, raised.ask.elicits_secret);
    let choices = raised
        .ask
        .options
        .iter()
        .map(|option| AskChoice {
            id: option.id.clone(),
            label: if unknown {
                label_of_its_kind(option).to_owned()
            } else {
                label_for_a_client(option, &action)
            },
            allows: option.kind == ChoiceKind::Allow,
            in_the_window: in_the_window(option, whole),
        })
        .collect();
    let drawn = crate::asking::permission(raised)?;
    Some(AskShown {
        ask,
        chat: drawn.session,
        chain: chain(drawn.session)
            .iter()
            .map(|name| masked_for_a_client(&crate::asking::said_inertly(name), name))
            .collect(),
        says: if unknown {
            forphone::MASK.to_owned()
        } else {
            masked_for_a_client(&drawn.says, &whole_text)
        },
        choices,
        risk: risk_said(risk).map(str::to_owned),
        since,
        expires: ends,
        timed_out: ends.filter(|_| timed_out),
        elicits_a_secret,
    })
}

/// **Whether only the window gives `option`** (ADR 0135 §5): one that lasts past this one call,
/// and an allow of anything but a command shown `whole`.
fn in_the_window(option: &Choice, whole: bool) -> bool {
    option.scope != ChoiceScope::Once || (option.kind == ChoiceKind::Allow && !whole)
}

/// The most of an ask's text that is looked through for a told value: an ask shows one line of it.
const LOOKED_THROUGH: usize = 8 * 1024;

/// **`line`, which an ask shows of `text`, as a client other than this window is shown it**: with
/// each value a chat told masked too ([`seen::found_for_a_phone`]).
///
/// It is a mask alone unless each told value `text` holds, as written and with its escapes read,
/// stands on `line` as it does there, and so is masked whole: one that was cut, put on one line or
/// written otherwise does not. A value this process read itself is masked in `line` already
/// ([`purlis_core::harness::model::Summary::of`]). What this window draws is not changed.
fn masked_for_a_client(line: &str, text: &str) -> String {
    let read = &text[..text.floor_char_boundary(LOOKED_THROUGH)];
    let stands = |text: &str| {
        let own = seen::found_in(text);
        seen::found_for_a_phone(text).into_iter().all(|span| {
            let held = &text[span.clone()];
            own.iter()
                .any(|own| own.start <= span.start && span.end <= own.end)
                || line.matches(held).count() >= text.matches(held).count()
        })
    };
    // Of a longer text, what is read has to be all that `line` can show of it.
    let reaches = read.len() == text.len()
        || read
            .split_whitespace()
            .map(|word| word.len() + 1)
            .sum::<usize>()
            > line.len();
    let plain = purlis_core::secretshape::unescaped(read);
    if !reaches || !stands(read) || plain.is_some_and(|plain| !stands(&plain)) {
        return forphone::MASK.to_owned();
    }
    let mut out = String::with_capacity(line.len());
    let mut at = 0;
    for span in seen::found_for_a_phone(line) {
        out.push_str(&line[at..span.start]);
        out.push_str(forphone::MASK);
        at = span.end;
    }
    out.push_str(&line[at..]);
    out
}

/// The label of `option`, the harness's words, masked and drawn inertly as the ask's own line is.
/// One that was cut as it was read names what the ask would do, which `action` says whole.
fn label_for_a_client(option: &Choice, action: &str) -> String {
    let label = option.label.as_str();
    let text = if label.ends_with('…') {
        action
    } else {
        label
    };
    masked_for_a_client(&crate::asking::said_inertly(label), text)
}

/// What `option` does, in purlis's words and none of the harness's.
fn label_of_its_kind(option: &Choice) -> &'static str {
    match (option.kind, option.scope) {
        (ChoiceKind::Allow, ChoiceScope::Once) => "Allow",
        (ChoiceKind::Allow, ChoiceScope::Session) => "Allow for this session",
        (ChoiceKind::Allow, ChoiceScope::Always) => "Always allow",
        (ChoiceKind::Reject, ChoiceScope::Once) => "Deny",
        (ChoiceKind::Reject, ChoiceScope::Session) => "Deny for this session",
        (ChoiceKind::Reject, ChoiceScope::Always) => "Always deny",
        (ChoiceKind::Cancel, _) => "Cancel the turn",
    }
}

/// Whether the ask's one line is the whole of the command it would run, as every client is shown
/// it: not cut, put on one line, masked or escaped.
fn shown_whole(raised: &Raised) -> bool {
    let said = raised.ask.action.said();
    matches!(raised.ask.action, Action::Command { .. })
        && raised.ask.summary.as_str() == said
        && crate::asking::said_inertly(&said) == said
        && seen::found_for_a_phone(&said).is_empty()
        && masked_for_a_client(&said, &said) == said
}

fn risk_said(risk: Risk) -> Option<&'static str> {
    match risk {
        Risk::Normal => None,
        Risk::ProtectedPush => Some("Pushes to a protected branch"),
        Risk::Delete => Some("Deletes something"),
        Risk::SecretUse => Some("Uses a secret"),
        Risk::ProductionHost => Some("Acts on a production host"),
    }
}

#[cfg(test)]
mod tests;
