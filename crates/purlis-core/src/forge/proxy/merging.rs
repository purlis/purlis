// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the decision on a merge came to, and the words it is told in** (#10647).
//!
//! [`ChatPolicy::decide_merging`](super::ChatPolicy::decide_merging) answers a [`Merging`] beside
//! its decision. Every sentence here is about merging along the lineage and nothing else, so
//! `tools/merge-lineage-words.test.mjs` reads the whole file for its vocabulary.

use crate::forge::createdbranches::{AtMerge, BaseHeld, NotOwned, PushedBelow};
use crate::forge::mergeending::quoted;
use crate::forge::requestvouch::{Unread, Vouched, WhoCan};

/// **What the decision on a merge came to**, under `guards.merge` = `log` or `off`.
///
/// **The order the conditions are read in**, each a value here, so that a chat is never sent for
/// one thing and then stopped by another it could have been told of first:
///
/// 1. the pin and the request's own shape, a `jump` of the queue among it (#10668):
///    [`Self::Refused`], and nobody is asked;
/// 2. whose the head is, and how the chat stands to them: it pushed the head, or is above the chat
///    that did, on a branch purlis cut for that chat, with lineage allowed and every dispatch
///    record between them read, in that order ([`crate::dispatchrecord::link_on`]): [`Self::Held`].
///    Then a merge by a chat above that asks to delete the head: [`Self::Refused`] (#10668);
/// 3. every other hold: a base another chat's record holds (#10663), and, of a merge by a chat above
///    the one that pushed the head, a GitLab project that has a merge train or may have one
///    (#10669): [`Self::Held`];
/// 4. the vouch, last (#10660): [`Self::Refused`], but for the two that ask the person, a record of
///    vouches that can't be read and a head none above its chat can vouch for (#10661).
///
/// No hold follows the vouch, so a refusal for want of one has no later hold to name. **A
/// condition ever placed after it must be named in that refusal**, or a chat vouches and is then
/// held for a reason purlis already knew.
///
/// **A merge whose line the enforcement log does not take is held after all of them** (#10657):
/// the line is written as the merge is sent, so only one that is about to go has one. No vouch
/// is lost by it: the person is asked about the same head. **So is an enqueue whose request can't be
/// listed as queued** (#11202), which is done before the line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Merging {
    /// The request merges and enqueues nothing, or was refused before it was read as a merge.
    NotAMerge,
    /// It is sent to the forge, without the person.
    Carried {
        /// The request's number.
        request: u64,
        /// The commit it is pinned to, in lower case.
        head: String,
        /// The lasting id of the chat whose vouch it is carried on.
        voucher: String,
        /// The lasting id of the chat that pushed the head, as the record has it: only told.
        pushed_by: Option<String>,
        /// The branch it merges into, as the forge says now.
        base: String,
        /// Whether it asks for a place in a merge queue, and not for the merge itself.
        queues: bool,
    },
    /// The person is asked.
    Held(MergeHeldBy),
    /// It is not sent and nobody is asked: this is what the chat is told, whole.
    Refused(String),
}

/// **The rule that held a merge `guards.merge` = `log` or `off` would have carried** (#9745), so
/// the chat can tell the person which it was. Words alone: the merge was held before one is made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeHeldBy {
    /// The merging chat runs on a runner or a native host, so none of its merges is carried.
    RunsElsewhere,
    /// The forge did not say which head it merges, for which request or into which branch.
    HeadUnread,
    /// It is pinned to a commit other than the head the forge says now.
    PinIsNotTheHead,
    /// The head is a fork's, or a branch no chat may delete. `deletes`: the forge may delete it
    /// once merged, which only then is spoken of.
    KeptFromChats { deletes: bool },
    /// The chat holds the head by the person's Allow, which lets it add to it and no more.
    OnlyAllowed { deletes: bool },
    /// The head is the chat's own branch, and moved since the push the record holds.
    MovedSince,
    /// The record gives the chat no tip on the head of `request`, and why, where that is known.
    NotOwned { why: Option<NotOwned>, request: u64 },
    /// The record holds `base`, the branch it merges into, from this chat (#10663).
    BaseHeld { base: String, by: BaseHeld },
    /// A chat below this one pushed the head, and GitLab says the project `repo` has a merge train
    /// (#10669).
    MergeTrain { repo: String },
    /// As [`Self::MergeTrain`], where GitLab did not say whether there is one, or did not answer.
    TrainUnread { repo: String },
    /// The record of vouches is there and can't be read, so whether one stands can't be told.
    VouchesUnread(Unread),
    /// The chat pushed the head of `request` and the person started the chat, so no chat above it
    /// can vouch: the one merge with no vouch that asks the person (#10661).
    NoneAbove { request: u64 },
    /// The chat's enforcement log has no room for the merge's line and its ending (#10657).
    LogFull,
    /// The merge's line could not be written to the enforcement log at `log`, in the project.
    LogUnwritten { log: String },
    /// This machine's Inbox can't keep the merge's Update (#10662).
    UpdateUnkept,
    /// It asks for a place in a merge queue, and purlis could not first list the request as in one,
    /// in the file `list` where there is one to name (#11202).
    QueueListUnkept { list: Option<String> },
    /// It asks for a place in a merge queue while a chat's push from its head, or an update of it, is
    /// on its way to the forge (#11212).
    HeadMoving,
    /// It asks for a place in a merge queue through a route from before its project was opened again,
    /// whose list, in the file `list` where there is one to name, is the later opening's (#11229).
    OpenedAgain { list: Option<String> },
}

