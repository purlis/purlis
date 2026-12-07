// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The person's answers to Let this chat push a branch** (ADR 0128, amended 2026-11-23, #7363):
//! the window's half of `purlis_core::windowonly::let_chat_push`.
//!
//! A chat's update of a branch it has no record of raised the ask ([`PushAsks`]); [`allow_chat_push`]
//! is its **Allow** and [`keep_chat_push_blocked`] its **Keep blocked**. Allow records the chat as
//! the branch's owner at the commit the forge shows the person when they press
//! ([`crate::forgewiring::branch_tip_as_the_person`]), never one the chat claimed, and the tip rule
//! applies from there. Both are the window's alone (`WINDOW_ONLY`): a recorded owner is what lets
//! a chat move a branch, so no link, no chat and no command line may press it.
//!
//! [`PushAsks`]: purlis_core::windowonly::PushAsks

use std::path::{Path, PathBuf};

use purlis_core::forge::route::HostScope;
use purlis_core::windowonly::Control;

use crate::planes::{PlaneId, Planes};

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
    let root = planes.held(&plane)?.root().to_path_buf();
    let control = control(chat, host, repo, &repo_id, branch)?;
    // On a blocking thread: it asks the forge.
    tauri::async_runtime::spawn_blocking(move || {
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
        )
    })
    .await
    .map_err(|err| format!("letting the chat push did not finish: {err}"))?
}

/// How the forge shows a branch to the person now: `(config root, host, repo, repo id, branch)`
/// to its tip.
type TipAsThePerson<'a> = &'a dyn Fn(&Path, &str, &str, u64, &str) -> Result<String, String>;

/// **The Allow press, given the window's proof** `scope` ([`HostScope::claim`], which no chat's
/// process tree can make): without it nothing is read or recorded, and the ask still waits.
/// With it, the core records the chat at the tip `tip` reads as the person.
fn allowed(
    scope: Option<HostScope>,
    config_root: Option<PathBuf>,
    root: &Path,
    session: u32,
    control: &Control,
    tip: TipAsThePerson<'_>,
) -> Result<String, String> {
    let scope = scope.ok_or_else(|| "A chat is let push from the window alone.".to_owned())?;
    let config_root = config_root
        .ok_or_else(|| "purlis found no home directory to record the branch in".to_owned())?;
    let Control::LetChatPush {
        host,
        repo,
        repo_id,
        ..
    } = control
    else {
        return Err("This ask does not let a chat push.".to_owned());
    };
    purlis_core::windowonly::let_chat_push(
        &scope,
        &config_root,
        root,
        session,
        control,
        &|_, _, branch| tip(&config_root, host, repo, *repo_id, branch),
    )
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
    let root = planes.held(&plane)?.root().to_path_buf();
    let control = control(chat, host, repo, &repo_id, branch)?;
    purlis_core::windowonly::keep_push_blocked(&root, session, &control)
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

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
        );
        assert_eq!(
            said,
            Err("A chat is let push from the window alone.".to_owned())
        );
        assert!(!asked.get(), "the forge was read without the proof");
        assert_eq!(recorded(config.path(), &root), None);
        assert_eq!(windowonly::every(&root).len(), 1, "the ask still waits");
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
        );
        assert_eq!(said, Ok(tip.clone()));
        assert_eq!(recorded(config.path(), &root), Some(tip));
        assert!(windowonly::every(&root).is_empty(), "the ask is answered");
    }
}
