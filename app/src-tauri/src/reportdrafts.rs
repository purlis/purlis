// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Report drafts in the Inbox** (#5694, spec #5683, Q2/Q3): what a chat's `purlis report`
//! hands the app, held for the person, and the window's commands over it. Everything about a
//! report (its scrub, the consent it waits for, where it goes and the sent list) is the core's
//! Reports module's; this only carries a chat's line in and the person's presses out.
//!
//! **A chat only drafts.** It holds no sign-in (ADR 0070), so its line is held, never filed, and
//! held only with the person's yes to Agent drafts. **The window's commands are the window's
//! alone** (`WINDOW_ONLY`): File files as the person.
//!
//! **Always send** (#5695, ADR 0118): with the person's standing yes, a draft is held to send
//! instead, for `HOLD_SECS` with Undo in the "Sent a report" update, then sent by the core to
//! the Report intake only. This module only keeps time: a thread wakes when the hold ends and asks
//! the core to send what is due, and the app's start sends what a quit left due.

use purlis_core::dispatchtalk::DraftedWord;
use purlis_core::forge::Caller;
use purlis_core::hookwire::{Answer, ReportDraftAsk};
use purlis_core::report::{
    Added, AgentDraft, CameFrom, Evidence, Filing, HOLD_SECS, Held as HeldDraft, HeldKind, How,
    Kind, PersonaKind, PurlisFailure, RanAs, Refusal, Reports, SentTo, Stream,
};

use crate::planes::{Held, PlaneId, Planes};

/// The event every window reads a project's drafts again on: one was held, filed, edited or
/// dismissed.
pub const REPORT_DRAFTS_CHANGED: &str = "report-drafts-changed";

/// The app, once its setup has run: what a held draft tells the windows through.
static APP: std::sync::OnceLock<tauri::AppHandle> = std::sync::OnceLock::new();

/// Has a held draft tell the windows of `app` from here on.
pub fn tells_through(app: tauri::AppHandle) {
    let _ = APP.set(app);
    // A draft whose hold ended while the app was not running goes now (#5695), off the start.
    let _ = std::thread::Builder::new()
        .name("reports-always-send".into())
        .spawn(send_due);
}

/// Sends, when the hold that starts now ends, every draft due by then (#5695), and tells the
/// windows what became of them. A thread of its own, so nothing waits on it; an Undo before it
/// wakes leaves nothing due.
fn send_after_the_hold() {
    let _ = std::thread::Builder::new()
        .name("reports-always-send".into())
        .spawn(|| {
            std::thread::sleep(std::time::Duration::from_secs(u64::from(HOLD_SECS) + 1));
            send_due();
        });
}

/// Sends every held draft whose hold ended, and tells the windows if one left or came back.
pub fn send_due() {
    let before = Reports::here(None).held();
    Reports::here(None).send_held_due(jiff::Timestamp::now());
    if Reports::here(None).held() != before {
        changed();
    }
}

fn changed() {
    if let Some(app) = APP.get() {
        let _ = tauri::Emitter::emit(app, REPORT_DRAFTS_CHANGED, ());
    }
}

/// What a chat is told when its draft was held.
pub const HELD_SAID: &str = "The draft is in the person's Inbox. They read it there, and file it \
                             or dismiss it. Nothing was sent.";

/// What a chat is told when the person lets drafts go unread (#5695).
pub const SENDING_SAID: &str = "The person lets drafts go unread to purlis's report service: \
                                this one leaves in a few seconds unless they undo it. It never \
                                goes to a public tracker.";

/// What a chat is told when the person has not allowed Agent drafts.
pub const NOT_ALLOWED: &str = "The person has not allowed Agent drafts (Settings › You › \
                               Reports), so the draft was not kept and nothing was sent. Tell \
                               them what you found instead.";

