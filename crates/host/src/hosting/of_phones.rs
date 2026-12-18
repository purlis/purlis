// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the host does for its paired phones** (#9758, ADR 0135 and 0136): what each is shown,
//! and each action of one, done once.
//!
//! Every rule a phone is held to is held here and in the book of asks, from the keys its link
//! proved and from what the host holds, never from what the phone says of itself.

use std::path::Path;
use std::sync::{Arc, PoisonError};

use purlis_client_protocol::{self as client, Act, Doing, Outcome, signed};
use purlis_session_protocol::asks::{AnswerOnce, AskOutcome, HeldAsk, OutcomeClass};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::PairingText;
use purlis_session_protocol::session::{self, Answer, ProgramKind, Pushed, Refusal, StartProgram};

use super::{AtWork, Hosting, StartedFrom, a_ulid, no_longer_paired, stopping_by};
use crate::asks::answers::{Known, Named};
use crate::asks::{By, age_of};
use crate::phones::route::Route;
use crate::phones::view::View;
use crate::phones::{Phones, from_hex};
use crate::recording::{Choice, NotWorkedOn, PhoneEvent, RemovedBy, Stopped};

/// What a host that pairs no phone says.
const PAIRS_NONE: &str = "this session host pairs no phone";

impl Hosting {
    /// **Keeps the phones paired with this machine** in `folder`, its purlis folder, as the
    /// machine whose device id is `home` (#9758). Set once, as the binary builds its host. A host
    /// given none pairs none and admits none, as a runner's.
    pub fn keeping_phones_in(self, folder: &Path, home: &str) -> Hosting {
        let _ = self
            .inner
            .phones
            .set(Arc::new(Phones::kept_in(folder, home)));
        self
    }

    pub(crate) fn phones(&self) -> Option<&Arc<Phones>> {
        self.inner.phones.get()
    }

    fn its_phones(&self) -> Result<&Arc<Phones>, Refusal> {
        self.phones().ok_or_else(|| Refusal {
            code: session::NOT_ALLOWED.into(),
            why: PAIRS_NONE.into(),
            data: None,
        })
    }

    /// The phones, and the route they come in on. Off the runtime: it looks at this machine's
    /// networks.
    pub(super) async fn phones_now(&self) -> Result<Answer, Refusal> {
        let phones = Arc::clone(self.its_phones()?);
        let route = self.route().cloned();
        let read = tokio::task::spawn_blocking(move || {
            let mut now = phones.now()?;
            if let Some(route) = route {
                now.route = Some(route.now()?);
                now.pairing = route.pairing().now();
            }
            Ok(now)
        })
        .await
        .unwrap_or_else(|why| Err(why.to_string()));
        let now = read.map_err(|why: String| Refusal {
            code: session::NOT_RECORDED.into(),
            why: format!("the paired phones could not be read: {why}"),
            data: None,
        })?;
        Ok(Answer::Phones(Box::new(now)))
    }

    /// The route of this host's phones, where its binary gave it one.
    pub(crate) fn route(&self) -> Option<&Arc<Route>> {
        self.inner.route.get()
    }

    pub(crate) fn set_the_route(&self, route: Arc<Route>) {
        let _ = self.inner.route.set(route);
    }

    fn its_route(&self) -> Result<&Arc<Route>, Refusal> {
        self.route().ok_or_else(|| Refusal {
            code: session::NOT_ALLOWED.into(),
            why: PAIRS_NONE.into(),
            data: None,
        })
    }

    /// **Turns the route on or off** as the person asks (#9759).
    pub(crate) async fn set_route(
        &self,
        on: bool,
        network: Option<String>,
        port: Option<u16>,
    ) -> Result<Answer, Refusal> {
        let route = Arc::clone(self.its_route()?);
        tokio::task::spawn_blocking(move || route.set(on, network.as_deref(), port))
            .await
            .unwrap_or_else(|why| Err(why.to_string()))
            .map_err(|why| Refusal {
                code: session::NOT_RECORDED.into(),
                why,
                data: None,
            })?;
        self.phones_changed();
        Ok(Answer::Done)
    }

    /// What the window's pairing is refused with, and `why`.
    fn pairs_not_now(why: String) -> Refusal {
        Refusal {
            code: session::NOT_STARTED.into(),
            why,
            data: None,
        }
    }

    /// **Makes a pairing code** (#9760), which ends the one before it.
    pub(crate) async fn pair_phone(&self) -> Result<Answer, Refusal> {
        let text = self
            .its_route()?
            .pairs_one()
            .await
            .map_err(Self::pairs_not_now)?;
        self.phones_changed();
        Ok(Answer::PairingCode(PairingText { text }))
    }

