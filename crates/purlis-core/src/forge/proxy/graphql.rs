// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's GraphQL document, read as a syntax tree and decided by what it would do.
//!
//! GraphQL has one URL, so the path says nothing about the repo: the document does. This reads
//! every operation in it and refuses the whole request if any one of them is not allowed:
//!
//! - **a subscription** is refused;
//! - **a mutation** must be on [`mutation_allowed`], and **every id in its input must be tied to
//!   an allowed repo**: a `repositoryId` the chat's repo is known by, a `projectPath` that is its
//!   path, or an object id the [`ObjectRepo`] places in it **as a node of the type its argument
//!   takes** ([`takes`]; a `pullRequestId` given an issue is refused, #9100). A mutation naming
//!   nothing it can be tied to is refused. A mutation not on the list is [`Refusal::GraphqlUnknownMutation`], unless
//!   its name says what it is (a merge, a ruleset, a release…), when the refusal says that;
//! - **a query** may start only at the fields in [`root_allowed`], and `repository(owner:, name:)`
//!   (GitHub) or `project(fullPath:)` (GitLab) must name an allowed repo. **Every selected field
//!   on every type is checked against that type's table** ([`super::schema`]): a field that is not
//!   on it is refused, however deep, through fragments too (each spread is read where it is used,
//!   as the type it is spread on). `node(id:)` and `nodes(ids:)` are allowed, and only for ids
//!   the proxy can tie to one of the chat's repos, and then only as the types the tables name.
//!   GitLab's reads of one object by its global id (`issue(id:)`, `mergeRequest(id:)`,
//!   `note(id:)`, `milestone(id:)`; [`gitlab_object_root`]) are allowed the same way: the id,
//!   their one argument, must be placed in one of the chat's projects as the type the root
//!   returns (G9b-B, row 64 of the GitLab gap census). A
//!   variable's value is read from the request's `variables`; a variable with no value is
//!   refused.
//!
//! Where the tables stop is where the list is kept (ADR 0128 Open item 6): a field GitHub adds
//! tomorrow is refused until it is read and added, as [`Refusal::GraphqlFieldNotCarried`];
//! [`Refusal::GraphqlOtherRepo`] is said only where another repo is involved ([`REACHES_OUT`]),
//! and a document whose shape is not one, or that gives a key twice, is [`Refusal::GraphqlParse`].
//! Writes cannot walk out of the repo at all: every mutation is tied to an allowed repo, and what
//! it asks back is read like any query.

use std::collections::HashMap;

use graphql_parser::query::{
    Definition, Document, Field, FragmentDefinition, OperationDefinition, Selection, SelectionSet,
    Type, TypeCondition, Value, VariableDefinition,
};
use serde_json::Value as Json;

use super::commands;
use super::policy::{
    Class, HeadWrite, MergedHead, ObjectRepo, OwnsHead, PullRef, Refusal, SearchRef, Unanswered,
};
use super::repo::{AllowedRepo, Kind, normalise_repo_path};
use super::rest;
use super::schema::{self, Ty};

/// How deep a selection (fragments included) may go. A document deeper than a person writes by
/// hand, or one whose fragments spread each other, is refused.
const MAX_DEPTH: usize = 16;

/// The largest document read.
const MAX_BODY: usize = 1 << 20;

/// Whether `graphql-parser` 0.4.1 could panic reading `query` (#7589, #7596).
///
/// Its `unquote_block_string` (`common.rs`) takes `str::lines()` of a block string, sets the
/// common indent to the least byte length of leading whitespace (`trim_start`, so
/// `char::is_whitespace`) over every non-blank line after the first, and then cuts every line
/// after the first, blank ones too, at `&line[common_indent..]`. That cut panics when it lands
/// inside a character. If every line's leading whitespace is ASCII, `common_indent` is a count of
/// ASCII bytes that each non-blank line starts with (it is the least of them) and a blank line
/// too short for it is not cut, so the cut is always on a boundary. A panic therefore needs a
/// line whose leading whitespace holds a non-ASCII character. The block string's lines are lines
/// of the query (`lines()` and `split('\n')` cut alike; a lone `\r` is whitespace and a
/// trailing `\r` is dropped by `lines()`, neither of which changes a line's leading whitespace),
/// so this reads every line of the whole query: it also refuses a non-ASCII indent outside any
/// block string, which no chat writes, and the first line of a block string, which the parser
/// never cuts, in exchange for needing no tokenizer of its own.
fn could_panic_the_parser(query: &str) -> bool {
    query.contains("\"\"\"")
        && query.split('\n').any(|line| {
            line.chars()
                .take_while(|c| c.is_whitespace())
                .any(|c| !c.is_ascii())
        })
}

/// The document `query` is, or none when it is not one the parser reads or could panic on. A
/// shipped build aborts on any panic before it unwinds ([`crate::panicend::fatal`]), so the
/// panic is never raised: such a query is refused before the parser sees it. The `catch_unwind`
/// is a second line for debug and test builds only, which unwind.
fn parse(query: &str) -> Option<Document<'_, String>> {
    if could_panic_the_parser(query) {
        return None;
    }
    std::panic::catch_unwind(|| graphql_parser::query::parse_query::<String>(query))
        .ok()?
        .ok()
}

/// What a value resolved to.
#[derive(Debug, Clone)]
enum Val {
    Str(String),
    List(Vec<Val>),
    Obj(Vec<(String, Val)>),
    /// `null`, given or written.
    Null,
    /// `true` or `false`, given or written.
    Bool(bool),
    /// An enum value written in the document (`CLOSED`); given in variables, an enum is a string.
    Enum(String),
    Other,
}

fn from_json(json: &Json) -> Val {
    match json {
        Json::String(s) => Val::Str(s.clone()),
        Json::Array(items) => Val::List(items.iter().map(from_json).collect()),
        Json::Object(map) => Val::Obj(map.iter().map(|(k, v)| (k.clone(), from_json(v))).collect()),
        Json::Null => Val::Null,
        Json::Bool(b) => Val::Bool(*b),
        _ => Val::Other,
    }
}

/// The values a document's variables have: the request's, then each definition's default
/// ([`defaults`]).
struct Vars<'a> {
    given: &'a serde_json::Map<String, Json>,
    defaults: Vec<(String, Value<'a, String>)>,
}

impl Vars<'_> {
    fn resolve(&self, value: &Value<'_, String>) -> Result<Val, ()> {
        Ok(match value {
            Value::Variable(name) => match self.given.get(name) {
                Some(json) => from_json(json),
                None => {
                    let default = self.defaults.iter().find(|(n, _)| n == name).ok_or(())?;
                    self.resolve(&default.1)?
                }
            },
            Value::String(s) => Val::Str(s.clone()),
            Value::List(items) => Val::List(
                items
                    .iter()
                    .map(|v| self.resolve(v))
                    .collect::<Result<_, _>>()?,
            ),
            Value::Object(map) => Val::Obj(
                map.iter()
                    .map(|(k, v)| Ok((k.clone(), self.resolve(v)?)))
                    .collect::<Result<_, ()>>()?,
            ),
            Value::Null => Val::Null,
            Value::Boolean(b) => Val::Bool(*b),
            Value::Enum(name) => Val::Enum(name.clone()),
            _ => Val::Other,
        })
    }
}

/// **A request's document and its variables**, as every reader of a GraphQL body here reads them
/// ([`decide`], [`merges_unpinned`], [`mutation_arguments`], [`merged_head`]): `None` where the
/// body is not one JSON object whose `query` is a string and whose `variables` are an object or
/// `null`, or where it gives a key twice (#8418), anywhere in its JSON
/// ([`commands::strict_json`]: `serde_json` keeps the last of two, and the forge may read the
/// first) or in its document ([`gives_a_key_twice`]). Each reader reads the same request, so none
/// can be told a value another does not see.
fn read_request(body: &[u8]) -> Option<(String, serde_json::Map<String, Json>)> {
    let Json::Object(mut object) = commands::strict_json(body)? else {
        return None;
    };
    let Some(Json::String(query)) = object.remove("query") else {
        return None;
    };
    let given = match object.remove("variables") {
        None | Some(Json::Null) => serde_json::Map::new(),
        Some(Json::Object(map)) => map,
        Some(_) => return None,
    };
    (!gives_a_key_twice(&query)).then_some((query, given))
}

/// The mutations a chat may make, per forge. Everything else is refused.
pub(super) fn mutation_allowed(kind: Kind, name: &str) -> bool {
    // The mutations that take only label ids (`addLabelsToLabelable`, `mergeRequestSetLabels`,
    // `issueSetLabels`…) are not on the list: the proxy cannot read a label's name from its id.
    // Nor is `requestReviews` (part of #7795): the route places no user or team id, so the form
    // it could check named no one, and with `union` absent or false that clears the requested
    // set. REST's `POST pulls/{n}/requested_reviewers` adds, and is the way.
    const GITHUB: &[&str] = &[
        "createPullRequest",
        "updatePullRequest",
        "closePullRequest",
        "reopenPullRequest",
        "markPullRequestReadyForReview",
        "convertPullRequestToDraft",
        "updatePullRequestBranch",
        "addComment",
        "updateIssueComment",
        "addPullRequestReviewComment",
        "addPullRequestReviewThread",
        "addPullRequestReviewThreadReply",
        "resolveReviewThread",
        "unresolveReviewThread",
        "createIssue",
        "updateIssue",
        "closeIssue",
        "reopenIssue",
    ];
    const GITLAB: &[&str] = &[
        "mergeRequestCreate",
        "mergeRequestUpdate",
        "mergeRequestSetDraft",
        "mergeRequestSetAssignees",
        // G9b-F (rows 19 and 35): read by [`check_merge_request_set`].
        "mergeRequestSetReviewers",
        "mergeRequestSetMilestone",
        "createNote",
        "updateNote",
        "createDiffNote",
        "createDiscussion",
        "discussionToggleResolve",
        "createIssue",
        "updateIssue",
    ];
    match kind {
        Kind::GitHub => GITHUB.contains(&name),
        Kind::GitLab => GITLAB.contains(&name),
    }
}

/// The mutations that merge, which `guards.merge` = `log` or `off` puts on the list: a merge, auto
/// merge on or off, and the merge queue on or off. `mergeBranch` merges with no pull request and
/// stays refused.
pub(super) fn merge_mutation(kind: Kind, name: &str) -> bool {
    match kind {
        Kind::GitHub => matches!(
            name,
            "mergePullRequest"
                | "enablePullRequestAutoMerge"
                | "disablePullRequestAutoMerge"
                | "enqueuePullRequest"
                | "dequeuePullRequest"
        ),
        Kind::GitLab => name == "mergeRequestAccept",
    }
}

/// **The act a merge mutation asks for**, which the person's press performs (#7543): a merge
/// now or a place in the merge queue. Each is held as the act it names and never as another: the
/// press of an enqueue enqueues and never merges. Auto-merge is refused and never held
/// ([`unheld_merge_said`]), and undoing one (`disablePullRequestAutoMerge`,
/// `dequeuePullRequest`) is never held.
pub(super) fn merge_act(kind: Kind, name: &str) -> Option<crate::mergehold::LandAs> {
    use crate::mergehold::LandAs;
    match (kind, name) {
        (Kind::GitHub, "mergePullRequest") | (Kind::GitLab, "mergeRequestAccept") => {
            Some(LandAs::Merge)
        }
        (Kind::GitHub, "enqueuePullRequest") => Some(LandAs::Enqueue),
        _ => None,
    }
}

/// **Whether a commit id reads as a whole one**: 40 hex digits (SHA-1) or 64 (SHA-256) (#8716).
/// `HEAD` or a branch name is no pin: the forge would read it as whatever it names then. Nor is
/// a shorter prefix: it could only fail at the forge, or match whichever commit it prefixes.
pub(super) fn is_commit_id(text: &str) -> bool {
    matches!(text.len(), 40 | 64) && text.bytes().all(|b| b.is_ascii_hexdigit())
}

/// **Whether a document merges a pull request without naming the head it merges** (#8712): any
/// of its merge or merge-queue mutations ([`merge_act`]) that does not pin its head, and any that
/// turns auto-merge on. An enqueue is pinned as a merge is (#8716): without it the queue merges
/// whatever the head is when the request reaches its front. A document that does not read counts
/// as one. The merge routes carry only a pinned merge: the forge merges it only while the head is
/// the commit named, so what is merged is what was asked.
///
/// **A pin is read in one place only** (#8766): the field has exactly one argument, `input`, an
/// object, and `expectedHeadOid` (GitHub) or `sha` (GitLab) appears once at its top level, as a
/// whole commit id ([`is_commit_id`]). A repeated `input`, another argument beside it, or a pin a
/// level deeper is no pin: which one the forge reads is the forge's to choose.
///
/// **Auto-merge pins nothing that holds** (#8766): GitHub checks `enablePullRequestAutoMerge`'s
/// `expectedHeadOid` only as it turns auto-merge on, and a GitLab accept that sets `strategy` or
/// `autoMergeStrategy` merges when its pipeline succeeds, so either merges a head pushed later.
/// Each counts as unpinned, pin or none, and falls back to the hold, which refuses it.
pub(super) fn merges_unpinned(kind: Kind, body: &[u8]) -> bool {
    let pin = pin_key(kind);
    let Some((query, given)) = read_request(body) else {
        return true;
    };
    let given = &given;
    let Some(parsed) = parse(&query) else {
        return true;
    };
    parsed.definitions.iter().any(|definition| {
        let Definition::Operation(OperationDefinition::Mutation(mutation)) = definition else {
            return false;
        };
        let vars = Vars {
            given,
            defaults: defaults(&mutation.variable_definitions),
        };
        mutation.selection_set.items.iter().any(|selection| {
            // A mutation reads only fields ([`Context::check_mutation`]): anything else is not
            // known to pin.
            let Selection::Field(field) = selection else {
                return true;
            };
            if turns_auto_merge_on(kind, &field.name) {
                return true;
            }
            if merge_act(kind, &field.name).is_none() {
                return false;
            }
            let [(argument, value)] = field.arguments.as_slice() else {
                return true;
            };
            if argument != "input" {
                return true;
            }
            let Ok(input) = vars.resolve(value) else {
                return true;
            };
            let Val::Obj(fields) = &input else {
                return true;
            };
            let mut pins = fields.iter().filter(|(key, _)| key == pin).map(|(_, v)| v);
            let pinned = matches!((pins.next(), pins.next()), (Some(Val::Str(one)), None) if is_commit_id(one));
            !pinned || (kind == Kind::GitLab && has_key(&input, STRATEGY_KEYS))
        })
    })
}

/// The input field a merge or an enqueue pins its head with.
fn pin_key(kind: Kind) -> &'static str {
    match kind {
        Kind::GitHub => "expectedHeadOid",
        Kind::GitLab => "sha",
    }
}

