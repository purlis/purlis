// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What became of a merge the forge route carried without the person** (#10662): read from the
//! forge's first answer to it, kept as the second line of the chat's enforcement log, and told to
//! the person as one Inbox Update. **A merge the forge queued ends once more** (#10664), as the
//! request merges or leaves the queue: a last line, and a second Update ([`update_at_the_end`]).
//!
//! The answer is the forge's, about a request of the chat's: a reason it gives is data, held to
//! one line and a length, and never shown where it holds an address or the credential. What does
//! not say plainly that the forge merged, queued or refused is [`MergeEnding::NoAnswer`].
//!
//! Every sentence here is about merging along the lineage, so
//! `tools/merge-lineage-words.test.mjs` reads the whole file for its vocabulary.

use serde_json::Value;

use crate::enforcement::{self, CarriedMerge};
use crate::forge::proxy::Kind;
use crate::inboxupdates::{self, Update};
use crate::mergehold::LandAs;

/// The most bytes of an answer that are read for its ending. The chat is given all of a longer
/// one, which reads as no answer.
pub const MOST_READ: usize = 256 << 10;

/// The most characters of the forge's reason that are kept.
const MOST_REASON: usize = 120;

/// The most characters of a chat's name in an Update, and of a repo's path: with them the longest
/// sentence here is within [`inboxupdates::MOST_SAID`].
const MOST_CHAT: usize = 50;
const MOST_REPO: usize = 90;

/// How many characters of a commit a sentence shows.
const SHOWN_OF_A_COMMIT: usize = 12;

/// What a carried merge came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MergeEnding {
    /// The forge merged it.
    Merged,
    /// The forge put it in its merge queue, which merges it or lets it go later.
    Queued,
    /// The forge refused it, for this reason.
    Refused(String),
    /// The forge did not answer, or not in a way that says which: it may have merged.
    NoAnswer,
    /// It was queued, and the merge queue let it go without merging it.
    LeftQueue,
}

/// The reason a merge with no answer is refused for, where the request was found closed.
const CLOSED: &str = "the request is closed";

impl MergeEnding {
    /// The ending as its line of the enforcement log holds it.
    pub fn logged(&self) -> String {
        match self {
            Self::Merged => enforcement::MERGED.to_owned(),
            Self::Queued => enforcement::QUEUED.to_owned(),
            Self::Refused(reason) => format!("refused {reason}"),
            Self::NoAnswer => "no answer".to_owned(),
            Self::LeftQueue => enforcement::LEFT_THE_QUEUE.to_owned(),
        }
    }

    /// The ending a line of the log says, or `None` where [`Self::logged`] writes no such text.
    pub fn of_log(text: &str) -> Option<Self> {
        match text {
            enforcement::MERGED => Some(Self::Merged),
            enforcement::QUEUED => Some(Self::Queued),
            enforcement::LEFT_THE_QUEUE => Some(Self::LeftQueue),
            "no answer" => Some(Self::NoAnswer),
            _ => {
                let reason = text.strip_prefix("refused ")?;
                (!reason.trim().is_empty() && shown(reason, MOST_REASON) == reason)
                    .then(|| Self::Refused(reason.to_owned()))
            }
        }
    }

    /// A refusal by its status alone.
    pub fn refused_with(status: u16) -> Self {
        Self::Refused(format!("HTTP {status}"))
    }

    /// A merge whose answer was never read, of a request that is closed now.
    pub fn closed() -> Self {
        Self::Refused(CLOSED.to_owned())
    }
}

/// **How a merge ended after the forge queued it** (#10664), or, of one whose answer was never
/// read, where it merged at another commit than the one it was pinned to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AtTheEnd {
    Merged,
    /// The merge queue let it go without merging it.
    Left,
    /// The request merged at this commit, which is not the one carried (R-208).
    MergedAt(String),
    /// It is queued still, and a chat said since that its head is not ready (R-056).
    SaidNotReady,
}

/// How a carried merge was sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SentAs {
    /// The forge's own merge route.
    Rest,
    /// A GraphQL mutation that asks for this.
    Graphql(LandAs),
}

