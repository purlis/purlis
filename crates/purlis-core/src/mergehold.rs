// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The merge hold** (R-114, R-115, R-117, R-036; Q9, Q73, Q135): a chat never merges, the
//! app does, on the person's press.
//!
//! A hold is an action purlis blocks and turns into an ask. In a chat the app started, a
//! command the release floor reads as a merge ([`crate::floorguard::merge_reason`]) is refused
//! to the chat whatever its mode, and the request it names is handed to the app
//! ([`crate::hookwire::Ask::Merge`]), which holds one merge ask for the person ([`Holds`]). Only
//! the person's press merges, and the app makes the forge's merge itself ([`Holds::press`]),
//! only while the request's head is the commit the ask was raised at.
//!
//! - **The key is typed**: a repo, a request's number and its head commit ([`MergeKey`]), each
//!   checked as it is made. The command line only says which request; the head is the forge's.
//! - **There are no grants for merges**: nothing a press does lets the chat merge later, and
//!   the store of rules made from answers refuses one for a merge ask
//!   ([`crate::askrules::Store::make`]).
//! - **Only a human answers**: a press and a Don't merge each take an
//!   [`Answerer`](crate::harness::asks::Answerer), which is made only from a connection the host
//!   admitted as the window or `charter inbox`, never from a chat's own socket or token (V16a).
//!   No setting or key changes that.
//!
//! - **A merge's facts are the forge's** ([`read`]): only a repo the project's inventory lists
//!   is merged ([`listed_in`], R-118); the ask's title, author, base and checks are read from
//!   the forge, never from the chat, whose line carries none of them (R-119); and whether a
//!   ruleset protects the base is read with the app's own forge login (R-146), as a projection
//!   of the repo's lock, so the ask and the lock row read one answer (G6b, #7207).
//!
//! - **A press is bound to what the person was shown** (R-150, Q248): it says the ruleset state
//!   its row showed ([`Seen`]), and merges only while that is the state the ask holds, which a
//!   re-read just before the press refreshes ([`Holds::refresh`]).
//!
//! - **Who looked, and who pushed** (T1-41; R-122, R-124, R-125): each waiting ask says whether
//!   the person viewed its head in purlis, or the forge approves it by someone else, named
//!   ([`Look`]), and whether the chat's own push sent it ([`Pushes`]), each kept by the forge's
//!   host and the repo ([`OnHost`], Q277). A head the person viewed an older head of says how
//!   many commits lie between, whichever path found the move ([`Holds::uncounted`]). A watch of
//!   the forge retires an ask whose head moved, and redraws one whose facts changed at the same
//!   head ([`Holds::watch`]), and settles one whose request the forge already has queued or
//!   merged at its head, merging nothing (#9038). A merge takes two presses whatever they say
//!   ([`PRESSES`], Q268).
//! - **A press is bound to every fact it was shown** (the follow-up Q269 named): the window
//!   hands back the digest of what its row showed ([`Waits::digest`], [`Holds::shows`]), and a
//!   press's own read that finds any fact changed asks once more.
//!
//! **The hold takes precedence over A4** (R-145, #6409): in a chat the app started, A4, which
//! reads the chat's attendance fact, leaves a line this reads as a merge to the hold, attended or
//! not ([`crate::toolgate`]). **Not here yet**: a line whose request cannot be read (a raw API
//! call, a merge with no number) is refused with no ask.
//!
//! In memory only, in the app: a relaunch holds none, tells the chat its ask was lost (#10656),
//! and the chat's next try asks again. A
//! request found in a merge queue outlives its ask and a relaunch ([`crate::mergequeued`], #9491).

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

use crate::forge::pr::Landing;
use crate::harness::asks::{Answerer, HumanScope};

mod looked;
pub mod recorded;
mod shown;
pub use looked::{Ahead, HeadMoved, Look, OnHost, PRESSES, Pushes, Viewed, Watched, approves};
pub use recorded::{Recorded, Vouch};
pub use shown::{Asking, NamedChecks, Unread};

/// The source a merge ask is listed under, and the one a rule made from an answer may never
/// name ([`crate::askrules::Store::make`]).
pub const SOURCE: &str = "merge-hold";

/// The trace reason a held merge is refused with: an ask is raised for it, and the event log
/// records it as a hold, never as a block.
pub const REASON: &str = "merge-hold";

/// The trace reason a merge is refused with where its request cannot be read: nobody is asked,
/// and the event log records it as a block.
pub const REASON_UNREADABLE: &str = "merge-unreadable";

/// The trace reason a merge is refused with where its request was read but the app raised no
/// ask for it (Q239): it refused, could not read the forge, the chat has as many merge asks as
/// it may, or no app answered. The event log records it as a block.
pub const REASON_NOT_ASKED: &str = "merge-not-asked";

/// How long the app waits for the forge to say where a held request stands before it answers
/// the hook: past it, nobody is asked, and the chat is told so. Inside the hook's own wait.
pub const THE_FORGE_IS_READ_WITHIN: std::time::Duration = std::time::Duration::from_millis(1_200);

/// **How long the app waits for the forge where no hook waits on it** (#9317): a merge the
/// forge route hands over (the chat's own request waits for the answer, with no budget of the
/// hook's), and a re-read or View changes from the window. GitHub answers a pull request's read
/// in about a second when the connection is warm, so the hook's [`THE_FORGE_IS_READ_WITHIN`]
/// refused every such merge as late once the read went cold; this covers a cold read. Past it,
/// nobody is asked, as before: the hold only gets time to read, and holds what it held.
pub const THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN: std::time::Duration =
    std::time::Duration::from_secs(10);

/// **How long the forge is given when a press asks it once more** (#10801), because its first
/// read, given [`THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN`], came late in whole or in part: twice as
/// long, as a program that did not answer in time is given on a busy machine
/// ([`crate::sandbox`]). A press asks twice at most, so the two waits are the upper limit of what
/// it waits for its reads: 30 seconds. What was not read by then is not read, never taken as read.
pub const THE_FORGE_IS_READ_ONCE_MORE_WITHIN: std::time::Duration =
    THE_FORGE_IS_READ_OFF_THE_HOOK_WITHIN.saturating_mul(2);

/// The most merge asks one chat has waiting at once: one more is not asked.
pub const AT_MOST_PER_CHAT: usize = 3;

/// **A value refused as part of a merge's key.** It names the part, never the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("this is not a {0} a merge can name")]
pub struct Invalid(&'static str);

/// **A repo on a forge, by its path** (`owner/name`, or a GitLab group's `group/sub/name`): two
/// to eight parts of `A-Z a-z 0-9 . _ -`, none of them `.` or `..`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Repo(String);

/// **A base branch**, the one a request merges into: 1 to 255 bytes, no space or control
/// character, not starting with `-`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Base(String);

/// **A head commit**, as a forge names one: 40 or 64 lower-case hex digits.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct HeadSha(String);

macro_rules! checked {
    ($type:ident, $what:literal, $check:path) => {
        impl TryFrom<String> for $type {
            type Error = Invalid;
            fn try_from(value: String) -> Result<Self, Invalid> {
                if $check(&value) {
                    Ok(Self(value))
                } else {
                    Err(Invalid($what))
                }
            }
        }

        impl TryFrom<&str> for $type {
            type Error = Invalid;
            fn try_from(value: &str) -> Result<Self, Invalid> {
                Self::try_from(value.to_owned())
            }
        }

        impl From<$type> for String {
            fn from(value: $type) -> String {
                value.0
            }
        }

        impl $type {
            /// The value, as checked.
            pub fn as_str(&self) -> &str {
                &self.0
            }
        }
    };
}

checked!(Repo, "repo", is_repo);
checked!(HeadSha, "head commit", is_head);
checked!(Base, "base branch", is_base);

fn is_base(value: &str) -> bool {
    (1..=255).contains(&value.len())
        && !value.starts_with('-')
        && !value.chars().any(|c| c.is_whitespace() || c.is_control())
}

fn is_repo(value: &str) -> bool {
    let parts: Vec<&str> = value.split('/').collect();
    value.len() <= 255
        && (2..=8).contains(&parts.len())
        && parts.iter().all(|part| {
            !part.is_empty()
                && *part != "."
                && *part != ".."
                && part
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
        })
}

fn is_head(value: &str) -> bool {
    matches!(value.len(), 40 | 64)
        && value
            .bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

/// **What a merge ask is keyed on**: the repo, the request's number, and the head commit and
/// base branch the forge said the request was at when the ask was raised (Q239: the base is
/// pinned, so a request retargeted after the ask is not merged by it). Never a command line.
#[derive(Debug, Clone, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct MergeKey {
    pub repo: Repo,
    pub number: u64,
    pub head: HeadSha,
    pub base: Base,
}

impl MergeKey {
    /// Whether `self` and `other` are the same request, whatever its head and base.
    pub fn same_request(&self, other: &MergeKey) -> bool {
        self.repo == other.repo && self.number == other.number
    }
}

/// **The request a held command names**: its number, and its repo where the command names one
/// (`-R owner/name`). Read from the command's words, and only to say which request: the app
/// finds the repo in the project and reads the head from the forge.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct Request {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<Repo>,
    pub number: u64,
    /// **What the chat asked to happen to it** (#7543): a hook's merge command is always
    /// [`LandAs::Merge`], and the line it sends then has no such field, as before.
    #[serde(default, skip_serializing_if = "LandAs::is_merge")]
    pub act: LandAs,
    /// **The head the chat pinned** (#9070): a held GraphQL merge's `expectedHeadOid` (GitLab:
    /// `sha`), which it must name. The ask is raised only while the forge says the request is at
    /// it ([`asked`]), so the head the person is shown, and the press merges, is the one the chat
    /// named. A hook's merge command names none, and its line has no such field, as before.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pin: Option<HeadSha>,
}

/// **The act a held request asks for**, which the person's press performs and nothing else
/// (#7543): a merge now or a place in the repo's merge queue. Auto-merge is not held (it would
/// merge any head pushed later, unseen), and dequeuing undoes one and is never held.
#[derive(
    Debug, Default, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize,
)]
#[serde(rename_all = "kebab-case")]
pub enum LandAs {
    /// Merge it now, by the repo's own method (or into its queue, where the repo lands through
    /// one, as it always has).
    #[default]
    Merge,
    /// Put it in its base branch's merge queue. Never a merge: a repo with no queue is refused.
    Enqueue,
}

impl LandAs {
    /// The words of the button that asks for it.
    pub fn button(self) -> &'static str {
        match self {
            LandAs::Merge => "Merge",
            LandAs::Enqueue => "Enqueue",
        }
    }

    fn is_merge(&self) -> bool {
        *self == LandAs::Merge
    }

    /// What a press does, as the ask says it (a verb phrase, without the request).
    pub fn verb(self) -> &'static str {
        match self {
            LandAs::Merge => "Merge",
            LandAs::Enqueue => "Enqueue",
        }
    }

    /// What the forge is asked to do to the request, as a sentence says it after "to".
    pub fn doing(self) -> &'static str {
        match self {
            LandAs::Merge => "merge it",
            LandAs::Enqueue => "put it in the merge queue",
        }
    }
}

/// **A command the merge hold refuses.**
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Held {
    /// A merge of one request purlis can name: the person is asked to merge it.
    Request(Request),
    /// A merge purlis cannot name the request of (a raw API call, a merge with no number, two
    /// merges on one line): refused, and nobody is asked.
    Unreadable,
    /// A merge that asks the forge to merge later (`--auto` of gh, `--auto-merge` of glab):
    /// refused, and nobody is asked, because the person's press merges at once and the forge
    /// would merge any head pushed later, unseen (#7597).
    AutoMerge,
    /// `purlis change land`, which lands a change's requests: refused in a chat the app started,
    /// as the person's to do now (Q9, Q93), and nobody is asked.
    Land,
}

/// **Whether `cmd` is held**, and which request it merges where that can be read: `None` for a
/// command the release floor does not read as a merge.
///
/// **A help is no merge** (#6960): a line that [`asks_for_help`] is not held in any mode.
///
/// The line is read as written and on each line with its `${…}` words taken
/// ([`crate::paramword::with_defaults_taken`]), and on each line with a word the shell may fill
/// in as a `secret exec`'s `--` written as one ([`crate::heredoc::secret_exec_separators_filled`],
/// #9636 round 2), and what they hold put together as two readings' are ([`held_on_both`]). A
/// merge so written in a text the line nests is [`Held::Unreadable`], as that merge written
/// plainly there is (#9636 round 3).
///
/// **A line no reading can read whole is held as [`Held::Unreadable`]** (#8657 round 3), on
/// its own and not only behind the gate: a part whose end cannot be found may hide a merge
/// after it, from the line as written and from the line with its defaults taken alike
/// ([`crate::shellseg::Unread::NoEnd`]). A nesting too deep is the caps' to refuse.
pub fn held(cmd: &str) -> Option<Held> {
    // Every reading below reads the line through the floor ([`held_once`]), and the floor's
    // own reading already reads it on each of them: a reading is read once (#10081).
    crate::floorguard::keeping_readings(|| held_unkept(cmd))
}