/// **The head a held merge document pins** (#9070), in lower case as a forge spells a commit:
/// for a document that is exactly one mutation with one field, the one `expectedHeadOid` (GitLab:
/// `sha`) at the top level of its one argument, `input`, as a whole commit id: where
/// [`merges_unpinned`] reads a pin. `None` for any other document: it names no head the hold can
/// ask at. Which mutation it is, and whether it is auto-merge or sets a strategy, the hold reads
/// before it ([`super::policy::ChatPolicy::held_graphql_merge`]).
pub(super) fn merge_pin(kind: Kind, body: &[u8]) -> Option<String> {
    let (_, arguments) = mutation_arguments(body)?;
    let Val::Obj(arguments) = &arguments else {
        return None;
    };
    let [(argument, Val::Obj(input))] = arguments.as_slice() else {
        return None;
    };
    if argument != "input" {
        return None;
    }
    let mut pins = input.iter().filter(|(key, _)| key == pin_key(kind));
    match (pins.next(), pins.next()) {
        (Some((_, Val::Str(one))), None) if is_commit_id(one) => Some(one.to_ascii_lowercase()),
        _ => None,
    }
}

/// **What a chat is told when its held merge or enqueue names no head** (#9070): nobody is
/// asked, and it is told how to pin it, as a held REST merge must name its `sha`. The way is
/// told per act: `gh pr merge --match-head-commit` sends a pinned `mergePullRequest`, but where
/// the base lands through a merge queue it sends `enablePullRequestAutoMerge`, which is refused
/// (#8766), so an enqueue is told the `gh api graphql` request that holds, in the words
/// [`unheld_merge_said`] uses for it (#8678).
pub(super) fn unpinned_said(kind: Kind, act: crate::mergehold::LandAs) -> &'static str {
    use crate::mergehold::LandAs;
    match (kind, act) {
        (Kind::GitHub, LandAs::Merge) => {
            "a held merge must pin the head it lands, so the person's press lands the commit you \
             reviewed and no later push. Send it again with `expectedHeadOid` set to the head \
             commit's whole id in its input: `gh pr merge --match-head-commit <sha>` sends it"
        }
        (Kind::GitHub, LandAs::Enqueue) => {
            "a held enqueue must pin the head it lands, so the person's press queues the commit \
             you reviewed and no later push. Send an enqueue pinned to the head instead, with \
             `gh api graphql`: `enqueuePullRequest` with its `pullRequestId` and \
             `expectedHeadOid` set to the head"
        }
        (Kind::GitLab, _) => {
            "a held merge must pin the head it lands, so the person's press lands the commit you \
             reviewed and no later push. Send it again with `sha` set to the head commit's whole \
             id in its input"
        }
    }
}

/// Whether the mutation `name` turns auto-merge on, which pins no head that holds
/// ([`merges_unpinned`]). Turning it off merges nothing.
fn turns_auto_merge_on(kind: Kind, name: &str) -> bool {
    kind == Kind::GitHub && name == "enablePullRequestAutoMerge"
}

/// What a chat is told when it asks for auto-merge, which is refused in every mode and never
/// held: it pins the head only when it is turned on, so the forge would merge any head pushed
/// later, unseen (#8766). `gh pr merge` sends it wherever the base lands through a merge queue,
/// whatever strategy it is given, so the chat is told the request that does reach the person: an
/// enqueue pinned to the head, which `enforce` holds as an Ask and `log` or `off` carries (#8678).
pub(super) fn unheld_merge_said(kind: Kind, name: &str) -> Option<&'static str> {
    match (kind, name) {
        (Kind::GitHub, "enablePullRequestAutoMerge") => Some(concat!(
            crate::mergehold::auto_merge_why!(),
            " `gh pr merge` sends auto-merge where the base lands through a merge queue. Send an \
             enqueue pinned to the head instead, with `gh api graphql`: `enqueuePullRequest` with \
             its `pullRequestId` and `expectedHeadOid` set to the head. purlis asks the person to \
             enqueue it in Asks, or sends it where `guards.merge` lets merges through"
        )),
        _ => None,
    }
}

/// What a chat is told when a GitLab accept sets a merge strategy: `strategy` and
/// `autoMergeStrategy` ask GitLab to merge when the pipeline succeeds or through a train, which
/// the person's press does not do ([`Merged::Now`](crate::mergehold::Merged)).
const STRATEGY_SAID: &str = "this merge sets a merge strategy (merge when the pipeline succeeds, \
                             or a merge train), which purlis does not hold: its press merges at \
                             once. Ask the person to merge it, or merge now without a strategy";

/// The keys of a GitLab accept that ask it to merge later: when the pipeline succeeds, or
/// through a train.
const STRATEGY_KEYS: &[&str] = &["strategy", "autoMergeStrategy"];

/// Whether a GitLab `mergeRequestAccept` document sets `strategy` or `autoMergeStrategy`, to a
/// value or a variable: the document asks for more than a merge now, so it is refused with
/// [`STRATEGY_SAID`] where `body` is one. `None` where it is not one or cannot be read.
pub(super) fn strategy_said(kind: Kind, body: &[u8]) -> Option<&'static str> {
    if kind != Kind::GitLab {
        return None;
    }
    let (name, arguments) = mutation_arguments(body)?;
    (name == "mergeRequestAccept" && has_key(&arguments, STRATEGY_KEYS)).then_some(STRATEGY_SAID)
}

/// **What `updatePullRequest` may say** (#8677): what REST's `PATCH pulls/{n}` takes (`title`,
/// `body`, `base`, `state` open or closed, `maintainer_can_modify`), the milestone #8360 carries
/// (placed in the same repo by [`Context::check_milestones`]), and one `pullRequestId`, which
/// [`Context::check_scoped`] ties to an allowed repo. `labelIds` is read with every mutation's
/// (`LabelById` unless it names nothing); `assigneeIds` and `projectIds`, which gh sends empty
/// beside other metadata, only where they name nothing. Its one argument is `input`, an object.
/// Anything else is [`Refusal::GraphqlEditNotCarried`]: a key the proxy was not told of (a merge
/// or auto-merge one included) is refused, never forwarded unread.
fn check_pull_request_edit(
    arguments: &[(String, Value<'_, String>)],
    vars: &Vars<'_>,
) -> Result<(), Refusal> {
    let [(name, value)] = arguments else {
        return Err(Refusal::GraphqlEditNotCarried);
    };
    let input = match vars.resolve(value) {
        Ok(Val::Obj(fields)) if name == "input" => fields,
        _ => return Err(Refusal::GraphqlEditNotCarried),
    };
    let text = |v: &Val| matches!(v, Val::Str(_) | Val::Null);
    let mut names_a_pull = false;
    for (key, val) in &input {
        let carried = match key.as_str() {
            "pullRequestId" => {
                names_a_pull = matches!(val, Val::Str(_));
                names_a_pull
            }
            "title" | "body" | "baseRefName" | "clientMutationId" | MILESTONE_KEY => text(val),
            "state" => match val {
                Val::Str(s) | Val::Enum(s) => s == "OPEN" || s == "CLOSED",
                v => matches!(v, Val::Null),
            },
            "maintainerCanModify" => matches!(val, Val::Bool(_) | Val::Null),
            "labelIds" => true,
            "assigneeIds" | "projectIds" => names_nothing(val),
            _ => false,
        };
        if !carried {
            return Err(Refusal::GraphqlEditNotCarried);
        }
    }
    if names_a_pull {
        Ok(())
    } else {
        Err(Refusal::GraphqlEditNotCarried)
    }
}

/// Whether `val` holds `key` as a field, at any depth, set to anything but `null`.
fn sets_non_null(val: &Val, key: &str) -> bool {
    match val {
        Val::Obj(fields) => fields
            .iter()
            .any(|(k, v)| (k == key && !matches!(v, Val::Null)) || sets_non_null(v, key)),
        Val::List(items) => items.iter().any(|v| sets_non_null(v, key)),
        _ => false,
    }
}

/// **GitLab's `mergeRequestSetReviewers` and `mergeRequestSetMilestone`** (G9b-F, rows 19 and
/// 35 of the GitLab gap census), carried with GitHub's bounds. Its one argument is `input`, an
/// object naming one merge request by `projectPath` and `iid` (which [`Context::check_scoped`]
/// ties to the chat's own project), with `clientMutationId` and:
///
/// - **for reviewers, `reviewerUsernames` and `operationMode: APPEND`.** A chat on GitHub adds
///   reviewers by login (REST's `POST pulls/{n}/requested_reviewers`), and the `DELETE` that
///   removes one is not carried; so here reviewers are only added: `REPLACE` (GitLab's default,
///   which drops every reviewer not named) and `REMOVE` are refused. Each name must have the
///   shape of a GitLab username ([`is_username`]), and at least one is named.
/// - **for the milestone, `milestoneId`**: an id, which [`Context::check_milestones`] places in
///   the same project (#9446), or `null`, which clears it as GitHub's `milestoneId: null` does.
///
/// Anything else, a key either mutation takes elsewhere included, is
/// [`Refusal::GraphqlEditNotCarried`], as an `updatePullRequest` key REST's edit lacks is.
fn check_merge_request_set(
    name: &str,
    arguments: &[(String, Value<'_, String>)],
    vars: &Vars<'_>,
) -> Result<(), Refusal> {
    let refused = Err(Refusal::GraphqlEditNotCarried);
    let [(argument, value)] = arguments else {
        return refused;
    };
    let input = match vars.resolve(value) {
        Ok(Val::Obj(fields)) if argument == "input" => fields,
        _ => return refused,
    };
    let reviewers = name == "mergeRequestSetReviewers";
    let (mut project, mut iid, mut named, mut appends) = (false, false, false, false);
    for (key, val) in &input {
        let carried = match key.as_str() {
            "projectPath" => {
                project = matches!(val, Val::Str(_));
                project
            }
            "iid" => {
                iid = matches!(val, Val::Str(_));
                iid
            }
            "clientMutationId" => matches!(val, Val::Str(_) | Val::Null),
            "reviewerUsernames" if reviewers => {
                named = matches!(val, Val::List(names) if !names.is_empty()
                    && names.iter().all(|n| matches!(n, Val::Str(n) if is_username(n))));
                named
            }
            "operationMode" if reviewers => {
                appends = matches!(val, Val::Str(mode) | Val::Enum(mode) if mode == "APPEND");
                appends
            }
            MILESTONE_KEY if !reviewers => matches!(val, Val::Str(_) | Val::Null),
            _ => false,
        };
        if !carried {
            return refused;
        }
    }
    if project && iid && (!reviewers || (named && appends)) {
        Ok(())
    } else {
        refused
    }
}

/// Whether `name` has the shape of a GitLab username: 1 to 255 ASCII letters, digits, `_`, `.`
/// and `-`, not starting with `-` or `.` and not ending with `.`. Its shape only: whether
/// someone has it is the forge's to say.
fn is_username(name: &str) -> bool {
    (1..=255).contains(&name.len())
        && name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'.' | b'-'))
        && !name.starts_with(['-', '.'])
        && !name.ends_with('.')
}

/// Whether `val` holds any of `keys` as a field, at any depth.
fn has_key(val: &Val, keys: &[&str]) -> bool {
    match val {
        Val::Obj(fields) => fields
            .iter()
            .any(|(k, v)| keys.contains(&k.as_str()) || has_key(v, keys)),
        Val::List(items) => items.iter().any(|v| has_key(v, keys)),
        _ => false,
    }
}

/// Whether `is` says so of any field of `val`, at any depth.
fn any_field(val: &Val, is: &dyn Fn(&str, &Val) -> bool) -> bool {
    match val {
        Val::Obj(fields) => fields.iter().any(|(k, v)| is(k, v) || any_field(v, is)),
        Val::List(items) => items.iter().any(|v| any_field(v, is)),
        _ => false,
    }
}

/// **What of an enqueue asks for the front of the merge queue** (#10668): its `jump`, at any depth,
/// where that is anything but `false` or `null`, which is a nullable argument left out. GitLab's
/// GraphQL merge has no such argument.
fn jumps_the_queue(arguments: &Val) -> Option<&'static str> {
    const JUMP: &str = "jump";
    any_field(arguments, &|key, val| {
        key == JUMP && !matches!(val, Val::Bool(false) | Val::Null)
    })
    .then_some(JUMP)
}

/// The first string `key` holds in `val`, at any depth.
fn find_str<'v>(val: &'v Val, key: &str) -> Option<&'v str> {
    match val {
        Val::Obj(fields) => fields.iter().find_map(|(k, v)| match v {
            Val::Str(s) if k == key => Some(s.as_str()),
            _ => find_str(v, key),
        }),
        Val::List(items) => items.iter().find_map(|v| find_str(v, key)),
        _ => None,
    }
}

/// **The one mutation a document is**, as its field's name and its arguments, variables
/// resolved: `None` where the document is not exactly one mutation with one field, or an
/// argument cannot be resolved.
fn mutation_arguments(body: &[u8]) -> Option<(String, Val)> {
    mutation_call(body, false)
}

/// [`mutation_arguments`], where `repeated` also reads a mutation of several fields that are each
/// the same call, by name and written arguments, under other aliases: one call, sent twice.
fn mutation_call(body: &[u8], repeated: bool) -> Option<(String, Val)> {
    let (query, given) = read_request(body)?;
    let given = &given;
    let parsed = parse(&query)?;
    let mut operations = parsed.definitions.iter().filter_map(|d| match d {
        Definition::Operation(operation) => Some(operation),
        Definition::Fragment(_) => None,
    });
    let Some(OperationDefinition::Mutation(mutation)) = operations.next() else {
        return None;
    };
    if operations.next().is_some() {
        return None;
    }
    let field = match mutation.selection_set.items.as_slice() {
        [Selection::Field(field)] => field,
        [Selection::Field(field), rest @ ..] if repeated => {
            let same = rest.iter().all(|other| {
                matches!(other, Selection::Field(other)
                    if other.name == field.name && other.arguments == field.arguments)
            });
            if !same {
                return None;
            }
            field
        }
        _ => return None,
    };
    let vars = Vars {
        given,
        defaults: defaults(&mutation.variable_definitions),
    };
    let mut arguments = Vec::new();
    for (name, value) in &field.arguments {
        arguments.push((name.clone(), vars.resolve(value).ok()?));
    }
    let arguments = Val::Obj(arguments);
    Some((field.name.clone(), arguments))
}