/// **What the forge's answer to a carried merge says became of it.** `body` is `None` where it
/// could not be read whole; `secret` is whether a text holds what no answer may show.
pub fn read(
    kind: Kind,
    sent: SentAs,
    status: u16,
    body: Option<&[u8]>,
    secret: impl Fn(&str) -> bool,
) -> MergeEnding {
    let said: Option<Value> = body.and_then(|body| serde_json::from_slice(body).ok());
    let refused = |why: Option<&str>| match why.map(str::trim) {
        Some(why) if !why.is_empty() && !why.contains("://") && !secret(why) => {
            MergeEnding::Refused(shown(why, MOST_REASON))
        }
        _ => MergeEnding::refused_with(status),
    };
    match status {
        200..=299 => {
            let Some(said) = said else {
                return MergeEnding::NoAnswer;
            };
            match sent {
                SentAs::Rest if merged_by_rest(kind, &said) => MergeEnding::Merged,
                SentAs::Rest => MergeEnding::NoAnswer,
                SentAs::Graphql(act) => match read_graphql(kind, act, &said) {
                    Graphql::Did(ending) => ending,
                    Graphql::Refused(why) => refused(Some(why)),
                    Graphql::Unsaid => MergeEnding::NoAnswer,
                },
            }
        }
        // A gateway or a forge that gave up says nothing of the merge.
        408 | 500.. => MergeEnding::NoAnswer,
        _ => refused(said.as_ref().and_then(|said| said["message"].as_str())),
    }
}

/// Whether a merge route's answer says the request is merged.
fn merged_by_rest(kind: Kind, said: &Value) -> bool {
    match kind {
        Kind::GitHub => said["merged"] == true,
        Kind::GitLab => said["state"] == "merged",
    }
}

/// What a GraphQL answer says of the one mutation it answers.
enum Graphql<'a> {
    Did(MergeEnding),
    Refused(&'a str),
    Unsaid,
}

/// Reads a GraphQL answer. The mutation's field has whatever name the chat's document gave it, so
/// it is read by its place: under `data`, and not `null` where the forge did it.
fn read_graphql<'a>(kind: Kind, act: LandAs, said: &'a Value) -> Graphql<'a> {
    let fields: Vec<&Value> = said["data"]
        .as_object()
        .map(|data| data.values().collect())
        .unwrap_or_default();
    if !fields.is_empty() && fields.iter().all(|field| !field.is_null()) {
        return match (kind, act) {
            (Kind::GitHub, LandAs::Merge) => Graphql::Did(MergeEnding::Merged),
            (Kind::GitHub, LandAs::Enqueue) => Graphql::Did(MergeEnding::Queued),
            // GitLab answers a merge it refused with the payload, and the reasons inside it.
            (Kind::GitLab, _) => match fields.as_slice() {
                [field] if field["errors"][0].is_string() => {
                    Graphql::Refused(field["errors"][0].as_str().unwrap_or_default())
                }
                [field] if field["mergeRequest"]["state"] == "merged" => {
                    Graphql::Did(MergeEnding::Merged)
                }
                _ => Graphql::Unsaid,
            },
        };
    }
    let errors = said["errors"].as_array().map_or(&[][..], Vec::as_slice);
    // One about a field inside the payload comes after the mutation ran, whatever its kind.
    let of_the_payload = |error: &Value| error["path"].as_array().is_some_and(|at| at.len() > 1);
    if errors.iter().any(of_the_payload) {
        return Graphql::Unsaid;
    }
    // GitHub names the kind of every error it refused for. One with no kind is its own failure,
    // which may have come after the merge.
    let refusing = |error: &Value| {
        kind == Kind::GitLab || error["type"].is_string() || error["extensions"].is_object()
    };
    match errors.first() {
        Some(first) if fields.iter().all(|f| f.is_null()) && errors.iter().all(refusing) => {
            Graphql::Refused(first["message"].as_str().unwrap_or_default())
        }
        _ => Graphql::Unsaid,
    }
}

/// What the chat is told, on the `502`, of a carried merge the forge did not answer (R-178).
pub(crate) fn no_answer_said(repo: &str, request: u64, head: &str) -> String {
    format!(
        "purlis sent the merge of request {request} of {} at {} and the forge did not answer. It \
         may have merged. Read the request before you try again; a second pinned merge of the \
         same head changes nothing.",
        quoted(repo, MOST_REPO),
        short(head)
    )
}

/// What the chats of a carried merge are called, `None` for one purlis has no name for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Names {
    /// The chat that merged.
    pub chat: Option<String>,
    /// The chat that pushed the head.
    pub pushed_by: Option<String>,
    /// The chat that vouched, where the merge rests on a vouch.
    pub vouched_by: Option<String>,
}