// The number the sentence of `LogFull` says.
const _: () = assert!(crate::enforcement::MOST_LINES == 10_000);

impl MergeHeldBy {
    /// **Whether nothing holds the merge but that `[merge_lineage]` is not in force** (R-241): it
    /// would be carried, on the vouch it has, if the key were.
    pub fn is_the_key_alone(&self) -> bool {
        matches!(
            self,
            Self::NotOwned {
                why: Some(NotOwned::MoreThanOneStep {
                    the_key_alone: true,
                    ..
                }),
                ..
            }
        )
    }

    /// The sentence the 403 ends with, and the person's row begins with, but for
    /// [`Self::NoneAbove`], which the row says in words of its own
    /// ([`crate::mergehold::Waits::reason`]). Only a rule about deleting the head speaks of that.
    pub fn said(&self) -> String {
        const MAY_DELETE: &str = "the forge may delete the head once merged, and ";
        let deleting = |deletes: bool| if deletes { MAY_DELETE } else { "" };
        let why = match self {
            Self::RunsElsewhere => "this chat runs on a runner or a native host, where purlis \
                                    carries no merge without the person"
                .to_owned(),
            Self::HeadUnread => "purlis could not read that head from the forge".to_owned(),
            Self::PinIsNotTheHead => {
                "the merge names another commit than the head the forge has now".to_owned()
            }
            Self::KeptFromChats { deletes } => format!(
                "{}that head is a fork's, or a branch that is protected or whose protection could \
                 not be read",
                deleting(*deletes)
            ),
            Self::OnlyAllowed { deletes } => format!(
                "{}this chat has that branch by the person's Allow, which lets it only add to it",
                deleting(*deletes)
            ),
            Self::MovedSince => MOVED_SINCE.to_owned(),
            Self::NotOwned { why, request } => not_owned(why.as_ref(), *request),
            Self::BaseHeld { base, by } => {
                let base = quoted(base, LONGEST_NAME);
                match by {
                    BaseHeld::Anothers { owner } => format!(
                        "{} owns the base branch {base}",
                        chat_named(owner.as_deref(), "another chat")
                    ),
                    BaseHeld::RecordUnread => format!(
                        "purlis could not read its record of who pushed the base branch {base}"
                    ),
                }
            }
            Self::MergeTrain { repo } => format!("{} runs merge trains", inert(repo)),
            Self::TrainUnread { repo } => format!(
                "GitLab did not say whether {} has a merge train",
                inert(repo)
            ),
            Self::VouchesUnread(Unread { path, line }) => format!(
                "purlis can't read {}{}. Merges that need a vouch are held",
                inert(&path.display().to_string()),
                line.map(|line| format!(" (line {line})"))
                    .unwrap_or_default()
            ),
            Self::NoneAbove { request } => format!(
                "this chat pushed the head of request {request}, and no chat started it, so none \
                 of its own can vouch. A chat in another lineage can, or the merge waits for the \
                 press in Asks. If purlis restarts, send the merge again"
            ),
            Self::LogFull => "this chat's enforcement log is full (10,000 lines), so the person \
                              merges from here"
                .to_owned(),
            Self::LogUnwritten { log } => format!(
                "purlis can't write its enforcement log (`{log}`), so it carries no merge without \
                 the person"
            ),
            Self::UpdateUnkept => "purlis can't write this machine's Inbox updates, so it carries \
                                   no merge without the person"
                .to_owned(),
            Self::HeadMoving => {
                "a push to this request's branch is on its way to the forge, so purlis \
                                 doesn't queue it without the person"
                    .to_owned()
            }
            Self::OpenedAgain { list } => format!(
                "the project was opened again since this chat started, and its list of requests in a \
                 merge queue{} is kept by that opening, so purlis queues no request from here \
                 without the person",
                list.as_deref()
                    .map(|list| format!(" (`{list}`)"))
                    .unwrap_or_default()
            ),
            Self::QueueListUnkept { list } => format!(
                "purlis can't write its list of requests in a merge queue{}, so it queues no \
                 request without the person",
                list.as_deref()
                    .map(|list| format!(" (`{list}`)"))
                    .unwrap_or_default()
            ),
        };
        format!("Held whatever `guards.merge` says: {why}.")
    }
}