    /// **Pairs the phone that waits, where it shows `number`** (#9760): its record first, then it
    /// is told.
    pub(crate) async fn confirm_phone(&self, number: String) -> Result<Answer, Refusal> {
        let route = Arc::clone(self.its_route()?);
        let hosting = self.clone();
        let paired = tokio::task::spawn_blocking(move || {
            let paired = route.pairing().confirmed(&number, route.phones());
            if let Ok(device) = &paired {
                hosting.recorded(&PhoneEvent::Paired { device });
            }
            // A phone more, or no code any more: what it listens for may have changed.
            route.look_again();
            hosting.phones_changed();
            paired
        })
        .await
        .unwrap_or_else(|why| Err(why.to_string()));
        paired.map(|_| Answer::Done).map_err(Self::pairs_not_now)
    }

    /// **Ends the live code, or the pairing that waits** (#9760).
    pub(crate) fn cancel_pairing(&self) -> Result<Answer, Refusal> {
        let route = self.its_route()?;
        route.pairing().cancelled();
        route.look_again();
        self.phones_changed();
        Ok(Answer::Done)
    }

    /// **Takes the phone `device` out of those paired**: its record first, then its links, and
    /// only then is it answered. `scope` is who asked.
    pub(super) async fn remove_phone(
        &self,
        device: String,
        scope: Scope,
    ) -> Result<Answer, Refusal> {
        self.its_phones()?;
        let by = match scope {
            Scope::Terminal => RemovedBy::Terminal,
            _ => RemovedBy::Window,
        };
        match self.removed(device, by).await {
            Ok(()) => Ok(Answer::Done),
            Err(why) => Err(Refusal {
                code: session::NOT_RECORDED.into(),
                why: format!("the phone is still paired: {why}"),
                data: None,
            }),
        }
    }

    async fn removed(&self, device: String, by: RemovedBy) -> Result<(), String> {
        let phones = self.phones().cloned().ok_or(PAIRS_NONE)?;
        let hosting = self.clone();
        tokio::task::spawn_blocking(move || {
            if phones.remove(&device)? {
                hosting.recorded(&PhoneEvent::Removed {
                    device: &device,
                    by,
                });
                hosting.phones_changed();
                if let Some(route) = hosting.route() {
                    route.look_again();
                }
            }
            Ok(())
        })
        .await
        .map_err(|why| why.to_string())?
    }

    /// Writes `event` in the event log. One that cannot be written is said: what it tells of has
    /// been done, and the kept outcome names its phone all the same.
    pub(crate) fn recorded(&self, event: &PhoneEvent<'_>) {
        if let Err(why) = self.record().phone(event) {
            crate::say(&format!(
                "what a paired phone did was not written to the event log ({why})"
            ));
        }
    }

    /// Tells every link that reads the phones that something of them changed.
    pub(crate) fn phones_changed(&self) {
        let state = self.state();
        for one in state.subscribers.iter().filter(|one| one.phones) {
            let _ = one.told.try_send(Pushed::PhonesChanged {});
        }
    }

    /// Does `work` while the phone `device` is paired, under the lock its removal takes.
    pub(super) fn while_paired<T>(&self, device: &str, work: impl FnOnce() -> T) -> Option<T> {
        self.phones()?.while_paired(device, work)
    }

    /// The time the host tells its phones, and judges their actions by.
    pub(crate) fn phones_clock(&self) -> u64 {
        self.asks_now()
    }

    /// The id of the store of outcomes, which a phone's actions name.
    pub(crate) fn outcomes_store(&self) -> String {
        self.inner.answers.id()
    }

    /// What is told as the asks held here change.
    pub(crate) fn asks_woken(&self) -> tokio::sync::watch::Receiver<()> {
        self.state().asks.woken()
    }

    /// **Reads the phones' view** with `read`, brought to what this host holds now.
    pub(crate) fn phones_view<T>(&self, phones: &Phones, read: impl FnOnce(&View) -> T) -> T {
        let mut view = phones.view.lock().unwrap_or_else(PoisonError::into_inner);
        let listed = self.list(session::VERSION);
        let chats = {
            let mut started = phones
                .started
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            // A chat no longer listed is never listed again under its id.
            started.retain(|chat, _| listed.iter().any(|one| one.chat == *chat));
            listed
                .into_iter()
                .filter(|chat| chat.kind != Some(ProgramKind::Browser))
                .map(|chat| client::ChatShown {
                    action: started.get(&chat.chat).cloned(),
                    chat: chat.chat,
                    project: chat.project,
                    number: chat.number,
                    run: chat.run,
                    state: chat.state,
                })
                .collect()
        };
        {
            let state = self.state();
            let asks = state
                .asks
                .shown_to(Scope::Phone)
                .into_iter()
                .map(|(ask, left_out)| as_shown(ask, left_out))
                .collect();
            view.refreshed(chats, asks, |project, ask| {
                state.asks.answered_by(project, ask)
            });
        }
        read(&view)
    }

