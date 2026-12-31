// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What the chat is told** when a request of it is a held act (ADR 0128 D8.1): the one sentence
//! the proxy's 403 carries, and the reason when nobody was asked.
//!
//! Every sentence says that purlis holds the act, that the chat did not perform it, and what
//! happens next. None says the act will happen: it happens when the person presses, which a yes
//! in the chat is not.

use super::{NOBODY_HERE, Refused, Requested, Shown, Why};
use crate::mergehold::{Base, LandAs, MergeKey, Request};

/// The noun of a CI-file push, and what [`asked`] says once the person has been asked: what
/// [`is_a_held_push`] tells a held push by.
const CI_PUSHES: &str = "pushes that change CI files";
const ASKED: &str = "It has asked the person;";

/// The noun an act is told with, and the verb of its press.
fn words(requested: &Requested) -> (&'static str, &'static str, &'static str) {
    match requested {
        Requested::Merge(request) => match request.act {
            LandAs::Merge => ("merges", "merge", "the merge"),
            LandAs::Enqueue => (
                "merge-queue entries",
                "enqueue",
                "putting it in the merge queue",
            ),
        },
        Requested::Tag { .. } => ("tags", "tag", "the tag"),
        Requested::Release { .. } => ("releases", "release", "the release"),
        Requested::CiPush { .. } => (CI_PUSHES, "push", "the push"),
        Requested::Fork { .. } => ("forks", "fork", "the fork"),
    }
}

/// **The 403's one sentence for a held act the person has been asked about.**
///
/// For a merge it is ADR 0128 D8.1's: *"purlis holds merges. It has asked the person; the merge
/// happens when they approve it in Asks."*
pub fn asked(requested: &Requested) -> String {
    let (nouns, _, the) = words(requested);
    format!("purlis holds {nouns}. {ASKED} {the} happens when they approve it in Asks.")
}

/// **Whether `text`, what git printed of a refused push, says that a CI-file push waits on the
/// person**, who may yet publish it (#10487): they were asked ([`asked`]), or nobody was there
/// and it is queued for them ([`NOBODY_HERE`]). Never [`not_asked`]'s other sentences, whose push
/// will not happen.
pub fn is_a_held_push(text: &str) -> bool {
    [ASKED, NOBODY_HERE]
        .iter()
        .any(|then| text.contains(&format!("purlis holds {CI_PUSHES}. {then}")))
}

/// **The ask, named**, so the chat can say which one it waits on: its number, what it is of and
/// what it names, in the words the window draws.
pub fn naming(id: u64, shown: &Shown) -> String {
    let named = named(shown).map_or(String::new(), |named| format!(" {named}"));
    format!("Ask {id}: {}{named} in {}.", shown.kind, shown.repo)
}

/// **What a held merge's row in Asks says** (R-114): the act, the request, its repo and the head
/// it is asked at. The window draws these words, and the chat is told them ([`merge_naming`]), so
/// the two never disagree.
pub fn merge_row(act: LandAs, key: &MergeKey) -> String {
    let head = &key.head.as_str()[..12];
    let (number, repo) = (key.number, key.repo.as_str());
    match act {
        LandAs::Merge => format!("Merge request {number} of {repo} at {head}? There is no undo."),
        LandAs::Enqueue => {
            format!("Enqueue request {number} of {repo} at {head} in the merge queue?")
        }
    }
}

/// How [`merge_naming`] opens: what the forge route's 403 keeps of the app's answer (#9752).
pub const MERGE_NAMED: &str = "The ask in Asks reads: ";

/// **The merge ask, named** (#9728), so the chat can say which one it waits on and the person can
/// find it: a merge ask has no number of its own, so it is named by its row's words, the request's
/// number and head among them.
pub fn merge_naming(act: LandAs, key: &MergeKey) -> String {
    format!("{MERGE_NAMED}\"{}\"", merge_row(act, key))
}

/// **The sentence for a request the forge says conflicts with its base** (#9728): the forge
/// refuses to merge or queue it, so nobody is asked, and the chat is told to bring the base in
/// first. The base is the one the forge named, checked ([`Base`]) and quoted (#9752).
/// **`waiting`: the chat's ask for the request already waits in Asks** (#9752), so nobody was
/// asked again, and the chat is told that ask would be refused too, never that nobody was asked.
pub fn conflicts(request: &Request, base: &Base, waiting: bool) -> String {
    let doing = match request.act {
        LandAs::Merge => "merge it",
        LandAs::Enqueue => "put it in the merge queue",
    };
    let repo = request
        .repo
        .as_ref()
        .map(|repo| format!(" of {}", repo.as_str()))
        .unwrap_or_default();
    let base = super::prepare::quoted(base.as_str());
    let asked = if waiting {
        "nobody was asked again: the ask already waiting in Asks for it would be refused too"
    } else {
        "nobody was asked"
    };
    format!(
        "request {}{repo} conflicts with its base {base}, so the forge would refuse to {doing}, \
         and {asked}. Merge {base} into its branch first (`purlis worktree update --merge`), \
         push, then ask again at the new head.",
        request.number
    )
}

