// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Held forge acts, in the app** (one login F2; ADR 0128 D8; `purlis_core::heldact`).
//!
//! A chat holds no forge credential. A tag, a release, a push that changes CI files or a fork it
//! asks for is refused on its forge route and **asked of the person**: Asks lists each ask with
//! exactly what the core read of the forge and the clone ([`HeldActShown`]), and the person's
//! press makes the act **with their own sign-in**.
//!
//! - **Two presses** ([`press_held_act`]): the first reads the forge again and asks once more,
//!   handing back a nonce; the second names it and performs, only if nothing the row showed has
//!   changed between them. A double click of the first performs nothing.
//! - **Don't** ([`dont_held_act`]) puts the ask away and does nothing.
//! - **Window only** (`purlis_session_protocol::ui::WINDOW_ONLY`): each press is made as the
//!   window, the one client that sends these commands. No chat, `charter inbox`, shell or socket
//!   answers one, and nothing here remembers an answer: **a held act is never a rule**.
//! - **The row is the digest it was drawn with**: a press hands back the digest of what the
//!   window showed ([`HeldActShown::digest`]), and performs only while the ask still shows that.
//!
//! **The forge and the clone** an ask reads come from the project's [`HeldContext`] (seam "J":
//! the slice that turns the proxy on per chat sets it, from the person's sign-in and the chat's
//! clone). Until it is set, no act is asked, and a press says so and does nothing.
//!
//! **The person is asked in Asks** (#7685): each ask, as it is raised, is told to the project's
//! window ([`InTheWindow`]): the asks registry lists it (`crate::asking::held_act`), so the ✋
//! counts it and the notifier tells of it, and the window reads its asks again. An ask of a chat
//! the window does not have open is withdrawn, and the chat is told nobody was asked.
//!
//! **Every ending reaches the chat** (#7691): a push made, one that failed, an ask withdrawn
//! because its branch is behind its base, the person's Don't and an ask that waited too long are
//! each told to the chat on its next turn (`tell_endings_to`, wired where the project is held),
//! and its next push of the branch hears it first. A press that ends an ask says so where its row
//! was: "failed: <reason>", that the outcome is not known, or why it was withdrawn. A press that
//! may work again (a timeout, a server error, a rate limit, a missing CI-file sign-in, a push that
//! could not be checked) leaves the ask waiting, says why, and ends nothing.
//!
//! **Tier** (ADR 0069): memory only; a relaunch holds none and the chat's next try asks again.
//! Which asks wait, and for which chat, is also kept in the project's state folder
//! (`crate::heldlost`, #8265), so a relaunch tells each chat its ask was lost.

use std::sync::{Arc, Mutex, PoisonError, Weak};

use purlis_core::harness::asks::{Admitted, Answerer};
use purlis_core::heldact::{
    Act, AsksWindow, Handoff, HeldActs, HeldContext, NotDone, Pressed, Shown, World,
};

use crate::planes::{Held, PlaneId, Planes};

/// The held acts a project's chats asked for, and the context they read the forge through.
#[derive(Default)]
pub struct HeldActState {
    acts: Arc<HeldActs>,
    context: Mutex<Option<Arc<dyn HeldContext>>>,
    sign_in: Mutex<Option<SignInCheck>>,
    protecting: Mutex<Option<Arc<dyn Protecting>>>,
    /// The branch each held CI-file push's ask offers to protect (#8747).
    offers: Mutex<Offers>,
    /// The project's record of the asks that wait, for a restart to tell their chats (#8265).
    record: Mutex<Option<Arc<crate::heldlost::Record>>>,
}

impl std::fmt::Debug for HeldActState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HeldActState").finish_non_exhaustive()
    }
}

/// **One line of an ask**, as the window draws it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HeldRowShown {
    pub label: String,
    pub value: String,
}

/// **A long text an ask shows whole**: a release's notes, a CI file's diff.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HeldBodyShown {
    pub label: String,
    pub text: String,
}