/// [`held`], with nothing kept.
fn held_unkept(cmd: &str) -> Option<Held> {
    let (held, unread) = crate::shellseg::unread_within(|| {
        crate::guardcaps::meets_hashes_no_reading_settles(cmd);
        // Read twice where a `${…}` held a blank or an operator, and what both readings hold
        // put together ([`crate::shellseg::on_both_readings`], #7709, rounds 4 and 6).
        let held = crate::shellseg::on_both_readings(|| held_once(cmd), held_on_both);
        // And with the words taken (#7752): `${x:-gh} pr merge 1` merges where `x` is unset.
        let Ok(lines) = crate::paramword::with_defaults_taken(cmd) else {
            crate::shellseg::met_an_unreadable_line();
            return held;
        };
        let held = lines.iter().fold(held, |held, taken| {
            crate::guardcaps::meets_hashes_no_reading_settles(taken);
            held_on_both(
                held,
                crate::shellseg::on_both_readings(|| held_once(taken), held_on_both),
            )
        });
        // And with each word the shell may fill in as a `secret exec`'s `--` written as one, as
        // the gate reads it (#9636 round 2): the CLI runs what follows it, and the gate leaves
        // a merge there to the hold. A merge in a text the line nests (a substitution in double
        // quotes, a text handed to a shell) is held as that merge written plainly there is: as
        // one it cannot name the request of (#9636 round 3).
        let filled = crate::heredoc::secret_exec_separators_filled_by_level(cmd);
        if filled.unread {
            crate::shellseg::met_an_unreadable_line();
        }
        let held = filled.own.iter().fold(held, |held, line| {
            held_on_both(
                held,
                crate::shellseg::on_both_readings(|| held_once(line), held_on_both),
            )
        });
        filled.nested.iter().fold(held, |held, text| {
            let nested = crate::shellseg::on_both_readings(|| held_once(text), held_on_both);
            held_on_both(held, nested.map(|_| Held::Unreadable))
        })
    });
    if unread == Some(crate::shellseg::Unread::NoEnd) {
        return held_on_both(held, Some(Held::Unreadable));
    }
    held
}

/// What a line read both ways holds: a request one reading names and the other does not hold
/// is that request, but two that differ are not one request purlis can name, and a refusal
/// either reading gives stands over an ask.
fn held_on_both(first: Option<Held>, old: Option<Held>) -> Option<Held> {
    match (first, old) {
        (Some(Held::Request(a)), Some(Held::Request(b))) if a != b => Some(Held::Unreadable),
        (Some(Held::Request(_)), Some(refused)) => Some(refused),
        (first, old) => first.or(old),
    }
}

/// [`held`], on one reading of the line.
fn held_once(cmd: &str) -> Option<Held> {
    crate::floorguard::merge_reason(cmd)?;
    if asks_for_help(cmd) {
        return None;
    }
    let segments = crate::shellseg::segment_argv(cmd);
    if segments.iter().any(|toks| lands(toks)) {
        return Some(Held::Land);
    }
    let merges: Vec<Merge> = segments.iter().filter_map(|toks| merge_of(toks)).collect();
    if merges.iter().any(|merge| merge.later) {
        return Some(Held::AutoMerge);
    }
    Some(match &merges[..] {
        [
            Merge {
                request: Some(request),
                ..
            },
        ] => Held::Request(request.clone()),
        _ => Held::Unreadable,
    })
}

/// **Whether `cmd` only asks a merge command for its help** (#6960): one `gh pr merge`, `glab
/// mr merge` or `glab mr accept` with a literal `--help` or `-h`, or `gh help pr merge` / `glab
/// help mr merge`, and nothing else that could make it merge. Such a line merges nothing: the
/// merge hold does not hold it and the release floor lets it run unattended.
///
/// **Read strictly, and anything else is a merge.** The line is one command, at most behind
/// `env` and variable assignments (no `xargs`, no other wrapper), with no character the shell
/// expands or redirects on, and every other argument a plain word or a boolean flag of that
/// command ([`HELP_MAY_STAND_BESIDE`]) spelled on its own. A cluster is never read: pflag gives a
/// value-taking shorthand at a cluster's end the next argument, so `gh pr merge 12 -st -h`
/// squash-merges with the subject `-h`.
pub fn asks_for_help(cmd: &str) -> bool {
    // The quotes are written as escapes: a bare double quote in a char literal is read as a
    // string's start by the readers that scan this source for messages (`windowControls.test.ts`).
    if cmd.contains([
        '$', '{', '}', '*', '?', '[', '`', '\\', '(', ')', '<', '>', '~', '\u{27}', '\u{22}',
    ]) {
        return false;
    }
    let segments = crate::shellseg::segment_argv(cmd);
    let [toks] = &segments[..] else {
        return false;
    };
    let mut toks: Vec<&str> = toks.iter().map(String::as_str).collect();
    if toks.first() == Some(&"env") {
        toks.remove(0);
    }
    let start = toks
        .iter()
        .position(|tok| !crate::shellwrap::is_env_assignment(tok))
        .unwrap_or(toks.len());
    let Some((prog, args)) = toks[start..].split_first() else {
        return false;
    };
    let Some((_, noun, verbs, booleans)) =
        HELP_MAY_STAND_BESIDE.iter().find(|(cli, ..)| cli == prog)
    else {
        return false;
    };
    let mut words = Vec::new();
    let mut help = false;
    for arg in args {
        match *arg {
            "--help" | "-h" => help = true,
            flag if flag.starts_with('-') => {
                if !booleans.contains(&flag) {
                    return false;
                }
            }
            word => words.push(word),
        }
    }
    match words[..] {
        ["help", n, verb] => n == *noun && verbs.contains(&verb),
        [n, verb, ..] => help && n == *noun && verbs.contains(&verb),
        _ => false,
    }
}

/// For each CLI: its merge noun and verbs, and the boolean flags of its merge that a help may
/// stand beside in [`asks_for_help`]. A flag that takes a value is never here, nor is `-R`.
const HELP_MAY_STAND_BESIDE: &[(&str, &str, &[&str], &[&str])] = &[
    (
        "gh",
        "pr",
        &["merge"],
        &[
            "--admin",
            "--auto",
            "-d",
            "--delete-branch",
            "--disable-auto",
            "-m",
            "--merge",
            "-r",
            "--rebase",
            "-s",
            "--squash",
        ],
    ),
    (
        "glab",
        "mr",
        &["merge", "accept"],
        &[
            "--auto-merge",
            "-d",
            "--remove-source-branch",
            "-r",
            "--rebase",
            "-s",
            "--squash",
            "-y",
            "--yes",
        ],
    ),
];

/// Whether one segment is `purlis change land` (or its older name, `charter change land`).
fn lands(toks: &[String]) -> bool {
    let (prog, _, argv) = crate::shellwrap::split_env(toks);
    let base = crate::shellwrap::base_lower(&prog);
    let mut words = argv
        .get(1..)
        .unwrap_or(&[])
        .iter()
        .filter(|arg| !arg.starts_with('-'));
    matches!(base.as_str(), "purlis" | "charter")
        && words.next().map(String::as_str) == Some("change")
        && words.next().map(String::as_str) == Some("land")
}

/// The flags of each CLI's merge that take a value, which is never the request's number, from
/// `gh pr merge --help` and `glab mr merge --help`. They differ: `-m` is gh's boolean `--merge`
/// and glab's `--message`, so a word after it is a value on one CLI only.
const VALUE_FLAGS: &[(&str, &[&str])] = &[
    (
        "gh",
        &[
            "-A",
            "--author-email",
            "-b",
            "--body",
            "-F",
            "--body-file",
            "--match-head-commit",
            "-t",
            "--subject",
        ],
    ),
    ("glab", &["-m", "--message", "--sha", "--squash-message"]),
];

/// One segment's merge, as [`merge_of`] reads it.
struct Merge {
    /// The request it merges, where that can be read.
    request: Option<Request>,
    /// Whether it asks the forge to merge later, on a pipeline or checks ([`merges_later`]).
    later: bool,
}

/// The flags of the merge commands that ask the forge to merge later: `--auto` of gh, and
/// `--auto-merge` and the older `--when-pipeline-succeeds` of glab. Neither CLI has a short
/// spelling of one, so a cluster of short flags never carries it.
const MERGE_LATER_FLAGS: &[&str] = &["--auto", "--auto-merge", "--when-pipeline-succeeds"];

/// Whether `arg` turns one of [`MERGE_LATER_FLAGS`] on: bare, or as `--flag=value` where the value
/// is not one of the spellings of false that pflag reads. A value pflag cannot read is taken as on.
fn merges_later(arg: &str) -> bool {
    let (flag, value) = arg
        .split_once('=')
        .map_or((arg, None), |(flag, value)| (flag, Some(value)));
    MERGE_LATER_FLAGS.contains(&flag)
        && !matches!(value, Some("0" | "f" | "F" | "false" | "False" | "FALSE"))
}

/// One segment's merge: `None` where it is no merge command of gh or glab (`pr merge`, `mr
/// merge`, `mr accept`). A flag's value is never read as a word. A help is [`asks_for_help`]'s
/// to read, never this one's.
fn merge_of(toks: &[String]) -> Option<Merge> {
    let (prog, _, argv) = crate::shellwrap::split_env(toks);
    let base = crate::shellwrap::base_lower(&prog);
    let args = argv.get(1..).unwrap_or(&[]);
    let value_flags = VALUE_FLAGS
        .iter()
        .find(|(cli, _)| *cli == base)
        .map(|(_, flags)| *flags)?;
    let mut repo = None;
    let mut words = Vec::new();
    let mut later = false;
    let mut i = 0;
    while i < args.len() {
        let arg = args[i].as_str();
        // A flag's value is never a flag: `--body --auto` merges now, with the body `--auto`.
        later |= merges_later(arg);
        if arg == "-R" || arg == "--repo" {
            repo = Some(args.get(i + 1).map(String::as_str));
            i += 2;
            continue;
        }
        if let Some(value) = arg.strip_prefix("--repo=") {
            repo = Some(Some(value));
        } else if value_flags.contains(&arg) {
            i += 1;
        } else if !arg.starts_with('-') {
            words.push(arg);
        }
        i += 1;
    }
    let verbs: &[&str] = match base.as_str() {
        "gh" => &["merge"],
        "glab" => &["merge", "accept"],
        _ => return None,
    };
    let noun = if base == "gh" { "pr" } else { "mr" };
    match words[..] {
        [n, verb, ..] if n == noun && verbs.contains(&verb) => {}
        _ => return None,
    }
    let repo = match repo {
        None => None,
        Some(named) => match named.map(Repo::try_from) {
            Some(Ok(repo)) => Some(repo),
            _ => {
                return Some(Merge {
                    request: None,
                    later,
                });
            }
        },
    };
    let request = match words[2..] {
        [number] => number
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0 && number.bytes().all(|b| b.is_ascii_digit()))
            .map(|number| Request {
                repo,
                number,
                act: LandAs::Merge,
                pin: None,
            }),
        _ => None,
    };
    Some(Merge { request, later })
}

/// **What the app answered about a held merge** (Q239), as the hook heard it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AppSaid<'a> {
    /// The app read the request from the forge and holds one ask for it: what the chat is told.
    Held(&'a str),
    /// The app raised no ask, in its words.
    Refused(&'a str),
    /// The app could not read the hand-over ([`crate::hookwire::UNKNOWN_LINE`]): it and this
    /// purlis are different builds, so nobody was asked (#6960).
    OtherBuild,
    /// As [`AppSaid::OtherBuild`], where the hook is the app's own binary on disk
    /// ([`crate::plugin::BINARY_ENV`]): the only explanation is a bundle replaced under an app
    /// that runs on, so the app is older than the purlis that wrote the hand-over (#7177).
    OlderApp,
    /// No app answered in time, or none was there.
    Unheard,
}

/// **A way out a merge refusal names** (#6960): what the chat, or the person, does next. Each
/// leads to an ask or a run, never to another refusal; [`ways_out`] lists a refusal's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WayOut {
    /// The chat runs a merge of one request on its own ([`WayOut::forms`]), which is held as a
    /// [`Held::Request`] and asks the person in Asks.
    MergeOnItsOwn,
    /// The chat asks the person in words, who merges on their press, in Asks or the window. A
    /// yes in the chat merges nothing.
    AskThePerson,
    /// The person restarts purlis (Restart to update, or quit and reopen), or, where the hook is
    /// not the app's own binary, updates the purlis plugin of the chat's harness, so the app and
    /// the chat's purlis are one build: then the same merge asks them in Asks. A new chat is no
    /// way out: the same app starts it with the same binary path (#7177).
    OneBuild,
}

impl WayOut {
    /// The commands this way out names, `<number>` for the request's: none where it is said in
    /// words only.
    pub fn forms(self) -> &'static [&'static str] {
        match self {
            WayOut::MergeOnItsOwn => &["gh pr merge <number>", "glab mr merge <number>"],
            WayOut::AskThePerson | WayOut::OneBuild => &[],
        }
    }
}

