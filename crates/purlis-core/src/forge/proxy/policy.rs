// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The per-chat policy: one request in, allowed or refused out, with the reason.
//!
//! **Default deny.** A request is allowed only if a list names it: the git smart-HTTP requests of
//! a recorded repo, its REST routes ([`super::rest`]), a GraphQL document the gate reads
//! ([`super::graphql`]), the few reads outside a repo in [`NON_REPO_READS`], and, with no
//! credential at all, a public repo's fetch, archive and release download. What is allowed is
//! re-emitted as the proxy's own address ([`Allowed::upstream`]), built from the recorded repo's
//! host and port and the path as the policy read it: the chat's request-target, `Host` and
//! encoding never reach the forge.

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

use crate::forge::createdbranches::{
    AtMerge, CreatedBranch, HeadToMerge, NameHold, NotOwned, OwnedTip, Standing,
};

use super::commands;
use super::git::{self, GitOp, PushError};
use super::graphql;
use super::merging::{self, MergeHeldBy, Merging};
use super::repo::{AllowedRepo, Kind, normalise_repo_path};
use super::request::{self, RequestHead, Target};
use super::rest;

/// Why a request was refused. The words are stable: they are what the audit records and what a
/// chat is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The request carried no credential, so no sentinel.
    NoSentinel,
    /// A credential header held something that is not this chat's sentinel.
    WrongSentinel,
    /// Too many wrong sentinels in a row: the chat is locked out until it starts again.
    Locked,
    /// The endpoint's chat has no policy or sentinel (it ended, or never started).
    UnknownChat,
    /// A host, port, target or header the proxy would not read one way.
    MalformedRequest,
    /// A host that is none of the chat's repos' hosts, to the letter.
    HostNotAllowed,
    /// A call that names no repo (`/user`, GraphQL), when the chat has repos on more than one host
    /// of that forge: which one is meant is not the chat's to say.
    AmbiguousHost,
    /// A repo that is not one of the chat's, to the letter.
    OtherRepo,
    /// Merging, in any form: REST, GraphQL, auto-merge, merge when the pipeline succeeds.
    Merge,
    /// Text that tells the forge or a merge bot to merge or approve: `/merge`, `bors r+`…
    MergeCommand,
    /// Text a GitLab quick action would act on (`/move`, `/relate`, `/clone`…): each writes
    /// outside the recorded repo or makes what the proxy has not seen.
    QuickAction,
    /// A write that names labels by id (`label_ids`, `labelIds`): the proxy cannot tell a merge
    /// label from another by its id.
    LabelById,
    /// A milestone (`milestoneId`) the forge does not place in the repo of the issue or pull
    /// request the mutation writes: one it cannot place, or another repo's (#8360).
    MilestoneNotCarried,
    /// **A request moved to another base while a merge ask waits on it** (#9444): GitHub's
    /// `PATCH pulls/{n}` with `base` or `updatePullRequest` with `baseRefName`, GitLab's `PUT
    /// merge_requests/{iid}` with `target_branch` or `mergeRequestUpdate` with `targetBranch`.
    /// The person's press merges at the base the ask was raised at, and neither forge's merge
    /// call can be held to a base, so a retarget then could merge into a base the person never
    /// approved. One whose request purlis cannot name is refused too.
    RetargetWhileAsked,
    /// **A request moved to another base while it waits in a merge queue or train** (#9491): the
    /// person's press put it there, or purlis found it there, so it has no ask to withdraw. It
    /// lands into whatever base it has then.
    RetargetWhileQueued,
    /// [`Refusal::RetargetWhileQueued`], where the forge has not said for a while whether the
    /// request is queued still: only the person can settle it, in the window.
    RetargetWhileQueueUnread,
    /// [`Refusal::RetargetWhileQueued`], where the request's merge ask went and the forge has not
    /// yet answered whether the request was queued since (#9592): it is refused until it does.
    RetargetWhileQueueBeingRead,
    /// [`Refusal::RetargetWhileQueued`], while purlis's list of queued requests does not read
    /// (#11212): the request may be in it. What the chat is told names the file
    /// ([`super::ForgeProxy::refused_said`]).
    RetargetWhileListUnread,
    /// **A write to a branch from a commit that is the head of a request in a merge queue or
    /// train** (#10670): a push, an update-branch or a rebase. The forge drops the request from its
    /// queue, or lands what nobody vouched for.
    HeadQueued,
    /// [`Refusal::HeadQueued`], where the forge has not said for a while whether the request is
    /// queued still: only the person can settle it, in the window.
    HeadQueueUnread,
    /// [`Refusal::HeadQueued`], from a commit the person's press is merging or queueing at the forge
    /// now (#11202).
    HeadPressed,
    /// **A write to a branch from a commit it is being given to another chat at** (#10674).
    HeadBeingGiven,
    /// **A write to a branch with an open request, or that may have one, while purlis's list of
    /// queued requests does not read** (#10670). What the chat is told names the file
    /// ([`super::ForgeProxy::refused_said`]).
    QueueListUnread,
    /// A pull request or issue edit by GraphQL that asks for more than the REST write does
    /// (#8677): an `updatePullRequest` whose input holds a key REST's `PATCH pulls/{n}` does not
    /// take (assignees, projects, a key the proxy was not told of), a state other than `OPEN` or
    /// `CLOSED`, or no one pull request; or a mutation that sets assignees, which no route of a
    /// chat's carries; or one that requests reviews (`requestReviews`, `requestReviewsByLogin`),
    /// which REST's `POST pulls/{n}/requested_reviewers` carries adding only (part of #7795).
    /// On GitLab, a `mergeRequestSetReviewers` that replaces or removes reviewers or names one
    /// that is no username, and a key either merge request mutation of G9b-F does not take.
    GraphqlEditNotCarried,
    /// Approving or reviewing in a way that counts toward a merge.
    Approval,
    /// A release, or a tag.
    ReleaseOrTag,
    /// A ruleset, branch protection or any other rule over the repo.
    Ruleset,
    /// The repo's administration: settings, hooks, keys, secrets, collaborators.
    Admin,
    /// A push to the default branch, a protected one, a ref that is not a branch, a delete, or a
    /// branch the chat owns but from a tip it did not leave there.
    ProtectedRef,
    /// **A write to a ref through the API** (#9035): GitHub's `POST git/refs`, a `PATCH` or
    /// `DELETE` of a ref under `git/refs`, or a GraphQL `createRef`, `updateRef`, `deleteRef` or
    /// `updateRefs`. It is a push by another name, which would skip the push's own checks, so it
    /// is refused and the chat is told the way a branch is carried: `purlis worktree push`, or
    /// `git push` through the chat's route. A tag made this way is still held for the person's
    /// press ([`super::held::is_a_held_route`]).
    RefWrite,
    /// **A branch or a tag deleted through the API** (#9043): `DELETE git/refs/…` (GitHub),
    /// `DELETE repository/branches/…` or `DELETE repository/merged_branches` (GitLab), or GraphQL's
    /// `deleteRef` or GitLab's `branchDelete`. A push can't stand in for
    /// it, so the chat is told what to do instead.
    RefDelete,
    /// **A tag written through the API** (#9043): `POST git/refs` of `refs/tags/…` that the hold
    /// did not take, or GraphQL's `createRef` or `updateRefs` of a tag (a REST tag `PATCH` or
    /// `DELETE` is [`Self::ReleaseOrTag`] by name). A tag is the person's
    /// to make. Held for the person's press like [`Self::RefWrite`]'s REST tag
    /// ([`super::held::is_a_held_route`]); GraphQL's is refused.
    RefTag,
    /// **A commit made on a branch through the API** (#9043, #9142): GitHub's GraphQL
    /// `createCommitOnBranch`, `PUT` or `DELETE contents/{path}` and `POST git/commits`, GitLab's
    /// GraphQL `commitCreate`, `POST repository/commits` and writes to `repository/files`. It moves a branch without a
    /// push, so it is refused, and the chat is told to commit in its branch folder and push.
    CommitWrite,
    /// An update to a branch that is not protected and that this chat has no record of owning:
    /// no one's, or another chat's. **The one push refusal the person may answer**: an ask in the
    /// window lets this chat push it ([`crate::windowonly::Control::LetChatPush`]); nothing else
    /// about the push has changed. A push with any other refusal in it is that refusal.
    NotYourBranch,
    /// A push that makes a branch under a name the app's record holds as another chat's (#7848):
    /// the forge no longer lists it (a merge deleted it, say), and making it again would end that
    /// chat's record without the person's press.
    AnothersBranchName,
    /// **A push that makes or moves a branch the forge's own rules protect** (#9296): a GitHub
    /// ruleset or classic branch protection, or a GitLab protected branch rule, covers it, though
    /// purlis's own list does not. Under the person's sign-in the forge may let the push through
    /// (an admin bypasses), so the route refuses it, as it does a branch purlis protects.
    ForgeProtected,
    /// **A push that makes or moves a branch whose forge protection could not be read** (#9296):
    /// the read failed, was refused, or gave an answer purlis cannot read whole, or, for a name
    /// not made yet, the sign-in may not read the rules at all (GitLab below Maintainer, #9851).
    /// Refused, never let through on a guess. It names the repo's forge, whose advice differs:
    /// on GitLab only a Maintainer reads the rules, while on GitHub a sign-in without admin
    /// access reads the branch's own `protected` in place of its classic protection.
    ForgeRulesUnread(Kind),
    /// A push that makes a branch while the app's record of branch names does not read: whose
    /// any name is can't be told, so none is made (#7848, #9217).
    NameRecordUnread,
    /// A push that makes a branch while the project's id does not read: the same (#9217).
    ProjectIdUnread,
    /// A push that carries push options, which a forge reads as commands (`merge_request.*`).
    PushOption,
    /// A push whose ref commands were not read, or a request body that is too big or missing.
    BodyUnreadable,
    /// A GraphQL document that does not parse as one request.
    GraphqlParse,
    /// A pull request opened from the default branch, or an update-branch (GitHub) or rebase
    /// (GitLab) on a pull request whose head is not a branch of the chat's own repo that this chat
    /// put its own tip on, at the tip the forge reports now. The forge writes the base into the
    /// head, so anything else would land the chat's code in a branch it does not own (#7494,
    /// #7526).
    ProtectedPullHead,
    /// A pull request or merge request opened from a branch this chat does not own (#7848): one
    /// the record names no owner for, or another chat, and that the chat does not hold in a branch
    /// folder of its own at the forge's tip. Or one that asks the forge to delete its source
    /// branch once merged (GitLab's `remove_source_branch`) on a branch the chat did not push
    /// itself. A merge that deleted such a branch would drop its owner's record, so the chat
    /// could take the name over (ADR 0125, amended 2026-11-27, §5: ownership moves only by
    /// hand-over or the person's press).
    UnownedPullHead,
    /// A GraphQL mutation that is not on the list.
    GraphqlUnknownMutation,
    /// A GraphQL document that reaches a repo, or an object, that is not the chat's.
    GraphqlOtherRepo,
    /// A GraphQL read of a field or a type that is not on the tables of what a chat may read
    /// ([`super::schema`]), and that is not known to reach another repo (#8569): a field the list
    /// was not told of, a repo's administration, or no field of that type at all.
    GraphqlFieldNotCarried,
    /// [`Self::GraphqlOtherRepo`] for a `createPullRequest` or `updatePullRequestBranch` mutation
    /// (`gh pr create`, `gh pr update-branch`), the two that have a REST route to be told of.
    GraphqlPullRequestOtherRepo,
    /// A credential in the query string, which the forge would read as the chat's own login.
    CredentialInQuery,
    /// A multipart body, which a chat may send only as one file to a route that takes an upload.
    Multipart,
    /// A credential as a key of a request body (`private_token`, `access_token`, `token`…).
    CredentialInBody,
    /// A push makes a branch of a repo whose refs the proxy was not told: whether the branch exists
    /// is not known, so it is not made.
    NoAdvertisement,
    /// A sign-in at the forge: the device flow and OAuth endpoints.
    OAuthFlow,
    /// Git LFS, whose answers carry credentials for another host.
    Lfs,
    /// A route that is not on the list of what a chat may write, or a request of a kind the proxy
    /// does not carry. The word is the audit's: the chat is told the request's route pattern and
    /// repo, and that no setting can allow it ([`super::ForgeProxy::refused_said`], #7779).
    NotOnList,
    /// The request was allowed, and the person's credential could not be had.
    NoCredential,
    /// The request was allowed, and the person's credential is renewing, or its renewal could
    /// not be made just now; or the forge refused it, and the one renewal made then did not give
    /// one it takes (#8025). Nothing was sent; the chat is told when to try again.
    CredentialRenewing,
    /// An administrator's policy pins this forge as never allowed (ADR 0128 D3g): refused for
    /// the chat entirely, whatever its repos and whoever is signed in.
    Pinned,
    /// A search of the chat's own repo whose query the route does not read as scoped to it, and
    /// why (#9393, #7689).
    SearchNotCarried(SearchRef),
    /// A workflow dispatch (`POST actions/workflows/{id}/dispatches`) whose `ref` is not a branch
    /// this chat owns, and why (#8381).
    WorkflowDispatch(DispatchRef),
    /// A GitLab job's or pipeline's retry (`POST jobs/{id}/retry`, `POST pipelines/{id}/retry`)
    /// whose ref is not a branch this chat owns, and why (G9b-D, part of #7795).
    CiRetry(RetryRef),
}

/// **Why a search of the chat's own repo was refused** (#9393, #7689).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SearchRef {
    /// `OR`, `AND` or `NOT`, which can widen a search past the repo it names.
    Operator,
    /// A quoted value holding `repo:`, `org:` or another qualifier that says which repos.
    QuotedScope,
    /// A quoted value holding a `:` anywhere but a label's or a milestone's ASCII value.
    QuotedColon,
}

/// **Why a GitLab retry was refused** (G9b-D, the person's ruling of 2026-12-10 on #7795): the
/// route carries a job's or a pipeline's retry only where GitLab says it ran on a branch of the
/// chat's own project that the chat owns, decided as a workflow dispatch decides its branch.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RetryRef {
    /// GitLab did not say which ref the job or pipeline ran on: no such job or pipeline in this
    /// project (one of another project's), or the forge could not be asked.
    Unread,
    /// It ran on a tag, a merge request's ref or anything else that is not a branch.
    NotABranch,
    /// It ran on the repo's default branch.
    DefaultBranch,
    /// It ran on a protected branch.
    Protected,
    /// It ran on a branch this chat does not own at the forge's tip now.
    NotOwned,
    /// It ran on a branch this chat owns, at a commit that is not the one the chat owns there
    /// now (an earlier one), or GitLab did not say which commit it ran on.
    NotTheOwnedCommit,
}

impl RetryRef {
    /// What the chat is told: why, and what would be carried.
    #[must_use]
    pub fn advice(self) -> &'static str {
        match self {
            Self::Unread => {
                "a chat retries a job or a pipeline only where GitLab says which branch of this project it ran on; this one GitLab did not place in this project, or could not be asked about (try again)"
            }
            Self::NotABranch => {
                "a chat retries a job or a pipeline only when it ran on a branch, never on a tag or a merge request's ref; push a branch and let its pipeline run"
            }
            Self::DefaultBranch => {
                "a chat never retries a job or a pipeline of the default branch: that is the person's to run, from the forge or the window"
            }
            Self::Protected => {
                "a chat never retries a job or a pipeline of a protected branch: that is the person's to run"
            }
            Self::NotOwned => {
                "a chat retries a job or a pipeline only on a branch this chat owns: one it pushed, at the tip it pushed (push first; if the branch moved since, push again), or one the person pushed for it, held in this chat's own branch folder at that very commit. Another chat's branch, or nobody's, is the person's to run"
            }
            Self::NotTheOwnedCommit => {
                "a chat retries a job or a pipeline only at the commit it owns on its branch: one that ran on an earlier commit of the branch, or on a commit GitLab did not name, is the person's to run. Push the branch and retry the pipeline its tip ran"
            }
        }
    }
}

/// **A GitLab job or pipeline a retry names** (G9b-D): what [`ObjectRepo::ci_ref`] is asked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CiObject {
    Job(u64),
    Pipeline(u64),
}

/// **The ref a GitLab job or pipeline ran on**, as GitLab says it ([`ObjectRepo::ci_ref`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CiRef {
    /// The ref's name as GitLab gives it: a branch's name, a tag's, or `refs/merge-requests/…`.
    pub name: String,
    /// Whether GitLab says the ref is a tag.
    pub tag: bool,
    /// The commit GitLab says it ran on (a pipeline's `sha`, a job's `commit.id`), or `None`
    /// where the answer names no whole commit id. A retry is carried only where this is the tip
    /// the chat owns ([`RetryRef::NotTheOwnedCommit`]).
    pub sha: Option<String>,
}

/// **Why a workflow dispatch was refused** (#8381): the route carries GitHub's
/// `workflow_dispatch` only on a branch of the chat's own repo that the chat owns, decided as
/// update-branch decides its head.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DispatchRef {
    /// The body names no `ref`, or one that is empty or not a string.
    Missing,
    /// A tag, a commit SHA, or a ref that is not a branch (`refs/tags/…`, `refs/pull/…`).
    NotABranch,
    /// The repo's default branch.
    DefaultBranch,
    /// A protected branch.
    Protected,
    /// A branch of another repo, a fork's (`owner:branch`).
    Fork,
    /// A branch this chat has no tip of its own on at the forge's tip now, and does not hold in a
    /// branch folder of its own at that tip: another chat's, nobody's, one that moved since, or
    /// one the forge could not say the tip of.
    NotOwned,
    /// GitLab: a pipeline trigger is not carried. Whether it should be is a separate question.
    GitLab,
    /// The workflow is named by its numeric id, which purlis cannot match to the project's list
    /// without asking the forge which file it is.
    ById,
    /// The workflow is not on the project's list of workflows a chat may start in this repo
    /// (`[workflow_dispatch]`, as this person accepted it).
    NotListed,
}

