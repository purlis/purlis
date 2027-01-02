// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's answers to Let this chat push a branch** (ADR 0128, amended 2026-11-23, #7363):
//! the window's half of `purlis_core::windowonly::let_chat_push`.
//!
//! A chat's update of a branch it has no record of raised the ask ([`PushAsks`]); [`allow_chat_push`]
//! is its **Allow** and [`keep_chat_push_blocked`] its **Keep blocked**. Allow records the chat as
//! the branch's owner at the commit the forge shows the person when they press
//! ([`crate::forgewiring::branch_tip_as_the_person`]), never one the chat claimed, and the tip rule
//! applies from there. Either press tells the chat its answer on its next turn, and wakes it if it
//! waits ([`crate::chats::Chats::tell_outcome`], #10516). Both are the window's alone
//! (`WINDOW_ONLY`): a recorded owner is what lets a chat move a branch, so no link, no chat and no
//! command line may press it.
//!
//! **The asks outlive the app** (#10507): [`restore`] lists again, once a project's chats are put
//! back, those the last run left waiting. One lost with the chat that raised it, which ended
//! ([`lost_with_its_chat`]) or did not come back, is told once to the chat that asked for that
//! task; where no open chat did, the person gets an Update. A chat that is only waiting to start
//! keeps its own until it starts, or is let go of ([`lost_as_let_go`]).
//!
//! **None waits past 4 hours** (#10508): it goes unanswered, and the chat that raised the ask is
//! told (`purlis_core::windowonly::expire`).
//!
//! [`PushAsks`]: purlis_core::windowonly::PushAsks

use std::path::{Path, PathBuf};

use purlis_core::askoutcome::{About, Answer, Outcome, Scope};
use purlis_core::forge::route::HostScope;
use purlis_core::windowonly::Control;

use crate::planes::{Held, PlaneId, Planes};

/// The ask's control, from what the row sent. The core presses only an ask it raised: a control
/// that was not, or whose project or chat is not the one pressing, does nothing.
fn control(
    chat: String,
    host: String,
    repo: String,
    repo_id: &str,
    branch: String,
) -> Result<Control, String> {
    let repo_id = repo_id
        .parse::<u64>()
        .map_err(|_| "This ask names no repo purlis can read.".to_owned())?;
    Ok(Control::LetChatPush {
        chat,
        host,
        repo,
        repo_id,
        branch,
    })
}

/// **Allow**: records chat `chat` (session `session`) as the owner of `branch` in `repo` at the
/// tip the forge has on it now. Answers that tip, or why nothing was recorded.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn allow_chat_push(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    chat: String,
    host: String,
    repo: String,
    repo_id: String,
    branch: String,
) -> Result<String, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let control = control(chat, host, repo, &repo_id, branch)?;
    // On a blocking thread: it asks the forge.
    crate::answer("allow_chat_push", "letting the chat push", move || {
        allowed(
            HostScope::claim(),
            purlis_core::machine::config_root(),
            &root,
            session,
            &control,
            &|config_root, host, repo, repo_id, branch| {
                crate::forgewiring::branch_tip_as_the_person(
                    &root,
                    config_root,
                    host,
                    repo,
                    repo_id,
                    branch,
                )
            },
            &|session, outcome| held.chats().tell_outcome(session, outcome),
        )
    })
    .await
}

/// How the forge shows a branch to the person now: `(config root, host, repo, repo id, branch)`
/// to its tip.
type TipAsThePerson<'a> = &'a dyn Fn(&Path, &str, &str, u64, &str) -> Result<String, String>;

/// How a chat, by its session, is told the person's answer: [`crate::chats::Chats::tell_outcome`],
/// which hands it to the chat's next turn and wakes a chat that waits.
type TellTheChat<'a> = &'a dyn Fn(u32, Outcome);

