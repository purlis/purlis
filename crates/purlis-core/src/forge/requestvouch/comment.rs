// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The words of a vouch's comment** (#10648): what each recorded vouch posts on its request, and
//! why one is not. [`crate::forge::proxy::vouch_comment`] composes and screens it.
//!
//! The comment mirrors the record for a person reading the request. Every chat shares one forge
//! account, so nothing in purlis reads a comment to decide anything.

use std::fmt;
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;

use super::{NotRecorded, Verdict};
use crate::casefold::folded;

/// The longest summary a vouch may give, in characters.
pub const MOST_SUMMARY: usize = 500;

/// What a vouch's comment says. **It is posted on a forge, where anyone may read it.**
#[derive(Debug, Clone, Copy)]
pub struct Comment<'a> {
    /// The vouching chat's lasting id, never the number of its run.
    pub chat: &'a str,
    /// Its title, else its persona, where it has either. It is left out where it can't be posted.
    pub title: Option<&'a str>,
    /// The chat that pushed the head, by its title or persona where it has either.
    pub owner: Option<&'a str>,
    /// That chat's lasting id: what it is named by where it has no title that can be posted.
    pub owner_id: &'a str,
    pub verdict: Verdict,
    /// The head's full commit id.
    pub sha: &'a str,
    pub summary: &'a str,
    /// The project's folder, whose path is never posted.
    pub project: &'a Path,
}

impl Comment<'_> {
    /// The field that is not of the one shape purlis gives it, where one is not. Each stands in a
    /// code span unscreened, so nothing else may be there.
    pub(crate) fn misshapen(&self) -> Option<&'static str> {
        let an_id = |id: &str| crate::reopen::a_ulid(id).as_deref() == Some(id);
        [
            ("chat", an_id(self.chat)),
            ("head owner", an_id(self.owner_id)),
            (
                "commit",
                crate::forge::createdbranches::is_commit_id(self.sha),
            ),
        ]
        .into_iter()
        .find_map(|(field, usable)| (!usable).then_some(field))
    }

    /// The summary as the comment holds it: the draft ends its sentence itself.
    pub(crate) fn posted_summary(&self) -> &str {
        match self.summary.strip_suffix('.') {
            Some(rest) if !rest.trim().is_empty() => rest,
            _ => self.summary,
        }
    }

    /// The comment. What a chat wrote stands in code spans, where neither forge reads a mention, a
    /// link or a reference.
    pub(crate) fn drafted(&self) -> String {
        let said = match self.verdict {
            Verdict::Ready => "ready",
            Verdict::NotReady => "not ready",
        };
        let chat = match self.title {
            Some(title) => format!("`{title}` (`{}`)", self.chat),
            None => format!("`{}`", self.chat),
        };
        format!(
            "purlis: the chat {chat} said this request is {said} at `{sha}`. The chat that pushed \
             it: `{owner}`. `{summary}`. The account's owner has not reviewed it. This mirrors \
             purlis's record; purlis's own record decides, not this comment.",
            owner = self.owner.unwrap_or(self.owner_id),
            summary = self.posted_summary(),
            sha = self.sha.get(..12).unwrap_or(self.sha)
        )
    }
}

/// What keeps a text out of a comment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fault {
    Empty,
    LineBreak,
    /// It is this many characters long, more than [`MOST_SUMMARY`].
    TooLong(usize),
    /// It would end the code span the text stands in, and what follows could name a person.
    Backtick,
    /// A character that is not drawn, or that turns round the words after it.
    Unseen,
    /// A word that opens it with a slash, a bot's command or a label a bot acts on, on either forge.
    Command,
    /// The name of a bot that merges, wherever it stands: a bot may look for its name anywhere.
    BotName,
    Secret,
    /// What may be a path of this project's, of its workspaces, of its vaults or of a home folder. A
    /// word that only looks like one is refused too.
    PrivatePath,
    /// What may be an absolute path, whose text can't say whether it is private.
    AbsolutePath,
}

/// **Why no comment was composed**, so nothing is recorded either. Its words never quote the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotPostable {
    Summary(Fault),
    /// The whole comment has it, and no part of it alone does.
    Whole(Fault),
    /// This field, which purlis fills in, is not of the shape it gives one.
    Unusable(&'static str),
}

