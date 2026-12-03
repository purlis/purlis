// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **Settings › Accounts › Protected branches** (#8747): the branches the person's Protect this
//! branch press protected, as `purlis_core::forge::protect`'s record lists them; Remove, which
//! deletes a branch's ruleset with the sign-in of the account that made it; and Forget it here,
//! which takes a branch off the list and changes nothing on the forge.
//!
//! Every command is the window's alone (`WINDOW_ONLY`): a chat that could remove a ruleset could
//! let a push of its own past the CI-file hold, and nothing here is any chat's to read.
//!
//! **Tier** (ADR 0069): the record is `forge-protected-branches.json` (Machine, device-bound);
//! nothing else is kept here.

use purlis_core::forge::accounts;
use purlis_core::forge::protect::{self, Protected};

use crate::forgeaccounts::config_root;

/// One protected branch, as Settings lists it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct ProtectedBranchRow {
    /// The account whose sign-in made the ruleset.
    pub account: String,
    pub host: String,
    pub repo: String,
    pub branch: String,
    /// The forge's id of the ruleset, as text, which Remove names.
    pub ruleset: String,
}

fn row_of(one: Protected) -> ProtectedBranchRow {
    ProtectedBranchRow {
        account: one.account,
        host: one.host,
        repo: one.repo,
        branch: one.branch,
        ruleset: one.ruleset.to_string(),
    }
}

/// **The branches the press protected**, oldest first.
#[tauri::command]
#[specta::specta]
pub async fn protected_branches() -> Result<Vec<ProtectedBranchRow>, String> {
    crate::answer(
        "protected_branches",
        "reading the protected branches",
        || {
            let root = config_root()?;
            Ok(protect::list(&root)?.into_iter().map(row_of).collect())
        },
    )
    .await
}

/// **Remove**: the ruleset `ruleset` of `repo` on `host` is deleted on the forge, with the sign-in
/// of the account that made it, and leaves the list. Where the forge refuses, a 404 included
/// (which GitHub also answers a sign-in that may not administer the repo), it stays listed and
/// the refusal is said: [`forget_protected_branch`] is the person's own step.
#[tauri::command]
#[specta::specta]
pub async fn unprotect_branch(host: String, repo: String, ruleset: String) -> Result<(), String> {
    crate::answer("unprotect_branch", "removing the protection", move || {
        let root = config_root()?;
        let ruleset = ruleset_of(&ruleset)?;
        let one = protect::list(&root)?
            .into_iter()
            .find(|one| {
                one.ruleset == ruleset
                    && one.host.eq_ignore_ascii_case(&host)
                    && one.repo.eq_ignore_ascii_case(&repo)
            })
            .ok_or_else(|| "purlis has no record of protecting that branch".to_owned())?;
        let account = accounts::listed(&root)?
            .into_iter()
            .find(|account| account.id == one.account)
            .ok_or_else(|| {
                format!(
                    "The account that protected {} is gone. Remove its ruleset in {}'s settings.",
                    one.branch, one.host
                )
            })?;
        let (forge, person) = crate::forgewiring::as_the_person(&root, &account)?;
        protect::remove(person.as_ref(), &forge, &one.repo, one.ruleset)?;
        protect::forget(&root, &one.host, &one.repo, one.ruleset)?;
        Ok(())
    })
    .await
}

/// A ruleset's id, as Settings sends it.
fn ruleset_of(ruleset: &str) -> Result<u64, String> {
    ruleset
        .parse()
        .map_err(|_| "that is not a ruleset purlis made".to_owned())
}

/// **Forget it here**: the record of ruleset `ruleset` of `repo` on `host` leaves the list, and
/// nothing is sent to the forge. The person's own step, after Remove was refused: where the
/// ruleset is still on the forge, it stays there.
#[tauri::command]
#[specta::specta]
pub async fn forget_protected_branch(
    host: String,
    repo: String,
    ruleset: String,
) -> Result<(), String> {
    crate::answer(
        "forget_protected_branch",
        "forgetting the protected branch",
        move || {
            let root = config_root()?;
            protect::forget(&root, &host, &repo, ruleset_of(&ruleset)?)?
                .map(|_| ())
                .ok_or_else(|| "purlis has no record of protecting that branch".to_owned())
        },
    )
    .await
}