/// **Chat `ask.chat` drafted a report**: held for the person's Inbox, or why not. The chat the
/// line names is the one whose token it carries, which the listener checked; each chat is held
/// to the rate its brokered writes are, so a chat cannot fill the Inbox.
pub fn asked(held: &Held, ask: &ReportDraftAsk) -> Answer {
    let no = |why: String| Answer::No { why };
    let Some(name) = held.chats().shown_name(ask.chat) else {
        return no(format!("chat {} is not one this app has open", ask.chat));
    };
    if let Err(why) = held.brokered().allow(ask.chat, std::time::Instant::now()) {
        return no(why);
    }
    if let Some(id) = &ask.adds {
        return added(held, ask.chat, id, &ask.text);
    }
    if let Some(caught) = &ask.caught {
        let failure = PurlisFailure::Internal {
            caught: caught.clone(),
            ran_as: ran_as(held, ask.chat),
        };
        return match failed(held, ask.chat, name, failure) {
            Ok(()) => Answer::Said {
                lines: vec![purlis_core::repocmd::Say::Done(HELD_SAID.into())],
                code: 0,
            },
            Err(Refusal::NoConsent(Stream::AgentDrafts)) => no(NOT_ALLOWED.to_owned()),
            Err(refused) => no(said_of(&refused)),
        };
    }
    let evidence = Evidence::AgentDraft(AgentDraft {
        kind: if ask.feature {
            Kind::Feature
        } else {
            Kind::Bug
        },
        text: ask.text.clone(),
        title: ask.title.clone(),
        call: ask.call.clone(),
        ran_as: ran_as(held, ask.chat),
    });
    let from = CameFrom {
        session: Some(ask.chat),
        chat: name,
        project: held.root().display().to_string(),
    };
    match Reports::here(Some(held.root())).hold(
        evidence,
        &Caller::chat(&ask.chat.to_string()),
        from,
    ) {
        Ok(one) => {
            changed();
            let said = if one.sends_at.is_some() {
                send_after_the_hold();
                SENDING_SAID
            } else {
                HELD_SAID
            };
            Answer::Said {
                lines: vec![purlis_core::repocmd::Say::Done(said.into())],
                code: 0,
            }
        }
        Err(Refusal::NoConsent(Stream::AgentDrafts)) => no(NOT_ALLOWED.to_owned()),
        Err(refused) => no(said_of(&refused)),
    }
}

/// **What chat `chat` runs under, as its reports say it** (spec #5683, Q5): its harness, the
/// version this app last heard that harness answer (#1353), and its persona's kind, never its
/// name.
fn ran_as(held: &Held, chat: u32) -> RanAs {
    let harness = held.chats().started_as(chat).flatten();
    let persona = held
        .chats()
        .persona_of(chat)
        .and_then(|persona| persona.started_as);
    RanAs {
        harness,
        harness_version: harness.and_then(purlis_core::sandbox::program::version_heard),
        persona: PersonaKind::of(persona.as_deref()),
    }
}

/// **A failure of purlis's own in chat `chat`, called `name`, held as a draft** (#5697, spec
/// #5683 layer 1): an internal failure its hook caught, or a sandbox block of purlis's own
/// operation (#1338), both by this one road. Held once: the same failure again, from this chat
/// or another, is counted on its draft (or on what was sent of it) and holds nothing more
/// (#5697, Q15). A new draft is told to the chat on its next turn, once, with the way to add
/// what it was doing.
pub fn failed(held: &Held, chat: u32, name: String, failure: PurlisFailure) -> Result<(), Refusal> {
    let call = failure.call();
    let from = CameFrom {
        session: Some(chat),
        chat: name,
        project: held.root().display().to_string(),
    };
    let new = Reports::here(Some(held.root())).hold_once(
        Evidence::PurlisFailure(failure),
        &Caller::chat(&chat.to_string()),
        from,
    )?;
    if let Some(one) = new {
        // Under Always send (#5695) it leaves once its hold is over, unless the person undoes it.
        if one.sends_at.is_some() {
            send_after_the_hold();
        }
        changed();
        held.tasks()
            .ledger()
            .talk
            .drafted_word(chat, DraftedWord { id: one.id, call });
        held.chats().asks_may_have_moved();
    }
    Ok(())
}

/// A sandbox block of purlis's own operation in chat `chat` (#1338), held as a draft by the
/// road every failure of purlis's own takes ([`failed`]). Nothing is said where it is not
/// held: the block's Notice is shown all the same.
pub fn own_block(
    held: &Held,
    chat: u32,
    block: purlis_core::sandboxblock::Block,
    command: Option<String>,
) {
    let Some(name) = held.chats().shown_name(chat) else {
        return;
    };
    let _ = failed(
        held,
        chat,
        name,
        PurlisFailure::SandboxBlock {
            block,
            command,
            ran_as: ran_as(held, chat),
        },
    );
}