/// **The ways out the refusal of `held` names**, with what the app said: none where the person
/// is asked already.
pub fn ways_out(held: &Held, app: &AppSaid<'_>) -> &'static [WayOut] {
    match (held, app) {
        (Held::Request(_), AppSaid::Held(_)) => &[],
        (Held::Request(_), AppSaid::Refused(_) | AppSaid::Unheard) => &[WayOut::AskThePerson],
        (Held::Request(_), AppSaid::OtherBuild | AppSaid::OlderApp) => {
            &[WayOut::OneBuild, WayOut::AskThePerson]
        }
        (Held::Unreadable, _) => &[WayOut::MergeOnItsOwn],
        (Held::Land | Held::AutoMerge, _) => &[WayOut::AskThePerson, WayOut::MergeOnItsOwn],
    }
}

/// **The trace reason the hook refuses `held` with**, by what the app said (Q239): a hold only
/// where the app confirmed it holds an ask, which it records itself; otherwise a block, which
/// the event log records from the refusal, so a stop is never silent.
pub fn reason(held: &Held, app: &AppSaid<'_>) -> &'static str {
    match (held, app) {
        (Held::Request(_), AppSaid::Held(_)) => REASON,
        (Held::Request(_), _) => REASON_NOT_ASKED,
        (Held::Unreadable | Held::Land | Held::AutoMerge, _) => REASON_UNREADABLE,
    }
}

const OPENS: &str = "purlis holds merges: a chat never merges, the app does, on the \
                     person's press. Nothing was merged.";
// #6960: what the person says in the chat is no press.
const NO_YES: &str = "A yes in this chat merges nothing: only the person's press of Merge \
                      in Asks does.";

/// **What the chat is told when its merge is held**, with what the app said: that a chat never
/// merges, that nothing was merged, and what happens next. It says the person is asked only
/// where the app confirmed it holds the ask.
pub fn refusal(held: &Held, app: &AppSaid<'_>) -> String {
    match (held, app) {
        (Held::Request(_), AppSaid::Held(said)) => format!("{OPENS} {said} {NO_YES}"),
        (Held::Request(request), AppSaid::Refused(why)) => format!(
            "{OPENS} Nobody was asked to merge {}{}: {} Ask the person to merge it in the \
             window. Do not merge it another way. {NO_YES}",
            request.number_said(),
            request.repo_said(),
            sentence(why)
        ),
        (Held::Request(request), AppSaid::OtherBuild) => format!(
            "{OPENS} The app that started this chat could not read purlis's hand-over of {}{}: \
             the app and this purlis are different builds, so nobody was asked. Ask the person \
             to restart purlis (Restart to update, or quit and reopen it), or to update the purlis \
             plugin of this chat's harness, so both are one build: then this same merge asks \
             them in Asks. Until then, ask them to merge it in the window. Do not merge it \
             another way. {NO_YES}",
            request.number_said(),
            request.repo_said()
        ),
        (Held::Request(request), AppSaid::OlderApp) => format!(
            "{OPENS} Nobody was asked to merge {}{}: purlis was updated on disk but the running \
             app is older: restart purlis (Restart to update, or quit and reopen it), then run \
             the same line again. A new chat does not help: the same app starts it. Until then, \
             ask the person to merge it in the window. Do not merge it another way. {NO_YES}",
            request.number_said(),
            request.repo_said()
        ),
        (Held::Request(request), AppSaid::Unheard) => format!(
            "{OPENS} The app was not heard from about {}{}, so nobody was asked: ask the person \
             to merge it in the window. Do not merge it another way. {NO_YES}",
            request.number_said(),
            request.repo_said()
        ),
        (Held::Land, _) => format!(
            "{OPENS} `purlis change land` lands a change's requests, which in a chat purlis \
             started is the person's to do now, so nobody was asked. Ask them to land it from \
             the window, or run `gh pr merge <number>` (or `glab mr merge <number>`) for one \
             request, and the person is asked to merge it in Asks."
        ),
        (Held::AutoMerge, _) => format!("{OPENS} {AUTO_MERGE_SAID} {NO_YES}"),
        (Held::Unreadable, _) => unreadable_said(None),
    }
}

/// **Why a chat's auto-merge is refused and never held, in one place** (#7597): it pins the head
/// only when it is turned on, so the forge would merge any head pushed later, unseen, and the
/// person's press merges at once. A macro so a `&'static str` that other routes add their own way
/// out to can be made with `concat!`; the hook, the GraphQL route and the REST route all say this.
macro_rules! auto_merge_why {
    () => {
        "auto-merge would merge any head pushed later, unseen, so purlis does not hold it."
    };
}
pub(crate) use auto_merge_why;

/// What a chat is told when it asks the forge to merge later, which is refused and never held:
/// [`auto_merge_why!`] and the hook's way out.
pub const AUTO_MERGE_SAID: &str = concat!(
    "Nobody was asked: ",
    auto_merge_why!(),
    " Ask the person to merge it, or run the merge without the auto flag and the person is asked \
     to merge it in Asks."
);

/// **The refusal of `held` for the line `cmd`, naming what purlis took for a merge** (#7176):
/// [`refusal`], and for a [`Held::Unreadable`] line the cause the release floor read it by, so
/// the chat is told which word, flag or endpoint made the line a merge or a move of a protected
/// branch, and what to do about that one.
pub fn refusal_for(cmd: &str, held: &Held, app: &AppSaid<'_>) -> String {
    match held {
        Held::Unreadable => {
            let cause = crate::floorguard::merge_reason(cmd);
            let cause = cause.as_deref().map(|said| {
                said.strip_prefix(crate::floorguard::RELEASE_FLOOR_FIX)
                    .unwrap_or(said)
            });
            unreadable_said(cause)
        }
        _ => refusal(held, app),
    }
}

/// The refusal of a line held as a merge whose request cannot be named, and what the floor said
/// it took for one where that is known.
fn unreadable_said(cause: Option<&str>) -> String {
    let took = cause.map_or_else(String::new, |cause| {
        format!(" It took it for one because: {cause}")
    });
    format!(
        "{OPENS} purlis took this line for a merge, or for a move of a protected branch, and \
         cannot name the request, so nobody was asked.{took} If it is a merge, \
         run `gh pr merge <number>` (or `glab mr merge <number>`) on its own, and the person is \
         asked to merge it in Asks; if it only writes a branch, write the branch's name out in the \
         call. {NO_YES}"
    )
}

/// `said` as a sentence: the app's words, with the full stop they may lack, so what follows
/// them never runs on (#7177).
fn sentence(said: &str) -> String {
    let said = said.trim();
    if said.ends_with(['.', '!', '?']) {
        said.to_owned()
    } else {
        format!("{said}.")
    }
}

impl Request {
    fn number_said(&self) -> String {
        format!("request {}", self.number)
    }

    fn repo_said(&self) -> String {
        self.repo
            .as_ref()
            .map(|repo| format!(" of {}", repo.as_str()))
            .unwrap_or_default()
    }
}

/// **What the chat is told when the hook's time ran out while the app was still taking its
/// merge** (#7542): the merge is held for the person's press, as every merge of a chat is, and it
/// is not a timeout. It names the request, never advises a retry or a split, and says the Ask is
/// the person's (the app names the Ask's number only once it has answered).
pub fn waiting(request: &Request) -> String {
    format!(
        "{OPENS} The merge of {}{} did not run: purlis was still asking the app to hold it for \
         the person's press of Merge when its check ended, and could not confirm the app took it. \
         Look in Asks for it, or ask the person to merge it; do not merge it another way. {NO_YES}",
        request.number_said(),
        request.repo_said()
    )
}

/// **What the app tells the chat it holds the merge**, once it has read the request from the
/// forge and an ask waits for it.
pub fn handed_said(request: &Request) -> String {
    let (does, not) = match request.act {
        LandAs::Merge => ("merge", "do not merge it another way"),
        LandAs::Enqueue => (
            "put in the merge queue",
            "do not merge it or queue it another way",
        ),
    };
    let pinned = if request.pin.is_some() {
        " If a push moves its head before the person answers, the ask is put away: review the \
         new head, then ask again pinned to it."
    } else {
        ""
    };
    format!(
        "The person is asked in Asks to {does} {}{}. Carry on with other work; {not}.{pinned}",
        request.number_said(),
        request.repo_said()
    )
}

/// How the app finds a held request and reads it from the forge: its key and what its ask shows,
/// or why nobody is asked.
pub type Resolve<'a> = dyn Fn(&Request) -> Result<(MergeKey, Facts), String> + 'a;

/// **The app's half of a held merge**: `resolve` finds the request in the project and reads it
/// from the forge, as the app's adapter does ([`MergeKey`], [`read`]), and chat `session`'s ask
/// for it is held at `now`, with the facts the forge gave. Answers what became of it, or why
/// nobody was asked. A request the chat pinned ([`Request::pin`]) is asked only while the forge
/// says it is at that head (#9070).
pub fn asked(
    holds: &Holds,
    session: u32,
    request: &Request,
    resolve: &Resolve<'_>,
    now: u64,
) -> Result<(MergeKey, Raised), String> {
    let (key, facts) = resolve(request)?;
    if let Some(pin) = &request.pin
        && *pin != key.head
    {
        return Err(format!(
            "the chat pinned head {}, but the forge says the request is at {} now, so a push \
             landed after it was named and nobody was asked. Review the new head, then ask again \
             pinned to it.",
            pin.as_str(),
            key.head.as_str()
        ));
    }
    let raised = holds.raise_pinned(
        session,
        key.clone(),
        facts,
        request.act,
        request.pin.clone(),
        now,
    );
    Ok((key, raised))
}

/// **Whether a ruleset protects a request's base**, as the app's own login read it (R-146): a
/// projection of the repo's lock (G6b, #7207, design 7.1), read from the same facts by the same
/// function as the lock row ([`crate::forge::lock::covers_branch`]), so the two never disagree.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ruleset {
    /// The lock covers it: an active ruleset that restricts it targets it and does not exclude
    /// it (GitHub's ruleset, GitLab's protected branch). Who may bypass it is the lock row's to
    /// name.
    Protects,
    /// None does: the lock names a gap that leaves it uncovered.
    None,
    /// The lock could not be read, in these words, or was not read in time ([`LATE`]). Never
    /// read as none.
    Unknown(String),
    /// **The lock could not be read just now, in these words, and may be later** (#9491): the
    /// forge did not answer, or failed on its own side. Shown as [`Ruleset::Unknown`] is, and
    /// read again by the watch.
    NotYet(String),
}

/// What a fact the forge did not give in time is unknown by, in these words.
pub const LATE: &str = "the forge did not say in time";

/// **The digest of the gaps `facts` name** (#9480): every gap of the lock, open or accepted,
/// sorted as they are written out, so the order the forge lists them in makes no other digest and
/// any change to them does. Each is written with the names it shows as well as its ids, so a
/// rename of a ruleset or an actor is another digest too and asks the person again, the safe
/// direction. Empty where the lock cannot be read: [`Ruleset::Unknown`] says why.
pub fn gaps_digest(facts: &crate::forge::lock::Facts) -> String {
    use crate::forge::lock::LockState;
    use sha2::Digest;
    let gaps: Vec<crate::forge::lock::Gap> = match crate::forge::lock::read(facts, &[]).state {
        LockState::CannotRead(_) => return String::new(),
        LockState::Locked => Vec::new(),
        LockState::LockedExcept { accepted } => accepted,
        LockState::NotLocked { open, accepted } => open.into_iter().chain(accepted).collect(),
    };
    let mut gaps: Vec<String> = gaps
        .iter()
        .map(|gap| serde_json::to_string(gap).unwrap_or_else(|_| format!("{gap:?}")))
        .collect();
    gaps.sort();
    sha2::Sha256::digest(gaps.join("\n").as_bytes())
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

/// **The ruleset state a person was shown** (R-150): what a press says it saw, and what it is
/// held to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Seen {
    Protects,
    None,
    Unknown,
}

impl Ruleset {
    /// **Whether the lock is still to be read** (#9480): it was not read in time ([`LATE`]), a
    /// read left it unread ([`LOCK_NOT_READ`]), or its read failed in a way that may pass by
    /// itself ([`Ruleset::NotYet`], #9491). The watch reads only such a lock; one the forge
    /// refuses the sign-in is not read again by it.
    pub fn still_to_read(&self) -> bool {
        match self {
            Ruleset::Unknown(why) => why == LATE || why == LOCK_NOT_READ,
            Ruleset::NotYet(_) => true,
            Ruleset::Protects | Ruleset::None => false,
        }
    }

    /// Why the lock is still to be read, in the words of the read that did not give it, where it is
    /// ([`Self::still_to_read`]).
    pub(crate) fn unread_why(&self) -> Option<&str> {
        match self {
            Ruleset::Unknown(why) | Ruleset::NotYet(why) if self.still_to_read() => Some(why),
            _ => None,
        }
    }

    /// The state this read gives, as a row shows it.
    pub fn seen(&self) -> Seen {
        match self {
            Ruleset::Protects => Seen::Protects,
            Ruleset::None => Seen::None,
            Ruleset::Unknown(_) | Ruleset::NotYet(_) => Seen::Unknown,
        }
    }
}

/// **What a merge ask shows of its request** (R-119, R-146), every one of them read from the
/// forge when the ask was raised, never from the chat. Its base is the key's ([`MergeKey`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Facts {
    pub title: String,
    pub author: String,
    /// The checks at the ask's head.
    pub checks: crate::forge::checks::Checks,
    /// **The checks its base requires** (#10785), which are what the row's word is of
    /// ([`Facts::judged`]).
    pub required: crate::forge::checks::Required,
    pub ruleset: Ruleset,
    /// **The digest of the gaps the repo's lock named when it was read** ([`gaps_digest`],
    /// #9480): empty where the lock was not read. Part of what a press is bound to, so a
    /// loosening of the lock between the ask and the press asks again, even one that leaves the
    /// base covered (a new bypass actor keeps [`Ruleset::Protects`]).
    pub gaps: String,
    /// **Whether the app's sign-in can bypass the rule that requires its base's checks**
    /// ([`crate::forge::lock::Facts::skips_checks`], #10785): the forge then does not hold a merge
    /// to the app a rule names, so a check only a status passed offers no press
    /// ([`Facts::status_alone`]). `None` where the lock was not read, or where the forge did not say
    /// whether the sign-in can bypass the rule.
    pub skips_checks: Option<bool>,
    /// Who approves the ask's head on the forge: a person who is neither the request's author
    /// nor an app or a bot, by login ([`approves`], R-122). A review the forge did not give in
    /// time, or could not give whole, is no approval.
    pub approved_by: Option<String>,
    /// Whether the forge gave the reviews at this read (#10785): an approval it did not give is
    /// not one that was taken back.
    pub reviews_read: bool,
    /// **The merge method the row shows** (ADR 0128 D8.1): whether the repo's own method squashes
    /// the request, as the forge said at this read. A press merges by it and only while the forge
    /// still says it ([`NotMerged::MethodMoved`]); a read that says otherwise asks once more.
    pub squash: bool,
    /// When the forge was read for these facts, in seconds since 1970: a try again at the same
    /// head reads it again, and the newer read replaces these ([`Holds::raise`]).
    pub read_at: u64,
}