/// **The first Update of a carried merge** (R-033), about chat `session`, which merged.
///
/// It is kept under the merge's own key (R-031), and one of a merge that did not go through under a
/// key of its own. The Inbox keeps the merges of one head apart where it is merged again
/// ([`family_of`]).
pub fn update(
    merge: &CarriedMerge<'_>,
    names: &Names,
    ending: &MergeEnding,
    session: Option<u32>,
    at: u64,
) -> Update {
    let repo = path_of(merge.repo);
    let chat = named(names.chat.as_deref(), "A chat purlis does not know");
    let what = format!(
        "request {} of {} at {}",
        merge.request,
        quoted(repo, MOST_REPO),
        short(merge.head)
    );
    let pushed = || {
        let pushed_by = named(names.pushed_by.as_deref(), "A chat purlis does not know");
        let vouched = match (merge.voucher, names.vouched_by.as_deref()) {
            (None, _) => String::new(),
            (Some(_), Some(name)) => {
                format!("; the chat {} vouched for it", quoted(name, MOST_CHAT))
            }
            (Some(_), None) => "; a chat purlis does not know vouched for it".to_owned(),
        };
        format!("{pushed_by} pushed it{vouched}.")
    };
    let (says, of_its_own) = match ending {
        MergeEnding::Merged => (
            format!("{chat} merged {what} without your press. {}", pushed()),
            "",
        ),
        MergeEnding::Queued => (
            format!(
                "{chat} put {what} in the merge queue without your press. {}",
                pushed()
            ),
            "",
        ),
        MergeEnding::Refused(reason) => (
            format!(
                "{chat} sent the merge of {what} without your press, and the forge refused it: \
                 `{reason}`."
            ),
            ":refused",
        ),
        MergeEnding::NoAnswer => (
            format!(
                "{chat} sent the merge of {what} without your press, and the forge did not \
                 answer. It may have merged."
            ),
            ":no-answer",
        ),
        MergeEnding::LeftQueue => {
            return update_at_the_end(merge, names, &AtTheEnd::Left, session, at);
        }
    };
    kept_as(merge, names, of_its_own, says, session, at)
}

/// **The second Update of a carried merge the forge queued** (R-032, R-208), about chat `session`,
/// which merged: how it ended. The first is left as it is.
pub fn update_at_the_end(
    merge: &CarriedMerge<'_>,
    names: &Names,
    end: &AtTheEnd,
    session: Option<u32>,
    at: u64,
) -> Update {
    let request = request_of(merge);
    let head = short(merge.head);
    let by = named(names.chat.as_deref(), "a chat purlis does not know");
    let says = match end {
        AtTheEnd::Merged => format!("{request}, queued at {head} by {by}, merged."),
        AtTheEnd::Left => {
            format!("{request}, queued at {head} by {by}, left the merge queue without merging.")
        }
        AtTheEnd::MergedAt(other) => format!(
            "{request} merged at {}, not at the carried {head}.",
            short(other)
        ),
        AtTheEnd::SaidNotReady => format!(
            "{request}, queued at {head} by {by}, was said not ready after it was queued. It can \
             still merge."
        ),
    };
    kept_as(merge, names, ENDED, says, session, at)
}

/// **What the person's Update says of a request their own press queued**, or that purlis found queued
/// with no merge of a chat's behind it, **said not ready at that head since** (#11212), as
/// [`AtTheEnd::SaidNotReady`] says it of a chat's, and the key it is kept under: as a merge to check,
/// since one the person pressed is not one merged without them.
#[must_use]
pub fn queued_by_no_chat_said_not_ready(request: &CarriedMerge<'_>) -> (String, String) {
    let says = format!(
        "{}, queued at {}, was said not ready after it was queued. It can still merge.",
        request_of(request),
        short(request.head)
    );
    let repo = path_of(request.repo);
    let key = key_from(TO_CHECK, repo, request.request, request.head, ENDED);
    (key, says)
}

/// **What the chat that merged and the chat that pushed the head are told** of a request the merge
/// queue let go, after its name: `vouched`, where the merge went on a vouch, and `again`, where the
/// request is open at `head` still, so it can be queued again.
pub fn let_go_said(head: &str, vouched: bool, again: bool) -> String {
    let next = match (again, vouched) {
        (false, _) => "",
        (true, true) => " Its ready vouch still stands; enqueue it again, pinned.",
        (true, false) => " Enqueue it again, pinned.",
    };
    format!(
        "left the merge queue at {} without merging.{next}",
        short(head)
    )
}