/// What a chat is told when its words were added to a draft purlis made.
pub const ADDED_SAID: &str = "Your words are added to the draft in the person's Inbox. Nothing \
                              was sent.";

/// What a chat is told when its draft had already gone unread, and its words followed it.
pub const SENT_AFTER_SAID: &str = "The draft had already gone to purlis's report service \
                                   unread, so your words were sent after it, linked to it. \
                                   Settings › You › Reports lists both.";

/// Chat `chat`'s words `text`, added to the draft `id` purlis made of a failure in that chat.
fn added(held: &Held, chat: u32, id: &str, text: &str) -> Answer {
    match Reports::here(Some(held.root())).add_to_held(id, chat, text) {
        Ok(added) => {
            changed();
            let said = match added {
                Added::ToTheDraft(_) => ADDED_SAID,
                Added::SentAfter(_) => SENT_AFTER_SAID,
            };
            Answer::Said {
                lines: vec![purlis_core::repocmd::Say::Done(said.into())],
                code: 0,
            }
        }
        Err(refused) => Answer::No {
            why: said_of(&refused),
        },
    }
}

/// A draft held for the project's Inbox, as the window draws its card.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ReportDraft {
    pub id: String,
    /// When it was held, UTC, RFC 3339 to the second.
    pub at: String,
    pub feature: bool,
    pub title: String,
    pub body: String,
    /// The call that failed and its exit, where named, and the versions.
    pub line: String,
    /// What the scrub took out, by category.
    pub scrubbed: Vec<String>,
    /// The chat it came from, by its name, and its number while it means one.
    pub chat: String,
    pub session: Option<u32>,
    /// The person changed its words.
    pub edited: bool,
    /// What File must name for exactly these words to be filed.
    pub digest: String,
    /// When Always send sends it (#5695), UTC, RFC 3339: shown as "Sent a report" with Undo
    /// until then, not as a card. `None` waits for the person.
    pub sends_at: Option<String>,
}

impl From<HeldDraft> for ReportDraft {
    fn from(one: HeldDraft) -> Self {
        Self {
            digest: one.digest(),
            id: one.id,
            at: one.at,
            feature: one.kind == HeldKind::Feature,
            title: one.title,
            body: one.body,
            line: one.line,
            scrubbed: one.scrubbed,
            chat: one.from.chat,
            session: one.from.session,
            edited: one.edited,
            sends_at: one.sends_at,
        }
    }
}

/// One issue a draft may duplicate.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PossibleDuplicate {
    pub number: u32,
    pub title: String,
    /// `open` or `closed`.
    pub state: String,
    pub url: String,
}

/// How the person files a draft.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize, specta::Type)]
#[serde(rename_all = "kebab-case", tag = "how", content = "issue")]
pub enum FileHow {
    /// Search for duplicates first.
    Check,
    /// File it as a new issue.
    New,
    /// Add it to this issue instead.
    AddTo(u32),
}

/// **Where a report went**, by the names the core's sent list keeps (`purlis_core::report::
/// SentTo`'s serde names): the one mapping of it the window reads, for a draft filed and for
/// the sent list alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case")]
pub enum ReportDestination {
    /// purlis's private Report intake (ADR 0118).
    Intake,
    /// purlis/purlis on GitHub, as the person.
    #[serde(rename = "github")]
    GitHub,
}

impl From<SentTo> for ReportDestination {
    fn from(to: SentTo) -> Self {
        match to {
            SentTo::Intake => Self::Intake,
            SentTo::GitHub => Self::GitHub,
        }
    }
}

/// What became of a draft the person filed.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(rename_all = "kebab-case", tag = "kind")]
pub enum DraftFiled {
    /// It left, to `to`, and where it was kept.
    Sent {
        to: ReportDestination,
        address: String,
        title: String,
    },
    /// Not sent yet: the Report intake gave no answer, and it waits on this machine to send.
    Queued { title: String },
    /// Issues that may already cover it: nothing was filed.
    Duplicates { issues: Vec<PossibleDuplicate> },
}

fn root_of(planes: &Planes, plane: &PlaneId) -> Result<String, String> {
    Ok(planes.held(plane)?.root().display().to_string())
}