/// What a chat refused [`Refusal::RefWrite`] is told to do instead (#9035).
const REF_WRITE_ADVICE: &str = "a ref moves by a push, not through the API: push the branch with `purlis worktree push`, or with `git push` through this chat's forge route, which checks it as the push it is. A tag or a release is the person's to make";
/// What a chat refused [`Refusal::RefDelete`] is told to do instead (#9043).
pub(super) const REF_DELETE_ADVICE: &str = "a chat does not delete a branch or a tag: leave it, and ask the person to delete it on the forge (a branch of a merged pull request can go with it when the person merges it with its branch deleted)";
/// What a chat refused [`Refusal::RefTag`] is told to do instead (#9043).
pub(super) const REF_TAG_ADVICE: &str = "a tag or a release is the person's to make on the forge: ask the person to make it, naming the commit it is for";
/// What a chat refused [`Refusal::CommitWrite`] is told to do instead (#9043).
pub(super) const COMMIT_WRITE_ADVICE: &str = "a commit reaches a branch by a push, not through the API: commit in this chat's branch folder with `purlis worktree commit`, then push it with `purlis worktree push`, or with `git push` through this chat's forge route";

/// What a chat refused [`Refusal::ForgeProtected`] is told to do instead (#9296).
const FORGE_PROTECTED_ADVICE: &str = "the forge's own rules protect this branch (a ruleset, branch protection or a protected branch rule covers its name), so a chat does not make or move it: push your commits to a branch with another name, or ask the person to push this one";
/// What a chat refused [`Refusal::ForgeRulesUnread`] on GitHub is told to do instead (#9296).
const GITHUB_RULES_UNREAD_ADVICE: &str = "purlis could not read whether GitHub protects this branch (the read failed, or GitHub's answer could not be read whole), so the push was not sent: try again in a minute. If it keeps failing, ask the person to push it";
/// What a chat refused [`Refusal::ForgeRulesUnread`] on GitLab is told to do instead (#9296).
const GITLAB_RULES_UNREAD_ADVICE: &str = "purlis could not read whether GitLab protects this branch, so the push was not sent: try again in a minute. If it keeps failing for a new branch, either the person's sign-in is below Maintainer (GitLab shows its protected branches only to a Maintainer), or the project is in a group whose protected branch rules the sign-in may not read. Either way a rule may let a lower role push a name it covers, so a chat makes no new branch there. Ask the person to make the branch and let this chat push it, or, for a sign-in below Maintainer, to sign in as a Maintainer; otherwise ask them to push it";

/// What a chat refused [`Refusal::HeadQueued`] is told (R-053).
const HEAD_QUEUED_ADVICE: &str = "this branch is at the head of a request in a merge queue, so nothing was sent. Leave the queue first, then push again in a minute.";
/// What a chat refused [`Refusal::HeadQueueUnread`] is told (R-053).
const HEAD_QUEUE_UNREAD_ADVICE: &str = "this branch was last seen in a merge queue, and the forge doesn't say if it still is, so nothing was sent. The person can let it go in the window.";
/// What a chat refused [`Refusal::HeadPressed`] is told.
const HEAD_PRESSED_ADVICE: &str = "the person pressed Merge for this branch's request and the forge has not answered yet, so nothing was sent. Read the request in a minute, and push again if it is still open.";
/// What a chat refused [`Refusal::HeadBeingGiven`] is told.
const HEAD_BEING_GIVEN_ADVICE: &str = "this branch is being given to another chat now, so nothing was sent. Push again in a minute if it is still this chat's.";
/// What a chat refused [`Refusal::QueueListUnread`] is told where the file has no name to give.
const QUEUE_LIST_UNREAD_ADVICE: &str = "purlis can't read its list of requests in a merge queue, so nothing was sent. Only the person can repair it; tell them so.";
/// What a chat refused [`Refusal::RetargetWhileListUnread`] is told where the file has no name to
/// give.
const RETARGET_LIST_UNREAD_ADVICE: &str = "purlis can't read its list of requests in a merge queue, and this request may be in it, so its base was not changed. Only the person can repair it; tell them so.";

impl Refusal {
    /// What a chat should do instead, for the refusals that have a way round.
    #[must_use]
    pub fn advice(self) -> Option<&'static str> {
        match self {
            Self::QuickAction => Some(
                "of GitLab's quick actions only /label and /unlabel with labels by name (~bug, ~\"needs review\"), /assign_reviewer or /reviewer with @usernames, and /estimate with a duration (1d 4h) are carried, one action to a line: leave every other one out of the text, set a milestone through the API's milestone_id, and set other labels through the API's labels field",
            ),
            Self::LabelById => Some(
                "labels are carried by name, never by id, and `gh`'s --label sends ids: create with `gh api repos/OWNER/REPO/issues -f title=... -f body=... -f 'labels[]=NAME'`, or add to an issue or pull request there is with `gh api -X POST repos/OWNER/REPO/issues/N/labels -f 'labels[]=NAME'` (on GitLab, `glab api -X PUT projects/ID/issues/N -f add_labels=NAME`)",
            ),
            Self::RetargetWhileAsked => Some(
                "a merge ask waits on this request in the window, so a chat does not change its base while it waits: ask the person to withdraw the ask (Don't merge) first, or retarget once it is settled and ask for the merge again",
            ),
            Self::RetargetWhileQueued => Some(
                "this request is in the forge's merge queue, so a chat does not change its base while it waits there: wait for it to land or leave the queue, then retarget it if it is still open",
            ),
            Self::RetargetWhileQueueUnread => Some(
                "purlis last saw this request in the forge's merge queue and cannot read from the forge whether it is there still, so a chat does not change its base: wait for the forge to answer, or ask the person to press Stop waiting on the notice in the window that names this request, once they have looked at it on the forge",
            ),
            Self::RetargetWhileQueueBeingRead => Some(
                "purlis is still checking with the forge whether this request is queued, so a chat does not change its base: try again shortly",
            ),
            Self::RetargetWhileListUnread => Some(RETARGET_LIST_UNREAD_ADVICE),
            Self::HeadQueued => Some(HEAD_QUEUED_ADVICE),
            Self::HeadQueueUnread => Some(HEAD_QUEUE_UNREAD_ADVICE),
            Self::HeadPressed => Some(HEAD_PRESSED_ADVICE),
            Self::HeadBeingGiven => Some(HEAD_BEING_GIVEN_ADVICE),
            Self::QueueListUnread => Some(QUEUE_LIST_UNREAD_ADVICE),
            Self::MilestoneNotCarried => Some(
                "a milestone is carried only when it is one of the same repo's: name it by its title as `gh api repos/OWNER/REPO/milestones` lists it, or set it by its number through REST, `gh api -X PATCH repos/OWNER/REPO/issues/N -F milestone=NUMBER` (a pull request's milestone is set on its number the same way)",
            ),
            Self::GraphqlEditNotCarried => Some(
                "a pull request edit is carried with what the REST edit takes: title, body, base, state (OPEN or CLOSED), maintainerCanModify, and a milestone of the same repo, through `gh pr edit --title/--body/--body-file/--base` or `gh api -X PATCH repos/OWNER/REPO/pulls/N -f title=... -f body=... -f base=...`; add labels by name with `gh api -X POST repos/OWNER/REPO/issues/N/labels -f 'labels[]=NAME'`; request reviewers with `gh api -X POST repos/OWNER/REPO/pulls/N/requested_reviewers -f 'reviewers[]=LOGIN'` (or `team_reviewers[]=SLUG`); assignees and projects are not set from a chat, so ask the person; on GitLab, reviewers are only added, with `mergeRequestSetReviewers` and `operationMode: APPEND`, by username",
            ),
            // A chat put back after a restart keeps the credential of a route that went with the
            // old app (ADR 0128 D3a); the app's own git has one for it (#7694, #7878).
            Self::UnknownChat | Self::WrongSentinel | Self::Locked => Some(
                "this chat's forge route no longer takes its credential (purlis restarted, or the chat ended or was locked out); push with `purlis worktree push`, or start a new chat",
            ),
            Self::GraphqlFieldNotCarried => Some(
                "a field or type this GraphQL document asks for is not on purlis's list of what a chat may read (or is not a field of that type); ask for the fields `gh` itself reads, or read the same through REST (`gh api repos/OWNER/REPO/...`)",
            ),
            Self::GraphqlPullRequestOtherRepo => Some(
                "if the repo is this chat's own, the REST route for the same act is answered: `gh api repos/OWNER/REPO/pulls -X POST -f title=... -f head=BRANCH -f base=main` for gh pr create, `gh api -X PUT repos/OWNER/REPO/pulls/N/update-branch` for gh pr update-branch",
            ),
            Self::ProtectedPullHead => Some(
                "open the pull request from your feature branch into the default branch, never the other way round, and run update-branch or a rebase only on a pull request whose head is one of this chat's own branches in this repo, at the tip this chat pushed (push it first; an update-branch or rebase moves the head, so push again from the new tip). A branch the person pushed for this chat, from a branch folder this chat cut and holds at that very commit, takes only the merge form: `gh api -X PUT repos/OWNER/REPO/pulls/N/update-branch`, never a rebase",
            ),
            Self::AnothersBranchName => Some(
                "push your commits to a branch with another name; or ask the person to make this one on the forge, then push to it from this chat, which raises the ask Let this chat push it in the window: its Allow is the person's press, not this chat's",
            ),
            Self::UnownedPullHead => Some(
                "open a pull request only from a branch this chat pushed itself, or one the person let it push (push to the branch from this chat: the refusal raises the ask Let this chat push it in the window), and open it again once it is this chat's. For a branch a repo workflow pushed, or another chat's, a push of the commit it already holds moves nothing and raises no ask: cut a fresh branch folder off the default branch (`purlis worktree add <repo> <piece>`), bring the change in, commit, push it with `purlis worktree push`, and open the pull request from that branch. Ask the person to open a pull request from another chat's branch as it stands. Deleting the source branch on merge is asked only on a branch this chat pushed itself",
            ),
            Self::ForgeProtected => Some(FORGE_PROTECTED_ADVICE),
            Self::ForgeRulesUnread(Kind::GitHub) => Some(GITHUB_RULES_UNREAD_ADVICE),
            Self::ForgeRulesUnread(Kind::GitLab) => Some(GITLAB_RULES_UNREAD_ADVICE),
            Self::RefWrite => Some(REF_WRITE_ADVICE),
            Self::RefDelete => Some(REF_DELETE_ADVICE),
            Self::RefTag => Some(REF_TAG_ADVICE),
            Self::CommitWrite => Some(COMMIT_WRITE_ADVICE),
            // The source says no more than that it has none, so this covers a sign-in that is
            // missing or ended, one that may not serve this repo, and a forge it could not reach
            // to renew one (#8662). `gitsay` has git's shorter line.
            Self::NoCredential => Some(
                "purlis has no sign-in it can use for this repo just now, so nothing was sent: ask the person to check Settings › You › Accounts (sign in, or sign in again); if the account is fine, the forge may not have been reachable, so try once more later, and do not poll",
            ),
            Self::CredentialRenewing => Some(
                "purlis's sign-in to this forge is renewing, so nothing was sent; try again in a minute",
            ),
            Self::SearchNotCarried(why) => Some(why.advice()),
            Self::WorkflowDispatch(why) => Some(why.advice()),
            Self::CiRetry(why) => Some(why.advice()),
            _ => None,
        }
    }
}

impl SearchRef {
    /// What the chat is told: why, and what would be carried.
    #[must_use]
    pub fn advice(self) -> &'static str {
        match self {
            Self::Operator => {
                "a search with OR, AND or NOT can reach past the repo it names, so it is not carried: run one search for each term, with `gh issue list --search TERM` (or `gh pr list`), or `gh api -X GET search/issues -f q='repo:OWNER/REPO TERM'`"
            }
            Self::QuotedColon => {
                "a quoted value with a colon is searched only under label: or milestone:, and in ASCII: leave the value or its colon out of the search"
            }
            Self::QuotedScope => {
                "a quoted value that holds repo:, org:, user:, owner:, team: or enterprise: is not carried, because the forge may read it as that qualifier: search without that word and its colon"
            }
        }
    }
}

impl DispatchRef {
    /// What the chat is told: why, and what would be carried.
    #[must_use]
    pub fn advice(self) -> &'static str {
        match self {
            Self::Missing => {
                "a workflow dispatch's body names its `ref`, one branch of this chat's own: `gh workflow run WORKFLOW --ref BRANCH`, or `gh api -X POST repos/OWNER/REPO/actions/workflows/WORKFLOW/dispatches -f ref=BRANCH`"
            }
            Self::NotABranch => {
                "a workflow is dispatched only on a branch, named as it is or as refs/heads/BRANCH, never on a tag or a commit SHA"
            }
            Self::DefaultBranch => {
                "a chat never dispatches a workflow on the default branch: that is the person's to run, from the forge or the window. Dispatch it on a branch this chat pushed"
            }
            Self::Protected => {
                "a chat never dispatches a workflow on a protected branch: that is the person's to run. Dispatch it on a branch this chat pushed"
            }
            Self::Fork => {
                "a chat dispatches a workflow only on a branch of this repo itself, never a fork's"
            }
            Self::NotOwned => {
                "a chat dispatches a workflow only on a branch this chat owns: one it pushed, at the tip it pushed (push first; if the branch moved since, push again), or one the person pushed for it, held in this chat's own branch folder at that very commit. Another chat's branch, or nobody's, is the person's to run"
            }
            Self::ById => {
                "a chat names the workflow it dispatches by its file name, never its numeric id: `gh workflow run stories.yml --ref BRANCH`, or `gh api -X POST repos/OWNER/REPO/actions/workflows/stories.yml/dispatches -f ref=BRANCH`"
            }
            Self::NotListed => {
                "this workflow is not on the project's list of workflows a chat may start; the person adds it in settings"
            }
            Self::GitLab => {
                "purlis carries GitHub's workflow dispatch only. GitLab's pipeline trigger is not carried from a chat; whether it should be is a separate question for the person"
            }
        }
    }
}

/// What a request was, for the audit: a class, never a path.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Class {
    /// The ref advertisement of a fetch or a push.
    GitRefs,
    GitFetch,
    GitPush,
    ApiRead,
    /// An archive or a release download of a repo.
    PublicRead,
    PullRequestWrite,
    /// A merge `guards.merge` = `log` or `off` let through: a pull request or merge request merge,
    /// or GitLab's cancel of merge-when-pipeline-succeeds.
    MergeWrite,
    CommentWrite,
    IssueWrite,
    LabelWrite,
    /// A rerun of a workflow run of the chat's repo (#7358), or a retry of a GitLab pipeline or
    /// job that ran on a branch the chat owns (G9b-D).
    CiWrite,
    /// A run of an existing workflow on a branch the chat owns (`workflow_dispatch`, #8381): the
    /// forge operation `ci.dispatch`.
    WorkflowDispatch,
    GraphqlQuery,
    /// The batch call of Git LFS, asking for download addresses only.
    LfsBatch,
    /// A file uploaded for a comment or a description (GitLab's `uploads`).
    UploadWrite,
    /// The mutation's name, which is on the list.
    GraphqlMutation(String),
}

impl Class {
    /// Whether a request of this class writes: what the forge-write log lists (#741).
    pub fn writes(&self) -> bool {
        match self {
            Class::GitRefs
            | Class::GitFetch
            | Class::ApiRead
            | Class::PublicRead
            | Class::GraphqlQuery
            | Class::LfsBatch => false,
            Class::GitPush
            | Class::PullRequestWrite
            | Class::MergeWrite
            | Class::CommentWrite
            | Class::IssueWrite
            | Class::LabelWrite
            | Class::CiWrite
            | Class::WorkflowDispatch
            | Class::UploadWrite
            | Class::GraphqlMutation(_) => true,
        }
    }
}

/// Which of a repo's doors a request came through: it decides the form of the credential, and
/// whether there is one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Surface {
    Git,
    Api,
    /// A public read of a repo that is not the chat's: no credential is added.
    Anonymous,
}

/// A request that may be answered.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allowed {
    pub kind: Kind,
    /// The host the credential is looked up by.
    pub host: String,
    /// The port the request goes to; with `host`, the address the credential is looked up by.
    pub port: u16,
    /// The forge-read numeric id of the repo (`None` for a request outside a repo).
    pub repo_id: Option<u64>,
    /// The allowed repo the request is for: `owner/repo`. Empty for the few reads outside a repo
    /// and for a public repo that is not the chat's.
    pub repo: String,
    pub class: Class,
    /// Where to send it: `https://host[:port]/path?query`, built by the proxy.
    pub upstream: String,
    /// What to send as the body in place of the chat's: the body as it was read.
    pub canonical_body: Option<Vec<u8>>,
    /// The `Content-Type` that body is sent with, said once.
    pub canonical_media: Option<String>,
    /// Branches this push makes or moves, with the tip it leaves them at. They are recorded, and
    /// the tip moves, only when
    /// [`ForgeProxy::confirm_push`](super::ForgeProxy::confirm_push) is told the forge took the push.
    pub(crate) created: Vec<CreatedBranch>,
    /// The branches of this push whose update must be a fast-forward of the forge's tip: the
    /// chat owns them by the person's Allow ([`OwnedTip::fast_forward_only`]). The proxy sees
    /// old and new ids, never history, so the push's own objects are read for it before it is
    /// sent ([`super::listener::PushUpdate::fast_forward_only`]; #7841).
    pub(crate) fast_forward_only: Vec<String>,
    /// The heads this request moves, each kept out of a merge queue until the forge has answered it
    /// (#11212): for as long as the request lives.
    pub(crate) on_its_way: Vec<OnItsWay>,
    pub(crate) surface: Surface,
    /// Every repo a GraphQL document named (empty for any other request): the credential is asked
    /// for each, and the request is served only if one account serves them all.
    pub touched: Vec<TouchedRepo>,
}

/// A repo a GraphQL document named: what a credential is asked for it by.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TouchedRepo {
    /// The forge-read numeric id.
    pub repo_id: Option<u64>,
    /// `owner/repo`.
    pub repo: String,
}

impl Allowed {
    /// Whether the person's credential is put in.
    pub fn credentialed(&self) -> bool {
        self.surface != Surface::Anonymous
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
#[allow(
    clippy::large_enum_variant,
    reason = "one decision is made per request and read at once: boxing the allowed request would only add a heap allocation to every allowed one"
)]
pub enum Decision {
    Allow(Allowed),
    Refuse(Refusal),
}