/// **What an ask names**, as its row draws it: the tag, the branch or the source.
pub fn named(shown: &Shown) -> Option<&str> {
    ["Tag", "Branch", "Source"]
        .iter()
        .find_map(|label| shown.rows.iter().find(|row| row.label == *label))
        .map(|row| row.value.as_str())
}

/// **The 403's sentence where nobody was asked**, because `why`.
pub fn not_asked(requested: &Requested, why: &Refused) -> String {
    let (nouns, _, the) = words(requested);
    match why {
        Refused::Unattended { .. } => format!("purlis holds {nouns}. {NOBODY_HERE}"),
        _ => format!(
            "purlis holds {nouns}. Nobody was asked, so {the} will not happen: {}",
            refused(why)
        ),
    }
}

/// **The 403's sentence for a request refused whole**, held for nobody.
pub fn refused_request(why: &Why) -> String {
    match why {
        Why::TagMoved => {
            "purlis never moves a tag that exists. Make a new tag with another name.".to_owned()
        }
        Why::TagDeleted => {
            "purlis never deletes a tag for a chat. Ask the person to delete it on the forge."
                .to_owned()
        }
        Why::ForkElsewhere => {
            "purlis forks only into the person's own account, so a fork into another organization \
             or namespace is refused."
                .to_owned()
        }
        Why::NotRecorded => {
            "This repo is not one the person recorded for this chat, so purlis does not act on it."
                .to_owned()
        }
        Why::MergesWithoutRequest => "purlis never merges a branch without a pull request or merge request. Open one and ask for it to be merged.".to_owned(),
        Why::ReleaseEdit => "purlis holds the making of a release only. Changing, deleting or adding files to one is the person's to do on the forge.".to_owned(),
        Why::AutoMerge => concat!(
            "Nobody was asked: ",
            crate::mergehold::auto_merge_why!(),
            " Ask the person to merge it, or send the merge without `merge_when_pipeline_succeeds` or `auto_merge` and the person is asked to merge it in Asks."
        )
        .to_owned(),
        Why::Unreadable(what) => {
            format!("purlis could not read this request ({what}), so it did nothing.")
        }
    }
}

/// A reason an act is not offered, as a sentence.
pub fn refused(why: &Refused) -> String {
    match why {
        Refused::NotRecorded(repo) => format!(
            "{} is not a repo the person recorded for this chat.",
            repo.as_str()
        ),
        Refused::TagExists { name, at } => format!(
            "The tag {} exists, at {}. purlis never moves a tag: use another name.",
            name.as_str(),
            &at.as_str()[..12]
        ),
        Refused::NoSuchCommit { rev, why } => {
            format!("purlis could not find the commit {rev} on the forge: {why}.")
        }
        Refused::NoCiFiles => "This push changes no CI file, so no press is needed.".to_owned(),
        // No sign-in can help (#8265): the reason says what the person does instead.
        Refused::NoWorkflowCredential(why) => {
            format!("A push that changes CI files is not offered: {why}.")
        }
        Refused::CiDiff(why) => format!(
            "A push that may change CI files is refused, because its changes could not be \
             shown: {why}"
        ),
        Refused::CannotCheck(why) => super::cannot_check_said(why),
        // Nobody is asked, and the chat is told why and the way that works (#9746), in one sentence
        // that fits whole in a withdrawn ask's line (#9782). Its base is quoted, and said once.
        Refused::Behind(base) => format!(
            "{}, so a push would undo what it gained since. Merge it in from a branch folder \
             (`purlis worktree update --merge`), then push.",
            super::behind_why(&super::prepare::quoted(base))
        ),
        // Its CI files are still compared with the default branch's tip, never this branch's
        // (#9782), and what brings this branch's commits in is a merge of it, not of the base.
        Refused::BehindItsBranch(branch) => format!(
            "{} on the forge (CI files are compared with the default branch's tip): run \
             `purlis worktree update --merge --base origin/<branch>`, then push.",
            super::behind_why(&super::prepare::quoted(branch))
        ),
        Refused::BehindDefault { default, files } => super::behind_default_why(default, files),
        Refused::ForkNotAllowed(repo) => format!(
            "The host does not let the person fork {}. Ask an owner to allow forks.",
            repo.as_str()
        ),
        Refused::Text(what) => format!("Not offered: {what}."),
        Refused::Forge(why) => format!("The forge did not say: {why}."),
        Refused::NotShown(why) => format!(
            "purlis could not show the ask in the person's window: {why}. Tell the person, who \
             can make it themselves."
        ),
        Refused::Unattended { .. } => NOBODY_HERE.to_owned(),
    }
}