    /// **What the action `said` by the phone `device` comes to**, done at most once. `too_soon`
    /// says whether an ask of a digest was sent to that phone only just now. One refused before it
    /// is worked on is recorded as that, with none of what it said.
    pub(crate) async fn act_of_a_phone(
        &self,
        device: &str,
        said: serde_json::Value,
        too_soon: impl Fn(&str) -> bool,
    ) -> Outcome {
        let (act, bytes, unlocked) = match self.may_be_worked_on(device, said) {
            Ok(read) => read,
            Err((why, outcome)) => {
                let (hosting, device) = (self.clone(), device.to_owned());
                let _ = tokio::task::spawn_blocking(move || {
                    let Some(phones) = hosting.phones() else {
                        return;
                    };
                    if let Some(unwritten) = phones.writes_a_refusal(&device) {
                        hosting.recorded(&PhoneEvent::Refused {
                            device: &device,
                            why,
                            unwritten,
                        });
                    }
                })
                .await;
                return outcome;
            }
        };
        let by = By {
            scope: Scope::Phone,
            phone: Some(device.to_owned()),
            unlocked,
            too_soon: matches!(&act.doing, Doing::Answer { digest, .. } if too_soon(digest)),
        };
        let words = self
            .inner
            .answers
            .words(&[&by.word(), &crate::asks::answers::hex(&bytes)]);
        let action = act.action.clone();
        let outcome = self
            .worked_once(action, words, move |mut working, words| async move {
                let outcome = working.carry_an_act_through(&by, &act, &words).await;
                (working, outcome)
            })
            .await;
        self.for_a_phone(outcome)
    }

    /// **The action `said` by the phone `device`, where it may be worked on**: with the bytes it
    /// signs and whether its phone's signing key signed them; or why not, and what it comes to.
    fn may_be_worked_on(
        &self,
        device: &str,
        said: serde_json::Value,
    ) -> Result<(Act, Vec<u8>, bool), (NotWorkedOn, Outcome)> {
        let refused = |why, words: &str| {
            Err((
                why,
                Outcome::Refused {
                    why: words.to_owned(),
                },
            ))
        };
        let act = match client::read_act(said) {
            Ok(act) => act,
            Err(words) => return refused(NotWorkedOn::Unreadable, &words),
        };
        if !a_ulid(&act.action) {
            return refused(
                NotWorkedOn::NoId,
                "an action's id is a ULID its client made",
            );
        }
        if act.device != device {
            return refused(
                NotWorkedOn::AnotherPhone,
                "this action names another phone than the one that sent it",
            );
        }
        if act.store != self.outcomes_store() {
            return Err((NotWorkedOn::AnotherStore, Outcome::NotKnown {}));
        }
        let Some(phones) = self.phones() else {
            return refused(NotWorkedOn::NotPaired, PAIRS_NONE);
        };
        // Read now and not as the link began: a phone removed since has none.
        let Some(key) = phones.signing_key(device) else {
            return refused(NotWorkedOn::NotPaired, crate::phones::NO_LONGER_PAIRED);
        };
        let bytes = signed::bytes(phones.home(), &act);
        let unlocked = match &act.signature {
            None => false,
            Some(signature) => {
                if !from_hex(signature).is_some_and(|der| key.signed(&bytes, &der)) {
                    return refused(
                        NotWorkedOn::Signature,
                        "this action's signature is not this phone's for it",
                    );
                }
                true
            }
        };
        Ok((act, bytes, unlocked))
    }

    /// `outcome` in the client protocol's words.
    fn for_a_phone(&self, outcome: AskOutcome) -> Outcome {
        match outcome {
            AskOutcome::Done {} => Outcome::Done {},
            AskOutcome::KeptForTheRetry {} => Outcome::KeptForTheRetry {},
            AskOutcome::AnsweredElsewhere { by } => Outcome::AnsweredElsewhere { by },
            // As it is now, in the view this phone follows.
            AskOutcome::Changed { .. } => Outcome::Changed { ask: None },
            AskOutcome::Gone {} => Outcome::Gone {},
            AskOutcome::TooOld {} => Outcome::TooOld {},
            AskOutcome::Refused { why } => Outcome::Refused { why },
            AskOutcome::NotKnown {} | AskOutcome::Unknown {} => Outcome::NotKnown {},
        }
    }