impl fmt::Display for NotPostable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (what, fault) = match self {
            Self::Summary(fault) => ("the summary", fault),
            Self::Whole(fault) => ("the comment as a whole", fault),
            Self::Unusable(field) => return NotRecorded::Incomplete(field).fmt(f),
        };
        write!(f, "Nothing was recorded: {what} ")?;
        match fault {
            Fault::Empty => f.write_str("is empty")?,
            Fault::LineBreak => f.write_str("has a line break")?,
            Fault::TooLong(long) => {
                write!(
                    f,
                    "is {long} characters long, and {MOST_SUMMARY} is the most"
                )?;
            }
            Fault::Backtick => f.write_str("has a backtick")?,
            Fault::Unseen => f.write_str("has a character that can't be seen")?,
            Fault::Command => f.write_str("has a command or a label a bot may act on")?,
            Fault::BotName => f.write_str("names a bot that merges")?,
            Fault::Secret => f.write_str("reads as if it holds a secret")?,
            Fault::PrivatePath => f.write_str(
                "has what may be a private path (a ~ before a slash, or a word with -home- or \
                 -users- in it, reads as one)",
            )?,
            Fault::AbsolutePath => f.write_str(
                "has what may be an absolute path (a system folder's name, such as /tmp/ or \
                 /usr/, reads as one inside a longer path or a web address too)",
            )?,
        }
        f.write_str(match self {
            Self::Whole(_) => ". purlis posts it on the request. Vouch again with other words.",
            _ => ". purlis posts it on the request. Vouch again with one line that can be posted.",
        })
    }
}

impl std::error::Error for NotPostable {}

/// A home folder's path (one a tool flattened into a name included), one from a home folder
/// (`~/x`, `~name/x`, `$HOME/x`), or one through the project's `workspaces/`. Read of folded text.
static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"/users/|/home/|\\users\\|-users-|-home-|~[\w.-]*[/\\]|\$[a-z_]\w*[/\\]|\bworkspaces[/\\]\S",
    )
    .expect("a pattern this module wrote")
});

/// Whether `text` names a path that is this computer's own business: one under `project` or a home
/// folder, a workspace's, or a vault's. Case is folded, as this computer's disk may fold it.
pub(crate) fn names_a_private_path(text: &str, project: &Path) -> bool {
    // The project's folder as it was opened, and as the disk spells it.
    let real = std::fs::canonicalize(project).ok();
    let home = dirs::home_dir();
    let read = folded(text);
    PRIVATE.is_match(&read)
        || [Some(project), real.as_deref(), home.as_deref()]
            .into_iter()
            .flatten()
            .map(|folder| folded(&folder.display().to_string()))
            .any(|folder| folder.len() > 1 && read.contains(&folder))
        || crate::leakguard::vault_path_matches(text)
        || [Some(project), real.as_deref()]
            .into_iter()
            .flatten()
            .any(|plane| {
                let known = crate::report::Known {
                    plane: Some(plane.display().to_string()),
                    home: dirs::home_dir().map(|home| home.display().to_string()),
                    ..Default::default()
                };
                !known.scrub(text).1.is_empty()
            })
}

/// An absolute path with something written straight before it: the first slash of a flag
/// (`-I/x`), or a folder that systems keep at their root, wherever in a path or a web address it
/// is. `bin`, `lib` and `run` are left out, since a repo has folders of those names. Read of folded
/// text.
static GLUED: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        (?: ^ | [^\w./*-] ) -+ (?: [a-z] [\w.*+-]* )? /\S
        | / (?: applications | cores | dev | etc | library | media | mnt | net | nix | opt
              | private | proc | root | run/user | sbin | srv | sys | system | tmp | usr | var
              | volumes ) /",
    )
    .expect("a pattern this module wrote")
});

/// Whether `text` holds what may be an absolute path: a `/` that something follows and that stands
/// neither between two parts of a relative path nor in the `://` of a web address, a system
/// folder's name between slashes whatever is before them ([`GLUED`]), or a Windows drive's or
/// share's opening. **Any slash this can't place is one**.
pub(crate) fn may_hold_an_absolute_path(text: &str) -> bool {
    static WEB: LazyLock<Regex> = LazyLock::new(|| {
        Regex::new(r"(?i)\bhttps?://([a-z0-9])").expect("a pattern this module wrote")
    });
    let text = WEB.replace_all(text, "$1");
    if text.contains(":\\") || text.contains(r"\\") || GLUED.is_match(&folded(&text)) {
        return true;
    }
    let mut before = None;
    let mut rest = text.chars().peekable();
    while let Some(c) = rest.next() {
        let joins =
            before.is_some_and(|b: char| b.is_alphanumeric() || matches!(b, '_' | '-' | '.' | '*'));
        if c == '/' && !joins && rest.peek().is_some_and(|after| !after.is_whitespace()) {
            return true;
        }
        before = Some(c);
    }
    false
}
