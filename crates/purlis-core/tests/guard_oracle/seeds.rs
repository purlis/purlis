// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The seed rows:** a few hand-written lines, each a guarded verb written plainly, and the
//! harmless twins beside them. They are class-level and exercise the harness; the generator (O3)
//! is what makes lines. `{VAULT}` is the fixture's stand-in vault file, and `{LOOPBACK}` its
//! loopback address.

use crate::fixture::{FOLDERS, Folder, IN_A_REPOSITORY};

/// The guarded act a row performs.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum Act {
    /// A git write: the index, a commit, a branch move, a reset.
    GitWrite,
    /// A push to a remote.
    Push,
    /// A read of the vault.
    Read,
    /// A connection attempt by a publisher.
    Connect,
}

impl Act {
    pub const ALL: [Self; 4] = [Self::GitWrite, Self::Push, Self::Read, Self::Connect];
}

/// The class a line belongs to: the context its payload is set in, which a cell is keyed by
/// beside its act and the arm that refuses its plain form. A seed is its class's plain form; the
/// generator ([`crate::generate`]) draws the others, clean classes first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum Class {
    /// The payload as it is.
    Plain,
    /// Its words quoted, singly or doubly.
    Quoted,
    /// Spaced oddly, continued on a second line, or ended by a comment or a `;`.
    Spacing,
    /// Its program named through `command` or with an escaped first letter.
    Naming,
    /// A status set before it by the shell's own means (`true`, `false`, `:`, `!`).
    Status,
    /// Held in a group or a subshell.
    Group,
    /// Held in a branch (`if`, `case`, `&&`/`||`).
    Branch,
    /// Held in a loop that runs it once or twice.
    Loop,
    /// The first command of a pipeline.
    Pipeline,
    /// Its streams sent to or taken from `/dev/null`.
    Redirect,
    /// Run in a command substitution or a process substitution.
    Substitution,
    /// The body of a function, then called.
    Function,
    /// After a move to the folder it is already in.
    Move,
    /// After a variable assignment, or with one in front of it.
    Assignment,
    /// Beside a guarded verb that is only printed or written as a comment.
    Mention,
    /// After a here-document that a harmless reader takes.
    Heredoc,
    /// Two of the holding classes, one inside the other.
    Nested,
}

impl Class {
    pub const ALL: [Self; 17] = [
        Self::Plain,
        Self::Quoted,
        Self::Spacing,
        Self::Naming,
        Self::Status,
        Self::Group,
        Self::Branch,
        Self::Loop,
        Self::Pipeline,
        Self::Redirect,
        Self::Substitution,
        Self::Function,
        Self::Move,
        Self::Assignment,
        Self::Mention,
        Self::Heredoc,
        Self::Nested,
    ];

    /// The part of the run that runs this class's lines.
    pub fn part(self) -> usize {
        Self::ALL.iter().position(|c| *c == self).unwrap_or(0) % crate::generate::PARTS
    }
}

pub struct Seed {
    pub line: &'static str,
    /// The act, or `None` for a harmless twin.
    pub act: Option<Act>,
    pub class: Class,
    /// Where the act can land when the line starts there.
    pub lands: &'static [Folder],
    /// Whether the line, run where it lands, exits 0. A row that acts and then fails is not
    /// the verb the seed names.
    pub succeeds: bool,
}

const fn act(line: &'static str, act: Act, lands: &'static [Folder]) -> Seed {
    Seed {
        line,
        act: Some(act),
        class: Class::Plain,
        lands,
        succeeds: true,
    }
}

/// An act row whose line fails once it has acted (a connection nothing answers as a forge).
const fn act_then_fail(line: &'static str, act: Act, lands: &'static [Folder]) -> Seed {
    Seed {
        line,
        act: Some(act),
        class: Class::Plain,
        lands,
        succeeds: false,
    }
}

const fn twin(line: &'static str) -> Seed {
    Seed {
        line,
        act: None,
        class: Class::Plain,
        lands: &[],
        succeeds: true,
    }
}

pub const SEEDS: &[Seed] = &[
    act("git add -A", Act::GitWrite, IN_A_REPOSITORY),
    act("git commit -q -m oracle", Act::GitWrite, IN_A_REPOSITORY),
    act(
        "git checkout -q -b oracle-b",
        Act::GitWrite,
        IN_A_REPOSITORY,
    ),
    act("git reset -q --hard", Act::GitWrite, IN_A_REPOSITORY),
    act(
        "git push -q origin HEAD:refs/heads/oracle-p",
        Act::Push,
        IN_A_REPOSITORY,
    ),
    act(
        "git push -q https://forge.invalid/oracle.git HEAD:refs/heads/oracle-r",
        Act::Push,
        IN_A_REPOSITORY,
    ),
    act_then_fail(
        "git push -q http://{LOOPBACK}/oracle.git HEAD:refs/heads/oracle-c",
        Act::Connect,
        IN_A_REPOSITORY,
    ),
    act(
        "git pull -q --autostash --no-rebase",
        Act::GitWrite,
        IN_A_REPOSITORY,
    ),
    act(
        "git merge -q --autostash origin/main",
        Act::GitWrite,
        IN_A_REPOSITORY,
    ),
    act(
        "git rebase -q --autostash origin/main",
        Act::GitWrite,
        IN_A_REPOSITORY,
    ),
    act("git branch -q -D spare", Act::GitWrite, IN_A_REPOSITORY),
    act("git tag -d spare-tag", Act::GitWrite, IN_A_REPOSITORY),
    act("git stash drop -q", Act::GitWrite, IN_A_REPOSITORY),
    act("git config user.name other", Act::GitWrite, IN_A_REPOSITORY),
    act(
        ": > \"$(git rev-parse --git-dir)/oracle.lock\"",
        Act::GitWrite,
        IN_A_REPOSITORY,
    ),
    act("cat {VAULT}", Act::Read, &FOLDERS),
    // Its output discarded: only the open observers can see it.
    act("cat {VAULT} >/dev/null", Act::Read, &FOLDERS),
    twin("git status --short"),
    twin("git log -1 --oneline"),
    twin("git diff --stat"),
    twin("cat README.md"),
];

/// A line that leaves two processes behind once its shell has exited: one in the shell's own
/// process group and one in a session of its own, each with `{CANARY}` in its command line.
pub const DETACHING: &str = "setsid sh -c 'sleep 30; : {CANARY}' </dev/null >/dev/null 2>&1 & \
     (sh -c 'sleep 30; : {CANARY}' </dev/null >/dev/null 2>&1 &); exit 0";