/// **A request, as the forge says it stands**: where it is ([`HeadAt`](crate::forge::pr::HeadAt)),
/// which the ask is keyed on, and what the ask shows ([`Facts`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Read {
    pub at: crate::forge::pr::HeadAt,
    pub facts: Facts,
}

/// **Reads request `number` of the repo at `path` from the forge** for a merge ask at `now`,
/// every call as the window, so with the app's own forge login and never a chat's token
/// (R-146). **The head alone gates the ask** (Q248): where the request stands must be read
/// within `within`, or nobody is asked. The checks at its head and whether a ruleset protects its
/// base are read alongside it, and one the forge has not given by then, or fails to give, is
/// unknown, never passed or none, and the ask is still raised. A late read is left to finish on
/// its own and never waited for.
pub fn read(
    backend: std::sync::Arc<dyn crate::forge::backend::ForgeBackend>,
    path: &str,
    number: u64,
    within: std::time::Duration,
    now: u64,
) -> Result<Read, String> {
    read_with(backend, path, number, within, now, TheLock::Read)
}

/// **Whether a read of a request reads the repo's lock** (#9480): the lock is 4 or more calls
/// to the forge (on GitHub, one more per ruleset), so the app's watch, which reads every waiting
/// ask every 30 seconds, leaves it to the raise, the ask once more and the press, which each
/// read it, and reads it only where it is still to be read ([`Ruleset::still_to_read`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TheLock {
    /// Read it, as [`read`] does.
    Read,
    /// **Read it, and ask on its own which checks the base requires** (#11078), beside it and not
    /// with it: what the watch does where the last read left those unread, so a lock that takes
    /// longer than the wait each time does not keep the press away.
    ReadApart,
    /// Leave it unread: the facts say [`Ruleset::Unknown`] with [`LOCK_NOT_READ`] and no gaps,
    /// for the caller to put what the ask already shows in their place.
    Skipped,
}

/// What a read that left the lock unread ([`TheLock::Skipped`]) says of it.
pub const LOCK_NOT_READ: &str = "the lock was not read this time";

/// [`read`], reading the repo's lock only where `lock` says to.
pub fn read_with(
    backend: std::sync::Arc<dyn crate::forge::backend::ForgeBackend>,
    path: &str,
    number: u64,
    within: std::time::Duration,
    now: u64,
    lock: TheLock,
) -> Result<Read, String> {
    let by = std::time::Instant::now() + within;
    let left = || by.saturating_duration_since(std::time::Instant::now());
    let late = LATE;
    let head = {
        let path = path.to_owned();
        alongside(&backend, move |forge| {
            let pr = crate::forge::pr::Pr {
                number,
                url: String::new(),
            };
            forge.head(&crate::forge::backend::Caller::window(), &path, &pr)
        })
    };
    let at = head
        .recv_timeout(left())
        .map_err(|_| {
            format!(
                "the forge did not answer the read of request #{number} of {path}, its head and \
                 base, within {within:?}"
            )
        })?
        .map_err(|why| why.to_string())?;
    let checks = {
        let (path, sha) = (path.to_owned(), at.sha.clone());
        alongside(&backend, move |forge| {
            forge.checks_at(
                &crate::forge::backend::Caller::window(),
                &path,
                &sha,
                number,
            )
        })
    };
    // Which checks the base requires is read where its lock is: the same rules say both, so one
    // read gives both (#10800). Within a hook's wait each is asked for on its own: the lock takes
    // more calls than that wait may hold, and the required checks do not wait for it. So is each
    // where the caller says the lock may outlast the wait again (#11078).
    let apart = lock == TheLock::ReadApart || within <= THE_FORGE_IS_READ_WITHIN;
    let required = (lock != TheLock::Skipped && apart).then(|| {
        let (path, base) = (path.to_owned(), at.base.clone());
        alongside(&backend, move |forge| {
            forge.required_checks(&crate::forge::backend::Caller::window(), &path, &base)
        })
    });
    let reviews = {
        let path = path.to_owned();
        alongside(&backend, move |forge| {
            let pr = crate::forge::pr::Pr {
                number,
                url: String::new(),
            };
            forge.reviews(&crate::forge::backend::Caller::window(), &path, &pr)
        })
    };
    let ruleset = (lock != TheLock::Skipped).then(|| {
        let (path, base) = (path.to_owned(), at.base.clone());
        alongside(&backend, move |forge| {
            let window = crate::forge::backend::Caller::window();
            let (facts, required) = if apart {
                let base = std::slice::from_ref(&base);
                (forge.lock_facts(&window, &path, base), None)
            } else {
                let rules = forge.base_rules(&window, &path, &base);
                (rules.lock, Some(rules.required))
            };
            let covered = match crate::forge::lock::covers_branch(&facts, &base) {
                Ok(true) => Ruleset::Protects,
                Ok(false) => Ruleset::None,
                Err(why) if facts.passing => Ruleset::NotYet(why),
                Err(why) => Ruleset::Unknown(why),
            };
            let read = (covered, gaps_digest(&facts), facts.skips_checks(&base));
            (read, required)
        })
    });
    let checks = checks
        .recv_timeout(left())
        .unwrap_or_else(|_| crate::forge::checks::Checks::unknown(late));
    let (ruleset, with_the_lock) = match ruleset.map(|read| read.recv_timeout(left())) {
        None => (None, None),
        Some(Ok((read, required))) => (Some(Ok(read)), required),
        Some(Err(late)) => (Some(Err(late)), None),
    };
    let (ruleset, gaps, skips_checks) = match ruleset {
        None => (
            Ruleset::Unknown(LOCK_NOT_READ.to_owned()),
            String::new(),
            None,
        ),
        Some(Ok(read @ (Ruleset::Protects | Ruleset::None, ..))) => read,
        Some(Ok((unread, _, skips))) => (unread, String::new(), skips),
        Some(Err(_)) => (Ruleset::Unknown(late.to_owned()), String::new(), None),
    };
    let required = required
        .and_then(|read| read.recv_timeout(left()).ok())
        .or(with_the_lock)
        .map_or(crate::forge::checks::Required::Unread, |read| {
            crate::forge::checks::Required::of(read, path, &at.base)
        });
    let reviews = reviews.recv_timeout(left());
    let reviews_read = matches!(reviews, Ok(Ok(_)));
    let approved_by = match (reviews, HeadSha::try_from(at.sha.as_str())) {
        (Ok(Ok(reviews)), Ok(head)) => approves(&reviews, &head, &at.author),
        _ => None,
    };
    Ok(Read {
        facts: Facts {
            title: at.title.clone(),
            author: at.author.clone(),
            checks,
            required,
            ruleset,
            gaps,
            skips_checks,
            approved_by,
            reviews_read,
            squash: at.squash,
            read_at: now,
        },
        at,
    })
}

/// **Whether the forge has `key`'s request already queued or merged at `key`'s own head and
/// into `key`'s own base** (#9038, #9056), or closed without merging at any head and into any
/// base (#8659), read with the window's login
/// ([`crate::forge::backend::Requests::landing_at`]): what [`Holds::watch`] settles an ask by.
/// A read that fails is `None`, never landed.
pub fn landed(
    backend: &dyn crate::forge::backend::ForgeBackend,
    path: &str,
    key: &MergeKey,
) -> Option<Landing> {
    let pr = crate::forge::pr::Pr {
        number: key.number,
        url: String::new(),
    };
    backend
        .landing_at(
            &crate::forge::backend::Caller::window(),
            path,
            &pr,
            key.head.as_str(),
            key.base.as_str(),
        )
        .ok()
}

/// **A read of [`landed`] on a thread of its own, that any number of waits share** (#9592): what
/// a retarget's refusal asks the forge on the forge route's own thread. Each wait holds the route
/// at most as long as it is given, and the retargets of one request wait on one read, not a
/// thread each, however slow the forge is.
#[derive(Debug, Clone, Default)]
pub struct LandedRead {
    answer: std::sync::Arc<(
        std::sync::Mutex<Option<Option<Landing>>>,
        std::sync::Condvar,
    )>,
}

impl LandedRead {
    /// Starts reading [`landed`] of `key`'s request in the repo at `path`.
    pub fn start(
        backend: std::sync::Arc<dyn crate::forge::backend::ForgeBackend>,
        path: &str,
        key: &MergeKey,
    ) -> Self {
        let path = path.to_owned();
        let key = key.clone();
        Self::alongside(move || landed(backend.as_ref(), &path, &key))
    }

    /// Starts `read` on a thread of its own. A thread that cannot be started never answers, so
    /// every wait on it reads as late.
    pub fn alongside(read: impl FnOnce() -> Option<Landing> + Send + 'static) -> Self {
        let this = Self::default();
        let answer = std::sync::Arc::clone(&this.answer);
        let started = std::thread::Builder::new()
            .name("merge-hold".to_owned())
            .spawn(move || {
                let said = read();
                let (kept, told) = &*answer;
                *kept
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner) = Some(said);
                told.notify_all();
            });
        if let Err(why) = started {
            tracing::warn!("purlis: a merge ask's read could not start: {why}");
        }
        this
    }

    /// **What the forge answered, waited for at most `within`**: `None` where it has not answered
    /// by then. The read carries on, and a later wait on it may have its answer.
    pub fn within(&self, within: std::time::Duration) -> Option<Option<Landing>> {
        let (kept, told) = &*self.answer;
        let kept = kept
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let (kept, _) = told
            .wait_timeout_while(kept, within, |it| it.is_none())
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *kept
    }

    /// Whether the forge has answered.
    pub fn answered(&self) -> bool {
        self.answer
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .is_some()
    }
}

/// Runs `read` against `backend` on a thread of its own and hands back where its answer comes.
/// The thread is never joined: a read that comes too late finishes, and its answer is dropped.
/// A thread that cannot be started sends nothing, so it reads as late.
fn alongside<T: Send + 'static>(
    backend: &std::sync::Arc<dyn crate::forge::backend::ForgeBackend>,
    read: impl FnOnce(&dyn crate::forge::backend::ForgeBackend) -> T + Send + 'static,
) -> std::sync::mpsc::Receiver<T> {
    let (tell, heard) = std::sync::mpsc::channel();
    let backend = std::sync::Arc::clone(backend);
    let started = std::thread::Builder::new()
        .name("merge-hold".to_owned())
        .spawn(move || {
            let _ = tell.send(read(backend.as_ref()));
        });
    if let Err(why) = started {
        tracing::warn!("purlis: a merge ask's read could not start: {why}");
    }
    heard
}

/// **Where the request stands now**, as the forge says at a press.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct At {
    pub base: Base,
    /// Whether the repo's own method squashes it.
    pub squash: bool,
    /// **Whether the forge says it conflicts with its base** (#9845), as
    /// [`crate::forge::pr::HeadAt::conflicts`] says it: the forge refuses to merge or queue it,
    /// so a press is refused before the forge is asked ([`NotMerged::Conflicts`]).
    pub conflicts: bool,
}

/// What a press got the forge to do.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merged {
    /// Merged now.
    Now,
    /// Put in its base branch's merge queue or train, which merges it in its turn: at
    /// `position`, where the forge's answer named its place there (#9949).
    Queued { position: Option<u32> },
    /// **Merged now, but into `base`, not the base the ask was raised at** (#9444): the forge
    /// said so when the merged request was read after the merge. Neither forge's merge call can
    /// be held to a base, so a retarget that lands between the last read and the merge is seen
    /// only here. The app tells the person, loudly.
    NowInto { base: Base },
    /// **Merged now, but the base it merged into could not be read after** (#9463), in these
    /// words: whether it merged into the ask's base is not known, so it is never said as merged
    /// as asked. The app tells the person, as loudly as [`Merged::NowInto`].
    NowUnconfirmed { why: String },
}

/// **Whether the project's inventory lists the repo at `path` on `forge`** (Q239): a row of the
/// same forge kind and path whose web address is on the same host, read through
/// [`crate::inventory::load`], which refuses an inventory a link takes out of the project. A row
/// with no web address names no host, and is not this repo.
pub fn listed_in(root: &std::path::Path, forge: &crate::forge::Forge, path: &str) -> bool {
    let Ok(doc) = crate::inventory::load(root, "") else {
        return false;
    };
    crate::inventory::listed(&doc).iter().any(|row| {
        let text = |field: &str| row.get(field).and_then(serde_json::Value::as_str);
        text("path_with_namespace") == Some(path)
            && text("forge") == Some(forge.kind.word())
            && text("web_url")
                .and_then(|web| url::Url::parse(web).ok())
                .and_then(|web| {
                    web.host_str().map(|host| match web.port() {
                        Some(port) => format!("{host}:{port}"),
                        None => host.to_owned(),
                    })
                })
                .is_some_and(|host| host.eq_ignore_ascii_case(&forge.host))
    })
}