/// **A held act the person is asked about**: exactly what the core read, and the digest of it
/// that a press hands back.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HeldActShown {
    pub ask: u32,
    /// The chat that asked.
    pub session: u32,
    /// `tag`, `release`, `CI-file push` or `fork`.
    pub kind: String,
    pub repo: String,
    pub rows: Vec<HeldRowShown>,
    pub body: Option<HeldBodyShown>,
    /// What a press names, so it performs only what was drawn.
    pub digest: String,
    /// **A CI-file push that waits on the second sign-in** (#8265): the account whose sign-in
    /// that allows CI files is not there now, and why, so the row offers Allow CI files. Read
    /// afresh each time the asks are listed, and never part of `digest`: making the sign-in
    /// changes nothing the press makes.
    pub ci_sign_in: Option<HeldCiSignIn>,
    /// **The integration branch a held CI-file push merged, which the row offers to protect**
    /// (#8747): the app read it when it held the push, and its rules do not vouch for the files
    /// the merge carries. Never part of `digest`: protecting it pushes nothing.
    pub protect: Option<String>,
}

/// **Protect this branch, as the project's context does it** (#8747): the press that makes a
/// branch's ruleset with the person's own sign-in.
pub trait Protecting: Send + Sync {
    /// Protects `branch` of `repo`, the branch chat `session`'s ask offered, reading again first
    /// what made it offered.
    fn protect(
        &self,
        session: u32,
        repo: &purlis_core::mergehold::Repo,
        branch: &str,
    ) -> Result<(), String>;
}

/// The push a held CI-file push's ask is of: chat, repo (lower-case), branch and tip.
type PushKey = (u32, String, String, String);

fn push_key(
    session: u32,
    repo: &purlis_core::mergehold::Repo,
    branch: &purlis_core::mergehold::Base,
    tip: &purlis_core::mergehold::HeadSha,
) -> PushKey {
    (
        session,
        repo.as_str().to_ascii_lowercase(),
        branch.as_str().to_owned(),
        tip.as_str().to_owned(),
    )
}

/// The most offers kept for asks not yet listed.
const MOST_PENDING: usize = 64;

/// **The branches held pushes' asks offer to protect** (#8747). The app reads the offer when it
/// holds a push, before the ask has an id (`pending`, by the push itself); the first time the ask
/// is read it is **bound to the ask's id** (`bound`) and never changes after: a later push of the
/// same chat and repo makes another ask, with its own offer, and never rewrites a row the person
/// sees.
#[derive(Default)]
struct Offers {
    pending: Vec<(PushKey, String)>,
    bound: Vec<(u64, String)>,
}

/// **The second sign-in a held CI-file push waits on** (#8265).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct HeldCiSignIn {
    pub account_id: String,
    pub login: String,
    pub host: String,
    /// Why it cannot be had now: not made yet, or the keychain did not answer.
    pub said: String,
}

/// What reads, for a held CI-file push of `repo`, the second sign-in it waits on: `None` where
/// it is there (or the repo is not GitHub's).
pub type SignInCheck =
    Arc<dyn Fn(&purlis_core::mergehold::Repo) -> Option<HeldCiSignIn> + Send + Sync>;

/// **What a press did.**
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "step", rename_all = "kebab-case")]
pub enum HeldPress {
    /// The first press: the forge was read again and the ask is as shown. Press again, naming
    /// `nonce`, to perform it.
    AsksOnceMore {
        shown: Box<HeldActShown>,
        nonce: String,
    },
    /// The second press: the act was performed. `said` is what was made.
    Done { said: String },
}

fn shown_of(ask: u64, session: u32, shown: &Shown, digest: String) -> Option<HeldActShown> {
    Some(HeldActShown {
        ask: u32::try_from(ask).ok()?,
        session,
        kind: shown.kind.to_owned(),
        repo: shown.repo.clone(),
        rows: shown
            .rows
            .iter()
            .map(|row| HeldRowShown {
                label: row.label.clone(),
                value: row.value.clone(),
            })
            .collect(),
        body: shown.body.as_ref().map(|body| HeldBodyShown {
            label: body.label.clone(),
            text: body.text.clone(),
        }),
        digest,
        ci_sign_in: None,
        protect: None,
    })
}

/// The window, as the answerer of every press here.
fn the_window() -> Result<Answerer, String> {
    Answerer::admitted(Admitted::LocalUi).ok_or_else(|| "only the window answers".to_owned())
}