    /// Stops the chat `chat` in its run `run`, while the phone `device` is paired.
    async fn stopped_by_a_phone(&self, device: &str, chat: &str, run: &str) -> AskOutcome {
        let running = self.while_paired(device, || {
            let state = self.state();
            let hosted = state
                .programs
                .get(chat)
                .filter(|hosted| !hosted.ended && hosted.run.as_deref() == Some(run))?;
            stopping_by(&hosted.stopping, Stopped::Operator);
            Some(Arc::clone(&hosted.running))
        });
        match running {
            None => no_longer_paired(),
            Some(None) => AskOutcome::Gone {},
            Some(Some(running)) => {
                let _ = tokio::task::spawn_blocking(move || running.stop()).await;
                AskOutcome::Done {}
            }
        }
    }

    /// **Starts a chat as `persona` in `workspace` of `project`**, as the action `action` of the
    /// phone `device` asks (#9764, ADR 0135 §4): composed here from those names alone, on the
    /// persona's own profile, and never from any program, launch or environment a phone names.
    /// Begun only while the phone is paired. Once begun the chat is the person's, and a removal
    /// of the phone leaves it running (ADR 0136 §8).
    async fn started_by_a_phone(
        &self,
        device: &str,
        action: &str,
        project: &str,
        workspace: &str,
        persona: &str,
    ) -> AskOutcome {
        if self.while_paired(device, || ()).is_none() {
            return no_longer_paired();
        }
        let start = StartProgram {
            workspace: Some(workspace.to_owned()),
            persona: Some(persona.to_owned()),
            ..StartProgram::of(project, ProgramKind::Harness)
        };
        match self.start(start, StartedFrom::Phone).await {
            Ok(Answer::ProgramStarted { program, .. }) => {
                if let Some(phones) = self.phones() {
                    phones
                        .started
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .insert(program, action.to_owned());
                }
                AskOutcome::Done {}
            }
            // A start answers nothing else; it started all the same.
            Ok(_) => AskOutcome::Done {},
            Err(refusal) => AskOutcome::Refused { why: refusal.why },
        }
    }
}

impl AtWork {
    /// **What a phone's `act` comes to**: its id is this call's alone to work on. Recorded with
    /// its phone once, as it is first decided.
    async fn carry_an_act_through(&mut self, by: &By, act: &Act, words: &str) -> AskOutcome {
        // Read before it is worked on: an ask that is answered is held no more.
        let choice = match &act.doing {
            Doing::Answer {
                project,
                ask,
                answer,
                ..
            } => self
                .hosting
                .state()
                .asks
                .allows(project, ask, answer)
                .map(|allows| if allows { Choice::Allow } else { Choice::Deny }),
            Doing::Stop { .. } => Some(Choice::Stop),
            _ => None,
        };
        let outcome = match &act.doing {
            Doing::Answer {
                project,
                chat,
                ask,
                digest,
                answer,
            } => {
                let once = AnswerOnce {
                    action: act.action.clone(),
                    store: act.store.clone(),
                    project: project.clone(),
                    digest: digest.clone(),
                    seen_at: act.seen_at,
                };
                self.carry_an_answer_through(by, &chat.to_string(), ask, answer, &once, words)
                    .await
            }
            _ => self.another_act_through(by, act, words).await,
        };
        if self.fresh
            && let Some(device) = by.phone.clone()
        {
            let (hosting, act, outcome) = (self.hosting.clone(), act.clone(), outcome.clone());
            let _ = tokio::task::spawn_blocking(move || {
                hosting.records_an_act(&device, &act, choice, &outcome);
            })
            .await;
        }
        outcome
    }