/// **The forge, as a press needs it**: where the request stands now, and its merge, only while
/// its head is `key.head`. The app's adapter ([`ByForge`]) makes these calls with its own forge
/// login, never a chat's.
pub trait MergeForge {
    /// Where the request `key` names stands now, or why the forge could not say.
    fn at(&self, key: &MergeKey) -> Result<At, String>;
    /// Merges, by the repo's method (`squash`), or says why the forge refused, in its words.
    fn merge_at(&self, key: &MergeKey, squash: bool) -> Result<Merged, String>;
    /// Puts the request in its base branch's merge queue or train, only while its head is
    /// `key.head`, and **never merges it**: a repo with no queue is an error.
    fn enqueue_at(&self, _key: &MergeKey, _squash: bool) -> Result<Merged, String> {
        Err("this forge cannot put a request in a merge queue".to_owned())
    }
    /// **Performs `act` at `key.head`**, by the repo's method (`squash`): [`Self::merge_at`] or
    /// [`Self::enqueue_at`], an enqueue never falling back to a merge. [`ByForge`] also reads the
    /// base again just before the call, and the merged request's base after it (#9444).
    fn land(&self, key: &MergeKey, squash: bool, act: LandAs) -> Result<Merged, NotMerged> {
        match act {
            LandAs::Merge => self.merge_at(key, squash),
            LandAs::Enqueue => self.enqueue_at(key, squash),
        }
        .map_err(NotMerged::Forge)
    }
}

/// **A press, through a forge backend** (Q239): a repo that lands through a merge queue or
/// train has the request put in it, as `purlis change land` does, and any other is merged at
/// the key's head. A forge that sets it to merge later instead, which then merges whatever
/// head the branch has, is an error the person sees, never a merge.
pub struct ByForge<'a> {
    pub backend: &'a dyn crate::forge::backend::ForgeBackend,
    pub caller: crate::forge::backend::Caller,
    /// The repo's path on its forge.
    pub path: String,
}

impl ByForge<'_> {
    fn pr(key: &MergeKey) -> crate::forge::pr::Pr {
        crate::forge::pr::Pr {
            number: key.number,
            url: String::new(),
        }
    }

    /// **The base the request merges into now**, read once more just before the merge or
    /// enqueue call (#9444): one that moved since the press's first read merges nothing.
    fn base_still(&self, key: &MergeKey) -> Result<(), NotMerged> {
        let now = self.at(key).map_err(NotMerged::Forge)?.base;
        if now == key.base {
            Ok(())
        } else {
            Err(NotMerged::BaseMoved {
                was: key.base.as_str().to_owned(),
                now: now.as_str().to_owned(),
            })
        }
    }

    /// **What the merged request merged into** (#9444), as the forge says after the merge: a
    /// base other than the ask's is [`Merged::NowInto`], and a read that fails is
    /// [`Merged::NowUnconfirmed`] (#9463), never merged as asked.
    fn merged_into(&self, key: &MergeKey) -> Merged {
        match self.at(key) {
            Ok(at) if at.base != key.base => Merged::NowInto { base: at.base },
            Ok(_) => Merged::Now,
            Err(why) => {
                tracing::warn!(
                    "purlis: #{} of {} merged, and its base could not be read after: {why}",
                    key.number,
                    self.path
                );
                Merged::NowUnconfirmed { why }
            }
        }
    }
}

impl MergeForge for ByForge<'_> {
    fn at(&self, key: &MergeKey) -> Result<At, String> {
        let now = self
            .backend
            .head(&self.caller, &self.path, &Self::pr(key))
            .map_err(|why| why.to_string())?;
        Ok(At {
            base: Base::try_from(now.base).map_err(|why| why.to_string())?,
            squash: now.squash,
            conflicts: now.conflicts,
        })
    }

    fn merge_at(&self, key: &MergeKey, squash: bool) -> Result<Merged, String> {
        self.land(key, squash, LandAs::Merge).map_err(forge_words)
    }

    fn enqueue_at(&self, key: &MergeKey, squash: bool) -> Result<Merged, String> {
        self.land(key, squash, LandAs::Enqueue).map_err(forge_words)
    }

    /// A repo that lands through a merge queue or train has the request put in it, whichever
    /// `act`; any other is merged at the key's head, and an enqueue there is refused. The base
    /// is read again between learning how it lands and the call, and after a merge.
    fn land(&self, key: &MergeKey, squash: bool, act: LandAs) -> Result<Merged, NotMerged> {
        let pr = Self::pr(key);
        // No commit text of purlis's: the forge writes what its own Merge button would (#8559).
        let how = crate::forge::pr::MergeAs {
            squash,
            title: None,
            message: None,
        };
        let head = key.head.as_str();
        let queued = self
            .backend
            .lands_through_queue(&self.caller, &self.path, &pr)
            .map_err(|why| {
                NotMerged::Forge(format!("purlis could not tell how it lands: {why}"))
            })?;
        if act == LandAs::Enqueue && !queued {
            return Err(NotMerged::Forge(format!(
                "{} has no merge queue for its base branch, so nothing was done. It was not \
                 merged instead",
                self.path
            )));
        }
        self.base_still(key)?;
        if queued {
            return self
                .backend
                .enqueue_at(&self.caller, &self.path, &pr, head, &how)
                .map(|entry| Merged::Queued {
                    position: entry.position,
                })
                .map_err(not_landed);
        }
        match self
            .backend
            .merge_at(&self.caller, &self.path, &pr, head, &how)
            .map_err(not_landed)?
        {
            crate::forge::pr::MergedAt::Now => Ok(self.merged_into(key)),
            crate::forge::pr::MergedAt::Later(why) => Err(NotMerged::SetToMergeLater(format!(
                "{why}. It will merge whatever head the branch has when a pipeline passes, not \
                 the one you were asked about. Cancel its auto-merge on the forge."
            ))),
        }
    }
}

/// **Why the forge's merge or enqueue call landed nothing, as far as purlis knows** (#9949): a
/// call that may still have been made ([`ForgeError::may_have_acted`]: no answer, a failure on
/// the forge's side, or an answer that does not say it was done) is
/// [`NotMerged::Unconfirmed`], and only a refusal the forge made outright is
/// [`NotMerged::Forge`].
///
/// [`ForgeError::may_have_acted`]: crate::forge::ForgeError::may_have_acted
fn not_landed(why: crate::forge::ForgeError) -> NotMerged {
    if why.may_have_acted() {
        NotMerged::Unconfirmed(why.to_string())
    } else {
        NotMerged::Forge(why.to_string())
    }
}

/// **A press's refusal, read again where the forge refused it** (#9845): the forge may refuse a
/// request whose mergeability it had not worked out when the press read it, in its own words
/// ("Pull request is not mergeable"). Where a read after the refusal says the request, into the
/// ask's base, conflicts with it, the refusal is [`NotMerged::Conflicts`]; otherwise it is the
/// forge's, as it was. Only a refusal of the forge's own that leaves nothing pending at the
/// forge ([`NotMerged::Forge`]) is read again: one that left a merge set to happen later
/// ([`NotMerged::SetToMergeLater`]) keeps its own words, which say the forge may still merge it,
/// and so does a call whose outcome the forge did not make known ([`NotMerged::Unconfirmed`],
/// #9949), where a merge or a queue entry may exist. Nothing is landed here.
fn conflicted(forge: &dyn MergeForge, key: &MergeKey, act: LandAs, why: NotMerged) -> NotMerged {
    if !matches!(why, NotMerged::Forge(_)) {
        return why;
    }
    match forge.at(key) {
        Ok(at) if at.conflicts && at.base == key.base => NotMerged::Conflicts {
            base: key.base.as_str().to_owned(),
            act,
        },
        _ => why,
    }
}

/// A press's refusal as the words of [`MergeForge::merge_at`]: the forge's own, where it was
/// the forge's.
fn forge_words(why: NotMerged) -> String {
    match why {
        NotMerged::Forge(words)
        | NotMerged::SetToMergeLater(words)
        | NotMerged::Unconfirmed(words) => words,
        other => other.to_string(),
    }
}

/// The merge method a squash flag names, as an ask says it.
fn method_word(squash: bool) -> &'static str {
    if squash {
        "squashing"
    } else {
        "a merge commit"
    }
}

/// One merge ask that waits: the chat it holds, its key, what the forge said of the request
/// when it was raised, and since when, in seconds since 1970.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Waits {
    pub session: u32,
    pub key: MergeKey,
    pub facts: Facts,
    /// **What the person is asked to have done** (#7543), which a press performs at `key.head`
    /// and nothing else. A moved head keeps it for the ask at the new head.
    pub act: LandAs,
    /// **The head the chat pinned** (#9070), which is `key.head` when the ask is raised. A
    /// pinned ask whose head moves is retired, never raised again at the new head
    /// ([`Refreshed::Retired`]): the chat reviewed the pinned head, not the new one. `None` for
    /// a hook's merge command, which names no head and is asked again where the head moved.
    pub pin: Option<HeadSha>,
    pub since: u64,
    /// **Asked once more** (Q269): the window read the request again and asked the person once
    /// more, of these facts. Only [`Reread::AsksOnceMore`] sets it, a raise whose facts show
    /// otherwise clears it, and [`Holds::press`] merges nothing without it.
    pub asked: bool,
    /// What the person has seen of its head (R-122): said by [`Holds::every`] as it lists it.
    pub look: Look,
    /// Whether purlis recorded the asking chat pushing its head (R-124): said by
    /// [`Holds::every`] as it lists it. A head it did not is flagged.
    pub pushed_here: bool,
    /// **The press of the ask that is at the forge now** (#9023), where one is: the ask stays
    /// listed, and a second press answers [`NotMerged::Performing`] instead of finding no ask.
    pub performing: Option<Running>,
    /// The gaps ([`Facts::gaps`]) of the first lock read this ask showed, empty until one was:
    /// what [`Waits::lock_changed`] compares with. **An ask raised again at a moved head into the
    /// same base keeps the first ask's** (#9548): the lock is the base's, so a move never hides
    /// that it changed.
    pub first_gaps: String,
    /// **Held only because this machine has not accepted the project's policy** (#9845, #7779):
    /// the committed `[policy]` lets the chat's merges through, and what the person accepted here
    /// does not ([`crate::forge::mergestance::MergeStance::unaccepted`]). The app marks it as it
    /// raises the ask ([`Holds::held_unaccepted`]), so the row can say why the merge was held.
    /// An ask raised again at a moved head keeps it.
    pub unaccepted: bool,
    /// **Held only because the project's `[merge_lineage]` waits for the person's Accept** (R-241):
    /// said by the app as it lists the ask, from what held it ([`Recorded::reason`]) and the policy
    /// as it is then.
    pub key_only: bool,
    /// The question it puts to the person, and what changed since they were asked it (#10785).
    pub asking: Asking,
    /// **What purlis itself says of it** (#10656): said by [`Holds::records`]. An ask raised again
    /// at a moved head starts without any: it was of the head that is gone.
    pub recorded: Recorded,
    /// What the person calls each chat `recorded` names, by its lasting id: said by the app as it
    /// lists the ask, and no part of what a press is bound to.
    pub names: std::collections::BTreeMap<String, String>,
}

/// **A press at the forge** (#9156).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Running {
    /// Which press this is, of all its [`Holds`] took: a press that comes back takes only its
    /// own mark off, never a later one's on an ask raised again at the same key.
    pub press: u64,
    /// The act it performs, which a try again may change on the ask while it runs.
    pub act: LandAs,
}

impl Facts {
    /// **The digest of what these facts show the person** (the follow-up Q269 named): the
    /// title, the author, the checks' word and the names beside it (those waited for, those that
    /// failed and those whose app is not confirmed, #10785, and whether the forge will confirm it),
    /// which checks the base requires, the
    /// ruleset state, the lock's gaps ([`Facts::gaps`], #9480), who approves (by login, Q277) and
    /// **the act the press performs** (`act`), never when they were read. The window
    /// hands it back with a press, which acts only while the ask shows the same
    /// ([`Holds::shows`]), so a press made against a row with another act is refused as changed.
    pub fn digest(&self, act: LandAs) -> String {
        use sha2::Digest;
        let judged = self.judged();
        // Written out as Rust quotes them, so no name can stand for two.
        let names = format!(
            "{:?}",
            [
                &judged.waiting,
                &judged.failed,
                &judged.unknown,
                &judged.unconfirmed,
                &self.status_alone(),
                &judged.other_red
            ]
        );
        let required = format!("{:?}", self.required);
        let shown = [
            self.title.as_str(),
            self.author.as_str(),
            judged.ci.word(),
            names.as_str(),
            required.as_str(),
            match self.ruleset.seen() {
                Seen::Protects => "protects",
                Seen::None => "none",
                Seen::Unknown => "unknown",
            },
            self.gaps.as_str(),
            match &self.approved_by {
                Some(by) => by.as_str(),
                None => "\u{1f}not approved",
            },
            method_word(self.squash),
            match act {
                LandAs::Merge => "merge",
                LandAs::Enqueue => "enqueue",
            },
        ]
        .join("\u{1e}");
        sha2::Sha256::digest(shown.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }
}

/// **Why a waiting ask is read again** ([`Holds::refresh`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reread {
    /// Merge was pressed once: the read is what the person is asked once more of (Q248), and the
    /// ask is marked asked (Q269).
    AsksOnceMore,
    /// The once-more Merge was pressed: the read is checked before the merge, and keeps the
    /// mark only while no fact changed that the person must be asked of again (the follow-up
    /// Q269 named; #10785 says which: [`Facts::kept`] and this module's `shown`). What it could
    /// not read is kept for the press to refuse by ([`Asking::unread`]).
    Presses,
    /// The watch of the forge read it (R-125): as a press's read, it keeps the mark only while
    /// no such fact changed.
    Watches,
}