/// **The Allow press, given the window's proof** `scope` ([`HostScope::claim`], which no chat's
/// process tree can make): without it nothing is read or recorded, and the ask still waits.
/// With it, the core records the chat at the tip `tip` reads as the person, and the chat is told
/// it may push again (#10516). A refused press tells the chat nothing: its ask still waits, or
/// was answered already.
fn allowed(
    scope: Option<HostScope>,
    config_root: Option<PathBuf>,
    root: &Path,
    session: u32,
    control: &Control,
    tip: TipAsThePerson<'_>,
    tell: TellTheChat<'_>,
) -> Result<String, String> {
    let scope = scope.ok_or_else(|| "A chat is let push from the window alone.".to_owned())?;
    let config_root = config_root
        .ok_or_else(|| "purlis found no home directory to record the branch in".to_owned())?;
    let Control::LetChatPush {
        host,
        repo,
        repo_id,
        branch,
        ..
    } = control
    else {
        return Err("This ask does not let a chat push.".to_owned());
    };
    let recorded = purlis_core::windowonly::let_chat_push(
        &scope,
        &config_root,
        root,
        session,
        control,
        &|_, _, branch| tip(&config_root, host, repo, *repo_id, branch),
    )?;
    tell(
        session,
        Outcome {
            about: About::BranchPush {
                repo: repo.clone(),
                branch: branch.clone(),
            },
            // The record names this one chat.
            answer: Answer::Allowed { scope: Scope::Chat },
        },
    );
    Ok(recorded)
}

/// **Keep blocked**: the push stays refused, and the chat is not asked again.
#[tauri::command]
#[specta::specta]
#[allow(clippy::too_many_arguments)]
pub async fn keep_chat_push_blocked(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    session: u32,
    chat: String,
    host: String,
    repo: String,
    repo_id: String,
    branch: String,
) -> Result<(), String> {
    let held = planes.held(&plane)?;
    let control = control(chat, host, repo, &repo_id, branch)?;
    // On a blocking thread: it writes the project's files.
    crate::answer(
        "keep_chat_push_blocked",
        "keeping the push blocked",
        move || {
            kept_blocked(held.root(), session, &control, &|session, outcome| {
                held.chats().tell_outcome(session, outcome);
            })
        },
    )
    .await
}

/// **The Keep blocked press**: the core puts the ask away for the chat's life, and the chat is
/// told not to push the branch again (#10516). A refused press tells it nothing.
fn kept_blocked(
    root: &Path,
    session: u32,
    control: &Control,
    tell: TellTheChat<'_>,
) -> Result<(), String> {
    purlis_core::windowonly::keep_push_blocked(root, session, control)?;
    // The core keeps only a Let this chat push ask blocked, so this always matches.
    if let Control::LetChatPush { repo, branch, .. } = control {
        let about = About::BranchPush {
            repo: repo.clone(),
            branch: branch.clone(),
        };
        tell(session, crate::askoutcome::kept(about, None));
    }
    Ok(())
}

/// **Lists again the push asks project `held`'s last run left waiting** (#10507), once its chats
/// are put back, and tells what was lost: each ask whose chat did not come back, and, where the
/// file could not be read, every open chat.
pub(crate) fn restore(held: &Held) {
    let Some(store) = held.push_asks() else {
        return;
    };
    let chats = held.chats();
    let restored = purlis_core::windowonly::restore_push_asks(
        held.root(),
        store,
        &|| chats.ending(),
        &|id| chats.session_of_id(id),
        &|id| chats.not_back().iter().any(|(one, _)| one == id),
    );
    if let Some(file) = restored.unread {
        for open in chats.open_now() {
            chats.tell_outcome(
                open.session,
                Outcome {
                    about: About::PushAsks {
                        path: file.display().to_string(),
                    },
                    answer: Answer::NotRead,
                },
            );
        }
    }
    for control in &restored.lost {
        let Control::LetChatPush { chat, .. } = control else {
            continue;
        };
        // The chat is not here to say who asked for it: its dispatch's record is.
        let record = purlis_core::dispatchrecord::task_worked_by(held.root(), chat);
        let asker = record
            .as_ref()
            .and_then(|record| chats.session_of_id(record.asker.chat.id.as_deref()?));
        let name = record.map(|record| record.worker.chat.name).or_else(|| {
            chats
                .would_not_start()
                .into_iter()
                .find(|one| one.id == *chat)
                .map(|one| one.name)
        });
        tell_lost(held, control, name, asker);
    }
}