/// What of the body the policy needs to see.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BodyNeed {
    /// None: the request line decides.
    Nothing,
    /// The pkt-lines of a push's commands and its push options, to the second flush packet (the
    /// pack follows it and is not read).
    PushCommands,
    /// A GraphQL request's JSON, or a REST write's body, whole, up to 1 MiB.
    Json,
}

/// **The forge did not answer** a read [`ObjectRepo`] made of it: a time-out, an outage, a
/// refused sign-in. Not "no such object": what was asked may be there, so asking again may name
/// it (#8685).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Unanswered;

/// Which allowed repo, if any, a GraphQL object id belongs to. The forge alone knows; the proxy
/// asks. Until a resolver is wired in ([`NoObjects`]), a mutation on an object (not a new one,
/// which names its repo) is refused.
///
/// **Every method names the forge by `host` and `port`**, as a recorded repo does
/// (`AllowedRepo::serves`): two forges on one hostname at different ports are two forges, and an
/// answer from one never stands for the other.
pub trait ObjectRepo: Send + Sync {
    /// The node `node_id` is, on `host:port`: the repo it is in and its type, from one read of the
    /// forge. `None` where the forge places it in no repo or could not be asked.
    fn repo_of(&self, kind: Kind, host: &str, port: u16, node_id: &str) -> Option<Node>;

    /// The normalised `owner/repo` path and the number of the pull request `node_id` is, on
    /// `host:port`: what a held merge names (#7543). `Ok(None)` where the id is not a pull request,
    /// and [`Unanswered`] where the forge did not answer (#8685); either way the merge is not
    /// asked about, and the chat is told which.
    fn pull_of(
        &self,
        _kind: Kind,
        _host: &str,
        _port: u16,
        _node_id: &str,
    ) -> Result<Option<(String, u64)>, Unanswered> {
        Ok(None)
    }

    /// The head of the pull request `pull` names, on `host:port`, or `None` when the forge cannot
    /// say.
    /// **`None` refuses**: update-branch writes to the head, so a head that is not known is not
    /// written to (#7494). A resolver that does not implement it refuses every update-branch.
    fn pull_head(
        &self,
        _kind: Kind,
        _host: &str,
        _port: u16,
        _pull: PullRef<'_>,
    ) -> Option<PullHead> {
        None
    }

    /// The tip of `branch` in the repo `repo` (lower-case `owner/repo`) on `host:port`, as the
    /// forge says it now, or `None` when it cannot say. **`None` refuses**: a workflow dispatch
    /// runs at the branch's tip, so a tip that is not known is not run (#8381). A resolver that does not
    /// implement it refuses every dispatch.
    fn branch_tip(
        &self,
        _kind: Kind,
        _host: &str,
        _port: u16,
        _repo: &str,
        _branch: &str,
    ) -> Option<String> {
        None
    }

    /// The ref the GitLab job or pipeline `object` of the project `repo` (lower-case path) on
    /// `host:port` ran on, as GitLab says it now, or `None` when GitLab places no such object in
    /// that project or cannot be asked. **`None` refuses**: a retry runs on the object's ref, so a
    /// ref that is not known is not retried (G9b-D). A resolver that does not implement it refuses
    /// every retry.
    fn ci_ref(
        &self,
        _kind: Kind,
        _host: &str,
        _port: u16,
        _repo: &str,
        _object: CiObject,
    ) -> Option<CiRef> {
        None
    }

    /// Whether the GitLab project `repo` on `host:port` has a merge train, as GitLab says it now, or
    /// `None` when GitLab does not say or cannot be asked. **`None` holds**: a merge by a chat above
    /// the one that pushed the head would go past a train that may be there (#10669). A resolver
    /// that does not implement it holds every such merge.
    fn has_merge_train(&self, _kind: Kind, _host: &str, _port: u16, _repo: &str) -> Option<bool> {
        None
    }

    /// Whether a request is open from `branch` of the repo `repo` (lower-case path) on `host:port`
    /// into that same repo, as the forge says it now, or `None` when it does not say. Asked only
    /// while purlis's list of queued requests does not read (#10670), and then **`None` refuses**
    /// the push. A resolver that does not implement it refuses every such push.
    fn has_open_request(
        &self,
        _kind: Kind,
        _host: &str,
        _port: u16,
        _repo: &str,
        _branch: &str,
    ) -> Option<bool> {
        None
    }
}

/// **A node the forge placed** ([`ObjectRepo::repo_of`]): the repo it is in and its type. The
/// type is what the proxy checks against the argument that names the node, so a `pullRequestId`
/// given an issue of the chat's own repo is refused (#9100).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Node {
    /// The normalised `owner/repo` path of the repo the node is in.
    pub repo: String,
    /// The node's type as the forge names it (`__typename`): `PullRequest`, `Issue`,
    /// `Milestone`…
    pub typename: String,
}

impl Node {
    pub fn new(repo: impl Into<String>, typename: impl Into<String>) -> Self {
        Self {
            repo: repo.into(),
            typename: typename.into(),
        }
    }
}

/// A pull request's head as the forge says it: the repo it is in (lower-case `owner/repo`, which
/// is not the base's when the pull request is from a fork) and the branch's short name, with the
/// request it is the head of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PullHead {
    pub repo: String,
    pub branch: String,
    /// The head's tip as the forge says it now (`headRefOid`, GitLab's `diff_head_sha`): what the
    /// ownership record must equal for the update to be let through (#7526).
    pub oid: String,
    /// Whether the forge deletes the head once the pull request is merged, as it says now:
    /// GitHub's repository setting `deleteBranchOnMerge`, GitLab's merge request's own
    /// `forceRemoveSourceBranch` or `shouldRemoveSourceBranch` (#7848). `None` where the forge
    /// did not say, which a merge reads as a delete.
    pub deletes_on_merge: Option<bool>,
    /// The request's number, and the short name of the branch it merges into (`baseRefName`,
    /// GitLab's `targetBranch`). `None` where the forge did not say, which holds a merge, and for
    /// a branch no request is open from yet.
    pub number: Option<u64>,
    pub base_ref: Option<String>,
}

/// How a pull request is named when its head is asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PullRef<'a> {
    /// A GraphQL node id.
    Node(&'a str),
    /// A number in the repo `repo` (lower-case `owner/repo`), as REST names it.
    Number { repo: &'a str, number: u64 },
}

/// How a write to a pull request's head brings its base in (#8356): GitHub's REST update-branch
/// and GraphQL `updatePullRequestBranch` with no `updateMethod` or `MERGE` merge it, and keep
/// every commit of the head; GraphQL's `REBASE` and GitLab's rebase rewrite them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum HeadWrite {
    Merge,
    Rebase,
    /// CI run on the head, which moves nothing (#8381): owned as [`Self::Merge`] is, and carried
    /// while the head is queued.
    Run,
    /// A pull request opened from the head (#7848): the record names this chat its owner, by its
    /// own push or the person's Allow, at any tip, or the chat holds it in a branch folder of
    /// its own at the forge's tip (#8356).
    Open,
    /// A pull request opened, or a merge request edited, so that its merge deletes the head
    /// (#7848): the record names this chat its owner by its own push, never by the person's
    /// Allow, whose fast-forward-only marker a delete would drop, nor by the push of a chat below
    /// it, ended or not, whose branch it is (#10670).
    OpenToDelete,
}

/// Whether the chat may write to a pull request's head in the form given: the question
/// update-branch and a rebase are asked ([`ChatPolicy::owns_head_noting`]).
pub(super) type OwnsHead<'a> = &'a dyn Fn(&AllowedRepo, &PullHead, HeadWrite) -> bool;

/// **What a carried merge merges**: the head, read for whose it is and whether it may go (#7848).
pub(super) enum MergedHead<'a> {
    /// It merges and enqueues nothing: auto-merge or the queue undone, a cancel.
    Nothing,
    /// It merges, and which pull request, or its head, could not be read: read as a delete.
    Unread,
    /// It merges the pull request whose head the forge says is `head`, in `repo`, and
    /// `asks_delete` where the merge itself asks the forge to delete the head, and `jumps` the
    /// key by which it asks to go ahead of the merges that wait, where it does. `pin` is the head the
    /// merge names, where it names one.
    Head {
        repo: &'a AllowedRepo,
        head: PullHead,
        asks_delete: bool,
        jumps: Option<&'static str>,
        pin: Option<String>,
    },
}

/// Whether a chat may dispatch the workflow file named in a repo, asked at the dispatch (#8381).
pub(super) type Dispatches<'a> = &'a dyn Fn(&AllowedRepo, &str) -> bool;

/// The resolver that knows nothing, so every mutation on an object is refused.
#[derive(Debug, Default, Clone, Copy)]
pub struct NoObjects;

impl ObjectRepo for NoObjects {
    fn repo_of(&self, _: Kind, _: &str, _: u16, _: &str) -> Option<Node> {
        None
    }
}

/// Hosts that serve a repo's downloads from a signed address, which a chat may tunnel to and which
/// are never terminated.
const DOWNLOAD_HOSTS: &[&str] = &[
    "codeload.github.com",
    "release-assets.githubusercontent.com",
    "objects.githubusercontent.com",
];

/// Whether `host` only serves a repo's downloads from a signed address: tunnelled to, never
/// terminated, and the one place the proxy follows a redirect to, once and with no credential.
pub fn is_download_host(host: &str) -> bool {
    DOWNLOAD_HOSTS.contains(&host)
}

/// Whether `host` is where GitHub Actions keeps a run's logs and artifacts (#7358): `*.actions.githubusercontent.com`
/// (one label under it, as `pipelines.` and `results-receiver.`, but never `token.` or `vstoken.`) and Actions results storage,
/// `productionresultssa<digits>.blob.core.windows.net`. **Never a bare `*.blob.core.windows.net`**,
/// which is anyone's storage account. The address is pre-signed, so it is followed once, by a GET
/// and with no credential, and only for the chat on its unix socket: it is never tunnelled to, so
/// it is on no [`DOWNLOAD_HOSTS`] list and the chat's own egress still refuses it.
pub fn is_ci_storage_host(host: &str) -> bool {
    let label = |l: &str| {
        !l.is_empty()
            && l.bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
            && !l.starts_with('-')
    };
    if let Some(sub) = host.strip_suffix(".actions.githubusercontent.com") {
        // `token.` and `vstoken.` mint Actions tokens: never a place a log is kept.
        return label(sub) && !matches!(sub, "token" | "vstoken");
    }
    host.strip_suffix(".blob.core.windows.net")
        .and_then(|account| account.strip_prefix("productionresultssa"))
        .is_some_and(|n| (1..=5).contains(&n.len()) && n.bytes().all(|b| b.is_ascii_digit()))
}

/// Where gitlab.com keeps a job's artifacts and archived log: Google Cloud Storage, in the
/// one bucket GitLab names for it, `gitlab-gprd-artifacts`. **Never a bare `storage.googleapis.com`**,
/// which is anyone's bucket. `path` is the address's path as the URL parser left it, so a `..` in it
/// is already resolved. Only gitlab.com's own redirect is followed ([`GITLAB_COM`]): a self-hosted
/// GitLab serves a job's log and artifacts itself, and its object storage (an operator's choice
/// of host) is not carried. As GitHub's, the address is pre-signed: followed once, by a GET, with
/// no credential.
pub fn is_gitlab_ci_storage(host: &str, path: &str) -> bool {
    host == "storage.googleapis.com"
        && path
            .strip_prefix("/gitlab-gprd-artifacts/")
            .is_some_and(|object| !object.is_empty())
}

/// The one GitLab host whose redirects to [`is_gitlab_ci_storage`] are followed.
pub const GITLAB_COM: &str = "gitlab.com";

/// **The CI storage host the project names for the GitLab instance on `host:port`** (G9b-I, the
/// person's ruling of 2026-12-10 on #7795): `[gitlab_ci_storage]` in its committed settings, read
/// as `[policy]` is ([`crate::enforcement::gitlab_ci_storage_in_force`]), asked at each redirect,
/// so a host the project drops is not followed again. `None` where none is named.
pub type CiStorageHosts = Arc<dyn Fn(&str, u16) -> Option<String> + Send + Sync>;

/// **Whether a GitLab instance's redirect to `host`, at `path`, is followed** (G9b-I): to
/// gitlab.com's own bucket ([`is_gitlab_ci_storage`]) from gitlab.com, or to the one host the
/// project `named` for this instance ([`CiStorageHosts`]), compared without case. Nothing is
/// guessed: a host no setting names, or one named for another instance, is not followed. The
/// listener asks this only of a credentialed read's redirect, followed once, by a GET, with no
/// credential, as the bucket's is.
#[must_use]
pub fn follows_gitlab_ci_storage(
    instance: &str,
    named: Option<&str>,
    host: &str,
    path: &str,
) -> bool {
    (instance.eq_ignore_ascii_case(GITLAB_COM) && is_gitlab_ci_storage(host, path))
        || named.is_some_and(|named| !named.is_empty() && named.eq_ignore_ascii_case(host))
}

/// The reads outside any repo that `gh`, `glab` and git need, and nothing else.
const NON_REPO_READS: &[(&[&str], Kind)] = &[
    // The API root, which `gh auth status` reads to check the token and its scopes: the same
    // fixed document for anyone, and the scopes header is the brokered token's own.
    (&[], Kind::GitHub),
    (&["user"], Kind::GitHub),
    (&["meta"], Kind::GitHub),
    (&["rate_limit"], Kind::GitHub),
    (&["api", "v4", "user"], Kind::GitLab),
    (&["api", "v4", "version"], Kind::GitLab),
];

/// What to do with a client's `CONNECT host:port` (git and `glab` through `HTTPS_PROXY`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ConnectVerdict {
    /// Terminate TLS here with a leaf of the chat's own CA for `host`, then decide each decrypted
    /// request with [`ChatPolicy::decide`]: the same policy as a request on a unix socket.
    Terminate {
        host: String,
    },
    /// A plain tunnel, with the server's own certificate and nothing read: a host that only
    /// serves downloads, for a chat that has a repo on github.com. Never terminated, so no leaf
    /// is ever made for it and the chat's CA is not asked to vouch for it.
    Tunnel {
        host: String,
    },
    Refuse(Refusal),
}

/// Where the name `github.localhost` leads for a chat: the recorded GitHub host's API address.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GithubAlias {
    /// The host its API answers on: `api.github.com`, or the GHES host.
    pub host: String,
    pub port: u16,
    /// A GHES host, whose API is at `/api/v3` and `/api/graphql`, where github.com's is at the
    /// root: `gh` speaks github.com's shape to `github.localhost`.
    pub enterprise: bool,
}

impl GithubAlias {
    /// The request-target a GitHub Enterprise Server serves for the one `gh` sent in
    /// github.com's shape (`/user` is `/api/v3/user`, `/graphql` is `/api/graphql`). On
    /// github.com it is the target as it is.
    #[must_use]
    pub fn target(&self, target: &str) -> String {
        if !self.enterprise {
            return target.to_string();
        }
        let (path, query) = match target.split_once('?') {
            Some((path, query)) => (path, Some(query)),
            None => (target, None),
        };
        let mapped = if path == "/graphql" {
            "/api/graphql".to_string()
        } else {
            format!("/api/v3{path}")
        };
        match query {
            Some(query) => format!("{mapped}?{query}"),
            None => mapped,
        }
    }
}

/// A chat's repos, the branches it created, and the rule that decides every request against them.
pub struct ChatPolicy {
    repos: Vec<AllowedRepo>,
    /// `(host, repo path, branch)`, the branch's case exact, and the tip this chat last put on it:
    /// the branches the chat may move, from that tip. Decides only where there is no `tips`.
    own_branches: Mutex<HashMap<(String, String, String), String>>,
    /// Where the tip the chat last put on a branch is read from at each update, when the app
    /// keeps it where every chat's pushes land. It decides over `own_branches`, so a push by
    /// another chat moves it under this one.
    tips: Option<TipSource>,
    /// Where the branches the app's record holds for this chat are read from when an
    /// advertisement is noted, so a branch recorded before this run, and gone from the forge
    /// since, has its record ended too.
    recorded: Option<RecordedBranches>,
    /// The branches each repo's last advertisement for a push named, as the listener told the
    /// proxy, keyed by `(host, repo path)`.
    advertised: Mutex<HashMap<(String, String), HashSet<String>>>,
    /// Where a pull request's head is asked whether this chat holds it in a branch folder of its
    /// own (#8356), when the record names no tip of the chat's on it.
    held: Option<HeldHeads>,
    /// Where a branch name a push makes is asked whether its record is another chat's (#7848).
    held_names: Option<HeldNames>,
    /// Where the workflows a chat may dispatch in a repo are read, at each dispatch (#8381).
    dispatchable: Option<DispatchableWorkflows>,
    /// Where a retarget asks whether a merge ask waits on its request (#9444).
    waiting: Option<WaitingMerges>,
    /// Where a write to a branch asks whether it starts from a queued request's head (#10670).
    queued: Option<Arc<dyn QueuedHeads>>,
    /// Where whether the forge's own rules protect a branch is read, before a branch is made or
    /// moved (#9296).
    forge_rules: Option<ForgeRules>,
    /// Where a merge, and nothing else, asks how the chat stands to its head (#10639) and what the
    /// vouches for it come to (#10660).
    standing: Option<MergeStanding>,
    pusher: Option<HeadPusher>,
}