/// **The pull request a merge document is about**: the path of the one recorded repo of `repos`
/// it is in and its number, for a document that is exactly one holdable merge mutation
/// ([`merge_act`]), with that act. On GitHub the node id is resolved by `objects`; on GitLab the
/// project path and `iid` are in the document. `Ok(None)` where any of it is missing or not a
/// plain number, and [`Unanswered`] where the forge did not answer the read of its number.
/// `repos` are all on the request's one host, so the number is read once, whichever repo it
/// names (#8685).
/// Never decides whether the request is allowed: [`decide`] does that.
pub(super) fn merge_target(
    kind: Kind,
    repos: &[&AllowedRepo],
    body: &[u8],
    objects: &dyn ObjectRepo,
) -> Result<Option<(String, u64, crate::mergehold::LandAs)>, Unanswered> {
    let Some((name, arguments)) = mutation_arguments(body) else {
        return Ok(None);
    };
    let Some(act) = merge_act(kind, &name) else {
        return Ok(None);
    };
    Ok(match kind {
        Kind::GitHub => {
            let (Some(id), Some(first)) = (
                find_str(&arguments, "pullRequestId"),
                repos.iter().find(|r| r.kind == kind),
            ) else {
                return Ok(None);
            };
            objects
                .pull_of(kind, &first.host, first.port, id)?
                .filter(|(path, number)| {
                    *number > 0 && repos.iter().any(|r| r.kind == kind && r.path == *path)
                })
                .map(|(path, number)| (path, number, act))
        }
        Kind::GitLab => {
            let named = || {
                let project = find_str(&arguments, "projectPath")?;
                let iid = find_str(&arguments, "iid")?;
                let number = iid
                    .parse::<u64>()
                    .ok()
                    .filter(|n| *n > 0 && iid.bytes().all(|b| b.is_ascii_digit()))?;
                let path = normalise_repo_path(kind, project).ok()?;
                repos
                    .iter()
                    .find(|r| r.kind == kind && r.path == path)
                    .map(|r| (r.path.clone(), number, act))
            };
            named()
        }
    })
}

/// The keys by which a GitLab mutation asks the forge to delete a merge request's source branch
/// once merged (#7848).
const GQL_DELETE_KEYS: &[&str] = &[
    "removeSourceBranch",
    "shouldRemoveSourceBranch",
    "forceRemoveSourceBranch",
];

/// The names of every field of every mutation of a document, or `None` where it does not read as
/// a document of fields alone.
fn mutation_fields(body: &[u8]) -> Option<Vec<String>> {
    let (query, _) = read_request(body)?;
    let parsed = parse(&query)?;
    let mut names = Vec::new();
    for definition in &parsed.definitions {
        if let Definition::Operation(OperationDefinition::Mutation(mutation)) = definition {
            for selection in &mutation.selection_set.items {
                let Selection::Field(field) = selection else {
                    return None;
                };
                names.push(field.name.clone());
            }
        }
    }
    Some(names)
}

/// **What a carried merge document merges** (#7848), for whether it may delete a head: nothing,
/// where none of its mutations merges or enqueues ([`merge_act`]); else the one pull request it is
/// exactly one mutation of (an aliased repeat of the same call counts as one), in one of `repos`,
/// with its head as the forge says it, whether the document asks GitLab to delete it
/// ([`GQL_DELETE_KEYS`], with any value but `false`, as REST's is read), and whether it asks to
/// jump the queue ([`jumps_the_queue`]). Anything that cannot be read so is [`MergedHead::Unread`].
pub(super) fn merged_head<'r>(
    kind: Kind,
    repos: &[&'r AllowedRepo],
    body: &[u8],
    objects: &dyn ObjectRepo,
) -> MergedHead<'r> {
    let merges = mutation_fields(body)
        .is_none_or(|names| names.iter().any(|n| merge_act(kind, n).is_some()));
    if !merges {
        return MergedHead::Nothing;
    }
    let Some((name, arguments)) = mutation_call(body, true) else {
        return MergedHead::Unread;
    };
    if merge_act(kind, &name).is_none() {
        return MergedHead::Unread;
    }
    let asks_delete = any_field(&arguments, &|key, val| {
        GQL_DELETE_KEYS.contains(&key) && !matches!(val, Val::Bool(false))
    });
    let jumps = jumps_the_queue(&arguments);
    let pin = top_level_pin(kind, &arguments);
    let found = match kind {
        Kind::GitHub => find_str(&arguments, "pullRequestId").and_then(|id| {
            repos.iter().filter(|r| r.kind == kind).find_map(|r| {
                objects
                    .repo_of(r.kind, &r.host, r.port, id)
                    .filter(|node| node.repo == r.path && node.typename == PULL_REQUEST)?;
                objects
                    .pull_head(r.kind, &r.host, r.port, PullRef::Node(id))
                    .map(|head| (*r, head))
            })
        }),
        Kind::GitLab => (|| {
            let project = find_str(&arguments, "projectPath")?;
            let iid = find_str(&arguments, "iid")?;
            if !iid.bytes().all(|b| b.is_ascii_digit()) {
                return None;
            }
            let number = iid.parse::<u64>().ok().filter(|n| *n > 0)?;
            let path = normalise_repo_path(kind, project).ok()?;
            let repo = repos.iter().find(|r| r.kind == kind && r.path == path)?;
            objects
                .pull_head(
                    kind,
                    &repo.host,
                    repo.port,
                    PullRef::Number {
                        repo: &repo.path,
                        number,
                    },
                )
                .map(|head| (*repo, head))
        })(),
    };
    match found {
        Some((repo, head)) => MergedHead::Head {
            repo,
            head,
            asks_delete,
            jumps,
            pin,
        },
        None => MergedHead::Unread,
    }
}

/// The pin of a merge mutation's arguments, read where [`merges_unpinned`] reads it: the one
/// `input`'s top-level `expectedHeadOid` (GitHub) or `sha` (GitLab), given once.
fn top_level_pin(kind: Kind, arguments: &Val) -> Option<String> {
    let key = match kind {
        Kind::GitHub => "expectedHeadOid",
        Kind::GitLab => "sha",
    };
    let Val::Obj(arguments) = arguments else {
        return None;
    };
    let [(name, Val::Obj(input))] = arguments.as_slice() else {
        return None;
    };
    if name != "input" {
        return None;
    }
    let mut pins = input.iter().filter(|(k, _)| k == key).map(|(_, v)| v);
    match (pins.next(), pins.next()) {
        (Some(Val::Str(pin)), None) => Some(pin.clone()),
        _ => None,
    }
}

/// **A mutation that moves a ref or makes a commit on a branch** (#9035, #9043): a push by another
/// name, which would skip the push's own checks. Each case is refused as what it is: a tag is the
/// person's to make, a delete is not carried, a commit or a branch is pushed. `None` for any other
/// mutation.
fn ref_mutation_refusal(
    name: &str,
    arguments: &[(String, Value<'_, String>)],
    vars: &Vars<'_>,
) -> Option<Refusal> {
    fn names_a_tag(val: &Val) -> bool {
        match val {
            Val::Str(s) => s.starts_with("refs/tags/"),
            Val::List(items) => items.iter().any(names_a_tag),
            Val::Obj(fields) => fields.iter().any(|(_, v)| names_a_tag(v)),
            _ => false,
        }
    }
    let n = name.to_ascii_lowercase();
    let moves = matches!(n.as_str(), "createref" | "updateref" | "updaterefs");
    // A tag written in the document, or given in its variables, is the person's.
    let tag = || {
        arguments
            .iter()
            .any(|(_, v)| vars.resolve(v).is_ok_and(|val| names_a_tag(&val)))
    };
    match n.as_str() {
        "deleteref" | "branchdelete" => Some(Refusal::RefDelete),
        // GitLab's branch create is a ref write, as GitHub's `createRef` of a branch is (#9142).
        "branchcreate" => Some(Refusal::RefWrite),
        _ if moves && tag() => Some(Refusal::RefTag),
        _ if moves => Some(Refusal::RefWrite),
        "createcommitonbranch" | "commitcreate" => Some(Refusal::CommitWrite),
        _ => None,
    }
}

/// The mutations that write a release or a tag, each by its whole name in lower case: a name that
/// only holds the letters (`createContainerProtectionTagRule`) is not one.
const RELEASE_OR_TAG_MUTATIONS: &[&str] = &[
    "createrelease",
    "updaterelease",
    "deleterelease",
    "releasecreate",
    "releaseupdate",
    "releasedelete",
    "releaseassetlinkcreate",
    "releaseassetlinkupdate",
    "releaseassetlinkdelete",
    "tagcreate",
    "tagdelete",
    "destroycontainerrepositorytags",
];

/// What a mutation not on the list is, by its name, so the refusal says so.
fn named_mutation_refusal(name: &str) -> Refusal {
    let n = name.to_ascii_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| n.contains(w));
    // `gh pr edit --add-label` and `--add-assignee` (#8677): labels go by id, which REST names
    // by name; assignees go by id, and no route of a chat's sets them.
    if n == "addlabelstolabelable" || n == "removelabelsfromlabelable" {
        return Refusal::LabelById;
    }
    // Review requests go by REST, which adds and never removes (part of #7795).
    if n == "addassigneestoassignable"
        || n == "removeassigneesfromassignable"
        || n == "replaceactorsforassignable"
        || n == "requestreviews"
        || n == "requestreviewsbylogin"
    {
        return Refusal::GraphqlEditNotCarried;
    }
    if has(&["automerge", "auto_merge"])
        || n == "mergepullrequest"
        || n == "enqueuepullrequest"
        || n == "dequeuepullrequest"
        || n == "mergebranch"
        || n.starts_with("mergerequestaccept")
    {
        Refusal::Merge
    } else if has(&["approve", "approval"])
        || n == "addpullrequestreview"
        || n == "submitpullrequestreview"
    {
        Refusal::Approval
    } else if has(&[
        "ruleset",
        "protectionrule",
        // GitLab's container registry rules, which name what they protect in between.
        "protectiontagrule",
        "protectionrepositoryrule",
        "protectedbranch",
        "branchprotection",
    ]) {
        Refusal::Ruleset
    } else if RELEASE_OR_TAG_MUTATIONS.contains(&n.as_str()) {
        Refusal::ReleaseOrTag
    } else if has(&[
        "repository",
        "webhook",
        "deploykey",
        "secret",
        "collaborator",
        "invitation",
        "team",
        "environment",
        "variable",
        "accesstoken",
        "pushrule",
        "member",
    ]) {
        Refusal::Admin
    } else {
        Refusal::GraphqlUnknownMutation
    }
}

/// The fields a query may start at.
fn root_allowed(kind: Kind, name: &str) -> bool {
    match kind {
        Kind::GitHub => matches!(
            name,
            "repository"
                | "viewer"
                | "rateLimit"
                | "node"
                | "nodes"
                | "search"
                | "__type"
                | "__schema"
                | "__typename"
        ),
        Kind::GitLab => {
            matches!(
                name,
                "project" | "currentUser" | "metadata" | "__type" | "__schema" | "__typename"
            ) || gitlab_object_root(name).is_some()
        }
    }
}

/// **GitLab's roots that read one object by its global id** (G9b-B, row 64): the type each
/// returns, which the object its `id` names must be. GitLab has no `node(id:)`.
fn gitlab_object_root(name: &str) -> Option<&'static str> {
    match name {
        "issue" => Some("Issue"),
        "mergeRequest" => Some("MergeRequest"),
        "note" => Some("Note"),
        "milestone" => Some("Milestone"),
        _ => None,
    }
}

/// What a GraphQL document was decided to be, and the chat's repos it touched.
pub(crate) struct Decided<'a> {
    pub class: Class,
    /// Whether any of the document's mutations makes a new issue, whichever is listed last.
    pub opens_an_issue: bool,
    /// Every repo of the chat the document names (a `repository(...)`, a `repositoryId`, a path, an
    /// object id tied to one), each once. Empty for a document that touches none (`viewer`). The
    /// credential is requested for each of these, never for a repo the document does not name.
    pub touched: Vec<&'a AllowedRepo>,
    /// **Each request the document moves to another base** (#9444): an `updatePullRequest` with
    /// a `baseRefName`, or a `mergeRequestUpdate` with a `targetBranch`, that is not `null`.
    /// The policy refuses it where a merge ask waits on the request, or where it cannot be named.
    pub retargets: Vec<Retarget>,
}

/// **A request a GraphQL document moves to another base** (#9444), as the document names it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Retarget {
    /// A GitHub pull request, by its node id, which the forge places.
    Node(String),
    /// A GitLab merge request: the recorded repo's path and its `iid`.
    Number { path: String, number: u64 },
    /// One the document does not name in a way purlis reads: refused.
    Unnamed,
}

/// Decide a GraphQL request body. `repos` are the chat's repos that this host serves.
pub(crate) fn decide<'a>(
    kind: Kind,
    repos: &[&'a AllowedRepo],
    body: &[u8],
    objects: &dyn ObjectRepo,
    owns: OwnsHead<'_>,
    merging: bool,
) -> Result<Decided<'a>, Refusal> {
    if body.len() > MAX_BODY {
        return Err(Refusal::BodyUnreadable);
    }
    let (query, given) = read_request(body).ok_or(Refusal::GraphqlParse)?;
    let given = &given;
    let document = parse(&query).ok_or(Refusal::GraphqlParse)?;

    let mut fragments = HashMap::new();
    for definition in &document.definitions {
        if let Definition::Fragment(fragment) = definition {
            // Two fragments of a name is a document a server refuses and a reader may pick
            // either of: refused here.
            if fragments.insert(fragment.name.as_str(), fragment).is_some() {
                return Err(Refusal::GraphqlParse);
            }
        }
    }
    let ctx = Context {
        kind,
        repos,
        objects,
        owns,
        merging,
        fragments,
        touched: std::cell::RefCell::new(Vec::new()),
        retargets: std::cell::RefCell::new(Vec::new()),
        opens_an_issue: std::cell::Cell::new(false),
    };
    let mut class = Class::GraphqlQuery;
    for definition in &document.definitions {
        match definition {
            // A fragment is read where it is spread, as the type it is spread on.
            Definition::Fragment(_) => {}
            Definition::Operation(operation) => {
                let (defs, selection_set, is_mutation) = match operation {
                    OperationDefinition::SelectionSet(set) => (&[][..], set, false),
                    OperationDefinition::Query(q) => {
                        (q.variable_definitions.as_slice(), &q.selection_set, false)
                    }
                    OperationDefinition::Mutation(m) => {
                        (m.variable_definitions.as_slice(), &m.selection_set, true)
                    }
                    OperationDefinition::Subscription(_) => return Err(Refusal::NotOnList),
                };
                let vars = Vars {
                    given,
                    defaults: defaults(defs),
                };
                if is_mutation {
                    class = ctx
                        .check_mutation(selection_set, &vars)
                        .map_err(|refusal| {
                            // Only these two have a REST route to be told of (`Refusal::advice`).
                            let names_one = selection_set.items.iter().any(|s| {
                                matches!(s, Selection::Field(f) if matches!(
                                    f.name.as_str(),
                                    "createPullRequest" | "updatePullRequestBranch"
                                ))
                            });
                            if refusal == Refusal::GraphqlOtherRepo && names_one {
                                Refusal::GraphqlPullRequestOtherRepo
                            } else {
                                refusal
                            }
                        })?;
                } else {
                    ctx.check_query(selection_set, &vars)?;
                }
            }
        }
    }
    let touched = ctx
        .touched
        .into_inner()
        .into_iter()
        .map(|at| repos[at])
        .collect();
    Ok(Decided {
        class,
        opens_an_issue: ctx.opens_an_issue.get(),
        touched,
        retargets: ctx.retargets.into_inner(),
    })
}

