// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the host does for its paired phones** (#9758, ADR 0135 and 0136): what each is shown,
//! and each action of one, done once.
//!
//! Every rule a phone is held to is held here and in the book of asks, from the keys its link
//! proved and from what the host holds, never from what the phone says of itself.

use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::{Arc, PoisonError};
use std::time::{Duration, Instant};

use purlis_client_protocol::signed::PhoneKey;
use purlis_client_protocol::{self as client, Act, Doing, KeyIs, Outcome, Unlock, signed};
use purlis_session_protocol::asks::{AnswerOnce, AskOutcome, HeldAsk, OutcomeClass};
use purlis_session_protocol::auth::Scope;
use purlis_session_protocol::phones::{
    CHAT_STATES, ChatAbout, MOST_ABOUT_LINE_BYTES, MOST_ABOUT_NAME_BYTES, MOST_MESSAGE_BYTES,
    MessageToDeliver, PairingText, PhoneSummary,
};
use purlis_session_protocol::session::{self, Answer, ProgramKind, Pushed, Refusal};

use super::of_phone_starts::takes_a_start;
use super::{AtWork, HeldAt, Hosting, a_ulid, no_longer_paired, stopping_by};
use crate::asks::answers::{Known, Named};
use crate::asks::{By, age_of};
use crate::phones::route::Route;
use crate::phones::view::View;
use crate::phones::{NewKey, NotHeld, Phones, RanOut, from_hex, key_is, words_of};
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
            .set(Arc::new(Phones::kept_in(folder, home, self.phones_clock())));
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
        self.what_ran_out_ends().await;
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
            if let Ok(paired) = &paired {
                hosting.recorded(&PhoneEvent::Paired {
                    device: &paired.device,
                });
                if let Some(device) = &paired.replaced {
                    hosting.phone_forgotten(device);
                    hosting.recorded(&PhoneEvent::Removed {
                        device,
                        by: RemovedBy::PairedAgain,
                    });
                }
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

    /// **Settles the new key named `key` that the phone `device` waits with**, as the person
    /// presses (ADR 0136 as amended 2026-12-26, §4): written first, and only then answered. A press
    /// on a key that waits no more is refused, and changes nothing.
    pub(crate) async fn settle_phone_key(
        &self,
        device: String,
        key: String,
        use_it: bool,
    ) -> Result<Answer, Refusal> {
        let phones = Arc::clone(self.its_phones()?);
        let hosting = self.clone();
        let settled = tokio::task::spawn_blocking(move || {
            let settled = phones.settles(&device, &key, use_it, hosting.phones_clock())?;
            if settled {
                hosting.recorded(&PhoneEvent::KeySettled {
                    device: &device,
                    used: use_it,
                });
            }
            // Also where it was not: whoever pressed is looking at a list that is no longer so.
            hosting.phones_changed();
            Ok(settled)
        })
        .await
        .unwrap_or_else(|why| Err(why.to_string()));
        match settled {
            Ok(true) => Ok(Answer::Done),
            Ok(false) => Err(Refusal {
                code: session::NOT_STARTED.into(),
                why: "this phone no longer waits with that key, so nothing was changed".into(),
                data: None,
            }),
            Err(why) => Err(Refusal {
                code: session::NOT_RECORDED.into(),
                why: format!("nothing was changed: {why}"),
                data: None,
            }),
        }
    }

    /// **Deletes each old key past its last day and each new one that waited too long**, off the
    /// runtime, and records whose. Nothing waits on it: none is taken from that moment on, whether
    /// or not it is deleted yet.
    pub(crate) async fn what_ran_out_ends(&self) {
        let (Some(phones), now) = (self.phones().cloned(), self.phones_clock()) else {
            return;
        };
        if !phones.any_ran_out(now) {
            return;
        }
        let hosting = self.clone();
        let _ = tokio::task::spawn_blocking(move || {
            for ran_out in phones.ends_what_ran_out(now) {
                hosting.recorded(&match &ran_out {
                    RanOut::OldKey(device) => PhoneEvent::KeyPastItsDay { device },
                    RanOut::Wait(device) => PhoneEvent::KeyWaitOver { device },
                });
            }
            hosting.phones_changed();
        })
        .await;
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
        match self.removed(device, by, Phones::remove).await {
            Ok(()) => Ok(Answer::Done),
            Err(why) => Err(Refusal {
                code: session::NOT_RECORDED.into(),
                why: format!("the phone is still paired: {why}"),
                data: None,
            }),
        }
    }

    /// The phone `device`, taken out by `take`, is forgotten, recorded as removed by `by`, and
    /// told of.
    async fn removed(
        &self,
        device: String,
        by: RemovedBy,
        take: impl FnOnce(&Phones, &str) -> Result<bool, String> + Send + 'static,
    ) -> Result<(), String> {
        let phones = self.phones().cloned().ok_or(PAIRS_NONE)?;
        let hosting = self.clone();
        tokio::task::spawn_blocking(move || {
            if take(&phones, &device)? {
                hosting.phone_forgotten(&device);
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

    /// **Does `work` for the phone `by` names while it is paired and the key that signed is still
    /// taken**, under the lock its removal and its key's end take; or what it comes to instead.
    pub(super) fn while_signed<T>(
        &self,
        by: &By,
        work: impl FnOnce() -> T,
    ) -> Result<T, AskOutcome> {
        let (Some(phones), Some(device)) = (self.phones(), by.phone.as_deref()) else {
            return Err(no_longer_paired());
        };
        let (signed_by, now) = (by.signed_by.as_deref(), self.phones_clock());
        phones
            .while_held(device, signed_by, now, work)
            .map_err(not_held)
    }

    /// **Holds the approval key the phone gave until the person's press** (ADR 0136 as amended
    /// 2026-12-26, §4), where the new key signed for itself too: done means held.
    async fn given_an_approval_key(
        &self,
        by: &By,
        action: &str,
        key: &str,
        unlock: Unlock,
        proof: &str,
    ) -> AskOutcome {
        let (Some(phones), Some(device)) = (self.phones().cloned(), by.phone.clone()) else {
            return no_longer_paired();
        };
        let new = from_hex(key)
            .and_then(|key| PhoneKey::read(&key))
            .filter(|new| {
                let bytes = signed::approval_key_bytes(phones.home(), &device, action, new);
                from_hex(proof).is_some_and(|der| new.signed(&bytes, &der))
            });
        let Some(new) = new else {
            return AskOutcome::Refused {
                why: "this phone did not prove the new key it made, so it was not taken".into(),
            };
        };
        if !phones.may_give_a_key(&device) {
            return AskOutcome::Refused {
                why: "this phone made too many new keys in an hour. Wait, and try again".into(),
            };
        }
        let (signed_by, now) = (by.signed_by.clone(), self.phones_clock());
        let new = NewKey {
            key: crate::asks::answers::hex(&new.written()),
            unlock,
            given_at: now,
        };
        let held = tokio::task::spawn_blocking(move || {
            phones.waits_with(&device, signed_by.as_deref(), now, new)
        })
        .await;
        match held {
            Ok(Ok(Ok(()))) => {
                self.phones_changed();
                AskOutcome::Done {}
            }
            Ok(Ok(Err(why))) => AskOutcome::Refused { why },
            Ok(Err(why)) => not_held(why),
            Err(_) => AskOutcome::NotKnown {},
        }
    }

    /// **Forgets the key named `key` that the phone `device` says is gone**, durably. Done also
    /// where this host holds it no more: a late word ends no newer key.
    async fn an_approval_key_gone(&self, device: &str, key: &str) -> AskOutcome {
        let Some(phones) = self.phones().cloned() else {
            return no_longer_paired();
        };
        let (device, key) = (device.to_owned(), key.to_owned());
        let forgot = tokio::task::spawn_blocking(move || phones.forgets_a_key(&device, &key)).await;
        match forgot {
            Ok(Ok(_)) => {
                self.phones_changed();
                AskOutcome::Done {}
            }
            Ok(Err(why)) => AskOutcome::Refused { why },
            Err(_) => AskOutcome::NotKnown {},
        }
    }

    /// The time the host tells its phones, and judges their actions by.
    pub(crate) fn phones_clock(&self) -> u64 {
        self.asks_now()
    }

    /// That time in milliseconds, for a frame that says how old what is in it is.
    pub(crate) fn phones_clock_ms(&self) -> u64 {
        self.inner
            .asks_clock
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .now_ms()
    }

    /// Moves the phones' clock on by `secs`: for a test of what lapses.
    #[cfg(test)]
    pub(crate) fn phones_clock_moves_on(&self, secs: u64) {
        self.inner
            .asks_clock
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .moves_on(secs);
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
        // Where each chat is held, read before its channel is: that takes the host's state too.
        let places: HashMap<String, (HeldAt, u32)> = self
            .state()
            .programs
            .iter()
            .map(|(id, hosted)| (id.clone(), (hosted.at.clone(), hosted.number)))
            .collect();
        let epoch = view.epoch().to_owned();
        // What each window said its project's screens show (#9913).
        let (summaries, marks) = {
            let state = self.state();
            let summaries: HashMap<String, PhoneSummary> = listed
                .iter()
                .filter_map(|chat| {
                    let summary = state.phone_reads.summary_of(&chat.project)?;
                    Some((chat.project.clone(), summary.clone()))
                })
                .collect();
            let marks = state
                .phone_reads
                .marks(|project, ask| state.asks.holds(project, ask));
            (summaries, marks)
        };
        // The action of a phone that started each chat, where one did (#9914).
        let actions: HashMap<(String, u32), String> = {
            let state = self.state();
            listed
                .iter()
                .filter_map(|chat| {
                    let number = chat.number?;
                    let action = state.phone_starts.action_of(&chat.project, number)?;
                    Some(((chat.project.clone(), number), action.to_owned()))
                })
                .collect()
        };
        let mut finished = Vec::new();
        let listed: Vec<_> = listed
            .into_iter()
            .filter(|chat| chat.kind != Some(ProgramKind::Browser))
            .collect();
        // The id each chat is listed by, by its project and its number: what names the chat that
        // started another, and the chat that asks (#10098).
        let ids: HashMap<(String, u32), String> = listed
            .iter()
            .filter_map(|chat| Some(((chat.project.clone(), chat.number?), chat.chat.clone())))
            .collect();
        let chats = listed
            .into_iter()
            .map(|chat| {
                let summary = summaries.get(&chat.project);
                let about = summary.zip(chat.number).and_then(|(summary, number)| {
                    summary.about.iter().find(|one| one.chat == number)
                });
                let named = |number: u32| {
                    summary?
                        .chats
                        .iter()
                        .find(|one| one.chat == number)
                        .map(|one| clipped(&one.name, MOST_ABOUT_NAME_BYTES))
                };
                if let (Some(summary), Some(number)) = (summary, chat.number)
                    && chat.state != "ended"
                    && let Some(done) = summary.finished.iter().find(|one| one.chat == number)
                {
                    finished.push(client::FinishedShown {
                        chat: chat.chat.clone(),
                        says: done.says.clone(),
                        at: done.at,
                    });
                }
                let shown = client::ChatShown {
                    action: chat
                        .number
                        .and_then(|number| actions.get(&(chat.project.clone(), number)).cloned()),
                    turn: places
                        .get(&chat.chat)
                        .and_then(|(at, number)| self.turns_begun(at, *number))
                        .map(|turns| turn_word(&epoch, turns)),
                    name: chat.number.and_then(named),
                    project_name: summary
                        .and_then(|summary| summary.name.as_deref())
                        .map(|name| clipped(name, MOST_ABOUT_NAME_BYTES)),
                    chat: chat.chat,
                    project: chat.project,
                    number: chat.number,
                    run: chat.run,
                    state: chat.state,
                    ..client::ChatShown::default()
                };
                match about {
                    Some(about) => as_told(shown, about, &ids),
                    None => shown,
                }
            })
            .collect();
        {
            let state = self.state();
            let asks: Vec<client::AskShown> = state
                .asks
                .shown_to(Scope::Phone)
                .into_iter()
                .map(|(ask, left_out)| as_shown(ask, left_out, &ids))
                .collect();
            let chats = most_shown(chats, &asks, MOST_CHATS_SHOWN);
            // Finished work of a chat that is not sent would open nothing.
            let shown: HashSet<&str> = chats.iter().map(|chat| chat.chat.as_str()).collect();
            finished.retain(|one| shown.contains(one.chat.as_str()));
            let stopped = self.is_stopped();
            let projects = state
                .phone_reads
                .projects(|project| !stopped && takes_a_start(&state, project));
            view.refreshed(chats, asks, finished, marks, projects, |project, ask| {
                state.asks.answered_by(project, ask)
            });
        }
        read(&view)
    }

    /// **What the action `said` by the phone `device` comes to**, done at most once. `too_soon`
    /// says whether an ask of a digest was sent to that phone only just now. One refused before it
    /// is worked on is recorded as that, with none of what it said. `kept` is told as the action is on
    /// disk, before it is done, and never of one refused before that.
    pub(crate) async fn act_of_a_phone(
        &self,
        device: &str,
        said: serde_json::Value,
        too_soon: impl Fn(&str) -> bool,
        kept: tokio::sync::oneshot::Sender<()>,
    ) -> Outcome {
        self.what_ran_out_ends().await;
        let read = match self.may_be_worked_on(device, said) {
            Ok(read) => read,
            Err((None, outcome)) => return outcome,
            Err((Some(why), outcome)) => {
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
        let MayBeWorkedOn {
            act,
            bytes,
            signed_by,
        } = read;
        let by = By {
            scope: Scope::Phone,
            phone: Some(device.to_owned()),
            signed_by,
            too_soon: matches!(&act.doing, Doing::Answer { digest, .. } if too_soon(digest)),
        };
        let words = self.words_of_a_phones(&by, &bytes);
        let action = act.action.clone();
        let outcome = self
            .worked_once(
                action,
                words,
                Some(kept),
                move |mut working, words| async move {
                    let outcome = working.carry_an_act_through(&by, &act, &words).await;
                    (working, outcome)
                },
            )
            .await;
        self.for_a_phone(outcome)
    }

    /// What an action of the phone `by`, whose signed bytes are `bytes`, is known again by.
    fn words_of_a_phones(&self, by: &By, bytes: &[u8]) -> String {
        self.inner
            .answers
            .words(&[&by.word(), &crate::asks::answers::hex(bytes)])
    }

    /// What `act` of the phone `device` came to when it was worked on before, where it was. Its
    /// phone may ask again once the key that signed it is taken no more, and nothing is done for it.
    fn came_to_before(&self, device: &str, act: &Act, bytes: &[u8]) -> Option<Outcome> {
        let by = By {
            phone: Some(device.to_owned()),
            ..By::scope(Scope::Phone)
        };
        let known = self.inner.answers.known(Named {
            action: &act.action,
            by: &by.word(),
            words: &self.words_of_a_phones(&by, bytes),
        });
        match known {
            Known::Ended(outcome) => Some(self.for_a_phone(outcome)),
            Known::Begun => Some(Outcome::NotKnown {}),
            Known::New | Known::ForOthers => None,
        }
    }

    /// **The action `said` by the phone `device`, where it may be worked on**: with the bytes it
    /// signs and the key of its phone's that signed them; or why not, and what it comes to. The
    /// reason is none where the action was worked on before, which is no refusal.
    fn may_be_worked_on(
        &self,
        device: &str,
        said: serde_json::Value,
    ) -> Result<MayBeWorkedOn, (Option<NotWorkedOn>, Outcome)> {
        let refused = |why, words: &str| {
            Err((
                Some(why),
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
            return Err((Some(NotWorkedOn::AnotherStore), Outcome::NotKnown {}));
        }
        let Some(phones) = self.phones() else {
            return refused(NotWorkedOn::NotPaired, PAIRS_NONE);
        };
        // Read now and not as the link began: a phone removed since has none.
        let key = match phones.signing_key(device, self.phones_clock()) {
            Err(NotHeld::NotPaired) => {
                return refused(NotWorkedOn::NotPaired, crate::phones::NO_LONGER_PAIRED);
            }
            Err(NotHeld::Key(is)) => Err(is),
            Ok(key) => Ok(key),
        };
        let bytes = signed::bytes(phones.home(), &act);
        let Some(signature) = &act.signature else {
            return Ok(MayBeWorkedOn::unsigned(act, bytes));
        };
        let is = match key {
            Ok(key) if from_hex(signature).is_some_and(|der| key.key.signed(&bytes, &der)) => {
                return Ok(MayBeWorkedOn {
                    act,
                    bytes,
                    signed_by: Some(key.written),
                });
            }
            Ok(key) if !key.is_approval => {
                return refused(
                    NotWorkedOn::Signature,
                    "this action's signature is not this phone's for it",
                );
            }
            Ok(_) => KeyIs::Retired,
            // What needs no signature is done without one.
            Err(_) if !act.doing.needs_the_unlock(true) => {
                return Ok(MayBeWorkedOn::unsigned(act, bytes));
            }
            Err(is) => is,
        };
        if let Some(outcome) = self.came_to_before(device, &act, &bytes) {
            return Err((None, outcome));
        }
        let why = match is {
            KeyIs::Missing => NotWorkedOn::NoKey,
            KeyIs::Retired => NotWorkedOn::RetiredKey,
            KeyIs::PastItsDay => NotWorkedOn::KeyPastItsDay,
        };
        Err((Some(why), no_approval_key(is)))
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
            AskOutcome::Refused { why } => match key_is(&why) {
                Some(is) => no_approval_key(is),
                None => Outcome::Refused { why },
            },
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

    /// How many turns chat `number` of the project held `at` has begun, by its own hooks: none
    /// where its channel counts none.
    fn turns_begun(&self, at: &HeldAt, number: u32) -> Option<u64> {
        self.channel(at)?.turns_begun(number)
    }

    /// **Hands a message the phone `device` sent chat `chat` to the window that holds it**
    /// (#9764, ADR 0135 §4): only to the run the phone saw, only where the chat has begun no turn
    /// since `last_turn`, and never where the chat waits on an ask, which a message never
    /// answers. Done once the window keeps it for the chat's next turn: the chat is handed it, as
    /// data from the person, by its own hook. Nothing of it is typed.
    async fn sent_by_a_phone(
        &self,
        by: &By,
        chat: &str,
        run: &str,
        last_turn: &str,
        words: &str,
        action: &str,
    ) -> AskOutcome {
        let refused = |why: &str| AskOutcome::Refused {
            why: why.to_owned(),
        };
        if let Err(why) = a_message_that_fits(words) {
            return refused(&format!("{why}, so nothing was sent"));
        }
        let place = self
            .state()
            .programs
            .get(chat)
            .filter(|hosted| !hosted.ended && hosted.run.as_deref() == Some(run))
            .map(|hosted| (hosted.at.clone(), hosted.number, hosted.kind));
        let Some((at, number, kind)) = place else {
            return AskOutcome::Gone {};
        };
        if kind != ProgramKind::Harness {
            return refused("only a chat takes a message, and this is no chat");
        }
        let (Some(turns), Some(phones)) = (self.turns_begun(&at, number), self.phones()) else {
            return refused(
                "purlis hears no turns of this chat, so it takes no message from a phone. Send \
                 it on your computer",
            );
        };
        let epoch = phones
            .view
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .epoch()
            .to_owned();
        let turn = turn_word(&epoch, turns);
        if turn != last_turn {
            return AskOutcome::Changed { ask: None };
        }
        let device = by.phone.as_deref().unwrap_or_default();
        let handed = self.while_signed(by, || {
            let mut state = self.state();
            let state = &mut *state;
            if state.deliveries.in_doubt(chat, &turn, Instant::now()) {
                return Err(refused(
                    "the last message to this chat may still reach it, so this one was not sent. \
                     Look at the chat before you send it again",
                ));
            }
            if state.asks.waits_on(&at.project, number) {
                return Err(refused(
                    "this chat waits on a question, and a message never answers one. Answer it \
                     first",
                ));
            }
            let holders: Vec<u64> = state
                .projects
                .get(&at)
                .map(|held| held.links.keys().copied().collect())
                .unwrap_or_default();
            // The newest subscription first: a window that linked again since holds the chat now,
            // and a subscription whose link has gone is never handed it.
            let windows: Vec<(u64, tokio::sync::mpsc::Sender<Pushed>)> = state
                .subscribers
                .iter()
                .rev()
                .filter(|one| one.delivers && holders.contains(&one.link) && !one.told.is_closed())
                .map(|one| (one.link, one.told.clone()))
                .collect();
            for (link, told) in windows {
                let (question, ended) = state.deliveries.ask(link, chat, &turn);
                let pushed = Pushed::DeliverMessage(MessageToDeliver {
                    question,
                    project: at.project.clone(),
                    chat: number,
                    program: chat.to_owned(),
                    run: run.to_owned(),
                    by: format!("{}:{device}", Scope::Phone.word()),
                    words: words.to_owned(),
                    action: Some(action.to_owned()),
                });
                if told.try_send(pushed).is_ok() {
                    return Ok((question, ended));
                }
                state.deliveries.forget(question);
            }
            Err(refused(
                "no purlis window that holds this chat's project could be reached, so nothing \
                 was sent. Open the project on your computer",
            ))
        });
        let (question, ended) = match handed {
            Err(outcome) | Ok(Err(outcome)) => return outcome,
            Ok(Ok(handed)) => handed,
        };
        match tokio::time::timeout(crate::asks::CARRIED_WITHIN, ended).await {
            Ok(Ok(outcome)) => outcome,
            Ok(Err(_)) | Err(_) => {
                self.state().deliveries.not_known(question, Instant::now());
                AskOutcome::NotKnown {}
            }
        }
    }
}

/// An action of a phone's that may be worked on.
struct MayBeWorkedOn {
    act: Act,
    /// What its phone signs of it.
    bytes: Vec<u8>,
    /// The key of its phone's that signed them, where one did.
    signed_by: Option<String>,
}

impl MayBeWorkedOn {
    fn unsigned(act: Act, bytes: Vec<u8>) -> Self {
        Self {
            act,
            bytes,
            signed_by: None,
        }
    }
}

/// What a phone is told whose record no longer has what its action needs.
fn words_not_held(why: NotHeld) -> &'static str {
    match why {
        NotHeld::NotPaired => crate::phones::NO_LONGER_PAIRED,
        NotHeld::Key(is) => words_of(is),
    }
}

/// What an action comes to whose phone's record no longer has what it needs.
fn not_held(why: NotHeld) -> AskOutcome {
    AskOutcome::Refused {
        why: words_not_held(why).to_owned(),
    }
}

/// What an action comes to that needs a key this host does not take, as it `is`.
fn no_approval_key(is: KeyIs) -> Outcome {
    Outcome::NoApprovalKey {
        is,
        why: words_of(is).to_owned(),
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
                    Doing::Send {
                        chat,
                        run,
                        last_turn,
                        words,
                    } => {
                        hosting
                            .sent_by_a_phone(by, chat, run, last_turn, words, &act.action)
                            .await
                    }
                    Doing::StartChat { project, words } => {
                        hosting
                            .started_by_a_phone(by, &act.action, project, words)
                            .await
                    }
                    Doing::Mark {
                        project,
                        item,
                        digest,
                        mark,
                    } => {
                        hosting
                            .marked_by_a_phone(device, project, item, digest, mark)
                            .await
                    }
                    Doing::RemoveThisPhone {} => {
                        let (signed_by, now) = (by.signed_by.clone(), hosting.phones_clock());
                        let take = move |phones: &Phones, device: &str| {
                            phones
                                .remove_itself(device, signed_by.as_deref(), now)
                                .unwrap_or_else(|why| Err(words_not_held(why).to_owned()))
                        };
                        match hosting
                            .removed(device.to_owned(), RemovedBy::ThePhone, take)
                            .await
                        {
                            Ok(()) => AskOutcome::Done {},
                            Err(why) => AskOutcome::Refused { why },
                        }
                    }
                    Doing::UseApprovalKey { key, unlock, proof } => {
                        hosting
                            .given_an_approval_key(by, &act.action, key, *unlock, proof)
                            .await
                    }
                    Doing::ApprovalKeyGone { key } => {
                        hosting.an_approval_key_gone(device, key).await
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
        // A start names no chat: the one it started is on its record.
        let started = matches!(act.doing, Doing::StartChat { .. })
            .then(|| self.started_as(&act.action))
            .flatten();
        self.recorded(&PhoneEvent::Did {
            device,
            action: &act.action,
            act: act.doing.kind(),
            on: started.as_deref().or(on),
            unnamed: started.is_none()
                && matches!(act.doing, Doing::StartChat { .. })
                && *outcome == AskOutcome::Done {},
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
        if doing.needs_the_unlock(true) && !by.unlocked() {
            return refused("a phone does this only with its own unlock");
        }
        match doing {
            // Seen or snoozed, and nothing wider: it only takes an ask out of sight (#9757).
            Doing::Stop { .. } | Doing::RemoveThisPhone {} | Doing::Mark { .. } => Ok(()),
            // Started by a window, by its own gates (#9914).
            Doing::Send { .. } | Doing::StartChat { .. } => Ok(()),
            // A key it gives waits for the person's press, and one it says is gone is forgotten.
            Doing::UseApprovalKey { .. } | Doing::ApprovalKeyGone { .. } => Ok(()),
            // A start that names its persona is not done from a phone at all, stopped or not:
            // nothing says it would be once every chat starts again.
            Doing::Start { .. }
            | Doing::StartAgain { .. }
            | Doing::Reply { .. }
            | Doing::Answer { .. } => Err(not_from_a_phone_yet()),
        }
    }
}

/// **The messages from phones handed to a window and not yet said of** (#9764): each by the
/// question it was pushed as, with the window's link it went to, which alone says its end, and
/// the chat and turn it was sent at.
///
/// **One whose end is not known keeps its chat from another** until that chat begins a turn, or
/// for [`IN_DOUBT_FOR`]: its window may hand it over yet, and a second sent meanwhile would reach
/// the chat as well.
#[derive(Default)]
pub(super) struct Deliveries {
    asked: u64,
    waiting: HashMap<u64, Waiting>,
    /// By the chat's id in this host: the turn a message whose end is not known was sent at,
    /// and when its end stopped being waited for.
    in_doubt: HashMap<String, (String, Instant)>,
}

/// A message handed to a window, waiting for that window to say its end.
struct Waiting {
    link: u64,
    chat: String,
    turn: String,
    tell: tokio::sync::oneshot::Sender<AskOutcome>,
}

/// **How long a message whose end is not known may still reach its chat**: past the longest a
/// window holds one, the 15 seconds it waits for the chat's hook and then the minute a line it
/// typed is given to start its turn, after which the window takes it back.
pub(super) const IN_DOUBT_FOR: Duration = Duration::from_secs(120);

impl Deliveries {
    /// A new question for a message to chat `chat` at turn `turn`, handed to the window's link
    /// `link`, and what its end is told on.
    fn ask(
        &mut self,
        link: u64,
        chat: &str,
        turn: &str,
    ) -> (u64, tokio::sync::oneshot::Receiver<AskOutcome>) {
        self.asked += 1;
        let (tell, told) = tokio::sync::oneshot::channel();
        self.waiting.insert(
            self.asked,
            Waiting {
                link,
                chat: chat.to_owned(),
                turn: turn.to_owned(),
                tell,
            },
        );
        (self.asked, told)
    }

    /// The window's link `link` said `question` came to `outcome`. A link that was not handed
    /// it says nothing of it.
    ///
    /// **A window that says it does not know the end leaves the chat in doubt**, as a wait that
    /// ran out does: the message may reach the chat yet.
    pub(super) fn said(&mut self, link: u64, question: u64, outcome: AskOutcome) {
        if self
            .waiting
            .get(&question)
            .is_some_and(|waiting| waiting.link == link)
            && let Some(waiting) = self.waiting.remove(&question)
        {
            if matches!(outcome, AskOutcome::NotKnown {}) {
                self.in_doubt
                    .insert(waiting.chat.clone(), (waiting.turn.clone(), Instant::now()));
            }
            let _ = waiting.tell.send(outcome);
        }
    }

    /// Nobody waits for `question` any more: it was never handed over.
    fn forget(&mut self, question: u64) {
        self.waiting.remove(&question);
    }

    /// `question` was waited for as long as it is, and its end is not known: its chat is in
    /// doubt from `now`.
    fn not_known(&mut self, question: u64, now: Instant) {
        if let Some(waiting) = self.waiting.remove(&question) {
            self.in_doubt.insert(waiting.chat, (waiting.turn, now));
        }
    }

    /// The link `link` ended: what it was handed and did not say the end of is not known, and
    /// its chat is in doubt.
    pub(super) fn link_gone(&mut self, link: u64) {
        let now = Instant::now();
        let gone: Vec<u64> = self
            .waiting
            .iter()
            .filter(|(_, waiting)| waiting.link == link)
            .map(|(question, _)| *question)
            .collect();
        for question in gone {
            self.not_known(question, now);
        }
    }

    /// Whether a message to chat `chat` at turn `turn` may still reach it unknown to this host:
    /// one whose end is not known was sent at that same turn, within [`IN_DOUBT_FOR`] of `now`.
    pub(super) fn in_doubt(&mut self, chat: &str, turn: &str, now: Instant) -> bool {
        self.in_doubt
            .retain(|_, (_, since)| now.saturating_duration_since(*since) < IN_DOUBT_FOR);
        self.in_doubt
            .get(chat)
            .is_some_and(|(sent_at, _)| sent_at == turn)
    }
}

/// How a phone is shown the turns chat has begun in the life `epoch` of the host: a host started
/// again counts from none, and no turn of one life is ever taken for a turn of another.
fn turn_word(epoch: &str, turns: u64) -> String {
    format!("{epoch}.{turns}")
}

/// `words`, where a phone may send them as a message, or why not: some words, at most
/// [`MOST_MESSAGE_BYTES`], and no control character but a line's end.
pub(super) fn a_message_that_fits(words: &str) -> Result<(), &'static str> {
    if words.trim().is_empty() {
        return Err("the message is empty");
    }
    if words.len() > MOST_MESSAGE_BYTES {
        return Err("the message is longer than a chat is sent at once");
    }
    if words
        .chars()
        .any(|c| (c.is_control() && c != '\n') || reorders_or_breaks(c))
    {
        return Err("the message holds a character a chat is not sent");
    }
    Ok(())
}

/// **Whether `c` changes how the words around it are shown without being one**: a mark that
/// sets or ends a direction of text, which can show words in another order than the chat reads
/// them, or a line or paragraph separator, which breaks a line where no line's end is.
fn reorders_or_breaks(c: char) -> bool {
    matches!(
        c,
        '\u{061C}'
            | '\u{200E}'
            | '\u{200F}'
            | '\u{202A}'..='\u{202E}'
            | '\u{2066}'..='\u{2069}'
            | '\u{2028}'
            | '\u{2029}'
    )
}

/// What an action comes to that this version of the host does not carry out.
fn not_from_a_phone_yet() -> AskOutcome {
    AskOutcome::Refused {
        why: "this version of purlis does not do this from a phone. Do it on your computer".into(),
    }
}

/// **`shown`, with what its window said a phone's Chats tab shows of it** (#10098): the chat
/// that started it by the id `ids` lists it by, where it is listed. What a window says is held
/// to what a phone is promised (#10130): a Chat state only as one of the eight words, every
/// name and line clipped, and a filed workspace name too long to be one not passed on at all,
/// since a clipped one would name another.
fn as_told(
    shown: client::ChatShown,
    about: &ChatAbout,
    ids: &HashMap<(String, u32), String>,
) -> client::ChatShown {
    let parent = about
        .parent
        .and_then(|number| ids.get(&(shown.project.clone(), number)).cloned());
    let name = |name: &Option<String>| {
        name.as_deref()
            .map(|name| clipped(name, MOST_ABOUT_NAME_BYTES))
    };
    client::ChatShown {
        workspace: about
            .workspace
            .clone()
            .filter(|name| name.len() <= MOST_ABOUT_NAME_BYTES),
        workspace_name: name(&about.workspace_name),
        parent,
        kind: Some(if about.task { "task" } else { "chat" }.to_owned()),
        chat_state: about
            .chat_state
            .clone()
            .filter(|state| CHAT_STATES.contains(&state.as_str())),
        last: about.last,
        line: about
            .line
            .as_deref()
            .map(|line| clipped(line, MOST_ABOUT_LINE_BYTES)),
        persona: name(&about.persona),
        harness: name(&about.harness),
        branch: name(&about.branch),
        changed: about.changed.as_ref().map(|changed| client::ChangedShown {
            files: changed.files,
            added: changed.added,
            removed: changed.removed,
        }),
        ..shown
    }
}

/// The most chats a phone is shown, so a snapshot of them always fits in one frame
/// (`docs/phone-app-design.md`, "The whole tree", Bounds).
const MOST_CHATS_SHOWN: usize = 500;

/// **At most `most` of `chats`** (#9915): first each that waits for the person, by its Chat state or
/// by one of `asks`, may be stuck or failed, then what last did something. A chat its window has
/// said nothing of yet is one just started. None is shown without every chat above it, so a task
/// is never cut off from the chat that started it: where those do not fit, neither does it.
fn most_shown(
    chats: Vec<client::ChatShown>,
    asks: &[client::AskShown],
    most: usize,
) -> Vec<client::ChatShown> {
    if chats.len() <= most {
        return chats;
    }
    let asking: HashSet<&str> = asks
        .iter()
        .filter_map(|ask| ask.ask_chat.as_deref())
        .collect();
    let of: HashMap<&str, &client::ChatShown> = chats
        .iter()
        .map(|chat| (chat.chat.as_str(), chat))
        .collect();
    let is_pressing = |chat: &client::ChatShown| {
        asking.contains(chat.chat.as_str())
            || matches!(
                chat.chat_state.as_deref(),
                Some("needs" | "stuck" | "failed")
            )
    };
    let mut in_order: Vec<&client::ChatShown> = chats.iter().collect();
    in_order.sort_by_key(|chat| Reverse((is_pressing(chat), chat.last.unwrap_or(u64::MAX))));
    let mut kept: HashSet<String> = HashSet::new();
    for chat in in_order {
        // It and each chat above it not kept yet. One met twice is a loop, and ends it.
        let mut with: Vec<&str> = Vec::new();
        let mut at = Some(chat);
        while let Some(one) = at
            && !kept.contains(&one.chat)
            && !with.contains(&one.chat.as_str())
        {
            with.push(&one.chat);
            at = one
                .parent
                .as_deref()
                .and_then(|parent| of.get(parent).copied());
        }
        if kept.len() + with.len() <= most {
            kept.extend(with.into_iter().map(str::to_owned));
        }
        if kept.len() == most {
            break;
        }
    }
    chats
        .into_iter()
        .filter(|chat| kept.contains(&chat.chat))
        .collect()
}

/// **`said`, at most `most` bytes**: cut at a character's edge and ended with an ellipsis where
/// it is longer.
pub(super) fn clipped(said: &str, most: usize) -> String {
    const MORE: &str = "…";
    if said.len() <= most {
        return said.to_owned();
    }
    let mut end = most.saturating_sub(MORE.len());
    while !said.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}{MORE}", &said[..end])
}

/// `ask` as a phone is shown it, where `left_out` says whether some answer is the window's alone,
/// and the chat that asks by the id `ids` lists it by.
fn as_shown(
    ask: HeldAsk,
    left_out: bool,
    ids: &HashMap<(String, u32), String>,
) -> client::AskShown {
    let shown = ask.shown;
    client::AskShown {
        ask_chat: ids.get(&(ask.project.clone(), shown.chat)).cloned(),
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

#[cfg(test)]
mod deliveries_tests {
    use super::*;

    /// **A message whose window's link went keeps its chat from a second** at the turn it was
    /// sent at (#9764): that window may hand it over yet. Not at a later turn, not to another
    /// chat, and not once it could no longer arrive.
    #[test]
    fn a_message_whose_link_went_keeps_its_chat_from_another_at_that_turn_for_a_while() {
        let mut deliveries = Deliveries::default();
        let (_question, _ended) = deliveries.ask(7, "chat-a", "e.3");
        let now = Instant::now();
        assert!(
            !deliveries.in_doubt("chat-a", "e.3", now),
            "still waited for"
        );

        deliveries.link_gone(7);

        assert!(deliveries.in_doubt("chat-a", "e.3", now));
        assert!(
            !deliveries.in_doubt("chat-a", "e.4", now),
            "a turn has begun since"
        );
        assert!(!deliveries.in_doubt("chat-b", "e.3", now));
        let past = Instant::now() + IN_DOUBT_FOR;
        assert!(!deliveries.in_doubt("chat-a", "e.3", past));
    }

    /// **A message whose window said its end is not known keeps its chat from a second** at the
    /// turn it was sent at (#9764), as one whose link went does.
    #[test]
    fn a_message_whose_window_does_not_know_its_end_keeps_its_chat_from_another() {
        let mut deliveries = Deliveries::default();
        let (question, _ended) = deliveries.ask(7, "chat-a", "e.3");

        deliveries.said(7, question, AskOutcome::NotKnown {});

        let now = Instant::now();
        assert!(deliveries.in_doubt("chat-a", "e.3", now));
        assert!(!deliveries.in_doubt("chat-a", "e.4", now));
    }

    /// One the window said the end of, or that was never handed over, leaves its chat free.
    #[test]
    fn a_message_whose_end_was_said_or_that_was_never_handed_leaves_its_chat_free() {
        let mut deliveries = Deliveries::default();
        let (question, _ended) = deliveries.ask(7, "chat-a", "e.3");
        deliveries.said(7, question, AskOutcome::Done {});
        let (question, _ended) = deliveries.ask(7, "chat-b", "e.3");
        deliveries.forget(question);

        deliveries.link_gone(7);

        assert!(!deliveries.in_doubt("chat-a", "e.3", Instant::now()));
        assert!(!deliveries.in_doubt("chat-b", "e.3", Instant::now()));
    }
}

#[cfg(test)]
mod most_shown_tests {
    use super::*;

    /// Chat `chat`, last heard of at `last`, in `state`, started by `parent`.
    fn a_chat(
        chat: &str,
        last: Option<u64>,
        state: &str,
        parent: Option<&str>,
    ) -> client::ChatShown {
        client::ChatShown {
            chat: chat.into(),
            last,
            chat_state: Some(state.into()),
            parent: parent.map(Into::into),
            ..client::ChatShown::default()
        }
    }

    fn an_ask_of(chat: &str) -> client::AskShown {
        serde_json::from_value(serde_json::json!({
            "project": "p", "ask": "a", "chat": 1, "digest": "d", "says": "s", "ask_chat": chat,
        }))
        .expect("an ask")
    }

    fn shown(chats: Vec<client::ChatShown>, asks: &[client::AskShown], most: usize) -> Vec<String> {
        let mut shown: Vec<String> = most_shown(chats, asks, most)
            .into_iter()
            .map(|chat| chat.chat)
            .collect();
        shown.sort();
        shown
    }

    #[test]
    fn every_chat_is_shown_while_there_are_no_more_than_the_most() {
        let chats = vec![
            a_chat("a", Some(1), "idle", None),
            a_chat("b", Some(2), "idle", None),
        ];

        assert_eq!(shown(chats, &[], 2), ["a", "b"]);
    }

    #[test]
    fn past_the_most_what_waits_is_stuck_or_failed_stays_with_every_chat_above_it() {
        let chats = vec![
            a_chat("top", Some(1), "waiting", None),
            a_chat("middle", Some(1), "waiting", Some("top")),
            a_chat("deep", Some(1), "needs", Some("middle")),
            a_chat("failed", Some(2), "failed", None),
            a_chat("stuck", Some(2), "stuck", None),
            a_chat("asks", Some(1), "idle", None),
            a_chat("new", Some(90), "idle", None),
            a_chat("newer", Some(91), "working", None),
        ];

        assert_eq!(
            shown(chats, &[an_ask_of("asks")], 7),
            ["asks", "deep", "failed", "middle", "newer", "stuck", "top"]
        );
    }

    #[test]
    fn past_the_most_a_task_is_never_shown_without_the_chats_above_it() {
        let chats = vec![
            a_chat("top", Some(1), "idle", None),
            a_chat("task", Some(90), "idle", Some("top")),
            a_chat("alone", Some(50), "idle", None),
        ];

        assert_eq!(shown(chats.clone(), &[], 1), ["alone"]);
        assert_eq!(shown(chats, &[], 2), ["task", "top"]);
    }

    #[test]
    fn past_the_most_a_chat_its_window_has_said_nothing_of_yet_is_taken_as_new() {
        let chats = vec![
            a_chat("old", Some(1), "idle", None),
            a_chat("started", None, "working", None),
        ];

        assert_eq!(shown(chats, &[], 1), ["started"]);
    }

    #[test]
    fn a_loop_of_starters_ends() {
        let chats = vec![
            a_chat("x", Some(1), "needs", Some("y")),
            a_chat("y", Some(1), "idle", Some("x")),
            a_chat("z", Some(9), "idle", None),
        ];

        assert_eq!(shown(chats, &[], 2), ["x", "y"]);
    }
}