/// **Who last pushed the head of a merge**, by the lasting id the app's record holds: asked of a
/// merge that is carried, to tell the person (#10662). Nothing is decided by it.
pub type HeadPusher = Arc<dyn Fn(&HeadToMerge<'_>) -> Option<String> + Send + Sync>;

/// `head` as the app's records are asked of it, where the forge's id of `repo` is known.
fn head_to_merge<'a>(repo: &'a AllowedRepo, head: &'a PullHead) -> Option<HeadToMerge<'a>> {
    Some(HeadToMerge {
        host: &repo.host,
        repo_id: repo.project_id?,
        branch: &head.branch,
        sha: &head.oid,
        request: head.number,
        base_ref: head.base_ref.as_deref(),
    })
}

/// **How the chat stands to the head of one merge** ([`Standing`], #10639), and what the vouches for
/// it come to ([`AtMerge`], #10660): asked once at every merge or enqueue, and never kept. **Asked
/// for a merge alone**: a push, an update-branch, a rebase and opening a pull request read
/// [`TipSource`], which knows of no running task, so a running task's branch stays its own to write
/// (#9745; ADR 0128, amended 2026-12-25).
pub type MergeStanding = Arc<dyn Fn(&HeadToMerge<'_>) -> AtMerge + Send + Sync>;

/// The tip the chat last put on a branch, `(host, forge repo id, branch)`: asked at **every update**
/// and never kept, so another chat's push, a branch made again, or a record that ended is seen at
/// once. `None` is not this chat's, or no tip that reads: the update is refused. A tip the chat
/// holds by the person's Allow moves only forward ([`OwnedTip::fast_forward_only`]).
pub type TipSource = Arc<dyn Fn(&str, u64, &str) -> Option<OwnedTip> + Send + Sync>;

/// The branches of a repo the chat's record holds, `(host, forge repo id)`: asked each time an
/// advertisement is noted, never kept.
pub type RecordedBranches = Arc<dyn Fn(&str, u64) -> Vec<String> + Send + Sync>;

/// **Whether this chat holds a pull request's head in a branch folder of its own** (#8356),
/// `(host, forge repo id, branch, the head's tip as the forge says it)`: asked at **every**
/// update-branch or rebase whose head the record names no tip of the chat's on, and never kept.
/// The app answers yes only where the branch is checked out in a branch folder this chat holds
/// by its claim, the folder's own `HEAD` is that very tip, and the app's record names no other
/// chat as the branch's owner: a branch the person pushed from their own terminal for the chat.
/// `None`, or no, refuses as before.
pub type HeldHeads = Arc<dyn Fn(&str, u64, &str, &str) -> bool + Send + Sync>;

/// **Whether a branch name is held from this chat, and why**, `(host, forge repo id, branch)`:
/// asked at **every** push that makes a branch, and never kept. The app holds it where the record
/// names an owner that is neither this chat nor its ended task, or the record or the project's id
/// does not read ([`crate::forge::createdbranches::name_hold`]). `None` is free to make.
pub type HeldNames = Arc<dyn Fn(&str, u64, &str) -> Option<NameHold> + Send + Sync>;

/// **The workflows a chat may dispatch in a repo** (#8381), `(host, lower-case repo path)`, by
/// file name (`stories.yml`): asked at **every** dispatch and never kept, so a workflow the
/// project drops from its list is refused on the very next one. An empty list, or no source at
/// all, dispatches nothing.
pub type DispatchableWorkflows = Arc<dyn Fn(&str, &str) -> Vec<String> + Send + Sync>;

/// **Whether the forge's own rules protect a branch** (#9296), `(host, lower-case repo path,
/// branch)`: asked before every push command that makes or moves a branch, and before every
/// write to a pull request's head, with the person's sign-in. `Ok(true)` refuses it
/// ([`Refusal::ForgeProtected`]), and so does `Err` ([`Refusal::ForgeRulesUnread`]): a read
/// that fails never lets a write through. The app answers it from a brief cache of the forge's
/// answers ([`crate::forge::backend::Requests::forge_protects_branch`]). No source at all is a
/// test's proxy, which reads only purlis's own list ([`AllowedRepo::protects`]).
pub type ForgeRules = Arc<dyn Fn(&str, &str, &str) -> Result<bool, String> + Send + Sync>;

/// **Whether a merge ask waits on a request** (#9444), `(host, port, repo path, number)`: asked at
/// **every** edit that moves a request to another base, and never kept, so an ask raised a moment
/// ago is seen at once. An answer refuses the edit, in the words for what waits
/// ([`MergeWaits::refusal`]). With no source, no merge is held for the chat's project, and the
/// edit is carried.
pub type WaitingMerges = Arc<dyn Fn(&str, u16, &str, u64) -> Option<MergeWaits> + Send + Sync>;

/// **The heads of the requests in a merge queue or train** (#10670), as the app lists them: asked
/// at **every** push that moves a branch and every update-branch or rebase, and never kept. With no
/// source, none is queued.
pub trait QueuedHeads: Send + Sync {
    /// What waits on commit `oid` of the repo `repo` on `host:port`, where it is the head of a
    /// queued request, or the list does not read.
    fn waits_on_head(&self, host: &str, port: u16, repo: &str, oid: &str) -> Option<HeadWaits>;

    /// **A write that moves the commit `oid` of that repo is on its way to the forge** (#11212), until
    /// what this answers is dropped: no request is listed as queued at that commit meanwhile. Said
    /// before [`Self::waits_on_head`] is asked, so of a push and an enqueue that race, whichever is
    /// second sees the first. **There is always an answer** (#11229): a write that could not be said
    /// to be on its way would go on beside an enqueue.
    fn on_its_way(&self, host: &str, port: u16, repo: &str, oid: &str) -> OnItsWay;

    /// The file the list is kept in, for the person to repair.
    fn list(&self) -> Option<std::path::PathBuf>;
}

/// **A write that moves a commit, on its way to the forge** ([`QueuedHeads::on_its_way`]): it has been
/// answered, or was not sent, once the last copy of this is dropped.
#[derive(Clone)]
pub struct OnItsWay(#[allow(dead_code, reason = "held only for its drop")] Arc<dyn Send + Sync>);

impl OnItsWay {
    /// One that lets go of `held` as it ends.
    pub fn holding(held: impl Send + Sync + 'static) -> Self {
        Self(Arc::new(held))
    }
}

impl std::fmt::Debug for OnItsWay {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("OnItsWay")
    }
}

/// Two decisions are the same whatever is on its way for each.
impl PartialEq for OnItsWay {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for OnItsWay {}

/// What [`ChatPolicy::owns_head_noting`] notes beside its answer.
#[derive(Default)]
struct Noted {
    /// Why the head is not written to, where it is not that the branch is another's.
    refusal: Cell<Option<Refusal>>,
    /// The heads the write moves.
    on_its_way: RefCell<Vec<OnItsWay>>,
}

/// **What of a branch's commit waits in a merge queue** ([`QueuedHeads`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeadWaits {
    /// It is the head of a queued request.
    Queued,
    /// It was last seen so, and the forge has not said for a while whether it is still.
    QueueUnread,
    /// The person's press of a merge ask at it is at the forge now (#11202). An ask that only waits
    /// does not count: a push moves it or puts it away (ADR 0128, amended 2026-12-05).
    Pressed,
    /// The branch is being given to another chat at it now (#10674). No merge waits for that.
    BeingGiven,
    /// The list does not read, so whether it is queued is not known.
    ListUnread,
}

/// **What of a request's merge waits** ([`WaitingMerges`], #9491).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MergeWaits {
    /// A merge ask, on the person; or a press of one, on the forge.
    Asked,
    /// The request, in the forge's merge queue or train.
    Queued,
    /// The request was last seen in the queue, and the forge has not said for a while whether it
    /// is there still.
    QueueUnread,
    /// The request's merge ask went, and the forge has not yet answered whether the request was
    /// queued since (#9592).
    QueueBeingRead,
    /// The list of queued requests does not read, so whether the request is queued is not known
    /// (#11212).
    ListUnread,
}

impl MergeWaits {
    /// What a chat's retarget of the request is refused as.
    pub fn refusal(self) -> Refusal {
        match self {
            MergeWaits::Asked => Refusal::RetargetWhileAsked,
            MergeWaits::Queued => Refusal::RetargetWhileQueued,
            MergeWaits::QueueUnread => Refusal::RetargetWhileQueueUnread,
            MergeWaits::QueueBeingRead => Refusal::RetargetWhileQueueBeingRead,
            MergeWaits::ListUnread => Refusal::RetargetWhileListUnread,
        }
    }
}

/// The kind, path segments, query and host of a request, for the hand-off of a held act.
pub(super) type HeldRoute = (Kind, Vec<String>, Vec<(String, String)>, String);

/// What of the body a request needs, from its line alone.
pub(crate) fn body_need(head: &RequestHead) -> BodyNeed {
    let path = head.target.split(['?', '#']).next().unwrap_or_default();
    let last = path.rsplit('/').next().unwrap_or_default();
    let method = head.method.to_ascii_uppercase();
    if method == "POST" && last == "git-receive-pack" {
        BodyNeed::PushCommands
    } else if matches!(method.as_str(), "POST" | "PUT" | "PATCH" | "DELETE") {
        BodyNeed::Json
    } else {
        BodyNeed::Nothing
    }
}

impl std::fmt::Debug for ChatPolicy {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatPolicy")
            .field("repos", &self.repos)
            .field("tips", &self.tips.is_some())
            .finish_non_exhaustive()
    }
}

impl ChatPolicy {
    pub fn new(repos: Vec<AllowedRepo>) -> Self {
        let own = repos
            .iter()
            .flat_map(|r| {
                r.own_branches
                    .iter()
                    .map(|(b, tip)| ((r.host.clone(), r.path.clone(), b.clone()), tip.clone()))
            })
            .collect();
        Self {
            repos,
            own_branches: Mutex::new(own),
            tips: None,
            recorded: None,
            advertised: Mutex::new(HashMap::new()),
            held: None,
            held_names: None,
            dispatchable: None,
            waiting: None,
            queued: None,
            forge_rules: None,
            standing: None,
            pusher: None,
        }
    }

    /// Ask `standing` how the chat stands to the head of a merge, and what the vouches for it come
    /// to ([`MergeStanding`]). Where none is asked, no merge is vouched for.
    #[must_use]
    pub fn with_standing(mut self, standing: MergeStanding) -> Self {
        self.standing = Some(standing);
        self
    }

    /// Ask `pusher` who pushed the head of a merge that is carried ([`HeadPusher`]).
    #[must_use]
    pub fn with_pusher(mut self, pusher: HeadPusher) -> Self {
        self.pusher = Some(pusher);
        self
    }

    /// Ask `rules` whether the forge's own rules protect a branch, before a push makes or moves
    /// it and before a pull request's head is written to ([`ForgeRules`], #9296).
    #[must_use]
    pub fn with_forge_rules(mut self, rules: ForgeRules) -> Self {
        self.forge_rules = Some(rules);
        self
    }

    /// Ask `waiting` whether a merge ask waits on a request, at each edit that retargets one
    /// ([`WaitingMerges`], #9444).
    #[must_use]
    pub fn with_waiting_merges(mut self, waiting: WaitingMerges) -> Self {
        self.waiting = Some(waiting);
        self
    }

    /// Ask `queued` whether a write to a branch starts from a queued request's head
    /// ([`QueuedHeads`], #10670).
    #[must_use]
    pub fn with_queued_heads(mut self, queued: Arc<dyn QueuedHeads>) -> Self {
        self.queued = Some(queued);
        self
    }

    /// **A retarget is refused while a merge ask waits on its request** (#9444): each request
    /// `retargets` names is asked of [`WaitingMerges`] by its repo's path and number on `host`
    /// (the forge at `host` and `port`).
    /// One it cannot name, or whose pull request the forge does not place, is refused: fail
    /// closed. With no source, every one is carried.
    fn no_merge_waits(
        &self,
        kind: Kind,
        host: &str,
        port: u16,
        retargets: &[graphql::Retarget],
        objects: &dyn ObjectRepo,
    ) -> Result<(), Refusal> {
        let Some(waiting) = &self.waiting else {
            return Ok(());
        };
        for retarget in retargets {
            let named = match retarget {
                graphql::Retarget::Node(id) => objects.pull_of(kind, host, port, id).ok().flatten(),
                graphql::Retarget::Number { path, number } => Some((path.clone(), *number)),
                graphql::Retarget::Unnamed => None,
            };
            let Some((path, number)) = named else {
                return Err(Refusal::RetargetWhileAsked);
            };
            if let Some(waits) = waiting(host, port, &path, number) {
                return Err(waits.refusal());
            }
        }
        Ok(())
    }

    /// Ask `held` whether this chat holds a pull request's head in a branch folder of its own,
    /// where the record names no tip of its on it ([`HeldHeads`], #8356).
    #[must_use]
    pub fn with_held_heads(mut self, held: HeldHeads) -> Self {
        self.held = Some(held);
        self
    }

    /// Ask `held` whether a branch name a push makes is recorded as another chat's
    /// ([`HeldNames`], #7848).
    #[must_use]
    pub fn with_held_names(mut self, held: HeldNames) -> Self {
        self.held_names = Some(held);
        self
    }

    /// Read the workflows a chat may dispatch from `dispatchable` at each dispatch (#8381).
    /// Without it, no workflow is dispatched.
    #[must_use]
    pub fn with_dispatchable_workflows(mut self, dispatchable: DispatchableWorkflows) -> Self {
        self.dispatchable = Some(dispatchable);
        self
    }

    /// Read the tip of a branch from `tips` at each update, in place of what this policy kept.
    #[must_use]
    pub fn with_tips(mut self, tips: TipSource) -> Self {
        self.tips = Some(tips);
        self
    }

    /// Read the branches the record holds for this chat from `recorded` when an advertisement is
    /// noted, so one gone from the forge ends its record whichever run recorded it.
    #[must_use]
    pub fn with_recorded(mut self, recorded: RecordedBranches) -> Self {
        self.recorded = Some(recorded);
        self
    }

    /// The forge kind, path segments, query and host a request of this chat is for, where one of
    /// the chat's repos is served at its host. For the hand-off of a held act.
    pub(super) fn route_of(&self, head: &RequestHead) -> Option<HeldRoute> {
        let host = request::host(head).ok()?;
        let target = request::parse_target(&head.target).ok()?;
        let first = self.repos.iter().find(|r| r.serves(&host, head.port))?;
        Some((first.kind, target.segments, target.query, host))
    }

    /// The chat's repos on `host:port`, as the recogniser asks about them.
    pub(super) fn recorded_on(&self, host: &str, port: u16) -> RecordedRepos {
        RecordedRepos(
            self.repos
                .iter()
                .filter(|r| r.serves(host, port))
                .cloned()
                .collect(),
        )
    }

