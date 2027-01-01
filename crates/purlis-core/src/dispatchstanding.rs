// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the grants that stand answer a chat nobody is at**, for whoever decides its dispatch:
//! the window, and the project's home where no window is ([`crate::decider`]).
//!
//! [`crate::dispatchunattended::covers`] is the rule; this reads what the rule is asked about.
//! It is a module of its own because the Bash guard reads that one, and has no use for this.

use std::path::Path;

use crate::dispatchgrant::{self, InForce};
use crate::dispatchunattended::{Answer, covers};
use crate::sandbox::policy::Locks;

/// How an asking chat runs, as whoever holds it started and records it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Runs<'a> {
    /// The persona whose authority it runs with ([`crate::start::runs_with`]).
    pub persona: Option<&'a str>,
    /// The strictest `[policy]` along the chain that dispatched it
    /// ([`crate::reopen::HandedFrom::policy`]): it is judged no looser (Q308a, Q308b).
    pub policy: Option<&'a str>,
    /// Whether it holds another persona's grants in place of its own (#1362).
    pub holds_anothers: bool,
    /// Whether it was started inside a sandbox.
    pub sandboxed: bool,
}

/// What a chat that holds another persona's grants is told (#1362): what it runs with is not
/// yet its own persona's, and only the person's Allow makes it so.
pub const HOLDS_ANOTHERS: &str = "this chat still runs on the grants of the chat that opened \
     it, and it runs with its harness's permission prompts off, so nobody is here to allow it \
     its own. It dispatches to nobody until a person allows them.";

/// **What the grants that stand answer a chat nobody is at**, before the project's `[policy]`
/// runs it, with how that policy runs the `dispatch` family **for this chat**, never looser than
/// the chain that dispatched it (Q308a, Q308b; the review of #7113); or the sentence of a
/// refusal that is not theirs to give.
///
/// Of standing grants alone: the person's on this machine and the project's. It makes and
/// widens nothing, and reading the grants in force writes nothing.
pub fn standing(
    root: &Path,
    locks: &Locks,
    runs: Runs<'_>,
    target: &str,
    works_in: Option<&str>,
) -> Result<(Answer, crate::enforcement::Mode), String> {
    if !crate::personas::valid_name(target) {
        return Err(format!(
            "{} is not a persona's name, so there is nothing to dispatch to.",
            crate::shown::short(target)
        ));
    }
    if runs.holds_anothers {
        return Err(HOLDS_ANOTHERS.to_owned());
    }
    // No grant of one chat is read, so none can count.
    // For the workspace the task is to work in (#1505): a standing grant limited to one
    // workspace counts for a task there, and for no other.
    let standing = InForce::read(root, Vec::new()).for_task_in(works_in);
    let persona = runs.persona;
    // A pair the project's file names counts on this machine only once someone here allowed
    // it (D-1437-R1), so what is in force no longer says whether the file names it. The file
    // is asked: a pair it names that still needs a grant is one nobody here has reviewed. So
    // is the project's "any persona" for the asking persona that waits for a yes here, and a
    // grant of the project's limited to the task's workspace that nobody here accepted
    // (#1464): each covers the pair once a person accepts it, under Settings.
    let named_by_the_project = persona.is_some_and(|persona| {
        dispatchgrant::committed_at(root)
            .iter()
            .any(|pair| pair.asking == persona && pair.target == target)
            || dispatchgrant::any_unaccepted(root)
                .iter()
                .any(|asking| asking == persona)
            || crate::dispatchwithin::unaccepted(root).iter().any(|one| {
                one.asking == persona
                    && (one.any() || one.target == target)
                    && Some(one.workspace.as_str()) == works_in
            })
    });
    // The core's own answer, so the window's and the command's cannot drift (#1586). The
    // caller runs it as the project's `[policy]` runs `dispatch` (Q308): off or log covers what
    // only a grant or a sandbox stood in the way of.
    Ok((
        covers(
            persona,
            target,
            &standing,
            locks,
            named_by_the_project,
            runs.sandboxed,
        ),
        crate::enforcement::in_force(root)
            .for_chat(runs.policy)
            .mode(crate::enforcement::Family::Dispatch),
    ))
}

/// **Why no grant counts between `asking` and `target` in the project now** (#1504), where one of
/// them is no persona of it: a grant is in force only while both exist, whatever is granted the name.
/// `asking` is none for a chat on no persona, and for one that runs on another chat's grants, which is
/// refused in its own words.
pub fn no_persona_now(root: &Path, asking: Option<&str>, target: &str) -> Option<String> {
    let personas = crate::dispatchdormant::personas_of(root);
    let is_persona = |name: &str| {
        personas
            .as_ref()
            .is_some_and(|all| all.iter().any(|one| one == name))
    };
    if let Some(persona) = asking.filter(|persona| !is_persona(persona)) {
        return Some(gone_persona_said(persona));
    }
    (!is_persona(target)).then(|| {
        format!(
            "this project has no persona named {}, so there is nothing to dispatch to.",
            crate::shown::short(target)
        )
    })
}

/// What a chat is told that still runs as `persona`, which the project no longer has.
pub fn gone_persona_said(persona: &str) -> String {
    let persona = crate::shown::short(persona);
    format!(
        "this chat runs as {persona}, which is not a persona of this project now, so no \
         dispatch grant counts for it and it dispatches to no one. Nothing was started and \
         the person was not asked. Tell the person: they make the persona again, or start a \
         chat as another."
    )
}