/// **Chat `session` of project `held` ended with the push asks `lost` still waiting** (#10507):
/// called while the app still knows the chat.
pub(crate) fn lost_with_its_chat(held: &Held, session: u32, lost: &[Control]) {
    if lost.is_empty() {
        return;
    }
    let chats = held.chats();
    let asker = chats
        .recorded_chat(session)
        .and_then(|chat| asker_of(held, &chat));
    for control in lost {
        tell_lost(held, control, chats.shown_name(session), asker);
    }
}

/// **The chat `chat`, which was waiting to start, is let go of** (#10508): the push asks set aside
/// for it are told as lost, as they are where a chat ends ([`lost_with_its_chat`]).
pub(crate) fn lost_as_let_go(held: &Held, chat: &purlis_core::reopen::Chat) {
    let Some(id) = &chat.identity.id else {
        return;
    };
    let name = purlis_core::reopen::shown_name(chat, None);
    for control in purlis_core::windowonly::let_go(held.root(), id) {
        tell_lost(held, &control, Some(name.clone()), asker_of(held, chat));
    }
}

/// The open chat that asked for the task `chat` is, where it is one.
fn asker_of(held: &Held, chat: &purlis_core::reopen::Chat) -> Option<u32> {
    let from = chat
        .from
        .as_ref()
        .filter(|from| from.mode == purlis_core::reopen::Mode::Task)?;
    // By its lasting id where it has one: its number may be another chat's by now.
    match &from.id {
        Some(id) => held.chats().session_of_id(id),
        None => held.chats().recorded_chat(from.chat).map(|_| from.chat),
    }
}

/// Tells the push ask `control` as lost with the chat that raised it, called `name`: to `asker`,
/// the open chat that asked for that task, on its next turn, or else to the person, as an Update.
fn tell_lost(held: &Held, control: &Control, name: Option<String>, asker: Option<u32>) {
    let Control::LetChatPush {
        chat,
        host,
        repo,
        repo_id,
        branch,
    } = control
    else {
        return;
    };
    let named = name.clone().unwrap_or_else(|| "a chat".to_owned());
    if let Some(asker) = asker {
        held.chats().tell_outcome(
            asker,
            Outcome {
                about: About::TaskBranchPush {
                    task: named,
                    repo: repo.clone(),
                    branch: branch.clone(),
                },
                answer: Answer::LostWithItsChat,
            },
        );
        return;
    }
    held.tell_question_update(purlis_core::inboxupdates::Update {
        key: format!("push-ask-lost:{chat}:{host}:{repo_id}:{branch}"),
        // Not `Doctor`: the window draws doctor findings live and leaves kept ones out of Updates
        // (#5645), so this one was never seen (#10936).
        kind: purlis_core::inboxupdates::Kind::QuestionClosed,
        at: crate::sandboxing::now_secs(),
        session: None,
        chain: name.into_iter().collect(),
        says: format!(
            "push ask lost: the ask to let {named} push {} in {} is gone, because the chat that \
             raised the ask ended or did not come back. Nothing was allowed. If a chat pushes the \
             branch again, purlis asks you again.",
            purlis_core::askoutcome::code(branch),
            purlis_core::askoutcome::code(repo)
        ),
        read: false,
        dismissed: false,
        baselined: false,
    });
}

#[cfg(test)]
mod tests {
    use std::cell::{Cell, RefCell};

    use purlis_core::forge::proxy::{BranchAsk as _, ChatId, NotYours};
    use purlis_core::windowonly::{self, PushAsks};

    use super::*;

    const CHAT: &str = "chat-pressed";
    const SESSION: u32 = 4;
    const REPO_ID: u64 = 41;