    /// The listener read a repo's ref advertisement for a push, and these are its branches (short
    /// names). A push that makes a branch is decided against the latest one.
    ///
    /// **Returns the chat's own branches of that repo the advertisement does not list: they are
    /// gone from the forge**, so they are the chat's own no more (a name made again is not the
    /// chat's), and the caller ends their record. A repo always has its default branch, so an
    /// advertisement with no branch at all is one that did not read, and ends nothing.
    pub fn note_advertised(
        &self,
        host: &str,
        repo_path: &str,
        branches: Vec<String>,
    ) -> Vec<CreatedBranch> {
        let (host, repo_path) = (host.to_ascii_lowercase(), repo_path.to_ascii_lowercase());
        let listed: HashSet<String> = branches.into_iter().collect();
        let mut gone = Vec::new();
        if !listed.is_empty()
            && let Some(repo) = self
                .repos
                .iter()
                .find(|r| r.host == host && r.path == repo_path)
        {
            self.own_branches
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|(h, p, branch), _| {
                    let ours = *h == host && *p == repo_path;
                    if ours && !listed.contains(branch) {
                        gone.push(CreatedBranch {
                            host: host.clone(),
                            repo: repo_path.clone(),
                            repo_id: repo.project_id,
                            branch: branch.clone(),
                            tip: String::new(),
                            fast_forward_only: false,
                        });
                        return false;
                    }
                    true
                });
        }
        // The record may hold branches this run never saw made (an earlier run's): any of them the
        // advertisement does not list is gone from the forge too. Needs the repo's forge id, the
        // record's key, and an advertisement that read.
        if !listed.is_empty()
            && let (Some(recorded), Some(repo)) = (
                &self.recorded,
                self.repos
                    .iter()
                    .find(|r| r.host == host && r.path == repo_path),
            )
            && let Some(repo_id) = repo.project_id
        {
            for branch in recorded(&host, repo_id) {
                if !listed.contains(&branch) && !gone.iter().any(|g| g.branch == branch) {
                    gone.push(CreatedBranch {
                        host: host.clone(),
                        repo: repo_path.clone(),
                        repo_id: Some(repo_id),
                        branch,
                        tip: String::new(),
                        fast_forward_only: false,
                    });
                }
            }
        }
        self.advertised
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert((host, repo_path), listed);
        gone
    }

    /// The forge made or moved these branches (a push's report said so): they are the chat's own
    /// now, at the tip that push left them at.
    pub(crate) fn confirm_created(&self, created: &[CreatedBranch]) {
        self.own_branches
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(created.iter().map(|c| {
                (
                    (c.host.clone(), c.repo.clone(), c.branch.clone()),
                    c.tip.to_ascii_lowercase(),
                )
            }));
    }

    /// Whether `host` is the API host of one of the chat's GitHub repos on port 443: the one
    /// place a `Host` without a port on the plain door is read as meaning 443 (#7679).
    pub fn is_github_api_host(&self, host: &str) -> bool {
        self.repos.iter().any(|r| {
            r.kind == Kind::GitHub && r.port == 443 && r.api_host().eq_ignore_ascii_case(host)
        })
    }

    /// Whether one of the chat's GitHub repos is served at `host:port`, by git or by the API, in
    /// any case: the only places the plain door, which is `gh`'s alone, carries a request to
    /// (#7689).
    pub fn is_github_place(&self, host: &str, port: u16) -> bool {
        let host = host.to_ascii_lowercase();
        self.repos
            .iter()
            .any(|r| r.kind == Kind::GitHub && r.serves(&host, port))
    }

    /// What `gh`'s `GH_HOST=github.localhost` means for this chat (ADR 0128 D3c): the one GitHub
    /// host its repos are on. `None` is: not that name. `Some(Err(AmbiguousHost))` is: two GitHub
    /// hosts are recorded (github.com and a GHES, or two GHES), which of them a call that names
    /// no host means is not the chat's to say, so it is refused; and `Some(Err(HostNotAllowed))`
    /// is: no GitHub repo at all.
    pub fn github_alias(&self, host: &str) -> Option<Result<GithubAlias, Refusal>> {
        let host = request::normalise_connect_host(host).ok()?;
        if host != "github.localhost" && host != "api.github.localhost" {
            return None;
        }
        let mut places: Vec<(&str, u16)> = self
            .repos
            .iter()
            .filter(|r| r.kind == Kind::GitHub)
            .map(|r| (r.host.as_str(), r.port))
            .collect();
        places.sort_unstable();
        places.dedup();
        Some(match places.as_slice() {
            [] => Err(Refusal::HostNotAllowed),
            [(recorded, port)] => {
                let repo = self
                    .repos
                    .iter()
                    .find(|r| r.kind == Kind::GitHub && r.host == *recorded && r.port == *port)
                    .ok_or(Refusal::HostNotAllowed);
                repo.map(|repo| GithubAlias {
                    host: repo.api_host().to_string(),
                    port: repo.port,
                    enterprise: repo.host != "github.com",
                })
            }
            _ => Err(Refusal::AmbiguousHost),
        })
    }

    /// Decide a `CONNECT`: only a host and port one of the chat's repos is on is terminated, so a
    /// leaf is never made for any other name. Anything else is refused, not tunnelled: a tunnel
    /// cannot be policed (anonymous reads of other hosts are a later, stated rule).
    pub fn connect(&self, host: &str, port: u16) -> ConnectVerdict {
        let Ok(host) = request::normalise_connect_host(host) else {
            return ConnectVerdict::Refuse(Refusal::MalformedRequest);
        };
        if self.repos.iter().any(|r| r.serves(&host, port)) {
            ConnectVerdict::Terminate { host }
        } else if port == 443
            && DOWNLOAD_HOSTS.contains(&host.as_str())
            && self
                .repos
                .iter()
                .any(|r| r.kind == Kind::GitHub && r.host == "github.com")
        {
            ConnectVerdict::Tunnel { host }
        } else {
            ConnectVerdict::Refuse(Refusal::HostNotAllowed)
        }
    }

    /// Every host a leaf certificate may be made for: the hosts of the chat's repos, and the API
    /// host of each. The chat's CA is constrained to these names (and no others), and
    /// [`Self::connect`] terminates only these.
    pub fn terminable_hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = self
            .repos
            .iter()
            .flat_map(|r| [r.host.clone(), r.api_host().to_string()])
            .collect();
        hosts.sort();
        hosts.dedup();
        hosts
    }

    /// Whether a call that names no repo can only mean one host of `kind`: the chat's repos of
    /// that kind are all on the same host.
    fn has_one_host(&self, kind: Kind) -> bool {
        let mut hosts = self
            .repos
            .iter()
            .filter(|r| r.kind == kind)
            .map(|r| &r.host);
        match hosts.next() {
            Some(first) => hosts.all(|h| h == first),
            None => false,
        }
    }

    /// Decide one request. `body` is what [`body_need`] asked for: nothing for most requests.
    pub fn decide(&self, head: &RequestHead, body: &[u8], objects: &dyn ObjectRepo) -> Decision {
        self.decide_as(head, body, objects, false)
    }

    /// [`Self::decide`] with the merge routes open, for `guards.merge` = `log` or `off`: the REST
    /// and GraphQL merges, auto-merge and the merge queue of [`graphql::merge_mutation`] and
    /// [`rest::merge_class`], each still tied to a recorded repo of the chat by the same checks
    /// as any write. A request that is anything else is decided exactly as [`Self::decide`] does.
    ///
    /// **A merge or an enqueue is carried only pinned to its head** (#8712, #8716): a REST merge
    /// names its `sha`, and a GraphQL merge or enqueue its `expectedHeadOid` (GitLab: `sha`)
    /// ([`graphql::merges_unpinned`]), each a whole commit id, read from the body the forge is
    /// sent ([`refuse_unpinned`]). One that does not is [`Refusal::Merge`], and falls back to the
    /// hold. **Auto-merge is never carried** (#8766): `enablePullRequestAutoMerge`, a GitLab
    /// accept that sets a merge strategy and a REST merge when the pipeline succeeds each merge a
    /// head pushed later, pinned or not, so each is [`Refusal::Merge`] and the hold refuses it,
    /// as `enforce` does. Turning auto-merge off, and leaving the queue, are carried.
    ///
    /// Beside the decision comes what it came to ([`Merging`]), which says what is told and whether
    /// anyone is asked. **The conditions are read in the order it documents.**
    pub fn decide_merging(
        &self,
        head: &RequestHead,
        body: &[u8],
        objects: &dyn ObjectRepo,
    ) -> (Decision, Merging) {
        let decided = refuse_unpinned(self.decide_as(head, body, objects, true));
        let merging = match &decided {
            Decision::Allow(allowed) => self.merging(head, body, allowed, objects),
            Decision::Refuse(Refusal::Merge) => self.refused_by_its_shape(head, body, objects),
            Decision::Refuse(_) => Merging::NotAMerge,
        };
        match merging {
            Merging::Held(_) | Merging::Refused(_) => (Decision::Refuse(Refusal::Merge), merging),
            Merging::NotAMerge | Merging::Carried { .. } => (decided, merging),
        }
    }

    /// **What a merge the hold holds comes to for a chat on a runner or a native host** (#10651):
    /// held because it runs there, whatever its head is, unless its own shape is refused.
    pub fn held_elsewhere(
        &self,
        head: &RequestHead,
        body: &[u8],
        objects: &dyn ObjectRepo,
    ) -> Merging {
        match self.refused_by_its_shape(head, body, objects) {
            Merging::NotAMerge => Merging::Held(MergeHeldBy::RunsElsewhere),
            refused => refused,
        }
    }

    /// **A merge refused for its own shape**, in the words the hold has for it: unpinned, or
    /// auto-merge, which no pin holds. [`Merging::NotAMerge`] where the hold would ask the person,
    /// or knows nothing of the request, and so answers it.
    fn refused_by_its_shape(
        &self,
        head: &RequestHead,
        body: &[u8],
        objects: &dyn ObjectRepo,
    ) -> Merging {
        match self.held_graphql_merge(head, body, objects) {
            Some(Ok(_)) => Merging::NotAMerge,
            Some(Err(why)) => Merging::Refused(merging::nobody_was_asked(why)),
            None => match self.held_reading(head, body) {
                Some(crate::heldact::Recognised::Refuse(why)) => {
                    Merging::Refused(crate::heldact::said::refused_request(&why))
                }
                _ => Merging::NotAMerge,
            },
        }
    }

    /// **What a request the merge routes let through comes to**, from one read of the head it
    /// merges.
    ///
    /// **Whether the forge deletes the head once merged or keeps it** (#10651), the merge is
    /// carried only pinned to the tip just read, and only where the chat owns that tip by its own
    /// push, or a task of its does ([`Self::held_by_its_head`]): a pin to another commit would let
    /// the forge merge a head pushed after the read, which the record never saw, and a merge of
    /// anybody else's head is the person's. Deleting it only adds to why: a deleted branch ends
    /// its owner's record, so the merging chat could take the name over (#7848).
    ///
    /// **It asks for no more than the merge** (#10668): one that jumps the queue, or on GitLab goes
    /// past the merge train, is refused, on the chat's own head too, and so is one that itself asks
    /// the forge to delete a head a chat below pushed. That the request, or the repository, already
    /// deletes it is not the merge's asking.
    ///
    /// **Then only into a base no other chat's record holds** (#10663, [`Self::held_by_its_base`]),
    /// for a chat above the one that pushed the head only where GitLab says the project has no merge
    /// train (#10669, [`Self::held_by_a_train`]), and last only with a *ready* vouch at that commit
    /// (#10660), the chat's own head included.
    ///
    /// **Fail closed**: a merge whose pull request or head cannot be read, or whose read does not
    /// say the request's number and the branch it merges into (#10647), is held.
    fn merging(
        &self,
        head: &RequestHead,
        body: &[u8],
        allowed: &Allowed,
        objects: &dyn ObjectRepo,
    ) -> Merging {
        let merged = match &allowed.class {
            Class::GraphqlMutation(_) => {
                let (Ok(host), Some(canonical)) = (request::host(head), &allowed.canonical_body)
                else {
                    return Merging::Held(MergeHeldBy::HeadUnread);
                };
                let repos: Vec<&AllowedRepo> = self
                    .repos
                    .iter()
                    .filter(|r| r.kind == allowed.kind && r.serves(&host, head.port))
                    .collect();
                graphql::merged_head(allowed.kind, &repos, canonical, objects)
            }
            Class::MergeWrite => self.rest_merged_head(head, body, objects),
            _ => return Merging::NotAMerge,
        };
        let (repo, head, asks_delete, jumps, pin) = match merged {
            MergedHead::Nothing => return Merging::NotAMerge,
            MergedHead::Unread => return Merging::Held(MergeHeldBy::HeadUnread),
            MergedHead::Head {
                repo,
                head,
                asks_delete,
                jumps,
                pin,
            } => (repo, head, asks_delete, jumps, pin),
        };
        if let Some(key) = jumps {
            return Merging::Refused(merging::jumps(key));
        }
        let (Some(request), Some(base)) = (head.number, head.base_ref.clone()) else {
            return Merging::Held(MergeHeldBy::HeadUnread);
        };
        let Some(pin) = pin else {
            return Merging::Held(MergeHeldBy::PinIsNotTheHead);
        };
        if !pin.eq_ignore_ascii_case(&head.oid) {
            return Merging::Held(MergeHeldBy::PinIsNotTheHead);
        }
        let deletes = asks_delete || head.deletes_on_merge != Some(false);
        let at = match self.held_by_its_head(repo, &head, &base, request, deletes) {
            Ok(at) => at,
            Err(why) => return Merging::Held(why),
        };
        if let (true, Some(below)) = (asks_delete, &at.below) {
            return Merging::Refused(merging::deletes_anothers(below));
        }
        if let Some(why) = self.held_by_its_base(repo, &base, &at) {
            return Merging::Held(why);
        }
        if at.below.is_some()
            && let Some(why) = Self::held_by_a_train(repo, objects)
        {
            return Merging::Held(why);
        }
        let pin = pin.to_ascii_lowercase();
        match merging::by_its_vouch(at, request, &repo.path, &pin) {
            Ok(voucher) => Merging::Carried {
                request,
                head: pin,
                voucher,
                pushed_by: self
                    .pusher
                    .as_ref()
                    .zip(head_to_merge(repo, &head))
                    .and_then(|(pusher, head)| pusher(&head)),
                base,
                queues: matches!(&allowed.class, Class::GraphqlMutation(name)
                    if graphql::merge_act(allowed.kind, name)
                        == Some(crate::mergehold::LandAs::Enqueue)),
            },
            Err(stopped) => stopped,
        }
    }

    /// **What holds a merge of `head`**, or what the app's records say of it where it is the chat's
    /// to merge: a branch of `repo` itself, that neither purlis nor the forge's own rules protect,
    /// at the tip the record holds for this chat's own push, or for that of a task it gave, ended
    /// or still running (#9745, the person's ruling of 2026-12-25), and with `[merge_lineage]` in
    /// force a task further below it (#10500). Every other write to a running
    /// task's head, and every push, stays the task's. A head the chat holds by the person's Allow
    /// is held: somebody else made it, and a delete would drop its fast-forward-only marker.
    /// `deletes`, whether the forge may delete it once merged, changes only the words.
    fn held_by_its_head(
        &self,
        repo: &AllowedRepo,
        head: &PullHead,
        base: &str,
        request: u64,
        deletes: bool,
    ) -> Result<AtMerge, MergeHeldBy> {
        if !head.repo.eq_ignore_ascii_case(&repo.path)
            || repo.protects(&head.branch)
            || self.check_forge_rules(repo, &head.branch).is_err()
        {
            return Err(MergeHeldBy::KeptFromChats { deletes });
        }
        if head.oid.is_empty() {
            return Err(MergeHeldBy::HeadUnread);
        }
        let at_the_tip = |tip: &str| tip.eq_ignore_ascii_case(&head.oid);
        let not_owned = |why| MergeHeldBy::NotOwned { why, request };
        let at = self.standing_on(repo, head);
        match &at.standing {
            Standing::Own(tip) if tip.only_allowed() => Err(MergeHeldBy::OnlyAllowed { deletes }),
            Standing::Own(tip) if !at_the_tip(&tip.tip) => Err(MergeHeldBy::MovedSince),
            Standing::RunningTask(tip) if !at_the_tip(tip) => {
                Err(not_owned(Some(NotOwned::MovedSince)))
            }
            // Beyond one step, what else would hold it is asked now, so the person is not told
            // that the key alone is missing where it is not. A merge train on GitLab would hold it
            // too, and is not read for a merge that is held anyway (#11202): up to 20 seconds.
            Standing::Not(Some(NotOwned::MoreThanOneStep {
                owner,
                the_key_alone: true,
            })) => Err(not_owned(Some(NotOwned::MoreThanOneStep {
                owner: owner.clone(),
                the_key_alone: repo.kind != Kind::GitLab
                    && matches!(at.vouched, crate::forge::requestvouch::Vouched::Ready(_))
                    && self.held_by_its_base(repo, base, &at).is_none(),
            }))),
            Standing::Not(why) => Err(not_owned(why.clone())),
            Standing::Own(_) | Standing::RunningTask(_) => Ok(at),
        }
    }

    /// **What holds a merge into `base`** (#10663): another chat's record of it, as `at` says. A
    /// base purlis or the forge's own rules protect, an integration branch among them, keeps the
    /// rule it had: no chat's to push to, so what a record says of it holds nothing. The forge is
    /// asked only of a base a record holds, and one whose protection can't be read stays held.
    fn held_by_its_base(
        &self,
        repo: &AllowedRepo,
        base: &str,
        at: &AtMerge,
    ) -> Option<MergeHeldBy> {
        let by = at.base.clone()?;
        let protected = repo.protects(base)
            || self.check_forge_rules(repo, base) == Err(Refusal::ForgeProtected);
        (!protected).then(|| MergeHeldBy::BaseHeld {
            base: base.to_owned(),
            by,
        })
    }

    /// **What holds a merge by a chat above the one that pushed the head** (#10669): a merge train on
    /// the GitLab project, which a merge without the person could go past, or one GitLab did not
    /// rule out. GitHub has none, and is not asked. A chat's merge of its own head is exempt, so
    /// this is not asked of one.
    fn held_by_a_train(repo: &AllowedRepo, objects: &dyn ObjectRepo) -> Option<MergeHeldBy> {
        if repo.kind != Kind::GitLab {
            return None;
        }
        let project = repo.path.clone();
        match objects.has_merge_train(repo.kind, &repo.host, repo.port, &repo.path) {
            Some(false) => None,
            Some(true) => Some(MergeHeldBy::MergeTrain { repo: project }),
            None => Some(MergeHeldBy::TrainUnread { repo: project }),
        }
    }

    /// How the chat stands to `head`, asked once ([`MergeStanding`]). Where no source is wired,
    /// only the tip a push reads ([`Self::tip_in`]) is its own, and no vouch counts.
    fn standing_on(&self, repo: &AllowedRepo, head: &PullHead) -> AtMerge {
        match (&self.standing, head_to_merge(repo, head)) {
            (Some(standing), Some(head)) => standing(&head),
            (Some(_), None) => AtMerge::unvouched(Standing::Not(None)),
            (None, _) => {
                let own = self
                    .own_branches
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner);
                AtMerge::unvouched(
                    self.tip_in(&own, repo, &head.branch)
                        .map_or(Standing::Not(None), Standing::Own),
                )
            }
        }
    }

    /// The pull request a REST merge merges now, as [`Self::merging`] reads it.
    fn rest_merged_head(
        &self,
        head: &RequestHead,
        body: &[u8],
        objects: &dyn ObjectRepo,
    ) -> MergedHead<'_> {
        let (Some(method), Ok(host), Ok(target)) = (
            request::method(head),
            request::host(head),
            request::parse_target(&head.target),
        ) else {
            return MergedHead::Unread;
        };
        let candidates: Vec<&AllowedRepo> = self
            .repos
            .iter()
            .filter(|r| r.serves(&host, head.port))
            .collect();
        let Some(first) = candidates.first() else {
            return MergedHead::Unread;
        };
        let kind = first.kind;
        let on_api_host = host == first.api_host() && host != first.host;
        let Ok(Some((named, rel))) = rest_path(kind, on_api_host, &host, &target.segments) else {
            return MergedHead::Unread;
        };
        let Some(repo) = candidates
            .into_iter()
            .filter(|r| r.kind == kind)
            .find(|r| repo_matches(r, &named))
        else {
            return MergedHead::Unread;
        };
        if !rest::merges_now(kind, method, &rel) {
            return MergedHead::Nothing;
        }
        let Some(number) = rel.get(1).and_then(|n| n.parse::<u64>().ok()) else {
            return MergedHead::Unread;
        };
        let path = repo.path.to_ascii_lowercase();
        match objects.pull_head(
            kind,
            &repo.host,
            repo.port,
            PullRef::Number {
                repo: &path,
                number,
            },
        ) {
            Some(pull) => MergedHead::Head {
                repo,
                head: pull,
                asks_delete: rest::asks_to_delete_head(body, head.content_type.as_deref()),
                // No carried REST route joins a queue, but GitLab's merge can go past a train.
                jumps: rest::jumps_the_queue(body, head.content_type.as_deref()),
                pin: rest::merge_pin(kind, body, head.content_type.as_deref()),
            },
            None => MergedHead::Unread,
        }
    }

    /// **The merge a GraphQL merge mutation asks for, to be held for the person** (#7543): what
    /// `enforce` refuses as [`Refusal::Merge`] and the person's Merge press can perform.
    ///
    /// - `None` where the request is not a merge mutation the merge routes would let through: it
    ///   passes every check of any write (a recorded repo, no merge command in its text), so a
    ///   document that is anything else is refused as it was and nobody is asked.
    /// - `Some(Err(why))` where it is one, but the pull request cannot be named (the forge did
    ///   not say its number): refused, and the chat is told why.
    /// - `Some(Ok(requested))` where it is one and the pull request is named.
    ///
    /// The merge and merge-queue mutations are each held as the act they name, which the
    /// person's press performs and no other. Auto-merge, and a GitLab accept that sets a merge
    /// strategy, are refused with a reason; undoing one is never held.
    ///
    /// **Each is held only pinned to its head** (#9070), as a held REST merge must name its
    /// `sha`: one with no `expectedHeadOid` (GitLab: `sha`) that is a whole commit id
    /// ([`graphql::merge_pin`]) is refused with how to pin it ([`graphql::unpinned_said`]). The
    /// pin goes to the ask, which is raised only while the request is at that head.
    pub(super) fn held_graphql_merge(
        &self,
        head: &RequestHead,
        body: &[u8],
        objects: &dyn ObjectRepo,
    ) -> Option<Result<crate::heldact::Requested, &'static str>> {
        // The merge routes as they open, before the pin [`Self::decide_merging`] asks of a merge
        // it carries: an unpinned one is refused below with how to pin it.
        let Decision::Allow(allowed) = self.decide_as(head, body, objects, true) else {
            return None;
        };
        let Class::GraphqlMutation(name) = &allowed.class else {
            return None;
        };
        let host = request::host(head).ok()?;
        let repos: Vec<&AllowedRepo> = self
            .repos
            .iter()
            .filter(|r| r.serves(&host, head.port))
            .collect();
        let kind = repos.first()?.kind;
        if let Some(said) = graphql::unheld_merge_said(kind, name) {
            return Some(Err(said));
        }
        let act = graphql::merge_act(kind, name)?;
        if let Some(said) = graphql::strategy_said(kind, body) {
            return Some(Err(said));
        }
        let Some(pin) = graphql::merge_pin(kind, body)
            .and_then(|pin| crate::mergehold::HeadSha::try_from(pin).ok())
        else {
            return Some(Err(graphql::unpinned_said(kind, act)));
        };
        let Ok(target) = graphql::merge_target(kind, &repos, body, objects) else {
            return Some(Err(
                "the forge did not answer when purlis asked which pull request the document merges; send the same request again in a moment",
            ));
        };
        let named = target
            .and_then(|(path, number, act)| {
                let repo = crate::mergehold::Repo::try_from(path).ok()?;
                Some(crate::heldact::Requested::land_of(repo, number, act, pin))
            })
            .ok_or("purlis could not read which pull request of this repo the document merges (it reads one mutation with one field); ask the person to merge it");
        Some(named)
    }

    fn decide_as(
        &self,
        head: &RequestHead,
        body: &[u8],
        objects: &dyn ObjectRepo,
        merging: bool,
    ) -> Decision {
        match self.try_decide(head, body, objects, merging) {
            Ok(allowed) => Decision::Allow(allowed),
            Err(refusal) => Decision::Refuse(refusal),
        }
    }

    /// **Where a refused request was going** (#7779), for what it is told and how it is counted:
    /// its method, host and port, the recorded repo it named, and its path as words a refusal may
    /// show ([`super::said`]). `None` for a request whose host or target does not read, or that
    /// is on none of the chat's hosts. Read the way [`Self::decide`] reads it, and decides nothing.
    pub(super) fn place(&self, head: &RequestHead) -> Option<super::said::Place> {
        let host = request::host(head).ok()?;
        let target = request::parse_target(&head.target).ok()?;
        let first = self.repos.iter().find(|r| r.serves(&host, head.port))?;
        let kind = first.kind;
        let on_api_host = host == first.api_host() && host != first.host;
        let segments = &target.segments;
        let named = rest_path(kind, on_api_host, &host, segments)
            .ok()
            .flatten()
            .and_then(|(named, rel)| {
                self.repos
                    .iter()
                    .filter(|r| r.kind == kind && r.serves(&host, head.port))
                    .find(|r| repo_matches(r, &named))
                    .map(|repo| (repo, named, rel))
            });
        let (repo, shown, rel) = match named {
            Some((repo, named_as, rel)) => {
                // The words before the repo, and the repo as placeholders: the recorded repo is
                // named apart, never the chat's spelling of it.
                let before = segments.len() - rel.len();
                let (words, placeholders): (usize, &[&str]) = match (kind, &named_as) {
                    (Kind::GitHub, RestRepo::Id(_)) => (before.saturating_sub(1), &["{id}"]),
                    (Kind::GitHub, RestRepo::Path(_)) => {
                        (before.saturating_sub(2), &["{owner}", "{repo}"])
                    }
                    (Kind::GitLab, _) => (before.saturating_sub(1), &["{project}"]),
                };
                let shown = segments[..words]
                    .iter()
                    .map(|s| super::said::word(s))
                    .chain(placeholders.iter().map(|p| (*p).to_owned()))
                    .collect();
                (
                    Some(format!("{}/{}", repo.host, repo.path)),
                    shown,
                    Some(rel),
                )
            }
            None => (
                None,
                segments.iter().map(|s| super::said::word(s)).collect(),
                None,
            ),
        };
        Some(super::said::Place {
            kind,
            method: request::method(head),
            host,
            port: head.port,
            repo,
            shown,
            rel,
        })
    }

    fn try_decide(
        &self,
        head: &RequestHead,
        body: &[u8],
        objects: &dyn ObjectRepo,
        merging: bool,
    ) -> Result<Allowed, Refusal> {
        let method = request::method(head).ok_or(Refusal::NotOnList)?;
        let host = request::host(head)?;
        let target = request::parse_target(&head.target)?;
        // A method chosen by the query is a second method: refused, not stripped.
        if target.has_query_key("_method") {
            return Err(Refusal::MalformedRequest);
        }
        // A credential in the query is the forge reading the chat's own login: never, on any route.
        if request::has_credential_param(&target) {
            return Err(Refusal::CredentialInQuery);
        }
        let candidates: Vec<&AllowedRepo> = self
            .repos
            .iter()
            .filter(|r| r.serves(&host, head.port))
            .collect();
        let Some(first) = candidates.first() else {
            return Err(Refusal::HostNotAllowed);
        };
        let kind = first.kind;
        let candidates: Vec<&AllowedRepo> =
            candidates.into_iter().filter(|r| r.kind == kind).collect();
        let first = candidates[0];
        let segments = &target.segments;
        let on_api_host = host == first.api_host() && host != first.host;
        let strs: Vec<&str> = segments.iter().map(String::as_str).collect();

        // A sign-in at the forge is not a chat's to start (device-flow phishing).
        if matches!(
            strs.as_slice(),
            ["login", "device" | "oauth", ..] | ["oauth", ..]
        ) && !on_api_host
        {
            return Err(Refusal::OAuthFlow);
        }
        // Git LFS is its batch call, asking to download, and nothing else of it: the locks API,
        // an upload batch and the object routes are refused.
        let lfs_repo = git::lfs_batch(method, segments);
        if lfs_repo.is_none() && strs.windows(2).any(|w| w == ["info", "lfs"]) {
            return Err(Refusal::Lfs);
        }

        // The few reads outside a repo.
        if method == "GET" || method == "HEAD" {
            let prefix: &[&str] = if kind == Kind::GitHub && !on_api_host && host != "github.com" {
                &["api", "v3"]
            } else {
                &[]
            };
            let wanted = NON_REPO_READS.iter().any(|(path, k)| {
                *k == kind
                    && match kind {
                        Kind::GitHub => {
                            (on_api_host || host != "github.com")
                                && strs.len() == prefix.len() + path.len()
                                && strs[..prefix.len()] == *prefix
                                && strs[prefix.len()..] == **path
                        }
                        Kind::GitLab => strs == **path,
                    }
            });
            if wanted {
                if kind == Kind::GitHub && !self.has_one_host(Kind::GitHub) {
                    return Err(Refusal::AmbiguousHost);
                }
                return Ok(Allowed {
                    kind,
                    host: first.host.clone(),
                    port: first.port,
                    repo_id: None,
                    repo: String::new(),
                    class: Class::ApiRead,
                    upstream: upstream(first, Surface::Api, segments, &target),
                    canonical_body: None,
                    canonical_media: None,
                    created: Vec::new(),
                    fast_forward_only: Vec::new(),
                    on_its_way: Vec::new(),
                    surface: Surface::Api,
                    touched: Vec::new(),
                });
            }
        }

        // `GET /search/issues?q=` and `GET /search/commits?q=`: issues and pull requests, or
        // commits, of one of the chat's own repos, which the query must name by exactly one
        // `repo:` (the same reading as GraphQL's `search`).
        if method == "GET" && kind == Kind::GitHub {
            let prefix: &[&str] = if on_api_host || host == "github.com" {
                &[]
            } else {
                &["api", "v3"]
            };
            if (on_api_host || host != "github.com")
                && strs.len() == prefix.len() + 2
                && strs[..prefix.len()] == *prefix
                && matches!(strs[prefix.len()..], ["search", "issues" | "commits"])
            {
                if !self.has_one_host(Kind::GitHub) {
                    return Err(Refusal::AmbiguousHost);
                }
                // One `q`, and only the keys that page or sort its answer: another key may select
                // a different search (`advanced_search`).
                let only_known = target
                    .query
                    .iter()
                    .all(|(k, _)| ["q", "sort", "order", "per_page", "page"].contains(&k.as_str()));
                let one_q = target.query.iter().filter(|(k, _)| k == "q").count() == 1;
                let q = target.query_value("q");
                let at = q.and_then(|q| graphql::search_repo(q, &candidates));
                return match at {
                    Some(at) if only_known && one_q => Ok(allowed(
                        candidates[at],
                        Class::ApiRead,
                        Surface::Api,
                        segments,
                        &target,
                    )),
                    _ => Err(q
                        .filter(|_| only_known && one_q)
                        .and_then(|q| graphql::search_refusal(q, &candidates))
                        .map_or(Refusal::OtherRepo, Refusal::SearchNotCarried)),
                };
            }
        }

        // GraphQL: one URL, decided by the document.
        let graphql_path = match kind {
            Kind::GitHub if on_api_host => strs == ["graphql"],
            _ => strs == ["api", "graphql"],
        };
        if graphql_path {
            if method != "POST" {
                return Err(Refusal::NotOnList);
            }
            if kind == Kind::GitHub && !self.has_one_host(Kind::GitHub) {
                return Err(Refusal::AmbiguousHost);
            }
            // The document is the whole request: a query string is a second one.
            if !target.query.is_empty() {
                return Err(Refusal::MalformedRequest);
            }
            let document = commands::parse(body, head.content_type.as_deref())?
                .ok_or(Refusal::GraphqlParse)?;
            if document.json.is_none() {
                return Err(Refusal::GraphqlParse);
            }
            // A head the forge's own rules keep is refused for that rule, not as another's.
            let noted = Noted::default();
            let decided = graphql::decide(
                kind,
                &candidates,
                &document.canonical,
                objects,
                &|r, h, w| self.owns_head_noting(r, h, w, &noted),
                merging,
            )
            .map_err(|refusal| noted.refusal.take().unwrap_or(refusal))?;
            // Every id in the document was tied to one of the chat's repos, and the credential is
            // asked for each of them, not for the first: a document naming repo B is never sent
            // with repo A's token. One that touches none is a request outside a repo.
            let touched: Vec<TouchedRepo> = decided
                .touched
                .iter()
                .map(|r| TouchedRepo {
                    repo_id: r.project_id,
                    repo: r.path.clone(),
                })
                .collect();
            self.no_merge_waits(kind, &first.host, first.port, &decided.retargets, objects)?;
            let (repo_id, repo) = match touched.first() {
                Some(one) => (one.repo_id, one.repo.clone()),
                None => (None, String::new()),
            };
            return Ok(Allowed {
                kind,
                host: first.host.clone(),
                port: first.port,
                repo_id,
                repo,
                class: decided.class,
                upstream: upstream(first, Surface::Api, segments, &target),
                canonical_media: Some(document.media),
                canonical_body: Some(document.canonical),
                created: Vec::new(),
                fast_forward_only: Vec::new(),
                on_its_way: noted.on_its_way.take(),
                surface: Surface::Api,
                touched,
            });
        }

        // REST.
        if let Some((repo_path, rel)) = rest_path(kind, on_api_host, &host, segments)? {
            let repo = candidates
                .iter()
                .find(|r| repo_matches(r, &repo_path))
                .ok_or(Refusal::OtherRepo)?;
            // An encoded `/` stays inside its segment. GitLab names a file `docs%2Fkeys.md`; no
            // GitHub route has one, so there it is not a path as the forge would read it.
            if kind == Kind::GitHub && rel.iter().any(|s| s.contains('/')) {
                return Err(Refusal::MalformedRequest);
            }
            let read = method == "GET" || method == "HEAD";
            // The one multipart a chat may send: a file for a comment, to GitLab's `uploads`.
            let upload = kind == Kind::GitLab
                && method == "POST"
                && rel.len() == 1
                && rel[0].eq_ignore_ascii_case("uploads");
            let parsed = if read {
                None
            } else if upload {
                Some(commands::parse_upload(body, head.content_type.as_deref())?)
            } else {
                commands::parse(body, head.content_type.as_deref())?
            };
            // A head the forge's own rules keep is refused for that rule, not as another's.
            let noted = Noted::default();
            let class = rest::decide(
                kind,
                method,
                &rel,
                &target,
                parsed.as_ref(),
                repo,
                objects,
                &|r, h, w| self.owns_head_noting(r, h, w, &noted),
                &|r, file| self.dispatches(r, file),
                merging,
            )
            .map_err(|refusal| noted.refusal.take().unwrap_or(refusal))?;
            if let Some(number) = rest::retargets(kind, method, &rel, &target, parsed.as_ref()) {
                let path = repo.path.clone();
                let named = [graphql::Retarget::Number { path, number }];
                self.no_merge_waits(kind, &repo.host, repo.port, &named, objects)?;
            }
            let mut parsed = parsed;
            // A dispatch's `ref` is sent as `refs/heads/<branch>`, the branch that was checked
            // (#8381, N1).
            if class == Class::WorkflowDispatch
                && let Some(b) = parsed.as_mut()
            {
                rest::canonical_dispatch_ref(b)?;
            }
            let mut answer = allowed(repo, class, Surface::Api, segments, &target);
            answer.on_its_way = noted.on_its_way.take();
            if let Some(b) = parsed {
                answer.canonical_media = Some(b.media);
                answer.canonical_body = Some(b.canonical);
            }
            return Ok(answer);
        }

        // Git over HTTP, and a repo's public downloads.
        if on_api_host {
            return Err(Refusal::NotOnList);
        }
        if let Some(repo_segments) = lfs_repo {
            let path = normalise_repo_path(kind, &repo_segments.join("/"))
                .map_err(|_| Refusal::OtherRepo)?;
            let batch = Self::lfs_download_batch(body, head.content_type.as_deref())?;
            let mut answer = match candidates.iter().find(|r| r.path == path) {
                Some(repo) => allowed(repo, Class::LfsBatch, Surface::Git, segments, &target),
                // Not the chat's: a public repo's files, asked for with no credential.
                None => public(first, Class::LfsBatch, segments, &target),
            };
            answer.canonical_media = Some(batch.media);
            answer.canonical_body = Some(batch.canonical);
            return Ok(answer);
        }
        if let Some((repo_segments, op)) = git::classify(method, segments, &target) {
            let path = normalise_repo_path(kind, &repo_segments.join("/"))
                .map_err(|_| Refusal::OtherRepo)?;
            return match candidates.iter().find(|r| r.path == path) {
                Some(repo) => {
                    let class = match op {
                        GitOp::Advertise => Class::GitRefs,
                        GitOp::UploadPack => Class::GitFetch,
                        GitOp::ReceivePack => Class::GitPush,
                    };
                    let mut answer = allowed(repo, class, Surface::Git, segments, &target);
                    if op == GitOp::ReceivePack {
                        let checked = self.check_push(repo, body, objects)?;
                        answer.created = checked.created;
                        answer.fast_forward_only = checked.fast_forward_only;
                        answer.on_its_way = checked.on_its_way;
                    }
                    Ok(answer)
                }
                None => {
                    // Not the chat's: a fetch of a public repo, with no credential; never a push.
                    let fetch = op == GitOp::UploadPack
                        || (op == GitOp::Advertise
                            && target.query_value("service") == Some("git-upload-pack"));
                    if !fetch {
                        return Err(Refusal::OtherRepo);
                    }
                    let class = if op == GitOp::UploadPack {
                        Class::GitFetch
                    } else {
                        Class::GitRefs
                    };
                    Ok(public(first, class, segments, &target))
                }
            };
        }
        if let Some(repo_segments) = git::public_download(kind, method, segments) {
            let path = normalise_repo_path(kind, &repo_segments.join("/"))
                .map_err(|_| Refusal::OtherRepo)?;
            return Ok(match candidates.iter().find(|r| r.path == path) {
                Some(repo) => allowed(repo, Class::PublicRead, Surface::Git, segments, &target),
                None => public(first, Class::PublicRead, segments, &target),
            });
        }
        Err(Refusal::NotOnList)
    }

    /// The body of an LFS batch call, which may only ask for download addresses. Git LFS says its own
    /// media type, which is JSON; it is read as JSON and sent as it was said.
    fn lfs_download_batch(
        body: &[u8],
        content_type: Option<&str>,
    ) -> Result<commands::Body, Refusal> {
        const LFS: &str = "application/vnd.git-lfs+json";
        let media = content_type
            .and_then(|ct| ct.split(';').next())
            .map(|m| m.trim().to_ascii_lowercase());
        let said = match media.as_deref() {
            Some(LFS) => LFS,
            Some("application/json") => "application/json",
            _ => return Err(Refusal::BodyUnreadable),
        };
        let mut batch =
            commands::parse(body, Some("application/json"))?.ok_or(Refusal::BodyUnreadable)?;
        let download = batch
            .json
            .as_ref()
            .and_then(|j| j.get("operation"))
            .is_some_and(|op| op == "download");
        if !download {
            return Err(Refusal::Lfs);
        }
        batch.media = said.to_string();
        Ok(batch)
    }

    /// A push's commands against the repo: every ref a branch, none the default, a protected one,
    /// a deploy trigger or a pages branch; no ref deleted; a branch may be made if the proxy knows
    /// from the repo's advertisement that it does not exist and the app's record of the name is not
    /// another chat's ([`HeldNames`], #7848), and a branch may be moved only from
    /// the tip this chat last put on it (the record's last line, read at every update). Any other
    /// old id is refused: a branch someone else made or moved, or one made again after it was
    /// gone. The forge refuses the old id if the ref is no longer there, so together the two
    /// refuse a force-push and a non-fast-forward on anyone else's branch: the proxy sees old and
    /// new ids, never history. **A branch the chat holds by the person's Allow was someone
    /// else's**, so its update is returned as one that must be a fast-forward, which the push's
    /// own objects decide before it is sent (floor item 6 of ADR 0125's 2026-11-27 amendment;
    /// #7841). Push options are refused. The branches this push makes and moves
    /// are **returned, not recorded**: they are the chat's once the forge confirms the whole push
    /// ([`Self::confirm_created`]).
    fn check_push(
        &self,
        repo: &AllowedRepo,
        body: &[u8],
        objects: &dyn ObjectRepo,
    ) -> Result<CheckedPush, Refusal> {
        // git's probe moves nothing; refused, git never sends the push it announces (#7878).
        if git::is_probe(body) {
            return Ok(CheckedPush::default());
        }
        let pushed = git::pushed_commands(body).map_err(|e| match e {
            PushError::Unreadable | PushError::PushCert => Refusal::BodyUnreadable,
        })?;
        if pushed.push_options {
            return Err(Refusal::PushOption);
        }
        // Read before the locks below are held: the forge may be asked.
        let mut on_its_way = Vec::new();
        let waits: Vec<Option<Refusal>> = pushed
            .commands
            .iter()
            .map(|command| match self.update_waits(repo, command, objects) {
                Ok(moves) => {
                    on_its_way.extend(moves);
                    None
                }
                Err(waits) => Some(waits),
            })
            .collect();
        let own = self
            .own_branches
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let advertised = self
            .advertised
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let known = advertised.get(&(repo.host.clone(), repo.path.clone()));
        let mut checked = CheckedPush {
            on_its_way,
            ..CheckedPush::default()
        };
        // Every command is examined before the push is classified: a push is refused as the most
        // severe class among its commands, never as the first one met, so a tag beside a delete
        // of `main` is a protected ref and not a "release or tag" that could be held and allowed.
        let mut worst: Option<Refusal> = None;
        for (command, waits) in pushed.commands.iter().zip(waits) {
            match self.check_command(repo, command, known, &own, waits) {
                Ok(Some((key, fast_forward_only))) => {
                    if fast_forward_only {
                        checked.fast_forward_only.push(key.branch.clone());
                    }
                    checked.created.push(key);
                }
                Ok(None) => {}
                Err(refusal) => {
                    if worst.is_none_or(|w| push_severity(refusal) > push_severity(w)) {
                        worst = Some(refusal);
                    }
                }
            }
        }
        if let Some(refusal) = worst {
            return Err(refusal);
        }
        Ok(checked)
    }

    /// Why the branch `command` moves waits for a merge queue (R-053, R-055), if it does, and else the
    /// commit it moves, on its way. A command refused whatever is queued is asked nothing.
    fn update_waits(
        &self,
        repo: &AllowedRepo,
        command: &git::RefCommand,
        objects: &dyn ObjectRepo,
    ) -> Result<Option<OnItsWay>, Refusal> {
        let Some(branch) = command.name.strip_prefix("refs/heads/") else {
            return Ok(None);
        };
        if command.create || command.delete || branch.is_empty() || repo.protects(branch) {
            return Ok(None);
        }
        self.head_waits(repo, &command.old_id, || {
            objects.has_open_request(repo.kind, &repo.host, repo.port, &repo.path, branch)
                != Some(false)
        })
    }

    /// **Why a branch of `repo` is not moved from commit `oid`** (R-053, R-055): it is the head of a
    /// request in a merge queue, or the list of those does not read and the branch `has_a_request`.
    /// **Else no request is queued at it until the write is answered** ([`QueuedHeads::on_its_way`]).
    fn head_waits(
        &self,
        repo: &AllowedRepo,
        oid: &str,
        has_a_request: impl FnOnce() -> bool,
    ) -> Result<Option<OnItsWay>, Refusal> {
        let Some(queued) = self.queued.as_ref() else {
            return Ok(None);
        };
        // Before the list is asked: an enqueue after this is refused, and one before it is listed.
        let on_its_way = queued.on_its_way(&repo.host, repo.port, &repo.path, oid);
        match queued.waits_on_head(&repo.host, repo.port, &repo.path, oid) {
            Some(HeadWaits::Queued) => Err(Refusal::HeadQueued),
            Some(HeadWaits::QueueUnread) => Err(Refusal::HeadQueueUnread),
            Some(HeadWaits::Pressed) => Err(Refusal::HeadPressed),
            Some(HeadWaits::BeingGiven) => Err(Refusal::HeadBeingGiven),
            Some(HeadWaits::ListUnread) if has_a_request() => Err(Refusal::QueueListUnread),
            Some(HeadWaits::ListUnread) | None => Ok(Some(on_its_way)),
        }
    }

    /// One push command against the repo: the branch it makes or moves (if it does), with
    /// whether its update must be a fast-forward, or why it is refused: `waits`, for an update of a
    /// branch a merge queue holds ([`Self::update_waits`]).
    fn check_command(
        &self,
        repo: &AllowedRepo,
        command: &git::RefCommand,
        known: Option<&HashSet<String>>,
        own: &HashMap<(String, String, String), String>,
        waits: Option<Refusal>,
    ) -> Result<Option<(CreatedBranch, bool)>, Refusal> {
        let name = &command.name;
        if name.starts_with("refs/tags/") {
            return Err(Refusal::ReleaseOrTag);
        }
        let Some(branch) = name.strip_prefix("refs/heads/") else {
            return Err(Refusal::ProtectedRef);
        };
        if branch.is_empty() || repo.protects(branch) || command.delete {
            return Err(Refusal::ProtectedRef);
        }
        self.check_forge_rules(repo, branch)?;
        if command.create {
            let known = known.ok_or(Refusal::NoAdvertisement)?;
            // Exact, and case-folded too: a `Fix` beside a colleague's `fix` is not made.
            if known.iter().any(|b| b.eq_ignore_ascii_case(branch)) {
                return Err(Refusal::ProtectedRef);
            }
            // The forge no longer lists it, and the record may still name another chat (a merge
            // deleted its branch): the confirmed push would end that record, so it is not sent.
            if let (Some(held), Some(repo_id)) = (&self.held_names, repo.project_id)
                && let Some(why) = held(&repo.host, repo_id, branch)
            {
                return Err(match why {
                    NameHold::AnothersRecord => Refusal::AnothersBranchName,
                    NameHold::RecordUnread => Refusal::NameRecordUnread,
                    NameHold::ProjectIdUnread => Refusal::ProjectIdUnread,
                });
            }
            Ok(Some((
                CreatedBranch {
                    host: repo.host.clone(),
                    repo: repo.path.clone(),
                    repo_id: repo.project_id,
                    branch: branch.to_string(),
                    tip: command.new_id.clone(),
                    fast_forward_only: false,
                },
                false,
            )))
        } else if let Some(waits) = waits {
            Err(waits)
        } else {
            // **An update is let through only from the tip this chat last put on the branch**, read
            // now: a branch deleted and made again, pushed to by anyone else (another chat
            // through the route included), or never advertised to this chat has another tip.
            // Nothing here depends on an advertisement having been read.
            let tip = self.tip_in(own, repo, branch);
            match tip {
                Some(tip) if tip.tip.eq_ignore_ascii_case(&command.old_id) => Ok(Some((
                    CreatedBranch {
                        host: repo.host.clone(),
                        repo: repo.path.clone(),
                        repo_id: repo.project_id,
                        branch: branch.to_string(),
                        tip: command.new_id.clone(),
                        fast_forward_only: tip.fast_forward_only,
                    },
                    // Owned by the person's Allow or by a give: it was another's, so only forward
                    // (#7841, #10672).
                    tip.fast_forward_only,
                ))),
                // The chat owns it, but not at this tip: someone moved it since. Not the person's
                // to answer here; the chat fetches, or the person pushes.
                Some(_) => Err(Refusal::ProtectedRef),
                // No tip of this chat's: the branch has no owner here, or another's. Where the
                // app keeps the record (`tips`) and the repo has its forge id, the person can let
                // this chat push it ([`Self::unowned_updates`]).
                None if self.tips.is_some() && repo.project_id.is_some() => {
                    Err(Refusal::NotYourBranch)
                }
                None => Err(Refusal::ProtectedRef),
            }
        }
    }
}