/// What this file's work through the app's one door is called where it did not finish
/// ([`crate::answer`]).
const REPORT_DRAFT: &str = "The report draft";

/// **The project's report drafts**, oldest first: what its chats drafted and the person has not
/// filed or dismissed. None on a machine with no config home.
#[tauri::command]
#[specta::specta]
pub async fn report_drafts(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<Vec<ReportDraft>, String> {
    let root = root_of(&planes, &plane)?;
    crate::answer("report_drafts", REPORT_DRAFT, move || {
        Ok(Reports::here(None)
            .held()
            .into_iter()
            .filter(|one| one.from.project == root)
            .map(ReportDraft::from)
            .collect())
    })
    .await
}

/// **The person's own words in place of a draft's**: kept, and answered with the draft as it
/// now reads, its new digest with it.
#[tauri::command]
#[specta::specta]
pub async fn edit_report_draft(
    id: String,
    title: String,
    body: String,
) -> Result<ReportDraft, String> {
    let edited = crate::answer("edit_report_draft", REPORT_DRAFT, move || {
        Reports::here(None)
            .edit_held(&id, &title, &body)
            .map(ReportDraft::from)
            .map_err(|refused| said_of(&refused))
    })
    .await?;
    changed();
    Ok(edited)
}

/// **Files a draft, as the person**, only if `digest` is the one its card showed: on
/// purlis/purlis as them where they are signed in to GitHub, after the duplicate search unless
/// `how` says otherwise, and to purlis's report service where they are not. The sent list
/// records it, and the draft leaves the Inbox.
#[tauri::command]
#[specta::specta]
pub async fn file_report_draft(
    id: String,
    digest: String,
    how: FileHow,
) -> Result<DraftFiled, String> {
    let how = match how {
        FileHow::Check => How::Check,
        FileHow::New => How::New,
        FileHow::AddTo(number) => How::AddTo(u64::from(number)),
    };
    let title = id.clone();
    let filed = crate::answer("file_report_draft", REPORT_DRAFT, move || {
        let reports = Reports::here(None);
        let title = reports
            .held()
            .into_iter()
            .find(|one| one.id == title)
            .map(|one| one.title)
            .unwrap_or_default();
        Ok((
            reports.file_held(&id, &Caller::window(), &digest, how),
            title,
        ))
    })
    .await?;
    let (filing, title) = filed;
    match filing {
        Filing::Sent { to, address } => {
            changed();
            Ok(DraftFiled::Sent {
                to: to.into(),
                address,
                title,
            })
        }
        Filing::Queued => {
            changed();
            Ok(DraftFiled::Queued { title })
        }
        Filing::Duplicates(hits) => Ok(DraftFiled::Duplicates {
            issues: hits
                .into_iter()
                .map(|hit| PossibleDuplicate {
                    number: u32::try_from(hit.number).unwrap_or(u32::MAX),
                    title: hit.title,
                    state: hit.state.to_lowercase(),
                    url: hit.url,
                })
                .collect(),
        }),
        Filing::Refused(refused) => Err(said_of(&refused)),
    }
}

/// **Lets a draft go, unsent.**
#[tauri::command]
#[specta::specta]
pub async fn dismiss_report_draft(id: String) -> Result<(), String> {
    crate::answer("dismiss_report_draft", REPORT_DRAFT, move || {
        Reports::here(None).dismiss_held(&id);
        Ok(())
    })
    .await?;
    changed();
    Ok(())
}

/// **Always send, on a draft** (#5695): held to send to purlis's report service, unread, with
/// Undo until the hold ends. The window asks for the standing yes first, the first time.
#[tauri::command]
#[specta::specta]
pub async fn always_send_report_draft(id: String) -> Result<ReportDraft, String> {
    let held = crate::answer("always_send_report_draft", REPORT_DRAFT, move || {
        Reports::here(None)
            .always_send_held(&id)
            .map(ReportDraft::from)
            .map_err(|refused| always_send_said(&refused))
    })
    .await?;
    changed();
    send_after_the_hold();
    Ok(held)
}

/// **Undo, within the hold** (#5695): the draft is not sent, and waits in the Inbox.
#[tauri::command]
#[specta::specta]
pub async fn undo_report_draft(id: String) -> Result<ReportDraft, String> {
    let undone = crate::answer("undo_report_draft", REPORT_DRAFT, move || {
        Reports::here(None)
            .undo_held(&id)
            .map(ReportDraft::from)
            .map_err(|refused| match refused {
                Refusal::NotHeld => "It was already sent, so it cannot be undone. Settings › \
                                     You › Reports lists exactly what left."
                    .to_owned(),
                other => said_of(&other),
            })
    })
    .await?;
    changed();
    Ok(undone)
}

/// What the window says when Always send could not hold a draft to send.
fn always_send_said(refused: &Refusal) -> String {
    match refused {
        Refusal::NoConsent(_) => "Always send is off, so the draft stays here. Turn it on in \
                                  Settings › You › Reports."
            .to_owned(),
        Refusal::NoIntake => "This build has no report service to send it to, so the draft \
                              stays here. Read it, then File."
            .to_owned(),
        other => said_of(other),
    }
}

/// What the window says of a refusal: what happened and what to do.
fn said_of(refused: &Refusal) -> String {
    match refused {
        Refusal::NotTheShownDraft { .. } => {
            "The draft changed since it was shown, so nothing was sent. Read it again, then File."
                .to_owned()
        }
        Refusal::NotFiled { why, link, whole } => format!(
            "It was not filed: {why}. Open this link to file it in a browser{}: {link}",
            if *whole {
                ""
            } else {
                ", and paste the body from the draft"
            }
        ),
        Refusal::NotHeld => {
            "That draft is no longer in the Inbox: it was filed or dismissed already.".to_owned()
        }
        Refusal::NoIntake => "This build has no report service to send it to, and you are not \
                              signed in to GitHub. Sign in to GitHub in Settings to file it."
            .to_owned(),
        Refusal::NotSent(why) => format!("It was not sent: {why}. Try File again later."),
        Refusal::NotKept(why) | Refusal::Unusable(why) => why.clone(),
        Refusal::NoConsent(_) => NOT_ALLOWED.to_owned(),
        // A draft the person files is never capped (#5693): only an unread send is (#5695).
        Refusal::CapReached => "Five reports were already sent unread today, so this one was \
                                not sent. Read it, then File."
            .to_owned(),
        Refusal::ProjectForbids => PROJECT_FORBIDS_SAID.to_owned(),
    }
}

/// What the window says when the project's rule keeps a draft from going unread (#5696).
pub const PROJECT_FORBIDS_SAID: &str = "Your project turns off sending without asking, so the \
                                        draft stays here. Read it, then File.";

/// **Whether the project lets its members send drafts without asking** (#5696, spec #5683,
/// Q12): `[reports].always_send` in its shared settings file, which the team sees, on unless
/// that file turns it off. Settings › You › Reports holds Always send off while it is off.
#[tauri::command]
#[specta::specta]
pub async fn members_may_always_send(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<bool, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("members_may_always_send", REPORT_DRAFT, move || {
        Ok(purlis_core::report::members_may_always_send(&root))
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A draft that left names where by the sent list's own words, and one that waits says so
    /// as a kind of its own, never as a place it went.
    #[test]
    fn a_filed_draft_names_where_it_went_by_the_sent_list_s_words() {
        for to in [SentTo::Intake, SentTo::GitHub] {
            let filed = serde_json::to_value(DraftFiled::Sent {
                to: to.into(),
                address: "a".into(),
                title: "t".into(),
            })
            .unwrap();
            assert_eq!(filed["to"], serde_json::to_value(to).unwrap());
        }
        assert_eq!(
            serde_json::to_value(DraftFiled::Queued { title: "t".into() }).unwrap(),
            serde_json::json!({"kind": "queued", "title": "t"})
        );
    }

    /// The window sends how it files in the shape the TypeScript bindings write.
    #[test]
    fn the_window_says_how_to_file_as_a_tagged_word() {
        let read = |text: &str| serde_json::from_str::<FileHow>(text).unwrap();
        assert_eq!(read(r#"{"how":"check"}"#), FileHow::Check);
        assert_eq!(read(r#"{"how":"new"}"#), FileHow::New);
        assert_eq!(read(r#"{"how":"add-to","issue":41}"#), FileHow::AddTo(41));
    }
}