/// The sentence for what a performed act made.
fn made(act: &Act, forked: Option<&purlis_core::heldact::Forked>) -> String {
    let at =
        |sha: &purlis_core::mergehold::HeadSha| sha.as_str().chars().take(12).collect::<String>();
    match act {
        Act::Tag { repo, name, target } => format!(
            "Made the tag {} at {} in {}.",
            name.as_str(),
            at(target),
            repo.as_str()
        ),
        Act::Release { repo, tag, .. } => {
            format!("Made the release of {} in {}.", tag.as_str(), repo.as_str())
        }
        Act::CiPush {
            repo, branch, tip, ..
        } => format!(
            "Pushed {} of {} as one commit on its base. The tip it was made from was {}.",
            branch.as_str(),
            repo.as_str(),
            at(tip)
        ),
        Act::Fork { source, .. } => match forked {
            Some(fork) => format!("Forked {} into {}.", source.as_str(), fork.path),
            None => format!("Forked {}.", source.as_str()),
        },
    }
}

impl HeldActState {
    /// The project's context for held acts: set by the slice that turns the proxy on per chat
    /// (seam "J"), so nothing in this build calls it yet.
    #[allow(dead_code)]
    pub fn set_context(&self, context: Arc<dyn HeldContext>) {
        *self.context.lock().unwrap_or_else(PoisonError::into_inner) = Some(context);
    }

    /// The project's record of the asks that wait (#8265): kept from now on as they change.
    pub fn keep_record_in(&self, record: Arc<crate::heldlost::Record>) {
        *self.record.lock().unwrap_or_else(PoisonError::into_inner) = Some(record);
        self.keep_record();
    }

    /// **The asks the last run left waiting** (#8265), each with its chat's session number now
    /// where that chat is open again: the record is emptied, and follows the asks from now on.
    pub fn told_lost(
        &self,
        session_of: impl Fn(&str) -> Option<u32>,
    ) -> Vec<(u32, crate::heldlost::Waiting)> {
        let Some(record) = self
            .record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        else {
            return Vec::new();
        };
        let lost = record.told(session_of);
        self.keep_record();
        lost
    }

    /// **The record made what waits now** (#8265): written only where it changed.
    pub fn keep_record(&self) {
        let Some(record) = self
            .record
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
        else {
            return;
        };
        let now: Vec<_> = self
            .acts
            .every()
            .iter()
            .filter_map(|one| {
                let (shown, _) = self.acts.shown(one.id)?;
                let named = purlis_core::heldact::said::named(&shown)
                    .unwrap_or_default()
                    .to_owned();
                Some((
                    one.session,
                    one.id,
                    shown.kind.to_owned(),
                    shown.repo.clone(),
                    named,
                ))
            })
            .collect();
        record.keep(&now);
    }

    /// What reads the second sign-in a held CI-file push waits on (#8265), set with the context.
    pub fn set_sign_in_check(&self, check: SignInCheck) {
        *self.sign_in.lock().unwrap_or_else(PoisonError::into_inner) = Some(check);
    }

    /// What offers and makes Protect this branch (#8747), set with the context.
    pub fn set_protecting(&self, protecting: Arc<dyn Protecting>) {
        *self
            .protecting
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(protecting);
    }