impl ChatPolicy {
    /// Whether the forge's own rules leave `branch` of `repo` to a chat ([`ForgeRules`], #9296):
    /// `Ok` where no rule covers it, or where no source is wired.
    fn check_forge_rules(&self, repo: &AllowedRepo, branch: &str) -> Result<(), Refusal> {
        let Some(rules) = &self.forge_rules else {
            return Ok(());
        };
        match rules(&repo.host, &repo.path, branch) {
            Ok(false) => Ok(()),
            Ok(true) => Err(Refusal::ForgeProtected),
            Err(_) => Err(Refusal::ForgeRulesUnread(repo.kind)),
        }
    }

    /// The tip this chat last put on `branch`, from the record the push rule reads
    /// (`tips`, else the policy's own, which holds only branches the chat made).
    fn tip_in(
        &self,
        own: &HashMap<(String, String, String), String>,
        repo: &AllowedRepo,
        branch: &str,
    ) -> Option<OwnedTip> {
        match (&self.tips, repo.project_id) {
            (Some(tips), Some(repo_id)) => tips(&repo.host, repo_id, branch),
            (Some(_), None) => None,
            (None, _) => own
                .get(&(repo.host.clone(), repo.path.clone(), branch.to_string()))
                .map(|tip| OwnedTip {
                    tip: tip.clone(),
                    fast_forward_only: false,
                    given: false,
                }),
        }
    }