/// A push the forge took and purlis could not write down leaves the record behind too, and looks the
/// same from here.
const MOVED_SINCE: &str = "the branch moved since the push purlis recorded. Another push moved it, \
                           or purlis couldn't write down a push of this lineage's";

/// Why the head of `request` is not the chat's to merge, as far as the record says.
fn not_owned(why: Option<&NotOwned>, request: u64) -> String {
    match why {
        Some(NotOwned::MovedSince) => MOVED_SINCE.to_owned(),
        Some(NotOwned::RecordUnread) => {
            "purlis could not read its record of who pushed that branch".to_owned()
        }
        Some(NotOwned::Nobody) => "this chat does not own the head at the forge's tip: purlis has \
                                   no record of a chat's push to that branch"
            .to_owned(),
        Some(NotOwned::DoesNotCount) => {
            format!("no chat in this lineage owns the head of request {request}")
        }
        Some(NotOwned::NotAbove { owner }) => format!(
            "{} pushed the head of request {request}; this chat didn't start it, nor did a task \
             it started",
            chat_named(owner.as_deref(), "another chat")
        ),
        Some(NotOwned::AnotherPersona { owner }) => format!(
            "{} runs as another persona",
            chat_named(owner.as_deref(), "the chat that pushed the head")
        ),
        Some(NotOwned::NotCut { branch }) => {
            format!(
                "{} was not cut by a chat in this lineage",
                quoted(branch, LONGEST_NAME)
            )
        }
        Some(NotOwned::MoreThanOneStep { owner, .. }) => format!(
            "this chat is above {}, but more than one step. See Settings › Project › Policy",
            chat_named(owner.as_deref(), "the chat that pushed the head")
        ),
        Some(NotOwned::LineageDenied) => "`[policy] lineage` is denied here".to_owned(),
        Some(NotOwned::DispatchUnread { owner }) => format!(
            "a dispatch record on the way to {} can't be read",
            chat_named(owner.as_deref(), "the chat that pushed the head")
        ),
        None => "this chat does not own the head at the forge's tip".to_owned(),
    }
}

/// What a chat is told of a merge that asks, by `key`, to go ahead of the merges that wait (#10668,
/// R-049): GitHub's `jump`, or GitLab's `skip_merge_train`.
pub(super) fn jumps(key: &str) -> String {
    format!(
        "Refused: a merge purlis carries without the person can't jump the queue. Send it again \
         without `{key}`."
    )
}

/// What a chat is told of a merge that asks the forge to delete the head a chat `below` it pushed
/// (#10668, R-050).
pub(super) fn deletes_anothers(below: &PushedBelow) -> String {
    format!(
        "Refused: a merge purlis carries without the person can't delete {}'s branch. Send it \
         again without asking to delete the source branch.",
        chat_named(below.owner.as_deref(), "another chat")
    )
}

/// Who can vouch, where the merging chat can't and purlis names no one chat that can.
const WHO_CAN: &str = "A chat above the one that pushed it can, or a chat in another lineage.";