/// The index in `repos` of the one repo a search query names, or `None` when it is not a search
/// of exactly one of them: [`search_repos`] naming one repo, however many times. REST's
/// `GET /search/issues?q=` is sent with one repo's credential, so it reads only this.
pub(crate) fn search_repo(query: &str, repos: &[&AllowedRepo]) -> Option<usize> {
    match search_repos(query, repos)?.as_slice() {
        [one] => Some(*one),
        _ => None,
    }
}

/// The indexes in `repos` of the repos a search query is scoped to, once each, or `None` when it
/// is not a search of the chat's repos alone (GraphQL's `search(query:)`, and REST's
/// `GET /search/issues?q=` through [`search_repo`]). Every `repo:` must name one of `repos`, at
/// least one must be there, and no qualifier may name an organisation, a user, an owner, a team
/// or an enterprise: search says which repos by those qualifiers alone, and several `repo:` are
/// read by the forge as any of them.
pub(crate) fn search_repos(query: &str, repos: &[&AllowedRepo]) -> Option<Vec<usize>> {
    // A zero-width space or a control character is a separator or nothing to the forge and a
    // letter of a word to this reading: only printable ASCII and the space are read, and, inside
    // a double-quoted value, a letter or digit of any script and the dot and dashes a title holds
    // (`milestone:"M66 · UI system"`, #8084). Nothing there is a space, a quote or a separator
    // to any reading, so it cannot end the quote or a term early.
    if !readable(query) {
        return None;
    }
    // Without a boolean operator, every other term only narrows the repos' results; with one,
    // `repo:a OR is:issue` widens them to the whole forge, so none is read (below). A group
    // without an operator only narrows too: gh 2.106 puts the words of `gh issue list --search`
    // in one, as `( is:open ) repo:o/r state:open` (#8081). So a parenthesis is read only as a
    // term of its own, balanced, and never around a `repo:`, which then stands outside every
    // group whether the forge reads the parenthesis as a group or as text. A parenthesis joined
    // to a word (`(repo:a/b)`, `-(`) or inside a quote is refused, as before.
    let mut depth = 0usize;
    let mut at = Vec::new();
    for term in search_terms(query)? {
        match term {
            Term::Word("(") => {
                depth += 1;
                continue;
            }
            Term::Word(")") => {
                depth = depth.checked_sub(1)?;
                continue;
            }
            Term::Word(text) | Term::Phrase(text) if text.contains(['(', ')']) => return None,
            Term::Quoted { name, value }
                if name.contains(['(', ')']) || value.contains(['(', ')']) =>
            {
                return None;
            }
            _ => {}
        }
        let (token, value) = match term {
            // A quoted phrase is text the forge looks for, not a qualifier. One with a `:` in it
            // is refused rather than trusted to be read as text.
            Term::Phrase(text) if text.contains(':') => return None,
            Term::Phrase(_) => continue,
            Term::Word(word) => (word, None),
            // A qualifier with no name (`:"..."`) is not known to be read as one. A quoted value
            // with a `:` in it is refused as a phrase with one is: `x:"org:a"` may be read as the
            // text `x:` and a qualifier.
            // A colon is read in a label's or a milestone's value (`label:"type: bug"`, #7689),
            // unless the value also holds an operator or a qualifier that says which repos.
            // Beside a letter beyond ASCII it is not: one may fold to a letter of a qualifier.
            Term::Quoted { name, value }
                if name == ":"
                    || (value.contains(':')
                        && (!takes_a_colon(name)
                            || !value.is_ascii()
                            || holds_scope(value)
                            || holds_operator(value))) =>
            {
                return None;
            }
            Term::Quoted { name, value } => (name, Some(value)),
        };
        if is_operator(token) {
            return None;
        }
        // The forge reads only a lower-case `repo:` at the token's start as the qualifier: `REPO:`
        // or `Repo:` is text to it, and a prefix (`+repo:`, `-repo:`, `!repo:`) may be, either of
        // which leaves the search unscoped. So only that spelling scopes, and any other spelling
        // of a qualifier that says which repos is refused.
        if let Some(path) = token.strip_prefix("repo:") {
            // A `repo:` in a group is the forge's to read with the group's other terms.
            if depth > 0 {
                return None;
            }
            // A quoted repo (`repo:"a/b"`) is refused: were the forge to read it as text, the
            // search would be of everything the person's token sees. A quote only ever narrows
            // a search on another qualifier.
            if value.is_some() || path.is_empty() || path.contains(['(', ')', ',', '*']) {
                return None;
            }
            // The recorded path as it is, case aside: not what `normalise_repo_path` makes of a
            // prefix or a `.git` suffix, which the forge's search does not read as the repo.
            let one = repos
                .iter()
                .position(|r| r.path.eq_ignore_ascii_case(path))?;
            if !at.contains(&one) {
                at.push(one);
            }
        } else {
            // Any leading punctuation is left out of this reading (#7689): whether the forge
            // drops `#` or `,` before a qualifier is not known, so `#org:a` beside a `repo:`
            // is refused as `org:a` would be.
            let lower = token
                .trim_start_matches(|c: char| c.is_ascii_punctuation())
                .to_ascii_lowercase();
            if SCOPES.iter().any(|q| lower.starts_with(q)) {
                return None;
            }
        }
    }
    (depth == 0 && !at.is_empty()).then_some(at)
}

/// Whether every character of a search query is one this reading takes.
fn readable(query: &str) -> bool {
    let mut quoted = false;
    for c in query.chars() {
        if c == '"' {
            quoted = !quoted;
        } else if !(c == ' ' || c.is_ascii_graphic() || (quoted && quoted_letter(c))) {
            return false;
        }
    }
    // A single quote, a backslash or a backtick may hide a qualifier from this reading and not
    // from the forge's. A double quote is read (`label:"needs review"`, as gh quotes a value with
    // a space), by [`search_terms`], and never around a `repo:`.
    !query.contains(['\'', '\\', '`'])
}

/// The qualifiers that say which repos a search is of.
const SCOPES: &[&str] = &["repo:", "org:", "user:", "owner:", "team:", "enterprise:"];

/// Whether `word` is a boolean operator, in any case. `|`, `||`, `&` and `&&` are not the forge's
/// operators as far as is known, but a word of nothing else is refused rather than guessed at.
fn is_operator(word: &str) -> bool {
    ["or", "and", "not"]
        .iter()
        .any(|op| word.eq_ignore_ascii_case(op))
        || (!word.is_empty() && word.chars().all(|c| c == '|' || c == '&'))
}

/// Whether one of `text`'s words is an operator.
fn holds_operator(text: &str) -> bool {
    text.split(' ').any(is_operator)
}

/// The qualifiers whose quoted value may hold a `:` (#7689): a label's and a milestone's, negated
/// or not.
fn takes_a_colon(name: &str) -> bool {
    matches!(
        name.strip_prefix('-').unwrap_or(name),
        "label:" | "milestone:"
    )
}

/// Whether `text` holds one of [`SCOPES`], in any case.
fn holds_scope(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    SCOPES.iter().any(|q| lower.contains(q))
}

/// **Why a query [`search_repos`] refused was not read**, where it is this chat's repo that is
/// searched: at least one `repo:` is the chat's, and nothing outside a quoted value says another
/// repo or owner. `None` otherwise, which is refused as another repo's. It only chooses the
/// words of a refusal: nothing is forwarded either way.
pub(crate) fn search_refusal(query: &str, repos: &[&AllowedRepo]) -> Option<SearchRef> {
    // A query that cannot be read has no cause of these to name.
    if !readable(query) {
        return None;
    }
    let mut own = false;
    let mut depth = 0usize;
    let mut cause = None;
    for term in search_terms(query)? {
        match term {
            Term::Word(word) => {
                match word {
                    "(" => depth += 1,
                    ")" => depth = depth.checked_sub(1)?,
                    _ => {}
                }
                if is_operator(word) {
                    cause = cause.or(Some(SearchRef::Operator));
                    continue;
                }
                let bare = word.trim_start_matches(|c: char| c.is_ascii_punctuation());
                let named = word.strip_prefix("repo:");
                if named.is_some_and(|p| repos.iter().any(|r| r.path.eq_ignore_ascii_case(p))) {
                    own = true;
                } else if SCOPES
                    .iter()
                    .any(|q| bare.to_ascii_lowercase().starts_with(q))
                {
                    return None;
                }
            }
            Term::Phrase(text) if holds_scope(text) => return None,
            Term::Phrase(_) => {}
            Term::Quoted { name, value } => {
                if holds_scope(name) {
                    return None;
                }
                if holds_scope(value) {
                    cause = Some(SearchRef::QuotedScope);
                } else if value.contains(':') {
                    if holds_operator(value) {
                        cause = cause.or(Some(SearchRef::Operator));
                    } else if !takes_a_colon(name) || !value.is_ascii() {
                        cause = cause.or(Some(SearchRef::QuotedColon));
                    }
                }
            }
        }
    }
    cause.filter(|_| own && depth == 0)
}

/// A character other than printable ASCII that a quoted search value may hold: a letter or digit
/// of any script, or the middle dot, en dash or em dash of a title. A quote of any form (`“`, `»`),
/// a space of any width and a format character are none of these, and nor is a spacing modifier
/// letter (`ʺ`, `ˮ`), which Unicode calls a letter and which looks like a quote.
fn quoted_letter(c: char) -> bool {
    (c.is_alphanumeric() && !('\u{02B0}'..='\u{02FF}').contains(&c))
        || matches!(c, '\u{00B7}' | '\u{2013}' | '\u{2014}')
}

/// One term of a search query, as [`search_terms`] splits it.
enum Term<'q> {
    /// No quote in it.
    Word(&'q str),
    /// `"..."`: text.
    Phrase(&'q str),
    /// `name:"value"`: a qualifier whose value is quoted. `name` keeps its `:`.
    Quoted { name: &'q str, value: &'q str },
}

/// A query split at spaces outside double quotes. `None` for a quote left open, or a quote
/// anywhere but around a whole term or a whole qualifier's value: the forge's reading of
/// `re"po":x` or `repo:"a"b` is not known, so neither is guessed at.
fn search_terms(query: &str) -> Option<Vec<Term<'_>>> {
    let mut terms = Vec::new();
    let mut start = None;
    let mut quoted = false;
    for (i, c) in query.char_indices() {
        match (c, start) {
            ('"', _) => {
                quoted = !quoted;
                start.get_or_insert(i);
            }
            (' ', Some(from)) if !quoted => {
                terms.push(&query[from..i]);
                start = None;
            }
            (' ', _) => {}
            (_, None) => start = Some(i),
            _ => {}
        }
    }
    if quoted {
        return None;
    }
    if let Some(from) = start {
        terms.push(&query[from..]);
    }
    terms
        .into_iter()
        .map(|term| {
            let quotes = term.matches('"').count();
            if quotes == 0 {
                return Some(Term::Word(term));
            }
            if quotes != 2 || !term.ends_with('"') {
                return None;
            }
            if let Some(inner) = term.strip_prefix('"') {
                return Some(Term::Phrase(&inner[..inner.len() - 1]));
            }
            let (name, value) = term.split_once(":\"")?;
            (!name.contains('"')).then(|| Term::Quoted {
                name: &term[..=name.len()],
                value: &value[..value.len() - 1],
            })
        })
        .collect()
}

/// The value each declared variable takes when the request gives it none: its default, or, for
/// a nullable one with no default, null (GraphQL, "Coercing Variable Values"). A non-null variable
/// with no default has none, so a document that uses it unbound is not resolved; nor is one that
/// uses a variable it never declared.
fn defaults<'a>(defs: &[VariableDefinition<'a, String>]) -> Vec<(String, Value<'a, String>)> {
    defs.iter()
        .filter_map(|d| {
            let value = match (&d.default_value, &d.var_type) {
                (Some(default), _) => default.clone(),
                (None, Type::NonNullType(_)) => return None,
                (None, _) => Value::Null,
            };
            Some((d.name.clone(), value))
        })
        .collect()
}

/// The fields, roots and types that are known to reach beyond the repo they are read from: an
/// organisation, a user, their repositories, a search, and the timeline items that carry another
/// repo's issue or pull request (a cross-reference, a connection, a duplicate mark, a transfer).
/// One of them that is not on the tables is refused as another repo's; any other name not on them
/// is [`Refusal::GraphqlFieldNotCarried`], so "other repo" is said only where one is involved.
const REACHES_OUT: &[&str] = &[
    // GitHub.
    "organization",
    "organizations",
    "user",
    "users",
    "repositoryOwner",
    "enterprise",
    "repositories",
    "repositoriesContributedTo",
    "topRepositories",
    "starredRepositories",
    "watching",
    "forks",
    "pinnedItems",
    "pinnableItems",
    "contributionsCollection",
    "gists",
    "projectsV2",
    "search",
    "source",
    "subject",
    "canonical",
    "duplicate",
    "CrossReferencedEvent",
    "ConnectedEvent",
    "DisconnectedEvent",
    "MarkedAsDuplicateEvent",
    "UnmarkedAsDuplicateEvent",
    "TransferredEvent",
    "ReferencedEvent",
    // GitLab.
    "group",
    "groups",
    "namespace",
    "projects",
];

/// The refusal for a field, root or type `name` that is not on the tables, met under `parent`
/// (`None` at the root): another repo's where the name reaches out, or where `parent` is an object
/// that may be another repo's ([`schema::is_reference`]).
fn not_carried(parent: Option<&Ty>, name: &str) -> Refusal {
    let under_a_reference = matches!(parent, Some(Ty::Obj(t)) if schema::is_reference(t));
    if under_a_reference || REACHES_OUT.contains(&name) {
        Refusal::GraphqlOtherRepo
    } else {
        Refusal::GraphqlFieldNotCarried
    }
}

/// **Whether `query`, a document [`parse`] has read, gives the same name twice in one argument
/// list, variable list or input object** (#8418). `graphql-parser` keeps one of two same-named
/// input keys (its objects are maps), and the forge may read the other, so such a document is
/// refused rather than decided by a reading the forge may not share. The parser does not expose
/// its tokens, so this reads the document's lexical shape: strings, block strings and comments
/// are skipped, a `{` opened inside `(` or `[`, or inside another input object, is an input
/// object, and a name followed by `:` in an argument list or an input object is a key. Aliases
/// in a selection set are not keys. Each list's keys are a set, so the reading is linear.
fn gives_a_key_twice(query: &str) -> bool {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Scope {
        Arguments,
        Object,
        List,
        Selection,
    }
    let bytes = query.as_bytes();
    let mut stack: Vec<(Scope, std::collections::HashSet<&str>)> = Vec::new();
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'#' => {
                i = end_of_comment(bytes, i);
                continue;
            }
            b'"' => {
                i = end_of_string(bytes, i);
                continue;
            }
            b'(' => stack.push((Scope::Arguments, Default::default())),
            b'[' => stack.push((Scope::List, Default::default())),
            b'{' => {
                let input = matches!(
                    stack.last(),
                    Some((Scope::Arguments | Scope::Object | Scope::List, _))
                );
                let scope = if input {
                    Scope::Object
                } else {
                    Scope::Selection
                };
                stack.push((scope, Default::default()));
            }
            b')' | b']' | b'}' => {
                stack.pop();
            }
            b if b == b'_' || b.is_ascii_alphanumeric() => {
                let start = i;
                while i < bytes.len() && (bytes[i] == b'_' || bytes[i].is_ascii_alphanumeric()) {
                    i += 1;
                }
                // A number's digits are no name.
                let is_name = !bytes[start].is_ascii_digit();
                if let Some((Scope::Arguments | Scope::Object, keys)) = stack.last_mut()
                    && is_name
                    && next_significant(bytes, i) == Some(b':')
                    && !keys.insert(&query[start..i])
                {
                    return true;
                }
                continue;
            }
            _ => {}
        }
        i += 1;
    }
    false
}