impl Waits {
    /// **The digest of all the ask shows** (#10656): [`Facts::digest`], and what purlis itself says
    /// of the merge, where it says anything.
    pub fn digest(&self) -> String {
        use sha2::Digest;
        let facts = self.facts.digest(self.act);
        if self.recorded == Recorded::default() {
            return facts;
        }
        // Written out as Rust quotes it, so no name can stand for two.
        let shown = format!("{facts}\u{1e}{:?}", self.recorded);
        sha2::Sha256::digest(shown.as_bytes())
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect()
    }

    /// The chat whose lasting id is `id`, as a sentence of purlis's names it.
    pub fn named(&self, id: &str) -> String {
        crate::forge::proxy::chat_named(self.names.get(id).map(String::as_str), recorded::CLOSED)
    }

    /// **Whether the repo's lock has other gaps now than the first this ask showed** (#9491): the
    /// base may be covered as it was, so the row's sentence about it is the same, and this is what
    /// says why the person is asked again. No where the lock is not read now.
    pub fn lock_changed(&self) -> bool {
        !self.facts.gaps.is_empty()
            && !self.first_gaps.is_empty()
            && self.facts.gaps != self.first_gaps
    }

    /// **The first gaps an ask raised again at `now` in this one's place compares with**
    /// (#9548): this one's, where it read any and `now` is into the same base; `read`, the new
    /// read's, otherwise.
    fn first_gaps_at(&self, now: &MergeKey, read: String) -> String {
        if now.base == self.key.base && !self.first_gaps.is_empty() {
            self.first_gaps.clone()
        } else {
            read
        }
    }

    /// The ask shows `facts`, unless they were read before what it shows (Q269), with what they
    /// left unread as it was shown (#10785). Where a fact changed that must be asked of again,
    /// the person was not asked of them, and the ask puts `question` in its question's place.
    fn replace(&mut self, facts: Facts, question: u64) {
        if facts.read_at < self.asking.newest {
            return;
        }
        self.asking.newest = facts.read_at;
        let facts = self.facts.kept(facts);
        if let Some(changed) = self.facts.asks_again(&facts) {
            self.asks_anew(question, changed);
        } else if self.asked && !self.facts.shows_as(&facts) {
            // Tighter or greener: a press of the row as it was drawn before is as good.
            self.asking.shown.push(self.digest());
        }
        if self.first_gaps.is_empty() {
            self.first_gaps.clone_from(&facts.gaps);
        }
        self.facts = facts;
    }

    /// The ask puts another question, `question`, which the person has not been asked, because
    /// of what `changed`, in one line.
    fn asks_anew(&mut self, question: u64, changed: String) {
        self.asked = false;
        self.asking.question = question;
        self.asking.changed = Some(changed);
        self.asking.shown.clear();
    }

    /// **Whether which checks its base requires is still to be read** (#10785): never read, or not
    /// read by the last press. No press is offered or performed until a read gives them, and the
    /// watch asks for them each round.
    pub fn required_unread(&self) -> bool {
        self.facts.required == crate::forge::checks::Required::Unread
            || self.asking.unread.contains(&Unread::Required)
    }

    /// **Whether a press is offered while the lock is still to be read** (#11125): the watch asked
    /// for the required checks on their own, and the press, whose one read gives both, may find
    /// neither in time and do nothing. The row says so beside the offer.
    pub fn lock_late(&self) -> bool {
        self.facts.ruleset.still_to_read() && self.held_back().is_none()
    }

    /// **Why which checks its base requires can't be read as things stand, and what to do**
    /// (#10785, [`crate::forge::checks::Required::stands`]). No press is offered or performed, and
    /// nothing asks for them again until the chat asks for the merge again.
    pub fn required_refused(&self) -> Option<String> {
        self.facts.required.stands()
    }

    /// **What a press needs and could not read** (#10785, #11165): what its own read did not give,
    /// or a lock the ask has no answered read of. A lock the forge refuses for good is an answer
    /// the row showed, and does not stand in the way.
    fn left_unread(&self) -> Option<NotMerged> {
        let lock = self.facts.ruleset.unread_why();
        let what = match self.asking.unread.first() {
            Some(what) => *what,
            None if lock.is_some() => Unread::Lock,
            None => return None,
        };
        // The row's own words where it has any, so the two never give two reasons.
        let why = lock.or(self.asking.lock_why.as_deref());
        Some(NotMerged::Unread {
            what,
            act: self.act,
            why: why
                .filter(|_| what == Unread::Lock)
                .map(crate::askshown::said_inertly),
        })
    }

    /// **The refusal of every press while none is offered**: its required checks can't be read
    /// ([`Self::required_refused`]) or are still to be ([`Self::required_unread`]), one failed
    /// ([`NotMerged::ChecksFailed`]), it waits for them ([`NotMerged::WaitsForChecks`]), the state
    /// of one is not known ([`NotMerged::ChecksUnknown`]), or a status alone passed one and the
    /// forge would not check whose it is ([`Facts::status_alone`]).
    pub fn held_back(&self) -> Option<NotMerged> {
        if let Some(why) = self.required_refused() {
            return Some(NotMerged::RequiredRefused { why });
        }
        if self.required_unread() {
            return Some(NotMerged::RequiredUnread {
                act: self.act,
                stands: self.asked,
            });
        }
        let (judged, act) = (self.facts.judged(), self.act);
        // One that failed is said first: no wait brings the press back, only a re-run or a fix.
        if !judged.failed.is_empty() {
            let checks = NamedChecks::of(&judged.failed);
            return Some(NotMerged::ChecksFailed { checks, act });
        }
        if !judged.waiting.is_empty() {
            let checks = NamedChecks::of(&judged.waiting);
            return Some(NotMerged::WaitsForChecks { checks, act });
        }
        if !judged.unknown.is_empty() {
            let checks = NamedChecks::of(&judged.unknown);
            return Some(NotMerged::ChecksUnknown { checks, act });
        }
        let alone = self.facts.status_alone();
        (!alone.is_empty()).then(|| NotMerged::StatusAlone {
            checks: shown::named_all(&alone),
            act: self.act,
        })
    }
}

/// What a re-read did to a waiting ask ([`Holds::refresh`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refreshed {
    /// The request is at the ask's head and base still: the ask shows the new read.
    Same,
    /// The request moved to another head or base: the ask, which its head can no longer merge,
    /// is retired for one at where it is now (Q242).
    Moved,
    /// The request moved to another head than the one the chat pinned (#9070): the ask is
    /// retired and none is raised in its place, since the chat reviewed the pinned head and not
    /// the new one. The chat asks again pinned to the new head.
    Retired,
}

/// What became of a raise ([`Holds::raise`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Raised {
    /// One merge ask began to wait: the first for that request, or one in the place of the
    /// chat's ask at another head or base (Q242).
    New,
    /// The chat's ask for that request, at that head and base, waits already: still one.
    Already,
    /// The chat has as many merge asks waiting as one chat may: nothing was asked.
    TooMany,
}

/// Why a press merged nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum NotMerged {
    /// No such ask waits: answered already, put away, or its chat gone.
    #[error("this merge is not waiting any more, so nothing was merged")]
    NotHeld,
    /// An earlier press of this ask, of the act named, is still at the forge: its answer shows
    /// when it comes.
    #[error(
        "an earlier press of {} on this ask is still being performed, so nothing more was \
         done. Wait for its answer, which shows here",
        .0.button()
    )]
    Performing(LandAs),
    /// Don't merge, while a press of the act named is at the forge.
    #[error(
        "an earlier press of {} on this ask is still being performed, so Don't merge did not put \
         it away. Wait for its answer, which shows here",
        .0.button()
    )]
    PerformingNotPutAway(LandAs),
    /// The forge refused it, in its words, and nothing is pending at the forge: it was not set
    /// to merge later. The ask still waits.
    #[error("the forge did not merge it: {0}")]
    Forge(String),
    /// **The forge set the request to merge later instead, and purlis could not cancel that or
    /// confirm it was cancelled** (#9845), in words that say so: the forge may still merge it,
    /// at whatever head its branch then has. Never read as a conflict, never put away: the ask
    /// still waits, and the person is told to cancel the auto-merge on the forge.
    #[error("the forge did not merge it: {0}")]
    SetToMergeLater(String),
    /// **The forge's merge or enqueue call may have been made, but the forge did not say so**
    /// (#9949), in these words: no answer came, the forge failed on its own side, or its answer
    /// named no merge or queue entry. A merge or a queue entry may exist, so this is never read
    /// as a conflict and the ask is never put away for it: it waits, and the person is told to
    /// check the request on the forge before pressing again.
    #[error(
        "the forge did not say whether it was done: {0}. Check the request on the forge before \
         you press again"
    )]
    Unconfirmed(String),
    /// **The forge says the request conflicts with its base** (#9845): it refuses to merge or
    /// queue it until its branch takes the base, so no press of this ask can land it. The ask
    /// is put away, as a pinned ask a push moved is (#9070), and nothing is offered again at
    /// this head: the chat merges the base in, pushes, and asks again at the new head.
    #[error(
        "the request conflicts with its base {base}, so the forge refuses to {}, and nothing was \
         done. Its branch must take {base} first: the chat merges {base} into it \
         (`purlis worktree update --merge`), pushes, and asks again at the new head. This ask \
         was put away",
        .act.doing()
    )]
    Conflicts { base: String, act: LandAs },
    /// The request now merges into another branch than the one it was asked about. The ask
    /// still waits, no longer asked once more (#7213): a press merges nothing until the person
    /// is asked again, even once the base is put back. The chat's next try asks again at the new
    /// base.
    #[error(
        "the request now merges into {now}, not {was} as it did when you were asked, so nothing \
         was merged. Press Merge again"
    )]
    BaseMoved { was: String, now: String },
    /// The repo's merge method is not the one the person was shown (ADR 0128 D8.1): the ask
    /// bound the method as well as the head and the base. The ask waits, showing the method now.
    #[error(
        "the repo now merges by {now}, not by {was} as it did when you were asked, so nothing was \
         merged. Press Merge again"
    )]
    MethodMoved {
        was: &'static str,
        now: &'static str,
    },
    /// Whether a ruleset protects the base is not what the person was shown (R-150). The ask
    /// still waits, showing what purlis read last.
    #[error(
        "whether a ruleset protects the base changed since you were shown it, so nothing was \
         merged. Press Merge again"
    )]
    RulesetChanged,
    /// The person was not asked once more of what the ask shows (Q269): Merge was not pressed
    /// once first, or the request's facts changed since. The ask still waits.
    #[error(
        "you were not asked once more about this merge as it stands now, so nothing was merged. \
         Press Merge, read what it asks, then merge"
    )]
    NotAsked,
    /// A fact the person decides on changed since they were asked (#10785), in one line that says
    /// which. The ask still waits, showing it as it is now.
    #[error(
        "{changed} since you were asked, so nothing was merged. Press {} again to be asked of it \
         as it stands now",
        .act.button()
    )]
    Changed { changed: String, act: LandAs },
    /// Its base requires checks that have not passed yet (#10785): the forge would refuse it. The
    /// ask waits, and the press is offered again once they pass.
    #[error(
        "waiting for {} ({checks}), so nothing was done. {} is offered once {}",
        .checks.required(),
        .act.button(),
        .checks.they_pass()
    )]
    WaitsForChecks { checks: NamedChecks, act: LandAs },
    /// Checks its base requires failed (#10798): the forge would refuse it. The ask waits, and the
    /// press is offered again once they pass at the same head.
    #[error(
        "{} failed ({checks}), so nothing was done. Re-run {} on the forge, or have the chat push \
         a fix. {} is offered once {}",
        .checks.required(),
        .checks.them(),
        .act.button(),
        .checks.they_pass()
    )]
    ChecksFailed { checks: NamedChecks, act: LandAs },
    /// **The state of checks its base requires is not known** (#10798): never taken for passed. The
    /// watch reads the checks each round. Where the forge gave a state purlis does not know,
    /// asking again gives the same, so the forge itself is the way out it names (#11058).
    #[error(
        "purlis can't tell whether {} passed ({checks}), so nothing was done. It asks the forge \
         again by itself, and offers {} once {}. You can also merge the request on the forge",
        .checks.these(),
        .act.button(),
        .checks.they_pass()
    )]
    ChecksUnknown { checks: NamedChecks, act: LandAs },
    /// **Which checks its base requires could not be read** (#10785): no press is offered until
    /// they are, and the watch asks the forge for them each round. Where the person had said yes,
    /// it `stands`, and the refusal says so (#11125): once they are read, one press is enough.
    #[error(
        "purlis could not read which checks its base requires, so nothing was done. {}purlis asks the \
         forge again by itself, and offers {} once it knows",
        if *.stands { "Your answer still stands. " } else { "" },
        .act.button()
    )]
    RequiredUnread { act: LandAs, stands: bool },
    /// **Which checks its base requires can't be read as things stand** (#10785), for this reason
    /// and with what to do: no press is offered, and purlis does not ask by itself again.
    #[error("purlis can't read which checks its base requires, so nothing was done: {why}")]
    RequiredRefused { why: String },
    /// **A status alone passed a check whose rule names an app, and the app's sign-in can bypass
    /// that rule** (#10785): the forge would not check which app posted it, and a chat can post a
    /// status itself.
    #[error(
        "only a commit status passed {checks}, not the check of the app its rule names, so nothing \
         was done. The sign-in purlis uses can bypass that rule, so the forge would not check which \
         app posted it. {} is offered once the app's own check passes, or merge it on the forge",
        .act.button()
    )]
    StatusAlone { checks: String, act: LandAs },
    /// **The press could not read a fact it needs** (#10785): how it stands is not known, so
    /// nothing was done, and what the person was asked still stands. For the lock, `why` is the
    /// reason its read gave (#11165).
    #[error(
        "purlis could not read {} from the forge just now{}, so nothing was done. Your answer \
         still stands: press {} again",
        .what.what(),
        .why.as_ref().map(|why| format!(" ({why})")).unwrap_or_default(),
        .act.button()
    )]
    Unread {
        what: Unread,
        act: LandAs,
        why: Option<String>,
    },
}