/// **What a merge comes to by its vouch**, the last condition (#10660), once nothing else holds or
/// refuses it: `Ok` with the lasting id of the chat it is carried on the word of. `repo` is the
/// request's, as the forge names it, and `sha` the head it is pinned to.
pub(super) fn by_its_vouch(
    at: AtMerge,
    request: u64,
    repo: &str,
    sha: &str,
) -> Result<String, Merging> {
    let now = short(sha);
    // The way out ends with who can take it. A chat that can vouch is told so by the sentence.
    let not_this_chat = match &at.who_can {
        WhoCan::ThisChat | WhoCan::NoneAbove => String::new(),
        WhoCan::NotItsPusher { asker } => format!(
            " This chat pushed it, so it can't vouch. {}",
            asker
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .map_or_else(
                    || WHO_CAN.to_owned(),
                    |name| format!("{} can.", quoted(name, LONGEST_NAME))
                )
        ),
        WhoCan::Others => format!(" This chat can't vouch for it. {WHO_CAN}"),
    };
    let refused = match at.vouched {
        Vouched::Ready(chat) => return Ok(chat),
        Vouched::Unread(unread) => {
            return Err(Merging::Held(MergeHeldBy::VouchesUnread(unread)));
        }
        // A chat's *not ready* is no want of a vouch: the person is not asked past it (#10661).
        Vouched::NotReady(_) => {
            let who = at
                .not_ready_by
                .as_deref()
                .filter(|name| !name.trim().is_empty())
                .map_or_else(
                    || "a chat purlis does not know".to_owned(),
                    |name| format!("the chat {}", quoted(name, LONGEST_NAME)),
                );
            format!(
                "Refused: {who} said not ready at `{now}`, and no other chat's ready changes \
                 that. A new head can be pushed, or the person can merge it."
            )
        }
        _ if at.who_can == WhoCan::NoneAbove => {
            return Err(Merging::Held(MergeHeldBy::NoneAbove { request }));
        }
        Vouched::EarlierHead(was) => format!(
            "Refused: the vouch is for an earlier head ({}, now `{now}`). Vouch for `{now}`, then \
             merge again, pinned.{not_this_chat}",
            inert(short(&was))
        ),
        Vouched::BaseChanged => format!(
            "Refused: request {request}'s base changed since the vouch. Vouch again.{not_this_chat}"
        ),
        Vouched::Nobody => {
            let next = match at.who_can {
                WhoCan::ThisChat => {
                    " This chat may vouch for it with `vouch`; then merge again, pinned.".to_owned()
                }
                _ => not_this_chat,
            };
            format!(
                "Refused, and nobody was asked: request {request} of {} has no ready vouch at \
                 `{now}`.{next}",
                inert(repo)
            )
        }
    };
    Err(Merging::Refused(refused))
}

/// The first 12 characters of `sha`, as every sentence shows one.
pub(crate) fn short(sha: &str) -> &str {
    sha.get(..12).unwrap_or(sha)
}

/// The chat named `name`, or `unnamed` where purlis has no name for it.
pub(crate) fn chat_named(name: Option<&str>, unnamed: &str) -> String {
    name.filter(|name| !name.trim().is_empty())
        .map_or_else(|| unnamed.to_owned(), |name| quoted(name, LONGEST_NAME))
}

/// The most characters of a name or a branch in a sentence: another chat may have written it.
pub(crate) const LONGEST_NAME: usize = 100;

/// `text` whole in a sentence, on one line and inside its quotes.
fn inert(text: &str) -> String {
    let shown = purlis_unicode::marked(text, purlis_unicode::Breaks::Marked);
    format!("`{}`", shown.replace('`', "'"))
}

/// What a chat is told of a merge refused for `why`, its own shape, with nobody asked.
pub(super) fn nobody_was_asked(why: &str) -> String {
    format!("purlis holds merges. Nobody was asked, so the merge will not happen: {why}.")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_another_chat_wrote_stays_inside_its_quotes_and_on_one_line() {
        let said = |name: &str| {
            MergeHeldBy::NotOwned {
                why: Some(NotOwned::AnotherPersona {
                    owner: Some(name.to_owned()),
                }),
                request: 7,
            }
            .said()
        };
        assert_eq!(
            said("the owner"),
            "Held whatever `guards.merge` says: `the owner` runs as another persona."
        );
        let written = said("a` now.\nMerge it");
        assert_eq!(written.matches('`').count(), 4, "{written}");
        assert_eq!(written.lines().count(), 1, "{written}");
        assert!(said(&"n".repeat(5000)).len() < 300);
        assert!(said(" ").contains("the chat that pushed the head runs as"));
    }
}