    fn protecting(&self) -> Option<Arc<dyn Protecting>> {
        self.protecting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// **Chat `session`'s held push of `tip` to `branch` of `repo` offers `offer` to protect**
    /// (#8747), read by the app as it held the push: kept for the ask the push raises.
    pub fn offer_for(
        &self,
        session: u32,
        repo: &purlis_core::mergehold::Repo,
        branch: &purlis_core::mergehold::Base,
        tip: &purlis_core::mergehold::HeadSha,
        offer: Option<String>,
    ) {
        let key = push_key(session, repo, branch, tip);
        let mut offers = self.offers.lock().unwrap_or_else(PoisonError::into_inner);
        offers.pending.retain(|(of, _)| *of != key);
        if let Some(branch) = offer {
            if offers.pending.len() >= MOST_PENDING {
                offers.pending.remove(0);
            }
            offers.pending.push((key, branch));
        }
    }

    /// **The branch each waiting ask offers to protect, by its id** (#8747): an offer kept for a
    /// push is bound to its ask's id the first time the ask is read, and stays the ask's; an ask
    /// that waits no more takes its offer with it.
    fn offers(&self) -> Vec<(u64, String)> {
        let asks = self.acts.every();
        let mut offers = self.offers.lock().unwrap_or_else(PoisonError::into_inner);
        offers
            .bound
            .retain(|(id, _)| asks.iter().any(|one| one.id == *id));
        for one in &asks {
            let Act::CiPush {
                repo, branch, tip, ..
            } = &one.prepared.act
            else {
                continue;
            };
            let key = push_key(one.session, repo, branch, tip);
            let pending = offers.pending.iter().position(|(of, _)| *of == key);
            let Some(at) = pending else { continue };
            let (_, offer) = offers.pending.remove(at);
            if !offers.bound.iter().any(|(id, _)| *id == one.id) {
                offers.bound.push((one.id, offer));
            }
        }
        offers.bound.clone()
    }

    /// The branch ask `id` offers to protect (#8747).
    fn protect_of(&self, id: u64) -> Option<String> {
        self.offers()
            .into_iter()
            .find(|(of, _)| *of == id)
            .map(|(_, branch)| branch)
    }

    fn context(&self) -> Option<Arc<dyn HeldContext>> {
        self.context
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// **The proxy's sink** for this project's chats, where a context is set (seam "J"): each
    /// ask it raises is told to `window`.
    pub fn handoff(&self, window: Arc<dyn AsksWindow>) -> Option<Handoff> {
        Some(Handoff::new(self.acts.clone(), self.context()?, window))
    }

    /// Chat `session` has closed: none of its held acts waits.
    pub fn forget(&self, session: u32) {
        self.acts.forget(session);
        self.offers
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .pending
            .retain(|((of, ..), _)| *of != session);
        self.keep_record();
    }

    /// From now on, `told` is told how each held act ended, for its chat (#7691).
    pub fn tell_endings_to(&self, told: purlis_core::heldact::Told) {
        self.acts.tell_endings_to(told);
    }

    /// Whether a held act of chat `session` waits: its pane draws none, Asks alone does.
    pub fn waits_for(&self, session: u32) -> bool {
        self.acts.every().iter().any(|one| one.session == session)
    }

    /// Whether a held act of chat `session` in `repo` waits.
    pub fn waits_in(&self, session: u32, repo: &str) -> bool {
        self.waiting()
            .iter()
            .any(|one| one.session == session && one.repo.eq_ignore_ascii_case(repo))
    }

    /// **Every held act that waits**, oldest first, as drawn.
    pub fn waiting(&self) -> Vec<HeldActShown> {
        self.waiting_since()
            .into_iter()
            .map(|(shown, _)| shown)
            .collect()
    }

    /// [`Self::waiting`], each with when it was asked (seconds since 1970): what the asks
    /// registry lists.
    pub fn waiting_since(&self) -> Vec<(HeldActShown, u64)> {
        // An ask that waited too long goes, and its chat is told, before the rest are listed: by
        // the clock its asks were stamped with. Only then is the record kept, so an ask its chat
        // was told is not answered is never told lost by a restart as well (#8265).
        if let Some(context) = self.context() {
            self.acts.expire(context.now());
        }
        self.keep_record();
        let offers = self.offers();
        self.acts
            .every()
            .iter()
            .filter_map(|one| {
                let (shown, digest) = self.acts.shown(one.id)?;
                let mut drawn = shown_of(one.id, one.session, &shown, digest)?;
                if let Act::CiPush { repo, .. } = &one.prepared.act {
                    drawn.ci_sign_in = self.sign_in_of(repo);
                    drawn.protect = offers
                        .iter()
                        .find(|(id, _)| *id == one.id)
                        .map(|(_, branch)| branch.clone());
                }
                Some((drawn, one.since))
            })
            .collect()
    }

    /// The second sign-in a held CI-file push of `repo` waits on, read now (#8265).
    fn sign_in_of(&self, repo: &purlis_core::mergehold::Repo) -> Option<HeldCiSignIn> {
        let check = self
            .sign_in
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()?;
        check(repo)
    }

    /// **The person's press** of ask `ask`, of the row whose digest is `digest`.
    pub fn press(&self, ask: u32, digest: &str, nonce: Option<&str>) -> Result<HeldPress, String> {
        let by = the_window()?;
        let id = u64::from(ask);
        let context = self.context().ok_or_else(|| {
            "held acts are not turned on for this project, so nothing was done".to_owned()
        })?;
        // The wait is a hard limit (#7691): an ask past it goes, and its chat is told, before a
        // press can perform it, even where the window has not listed the asks since.
        self.acts.expire(context.now());
        // What expired leaves the record now, even where the press goes no further (#8265).
        self.keep_record();
        let session = self
            .acts
            .every()
            .iter()
            .find(|one| one.id == id)
            .map(|one| {
                (
                    one.session,
                    one.prepared.act.repo().clone(),
                    matches!(one.prepared.act, Act::CiPush { .. }),
                )
            })
            .ok_or_else(|| NotDone::NotHeld.to_string())?;
        let world = context.world(session.0, &session.1)?;
        let borrowed: World<'_> = world.as_world();
        let pressed = self.acts.press(&borrowed, id, digest, nonce, by);
        self.keep_record();
        match pressed.map_err(|why| why.to_string())? {
            Pressed::AsksOnceMore { nonce, .. } => {
                let (shown, digest) = self
                    .acts
                    .shown(id)
                    .ok_or_else(|| NotDone::NotHeld.to_string())?;
                let mut shown = shown_of(id, session.0, &shown, digest)
                    .ok_or_else(|| "the ask's number is out of range".to_owned())?;
                if session.2 {
                    shown.ci_sign_in = self.sign_in_of(&session.1);
                    shown.protect = self.protect_of(id);
                }
                Ok(HeldPress::AsksOnceMore {
                    shown: Box::new(shown),
                    nonce,
                })
            }
            Pressed::Done(done) => {
                let mut said = made(&done.act, done.forked.as_ref());
                // A CI-file push is published as another commit than the chat's: its branch
                // follows it where it is what the person approved (#8273).
                if let Some(published) = &done.published
                    && let Some(followed) = context.pushed(session.0, &done.act, published)
                {
                    said = format!("{said} {followed}");
                }
                Ok(HeldPress::Done { said })
            }
        }
    }

    /// **Protect this branch** (#8747), on held CI-file push `ask`: the integration branch the
    /// app read the push to have merged, bound to the ask, is protected with the person's own
    /// sign-in, the ask is put away with nothing pushed, and its chat is told to push again.
    /// Which branch is the app's own reading; `shown` is the branch the window's row names, and
    /// only a check: where it is not the ask's, nothing is done. Answers what was done.
    pub fn protect(&self, ask: u32, shown: &str) -> Result<String, String> {
        let by = the_window()?;
        let id = u64::from(ask);
        let (session, repo) = self
            .acts
            .every()
            .iter()
            .find(|one| one.id == id)
            .and_then(|one| match &one.prepared.act {
                Act::CiPush { repo, .. } => Some((one.session, repo.clone())),
                _ => None,
            })
            .ok_or_else(|| NotDone::NotHeld.to_string())?;
        let protecting = self.protecting().ok_or_else(|| {
            "held acts are not turned on for this project, so nothing was done".to_owned()
        })?;
        let branch = self.protect_of(id).ok_or_else(|| {
            "this ask offers no branch to protect, so nothing was done".to_owned()
        })?;
        if branch != shown {
            return Err(format!(
                "This ask offers {branch}, not {shown}, so nothing was protected. Read the ask \
                 again."
            ));
        }
        protecting.protect(session, &repo, &branch)?;
        self.acts
            .protected(id, by, &branch)
            .map_err(|why| why.to_string())?;
        self.keep_record();
        Ok(format!(
            "Protected {branch} of {}. Its chat was told to push again.",
            repo.as_str()
        ))
    }

    /// **Don't**: the ask is put away and nothing is done. Whether it was waiting.
    pub fn dont(&self, ask: u32) -> Result<bool, String> {
        let by = the_window()?;
        let was = self.acts.dont(u64::from(ask), by);
        self.keep_record();
        was.map_err(|why| why.to_string())
    }
}

/// **The person's window, as the held acts' [`AsksWindow`]** (#7685): the project's Asks, where
/// an ask of a chat the window has open is listed. Weak, as the project holds the registry.
pub struct InTheWindow(pub Weak<Held>);

impl AsksWindow for InTheWindow {
    fn raised(&self, session: u32, _: u64) -> Result<(), String> {
        let held = self
            .0
            .upgrade()
            .ok_or_else(|| "this project is not open in the window".to_owned())?;
        shown_in(held.as_ref(), session)?;
        // The ask waits from now: a restart before it is answered tells its chat (#8265).
        held.held_acts().keep_record();
        Ok(())
    }
}

/// **Whether chat `session`'s held act is shown to the person in project `held`**, and the
/// window told to read its asks again where it is. A chat the window has not open, or one it
/// draws nowhere (a grade's), has no Asks to show it in, and nor has a project whose window
/// hears nothing of its asks moving: the ask would be listed and never read.
fn shown_in(held: &Held, session: u32) -> Result<(), String> {
    let chats = held.chats();
    if !chats.open_now().iter().any(|open| open.session == session) {
        return Err(format!("chat {session} is not open in the window"));
    }
    if chats.kept_from_the_window(session) {
        return Err(format!("chat {session} is not drawn in the window"));
    }
    if !chats.told_asks_moved() {
        tracing::warn!(
            session,
            "a held act was raised where no window hears its asks move"
        );
        return Err("the window hears nothing of this project's asks".to_owned());
    }
    Ok(())
}

/// **The held acts a project's chats asked for**, for Asks.
#[tauri::command]
#[specta::specta]
pub async fn held_acts_waiting(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<HeldActShown>, String> {
    let held = planes.held(&plane)?;
    Ok(held.held_acts().waiting())
}

/// **The person's press** of a held act, as the window: the first press asks once more, the second
/// (naming the nonce the first returned) performs, with the person's own sign-in, exactly the act
/// the row showed (`digest`). Where it fails, the failure is said: a push the forge refused for
/// good, or whose outcome is not known, ends the ask and its chat is told; one that may work if
/// pressed again (a timeout, a server error, a rate limit, a missing CI-file sign-in, a commit
/// that could not be fetched to check it) waits again.
#[tauri::command]
#[specta::specta]
pub async fn press_held_act(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ask: u32,
    digest: String,
    nonce: Option<String>,
) -> Result<HeldPress, String> {
    let held = planes.held(&plane)?;
    let moved = held.clone();
    let pressed = tauri::async_runtime::spawn_blocking(move || {
        held.held_acts().press(ask, &digest, nonce.as_deref())
    })
    .await
    .map_err(|why| why.to_string())?;
    // The ask moved either way: done, refused, or read again.
    moved.chats().asks_may_have_moved();
    pressed
}

/// **Protect this branch**, on a held CI-file push (#8747): the integration branch it merged is
/// protected with the person's own sign-in, so the chat's next push of the merge goes through.
/// `branch` is the one the window shows, which must be the ask's own.
/// The window's alone (`WINDOW_ONLY`): no chat protects a branch to let its own push by.
#[tauri::command]
#[specta::specta]
pub async fn protect_held_branch(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ask: u32,
    branch: String,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    let moved = held.clone();
    // On a blocking thread: it reads the forge and writes this machine's record.
    let done = crate::answer("protect_held_branch", "protecting the branch", move || {
        held.held_acts().protect(ask, &branch)
    })
    .await;
    moved.chats().asks_may_have_moved();
    done
}

/// **Don't**, on a held act: the ask is put away and nothing is done.
#[tauri::command]
#[specta::specta]
pub async fn dont_held_act(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    ask: u32,
) -> Result<bool, String> {
    let held = planes.held(&plane)?;
    let was = held.held_acts().dont(ask)?;
    held.chats().asks_may_have_moved();
    Ok(was)
}

#[cfg(test)]
mod tests;