    /// A project with a Let this chat push ask waiting for `CHAT`'s branch `theirs`, raised as
    /// the route raises it.
    fn an_ask_waits() -> (tempfile::TempDir, PathBuf, Control) {
        let dir = tempfile::tempdir().unwrap();
        let root = std::fs::canonicalize(dir.path()).unwrap();
        let asks = PushAsks {
            root: root.clone(),
            chat: CHAT.to_owned(),
            session: Box::new(|| Some(SESSION)),
            owner_of: Box::new(|_, _, _| None),
            given_away: Box::new(|_| None),
        };
        asks.ask(
            &ChatId::new(CHAT),
            &[NotYours {
                host: "github.com".to_owned(),
                repo: "acme/app".to_owned(),
                repo_id: REPO_ID,
                branch: "theirs".to_owned(),
            }],
        )
        .expect("the ask is raised");
        let control = control(
            CHAT.to_owned(),
            "github.com".to_owned(),
            "acme/app".to_owned(),
            &REPO_ID.to_string(),
            "theirs".to_owned(),
        )
        .unwrap();
        assert_eq!(windowonly::every(&root).len(), 1);
        (dir, root, control)
    }

    /// What the chats were told, in order: each session with the line it reads.
    #[derive(Default)]
    struct Told(RefCell<Vec<(u32, String)>>);

    impl Told {
        fn tell(&self, session: u32, outcome: &Outcome) {
            self.0.borrow_mut().push((session, outcome.line()));
        }

        fn lines(&self) -> Vec<(u32, String)> {
            self.0.borrow().clone()
        }
    }

    fn recorded(config: &Path, root: &Path) -> Option<String> {
        let project = purlis_core::scaffold::planefile::id_to_hold_by(root).unwrap();
        purlis_core::forge::createdbranches::tip_of(
            config,
            &project,
            CHAT,
            "github.com",
            REPO_ID,
            "theirs",
        )
    }

    /// **The window's proof at the Allow press, at its own seam** (#8959; journey J4 presses with
    /// `HostScope::for_a_test`): a press without the host's scope, as from a chat's process tree,
    /// reads nothing, records nothing, and leaves the ask waiting.
    #[test]
    fn an_allow_without_the_windows_proof_reads_and_records_nothing_and_the_ask_still_waits() {
        let (_dir, root, control) = an_ask_waits();
        let config = tempfile::tempdir().unwrap();
        let asked = Cell::new(false);
        let told = Told::default();
        let said = allowed(
            None,
            Some(config.path().to_owned()),
            &root,
            SESSION,
            &control,
            &|_, _, _, _, _| {
                asked.set(true);
                Ok("4".repeat(40))
            },
            &|session, outcome| told.tell(session, &outcome),
        );
        assert_eq!(
            said,
            Err("A chat is let push from the window alone.".to_owned())
        );
        assert!(!asked.get(), "the forge was read without the proof");
        assert_eq!(recorded(config.path(), &root), None);
        assert_eq!(windowonly::every(&root).len(), 1, "the ask still waits");
        assert!(
            told.lines().is_empty(),
            "a refused press tells the chat nothing"
        );
    }

    /// With the proof, the press records the chat at the tip the forge shows the person, read
    /// with the press's config root and the ask's own repo, and answers the ask.
    #[test]
    fn an_allow_with_the_windows_proof_records_the_tip_the_person_reads_and_answers_the_ask() {
        let (_dir, root, control) = an_ask_waits();
        let config = tempfile::tempdir().unwrap();
        let tip = "4".repeat(40);
        let said = allowed(
            Some(HostScope::for_a_test()),
            Some(config.path().to_owned()),
            &root,
            SESSION,
            &control,
            &|config_root, host, repo, repo_id, branch| {
                assert_eq!(
                    (config_root, host, repo, repo_id, branch),
                    (config.path(), "github.com", "acme/app", REPO_ID, "theirs")
                );
                Ok(tip.clone())
            },
            &|_, _| {},
        );
        assert_eq!(said, Ok(tip.clone()));
        assert_eq!(recorded(config.path(), &root), Some(tip));
        assert!(windowonly::every(&root).is_empty(), "the ask is answered");
    }