    /// **Whether this chat may write to a pull request's head** (update-branch, a GitLab rebase;
    /// #7526), by the record the push rule uses: the head is a branch of `repo` itself (not a
    /// fork's), it is not protected, the chat has a tip of its own on it, and that tip is the one
    /// the forge reports as the head now. Any other branch is somebody else's, whatever the pull
    /// request's base says, and the head moving since the chat pushed is refused as the push is.
    /// **A head the chat holds by the person's Allow is not written to here**: a rebase replaces
    /// its history, and only a push's own objects show a fast-forward (#7841).
    /// Whether `file`, a workflow's file name as a dispatch's path names it, is one a chat may
    /// dispatch in `repo` now: listed, compared exactly (GitHub's file names are case-sensitive),
    /// as [`DispatchableWorkflows`] answers at this very dispatch (#8381).
    fn dispatches(&self, repo: &AllowedRepo, file: &str) -> bool {
        self.dispatchable.as_ref().is_some_and(|listed| {
            listed(&repo.host, &repo.path.to_ascii_lowercase())
                .iter()
                .any(|f| f == file)
        })
    }

    /// Whether the chat may write to `head` in the form `write`, noting in `noted` the
    /// refusal of a head the forge's own rules keep
    /// ([`Refusal::ForgeProtected`] or [`Refusal::ForgeRulesUnread`], #9296) or a merge queue holds
    /// ([`Self::head_waits`]), so the chat is told that rather than that the branch is not its own.
    fn owns_head_noting(
        &self,
        repo: &AllowedRepo,
        head: &PullHead,
        write: HeadWrite,
        noted: &Noted,
    ) -> bool {
        if !head.repo.eq_ignore_ascii_case(&repo.path) || repo.protects(&head.branch) {
            return false;
        }
        // A write moves the head (#9296); opening a pull request from it moves nothing.
        let opening = matches!(write, HeadWrite::Open | HeadWrite::OpenToDelete);
        if !opening && let Err(refusal) = self.check_forge_rules(repo, &head.branch) {
            noted.refusal.set(Some(refusal));
            return false;
        }
        // Opening a pull request reads only who owns the branch (#7848); every other write is to
        // the forge's tip, which must be known.
        if head.oid.is_empty() && !opening {
            return false;
        }
        if matches!(write, HeadWrite::Merge | HeadWrite::Rebase) {
            match self.head_waits(repo, &head.oid, || true) {
                Ok(moves) => noted.on_its_way.borrow_mut().extend(moves),
                Err(waits) => {
                    noted.refusal.set(Some(waits));
                    return false;
                }
            }
        }
        let recorded = {
            let own = self
                .own_branches
                .lock()
                .unwrap_or_else(PoisonError::into_inner);
            self.tip_in(&own, repo, &head.branch)
        };
        match recorded {
            Some(tip) => match write {
                // The record names this chat the owner, by its own push or the person's Allow.
                HeadWrite::Open => true,
                // A delete would drop an Allow's fast-forward-only marker: its own push only.
                HeadWrite::OpenToDelete => {
                    !tip.only_allowed() && !self.a_chat_below_pushed(repo, head)
                }
                HeadWrite::Merge | HeadWrite::Run => {
                    !tip.only_allowed() && tip.tip.eq_ignore_ascii_case(&head.oid)
                }
                // It replaces the head's history, which a branch held by a give keeps too.
                HeadWrite::Rebase => {
                    !tip.fast_forward_only && tip.tip.eq_ignore_ascii_case(&head.oid)
                }
            },
            // No tip of the chat's on it: a branch the person pushed for the chat, held in a
            // branch folder of the chat's own at the forge's very tip (#8356). Never a head the
            // chat holds by the person's Allow, which the arm above keeps. The operator's ruling
            // of 2026-11-30 accepts this rule with exactly its checks: the exact commit, a folder
            // the chat claims, no other chat recorded as the branch's owner, and never a
            // protected, default or forked head. The claim is in the workspace's piece log, which
            // an unsandboxed chat could write; that residue was ruled acceptable with them. Only
            // the merge form: a rebase would rewrite the commits the person pushed.
            // The same rule opens a pull request from such a head (#7848), at the forge's tip.
            None if !matches!(write, HeadWrite::Merge | HeadWrite::Run | HeadWrite::Open)
                || head.oid.is_empty() =>
            {
                false
            }
            None => match (&self.held, repo.project_id) {
                (Some(held), Some(repo_id)) => held(&repo.host, repo_id, &head.branch, &head.oid),
                _ => false,
            },
        }
    }

    /// Whether a chat below this one, ended or not, pushed `head`, as a merge that may delete it is
    /// asked (#10670). A head whose tip is not known counts as pushed by one, and so does one the
    /// chat's standing to is not known to be its own (#11202): the record of pushes, or of a
    /// dispatch, does not read, though the tip a push reads is the chat's.
    fn a_chat_below_pushed(&self, repo: &AllowedRepo, head: &PullHead) -> bool {
        if self.standing.is_none() {
            return false;
        }
        if head.oid.is_empty() {
            return true;
        }
        let at = self.standing_on(repo, head);
        !matches!(at.standing, Standing::Own(_)) || at.below.is_some()
    }
}

/// What [`ChatPolicy::check_push`] answers for a push it lets through.
#[derive(Debug, Default)]
struct CheckedPush {
    /// The branches it makes and moves.
    created: Vec<CreatedBranch>,
    /// Those of them whose update must be a fast-forward of the forge's tip.
    fast_forward_only: Vec<String>,
    /// The commits it moves its branches from, on their way.
    on_its_way: Vec<OnItsWay>,
}

/// One branch of a push whose update the chat is refused for having no tip of its own on it
/// ([`Refusal::NotYourBranch`]): what the ask in the window names, and what its Allow records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotYours {
    pub host: String,
    /// The lower-case repo path.
    pub repo: String,
    /// The forge's numeric id of the repo: the record's key.
    pub repo_id: u64,
    pub branch: String,
}

impl ChatPolicy {
    /// **The branches a push is refused for** ([`Refusal::NotYourBranch`]): each update, in a
    /// push to one of the chat's repos, of a branch that is not protected and that the chat has no
    /// tip of its own on. Read the way [`Self::decide`] reads the push, from the request alone and
    /// nothing a chat can add: a protected or default branch, a deploy or pages branch, a delete,
    /// a tag, a branch the chat owns at another tip and a branch made are never in it, so none of
    /// them raises an ask. Each branch once.
    pub fn unowned_updates(&self, head: &RequestHead, body: &[u8]) -> Vec<NotYours> {
        let (Some(method), Ok(host), Ok(target), Some(tips)) = (
            request::method(head),
            request::host(head),
            request::parse_target(&head.target),
            &self.tips,
        ) else {
            return Vec::new();
        };
        let candidates: Vec<&AllowedRepo> = self
            .repos
            .iter()
            .filter(|r| r.serves(&host, head.port))
            .collect();
        let Some(first) = candidates.first() else {
            return Vec::new();
        };
        let kind = first.kind;
        let Some((repo_segments, GitOp::ReceivePack)) =
            git::classify(method, &target.segments, &target)
        else {
            return Vec::new();
        };
        let Ok(path) = normalise_repo_path(kind, &repo_segments.join("/")) else {
            return Vec::new();
        };
        let Some(repo) = candidates
            .iter()
            .filter(|r| r.kind == kind)
            .find(|r| r.path == path)
        else {
            return Vec::new();
        };
        let (Some(repo_id), Ok(pushed)) = (repo.project_id, git::pushed_commands(body)) else {
            return Vec::new();
        };
        let advertised = self
            .advertised
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        // A branch the repo does not list is not one to ask about: an invented name raises
        // nothing, and the push is refused as it was.
        let Some(listed) = advertised.get(&(repo.host.clone(), repo.path.clone())) else {
            return Vec::new();
        };
        let mut out: Vec<NotYours> = Vec::new();
        for command in &pushed.commands {
            let Some(branch) = command.name.strip_prefix("refs/heads/") else {
                continue;
            };
            if command.create
                || command.delete
                || branch.is_empty()
                || repo.protects(branch)
                || !listed.contains(branch)
                || !is_askable_branch(branch)
                || tips(&repo.host, repo_id, branch).is_some()
                || out.iter().any(|one| one.branch == branch)
            {
                continue;
            }
            out.push(NotYours {
                host: repo.host.clone(),
                repo: repo.path.clone(),
                repo_id,
                branch: branch.to_owned(),
            });
        }
        out
    }
}

/// Whether a branch name a chat sent may be said in an ask: the base branch rule
/// ([`crate::mergehold::Base`]), and printable ASCII only, so a name cannot dress up the ask.
fn is_askable_branch(branch: &str) -> bool {
    crate::mergehold::Base::try_from(branch).is_ok() && branch.bytes().all(|b| b.is_ascii_graphic())
}