/// **What the chat that queued a request is told where it is said not ready at that `head`** while it
/// waits (R-056), after its name.
pub fn said_not_ready(head: &str) -> String {
    format!(
        "was said not ready at {} after it was queued, and it can still merge. Take it out of the \
         merge queue, or tell the person.",
        short(head)
    )
}

/// ``Request N of `<repo>` ``, which starts a sentence.
fn request_of(merge: &CarriedMerge<'_>) -> String {
    format!(
        "Request {} of {}",
        merge.request,
        quoted(path_of(merge.repo), MOST_REPO)
    )
}

/// The repo's path, of `host/owner/repo`.
fn path_of(repo: &str) -> &str {
    repo.split_once('/').map_or(repo, |(_, at)| at)
}

fn kept_as(
    merge: &CarriedMerge<'_>,
    names: &Names,
    of_its_own: &str,
    says: String,
    session: Option<u32>,
    at: u64,
) -> Update {
    Update {
        key: key(path_of(merge.repo), merge.request, merge.head, of_its_own),
        kind: inboxupdates::Kind::MergeCarried,
        at,
        session,
        chain: names.chat.iter().cloned().collect(),
        says,
        read: false,
        dismissed: false,
        baselined: false,
    }
}

/// What a key of a merge's Update starts with.
const KEY: &str = "merge-carried:";

/// What a key of an Update of a merge the person pressed starts with.
const TO_CHECK: &str = "merge-to-check:";

/// Which of its Updates one that says how a queued request ended, or was said not ready, is.
const ENDED: &str = ":ended";

/// The longest that may follow a merge's own key: which of its Updates it is, and its count where
/// the same head was merged before ([`crate::inboxupdates::Store::note`]).
const LONGEST_AFTER: usize = ":no-answer:200".len();

/// `merge-carried:<repo>:<n>:<sha>`, and which of its Updates it is. A key is cut at its end, where
/// the commit is, so of a repo too long for one the end of its path is kept instead: the same of
/// each of its Updates.
fn key(repo: &str, request: u64, head: &str, of_its_own: &str) -> String {
    key_from(KEY, repo, request, head, of_its_own)
}

/// [`key`], starting with `start`.
fn key_from(start: &str, repo: &str, request: u64, head: &str, of_its_own: &str) -> String {
    let rest = format!(":{request}:{head}");
    let room = inboxupdates::MOST_KEY - start.len() - rest.len() - LONGEST_AFTER;
    let skipped = repo.chars().count().saturating_sub(room);
    let repo: String = repo.chars().skip(skipped).collect();
    format!("{start}{repo}{rest}{of_its_own}")
}

/// **The merge `key` is of an Update of**: its repo, request and commit, whichever of its Updates
/// it names. No repo's path holds a colon.
pub(crate) fn family_of(key: &str) -> &str {
    key.match_indices(':')
        .nth(3)
        .map_or(key, |(at, _)| &key[..at])
}

/// The chat named `name`, or `unnamed` where it has none.
fn named(name: Option<&str>, unnamed: &str) -> String {
    name.filter(|name| !name.trim().is_empty())
        .map_or_else(|| unnamed.to_owned(), |name| quoted(name, MOST_CHAT))
}

/// The start of a commit, as a sentence shows it.
fn short(head: &str) -> String {
    let start: String = head.chars().take(SHOWN_OF_A_COMMIT).collect();
    format!("`{start}`")
}

/// `text`, which somebody else wrote, inside quotes of its own in a sentence.
pub(crate) fn quoted(text: &str, longest: usize) -> String {
    format!("`{}`", shown(text, longest))
}

/// `text` on one line, with no quote that ends the one around it, and at most `longest` characters:
/// marked before it is cut, so a mark never makes it longer.
fn shown(text: &str, longest: usize) -> String {
    let marked = purlis_unicode::marked(text, purlis_unicode::Breaks::Marked).replace('`', "'");
    if marked.chars().count() <= longest {
        return marked;
    }
    let mut cut: String = marked.chars().take(longest - 1).collect();
    cut.push('…');
    cut
}

#[cfg(test)]
mod tests {
    use super::*;

    const HEAD: &str = "1234567890abcdef1234567890abcdef12345678";

    fn merge<'a>(repo: &'a str, voucher: Option<&'a str>) -> CarriedMerge<'a> {
        CarriedMerge {
            repo,
            request: 7,
            head: HEAD,
            voucher,
            ..CarriedMerge::default()
        }
    }

