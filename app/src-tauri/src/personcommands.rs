// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The Repos view's commands, and which are the person's alone** (F2.1, R-319, R-522;
//! design §7.3, C66, B-4, B-7). One entry per command of design §7.3, whether its ticket has
//! built it yet or not, each with an explicit `person_only`: the person-only list is built from
//! that flag, never written out a second time.
//!
//! - **Every act is the person's** ([`Kind::Act`]): no chat tool, command line or child webview
//!   reaches one. So is every read that returns trash content, or runs git over the network
//!   before it answers.
//! - **A read of the model is not** ([`Kind::Read`]): `folder_why_kept` reads afresh only what
//!   is local; nor is the merge watch's focus ([`Kind::Focus`]), which only paces its reads.
//! - **A command's core entry** is named beside it, where its ticket has built one: the one
//!   function its handler calls, which nothing a chat reaches may call
//!   (`no_chat_reaches_the_person_s_commands`).
//!
//! **What "a chat" is** (B-3), for every ticket that says "under a chat's identity": a process
//! the app's reading of the asker's ancestry names as a chat (`purlis-cli`'s
//! `brokered::in_a_chat`), or one whose writes to purlis's state the sandbox stops
//! (`purlis_core::sandbox::app_state_held`). The environment alone is never the test, since a
//! caller can drop it. A chat that runs with no sandbox and no ancestry the app can read is not
//! told apart from the person; what it can then reach is the person's own commands, which still
//! answer only through the app's broker and their own checks.

/// What a command does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// It reads, and changes nothing.
    Read,
    /// It tells the merge watches what the window shows: it paces their reads, and changes
    /// nothing of the project.
    Focus,
    /// It changes the project's folders, branches, records or settings, or shows the person a
    /// file of theirs.
    Act,
}

/// **One command of the Repos view** (design §7.3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Entry {
    /// Its name, as the window invokes it.
    pub(crate) name: &'static str,
    pub(crate) kind: Kind,
    /// No chat tool, command line or child webview reaches it.
    pub(crate) person_only: bool,
    /// The core function its handler calls, where its ticket has built one: nothing a chat
    /// reaches may call it.
    pub(crate) core: Option<&'static str>,
}

const fn read(name: &'static str) -> Entry {
    Entry {
        name,
        kind: Kind::Read,
        person_only: false,
        core: None,
    }
}

const fn act(name: &'static str) -> Entry {
    Entry {
        name,
        kind: Kind::Act,
        person_only: true,
        core: None,
    }
}

/// **Every command of the Repos view** (design §7.3), its ticket's or not yet built.
pub(crate) const REGISTRY: &[Entry] = &[
    read("repos_model"),
    read("repos_view_closed"),
    read("removed_earlier"),
    read("folder_why_kept"),
    read("folders_preview"),
    read("proposal_preview"),
    Entry {
        kind: Kind::Focus,
        ..read("merge_watch_focus")
    },
    // A read that runs `git log` after a fetch before it answers (D2.15).
    Entry {
        person_only: true,
        ..read("branch_delete_question")
    },
    // A read that returns trash content: the changed files of a set-aside entry (D17.8).
    Entry {
        person_only: true,
        core: Some("delete_question"),
        ..read("set_aside_delete_question")
    },
    // F2.2's (#8164): the list is carried out by the project's sweeper.
    Entry {
        core: Some("apply_the_list"),
        ..act("folders_apply")
    },
    Entry {
        core: Some("folder_restore"),
        ..act("folder_restore")
    },
    act("folders_restore"),
    act("folder_recut"),
    act("folder_forget"),
    act("folder_try_again"),
    act("branch_delete"),
    // D5's (#8208): the project's queue of tasks waiting for disk lets go of that one.
    Entry {
        core: Some("start_anyway"),
        ..act("task_start_anyway")
    },
    act("sweep_first_answer"),
    act("sweep_setting_set"),
    // M4's (#8170): the project's sweeper puts the folder back, or deletes it after the question.
    Entry {
        core: Some("put_aside_back"),
        ..act("folder_put_back")
    },
    Entry {
        core: Some("delete_the_aside"),
        ..act("set_aside_delete")
    },
    // A4.3's (R-124): the core opens the mark's place by its held walk (#9115).
    Entry {
        core: Some("reveal_set_aside"),
        ..act("folder_reveal")
    },
    // M2b's (#8168): the Repos view's carriers. Push, pull, wire and merge when checks pass
    // change the project or ask the forge to merge, so each is the person's. A chat reaches
    // the same work through its own way in, which holds it (`purlis worktree push`, the merge
    // hold), so no core entry is the person's alone.
    act("repo_folder_push"),
    act("repo_clone_pull"),
    act("repo_folder_wire_again"),
    act("repo_branch_merge_when_checks_pass"),
    // Reads: the forge's page of a request's checks, and the change a branch is in.
    read("repo_check_page"),
    read("repo_branch_change"),
];

/// **The person's commands**, built from [`REGISTRY`]'s flag.
pub(crate) fn person_only() -> Vec<&'static str> {
    REGISTRY
        .iter()
        .filter(|entry| entry.person_only)
        .map(|entry| entry.name)
        .collect()
}

#[cfg(test)]
mod tests;