/// How severe a push command's refusal is; a push is refused as its most severe. A tag is the
/// least (an act the person could be asked about), a missing advertisement next, and any
/// protected, deleted or non-branch ref the most.
fn push_severity(refusal: Refusal) -> u8 {
    match refusal {
        // The only one the person may answer, so it is only ever the refusal of a push whose
        // every other command is fine: any other refusal in the push is the push's.
        Refusal::NotYourBranch => 0,
        Refusal::ReleaseOrTag => 1,
        Refusal::NoAdvertisement
        | Refusal::AnothersBranchName
        | Refusal::NameRecordUnread
        | Refusal::ProjectIdUnread
        | Refusal::ForgeRulesUnread(_) => 2,
        _ => 3,
    }
}

fn allowed(
    repo: &AllowedRepo,
    class: Class,
    surface: Surface,
    segments: &[String],
    target: &Target,
) -> Allowed {
    Allowed {
        kind: repo.kind,
        host: repo.host.clone(),
        port: repo.port,
        repo_id: repo.project_id,
        repo: repo.path.clone(),
        class,
        upstream: upstream(repo, surface, segments, target),
        canonical_body: None,
        canonical_media: None,
        created: Vec::new(),
        fast_forward_only: Vec::new(),
        on_its_way: Vec::new(),
        surface,
        touched: Vec::new(),
    }
}

/// A public read of a repo that is not the chat's, sent to the host of the chat's own repos.
fn public(host_of: &AllowedRepo, class: Class, segments: &[String], target: &Target) -> Allowed {
    Allowed {
        kind: host_of.kind,
        host: host_of.host.clone(),
        port: host_of.port,
        repo_id: None,
        repo: String::new(),
        class,
        upstream: upstream(host_of, Surface::Anonymous, segments, target),
        canonical_body: None,
        canonical_media: None,
        created: Vec::new(),
        fast_forward_only: Vec::new(),
        on_its_way: Vec::new(),
        surface: Surface::Anonymous,
        touched: Vec::new(),
    }
}

/// The address to send a request to: the recorded repo's own host (its API host for the API), its
/// port, and the path and query as the policy read them, encoded again. A repo's name keeps the
/// case the chat wrote: both forges fold it themselves.
fn upstream(repo: &AllowedRepo, surface: Surface, segments: &[String], target: &Target) -> String {
    use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, utf8_percent_encode};
    const KEEP: &AsciiSet = &NON_ALPHANUMERIC
        .remove(b'-')
        .remove(b'.')
        .remove(b'_')
        .remove(b'~');
    let host = match surface {
        Surface::Api => repo.api_host(),
        Surface::Git | Surface::Anonymous => &repo.host,
    };
    let mut url = format!("https://{host}");
    if repo.port != 443 {
        url.push_str(&format!(":{}", repo.port));
    }
    if segments.is_empty() {
        url.push('/');
    }
    for segment in segments {
        url.push('/');
        url.extend(utf8_percent_encode(segment, KEEP));
    }
    // `render_html` is never sent on: where a route lets it by (GitLab's reads), the forge is not
    // asked to render references into the answer.
    let sent: Vec<&(String, String)> = target
        .query
        .iter()
        .filter(|(k, _)| !k.eq_ignore_ascii_case("render_html"))
        .collect();
    if !sent.is_empty() {
        let mut query = url::form_urlencoded::Serializer::new(String::new());
        for (k, v) in sent {
            query.append_pair(k, v);
        }
        url.push('?');
        url.push_str(&query.finish());
    }
    url
}

/// Whether `repo` is the project a REST path names. GitLab's may be its numeric id.
fn repo_matches(repo: &AllowedRepo, named: &RestRepo) -> bool {
    match named {
        RestRepo::Path(path) => repo.path == *path,
        RestRepo::Id(id) => repo.project_id == Some(*id),
    }
}

enum RestRepo {
    Path(String),
    Id(u64),
}

/// The repo a REST path names and what follows it, if `segments` is a REST path of this forge.
/// `Ok(None)` is: not a REST path, so it may be a git one.
#[allow(clippy::type_complexity)]
fn rest_path(
    kind: Kind,
    on_api_host: bool,
    host: &str,
    segments: &[String],
) -> Result<Option<(RestRepo, Vec<String>)>, Refusal> {
    let strs: Vec<&str> = segments.iter().map(String::as_str).collect();
    match (kind, strs.as_slice()) {
        // api.github.com/repos/{owner}/{repo}/…
        (Kind::GitHub, ["repos", owner, repo, ..]) if on_api_host => {
            let path = github_path(owner, repo)?;
            Ok(Some((RestRepo::Path(path), segments[3..].to_vec())))
        }
        // api.github.com/repositories/{id}/…: the same repo by its numeric id, the form GitHub's
        // own `Link` header names the next page by (#7958). Read as `/repos/{owner}/{repo}/…`.
        (Kind::GitHub, ["repositories", id, ..]) if on_api_host => {
            Ok(Some((github_id(id)?, segments[2..].to_vec())))
        }
        (Kind::GitHub, _) if on_api_host => Err(Refusal::NotOnList),
        // GHES: {host}/api/v3/repos/{owner}/{repo}/…
        (Kind::GitHub, ["api", "v3", "repos", owner, repo, ..]) if host != "github.com" => {
            let path = github_path(owner, repo)?;
            Ok(Some((RestRepo::Path(path), segments[5..].to_vec())))
        }
        (Kind::GitHub, ["api", "v3", "repositories", id, ..]) if host != "github.com" => {
            Ok(Some((github_id(id)?, segments[4..].to_vec())))
        }
        (Kind::GitHub, ["api", "v3", ..]) if host != "github.com" => Err(Refusal::NotOnList),
        // GitLab: {host}/api/v4/projects/{id}/…
        (Kind::GitLab, ["api", "v4", "projects", id, ..]) => {
            let rest = segments[4..].to_vec();
            if !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()) {
                return id
                    .parse::<u64>()
                    .map(|n| Some((RestRepo::Id(n), rest)))
                    .map_err(|_| Refusal::OtherRepo);
            }
            // `.git` is not part of an API project path: `proj.git` is another project.
            if id.to_ascii_lowercase().ends_with(".git") {
                return Err(Refusal::OtherRepo);
            }
            let path = normalise_repo_path(Kind::GitLab, id).map_err(|_| Refusal::OtherRepo)?;
            Ok(Some((RestRepo::Path(path), rest)))
        }
        (Kind::GitLab, ["api", ..]) => Err(Refusal::NotOnList),
        _ => Ok(None),
    }
}

/// A GitHub repo's numeric id as a REST path names it: digits only, in the one spelling GitHub
/// writes (no leading zero), else no repo of the chat's. It matches only the id the forge's own
/// read recorded ([`AllowedRepo::forge_id`]).
fn github_id(id: &str) -> Result<RestRepo, Refusal> {
    if id.is_empty() || id.starts_with('0') || !id.bytes().all(|b| b.is_ascii_digit()) {
        return Err(Refusal::OtherRepo);
    }
    id.parse::<u64>()
        .map(RestRepo::Id)
        .map_err(|_| Refusal::OtherRepo)
}

fn github_path(owner: &str, repo: &str) -> Result<String, Refusal> {
    // `.git` is not part of an API repo name: `repo.git` is another repo.
    if repo.to_ascii_lowercase().ends_with(".git") || owner.contains('/') || repo.contains('/') {
        return Err(Refusal::OtherRepo);
    }
    normalise_repo_path(Kind::GitHub, &format!("{owner}/{repo}")).map_err(|_| Refusal::OtherRepo)
}

/// The repos of one chat on one host, as [`crate::heldact::Recorded`].
pub(super) struct RecordedRepos(Vec<AllowedRepo>);

impl crate::heldact::Recorded for RecordedRepos {
    fn resolve(&self, kind: crate::forge::Kind, id: &str) -> Option<crate::mergehold::Repo> {
        let kind = match kind {
            crate::forge::Kind::GitHub => Kind::GitHub,
            crate::forge::Kind::GitLab => Kind::GitLab,
        };
        let wanted = id.to_ascii_lowercase();
        // A GitHub id in the one spelling its REST path is read in ([`github_id`]).
        let github_id = match github_id(id) {
            Ok(RestRepo::Id(n)) => Some(n),
            _ => None,
        };
        self.0
            .iter()
            .find(|r| {
                r.kind == kind
                    && (r.path == wanted
                        || (kind == Kind::GitLab
                            && id.parse::<u64>().is_ok_and(|n| r.project_id == Some(n)))
                        || (kind == Kind::GitHub
                            && github_id.is_some_and(|n| r.project_id == Some(n))))
            })
            .and_then(|r| crate::mergehold::Repo::try_from(r.path.clone()).ok())
    }

    fn holds(&self, repo: &crate::mergehold::Repo) -> bool {
        self.0
            .iter()
            .any(|r| r.path.eq_ignore_ascii_case(repo.as_str()))
    }
}

/// **A GraphQL merge or enqueue the merge routes would carry, refused where it does not pin its
/// head** ([`graphql::merges_unpinned`]). The pin is read from the body the forge is sent, its
/// canonical re-serialisation, never the chat's own bytes (#8716): the bytes checked are the bytes
/// sent. A carried mutation with no body to read has no pin.
fn refuse_unpinned(decided: Decision) -> Decision {
    if let Decision::Allow(allowed) = &decided
        && matches!(allowed.class, Class::GraphqlMutation(_))
        && graphql::merges_unpinned(
            allowed.kind,
            allowed.canonical_body.as_deref().unwrap_or_default(),
        )
    {
        return Decision::Refuse(Refusal::Merge);
    }
    decided
}

#[cfg(test)]
mod tests {
    use super::{
        Allowed, Class, Decision, Kind, Refusal, Surface, follows_gitlab_ci_storage,
        is_ci_storage_host, is_gitlab_ci_storage, refuse_unpinned,
    };

    const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";

    fn merge_document(pin: Option<&str>) -> Vec<u8> {
        let mut input = serde_json::json!({ "pullRequestId": "PR_kwDO_7" });
        if let Some(pin) = pin {
            input["expectedHeadOid"] = pin.into();
        }
        serde_json::to_vec(&serde_json::json!({
            "query": "mutation($input:MergePullRequestInput!){mergePullRequest(input: $input){clientMutationId}}",
            "variables": { "input": input },
        }))
        .expect("json")
    }

    fn carried(sent: Option<Vec<u8>>) -> Decision {
        Decision::Allow(Allowed {
            kind: Kind::GitHub,
            host: "api.github.com".to_owned(),
            port: 443,
            repo_id: Some(1),
            repo: "acme/app".to_owned(),
            class: Class::GraphqlMutation("mergePullRequest".to_owned()),
            upstream: "https://api.github.com/graphql".to_owned(),
            canonical_body: sent,
            canonical_media: Some("application/json".to_owned()),
            created: Vec::new(),
            fast_forward_only: Vec::new(),
            on_its_way: Vec::new(),
            surface: Surface::Api,
            touched: Vec::new(),
        })
    }

    /// **The pin is read from the bytes the forge is sent** (#8716), never from the chat's own.
    #[test]
    fn a_merge_is_judged_by_the_body_it_sends() {
        let pinned = merge_document(Some(HEAD));
        let unpinned = merge_document(None);
        assert_eq!(
            refuse_unpinned(carried(Some(unpinned))),
            Decision::Refuse(Refusal::Merge),
            "an unpinned merge is sent"
        );
        assert_eq!(
            refuse_unpinned(carried(None)),
            Decision::Refuse(Refusal::Merge),
            "nothing to read is no pin"
        );
        assert_eq!(
            refuse_unpinned(carried(Some(pinned.clone()))),
            carried(Some(pinned)),
            "a pinned merge is sent"
        );
    }

    fn chat_on(repos: &[(Kind, &str, u16)]) -> super::ChatPolicy {
        super::ChatPolicy::new(
            repos
                .iter()
                .map(|(kind, host, port)| {
                    super::AllowedRepo::new(*kind, host, *port, "acme/app", "main").expect("repo")
                })
                .collect(),
        )
    }

    /// #7689: a portless `Host` on the plain door means 443 only for a GitHub API host the chat
    /// has a repo on at 443, in any case: github.com's `api.github.com`, or a GHES's own host.
    #[test]
    fn only_a_github_api_host_on_443_is_read_without_a_port() {
        let dotcom = chat_on(&[(Kind::GitHub, "github.com", 443)]);
        assert!(dotcom.is_github_api_host("api.github.com"));
        assert!(dotcom.is_github_api_host("API.GitHub.com"));
        assert!(
            !dotcom.is_github_api_host("github.com"),
            "git's host, not the API's"
        );
        assert!(!dotcom.is_github_api_host("api.github.com.evil.example"));
        let ghes = chat_on(&[(Kind::GitHub, "ghe.corp.example", 443)]);
        assert!(ghes.is_github_api_host("ghe.corp.example"));
        assert!(ghes.is_github_api_host("GHE.Corp.Example"));
        assert!(!ghes.is_github_api_host("api.github.com"));
        let ghes_8443 = chat_on(&[(Kind::GitHub, "ghe.corp.example", 8443)]);
        assert!(
            !ghes_8443.is_github_api_host("ghe.corp.example"),
            "a GHES on another port is never reached without its port"
        );
        let gitlab = chat_on(&[(Kind::GitLab, "gitlab.com", 443)]);
        assert!(!gitlab.is_github_api_host("gitlab.com"));
    }

    /// #7689: the plain door is `gh`'s alone, so only a place one of the chat's GitHub repos is
    /// served at is carried there, in any case and at its own port.
    #[test]
    fn the_plain_door_reads_only_the_chats_github_places() {
        let both = chat_on(&[
            (Kind::GitHub, "github.com", 443),
            (Kind::GitLab, "gitlab.com", 443),
            (Kind::GitHub, "ghe.corp.example", 8443),
        ]);
        for (host, port) in [
            ("api.github.com", 443),
            ("github.com", 443),
            ("API.GITHUB.COM", 443),
            ("ghe.corp.example", 8443),
        ] {
            assert!(both.is_github_place(host, port), "{host}:{port}");
        }
        for (host, port) in [
            ("gitlab.com", 443),
            ("GitLab.com", 443),
            ("api.github.com", 80),
            ("ghe.corp.example", 443),
            ("evil.example", 443),
        ] {
            assert!(!both.is_github_place(host, port), "{host}:{port}");
        }
    }

    #[test]
    fn gitlab_com_artifact_storage_is_named_exactly() {
        for (host, path) in [
            (
                "storage.googleapis.com",
                "/gitlab-gprd-artifacts/ab/cd/x.zip",
            ),
            ("storage.googleapis.com", "/gitlab-gprd-artifacts/x"),
        ] {
            assert!(is_gitlab_ci_storage(host, path), "{host}{path}");
        }
        for (host, path) in [
            ("storage.googleapis.com", "/"),
            ("storage.googleapis.com", "/gitlab-gprd-artifacts"),
            ("storage.googleapis.com", "/gitlab-gprd-artifacts/"),
            ("storage.googleapis.com", "/gitlab-gprd-artifacts-evil/x"),
            ("storage.googleapis.com", "/attacker-bucket/x"),
            ("storage.googleapis.com", "/other/gitlab-gprd-artifacts/x"),
            ("gitlab-gprd-artifacts.storage.googleapis.com", "/x"),
            (
                "storage.googleapis.com.evil.example",
                "/gitlab-gprd-artifacts/x",
            ),
            ("evilstorage.googleapis.com", "/gitlab-gprd-artifacts/x"),
            (
                "pipelines.actions.githubusercontent.com",
                "/gitlab-gprd-artifacts/x",
            ),
        ] {
            assert!(!is_gitlab_ci_storage(host, path), "{host}{path}");
        }
    }

    /// G9b-I: an instance's redirect is followed to the one host the project named for it, and
    /// gitlab.com's to its bucket; nothing else is guessed.
    #[test]
    fn a_gitlab_redirect_is_followed_only_to_the_bucket_or_the_host_named_for_that_instance() {
        let bucket = ("storage.googleapis.com", "/gitlab-gprd-artifacts/x");
        assert!(follows_gitlab_ci_storage(
            "gitlab.com",
            None,
            bucket.0,
            bucket.1
        ));
        // A self-managed instance does not follow gitlab.com's bucket, named or not.
        assert!(!follows_gitlab_ci_storage(
            "git.corp.example",
            None,
            bucket.0,
            bucket.1
        ));
        let named = Some("objects.corp.example");
        for host in ["objects.corp.example", "Objects.Corp.Example"] {
            assert!(
                follows_gitlab_ci_storage("git.corp.example", named, host, "/b/x"),
                "{host}"
            );
        }
        for host in [
            "corp.example",
            "evil.objects.corp.example",
            "objects.corp.example.evil.example",
            "storage.googleapis.com",
        ] {
            assert!(
                !follows_gitlab_ci_storage("git.corp.example", named, host, "/b/x"),
                "{host}"
            );
        }
        // Unnamed, or named empty: nothing is followed.
        for named in [None, Some("")] {
            assert!(!follows_gitlab_ci_storage(
                "git.corp.example",
                named,
                "objects.corp.example",
                "/b/x"
            ));
        }
    }

    #[test]
    fn actions_log_and_artifact_storage_is_named_exactly() {
        for host in [
            "pipelines.actions.githubusercontent.com",
            "results-receiver.actions.githubusercontent.com",
            "productionresultssa0.blob.core.windows.net",
            "productionresultssa19.blob.core.windows.net",
        ] {
            assert!(is_ci_storage_host(host), "{host}");
        }
        for host in [
            "actions.githubusercontent.com",
            "a.b.actions.githubusercontent.com",
            "-x.actions.githubusercontent.com",
            "token.actions.githubusercontent.com",
            "vstoken.actions.githubusercontent.com",
            "productionresultssa123456.blob.core.windows.net",
            "pipelines.actions.githubusercontent.com.evil.example",
            "evilactions.githubusercontent.com",
            "productionresultssa.blob.core.windows.net",
            "productionresultssa1a.blob.core.windows.net",
            "attacker.blob.core.windows.net",
            "blob.core.windows.net",
            "productionresultssa1.blob.core.windows.net.evil.example",
            "raw.githubusercontent.com",
        ] {
            assert!(!is_ci_storage_host(host), "{host}");
        }
    }
}
