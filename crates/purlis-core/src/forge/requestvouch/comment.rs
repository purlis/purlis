// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The words of a vouch's comment** (#10648): what each recorded vouch posts on its request, and
//! why one is not. [`crate::forge::proxy::vouch_comment`] composes and screens it.
//!
//! The comment mirrors the record for a person reading the request. Every chat shares one forge
//! account, so nothing in purlis reads a comment to decide anything.

use std::fmt;
use std::path::Path;

use super::Verdict;

/// The longest summary a vouch may give, in characters.
pub const MOST_SUMMARY: usize = 500;

/// What a vouch's comment says. **It is posted on a forge, where anyone may read it.**
#[derive(Debug, Clone, Copy)]
pub struct Comment<'a> {
    /// The vouching chat's lasting id, never the number of its run.
    pub chat: &'a str,
    /// Its title, else its persona, where it has either.
    pub title: Option<&'a str>,
    /// The chat that pushed the head, by its title or persona where it has either.
    pub owner: Option<&'a str>,
    /// That chat's lasting id: what it is named by where its title can't be posted.
    pub owner_id: &'a str,
    pub verdict: Verdict,
    /// The head's full commit id.
    pub sha: &'a str,
    pub summary: &'a str,
    /// The project's folder, whose path is never posted.
    pub project: &'a Path,
}

impl Comment<'_> {
    /// The comment, the head owner named as `owner`. What a chat wrote stands in code spans, where
    /// neither forge reads a mention, a link or a reference.
    pub(crate) fn drafted(&self, owner: &str) -> String {
        let said = match self.verdict {
            Verdict::Ready => "ready",
            Verdict::NotReady => "not ready",
        };
        let chat = match self.title {
            Some(title) => format!("`{title}` (`{}`)", self.chat),
            None => format!("`{}`", self.chat),
        };
        // The draft ends the summary's sentence itself.
        let summary = match self.summary.strip_suffix('.') {
            Some(rest) if !rest.trim().is_empty() => rest,
            _ => self.summary,
        };
        format!(
            "purlis: the chat {chat} said this request is {said} at `{sha}`. The chat that pushed \
             it: `{owner}`. `{summary}`. The account's owner has not reviewed it. This mirrors \
             purlis's record; purlis's own record decides, not this comment.",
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
    /// A quick action, a bot's command or a label a bot acts on, on either forge.
    Command,
    Secret,
    /// A path of this project's, of its vaults or of a home folder.
    PrivatePath,
}

/// **Why no comment was composed**, so nothing is recorded either. Its words never quote the text.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotPostable {
    Summary(Fault),
    /// The vouching chat's own title.
    Title(Fault),
}

impl fmt::Display for NotPostable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (what, fault) = match self {
            Self::Summary(fault) => ("the summary", fault),
            Self::Title(fault) => ("this chat's title", fault),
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
            Fault::Secret => f.write_str("reads as if it holds a secret")?,
            Fault::PrivatePath => f.write_str("names a private path on this computer")?,
        }
        f.write_str(match self {
            Self::Summary(_) => {
                ". purlis posts it on the request. Vouch again with one line that can be posted."
            }
            Self::Title(_) => {
                ". purlis posts it on the request. The person can rename this chat; then vouch \
                 again."
            }
        })
    }
}

impl std::error::Error for NotPostable {}

/// Whether `text` names a path that is this computer's own business: one under `project` or a home
/// folder, or a vault's.
pub(crate) fn names_a_private_path(text: &str, project: &Path) -> bool {
    // The project's folder as it was opened, and as the disk spells it.
    let real = std::fs::canonicalize(project).ok();
    text.contains("~/")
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