/// Where the comment that starts at `at` ends: at its line's end.
fn end_of_comment(bytes: &[u8], at: usize) -> usize {
    bytes[at..]
        .iter()
        .position(|b| matches!(b, b'\n' | b'\r'))
        .map_or(bytes.len(), |n| at + n)
}

/// Where the string or block string that starts at `at` ends: just past its closing quote. A
/// block string ends at the first `"""` not escaped as `\"""`; a string at the first `"` not
/// escaped by a backslash.
fn end_of_string(bytes: &[u8], at: usize) -> usize {
    const BLOCK: &[u8] = b"\"\"\"";
    const ESCAPED_BLOCK: &[u8] = b"\\\"\"\"";
    if bytes[at..].starts_with(BLOCK) {
        let mut i = at + BLOCK.len();
        while i < bytes.len() {
            if bytes[i..].starts_with(ESCAPED_BLOCK) {
                i += ESCAPED_BLOCK.len();
            } else if bytes[i..].starts_with(BLOCK) {
                return i + BLOCK.len();
            } else {
                i += 1;
            }
        }
        return bytes.len();
    }
    let mut i = at + 1;
    while i < bytes.len() {
        match bytes[i] {
            b'\\' => i += 2,
            b'"' => return i + 1,
            _ => i += 1,
        }
    }
    bytes.len()
}

/// The next byte at or after `at` that is not ignored: white space, a comma, a comment, or a
/// byte-order mark, which the parser skips as white space anywhere, so a key written
/// `owner<U+FEFF>:` is still counted as a key.
fn next_significant(bytes: &[u8], mut at: usize) -> Option<u8> {
    while at < bytes.len() {
        match bytes[at] {
            b' ' | b'\t' | b'\n' | b'\r' | b',' => at += 1,
            0xEF if bytes.get(at + 1..at + 3) == Some(&[0xBB, 0xBF][..]) => at += 3,
            b'#' => at = end_of_comment(bytes, at),
            other => return Some(other),
        }
    }
    None
}

struct Context<'a, 'd> {
    kind: Kind,
    repos: &'a [&'a AllowedRepo],
    objects: &'a dyn ObjectRepo,
    /// Whether the chat may write to a pull request's head (update-branch).
    owns: OwnsHead<'a>,
    /// `guards.merge` lets a merge mutation ([`merge_mutation`]) through.
    merging: bool,
    fragments: HashMap<&'d str, &'d FragmentDefinition<'d, String>>,
    /// Indexes into `repos` of each repo the document named, once each, in the order met.
    touched: std::cell::RefCell<Vec<usize>>,
    /// Each request a mutation moves to another base ([`Decided::retargets`]).
    retargets: std::cell::RefCell<Vec<Retarget>>,
    opens_an_issue: std::cell::Cell<bool>,
}