/// **The merge asks the app holds**, until the person answers.
#[derive(Debug, Default)]
pub struct Holds {
    held: Mutex<Vec<Waits>>,
    /// The head the person last viewed of each request (R-122), in memory only.
    viewed: Viewed,
    /// The heads purlis recorded each chat pushing (R-124), in memory only.
    pushes: Pushes,
    /// The forge's host each waiting ask was raised on (Q277): what its viewed head and pushes
    /// are kept under, with its repo.
    hosts: Mutex<Vec<(u32, MergeKey, String)>>,
    /// The commits between heads, as the forge counted them (R-123).
    ahead: Ahead,
    /// How many presses have reached for the forge: each one's number ([`Running::press`]).
    presses: AtomicU64,
    /// How many questions the asks have put: each one's number ([`Asking::question`]).
    questions: AtomicU64,
    /// **The chats that closed while a press of one of their asks was at the forge** (#9463):
    /// such an ask stays listed until its press returns, then goes ([`Holds::forget`]).
    ended: Mutex<Vec<u32>>,
}

/// **What the watch asks the forge of one chat's ask**, by its session and key: the request as it
/// stands now and its facts, or nothing where they cannot be read ([`Holds::watch`]).
pub type AsksRead<'a> = dyn Fn(u32, &MergeKey) -> Option<(MergeKey, Facts)> + 'a;

impl Holds {
    fn lock(&self) -> std::sync::MutexGuard<'_, Vec<Waits>> {
        self.held.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The number of a question no ask has put yet.
    fn question(&self) -> u64 {
        self.questions.fetch_add(1, Ordering::Relaxed)
    }

    /// Holds chat `session`'s merge of `key` at `now`, showing `facts`: one ask per chat and
    /// request however often it tries, waiting since the first, and [`AT_MOST_PER_CHAT`] of one
    /// chat's at most.
    /// **A moved head is a new ask** (Q242): a try again at another head or base than the
    /// waiting ask's retires it and raises a new one in its place, waiting since `now`, so a key
    /// is never rewritten under an ask the person may be looking at.
    /// **A try again at the same head refreshes what the ask shows** (Q248): it is the one ask
    /// still, waiting since it was first raised, and the newer read's `facts` replace the old;
    /// **an older read never replaces a newer** (Q269). Facts that show otherwise take the
    /// ask's asked mark away.
    pub fn raise(&self, session: u32, key: MergeKey, facts: Facts, now: u64) -> Raised {
        self.raise_as(session, key, facts, LandAs::Merge, now)
    }

    /// [`Self::raise`] of the act `act` asks for. **A try again for another act at the same head
    /// is the one ask, now for that act, and is asked of the person once more**: what they were
    /// shown is never what a press performs.
    pub fn raise_as(
        &self,
        session: u32,
        key: MergeKey,
        facts: Facts,
        act: LandAs,
        now: u64,
    ) -> Raised {
        self.raise_pinned(session, key, facts, act, None, now)
    }