    /// What an action that answers no ask comes to: judged, its id written, done, and its outcome
    /// kept, as an answer's is.
    async fn another_act_through(&mut self, by: &By, act: &Act, words: &str) -> AskOutcome {
        let hosting = self.hosting.clone();
        let by_word = by.word();
        let named = Named {
            action: &act.action,
            by: &by_word,
            words,
        };
        match hosting.inner.answers.known(named) {
            Known::New => self.fresh = true,
            Known::Ended(outcome) => return outcome,
            Known::Begun => return AskOutcome::NotKnown {},
            Known::ForOthers => return super::another_answers_id(),
        }
        let now = hosting.asks_now();
        let judged = age_of(act.seen_at, now).and_then(|_| hosting.may_do(by, &act.doing));
        if let Err(outcome) = judged {
            self.keep(named, &outcome).await;
            return outcome;
        }
        let outcome = match self.begin(named, now).await {
            Ok(Ok(Known::New)) => {
                let device = by.phone.as_deref().unwrap_or_default();
                match &act.doing {
                    Doing::Stop { chat, run } => {
                        hosting.stopped_by_a_phone(device, chat, run).await
                    }
                    Doing::Start {
                        project,
                        workspace,
                        persona,
                    } => {
                        hosting
                            .started_by_a_phone(device, &act.action, project, workspace, persona)
                            .await
                    }
                    Doing::RemoveThisPhone {} => {
                        match hosting
                            .removed(device.to_owned(), RemovedBy::ThePhone)
                            .await
                        {
                            Ok(()) => AskOutcome::Done {},
                            Err(why) => AskOutcome::Refused { why },
                        }
                    }
                    // Refused before it began.
                    _ => not_from_a_phone_yet(),
                }
            }
            Ok(Ok(_)) | Err(_) => AskOutcome::NotKnown {},
            Ok(Err(why)) => {
                return AskOutcome::Refused {
                    why: format!("this action could not be written down first ({why})"),
                };
            }
        };
        self.keep(named, &outcome).await;
        outcome
    }
}

impl Hosting {
    /// Records what `act` of the phone `device` came to. One that did nothing counts among that
    /// phone's refusals, and one refused names only its kind and its choice.
    fn records_an_act(
        &self,
        device: &str,
        act: &Act,
        choice: Option<Choice>,
        outcome: &AskOutcome,
    ) {
        let unwritten = match outcome.class() {
            OutcomeClass::NothingDone => {
                match self
                    .phones()
                    .and_then(|phones| phones.writes_a_refusal(device))
                {
                    Some(unwritten) => unwritten,
                    None => return,
                }
            }
            OutcomeClass::Done | OutcomeClass::NotKnown => 0,
        };
        let on = match outcome {
            // What it names may be no id of this host's, but the phone's own words.
            AskOutcome::Refused { .. } | AskOutcome::Gone {} => None,
            _ => act.doing.names(),
        };
        self.recorded(&PhoneEvent::Did {
            device,
            action: &act.action,
            act: act.doing.kind(),
            on,
            choice,
            outcome,
            unwritten,
        });
    }

    /// Whether `by` may have `doing` done now, or what it comes to instead.
    fn may_do(&self, by: &By, doing: &Doing) -> Result<(), AskOutcome> {
        let refused = |why: &str| {
            Err(AskOutcome::Refused {
                why: why.to_owned(),
            })
        };
        // An answer's choice says whether it allows, and is judged with its ask.
        if doing.needs_the_unlock(true) && !by.unlocked {
            return refused("a phone does this only with its own unlock");
        }
        match doing {
            Doing::Stop { .. } | Doing::RemoveThisPhone {} => Ok(()),
            Doing::Start { .. } | Doing::StartAgain { .. } if self.is_stopped() => refused(
                "every chat is stopped, so none starts. Start them again on your computer first",
            ),
            Doing::Start { .. } => Ok(()),
            Doing::StartAgain { .. }
            | Doing::Send { .. }
            | Doing::Reply { .. }
            | Doing::Mark { .. }
            | Doing::Answer { .. } => Err(not_from_a_phone_yet()),
        }
    }
}

/// What an action comes to that this version of the host does not carry out.
fn not_from_a_phone_yet() -> AskOutcome {
    AskOutcome::Refused {
        why: "this version of purlis does not do this from a phone. Do it on your computer".into(),
    }
}

/// `ask` as a phone is shown it, where `left_out` says whether some answer is the window's alone.
fn as_shown(ask: HeldAsk, left_out: bool) -> client::AskShown {
    let shown = ask.shown;
    client::AskShown {
        project: ask.project,
        ask: shown.ask,
        chat: shown.chat,
        digest: ask.digest,
        chain: shown.chain,
        says: shown.says,
        choices: shown
            .choices
            .into_iter()
            .map(|choice| client::ChoiceShown {
                id: choice.id,
                label: choice.label,
                allows: choice.allows,
            })
            .collect(),
        answer_on_your_computer: left_out,
        risk: shown.risk,
        since: shown.since,
        expires: shown.expires,
        timed_out: shown.timed_out,
    }
}