    fn names(name: &str) -> Names {
        Names {
            chat: Some(name.to_owned()),
            pushed_by: Some("parser".to_owned()),
            vouched_by: Some("checker".to_owned()),
        }
    }

    fn says(voucher: Option<&str>, names: &Names, ending: &MergeEnding) -> String {
        update(
            &merge("github.com/acme/app", voucher),
            names,
            ending,
            None,
            1,
        )
        .says
    }

    #[test]
    fn a_carried_merges_update_names_who_merged_pushed_and_vouched() {
        let all = names("steward");
        assert_eq!(
            says(Some("id"), &all, &MergeEnding::Merged),
            "`steward` merged request 7 of `acme/app` at `1234567890ab` without your press. \
             `parser` pushed it; the chat `checker` vouched for it."
        );
        assert_eq!(
            says(Some("id"), &Names::default(), &MergeEnding::Queued),
            "A chat purlis does not know put request 7 of `acme/app` at `1234567890ab` in the \
             merge queue without your press. A chat purlis does not know pushed it; a chat purlis \
             does not know vouched for it."
        );
        assert_eq!(
            says(None, &all, &MergeEnding::Refused("Not mergeable".into())),
            "`steward` sent the merge of request 7 of `acme/app` at `1234567890ab` without your \
             press, and the forge refused it: `Not mergeable`."
        );
        assert_eq!(
            says(None, &all, &MergeEnding::NoAnswer),
            "`steward` sent the merge of request 7 of `acme/app` at `1234567890ab` without your \
             press, and the forge did not answer. It may have merged."
        );
    }

    /// #10664: the three ways a queued merge ends, with the design's words.
    #[test]
    fn a_queued_merges_second_update_says_how_it_ended() {
        let says = |end| {
            let merge = merge("github.com/acme/app", None);
            update_at_the_end(&merge, &names("steward"), &end, None, 1).says
        };
        assert_eq!(
            says(AtTheEnd::Merged),
            "Request 7 of `acme/app`, queued at `1234567890ab` by `steward`, merged."
        );
        assert_eq!(
            says(AtTheEnd::Left),
            "Request 7 of `acme/app`, queued at `1234567890ab` by `steward`, left the merge queue \
             without merging."
        );
        assert_eq!(
            says(AtTheEnd::MergedAt("f".repeat(40))),
            "Request 7 of `acme/app` merged at `ffffffffffff`, not at the carried `1234567890ab`."
        );
        assert_eq!(
            says(AtTheEnd::SaidNotReady),
            "Request 7 of `acme/app`, queued at `1234567890ab` by `steward`, was said not ready \
             after it was queued. It can still merge."
        );
    }

    /// #11212: the same words for one the person's press queued, which names no chat that merged.
    #[test]
    fn a_pressed_requests_not_ready_is_said_without_a_chat() {
        let merge = merge("github.com/acme/app", None);
        let (key, says) = queued_by_no_chat_said_not_ready(&merge);
        assert_eq!(
            says,
            "Request 7 of `acme/app`, queued at `1234567890ab`, was said not ready after it was \
             queued. It can still merge."
        );
        assert_eq!(key, format!("merge-to-check:acme/app:7:{HEAD}:ended"));
    }

    /// An Update is cut at its end, so a name of any length or shape leaves the sentence whole.
    #[test]
    fn no_name_makes_an_update_longer_than_one_is_kept() {
        for hostile in ["n".repeat(5000), "\n".repeat(5000), "`".repeat(5000)] {
            let all = Names {
                chat: Some(hostile.clone()),
                pushed_by: Some(hostile.clone()),
                vouched_by: Some(hostile.clone()),
            };
            let repo = format!("gitlab.com/{}", "g/".repeat(400));
            let merge = CarriedMerge {
                request: u64::from(u32::MAX),
                ..merge(&repo, Some("id"))
            };
            let reason = shown(&hostile, MOST_REASON);
            for ending in [
                MergeEnding::Merged,
                MergeEnding::Queued,
                MergeEnding::Refused(reason),
                MergeEnding::NoAnswer,
            ] {
                let said = update(&merge, &all, &ending, None, 1).says;
                assert!(said.chars().count() <= inboxupdates::MOST_SAID, "{said}");
                assert_eq!(said.lines().count(), 1, "{said}");
            }
        }
    }

