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
use unicode_normalization::UnicodeNormalization as _;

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
                "has what may be a private path (a ~ before a slash, a folder in home/ or users/, \
                 or a word with -home- or -users- in it, reads as one)",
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

/// What becomes of a `%HH` that decodes to no character.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Undecodable {
    /// It is read as one unknown character.
    Replaced,
    /// It stays as it is written: it may be no encoding at all.
    Kept,
}

/// `text` with one turn of its disguises undone: its percent-encoding decoded, however often it
/// was encoded, then each character a reader takes for a slash or a `~` as that one, and any other
/// in its compatibility form. A text with none comes back as it is.
pub(crate) fn undisguised(text: &str, undecodable: Undecodable) -> String {
    let decoded = percent_decoded(text, undecodable);
    let mut plain = String::with_capacity(decoded.len());
    let mut before = None;
    let mut rest = decoded.chars().peekable();
    while let Some(c) = rest.next() {
        let joins = [before, rest.peek().copied()]
            .into_iter()
            .all(|beside| beside.is_some_and(|b| b.is_ascii_alphanumeric()));
        match looks_like(c, joins) {
            Some(shape) => plain.push(shape),
            // A fraction's own slash is part of a number.
            None if c.nfkc().any(|part| part == '\u{2044}') => plain.push(c),
            None => plain.extend(c.nfkc()),
        }
        before = Some(c);
    }
    plain
}

/// How many turns of [`undisguised`] a text is read for.
pub(crate) const MOST_TURNS: usize = 8;

/// `path` with every turn of its disguises undone, as far as a text is read.
fn wholly_undisguised(path: &str) -> String {
    let mut plain = path.to_owned();
    for _ in 0..MOST_TURNS {
        let next = undisguised(&plain, Undecodable::Kept);
        if next == plain {
            break;
        }
        plain = next;
    }
    plain
}

/// The slash or `~` that `c` is drawn as, by Unicode's table of confusables. A letter or a number
/// is what it is wherever ordinary words may hold it, so it is read as one only where it `joins`
/// parts that make no such word.
fn looks_like(c: char, joins: bool) -> Option<char> {
    if c.is_ascii() || (c.is_alphanumeric() && !joins) {
        return None;
    }
    let mut shape = unicode_security::skeleton(c.encode_utf8(&mut [0; 4])).collect::<Vec<_>>();
    shape
        .pop()
        .filter(|only| shape.is_empty() && matches!(only, '/' | '\\' | '~'))
}

/// `text` with every `%HH` decoded, one that decoding itself spells included. It is one pass, where
/// decoding again and again would read a text of nested escapes once for each.
fn percent_decoded(text: &str, undecodable: Undecodable) -> String {
    let digit = |byte: u8| char::from(byte).to_digit(16);
    let mut read: Vec<u8> = Vec::with_capacity(text.len());
    for byte in text.bytes() {
        read.push(byte);
        while let [.., b'%', high, low] = read[..]
            && let Some(decoded) = digit(high)
                .zip(digit(low))
                .and_then(|(high, low)| u8::try_from(high * 16 + low).ok())
        {
            read.truncate(read.len() - 3);
            read.push(decoded);
        }
    }
    if undecodable == Undecodable::Replaced {
        return String::from_utf8_lossy(&read).into_owned();
    }
    let mut kept = String::with_capacity(read.len());
    for chunk in read.utf8_chunks() {
        kept.push_str(chunk.valid());
        // Only an escape gives a byte that is of no character.
        kept.extend(chunk.invalid().iter().map(|byte| format!("%{byte:02X}")));
    }
    kept
}

/// A home folder's path (one a tool flattened into a name included), one from a home folder
/// (`~/x`, `~name/x`, `$HOME/x`) or from a Windows variable in any shell's syntax, one that goes on
/// past a folder in `home/` or `users/` with no slash before it, or one through the project's
/// `workspaces/`. A placeholder for the folder's name is no name. Read of folded text.
static PRIVATE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        /users/ | /home/ | \\users\\ | -users- | -home-
        | ~[\w.-]*[/\\]
        | \$(?:env:)?[a-z_]\w*[/\\] | \$\{[^}\s]*\}\\
        | %[a-z_][^%\s]*%[/\\] | ![a-z_][^!\s]*![/\\]
        | \b(?:users|home)[/\\]+[^\s/\\:*{<\[$%][^\s/\\]*[/\\]
        | \bworkspaces[/\\]\S",
    )
    .expect("a pattern this module wrote")
});