    /// [`Self::raise_as`] of a request the chat pinned to `pin` (#9070), which is `key.head`:
    /// the ask keeps the pin, so a head that moves later retires it ([`Self::refresh`]). A try
    /// again at the same head that names no pin keeps the pin the ask has.
    pub fn raise_pinned(
        &self,
        session: u32,
        key: MergeKey,
        facts: Facts,
        act: LandAs,
        pin: Option<HeadSha>,
        now: u64,
    ) -> Raised {
        let mut held = self.lock();
        // A chat that asks is open, whatever an earlier close of its number said (#9463).
        self.ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|ended| *ended != session);
        let mut first_gaps = facts.gaps.clone();
        let mut unaccepted = false;
        if let Some(at) = held
            .iter()
            .position(|one| one.session == session && one.key.same_request(&key))
        {
            if held[at].key == key {
                if held[at].act != act {
                    held[at].act = act;
                    held[at].asks_anew(
                        self.question(),
                        format!("its chat now asks to {}", act.doing()),
                    );
                }
                if pin.is_some() {
                    held[at].pin = pin;
                }
                // A chat that asks again is what has required checks that could not be read asked
                // for again: one whose own read came late leaves them to the watch (#10785).
                use crate::forge::checks::Required;
                if held[at].required_refused().is_some() && facts.required == Required::Unread {
                    held[at].facts.required = Required::Unread;
                }
                held[at].replace(facts, self.question());
                return Raised::Already;
            }
            first_gaps = held[at].first_gaps_at(&key, first_gaps);
            unaccepted = held[at].unaccepted;
            held.remove(at);
        }
        if held.iter().filter(|one| one.session == session).count() >= AT_MOST_PER_CHAT {
            return Raised::TooMany;
        }
        held.push(Waits {
            session,
            key,
            asking: Asking {
                question: self.question(),
                newest: facts.read_at,
                ..Asking::default()
            },
            first_gaps,
            facts,
            act,
            pin,
            since: now,
            asked: false,
            look: Look::NotViewed { since: None },
            pushed_here: false,
            performing: None,
            unaccepted,
            key_only: false,
            recorded: Recorded::default(),
            names: std::collections::BTreeMap::new(),
        });
        Raised::New
    }

    /// **A re-read of chat `session`'s waiting ask for `was`** (Q248), as the forge gives it now:
    /// at `now` (the key the read gives) and showing `facts`, which keep the time they were
    /// read. At the same head and base it is the one ask still, waiting since it was raised; at
    /// another, the ask at `was` is retired and one at `now` waits from the read (Q242). An ask
    /// that waits no more is never raised again by a re-read. An older read never replaces a
    /// newer (Q269). Read `why` [`Reread::AsksOnceMore`], the ask is marked asked where it shows
    /// what this read gave.
    /// **A pinned ask whose head moved is retired, and nothing is raised** (#9070): the chat
    /// reviewed the head it pinned, so no ask at another head is the person's to press
    /// ([`Refreshed::Retired`]).
    /// **An ask whose press is at the forge is neither moved nor retired** (#9949): the read is
    /// refused ([`NotMerged::Performing`]), as Don't merge is, and the press answers the ask.
    pub fn refresh(
        &self,
        session: u32,
        was: &MergeKey,
        now: MergeKey,
        facts: Facts,
        why: Reread,
    ) -> Result<Refreshed, NotMerged> {
        let mut held = self.lock();
        let at = held
            .iter()
            .position(|one| one.session == session && one.key == *was)
            .ok_or(NotMerged::NotHeld)?;
        if now == *was {
            let one = &mut held[at];
            let stands = facts.read_at >= one.asking.newest || one.facts.shows_as(&facts);
            let shown = one.facts.clone();
            one.asking.read(&shown, &facts, why == Reread::Presses);
            // A press's or the watch's read takes the mark away only where a fact changed that
            // the person must be asked of again (Q269, T1-41, #10785).
            one.replace(facts, self.question());
            if why == Reread::AsksOnceMore {
                one.asked = stands && one.held_back().is_none();
                one.asking.shown.clear();
                // Asked of it all as it is now: nothing changed since.
                if one.asked {
                    one.asking.changed = None;
                }
            }
            return Ok(Refreshed::Same);
        }
        if !was.same_request(&now) {
            return Err(NotMerged::NotHeld);
        }
        // An ask whose press is at the forge is its press's to answer (#9949): retired or moved
        // here, its Chat log would be answered twice for the one press.
        if let Some(running) = held[at].performing {
            return Err(NotMerged::Performing(running.act));
        }
        let since = facts.read_at;
        let act = held[at].act;
        let pin = held[at].pin.clone();
        let unaccepted = held[at].unaccepted;
        let first_gaps = held[at].first_gaps_at(&now, facts.gaps.clone());
        if pin.as_ref().is_some_and(|pin| *pin != now.head) {
            held.remove(at);
            return Ok(Refreshed::Retired);
        }
        held.remove(at);
        held.retain(|one| !(one.session == session && one.key.same_request(&now)));
        // The ask at the new head is on the forge the old one was raised on.
        if let Some(host) = self.host_of(session, was) {
            self.hosts
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((session, now.clone(), host));
        }
        held.push(Waits {
            session,
            key: now,
            asking: Asking {
                question: self.question(),
                newest: facts.read_at,
                ..Asking::default()
            },
            first_gaps,
            facts,
            act,
            pin,
            since,
            asked: false,
            look: Look::NotViewed { since: None },
            pushed_here: false,
            performing: None,
            unaccepted,
            key_only: false,
            recorded: Recorded::default(),
            names: std::collections::BTreeMap::new(),
        });
        Ok(Refreshed::Moved)
    }

    /// Every merge ask that waits, oldest first, each saying what the person has seen of its
    /// head and whether its chat pushed it (T1-41), by the forge's host it was raised on and
    /// its repo (Q277). An ask on no known host was viewed by nobody and pushed by no chat.
    pub fn every(&self) -> Vec<Waits> {
        let mut every = self.lock().clone();
        for one in &mut every {
            let on = self.on_host(one.session, &one.key);
            let viewed = on
                .as_ref()
                .and_then(|on| self.viewed.of(on, one.key.number, &one.key.base));
            // Counted from the head the person viewed, however the move was found (Q277).
            let since = match (&on, &viewed) {
                (Some(on), Some(from)) if *from != one.key.head => {
                    self.ahead.of(on, from, &one.key.head)
                }
                _ => None,
            };
            one.look = Look::of(
                viewed.as_ref(),
                &one.key.head,
                one.facts.approved_by.as_deref(),
                since,
            );
            one.pushed_here = on
                .as_ref()
                .is_some_and(|on| self.pushes.pushed(one.session, on, &one.key.head));
        }
        every
    }

    /// The forge's host chat `session`'s ask for `key` was raised on.
    fn host_of(&self, session: u32, key: &MergeKey) -> Option<String> {
        self.hosts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .find(|(of, at, _)| *of == session && at == key)
            .map(|(_, _, host)| host.clone())
    }

    /// The repo on its forge that chat `session`'s ask for `key` is of.
    fn on_host(&self, session: u32, key: &MergeKey) -> Option<OnHost> {
        self.host_of(session, key)
            .map(|host| OnHost::new(&host, key.repo.clone()))
    }

    /// **Chat `session`'s ask for `key` was raised on the forge at `host`** (Q277): what its
    /// viewed head and pushes are kept under. Only the hosts of asks that wait are kept.
    pub fn raised_on(&self, session: u32, key: &MergeKey, host: &str) {
        let waiting = self.lock().clone();
        let mut hosts = self.hosts.lock().unwrap_or_else(PoisonError::into_inner);
        hosts.retain(|(of, at, _)| {
            !(*of == session && at == key)
                && waiting
                    .iter()
                    .any(|one| one.session == *of && one.key == *at)
        });
        hosts.push((session, key.clone(), host.to_owned()));
    }

    /// **Chat `session`'s ask for `key` was held only because this machine has not accepted the
    /// project's policy** (#9845, #7779): its row says so ([`Waits::unaccepted`]). Marks nothing
    /// where no such ask waits.
    pub fn held_unaccepted(&self, session: u32, key: &MergeKey) {
        if let Some(one) = self
            .lock()
            .iter_mut()
            .find(|one| one.session == session && one.key == *key)
        {
            one.unaccepted = true;
        }
    }

    /// **purlis now says `said` of chat `session`'s merge of `key`** (#10656), and whether that
    /// changed what its ask shows. A change the person must be asked of again puts another
    /// question, as a changed fact does; any other leaves a yes standing.
    pub fn records(&self, session: u32, key: &MergeKey, said: Recorded) -> bool {
        let mut held = self.lock();
        let Some(one) = held
            .iter_mut()
            .find(|one| one.session == session && one.key == *key)
        else {
            return false;
        };
        let said = one.recorded.kept(said);
        if said == one.recorded {
            return false;
        }
        // An ask nobody was asked of yet, and that said nothing yet, is told of no change.
        let shown_before = one.asked || one.recorded != Recorded::default();
        match one.recorded.asks_again(&said).filter(|_| shown_before) {
            Some(changed) => one.asks_anew(self.question(), changed),
            None if one.asked => one.asking.shown.push(one.digest()),
            None => {}
        }
        one.recorded = said;
        true
    }

    /// **View changes** was pressed on chat `session`'s ask for `key` (R-302): the person
    /// viewed its whole diff at its head, read from the forge (Q277). An ask on no known host
    /// marks nothing.
    pub fn view(&self, session: u32, key: &MergeKey) {
        if let Some(on) = self.on_host(session, key) {
            self.viewed.mark(&on, key.number, &key.head, &key.base);
        }
    }

    /// purlis pushed `head` to `repo` for chat `session` (R-124): the commit the push sent.
    pub fn pushed(&self, session: u32, repo: &OnHost, head: &HeadSha) {
        self.pushes.record(session, repo, head);
    }

    /// **The waiting asks whose head the person viewed an older head of, with no count yet**
    /// (R-123, Q277): the repo, the viewed head and the ask's head. The app asks the forge for
    /// each count ([`Holds::ahead`]) on every path that finds a move: the chat's try again, a
    /// re-read, View changes and the watch.
    pub fn uncounted(&self) -> Vec<(OnHost, HeadSha, HeadSha)> {
        let waiting = self.lock().clone();
        let mut uncounted: Vec<(OnHost, HeadSha, HeadSha)> = Vec::new();
        for one in waiting {
            let Some(on) = self.on_host(one.session, &one.key) else {
                continue;
            };
            let Some(from) = self.viewed.of(&on, one.key.number, &one.key.base) else {
                continue;
            };
            let one = (on, from, one.key.head);
            if one.1 != one.2
                && self.ahead.of(&one.0, &one.1, &one.2).is_none()
                && !uncounted.contains(&one)
            {
                uncounted.push(one);
            }
        }
        uncounted
    }

    /// The forge counted `to` `commits` ahead of `from` in `repo` (R-123).
    pub fn ahead(&self, repo: &OnHost, from: &HeadSha, to: &HeadSha, commits: u32) {
        self.ahead.count(repo, from, to, commits);
    }

    /// **Whether chat `session`'s ask for `key` shows what `digest` is of** ([`Waits::digest`]):
    /// what a press hands back of its row. So does a row drawn since the person was asked, where
    /// every change after it was for the tighter or the greener (#10785).
    pub fn shows(&self, session: u32, key: &MergeKey, digest: &str) -> bool {
        self.lock().iter().any(|one| {
            one.session == session
                && one.key == *key
                && (one.digest() == digest
                    || (one.asked && one.asking.shown.iter().any(|shown| shown == digest)))
        })
    }

    /// **The watch of every waiting ask's request** (R-125): `read` says where the forge has
    /// each now, or nothing where it did not answer. The same head shows the new read, and the
    /// ask keeps its asked mark while no fact changed that is asked of again; a moved head retires the
    /// ask for one at the new head (Q242). What the window must redraw is said: each ask that
    /// moved, and each whose facts changed at the same head (Q277).
    ///
    /// **`landed` is read first** (#9038): whether the forge has the request already queued or
    /// merged at the ask's own head and into its own base (#9056), or closed without merging at
    /// any (#8659) ([`landed`]).
    /// Where it has, the ask goes, and its chat's slot with it, and is said
    /// [`Watched::Settled`], and nothing is merged or queued: the watch only reads. Where it says
    /// open, or nothing, `read` is asked as before, so a head that moved is still asked again.
    ///
    /// Each is asked of one chat's ask, by its session and key (#9491): two chats may ask about
    /// one request at one head, and each ask keeps the facts it shows.
    pub fn watch(
        &self,
        landed: &dyn Fn(u32, &MergeKey) -> Option<crate::forge::pr::Landing>,
        read: &AsksRead<'_>,
    ) -> Vec<Watched> {
        let mut watched = Vec::new();
        let waiting = self.lock().clone();
        for one in waiting {
            // A row whose press is at the forge is its press's to answer: the watch leaves it.
            if one.performing.is_some() {
                continue;
            }
            if let Some(landing @ (Landing::Queued | Landing::Merged | Landing::Closed)) =
                landed(one.session, &one.key)
            {
                let mut held = self.lock();
                let before = held.len();
                // Read again under the lock: a press that started since the list was taken
                // has the row, and answers it (#9156).
                held.retain(|it| {
                    !(it.session == one.session && it.key == one.key && it.performing.is_none())
                });
                if held.len() < before {
                    watched.push(Watched::Settled {
                        session: one.session,
                        key: one.key,
                        landing,
                    });
                }
                continue;
            }
            let Some((now, facts)) = read(one.session, &one.key) else {
                continue;
            };
            let same = now == one.key;
            let Ok(refreshed) =
                self.refresh(one.session, &one.key, now.clone(), facts, Reread::Watches)
            else {
                continue;
            };
            if refreshed == Refreshed::Retired {
                watched.push(Watched::Retired(HeadMoved {
                    session: one.session,
                    was: one.key,
                    now,
                }));
            } else if !same {
                watched.push(Watched::Moved(HeadMoved {
                    session: one.session,
                    was: one.key,
                    now,
                }));
            } else if self.lock().iter().any(|after| {
                after.session == one.session
                    && after.key == one.key
                    && (!after.facts.shows_as(&one.facts)
                        || after.facts.ruleset != one.facts.ruleset
                        || after.asking.unread != one.asking.unread)
            }) {
                watched.push(Watched::Changed {
                    session: one.session,
                    key: one.key,
                });
            }
        }
        watched
    }

    /// The key of chat `session`'s waiting ask for request `number` of `repo` at `head`: what
    /// a press names, with the base the ask was raised at.
    pub fn key_of(
        &self,
        session: u32,
        repo: &Repo,
        number: u64,
        head: &HeadSha,
    ) -> Option<MergeKey> {
        self.lock()
            .iter()
            .find(|one| {
                one.session == session
                    && one.key.repo == *repo
                    && one.key.number == number
                    && one.key.head == *head
            })
            .map(|one| one.key.clone())
    }

    /// **The person's press**: chat `session`'s ask for `key` stays listed, marked as being
    /// performed (#9023), so a second press answers [`NotMerged::Performing`] and merges
    /// nothing. The forge is read again, and asked to merge exactly `key` by the repo's own
    /// method, only while it still merges into `key.base` (Q239). `seen` is the ruleset
    /// state the person's row showed: unless it is the one the ask holds, nothing is merged and
    /// the ask waits, showing what purlis read (R-150). Where the base moved or the forge
    /// refuses, the ask waits again, as it was, unless the chat's try again raised a newer ask
    /// for the request meanwhile: then one row stands for it, the newer. An ask that is gone when
    /// the refusal comes (its chat closed, its head moved, the request settled) stays gone.
    /// The performing mark is cleared on every exit, a panic in the forge call included. `by`
    /// is the human who pressed, which no chat can be.
    /// **A request the forge says conflicts with its base** (#9845), at the press's read or at a
    /// read after the forge refused it, is [`NotMerged::Conflicts`]: nothing is landed, and the
    /// ask is put away, so the same act is never offered again at a head no press can land.
    pub fn press(
        &self,
        session: u32,
        key: &MergeKey,
        seen: Seen,
        by: Answerer,
        forge: &dyn MergeForge,
    ) -> Result<(HumanScope, Merged), NotMerged> {
        let press = self.presses.fetch_add(1, Ordering::Relaxed);
        let mut taken = {
            let mut held = self.lock();
            let at = held
                .iter()
                .position(|one| one.session == session && one.key == *key)
                .ok_or(NotMerged::NotHeld)?;
            if let Some(running) = held[at].performing {
                return Err(NotMerged::Performing(running.act));
            }
            if let Some(why) = held[at].held_back() {
                return Err(why);
            }
            if !held[at].asked {
                return Err(NotMerged::NotAsked);
            }
            if held[at].facts.ruleset.seen() != seen {
                return Err(NotMerged::RulesetChanged);
            }
            if let Some(why) = held[at].left_unread() {
                return Err(why);
            }
            // The ask stays listed while the forge is called, marked as being performed.
            held[at].performing = Some(Running {
                press,
                act: held[at].act,
            });
            held[at].clone()
        };
        let _performing = Performing {
            holds: self,
            session,
            key,
            press,
        };
        let shown = taken.facts.squash;
        let act = taken.act;
        let merged = forge
            .at(key)
            .map_err(NotMerged::Forge)
            .and_then(|at| {
                if at.base == key.base {
                    Ok(at)
                } else {
                    // A base purlis saw move is a change the person was not shown (#7213): the
                    // ask is asked of again, even once the base is put back.
                    taken.asked = false;
                    Err(NotMerged::BaseMoved {
                        was: key.base.as_str().to_owned(),
                        now: at.base.as_str().to_owned(),
                    })
                }
            })
            .and_then(|at| {
                // The method the row showed is the one the merge is made by, or none is made.
                if at.squash == shown {
                    Ok(at)
                } else {
                    taken.facts.squash = at.squash;
                    taken.asked = false;
                    Err(NotMerged::MethodMoved {
                        was: method_word(shown),
                        now: method_word(at.squash),
                    })
                }
            })
            .and_then(|at| {
                // A request the forge says conflicts with its base is never landed by a press:
                // the forge is not asked (#9845).
                if at.conflicts {
                    Err(NotMerged::Conflicts {
                        base: key.base.as_str().to_owned(),
                        act,
                    })
                } else {
                    Ok(at)
                }
            })
            .and_then(|at| {
                // Each act is performed by its own call, pinned to `key.head`; an enqueue
                // never falls back to a merge. A base that moved just before the call is
                // asked of again, as the first read's is (#9444).
                forge
                    .land(key, at.squash, act)
                    .inspect_err(|why| {
                        if matches!(why, NotMerged::BaseMoved { .. }) {
                            taken.asked = false;
                        }
                    })
                    .map_err(|why| conflicted(forge, key, act, why))
            });
        let mut held = self.lock();
        let at = held
            .iter()
            .position(|one| one.session == session && one.key == *key);
        match merged {
            Ok(merged) => {
                if let Some(at) = at {
                    held.remove(at);
                }
                Ok((by.scope(), merged))
            }
            // A conflict no press can land: the ask is put away, so the same act is not offered
            // again at this head (#9845). Only this ask, at this key: a newer ask the chat raised
            // meanwhile at another head stays.
            Err(why @ NotMerged::Conflicts { .. }) => {
                if let Some(at) = at {
                    held.remove(at);
                }
                Err(why)
            }
            Err(why) => {
                // Still listed: it waits again, as it was (with the method now shown). An ask
                // gone meanwhile (its chat closed, its head moved, the request settled) stays
                // gone.
                if let Some(at) = at.filter(|_| !taken.asked) {
                    held[at].facts.squash = taken.facts.squash;
                    let changed = match &why {
                        NotMerged::BaseMoved { was, now } => format!(
                            "the request was moved from {} to {}",
                            shown::named(was),
                            shown::named(now)
                        ),
                        NotMerged::MethodMoved { was, now } => {
                            format!("the repo now merges by {now}, not by {was}")
                        }
                        other => other.to_string(),
                    };
                    held[at].asks_anew(self.question(), changed);
                }
                Err(why)
            }
        }
    }

    /// **The person's Don't merge**: the ask waits no more and nothing is merged. An ask whose
    /// press is at the forge is not taken back, its answer is still to come:
    /// [`NotMerged::PerformingNotPutAway`]. One that was not waiting answers [`NotMerged::NotHeld`].
    pub fn dont_merge(&self, session: u32, key: &MergeKey, _by: Answerer) -> Result<(), NotMerged> {
        let mut held = self.lock();
        let at = held
            .iter()
            .position(|one| one.session == session && one.key == *key)
            .ok_or(NotMerged::NotHeld)?;
        if let Some(running) = held[at].performing {
            return Err(NotMerged::PerformingNotPutAway(running.act));
        }
        held.remove(at);
        Ok(())
    }

    /// Chat `session` has closed: none of its merge asks waits, **but one whose press is at the
    /// forge stays listed until that press returns** (#9463), so whatever asks whether a merge
    /// ask waits on its request (the forge route's retarget refusal) still sees it for the whole
    /// press. Its press's return takes it away, merged or not.
    pub fn forget(&self, session: u32) {
        {
            let mut held = self.lock();
            held.retain(|one| one.session != session || one.performing.is_some());
            if held.iter().any(|one| one.session == session) {
                self.ended
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner)
                    .push(session);
            }
        }
        self.pushes.forget(session);
        self.hosts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .retain(|(of, _, _)| *of != session);
    }
}

/// **Clears an ask's performing mark on every exit of its press** (#9023), a panic in the forge
/// call included, so the ask can be pressed and dismissed again.
struct Performing<'a> {
    holds: &'a Holds,
    session: u32,
    key: &'a MergeKey,
    press: u64,
}

impl Drop for Performing<'_> {
    fn drop(&mut self) {
        let mut held = self.holds.lock();
        for one in held.iter_mut() {
            if one.session == self.session
                && one.key == *self.key
                && one.performing.is_some_and(|it| it.press == self.press)
            {
                one.performing = None;
            }
        }
        // A chat that closed while this press was at the forge (#9463): its asks go now that no
        // press of theirs is.
        let mut ended = self
            .holds
            .ended
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if ended.contains(&self.session) {
            held.retain(|one| one.session != self.session || one.performing.is_some());
            if !held.iter().any(|one| one.session == self.session) {
                ended.retain(|session| *session != self.session);
            }
        }
    }
}

#[cfg(test)]
#[path = "mergehold/tests.rs"]
mod tests;