    #[test]
    fn each_merges_key_is_whole_however_long_its_repo() {
        let of = |repo: &str, ending: &MergeEnding| {
            update(&merge(repo, None), &Names::default(), ending, None, 1).key
        };
        let long = format!("gitlab.com/{}app", "group/".repeat(100));
        assert_eq!(
            of("github.com/acme/app", &MergeEnding::Queued),
            format!("merge-carried:acme/app:7:{HEAD}")
        );
        for ending in [
            MergeEnding::Merged,
            MergeEnding::Refused("no".into()),
            MergeEnding::NoAnswer,
        ] {
            let key = of(&long, &ending);
            assert!(key.chars().count() <= inboxupdates::MOST_KEY, "{key}");
            assert!(key.contains(&format!("/app:7:{HEAD}")), "{key}");
        }
        assert_ne!(
            of(&long, &MergeEnding::Merged),
            of(&long, &MergeEnding::NoAnswer)
        );
    }

    #[test]
    fn what_the_log_is_given_reads_back_as_the_same_ending() {
        let reason = shown(&"a`\n".repeat(200), MOST_REASON);
        for ending in [
            MergeEnding::Merged,
            MergeEnding::Queued,
            MergeEnding::NoAnswer,
            MergeEnding::LeftQueue,
            MergeEnding::closed(),
            MergeEnding::refused_with(405),
            MergeEnding::Refused(reason),
        ] {
            assert_eq!(MergeEnding::of_log(&ending.logged()), Some(ending));
        }
        for bad in ["", "done", "refused", "refused ", "refused a\nb"] {
            assert_eq!(MergeEnding::of_log(bad), None, "{bad:?}");
        }
        assert_eq!(
            MergeEnding::of_log(&format!("refused {}", "n".repeat(500))),
            None
        );
    }

    /// GraphQL answers a merge with 200 whatever became of it.
    #[test]
    fn a_graphql_answer_says_refused_only_where_the_forge_says_why() {
        let read = |kind, said: &str| {
            let sent = SentAs::Graphql(LandAs::Merge);
            super::read(kind, sent, 200, Some(said.as_bytes()), |_| false)
        };
        // GitHub's own failure has no kind: the merge may have gone through before it.
        let failed = r#"{"data":{"m":null},"errors":[{"message":"Something went wrong"}]}"#;
        assert_eq!(read(Kind::GitHub, failed), MergeEnding::NoAnswer);
        // It merged, and something else the document asked for could not be read.
        let beside = r#"{"data":{"m":{"x":null}},"errors":[{"type":"FORBIDDEN","message":"x"}]}"#;
        assert_eq!(read(Kind::GitHub, beside), MergeEnding::Merged);
        let invalid = r#"{"errors":[{"extensions":{"code":"undefinedField"},"message":"No x"}]}"#;
        assert_eq!(
            read(Kind::GitHub, invalid),
            MergeEnding::Refused("No x".into())
        );
        // An error about a field of the payload comes after the merge: it says nothing of it.
        let deeper = r#"{"data":{"m":null},"errors":[{"type":"FORBIDDEN",
            "path":["m","pullRequest","title"],"message":"x"}]}"#;
        assert_eq!(read(Kind::GitHub, deeper), MergeEnding::NoAnswer);
        let itself = r#"{"data":{"m":null},"errors":[{"type":"FORBIDDEN","path":["m"],
            "message":"x"}]}"#;
        assert_eq!(read(Kind::GitHub, itself), MergeEnding::Refused("x".into()));
        let gitlab = r#"{"data":{"m":{"errors":["Not open"],"mergeRequest":null}}}"#;
        assert_eq!(
            read(Kind::GitLab, gitlab),
            MergeEnding::Refused("Not open".into())
        );
        let merged = r#"{"data":{"m":{"errors":[],"mergeRequest":{"state":"merged"}}}}"#;
        assert_eq!(read(Kind::GitLab, merged), MergeEnding::Merged);
        // A document that did not ask for the state is not told it merged.
        let unsaid = r#"{"data":{"m":{"errors":[]}}}"#;
        assert_eq!(read(Kind::GitLab, unsaid), MergeEnding::NoAnswer);
    }

    #[test]
    fn a_reason_that_holds_the_credential_is_never_kept() {
        let said = br#"{"message":"bad token s3cret"}"#;
        let ending = read(Kind::GitHub, SentAs::Rest, 422, Some(said), |text| {
            text.contains("s3cret")
        });
        assert_eq!(ending, MergeEnding::refused_with(422));
    }
}