impl<'d> Context<'_, 'd> {
    /// Walk a selection set of type `parent`: every field must be on its type's table, and what
    /// it selects is walked as the type it returns.
    fn walk(
        &self,
        parent: &Ty,
        set: &SelectionSet<'d, String>,
        vars: &Vars<'_>,
        depth: usize,
    ) -> Result<(), Refusal> {
        if depth > MAX_DEPTH {
            return Err(Refusal::GraphqlParse);
        }
        for selection in &set.items {
            match selection {
                Selection::Field(field) => {
                    let ty = schema::field(self.kind, parent, &field.name)
                        .ok_or_else(|| not_carried(Some(parent), &field.name))?;
                    if *parent == Ty::Obj("Ref") && field.name == "compare" {
                        self.check_compare(field, vars)?;
                    }
                    let selects = !field.selection_set.items.is_empty();
                    match (ty, selects) {
                        (Ty::Leaf, false) => {}
                        // A leaf with a selection, or an object without one: no document the
                        // forge answers.
                        (Ty::Leaf, true) | (_, false) => return Err(Refusal::GraphqlParse),
                        (ty, true) => self.walk(&ty, &field.selection_set, vars, depth + 1)?,
                    }
                }
                Selection::InlineFragment(fragment) => {
                    let ty = match &fragment.type_condition {
                        Some(TypeCondition::On(name)) => schema::narrow(self.kind, parent, name)
                            .ok_or_else(|| not_carried(Some(parent), name))?,
                        None => *parent,
                    };
                    self.walk(&ty, &fragment.selection_set, vars, depth + 1)?;
                }
                Selection::FragmentSpread(spread) => {
                    let fragment = self
                        .fragments
                        .get(spread.fragment_name.as_str())
                        .ok_or(Refusal::GraphqlParse)?;
                    let TypeCondition::On(name) = &fragment.type_condition;
                    let ty = schema::narrow(self.kind, parent, name)
                        .ok_or_else(|| not_carried(Some(parent), name))?;
                    self.walk(&ty, &fragment.selection_set, vars, depth + 1)?;
                }
            }
        }
        Ok(())
    }

    /// `Ref.compare(headRef:)` (#7957) reads the head it is given, so that head must be a branch
    /// of the repo the ref is in, as a REST compare's sides must be ([`rest::side_is_own`]; ADR
    /// 0128 D3d): a bare branch, or `owner:branch` naming the repo's owner. A pull request's
    /// head ref has no `compare` ([`schema::HEAD_REF`]), so a ref met here is one of a repo the
    /// document already named, and the head is read against each repo it named. It is refused
    /// unless it is given once, as one string, variables resolved, and nothing else is given.
    fn check_compare(&self, field: &Field<'_, String>, vars: &Vars<'_>) -> Result<(), Refusal> {
        let refuse = Refusal::GraphqlOtherRepo;
        let [(name, value)] = field.arguments.as_slice() else {
            return Err(refuse);
        };
        if name != "headRef" {
            return Err(refuse);
        }
        let Ok(Val::Str(head)) = vars.resolve(value) else {
            return Err(refuse);
        };
        let touched = self.touched.borrow();
        let own = !touched.is_empty()
            && touched.iter().all(|at| {
                self.repos
                    .get(*at)
                    .is_some_and(|r| rest::side_is_own(&head, r))
            });
        if own { Ok(()) } else { Err(refuse) }
    }

    fn check_query(&self, set: &SelectionSet<'d, String>, vars: &Vars<'_>) -> Result<(), Refusal> {
        for selection in &set.items {
            // A root made of fragments is not read through: refuse it.
            let Selection::Field(field) = selection else {
                return Err(Refusal::GraphqlFieldNotCarried);
            };
            if !root_allowed(self.kind, &field.name) {
                return Err(not_carried(None, &field.name));
            }
            let ty = match field.name.as_str() {
                "viewer" => Ty::Obj("User"),
                "currentUser" => Ty::Obj("UserCore"),
                "repository" => {
                    self.check_named(field, vars, "owner", Some("name"))?;
                    Ty::Obj("Repository")
                }
                "project" => {
                    self.check_named(field, vars, "fullPath", None)?;
                    Ty::Obj("Project")
                }
                "rateLimit" => Ty::Obj("RateLimit"),
                "__type" => Ty::Obj("__Type"),
                "__schema" => Ty::Obj("__Schema"),
                "search" => {
                    self.check_search(field, vars)?;
                    Ty::Conn("SearchResultItem")
                }
                "metadata" => Ty::Obj("Metadata"),
                "node" => {
                    self.check_node_ids(field, vars, "id", false)?;
                    Ty::Obj("Node")
                }
                "nodes" => {
                    self.check_node_ids(field, vars, "ids", true)?;
                    Ty::Obj("Node")
                }
                name => match (self.kind == Kind::GitLab)
                    .then_some(name)
                    .and_then(gitlab_object_root)
                {
                    Some(typename) => {
                        self.check_global_id(field, vars, typename)?;
                        Ty::Obj(typename)
                    }
                    // `__typename` of the root: a leaf.
                    None if field.selection_set.items.is_empty() => continue,
                    None => return Err(Refusal::GraphqlParse),
                },
            };
            if field.selection_set.items.is_empty() {
                return Err(Refusal::GraphqlParse);
            }
            self.walk(&ty, &field.selection_set, vars, 0)?;
        }
        Ok(())
    }

    /// `search(query:, type: ISSUE)`, which `gh pr status` and a filtered `gh pr list` use: only
    /// issues and pull requests, and only of the chat's repos ([`search_repos`]). Every `repo:`
    /// must be one of the chat's, at least one must be there, and it may not name an organisation,
    /// a user, an owner, a team or an enterprise, or negate any of them: search says which repos
    /// by those qualifiers alone, so a query with none of them but those is a search of them. Each
    /// repo it names is touched, so each is served by the same account. No
    /// boolean operator (`OR`, `AND`, `NOT`, any case) is read, and a parenthesis only as a group
    /// of its own that holds no `repo:`: gh 2.106 groups the words of `gh issue list --search`
    /// that way (#8081), and with no operator a group only narrows.
    fn check_search(&self, field: &Field<'_, String>, vars: &Vars<'_>) -> Result<(), Refusal> {
        let refuse = Refusal::GraphqlOtherRepo;
        // An argument given twice is read by the server by its own rule, which this reading does
        // not know.
        for name in ["query", "type"] {
            if field.arguments.iter().filter(|(n, _)| n == name).count() > 1 {
                return Err(refuse);
            }
        }
        // `gh issue list --search` sends the type as a variable (`$type: SearchType!`, given
        // `"ISSUE"`), which is read by its value like the query's.
        let is_issue = field.arguments.iter().any(|(n, v)| {
            n == "type"
                && match v {
                    Value::Enum(e) => e == "ISSUE",
                    Value::Variable(_) => {
                        matches!(vars.resolve(v), Ok(Val::Str(s)) if s == "ISSUE")
                    }
                    _ => false,
                }
        });
        if !is_issue {
            return Err(refuse);
        }
        let query = field
            .arguments
            .iter()
            .find(|(n, _)| n == "query")
            .and_then(|(_, v)| vars.resolve(v).ok())
            .and_then(|v| match v {
                Val::Str(s) => Some(s),
                _ => None,
            })
            .ok_or(refuse)?;
        let repos = search_repos(&query, self.repos).ok_or_else(|| {
            search_refusal(&query, self.repos).map_or(refuse, Refusal::SearchNotCarried)
        })?;
        for at in repos {
            self.touch(at);
        }
        Ok(())
    }

    /// `node(id:)` and `nodes(ids:)`: every id must be one of the chat's repos' own, or resolve
    /// to an object in one (the forge alone knows, and the proxy asks). One that does not is
    /// another repo's, or nobody's we can say, and the whole document is refused.
    fn check_node_ids(
        &self,
        field: &Field<'_, String>,
        vars: &Vars<'_>,
        argument: &str,
        list: bool,
    ) -> Result<(), Refusal> {
        let value = field
            .arguments
            .iter()
            .find(|(n, _)| n == argument)
            .and_then(|(_, v)| vars.resolve(v).ok())
            .ok_or(Refusal::GraphqlOtherRepo)?;
        let ids: Vec<String> = match (value, list) {
            (Val::Str(id), false) => vec![id],
            (Val::List(items), true) => items
                .into_iter()
                .map(|item| match item {
                    Val::Str(id) => Ok(id),
                    _ => Err(Refusal::GraphqlOtherRepo),
                })
                .collect::<Result<_, _>>()?,
            _ => return Err(Refusal::GraphqlOtherRepo),
        };
        if ids.is_empty() || ids.len() > 100 || !ids.iter().all(|id| self.id_in_repos(id)) {
            return Err(Refusal::GraphqlOtherRepo);
        }
        Ok(())
    }

    /// A GitLab read by global id ([`gitlab_object_root`]): its one argument is `id`, and the
    /// lookup places that id in one of the chat's projects as a `typename`. Anything else, an
    /// id another project holds, one the forge does not know or could not be asked about, is
    /// refused.
    fn check_global_id(
        &self,
        field: &Field<'_, String>,
        vars: &Vars<'_>,
        typename: &str,
    ) -> Result<(), Refusal> {
        let refuse = Refusal::GraphqlOtherRepo;
        let [(name, value)] = field.arguments.as_slice() else {
            return Err(refuse);
        };
        let Ok(Val::Str(id)) = vars.resolve(value) else {
            return Err(refuse);
        };
        if name != "id" {
            return Err(refuse);
        }
        let at = self
            .repos
            .iter()
            .position(|r| {
                self.objects
                    .repo_of(r.kind, &r.host, r.port, &id)
                    .is_some_and(|node| node.repo == r.path && node.typename == typename)
            })
            .ok_or(refuse)?;
        self.touch(at);
        Ok(())
    }

    fn id_in_repos(&self, id: &str) -> bool {
        let at = self.repos.iter().position(|r| {
            r.node_ids.iter().any(|own| own == id)
                || self
                    .objects
                    .repo_of(r.kind, &r.host, r.port, id)
                    .is_some_and(|node| node.repo == r.path)
        });
        at.inspect(|at| self.touch(*at)).is_some()
    }

    fn touch(&self, at: usize) {
        let mut touched = self.touched.borrow_mut();
        if !touched.contains(&at) {
            touched.push(at);
        }
    }

    /// `repository(owner:, name:)` or `project(fullPath:)` must name an allowed repo.
    fn check_named(
        &self,
        field: &Field<'_, String>,
        vars: &Vars<'_>,
        first: &str,
        second: Option<&str>,
    ) -> Result<(), Refusal> {
        let arg = |name: &str| {
            field
                .arguments
                .iter()
                .find(|(n, _)| n == name)
                .and_then(|(_, v)| vars.resolve(v).ok())
                .and_then(|v| match v {
                    Val::Str(s) => Some(s),
                    _ => None,
                })
        };
        let path = match second {
            Some(second) => match (arg(first), arg(second)) {
                (Some(owner), Some(name)) => format!("{owner}/{name}"),
                _ => return Err(Refusal::GraphqlOtherRepo),
            },
            None => arg(first).ok_or(Refusal::GraphqlOtherRepo)?,
        };
        self.in_repos(&path)
    }

    fn in_repos(&self, path: &str) -> Result<(), Refusal> {
        let path = normalise_repo_path(self.kind, path).map_err(|_| Refusal::GraphqlOtherRepo)?;
        match self.repos.iter().position(|r| r.path == path) {
            Some(at) => {
                self.touch(at);
                Ok(())
            }
            None => Err(Refusal::GraphqlOtherRepo),
        }
    }

    fn check_mutation(
        &self,
        set: &SelectionSet<'d, String>,
        vars: &Vars<'_>,
    ) -> Result<Class, Refusal> {
        let mut class = None;
        for selection in &set.items {
            let Selection::Field(field) = selection else {
                return Err(Refusal::GraphqlUnknownMutation);
            };
            if field.name == "__typename" {
                continue;
            }
            if !mutation_allowed(self.kind, &field.name)
                && !(self.merging && merge_mutation(self.kind, &field.name))
            {
                return Err(ref_mutation_refusal(&field.name, &field.arguments, vars)
                    .unwrap_or_else(|| named_mutation_refusal(&field.name)));
            }
            if field.name == "createIssue" && self.kind == Kind::GitHub {
                self.opens_an_issue.set(true);
            }
            if self.kind == Kind::GitHub && field.name == "updatePullRequest" {
                check_pull_request_edit(&field.arguments, vars)?;
            }
            if self.kind == Kind::GitLab
                && matches!(
                    field.name.as_str(),
                    "mergeRequestSetReviewers" | "mergeRequestSetMilestone"
                )
            {
                check_merge_request_set(&field.name, &field.arguments, vars)?;
            }
            if let Some(retarget) = self.retarget(&field.name, &field.arguments, vars) {
                self.retargets.borrow_mut().push(retarget);
            }
            let mut ids = Vec::new();
            for (name, value) in &field.arguments {
                let val = vars
                    .resolve(value)
                    .map_err(|()| Refusal::GraphqlOtherRepo)?;
                if (commands::is_label_id_key(name) && !names_nothing(&val))
                    || has_label_id_key(&val)
                {
                    return Err(Refusal::LabelById);
                }
                collect_ids("", &val, &mut ids);
                // A label named in a document is read as a REST body's is: split at commas, and
                // refused when it is one a bot merges on or holds a control character.
                let mut labels = Vec::new();
                collect_label_names(name, &val, &mut labels);
                if labels.iter().any(|label| {
                    commands::is_merge_label(label) || commands::label_has_control(label)
                }) {
                    return Err(Refusal::MergeCommand);
                }
                // `updatePullRequestBranch`'s `updateMethod` is an enum (`MERGE` or `REBASE`) that
                // says how the base is brought into the branch, not a command a bot reads: gh
                // sends it for `gh pr update-branch`, and `MERGE` would read as a merge label.
                // A merge's `mergeMethod` is an enum too (`MERGE`, `SQUASH` or `REBASE`), which
                // gh's pull request merge sends, and `MERGE` would read as a merge label (#8712).
                let texts = match field.name.as_str() {
                    "updatePullRequestBranch" => {
                        strings(&without_enum(&val, "updateMethod", &["MERGE", "REBASE"]))
                    }
                    name if self.merging && merge_mutation(self.kind, name) => strings(
                        &without_enum(&val, "mergeMethod", &["MERGE", "SQUASH", "REBASE"]),
                    ),
                    _ => strings(&val),
                };
                let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
                if let Some(refused) = commands::refused_on(self.kind, &texts) {
                    return Err(refused);
                }
                // A pull request's head read from a fork reaches that fork's objects.
                if field.name == "createPullRequest" {
                    let mut heads = Vec::new();
                    collect_named("headRefName", &val, &mut heads);
                    if heads
                        .iter()
                        .any(|head| !self.repos.iter().any(|r| rest::side_is_own(head, r)))
                    {
                        return Err(Refusal::GraphqlOtherRepo);
                    }
                    // A head that is the default branch makes update-branch merge the base into
                    // it on the forge's side (#7494).
                    if heads
                        .iter()
                        .any(|head| self.repos.iter().any(|r| rest::head_is_default(head, r)))
                    {
                        return Err(Refusal::ProtectedPullHead);
                    }
                }
                // A merge request from the default branch is the wrong way round, as REST's is
                // (#7585). `projectPath` is already tied to the chat's repos by the scope check,
                // so the source is a branch of that project, as in REST.
                if field.name == "mergeRequestCreate" {
                    let mut sources = Vec::new();
                    collect_named("sourceBranch", &val, &mut sources);
                    if sources
                        .iter()
                        .any(|src| self.repos.iter().any(|r| rest::head_is_default(src, r)))
                    {
                        return Err(Refusal::ProtectedPullHead);
                    }
                }
            }
            let (milestones, ids): (Vec<_>, Vec<_>) =
                ids.into_iter().partition(|(key, _)| key == MILESTONE_KEY);
            self.check_scoped(&field.name, &ids)?;
            self.check_milestones(&field.name, &milestones, &ids)?;
            if field.name == "updatePullRequestBranch" {
                self.check_update_branch_head(&field.arguments, vars)?;
            }
            if matches!(
                field.name.as_str(),
                "createPullRequest" | "mergeRequestCreate" | "mergeRequestUpdate"
            ) {
                self.check_opened_head(&field.name, &field.arguments, vars)?;
            }
            // What a mutation asks back is read like any query: it may not walk out of the repo.
            self.walk(&Ty::Obj("Payload"), &field.selection_set, vars, 0)?;
            class = Some(Class::GraphqlMutation(field.name.clone()));
        }
        class.ok_or(Refusal::GraphqlUnknownMutation)
    }

    /// **The request a mutation moves to another base, if it moves one** (#9444): GitHub's
    /// `updatePullRequest` that sets `baseRefName`, and GitLab's `mergeRequestUpdate` that sets
    /// `targetBranch`, to anything but `null`. An argument that does not resolve names nothing.
    fn retarget(
        &self,
        name: &str,
        arguments: &[(String, Value<'d, String>)],
        vars: &Vars<'_>,
    ) -> Option<Retarget> {
        let base_key = match (self.kind, name) {
            (Kind::GitHub, "updatePullRequest") => "baseRefName",
            (Kind::GitLab, "mergeRequestUpdate") => "targetBranch",
            _ => return None,
        };
        let mut resolved = Vec::new();
        for (key, value) in arguments {
            match vars.resolve(value) {
                Ok(val) => resolved.push((key.clone(), val)),
                Err(()) => return Some(Retarget::Unnamed),
            }
        }
        let val = Val::Obj(resolved);
        if !sets_non_null(&val, base_key) {
            return None;
        }
        let named = |key: &str| {
            let mut out = Vec::new();
            collect_named(key, &val, &mut out);
            out
        };
        Some(match self.kind {
            Kind::GitHub => match named("pullRequestId").as_slice() {
                [id] => Retarget::Node(id.clone()),
                _ => Retarget::Unnamed,
            },
            Kind::GitLab => {
                let (paths, iids) = (named("projectPath"), named("iid"));
                let number = match iids.as_slice() {
                    [iid] if !iid.is_empty() && iid.bytes().all(|b| b.is_ascii_digit()) => {
                        iid.parse::<u64>().ok()
                    }
                    _ => None,
                };
                let path = match paths.as_slice() {
                    [path] => normalise_repo_path(self.kind, path)
                        .ok()
                        .filter(|path| self.repos.iter().any(|r| r.path == *path)),
                    _ => None,
                };
                match (path, number) {
                    (Some(path), Some(number)) => Retarget::Number { path, number },
                    _ => Retarget::Unnamed,
                }
            }
        })
    }

    /// `updatePullRequestBranch` merges (or, with `updateMethod: REBASE`, rebases) the base into
    /// the pull request's **head**: that head must be a branch of the repo the pull request is
    /// in that this chat put its own tip on, at the tip the forge reports now ([`OwnsHead`], the
    /// push rule's record; #7526). A head the forge cannot place is refused. Every
    /// `pullRequestId` of the mutation is asked.
    fn check_update_branch_head(
        &self,
        arguments: &[(String, Value<'d, String>)],
        vars: &Vars<'_>,
    ) -> Result<(), Refusal> {
        let mut pulls = Vec::new();
        for (_, value) in arguments {
            let val = vars
                .resolve(value)
                .map_err(|()| Refusal::ProtectedPullHead)?;
            collect_named("pullRequestId", &val, &mut pulls);
        }
        if pulls.is_empty() {
            return Err(Refusal::ProtectedPullHead);
        }
        // No `updateMethod`, or `MERGE`, merges; anything else is read as a rebase (#8356).
        let mut merges = true;
        for (_, value) in arguments {
            let val = vars
                .resolve(value)
                .map_err(|()| Refusal::ProtectedPullHead)?;
            merges &= merges_only(&val);
        }
        let write = if merges {
            HeadWrite::Merge
        } else {
            HeadWrite::Rebase
        };
        for id in &pulls {
            let ours = self.repos.iter().find(|r| {
                self.objects
                    .repo_of(r.kind, &r.host, r.port, id)
                    .is_some_and(|node| node.typename == PULL_REQUEST && node.repo == r.path)
            });
            let head = ours.and_then(|r| {
                self.objects
                    .pull_head(r.kind, &r.host, r.port, PullRef::Node(id))
                    .map(|head| (r, head))
            });
            match head {
                Some((r, head)) if (self.owns)(r, &head, write) => {}
                _ => return Err(Refusal::ProtectedPullHead),
            }
        }
        Ok(())
    }

    /// **A pull request or merge request is opened only from a branch this chat owns** (#7848),
    /// as REST's is ([`rest::opens_from`]): `createPullRequest`'s `headRefName` in the repo its
    /// one `repositoryId` names (a `headRepositoryId` must name the same repo), and
    /// `mergeRequestCreate`'s `sourceBranch` in its one `projectPath`. A key that asks GitLab to
    /// delete the source branch once merged ([`GQL_DELETE_KEYS`], whatever its value, which the
    /// proxy does not read) takes only a branch the chat pushed itself; on `mergeRequestUpdate`,
    /// which names no head, it is refused.
    fn check_opened_head(
        &self,
        name: &str,
        arguments: &[(String, Value<'d, String>)],
        vars: &Vars<'_>,
    ) -> Result<(), Refusal> {
        let refused = Err(Refusal::UnownedPullHead);
        let mut resolved = Vec::new();
        for (key, value) in arguments {
            let val = vars.resolve(value).map_err(|()| Refusal::UnownedPullHead)?;
            resolved.push((key.clone(), val));
        }
        let val = Val::Obj(resolved);
        let deleting = has_key(&val, GQL_DELETE_KEYS);
        if name == "mergeRequestUpdate" {
            return if deleting { refused } else { Ok(()) };
        }
        let named = |key: &str| {
            let mut out = Vec::new();
            collect_named(key, &val, &mut out);
            out
        };
        let repo = match self.kind {
            Kind::GitHub => {
                let ids = named("repositoryId");
                let [id] = ids.as_slice() else {
                    return refused;
                };
                let repo = self
                    .repos
                    .iter()
                    .find(|r| r.node_ids.iter().any(|n| n == id));
                if let Some(repo) = repo
                    && named("headRepositoryId")
                        .iter()
                        .any(|h| !repo.node_ids.iter().any(|n| n == h))
                {
                    return refused;
                }
                repo
            }
            Kind::GitLab => {
                let paths = named("projectPath");
                let [path] = paths.as_slice() else {
                    return refused;
                };
                let path =
                    normalise_repo_path(self.kind, path).map_err(|_| Refusal::GraphqlOtherRepo)?;
                self.repos.iter().find(|r| r.path == path)
            }
        };
        let Some(repo) = repo else {
            return Err(Refusal::GraphqlOtherRepo);
        };
        let heads = named(match self.kind {
            Kind::GitHub => "headRefName",
            Kind::GitLab => "sourceBranch",
        });
        let write = if deleting {
            HeadWrite::OpenToDelete
        } else {
            HeadWrite::Open
        };
        if heads.is_empty() {
            return refused;
        }
        for side in &heads {
            match rest::branch_of_side(side) {
                Some(branch)
                    if rest::opens_from(
                        self.kind,
                        repo,
                        branch,
                        write,
                        self.objects,
                        self.owns,
                    ) => {}
                _ => return refused,
            }
        }
        Ok(())
    }

    /// **A milestone is carried only in the repo the mutation writes** (#8360): every `milestoneId`
    /// must be one the forge places in the one repo all the mutation's other ids are in (already
    /// tied to the chat's by [`Self::check_scoped`]). One it cannot place, one of another repo,
    /// and a mutation whose other ids are in more than one repo are
    /// [`Refusal::MilestoneNotCarried`], whose advice names the REST way by the milestone's number.
    fn check_milestones(
        &self,
        mutation: &str,
        milestones: &[(String, String)],
        others: &[(String, String)],
    ) -> Result<(), Refusal> {
        if milestones.is_empty() {
            return Ok(());
        }
        let mut written = others
            .iter()
            .filter_map(|(key, value)| repo_of_id(self.repos, mutation, key, value, self.objects));
        let repo = written.next().ok_or(Refusal::MilestoneNotCarried)?;
        if written.any(|other| other != repo) {
            return Err(Refusal::MilestoneNotCarried);
        }
        for (key, value) in milestones {
            if repo_of_id(self.repos, mutation, key, value, self.objects).as_deref()
                != Some(repo.as_str())
            {
                return Err(Refusal::MilestoneNotCarried);
            }
        }
        Ok(())
    }

    /// Every id the mutation names is tied to an allowed repo, and it names at least one. An object
    /// id is tied only as a node of the type its key takes in `mutation` ([`takes`]): an issue
    /// of the chat's own repo given as a `pullRequestId` is refused (#9100). Each id is read
    /// once: the type comes with the repo.
    fn check_scoped(&self, mutation: &str, ids: &[(String, String)]) -> Result<(), Refusal> {
        if ids.is_empty() {
            return Err(Refusal::GraphqlOtherRepo);
        }
        for (key, value) in ids {
            match key.as_str() {
                "repositoryId" => {
                    let at = self
                        .repos
                        .iter()
                        .position(|r| r.node_ids.iter().any(|id| id == value))
                        .ok_or(Refusal::GraphqlOtherRepo)?;
                    self.touch(at);
                }
                "projectPath" | "fullPath" => self.in_repos(value)?,
                _ => {
                    let at = self
                        .repos
                        .iter()
                        .position(|r| {
                            self.objects
                                .repo_of(r.kind, &r.host, r.port, value)
                                .is_some_and(|node| {
                                    node.repo == r.path
                                        && takes(r.kind, mutation, key)
                                            .contains(&node.typename.as_str())
                                })
                        })
                        .ok_or(Refusal::GraphqlOtherRepo)?;
                    self.touch(at);
                }
            }
        }
        Ok(())
    }
}

/// **The one allowed repo a refused mutation document is about**, read from the ids its fields
/// name, so a person asked to allow it is asked about a repo and no other. `None` when the
/// document is not a readable mutation, names no id, an id is tied to none of `repos` (a
/// `repositoryId` the repo is known by, a `projectPath` that is its path, or an object id
/// `objects` places in it), or the ids are in more than one repo. Never decides whether the
/// request is allowed: [`decide`] does that; this only says where a held act would land.
pub fn mutation_repo(
    repos: &[&AllowedRepo],
    content_type: Option<&str>,
    body: &[u8],
    objects: &dyn ObjectRepo,
) -> Option<String> {
    let document = commands::parse(body, content_type).ok()??;
    let json = document.json?;
    let Json::Object(object) = &json else {
        return None;
    };
    let Some(Json::String(query)) = object.get("query") else {
        return None;
    };
    let empty = serde_json::Map::new();
    let given = match object.get("variables") {
        None | Some(Json::Null) => &empty,
        Some(Json::Object(map)) => map,
        Some(_) => return None,
    };
    let parsed = parse(query)?;
    let mut ids = Vec::new();
    for definition in &parsed.definitions {
        let Definition::Operation(OperationDefinition::Mutation(mutation)) = definition else {
            continue;
        };
        let vars = Vars {
            given,
            defaults: defaults(&mutation.variable_definitions),
        };
        for selection in &mutation.selection_set.items {
            let Selection::Field(field) = selection else {
                return None;
            };
            for (_, value) in &field.arguments {
                let mut named = Vec::new();
                collect_ids("", &vars.resolve(value).ok()?, &mut named);
                ids.extend(
                    named
                        .into_iter()
                        .map(|(key, id)| (field.name.as_str(), key, id)),
                );
            }
        }
    }
    let mut found: Option<String> = None;
    for (mutation, key, value) in &ids {
        let path = repo_of_id(repos, mutation, key, value, objects)?;
        match &found {
            Some(first) if *first != path => return None,
            _ => found = Some(path),
        }
    }
    found
}

/// The path of the repo among `repos` that the id `value`, named by `key` in `mutation`'s input,
/// is in. An object id counts only as a node of the type the key takes ([`takes`]).
fn repo_of_id(
    repos: &[&AllowedRepo],
    mutation: &str,
    key: &str,
    value: &str,
    objects: &dyn ObjectRepo,
) -> Option<String> {
    match key {
        "repositoryId" => repos
            .iter()
            .find(|r| r.node_ids.iter().any(|id| id == value))
            .map(|r| r.path.clone()),
        "projectPath" | "fullPath" => repos.iter().find_map(|r| {
            normalise_repo_path(r.kind, value)
                .ok()
                .filter(|path| *path == r.path)
        }),
        _ => repos.iter().find_map(|r| {
            objects
                .repo_of(r.kind, &r.host, r.port, value)
                .filter(|node| {
                    node.repo == r.path
                        && takes(r.kind, mutation, key).contains(&node.typename.as_str())
                })
                .map(|node| node.repo)
        }),
    }
}

const PULL_REQUEST: &str = "PullRequest";

/// **The node types an object id under `key` may be, in `mutation`'s input** (#9100): what the
/// forge's schema says the argument takes, for the mutations [`mutation_allowed`] and
/// [`merge_mutation`] carry. An id the forge places in the chat's repo, but as a node of another
/// type, is refused: a `pullRequestId` given an issue, a milestone or a repository. A key not
/// read here takes no node the proxy can place, and its id is refused. `repositoryId`,
/// `projectPath` and `fullPath` are tied by the repo's own ids and path, never by asking.
fn takes(kind: Kind, mutation: &str, key: &str) -> &'static [&'static str] {
    const ISSUE_OR_PULL: &[&str] = &["Issue", PULL_REQUEST];
    match (kind, key) {
        (Kind::GitHub, "pullRequestId") => &[PULL_REQUEST],
        // `closeIssue`'s duplicate and `createIssue`'s parent are issues, never pull requests.
        (Kind::GitHub, "issueId" | "duplicateIssueId" | "parentIssueId") => &["Issue"],
        (_, MILESTONE_KEY) => &["Milestone"],
        // `addComment`'s subject, and the assignable and labelable of an issue or pull request.
        (Kind::GitHub, "subjectId" | "assignableId" | "labelableId") => ISSUE_OR_PULL,
        // A head repository named by id (`headRepositoryId`) is not here: the route does not
        // resolve one, the chat's own included (#7526, #7544).
        (Kind::GitHub, "pullRequestReviewId") => &["PullRequestReview"],
        (Kind::GitHub, "pullRequestReviewThreadId" | "threadId") => &["PullRequestReviewThread"],
        // `dequeuePullRequest` names its pull request by `id`, not `pullRequestId`.
        (Kind::GitHub, "id") => match mutation {
            "dequeuePullRequest" => &[PULL_REQUEST],
            "updateIssue" => &["Issue"],
            "updateIssueComment" => &["IssueComment"],
            _ => &[],
        },
        (Kind::GitLab, "noteableId") => &["Issue", "MergeRequest"],
        (Kind::GitLab, "discussionId") => &["Discussion"],
        (Kind::GitLab, "id") => match mutation {
            "updateNote" => &["Note"],
            "discussionToggleResolve" => &["Discussion"],
            _ => &[],
        },
        _ => &[],
    }
}

/// The label names a value holds: every string under a key that names labels (`labels`,
/// `addLabels`, `removeLabels`, `labelNames`, `label`), at any depth, each split at commas
/// ([`commands::push_labels`]). `key` is the key `val` is the value of.
fn collect_label_names(key: &str, val: &Val, out: &mut Vec<String>) {
    fn names_labels(key: &str) -> bool {
        let key = key.to_ascii_lowercase().replace('_', "");
        matches!(
            key.as_str(),
            "labels" | "addlabels" | "removelabels" | "labelnames" | "label"
        )
    }
    fn every_string(val: &Val, out: &mut Vec<String>) {
        match val {
            Val::Str(s) => commands::push_labels(s, out),
            Val::List(items) => items.iter().for_each(|v| every_string(v, out)),
            Val::Obj(fields) => fields.iter().for_each(|(_, v)| every_string(v, out)),
            _ => {}
        }
    }
    if names_labels(key) {
        every_string(val, out);
        return;
    }
    match val {
        Val::List(items) => items.iter().for_each(|v| collect_label_names(key, v, out)),
        Val::Obj(fields) => fields
            .iter()
            .for_each(|(k, v)| collect_label_names(k, v, out)),
        _ => {}
    }
}

/// Every string under a key called `name`, at any depth.
fn collect_named(name: &str, val: &Val, out: &mut Vec<String>) {
    match val {
        Val::List(items) => items.iter().for_each(|v| collect_named(name, v, out)),
        Val::Obj(fields) => fields.iter().for_each(|(k, v)| match v {
            Val::Str(s) if k == name => out.push(s.clone()),
            _ => collect_named(name, v, out),
        }),
        _ => {}
    }
}

/// The ids in a mutation's arguments: strings under a key that names an id or a path.
fn collect_ids(key: &str, val: &Val, out: &mut Vec<(String, String)>) {
    match val {
        Val::Str(s) if names_an_id(key) => out.push((key.to_string(), s.clone())),
        Val::List(items) => items.iter().for_each(|v| collect_ids(key, v, out)),
        Val::Obj(fields) => fields.iter().for_each(|(k, v)| collect_ids(k, v, out)),
        _ => {}
    }
}

fn names_an_id(key: &str) -> bool {
    key != "clientMutationId"
        && (key == "id"
            || key.ends_with("Id")
            || key.ends_with("Ids")
            || key == "projectPath"
            || key == "fullPath")
}

/// Whether any key of a value, at any depth, names labels by id (`labelIds`, `addLabelIds`).
fn has_label_id_key(val: &Val) -> bool {
    match val {
        Val::List(items) => items.iter().any(has_label_id_key),
        Val::Obj(fields) => fields.iter().any(|(k, v)| {
            (commands::is_label_id_key(k) && !names_nothing(v)) || has_label_id_key(v)
        }),
        _ => false,
    }
}

/// Whether a value names nothing: `null`, or a list of values that each name nothing (`[]`).
/// `gh issue create` sends `labelIds: null` beside any other metadata, a milestone alone included
/// (#8360): it names no label, so it is no label named by id. A number, a string or an object is
/// something, since the forge reads an `ID` from a number too.
fn names_nothing(val: &Val) -> bool {
    match val {
        Val::Null => true,
        Val::List(items) => items.iter().all(names_nothing),
        _ => false,
    }
}

/// The key a milestone is named by in a mutation's input, on both forges.
const MILESTONE_KEY: &str = "milestoneId";

/// `val` without a `key` whose value is one of the enum values `words` the forge takes for it.
/// Any other value under that key stays, and is read as text like the rest.
fn without_enum(val: &Val, key: &str, words: &[&str]) -> Val {
    match val {
        Val::Obj(fields) => Val::Obj(
            fields
                .iter()
                .filter(|(k, v)| {
                    !(k == key && matches!(v, Val::Str(s) if words.contains(&s.as_str())))
                })
                .map(|(k, v)| (k.clone(), without_enum(v, key, words)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Whether every `updateMethod` in a value is `MERGE`, or there is none (#8356).
fn merges_only(val: &Val) -> bool {
    match val {
        Val::List(items) => items.iter().all(merges_only),
        Val::Obj(fields) => fields.iter().all(|(k, v)| {
            if k == "updateMethod" {
                matches!(v, Val::Str(s) if s == "MERGE")
            } else {
                merges_only(v)
            }
        }),
        _ => true,
    }
}

/// Every string in a value.
fn strings(val: &Val) -> Vec<String> {
    match val {
        Val::Str(s) => vec![s.clone()],
        Val::List(items) => items.iter().flat_map(strings).collect(),
        Val::Obj(fields) => fields.iter().flat_map(|(_, v)| strings(v)).collect(),
        Val::Null | Val::Bool(_) | Val::Enum(_) | Val::Other => Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block string whose second line indents with U+3000, which panics `graphql-parser` (#7589).
    fn panicking(mutation: &str) -> Vec<u8> {
        let query = format!(
            "mutation{{ {mutation}(input:{{pullRequestId:\"PR_kwDO_1\", commitBody:\"\"\"x\r\n a\r\n\u{3000}\r\n b\r\n\"\"\"}}){{ clientMutationId }} }}"
        );
        serde_json::to_vec(&serde_json::json!({ "query": query })).expect("json")
    }

    #[test]
    fn a_merge_or_enqueue_document_with_a_block_string_the_parser_panics_on_is_not_read() {
        for mutation in ["mergePullRequest", "enqueuePullRequest"] {
            let body = panicking(mutation);
            assert!(mutation_arguments(&body).is_none(), "{mutation}");
            assert!(strategy_said(Kind::GitHub, &body).is_none(), "{mutation}");
        }
    }

    /// Every id in `acme/app`, typed as its prefix says: `I_` an issue, else a pull request.
    struct Typed;

    impl ObjectRepo for Typed {
        fn repo_of(&self, _: Kind, _: &str, _: u16, id: &str) -> Option<crate::forge::proxy::Node> {
            let typename = if id.starts_with("I_") {
                "Issue"
            } else {
                PULL_REQUEST
            };
            Some(crate::forge::proxy::Node::new("acme/app", typename))
        }
    }

    /// #9100: the repo a refused mutation is about is read only from ids of the type their
    /// argument takes, as [`decide`] reads them: an issue as a `pullRequestId`, or a pull request
    /// as a dequeue's `id` that is an issue, names no repo.
    #[test]
    fn the_repo_a_mutation_is_about_is_read_only_from_ids_of_the_type_their_argument_takes() {
        let app = AllowedRepo::new(Kind::GitHub, "github.com", 443, "Acme/App", "main").unwrap();
        let repos = [&app];
        let about = |query: &str| {
            let body = serde_json::to_vec(&serde_json::json!({ "query": query })).expect("json");
            mutation_repo(&repos, Some("application/json"), &body, &Typed)
        };
        for query in [
            "mutation{ closePullRequest(input:{pullRequestId:\"PR_1\"}){ clientMutationId } }",
            "mutation{ dequeuePullRequest(input:{id:\"PR_1\"}){ clientMutationId } }",
            "mutation{ closeIssue(input:{issueId:\"I_2\", duplicateIssueId:\"I_3\"}){ clientMutationId } }",
        ] {
            assert_eq!(about(query).as_deref(), Some("acme/app"), "{query}");
        }
        for query in [
            "mutation{ closePullRequest(input:{pullRequestId:\"I_2\"}){ clientMutationId } }",
            "mutation{ dequeuePullRequest(input:{id:\"I_2\"}){ clientMutationId } }",
            "mutation{ closeIssue(input:{issueId:\"PR_1\"}){ clientMutationId } }",
            "mutation{ closeIssue(input:{issueId:\"I_2\", duplicateIssueId:\"PR_1\"}){ clientMutationId } }",
        ] {
            assert_eq!(about(query), None, "{query}");
        }
    }

    /// [`Typed`], whose forge also names a head for every id, as a pull request's.
    struct TypedWithHeads;

    impl ObjectRepo for TypedWithHeads {
        fn repo_of(
            &self,
            kind: Kind,
            host: &str,
            port: u16,
            id: &str,
        ) -> Option<crate::forge::proxy::Node> {
            Typed.repo_of(kind, host, port, id)
        }

        fn pull_head(
            &self,
            _: Kind,
            _: &str,
            _: u16,
            _: PullRef<'_>,
        ) -> Option<crate::forge::proxy::PullHead> {
            Some(crate::forge::proxy::PullHead {
                repo: "acme/app".to_owned(),
                branch: "topic".to_owned(),
                oid: "1".repeat(40),
                deletes_on_merge: Some(false),
                number: Some(1),
                base_ref: Some("main".to_owned()),
            })
        }
    }

    /// #9100 with #7848: a merge whose `pullRequestId` is an issue of the chat's own repo merges
    /// no pull request the proxy can read, so its head is unread and the merge is not carried.
    #[test]
    fn a_merge_whose_pull_request_id_is_an_issue_of_the_own_repo_has_an_unread_head() {
        let app = AllowedRepo::new(Kind::GitHub, "github.com", 443, "Acme/App", "main").unwrap();
        let repos = [&app];
        let head = |id: &str| {
            let query = format!(
                "mutation{{ mergePullRequest(input:{{pullRequestId:\"{id}\", expectedHeadOid:\"{}\"}}){{ clientMutationId }} }}",
                "1".repeat(40)
            );
            let body = serde_json::to_vec(&serde_json::json!({ "query": query })).expect("json");
            merged_head(Kind::GitHub, &repos, &body, &TypedWithHeads)
        };
        assert!(matches!(head("PR_1"), MergedHead::Head { .. }), "PR_1");
        assert!(matches!(head("I_2"), MergedHead::Unread), "I_2");
    }

    /// #10668: an enqueue jumps the queue where its `jump` is given as anything but `false` or
    /// `null`, in the document, in its variables or as a variable's default, and one whose `jump`
    /// does not resolve is no head that was read.
    #[test]
    fn an_enqueue_jumps_the_queue_unless_its_jump_is_false_null_or_left_out() {
        let app = AllowedRepo::new(Kind::GitHub, "github.com", 443, "Acme/App", "main").unwrap();
        let repos = [&app];
        let jumps = |declared: &str, jump: &str, variables: Json| {
            let query = format!(
                "mutation{declared}{{ enqueuePullRequest(input:{{pullRequestId:\"PR_1\", \
                 expectedHeadOid:\"{}\"{jump}}}){{ clientMutationId }} }}",
                "1".repeat(40)
            );
            let body =
                serde_json::to_vec(&serde_json::json!({ "query": query, "variables": variables }))
                    .expect("json");
            match merged_head(Kind::GitHub, &repos, &body, &TypedWithHeads) {
                MergedHead::Head { jumps, .. } => Some(jumps.is_some()),
                MergedHead::Unread => None,
                MergedHead::Nothing => panic!("an enqueue merges: {query}"),
            }
        };
        let none = || serde_json::json!({});
        let given = |jump: Json| serde_json::json!({ "jump": jump });
        const ASKED: &str = ", jump: $jump";
        for (declared, jump, variables, said) in [
            ("", "", none(), Some(false)),
            ("", ", jump: false", none(), Some(false)),
            ("", ", jump: null", none(), Some(false)),
            ("", ", jump: true", none(), Some(true)),
            ("", ", jump: \"true\"", none(), Some(true)),
            ("", ", jump: 1", none(), Some(true)),
            ("($jump: Boolean)", ASKED, none(), Some(false)),
            ("($jump: Boolean)", ASKED, given(false.into()), Some(false)),
            ("($jump: Boolean)", ASKED, given(true.into()), Some(true)),
            ("($jump: Boolean)", ASKED, given("yes".into()), Some(true)),
            ("($jump: Boolean = true)", ASKED, none(), Some(true)),
            (
                "($jump: Boolean = true)",
                ASKED,
                given(false.into()),
                Some(false),
            ),
            ("($jump: Boolean!)", ASKED, none(), None),
            ("", ASKED, none(), None),
        ] {
            assert_eq!(
                jumps(declared, jump, variables.clone()),
                said,
                "{declared} {jump} {variables}"
            );
        }
    }

    #[test]
    fn gitlabs_reads_by_global_id_are_its_four_object_roots_each_as_its_own_type() {
        assert_eq!(gitlab_object_root("issue"), Some("Issue"));
        assert_eq!(gitlab_object_root("mergeRequest"), Some("MergeRequest"));
        assert_eq!(gitlab_object_root("note"), Some("Note"));
        assert_eq!(gitlab_object_root("milestone"), Some("Milestone"));
        for name in [
            "node",
            "nodes",
            "discussion",
            "workItem",
            "Issue",
            "issues",
            "",
        ] {
            assert_eq!(gitlab_object_root(name), None, "{name}");
        }
        assert!(root_allowed(Kind::GitLab, "issue"));
        assert!(!root_allowed(Kind::GitHub, "issue"));
        assert!(!root_allowed(Kind::GitHub, "mergeRequest"));
    }

    /// A GitLab on `gitlab.example.com:443` that places every global id as the type its id names,
    /// in `group/proj`, but number 9 in another project. Another host or port places nothing.
    struct GitLabIds;

    impl ObjectRepo for GitLabIds {
        fn repo_of(
            &self,
            kind: Kind,
            host: &str,
            port: u16,
            id: &str,
        ) -> Option<crate::forge::proxy::Node> {
            if kind != Kind::GitLab || host != "gitlab.example.com" || port != 443 {
                return None;
            }
            let (typename, number) = id.strip_prefix("gid://gitlab/")?.split_once('/')?;
            let repo = if number == "9" {
                "someone/else"
            } else {
                "group/proj"
            };
            Some(crate::forge::proxy::Node::new(repo, typename))
        }
    }

    /// What [`decide`] makes of a GitLab read of `query` with `variables`, for a chat whose one
    /// project is `group/proj` on `gitlab.example.com:port`: how many repos it touched.
    fn gitlab_read(port: u16, query: &str, variables: serde_json::Value) -> Result<usize, Refusal> {
        let project = AllowedRepo::new(
            Kind::GitLab,
            "gitlab.example.com",
            port,
            "group/proj",
            "main",
        )
        .unwrap();
        let repos = [&project];
        let body =
            serde_json::to_vec(&serde_json::json!({ "query": query, "variables": variables }))
                .expect("json");
        decide(
            Kind::GitLab,
            &repos,
            &body,
            &GitLabIds,
            &|_, _, _| false,
            false,
        )
        .map(|decided| decided.touched.len())
    }

    #[test]
    fn a_gitlab_read_by_global_id_is_carried_only_for_an_id_the_forge_places_in_the_project() {
        let none = serde_json::Value::Null;
        for query in [
            "{ issue(id: \"gid://gitlab/Issue/1\") { title } }",
            "{ mergeRequest(id: \"gid://gitlab/MergeRequest/1\") { title } }",
            "{ note(id: \"gid://gitlab/Note/1\") { body } }",
            "{ milestone(id: \"gid://gitlab/Milestone/1\") { title } }",
            "{ mine: issue(id: \"gid://gitlab/Issue/1\") { title } }",
        ] {
            assert_eq!(gitlab_read(443, query, none.clone()), Ok(1), "{query}");
        }
        let by_variable = "query($id: IssueID!) { issue(id: $id) { title } }";
        assert_eq!(
            gitlab_read(
                443,
                by_variable,
                serde_json::json!({ "id": "gid://gitlab/Issue/1" })
            ),
            Ok(1)
        );
        for (query, variables) in [
            // Another project's object, an object of another type, a type no root reads.
            (
                "{ issue(id: \"gid://gitlab/Issue/9\") { title } }",
                none.clone(),
            ),
            (
                "{ issue(id: \"gid://gitlab/MergeRequest/1\") { title } }",
                none.clone(),
            ),
            (
                "{ milestone(id: \"gid://gitlab/Issue/1\") { title } }",
                none.clone(),
            ),
            // A second argument, an argument that is not `id`, no argument, an id that is no
            // string.
            (
                "{ issue(id: \"gid://gitlab/Issue/1\", iid: \"1\") { title } }",
                none.clone(),
            ),
            (
                "{ issue(iid: \"gid://gitlab/Issue/1\") { title } }",
                none.clone(),
            ),
            ("{ issue { title } }", none.clone()),
            ("{ issue(id: 1) { title } }", none.clone()),
            // A variable another project's, or with no value.
            (
                by_variable,
                serde_json::json!({ "id": "gid://gitlab/Issue/9" }),
            ),
            (by_variable, serde_json::json!({})),
            // Two roots, one of them foreign.
            (
                "{ a: issue(id: \"gid://gitlab/Issue/1\") { title } b: issue(id: \"gid://gitlab/Issue/9\") { title } }",
                none.clone(),
            ),
        ] {
            assert_eq!(
                gitlab_read(443, query, variables),
                Err(Refusal::GraphqlOtherRepo),
                "{query}"
            );
        }
        // The same id, on a forge at another port of the same host, is placed in no project.
        assert_eq!(
            gitlab_read(
                8443,
                "{ issue(id: \"gid://gitlab/Issue/1\") { title } }",
                none
            ),
            Err(Refusal::GraphqlOtherRepo)
        );
    }

    #[test]
    fn a_release_or_tag_mutation_is_read_by_its_whole_name() {
        for name in [
            "createRelease",
            "updateRelease",
            "deleteRelease",
            "releaseCreate",
            "releaseUpdate",
            "releaseDelete",
            "releaseAssetLinkCreate",
            "releaseAssetLinkUpdate",
            "releaseAssetLinkDelete",
            "tagCreate",
            "tagDelete",
            "destroyContainerRepositoryTags",
        ] {
            assert_eq!(
                named_mutation_refusal(name),
                Refusal::ReleaseOrTag,
                "{name}"
            );
        }
        for name in [
            "createContainerProtectionTagRule",
            "updateContainerProtectionTagRule",
            "deleteContainerProtectionTagRule",
            "createContainerProtectionRepositoryRule",
            "createPackagesProtectionRule",
        ] {
            assert_eq!(named_mutation_refusal(name), Refusal::Ruleset, "{name}");
        }
        // A name that only holds the letters of `tag` or `release` is not one.
        for name in [
            "pipelineStageRetry",
            "issueSetEscalationTags",
            "createReleasePlan",
        ] {
            assert_eq!(
                named_mutation_refusal(name),
                Refusal::GraphqlUnknownMutation,
                "{name}"
            );
        }
    }
}

#[cfg(test)]
mod pin_tests {
    use super::{Kind, merges_unpinned};

    const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";

    fn doc(query: &str) -> Vec<u8> {
        serde_json::to_vec(&serde_json::json!({ "query": query })).expect("json")
    }

    /// **A pin is read from one `input` alone** (#8766): a repeated `input`, whichever of the two
    /// holds the pin, is unpinned, and so is the pin given once in each.
    #[test]
    fn a_repeated_input_is_unpinned() {
        let pinned = format!("{{pullRequestId:\"PR_1\", expectedHeadOid:\"{HEAD}\"}}");
        let bare = "{pullRequestId:\"PR_1\"}";
        for args in [
            format!("input:{pinned}, input:{bare}"),
            format!("input:{bare}, input:{pinned}"),
            format!("input:{pinned}, input:{pinned}"),
        ] {
            let body = doc(&format!(
                "mutation{{ mergePullRequest({args}){{ clientMutationId }} }}"
            ));
            assert!(merges_unpinned(Kind::GitHub, &body), "{args}");
        }
        let once = doc(&format!(
            "mutation{{ mergePullRequest(input:{pinned}){{ clientMutationId }} }}"
        ));
        assert!(!merges_unpinned(Kind::GitHub, &once));
    }

    /// **A key given twice pins nothing** (#8418): in the document, where the parser keeps the
    /// last of two, or in the variables' JSON, where `serde_json` does, the forge may read the
    /// other. Each shape is unpinned whichever of the two holds the head, and the strategy and
    /// target readers read no mutation from it.
    #[test]
    fn a_key_given_twice_in_the_document_or_its_variables_pins_nothing() {
        let other = "0000000000000000000000000000000000000000";
        let raw = |query: &str, variables: &str| {
            format!(
                "{{\"query\":{},\"variables\":{variables}}}",
                serde_json::json!(query)
            )
            .into_bytes()
        };
        let by_var = "mutation($i: MergePullRequestInput!){ mergePullRequest(input:$i){ clientMutationId } }";
        let by_oid = "mutation($o: GitObjectID!){ mergePullRequest(input:{pullRequestId:\"PR_1\", expectedHeadOid:$o}){ clientMutationId } }";
        let bodies = [
            // An input object's key, twice in the document.
            doc(&format!(
                "mutation{{ mergePullRequest(input:{{pullRequestId:\"PR_1\", expectedHeadOid:\"{other}\", expectedHeadOid:\"{HEAD}\"}}){{ clientMutationId }} }}"
            )),
            // A variable and a literal for the same key.
            raw(
                &format!(
                    "mutation($o: GitObjectID!){{ mergePullRequest(input:{{pullRequestId:\"PR_1\", expectedHeadOid:$o, expectedHeadOid:\"{HEAD}\"}}){{ clientMutationId }} }}"
                ),
                &format!("{{\"o\":\"{other}\"}}"),
            ),
            // A variable given twice in the variables' JSON.
            raw(by_oid, &format!("{{\"o\":\"{other}\",\"o\":\"{HEAD}\"}}")),
            // A key given twice in an input object the variables hold.
            raw(
                by_var,
                &format!(
                    "{{\"i\":{{\"pullRequestId\":\"PR_1\",\"expectedHeadOid\":\"{other}\",\"expectedHeadOid\":\"{HEAD}\"}}}}"
                ),
            ),
            // The same key spelled with an escape, which decodes to one key.
            raw(by_oid, &format!("{{\"o\":\"{other}\",\"\\u006f\":\"{HEAD}\"}}")),
            // The document itself given twice: the reader would read the last.
            format!(
                "{{\"query\":\"mutation{{ closePullRequest(input:{{pullRequestId:\\\"PR_1\\\"}}){{ clientMutationId }} }}\",\"query\":{}}}",
                serde_json::json!(format!(
                    "mutation{{ mergePullRequest(input:{{pullRequestId:\"PR_1\", expectedHeadOid:\"{HEAD}\"}}){{ clientMutationId }} }}"
                ))
            )
            .into_bytes(),
        ];
        for body in bodies {
            let text = String::from_utf8_lossy(&body);
            assert!(merges_unpinned(Kind::GitHub, &body), "pinned: {text}");
            assert!(super::mutation_arguments(&body).is_none(), "read: {text}");
        }
        // Each key once is pinned.
        let once = raw(by_oid, &format!("{{\"o\":\"{HEAD}\"}}"));
        assert!(!merges_unpinned(Kind::GitHub, &once));
        assert!(super::mutation_arguments(&once).is_some());
    }

    /// **A pin a level below `input`'s top is no pin** (#8766), on GitHub and on GitLab.
    #[test]
    fn a_pin_nested_a_level_deeper_is_unpinned() {
        for (kind, query) in [
            (
                Kind::GitHub,
                format!(
                    "mutation{{ mergePullRequest(input:{{pullRequestId:\"PR_1\", head:{{expectedHeadOid:\"{HEAD}\"}}}}){{ clientMutationId }} }}"
                ),
            ),
            (
                Kind::GitLab,
                format!(
                    "mutation{{ mergeRequestAccept(input:{{projectPath:\"g/p\", iid:\"3\", at:{{sha:\"{HEAD}\"}}}}){{ errors }} }}"
                ),
            ),
        ] {
            assert!(merges_unpinned(kind, &doc(&query)), "{query}");
        }
    }

    /// **Auto-merge is unpinned, pin or none** (#8766): its pin holds only as it is turned on.
    /// Turning it off merges nothing.
    #[test]
    fn auto_merge_is_unpinned_and_turning_it_off_is_not_a_merge() {
        let on = doc(&format!(
            "mutation{{ enablePullRequestAutoMerge(input:{{pullRequestId:\"PR_1\", expectedHeadOid:\"{HEAD}\"}}){{ clientMutationId }} }}"
        ));
        assert!(merges_unpinned(Kind::GitHub, &on));
        let strategy = doc(&format!(
            "mutation{{ mergeRequestAccept(input:{{projectPath:\"g/p\", iid:\"3\", sha:\"{HEAD}\", strategy: MERGE_WHEN_PIPELINE_SUCCEEDS}}){{ errors }} }}"
        ));
        assert!(merges_unpinned(Kind::GitLab, &strategy));
        let off = doc(
            "mutation{ disablePullRequestAutoMerge(input:{pullRequestId:\"PR_1\"}){ clientMutationId } }",
        );
        assert!(!merges_unpinned(Kind::GitHub, &off));
    }
}