/// `text` with each run of slashes, of either kind, as one `/`.
fn with_one_separator(text: &str) -> String {
    let mut plain = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '/' | '\\' if plain.ends_with('/') => {}
            '/' | '\\' => plain.push('/'),
            _ => plain.push(c),
        }
    }
    plain
}

/// A folder whose path is this computer's own business.
#[derive(Debug)]
struct Own {
    /// Its path, folded.
    path: String,
    /// The same with [one separator](with_one_separator), and without the slash or the drive it
    /// opens with. None for a path of one folder, which is a word like any other without them.
    bare: Option<String>,
}

impl Own {
    fn of(path: &str) -> Self {
        let path = folded(path);
        let plain = with_one_separator(&path);
        let bare = plain
            .trim_start_matches(|c| c != '/')
            .trim_matches('/')
            .to_owned();
        Self {
            path,
            bare: bare.contains('/').then_some(bare),
        }
    }

    /// Whether `read`, or `plain`, which is `read` with one separator, holds its path. Without its
    /// opening it is not read as part of a longer name.
    fn is_in(&self, read: &str, plain: &str) -> bool {
        self.path.len() > 1
            && (read.contains(&self.path)
                || self.bare.as_deref().is_some_and(|bare| {
                    plain.match_indices(bare).any(|(at, _)| {
                        !plain[..at].ends_with(char::is_alphanumeric)
                            && !plain[at + bare.len()..].starts_with(char::is_alphanumeric)
                    })
                }))
    }
}

/// The folders whose paths are never posted, resolved once for every text read against them.
#[derive(Debug)]
pub(crate) struct OwnFolders {
    /// The project's folder, as it was opened and as the disk spells it, and the home folder: each
    /// as it is spelled, and as a text that holds it reads once [undisguised](wholly_undisguised).
    folders: Vec<Own>,
    /// The project's folder, both ways, as a report's scrubber knows it.
    known: Vec<crate::report::Known>,
}

impl OwnFolders {
    pub(crate) fn of(project: &Path) -> Self {
        let real = std::fs::canonicalize(project).ok();
        let home = dirs::home_dir();
        let projects = [Some(project), real.as_deref()];
        Self {
            folders: projects
                .into_iter()
                .chain([home.as_deref()])
                .flatten()
                .flat_map(|folder| {
                    let spelled = folder.display().to_string();
                    let plain = wholly_undisguised(&spelled);
                    let changed = plain != spelled;
                    std::iter::once(spelled).chain(changed.then_some(plain))
                })
                .map(|path| Own::of(&path))
                .collect(),
            known: projects
                .into_iter()
                .flatten()
                .map(|plane| crate::report::Known {
                    plane: Some(plane.display().to_string()),
                    home: home.as_ref().map(|home| home.display().to_string()),
                    ..Default::default()
                })
                .collect(),
        }
    }
}

/// Whether `text` names a path that is this computer's own business: one under the project's or a
/// home folder, a workspace's, or a vault's. Case is folded, as this computer's disk may fold it.
pub(crate) fn names_a_private_path(text: &str, own: &OwnFolders) -> bool {
    let read = folded(text);
    let plain = with_one_separator(&read);
    PRIVATE.is_match(&read)
        || own.folders.iter().any(|folder| folder.is_in(&read, &plain))
        || crate::leakguard::vault_path_matches(text)
        || own
            .known
            .iter()
            .any(|known| !known.scrub(text).1.is_empty())
}

/// An absolute path with something written straight before it: the first slash of a flag
/// (`-I/x`), or a folder that systems keep at their root, wherever in a path or a web address it
/// is. It is no whole list: a name that is as often a repo's own folder is not read as a system's.
/// Read of folded text.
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