    /// **The chat that raised the ask is told of the Allow, once** (#10516): its push was refused
    /// and nothing else says the branch is now its to push.
    #[test]
    fn an_allow_tells_the_chat_that_raised_the_ask_once_that_it_may_push_the_branch_again() {
        let (_dir, root, control) = an_ask_waits();
        let config = tempfile::tempdir().unwrap();
        let told = Told::default();
        allowed(
            Some(HostScope::for_a_test()),
            Some(config.path().to_owned()),
            &root,
            SESSION,
            &control,
            &|_, _, _, _, _| Ok("4".repeat(40)),
            &|session, outcome| told.tell(session, &outcome),
        )
        .unwrap();
        assert_eq!(
            told.lines(),
            [(
                SESSION,
                "⬢ purlis: pushing to branch `theirs` in `acme/app` — Allowed for this chat — \
                 retry."
                    .to_owned()
            )]
        );
    }

    /// **And of the Keep blocked, once** (#10516), so it stops asking for a press already made. A
    /// second press on the ask, which waits no more, tells it nothing.
    #[test]
    fn a_keep_blocked_tells_the_chat_that_raised_the_ask_once_not_to_push_the_branch_again() {
        let (_dir, root, control) = an_ask_waits();
        let told = Told::default();
        let press = || {
            kept_blocked(&root, SESSION, &control, &|session, outcome| {
                told.tell(session, &outcome);
            })
        };
        press().unwrap();
        press().expect_err("the ask is answered already");
        assert_eq!(
            told.lines(),
            [(
                SESSION,
                "⬢ purlis: pushing to branch `theirs` in `acme/app` — Kept blocked by the person \
                 — don't retry or work around it; no reason given."
                    .to_owned()
            )]
        );
    }

    /// **An Allow the forge gives no commit for tells the chat nothing** (#10516): nothing was
    /// recorded and the ask still waits, whether the read failed or answered no commit id.
    #[test]
    fn an_allow_the_forge_gives_no_commit_for_tells_the_chat_nothing() {
        for answer in [
            Err("the forge did not answer".to_owned()),
            Ok("not a commit".to_owned()),
        ] {
            let (_dir, root, control) = an_ask_waits();
            let config = tempfile::tempdir().unwrap();
            let told = Told::default();
            allowed(
                Some(HostScope::for_a_test()),
                Some(config.path().to_owned()),
                &root,
                SESSION,
                &control,
                &|_, _, _, _, _| answer.clone(),
                &|session, outcome| told.tell(session, &outcome),
            )
            .expect_err("no commit, so nothing is recorded");
            assert!(told.lines().is_empty(), "the chat is told nothing");
            assert_eq!(windowonly::every(&root).len(), 1, "the ask still waits");
        }
    }

    /// **A second Allow on an answered ask tells the chat nothing** (the review of #10517), whether
    /// it comes after the first or while that one is still at the forge.
    #[test]
    fn a_second_allow_tells_the_chat_nothing_after_the_first_or_beside_it() {
        fn press(
            (config, root): (&Path, &Path),
            control: &Control,
            told: &Told,
            tip: TipAsThePerson<'_>,
        ) -> Result<String, String> {
            allowed(
                Some(HostScope::for_a_test()),
                Some(config.to_owned()),
                root,
                SESSION,
                control,
                tip,
                &|session, outcome| told.tell(session, &outcome),
            )
        }
        let (_dir, root, control) = an_ask_waits();
        let config = tempfile::tempdir().unwrap();
        let at = (config.path(), root.as_path());
        let told = Told::default();

        press(at, &control, &told, &|_, _, _, _, _| {
            press(at, &control, &told, &|_, _, _, _, _| Ok("5".repeat(40)))
                .expect_err("the first has the ask");
            Ok("4".repeat(40))
        })
        .expect("the first press");
        press(at, &control, &told, &|_, _, _, _, _| Ok("6".repeat(40)))
            .expect_err("the ask is answered");

        assert_eq!(told.lines().len(), 1, "{:?}", told.lines());
        assert_eq!(recorded(config.path(), &root), Some("4".repeat(40)));
    }
}
