// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! GitHub's work items as GitHub has them: issues and their types, sub-issues, dependencies,
//! milestones, and Projects v2 boards with their items (FW-2a, FI4).
//!
//! **GitHub's own types, crate-private methods.** FW-5 defines the neutral work model, and
//! [`super::read`] maps an issue's reads onto it behind the `WorkItems` area trait (FW-6a, ADR
//! 0070 §1). The writes are not on the seam yet. Every method takes the [`Caller`] and sends its
//! requests as [`Call`]s, so either transport carries them and the routing rules hold.
//!
//! **Every field is a literal string unless charter wrote it** (charter #323): a title, a body,
//! a label or an id is a [`Field::Text`]; only numbers charter holds are [`Field::Typed`].

use serde::Deserialize;
use serde_json::Value;

use jiff::Timestamp;

use super::GitHub;
use super::graphql::{self, add_project_item, project, project_items, set_project_field};
use crate::forge::backend::{Caller, FIRST_FILL_DAYS, ForgeRef, ItemPage, LIST_PAGES, Since};
use crate::forge::transport::{Call, Field, Method};
use crate::forge::{ForgeError, LIST_TIMEOUT, quote};
use crate::work::cache::Cached;

/// An issue: the fields charter reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Issue {
    /// The REST id, which sub-issue and dependency writes name.
    pub id: u64,
    /// The GraphQL node id, which a board names.
    pub node_id: String,
    pub number: u64,
    pub title: String,
    #[serde(default)]
    pub body: Option<String>,
    /// `open` or `closed`.
    pub state: String,
    pub html_url: String,
    #[serde(default)]
    pub labels: Vec<Label>,
    #[serde(default)]
    pub milestone: Option<Milestone>,
    #[serde(default, rename = "type")]
    pub issue_type: Option<IssueType>,
    /// Why it was closed: `completed`, `not_planned`, `duplicate`; `reopened` once reopened.
    #[serde(default)]
    pub state_reason: Option<String>,
    #[serde(default)]
    pub assignees: Vec<Login>,
    /// How many issues block it and it blocks. A host without issue dependencies answers none.
    #[serde(default)]
    pub issue_dependencies_summary: Option<DependencySummary>,
    /// Present when the number is a pull request's: GitHub answers one as an issue too.
    #[serde(default)]
    pub pull_request: Option<Value>,
    /// When it last changed, as GitHub says: what the item cache keeps and a listing's cursor
    /// moves to.
    #[serde(default)]
    pub updated_at: Option<jiff::Timestamp>,
}

/// An account, by its login.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Login {
    pub login: String,
}

/// An issue's dependency counts, open and closed alike.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub struct DependencySummary {
    #[serde(default)]
    pub total_blocked_by: u64,
    #[serde(default)]
    pub total_blocking: u64,
}

impl Issue {
    /// The issue's node id, as a board takes it.
    pub fn forge_ref(&self) -> ForgeRef {
        ForgeRef(self.node_id.clone())
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Label {
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Milestone {
    pub number: u64,
    /// The GraphQL node id, which the work model carries beside the title.
    #[serde(default)]
    pub node_id: Option<String>,
    pub title: String,
    pub state: String,
    #[serde(default)]
    pub due_on: Option<String>,
}

/// A milestone as GitHub lists it, with its progress.
#[derive(Debug, Clone, Deserialize)]
struct Progress {
    number: u64,
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    due_on: Option<String>,
    state: String,
    open_issues: u64,
    closed_issues: u64,
    html_url: String,
    updated_at: String,
}

/// An organisation's issue type.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct IssueType {
    pub id: u64,
    #[serde(default)]
    pub node_id: Option<String>,
    pub name: String,
}

/// A new issue. `issue_type` is the type's name, which only an organisation's repo has.
#[derive(Debug, Clone, Default)]
pub struct NewIssue {
    pub title: String,
    pub body: Option<String>,
    pub labels: Vec<String>,
    pub milestone: Option<u64>,
    pub issue_type: Option<String>,
}

/// A change to an issue: only the fields set are sent. A label list replaces the issue's
/// labels; an empty one is not sent, since `gh api` has no field spelling for an empty list:
/// every label is taken off by a second call once the rest of the change is made.
#[derive(Debug, Clone, Default)]
pub struct IssueEdit {
    pub title: Option<String>,
    pub body: Option<String>,
    /// `open` or `closed`.
    pub state: Option<String>,
    /// Every label it carries afterwards; an empty list takes every label off.
    pub labels: Option<Vec<String>>,
    /// The milestone's number; `Some(None)` takes the issue out of its milestone.
    pub milestone: Option<Option<u64>>,
    pub issue_type: Option<String>,
}

/// A new milestone.
#[derive(Debug, Clone, Default)]
pub struct NewMilestone {
    pub title: String,
    pub description: Option<String>,
    pub due_on: Option<String>,
}

/// A Projects v2 board and the fields an item can be given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub id: ForgeRef,
    pub title: String,
    pub url: String,
    pub fields: Vec<BoardField>,
}

/// One field of a board.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardField {
    pub id: ForgeRef,
    pub name: String,
    /// A single-select field's options, `(id, name)`.
    pub options: Vec<(String, String)>,
    /// An iteration field's iterations, `(id, title, start date)`.
    pub iterations: Vec<(String, String, String)>,
}

/// One item on a board: what it is, and the value of each field it has.
#[derive(Debug, Clone, PartialEq)]
pub struct BoardItem {
    pub id: ForgeRef,
    pub content: ItemContent,
    /// `(field name, value)` for each field the item has a value in.
    pub values: Vec<(String, ItemValue)>,
}

/// What a board item is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemContent {
    /// An issue or a pull request: its node id, repo (`owner/name`), number and title.
    Issue {
        id: ForgeRef,
        repo: String,
        number: u64,
        title: String,
    },
    PullRequest {
        id: ForgeRef,
        repo: String,
        number: u64,
        title: String,
    },
    /// A draft, which lives on the board only.
    Draft { id: ForgeRef, title: String },
    /// Something charter does not read, or nothing it may see.
    Other,
}

/// A field's value on one item.
#[derive(Debug, Clone, PartialEq)]
pub enum ItemValue {
    Text(String),
    Number(f64),
    Date(String),
    /// A single-select option: its id and name.
    Option {
        id: String,
        name: String,
    },
    /// An iteration: its id and title.
    Iteration {
        id: String,
        title: String,
    },
}

/// A value to set on a board item's field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FieldValue {
    Text(String),
    /// An integer: `gh api -F` reads integers, and charter sends what both transports send
    /// alike.
    Number(i64),
    /// An ISO 8601 date.
    Date(String),
    /// A single-select option's id.
    Option(String),
    /// An iteration's id.
    Iteration(String),
}

/// A listing longer than this many pages is refused rather than read without end.
const MOST_PAGES: usize = 1000;

/// What a [`GitHub::list`] has read so far, and how many pages it may still ask.
struct Walk {
    issues: String,
    doing: String,
    pages_left: usize,
    items: Vec<Cached>,
    /// The rows read that are no item purlis can key, left out.
    skipped: usize,
}

impl Walk {
    /// The items read, each once (a page starts on the change the page before ended on, so it
    /// may read an item again), and where the next call starts.
    fn page(self, next: Mark, more: bool) -> ItemPage {
        let mut seen = std::collections::HashSet::new();
        let mut items: Vec<Cached> = self
            .items
            .into_iter()
            .rev()
            .filter(|item| seen.insert(item.key.clone()))
            .collect();
        items.reverse();
        ItemPage {
            items,
            cursor: next.to_string(),
            more,
            skipped: self.skipped,
        }
    }
}

/// How one state's pages ended.
enum Walked {
    /// They ran out, or reached the cut-off: the last change read, if any.
    Done(Option<Timestamp>),
    /// The pages were spent with more to read, from this change, at this page of it.
    Cut(Option<Timestamp>, u32),
}

/// **A [`GitHub::list`] cursor**: the change a later poll reads from (an RFC 3339 time), or,
/// in a first fill that ran out of pages among the open items, `open <from> <cut-off>`. Either
/// ends ` p<n>` when the next call starts at page `n` of that change: a hundred items or more
/// changed in its one second, and the pages before `n` were read.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Mark {
    Since {
        at: Timestamp,
        page: u32,
    },
    Open {
        from: Option<Timestamp>,
        cutoff: Timestamp,
        page: u32,
    },
}

impl Mark {
    fn parse(text: &str) -> Option<Mark> {
        let (text, page) = match text.rsplit_once(" p") {
            Some((text, page)) if page.bytes().all(|b| b.is_ascii_digit()) => {
                (text, page.parse().ok().filter(|page| *page > 1)?)
            }
            _ => (text, 1),
        };
        match text.split(' ').collect::<Vec<_>>()[..] {
            [at] => Some(Mark::Since {
                at: at.parse().ok()?,
                page,
            }),
            ["open", from, cutoff] => Some(Mark::Open {
                from: if from == "-" {
                    None
                } else {
                    Some(from.parse().ok()?)
                },
                cutoff: cutoff.parse().ok()?,
                page,
            }),
            _ => None,
        }
    }
}

impl std::fmt::Display for Mark {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let page = match self {
            Mark::Since { at, page } => {
                write!(f, "{at}")?;
                page
            }
            Mark::Open { from, cutoff, page } => {
                match from {
                    Some(from) => write!(f, "open {from} {cutoff}")?,
                    None => write!(f, "open - {cutoff}")?,
                }
                page
            }
        };
        if *page > 1 {
            write!(f, " p{page}")?;
        }
        Ok(())
    }
}

impl GitHub {
    fn issues_of(repo: &str) -> Result<String, ForgeError> {
        match repo.split_once('/') {
            Some((owner, name)) if !owner.is_empty() && !name.is_empty() && !name.contains('/') => {
                Ok(format!("repos/{}/{}/issues", quote(owner), quote(name)))
            }
            _ => Err(ForgeError::of(
                crate::forge::Failure::NotFound,
                format!("{repo} is not a GitHub repository path"),
            )),
        }
    }

    /// `call`'s answer read as `T`.
    fn typed<T: serde::de::DeserializeOwned>(
        &self,
        caller: &Caller,
        call: &Call,
        doing: &str,
    ) -> Result<T, ForgeError> {
        let answer = self.0.ask(caller, call, doing)?;
        serde_json::from_value(answer).map_err(|e| {
            ForgeError::new(format!("{doing}: the answer is not what purlis reads: {e}"))
        })
    }

    /// Every page of a REST listing at `base`, a hundred at a time, until a short page.
    fn pages<T: serde::de::DeserializeOwned>(
        &self,
        caller: &Caller,
        base: &str,
        doing: &str,
    ) -> Result<Vec<T>, ForgeError> {
        match self.pages_upto(caller, base, doing, MOST_PAGES)? {
            (out, false) => Ok(out),
            (_, true) => Err(ForgeError::new(format!(
                "{doing}: ran past {MOST_PAGES} pages"
            ))),
        }
    }

    /// [`Self::pages`], `most` pages at most, and whether there may be more: the last page
    /// read was full.
    fn pages_upto<T: serde::de::DeserializeOwned>(
        &self,
        caller: &Caller,
        base: &str,
        doing: &str,
        most: usize,
    ) -> Result<(Vec<T>, bool), ForgeError> {
        let joint = if base.contains('?') { '&' } else { '?' };
        let mut out = Vec::new();
        for page in 1..=most {
            let call = Call::get(
                format!("{base}{joint}per_page=100&page={page}"),
                LIST_TIMEOUT,
            );
            let batch: Vec<T> = self.typed(caller, &call, doing)?;
            let short = batch.len() < 100;
            out.extend(batch);
            if short {
                return Ok((out, false));
            }
        }
        Ok((out, true))
    }

    /// One GraphQL document from `queries/` and its variables, its `data` read as `T`.
    pub(super) fn graphql<T: serde::de::DeserializeOwned>(
        &self,
        caller: &Caller,
        query: &str,
        variables: Vec<Field>,
        doing: &str,
    ) -> Result<T, ForgeError> {
        let answer = self.0.ask(
            caller,
            &Call::graphql(query, variables, LIST_TIMEOUT),
            doing,
        )?;
        serde_json::from_value(answer["data"].clone()).map_err(|e| {
            ForgeError::new(format!("{doing}: the answer is not what purlis reads: {e}"))
        })
    }

    /// Issue `number` of `repo`.
    pub(crate) fn issue(
        &self,
        caller: &Caller,
        repo: &str,
        number: u64,
    ) -> Result<Issue, ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.typed(
            caller,
            &Call::get(format!("{issues}/{number}"), LIST_TIMEOUT),
            &format!("reading issue #{number} of {repo}"),
        )
    }

    /// Every issue of `repo` in `state` (`open`, `closed` or `all`). GitHub lists pull
    /// requests as issues too; they are left out.
    pub(crate) fn issues(
        &self,
        caller: &Caller,
        repo: &str,
        state: &str,
    ) -> Result<Vec<Issue>, ForgeError> {
        let issues = Self::issues_of(repo)?;
        let doing = format!("listing the issues of {repo}");
        let all: Vec<Value> =
            self.pages(caller, &format!("{issues}?state={}", quote(state)), &doing)?;
        all.into_iter()
            .filter(|i| i.get("pull_request").is_none())
            .map(|i| {
                serde_json::from_value(i).map_err(|e| {
                    ForgeError::new(format!("{doing}: an issue purlis cannot read: {e}"))
                })
            })
            .collect()
    }

    /// The items of `repo` the item cache takes, from `since`, at most [`LIST_PAGES`] pages
    /// ([`crate::forge::WorkItems::list`]).
    ///
    /// Each page is `GET repos/{o}/{r}/issues`, oldest change first, from the last change the
    /// page before ended on (GitHub's `since` takes it again, so nothing at that second is
    /// skipped, and nothing moves under a page number while an item changes). A first fill
    /// reads the open items changed before its cut-off (`state=open`), then everything changed
    /// since the cut-off (`state=all`), which is what a later poll reads from its cursor. Pull
    /// requests are read for where the next page starts, and left out.
    pub(crate) fn list(
        &self,
        caller: &Caller,
        repo: &str,
        since: Since<'_>,
    ) -> Result<ItemPage, ForgeError> {
        let issues = Self::issues_of(repo)?;
        let doing = format!("listing the items of {repo}");
        let mut walk = Walk {
            issues,
            doing,
            pages_left: LIST_PAGES,
            items: Vec::new(),
            skipped: 0,
        };
        // Where the open items start, if they are still to read; the cut-off; and the page of
        // the change the first walk starts at.
        let (open_from, cutoff, page) = match since {
            Since::First { now } => (
                Some(None),
                Timestamp::from_second(now.as_second() - FIRST_FILL_DAYS * 86_400)
                    .map_err(|e| ForgeError::new(format!("{}: {e}", walk.doing)))?,
                1,
            ),
            Since::Cursor(text) => match Mark::parse(text) {
                Some(Mark::Open { from, cutoff, page }) => (Some(from), cutoff, page),
                Some(Mark::Since { at, page }) => (None, at, page),
                None => {
                    return Err(ForgeError::new(format!(
                        "{}: {text:?} is no cursor purlis wrote",
                        walk.doing
                    )));
                }
            },
        };
        let mut all_page = page;
        if let Some(from) = open_from {
            // The open items changed before the cut-off: everything after it is read below.
            match self.walk(caller, &mut walk, "open", from, page, Some(cutoff))? {
                Walked::Done(_) => all_page = 1,
                Walked::Cut(from, page) => {
                    return Ok(walk.page(Mark::Open { from, cutoff, page }, true));
                }
            }
        }
        Ok(
            match self.walk(caller, &mut walk, "all", Some(cutoff), all_page, None)? {
                Walked::Done(last) => walk.page(
                    Mark::Since {
                        at: last.unwrap_or(cutoff),
                        page: 1,
                    },
                    false,
                ),
                Walked::Cut(from, page) => walk.page(
                    Mark::Since {
                        at: from.unwrap_or(cutoff),
                        page,
                    },
                    true,
                ),
            },
        )
    }

    /// Pages of `state` from `from`, starting at its page `page`, oldest change first, until a
    /// short page, an item changed at `until` or later, or the walk's pages are spent.
    fn walk(
        &self,
        caller: &Caller,
        walk: &mut Walk,
        state: &str,
        mut from: Option<Timestamp>,
        mut page: u32,
        until: Option<Timestamp>,
    ) -> Result<Walked, ForgeError> {
        // The page at `from`: a second, after the first, only when a whole page changed at it.
        loop {
            if walk.pages_left == 0 {
                return Ok(Walked::Cut(from, page));
            }
            walk.pages_left -= 1;
            let mut base = format!("{}?state={state}&sort=updated&direction=asc", walk.issues);
            if let Some(at) = from {
                base.push_str(&format!("&since={}", quote(&at.to_string())));
            }
            let call = Call::get(format!("{base}&per_page=100&page={page}"), LIST_TIMEOUT);
            let rows: Vec<Issue> = self.typed(caller, &call, &walk.doing)?;
            let full = rows.len() == 100;
            let mut last = None;
            for row in rows {
                let Some(at) = row.updated_at else {
                    return Err(ForgeError::new(format!(
                        "{}: GitHub answered #{} with no time it changed",
                        walk.doing, row.number
                    )));
                };
                if until.is_some_and(|until| at >= until) {
                    return Ok(Walked::Done(last.or(from)));
                }
                last = Some(at);
                if row.pull_request.is_none() {
                    // A row with no issue page to key it by is left out, not the whole listing.
                    match super::read::item_of(row, &walk.doing) {
                        Ok(item) => walk.items.push(Cached::of(item, at)),
                        Err(_) => walk.skipped += 1,
                    }
                }
            }
            if !full {
                return Ok(Walked::Done(last.or(from)));
            }
            if last == from {
                page += 1;
            } else {
                (from, page) = (last, 1);
            }
        }
    }

    /// At most `limit` issues of `repo` that GitHub's issue search matches to `words`, open and
    /// closed alike, in its order. A pull request the answer holds anyway is left out.
    pub(crate) fn search_issues(
        &self,
        caller: &Caller,
        repo: &str,
        words: &str,
        limit: u8,
        doing: &str,
    ) -> Result<Vec<Issue>, ForgeError> {
        Self::issues_of(repo)?;
        let query = format!("repo:{repo} is:issue {words}");
        let answer = self.0.ask(
            caller,
            &Call::get(
                format!("search/issues?q={}&per_page={limit}", quote(&query)),
                LIST_TIMEOUT,
            ),
            doing,
        )?;
        let Some(items) = answer["items"].as_array() else {
            return Err(ForgeError::new(format!(
                "{doing}: GitHub answered no list of issues"
            )));
        };
        items
            .iter()
            .filter(|i| i.get("pull_request").is_none())
            .take(usize::from(limit))
            .map(|i| {
                serde_json::from_value(i.clone()).map_err(|e| {
                    ForgeError::new(format!("{doing}: an issue purlis cannot read: {e}"))
                })
            })
            .collect()
    }

    pub(crate) fn create_issue(
        &self,
        caller: &Caller,
        repo: &str,
        new: &NewIssue,
    ) -> Result<Issue, ForgeError> {
        let issues = Self::issues_of(repo)?;
        let mut fields = vec![Field::text("title", &new.title)];
        if let Some(body) = &new.body {
            fields.push(Field::text("body", body));
        }
        fields.extend(new.labels.iter().map(|l| Field::text("labels[]", l)));
        if let Some(milestone) = new.milestone {
            fields.push(Field::typed("milestone", &milestone.to_string()));
        }
        if let Some(kind) = &new.issue_type {
            fields.push(Field::text("type", kind));
        }
        self.typed(
            caller,
            &Call::write(Method::Post, issues, fields),
            &format!("opening an issue in {repo}"),
        )
    }

    pub(crate) fn update_issue(
        &self,
        caller: &Caller,
        repo: &str,
        number: u64,
        edit: &IssueEdit,
    ) -> Result<Issue, ForgeError> {
        let issues = Self::issues_of(repo)?;
        let mut fields = Vec::new();
        for (name, value) in [
            ("title", &edit.title),
            ("body", &edit.body),
            ("state", &edit.state),
            ("type", &edit.issue_type),
        ] {
            if let Some(value) = value {
                fields.push(Field::text(name, value));
            }
        }
        let doing = format!("changing issue #{number} of {repo}");
        // A form field with no value names no empty list, so taking every label off is GitHub's
        // own call for it. It goes after the change, so a change GitHub refuses takes nothing
        // off.
        let clear_labels = matches!(&edit.labels, Some(labels) if labels.is_empty());
        if let Some(labels) = &edit.labels {
            fields.extend(labels.iter().map(|l| Field::text("labels[]", l)));
        }
        match edit.milestone {
            Some(Some(milestone)) => {
                fields.push(Field::typed("milestone", &milestone.to_string()));
            }
            Some(None) => fields.push(Field::typed("milestone", "null")),
            None => {}
        }
        let mut issue: Issue = self.typed(
            caller,
            &Call::write(Method::Patch, format!("{issues}/{number}"), fields),
            &doing,
        )?;
        if clear_labels {
            // GitHub answers 204 with no body, so nothing is read as JSON here.
            let answer = self.0.sent(
                caller,
                &Call::write(
                    Method::Delete,
                    format!("{issues}/{number}/labels"),
                    Vec::new(),
                ),
                &doing,
            )?;
            if !answer.ok() {
                return Err(ForgeError::of(
                    answer.failure(),
                    format!(
                        "{doing}: the change was made, but taking its labels off failed: {}",
                        answer.said(self.0.kind())
                    ),
                ));
            }
            issue.labels.clear();
        }
        Ok(issue)
    }

    /// The sub-issues of issue `parent`.
    pub(crate) fn sub_issues(
        &self,
        caller: &Caller,
        repo: &str,
        parent: u64,
    ) -> Result<Vec<Issue>, ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.pages(
            caller,
            &format!("{issues}/{parent}/sub_issues"),
            &format!("listing the sub-issues of #{parent} of {repo}"),
        )
    }

    /// Make the issue whose REST id is `child_id` a sub-issue of `parent`.
    pub(crate) fn add_sub_issue(
        &self,
        caller: &Caller,
        repo: &str,
        parent: u64,
        child_id: u64,
    ) -> Result<(), ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.0
            .ask(
                caller,
                &Call::write(
                    Method::Post,
                    format!("{issues}/{parent}/sub_issues"),
                    vec![Field::typed("sub_issue_id", &child_id.to_string())],
                ),
                &format!("adding a sub-issue to #{parent} of {repo}"),
            )
            .map(|_| ())
    }

    pub(crate) fn remove_sub_issue(
        &self,
        caller: &Caller,
        repo: &str,
        parent: u64,
        child_id: u64,
    ) -> Result<(), ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.0
            .ask(
                caller,
                &Call::write(
                    Method::Delete,
                    format!("{issues}/{parent}/sub_issue"),
                    vec![Field::typed("sub_issue_id", &child_id.to_string())],
                ),
                &format!("removing a sub-issue from #{parent} of {repo}"),
            )
            .map(|_| ())
    }

    /// The issues that block issue `number`.
    pub(crate) fn blocked_by(
        &self,
        caller: &Caller,
        repo: &str,
        number: u64,
    ) -> Result<Vec<Issue>, ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.pages(
            caller,
            &format!("{issues}/{number}/dependencies/blocked_by"),
            &format!("listing what blocks #{number} of {repo}"),
        )
    }

    /// Mark issue `number` as blocked by the issue whose REST id is `blocker_id`.
    pub(crate) fn add_blocked_by(
        &self,
        caller: &Caller,
        repo: &str,
        number: u64,
        blocker_id: u64,
    ) -> Result<(), ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.0
            .ask(
                caller,
                &Call::write(
                    Method::Post,
                    format!("{issues}/{number}/dependencies/blocked_by"),
                    vec![Field::typed("issue_id", &blocker_id.to_string())],
                ),
                &format!("marking #{number} of {repo} blocked"),
            )
            .map(|_| ())
    }

    /// The issues that issue `number` blocks.
    pub(crate) fn blocking(
        &self,
        caller: &Caller,
        repo: &str,
        number: u64,
    ) -> Result<Vec<Issue>, ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.pages(
            caller,
            &format!("{issues}/{number}/dependencies/blocking"),
            &format!("listing what #{number} of {repo} blocks"),
        )
    }

    pub(crate) fn remove_blocked_by(
        &self,
        caller: &Caller,
        repo: &str,
        number: u64,
        blocker_id: u64,
    ) -> Result<(), ForgeError> {
        let issues = Self::issues_of(repo)?;
        self.0
            .ask(
                caller,
                &Call::write(
                    Method::Delete,
                    format!("{issues}/{number}/dependencies/blocked_by/{blocker_id}"),
                    Vec::new(),
                ),
                &format!("unblocking #{number} of {repo}"),
            )
            .map(|_| ())
    }

    /// The issue types organisation `org` has.
    pub(crate) fn issue_types(
        &self,
        caller: &Caller,
        org: &str,
    ) -> Result<Vec<IssueType>, ForgeError> {
        self.typed(
            caller,
            &Call::get(format!("orgs/{}/issue-types", quote(org)), LIST_TIMEOUT),
            &format!("reading the issue types of {org}"),
        )
    }

    /// Every milestone of `repo`, open and closed.
    pub(crate) fn milestones(
        &self,
        caller: &Caller,
        repo: &str,
    ) -> Result<Vec<Milestone>, ForgeError> {
        let issues = Self::issues_of(repo)?;
        let repo_path = issues.trim_end_matches("/issues");
        self.pages(
            caller,
            &format!("{repo_path}/milestones?state=all"),
            &format!("listing the milestones of {repo}"),
        )
    }

    /// The milestones of `repo` with their progress: the open ones, or with `all` every one.
    pub(crate) fn milestone_progress(
        &self,
        caller: &Caller,
        repo: &str,
        all: bool,
    ) -> Result<crate::forge::backend::Milestones, ForgeError> {
        let issues = Self::issues_of(repo)?;
        let repo_path = issues.trim_end_matches("/issues");
        let state = if all { "all" } else { "open" };
        let (listed, cut): (Vec<Progress>, bool) = self.pages_upto(
            caller,
            &format!("{repo_path}/milestones?state={state}"),
            &format!("listing the milestones of {repo}"),
            crate::forge::backend::MILESTONE_PAGES,
        )?;
        let listed = listed
            .into_iter()
            .map(|m| crate::forge::backend::MilestoneProgress {
                number: m.number,
                title: m.title,
                description: m.description.unwrap_or_default(),
                due_on: m.due_on,
                state: m.state,
                open_issues: m.open_issues,
                closed_issues: m.closed_issues,
                url: m.html_url,
                updated_at: m.updated_at,
            })
            .collect();
        Ok(crate::forge::backend::Milestones { listed, cut })
    }

    pub(crate) fn create_milestone(
        &self,
        caller: &Caller,
        repo: &str,
        new: &NewMilestone,
    ) -> Result<Milestone, ForgeError> {
        let issues = Self::issues_of(repo)?;
        let repo_path = issues.trim_end_matches("/issues");
        let mut fields = vec![Field::text("title", &new.title)];
        if let Some(description) = &new.description {
            fields.push(Field::text("description", description));
        }
        if let Some(due) = &new.due_on {
            fields.push(Field::text("due_on", due));
        }
        self.typed(
            caller,
            &Call::write(Method::Post, format!("{repo_path}/milestones"), fields),
            &format!("making a milestone in {repo}"),
        )
    }

    /// Board `number` of `owner` (an organisation or a user), with its fields.
    pub(crate) fn board(
        &self,
        caller: &Caller,
        owner: &str,
        number: u64,
    ) -> Result<Board, ForgeError> {
        let doing = format!("reading board {number} of {owner}");
        let data: project::ResponseData = self.graphql(
            caller,
            graphql::project::QUERY,
            vec![
                Field::text("owner", owner),
                Field::typed("number", &number.to_string()),
            ],
            &doing,
        )?;
        use project::ProjectRepositoryOwner as On;
        let board = data.repository_owner.and_then(|o| match o {
            On::Organization(org) => org.project_v2,
            On::User(user) => user.project_v2,
        });
        board.map(board_of).ok_or_else(|| {
            ForgeError::of(
                crate::forge::Failure::NotFound,
                format!("{doing}: there is no such board"),
            )
        })
    }

    /// Every item on board `number` of `owner`, with each field's value (FI4).
    pub(crate) fn board_items(
        &self,
        caller: &Caller,
        owner: &str,
        number: u64,
    ) -> Result<Vec<BoardItem>, ForgeError> {
        let doing = format!("reading the items of board {number} of {owner}");
        let mut out = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MOST_PAGES {
            let mut variables = vec![
                Field::text("owner", owner),
                Field::typed("number", &number.to_string()),
            ];
            if let Some(cursor) = &after {
                variables.push(Field::text("after", cursor));
            }
            let data: project_items::ResponseData =
                self.graphql(caller, graphql::project_items::QUERY, variables, &doing)?;
            use project_items::ProjectItemsRepositoryOwner as On;
            let items = data
                .repository_owner
                .and_then(|o| match o {
                    On::Organization(org) => org.project_v2,
                    On::User(user) => user.project_v2,
                })
                .map(|board| board.items)
                .ok_or_else(|| {
                    ForgeError::of(
                        crate::forge::Failure::NotFound,
                        format!("{doing}: there is no such board"),
                    )
                })?;
            out.extend(
                items
                    .nodes
                    .unwrap_or_default()
                    .into_iter()
                    .flatten()
                    .map(item_of),
            );
            match (items.page_info.has_next_page, items.page_info.end_cursor) {
                (true, Some(cursor)) => after = Some(cursor),
                _ => return Ok(out),
            }
        }
        Err(ForgeError::new(format!(
            "{doing}: ran past {MOST_PAGES} pages"
        )))
    }

    /// Put the issue or pull request `content` on board `board`; the item's id.
    pub(crate) fn add_to_board(
        &self,
        caller: &Caller,
        board: &ForgeRef,
        content: &ForgeRef,
    ) -> Result<ForgeRef, ForgeError> {
        let doing = "putting an item on a board";
        let data: add_project_item::ResponseData = self.graphql(
            caller,
            graphql::add_project_item::QUERY,
            vec![
                Field::text("project", &board.0),
                Field::text("content", &content.0),
            ],
            doing,
        )?;
        data.add_project_v2_item_by_id
            .and_then(|p| p.item)
            .map(|item| ForgeRef(item.id))
            .ok_or_else(|| ForgeError::new(format!("{doing}: the board named no item")))
    }

    /// Set `field` of `item` on `board` to `value`.
    pub(crate) fn set_board_field(
        &self,
        caller: &Caller,
        board: &ForgeRef,
        item: &ForgeRef,
        field: &ForgeRef,
        value: &FieldValue,
    ) -> Result<(), ForgeError> {
        let value = match value {
            FieldValue::Text(t) => Field::text("value[text]", t),
            FieldValue::Number(n) => Field::typed("value[number]", &n.to_string()),
            FieldValue::Date(d) => Field::text("value[date]", d),
            FieldValue::Option(o) => Field::text("value[singleSelectOptionId]", o),
            FieldValue::Iteration(i) => Field::text("value[iterationId]", i),
        };
        let _: set_project_field::ResponseData = self.graphql(
            caller,
            graphql::set_project_field::QUERY,
            vec![
                Field::text("project", &board.0),
                Field::text("item", &item.0),
                Field::text("field", &field.0),
                value,
            ],
            "setting a board field",
        )?;
        Ok(())
    }
}

fn board_of(board: project::Board) -> Board {
    use project::BoardFieldsNodes as F;
    let fields = board
        .fields
        .nodes
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .map(|node| match node {
            F::ProjectV2Field(f) => BoardField {
                id: ForgeRef(f.id),
                name: f.name,
                options: Vec::new(),
                iterations: Vec::new(),
            },
            F::ProjectV2SingleSelectField(f) => BoardField {
                id: ForgeRef(f.id),
                name: f.name,
                options: f.options.into_iter().map(|o| (o.id, o.name)).collect(),
                iterations: Vec::new(),
            },
            F::ProjectV2IterationField(f) => BoardField {
                id: ForgeRef(f.id),
                name: f.name,
                options: Vec::new(),
                iterations: f
                    .configuration
                    .iterations
                    .into_iter()
                    .map(|i| (i.id, i.title, i.start_date))
                    .collect(),
            },
        })
        .collect();
    Board {
        id: ForgeRef(board.id),
        title: board.title,
        url: board.url,
        fields,
    }
}

fn field_name(field: project_items::FieldName) -> String {
    use project_items::FieldName as N;
    match field {
        N::ProjectV2Field(f) => f.name,
        N::ProjectV2SingleSelectField(f) => f.name,
        N::ProjectV2IterationField(f) => f.name,
    }
}

fn item_of(item: project_items::ItemsItemsNodes) -> BoardItem {
    use project_items::ItemsItemsNodesContent as C;
    use project_items::ItemsItemsNodesFieldValuesNodes as V;
    let content = match item.content {
        Some(C::Issue(i)) => ItemContent::Issue {
            id: ForgeRef(i.id),
            repo: i.repository.name_with_owner,
            number: u64::try_from(i.number).unwrap_or_default(),
            title: i.title,
        },
        Some(C::PullRequest(p)) => ItemContent::PullRequest {
            id: ForgeRef(p.id),
            repo: p.repository.name_with_owner,
            number: u64::try_from(p.number).unwrap_or_default(),
            title: p.title,
        },
        Some(C::DraftIssue(d)) => ItemContent::Draft {
            id: ForgeRef(d.id),
            title: d.title,
        },
        None => ItemContent::Other,
    };
    let values = item
        .field_values
        .nodes
        .unwrap_or_default()
        .into_iter()
        .flatten()
        .filter_map(|node| match node {
            V::ProjectV2ItemFieldTextValue(v) => {
                Some((field_name(v.field), ItemValue::Text(v.text?)))
            }
            V::ProjectV2ItemFieldNumberValue(v) => {
                Some((field_name(v.field), ItemValue::Number(v.number?)))
            }
            V::ProjectV2ItemFieldDateValue(v) => {
                Some((field_name(v.field), ItemValue::Date(v.date?)))
            }
            V::ProjectV2ItemFieldSingleSelectValue(v) => Some((
                field_name(v.field),
                ItemValue::Option {
                    id: v.option_id?,
                    name: v.name?,
                },
            )),
            V::ProjectV2ItemFieldIterationValue(v) => Some((
                field_name(v.field),
                ItemValue::Iteration {
                    id: v.iteration_id,
                    title: v.title,
                },
            )),
            _ => None,
        })
        .collect();
    BoardItem {
        id: ForgeRef(item.id),
        content,
        values,
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use serde_json::json;

    use super::*;
    use crate::forge::backend::{Asker, Fixed};
    use crate::forge::recorded::Recorded;
    use crate::forge::{Forge, Kind};

    /// GitHub over these recorded exchanges, and the recording to check afterwards.
    fn over(exchanges: Value) -> (GitHub, Arc<Recorded>) {
        let text = json!({"source": "GitHub REST API version 2022-11-28 and GraphQL schema",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let github = GitHub(Asker {
            forge: Forge::default_of(Kind::GitHub),
            transports: Arc::new(Fixed(recorded.clone())),
        });
        (github, recorded)
    }

    fn spent(recorded: &Recorded) {
        assert_eq!(recorded.unspent(), Vec::new(), "recorded and never asked");
    }

    fn rest(method: Option<&str>, path: &str, fields: Value, out: Value) -> Value {
        json!({"call": {"endpoint": {"rest": {"method": method, "path": path}}, "fields": fields},
               "reply": {"code": 0, "out": out.to_string()}})
    }

    fn gql(query: &str, variables: Value, out: Value) -> Value {
        let mut fields = vec![json!({"text": ["query", query]})];
        fields.extend(variables.as_array().unwrap().iter().cloned());
        json!({"call": {"endpoint": "graphql", "fields": fields},
               "reply": {"code": 0, "out": out.to_string()}})
    }

    fn issue(number: u64, title: &str) -> Value {
        json!({"id": 1000 + number, "node_id": format!("I_{number}"), "number": number,
               "title": title, "body": null, "state": "open",
               "html_url": format!("https://github.com/o/r/issues/{number}"),
               "labels": [{"name": "bug"}], "milestone": null,
               "type": {"id": 7, "node_id": "IT_7", "name": "Bug"}})
    }

    fn me() -> Caller {
        Caller::command()
    }

    /// Issue `number` of `o/r` in `state`, last changed at `at`.
    fn changed(number: u64, state: &str, at: &str) -> Value {
        let mut row = issue(number, &format!("#{number}"));
        row["state"] = json!(state);
        row["updated_at"] = json!(at);
        row
    }

    /// Pull request `number` of `o/r`, as the issues listing answers it, last changed at `at`.
    fn pull(number: u64, at: &str) -> Value {
        let mut row = changed(number, "open", at);
        row["html_url"] = json!(format!("https://github.com/o/r/pull/{number}"));
        row["pull_request"] =
            json!({"url": format!("https://api.github.com/repos/o/r/pulls/{number}")});
        row
    }

    /// The listing page `GET repos/o/r/issues` answers for `state` from `since`.
    fn listing(state: &str, since: Option<&str>, page: u32, rows: Vec<Value>) -> Value {
        let since = since
            .map(|at| format!("&since={}", crate::forge::quote(at)))
            .unwrap_or_default();
        rest(
            None,
            &format!(
                "repos/o/r/issues?state={state}&sort=updated&direction=asc{since}&per_page=100&page={page}"
            ),
            json!([]),
            Value::Array(rows),
        )
    }

    /// A full page: a hundred items numbered from `first`, in `state`, changed a minute apart
    /// from `start`.
    fn hundred(first: u64, state: &str, start: &str) -> Vec<Value> {
        let start: jiff::Timestamp = start.parse().unwrap();
        (0..100)
            .map(|i| {
                let at = start + jiff::SignedDuration::from_mins(i);
                changed(first + i as u64, state, &at.to_string())
            })
            .collect()
    }

    fn numbers(page: &ItemPage) -> Vec<u64> {
        page.items
            .iter()
            .map(|item| {
                let (_, n) = item.key.as_str().rsplit_once('#').unwrap();
                n.parse().unwrap()
            })
            .collect()
    }

    fn listed(github: &GitHub, since: Since<'_>) -> ItemPage {
        use crate::forge::WorkItems;
        WorkItems::list(github, &me(), "o/r", since).unwrap()
    }

    /// Ruling P5: a first fill reads every open item and the closed ones changed in the last 90
    /// days, and stops after five pages, saying there is more, with a cursor to go on from.
    #[test]
    fn a_first_fill_stops_at_its_bound() {
        // 2026-12-09 less 90 days is 2026-09-10.
        let cutoff = "2026-09-10T00:00:00Z";
        let mut later = hundred(300, "closed", "2026-09-20T00:00:00Z");
        later[0] = changed(200, "open", "2026-09-20T00:00:00Z");
        let (github, recorded) = over(json!([
            // The open items changed before the cut-off, oldest first...
            listing("open", None, 1, hundred(1, "open", "2026-01-01T00:00:00Z")),
            // ...from the last one read, until one changed after the cut-off.
            listing(
                "open",
                Some("2026-01-01T01:39:00Z"),
                1,
                vec![
                    changed(100, "open", "2026-01-01T01:39:00Z"),
                    changed(200, "open", "2026-09-20T00:00:00Z"),
                ]
            ),
            // Then everything changed since the cut-off, open and closed alike. A closed item
            // changed before it is never asked for.
            listing("all", Some(cutoff), 1, hundred(1000, "closed", cutoff)),
            listing(
                "all",
                Some("2026-09-10T01:39:00Z"),
                1,
                hundred(1099, "closed", "2026-09-10T01:39:00Z")
            ),
            // The fifth page is full: the fill goes on from its last change.
            listing("all", Some("2026-09-10T03:18:00Z"), 1, later),
        ]));
        let page = listed(
            &github,
            Since::First {
                now: "2026-12-09T00:00:00Z".parse().unwrap(),
            },
        );
        spent(&recorded);
        assert!(page.more, "five full pages leave more to read");
        assert_eq!(page.cursor, "2026-09-20T01:39:00Z");
        let read = numbers(&page);
        // Each item once, though a page starts on the item the page before ended on.
        assert_eq!(read.len(), 100 + 199 + 100);
        assert_eq!(read[..2], [1, 2]);
        assert_eq!(read[99..101], [100, 1000]);
        assert_eq!(read[298..301], [1198, 200, 301]);
        // The fill goes on from that cursor, and reads only what changed since.
        let (github, recorded) = over(json!([listing(
            "all",
            Some("2026-09-20T01:39:00Z"),
            1,
            vec![changed(399, "closed", "2026-09-20T01:39:00Z")]
        )]));
        let rest = listed(&github, Since::Cursor(&page.cursor));
        spent(&recorded);
        assert_eq!((numbers(&rest), rest.more), (vec![399], false));
    }

    /// A first fill that spends its pages among the open items goes on among them at its next
    /// call, with the same cut-off.
    #[test]
    fn a_first_fill_cut_among_the_open_items_goes_on_from_its_cursor() {
        let mut pages = vec![listing(
            "open",
            None,
            1,
            hundred(1, "open", "2025-01-01T00:00:00Z"),
        )];
        for (n, from) in [
            (101, "2025-01-01T01:39:00Z"),
            (201, "2025-01-01T03:18:00Z"),
            (301, "2025-01-01T04:57:00Z"),
            (401, "2025-01-01T06:36:00Z"),
        ] {
            pages.push(listing("open", Some(from), 1, hundred(n, "open", from)));
        }
        let (github, recorded) = over(Value::Array(pages));
        let page = listed(
            &github,
            Since::First {
                now: "2026-12-09T00:00:00Z".parse().unwrap(),
            },
        );
        spent(&recorded);
        assert!(page.more);
        assert_eq!(
            page.cursor,
            "open 2025-01-01T08:15:00Z 2026-09-10T00:00:00Z"
        );
        let (github, recorded) = over(json!([
            listing(
                "open",
                Some("2025-01-01T08:15:00Z"),
                1,
                vec![changed(9, "open", "2026-01-01T00:00:00Z")]
            ),
            listing("all", Some("2026-09-10T00:00:00Z"), 1, vec![]),
        ]));
        let rest = listed(&github, Since::Cursor(&page.cursor));
        spent(&recorded);
        // No change since the cut-off: the next poll reads from it.
        assert_eq!(
            (numbers(&rest), rest.cursor.as_str(), rest.more),
            (vec![9], "2026-09-10T00:00:00Z", false)
        );
    }

    /// A later poll asks only for what changed since its cursor, open and closed alike, and a
    /// poll that finds nothing keeps the cursor it was given.
    #[test]
    fn a_later_poll_reads_only_what_changed_since_its_cursor() {
        let since = "2026-12-01T00:00:00Z";
        let (github, recorded) = over(json!([
            listing(
                "all",
                Some(since),
                1,
                vec![
                    changed(7, "closed", "2026-12-02T10:00:00Z"),
                    changed(3, "open", "2026-12-03T11:30:00Z"),
                ]
            ),
            listing("all", Some("2026-12-03T11:30:00Z"), 1, vec![]),
        ]));
        let page = listed(&github, Since::Cursor(since));
        assert_eq!(numbers(&page), [7, 3]);
        assert_eq!(page.items[0].state, crate::work::State::Closed);
        assert_eq!(page.items[1].updated_at.to_string(), "2026-12-03T11:30:00Z");
        assert_eq!(
            (page.cursor.as_str(), page.more),
            ("2026-12-03T11:30:00Z", false)
        );
        let quiet = listed(&github, Since::Cursor(&page.cursor));
        assert_eq!(
            (quiet.items.len(), quiet.cursor.as_str(), quiet.more),
            (0, "2026-12-03T11:30:00Z", false)
        );
        spent(&recorded);
        // A cursor purlis did not write is refused before anything is asked.
        let refused =
            crate::forge::WorkItems::list(&github, &me(), "o/r", Since::Cursor("not a cursor"))
                .unwrap_err();
        assert!(
            refused.to_string().contains("no cursor purlis wrote"),
            "{refused}"
        );
    }

    /// GitHub's issues listing answers pull requests too: they are no item, yet the cursor
    /// moves past them, so a poll never reads them again.
    #[test]
    fn pull_requests_are_not_items() {
        let since = "2026-12-01T00:00:00Z";
        let (github, recorded) = over(json!([listing(
            "all",
            Some(since),
            1,
            vec![
                changed(5, "open", "2026-12-01T09:00:00Z"),
                pull(6, "2026-12-02T09:00:00Z"),
            ]
        )]));
        let page = listed(&github, Since::Cursor(since));
        spent(&recorded);
        assert_eq!(numbers(&page), [5]);
        assert!(page.items[0].url.ends_with("/issues/5"));
        assert_eq!(page.cursor, "2026-12-02T09:00:00Z");
    }

    /// `count` items numbered from `first`, all changed in the one second `at`: issues, or
    /// pull requests when `pulls`.
    fn one_second(first: u64, count: u64, at: &str, pulls: bool) -> Vec<Value> {
        (first..first + count)
            .map(|n| {
                if pulls {
                    pull(n, at)
                } else {
                    changed(n, "open", at)
                }
            })
            .collect()
    }

    /// More than a hundred items changed in one second fill a page and spill over into the
    /// next: a call whose pages run out between the two goes on at the second page of that
    /// second, not at its first again.
    #[test]
    fn a_cut_inside_a_crowded_second_goes_on_at_its_next_page() {
        let at = "2026-12-01T12:00:00Z";
        // Four pages that move on, the fourth ending at `at`...
        let mut pages = vec![];
        let mut from = "2026-12-01T00:00:00Z".to_string();
        for n in 0..4u64 {
            let mut rows = hundred(1 + 100 * n, "open", &from);
            if n == 3 {
                rows[99] = changed(400, "open", at);
            }
            let next = rows[99]["updated_at"].as_str().unwrap().to_string();
            pages.push(listing("all", Some(&from), 1, rows));
            from = next;
        }
        // ...and a fifth, all in that second, which takes the walk's last page.
        let mut crowded = vec![changed(400, "open", at)];
        crowded.extend(one_second(1000, 99, at, false));
        pages.push(listing("all", Some(at), 1, crowded));
        let (github, recorded) = over(Value::Array(pages));
        let page = listed(&github, Since::Cursor("2026-12-01T00:00:00Z"));
        spent(&recorded);
        assert!(page.more);
        assert_eq!(page.cursor, format!("{at} p2"));
        // The next call reads that second's second page, and no page before it again.
        let (github, recorded) = over(json!([listing(
            "all",
            Some(at),
            2,
            one_second(1099, 30, at, false)
        )]));
        let rest = listed(&github, Since::Cursor(&page.cursor));
        spent(&recorded);
        assert_eq!(numbers(&rest), (1099..1129).collect::<Vec<_>>());
        assert_eq!((rest.cursor.as_str(), rest.more), (at, false));
    }

    /// Five hundred items or more changed in one second fill every page a call may ask: the
    /// next call reads on from the page after them, so the listing moves and ends rather than
    /// reading the same five pages for ever.
    #[test]
    fn five_hundred_items_in_one_second_are_read_across_calls() {
        let at = "2026-12-01T12:00:00Z";
        let pages: Vec<Value> = (0..5u32)
            .map(|p| {
                listing(
                    "all",
                    Some(at),
                    p + 1,
                    one_second(1 + 100 * u64::from(p), 100, at, false),
                )
            })
            .collect();
        let (github, recorded) = over(Value::Array(pages));
        let page = listed(&github, Since::Cursor(at));
        spent(&recorded);
        assert_eq!(numbers(&page), (1..=500).collect::<Vec<_>>());
        assert_eq!(
            (page.cursor.as_str(), page.more),
            ("2026-12-01T12:00:00Z p6", true)
        );
        let mut last = one_second(501, 20, at, false);
        last.push(changed(9, "closed", "2026-12-01T12:00:05Z"));
        let (github, recorded) = over(json!([listing("all", Some(at), 6, last)]));
        let rest = listed(&github, Since::Cursor(&page.cursor));
        spent(&recorded);
        assert_eq!(rest.items.len(), 21);
        assert_eq!(
            (rest.cursor.as_str(), rest.more),
            ("2026-12-01T12:00:05Z", false)
        );
        // A first fill cut in such a second among the open items keeps its page the same way.
        let at = "2026-03-01T12:00:00Z";
        let pages: Vec<Value> = (0..5u32)
            .map(|p| {
                let since = (p > 0).then_some(at);
                let page = if p == 0 { 1 } else { p };
                let first = 1 + 100 * u64::from(p);
                let mut rows = one_second(first, 100, at, false);
                if p == 1 {
                    // The first page ended on `at`: the second asks from it, at its page 1.
                    rows[0] = changed(100, "open", at);
                }
                listing("open", since, page, rows)
            })
            .collect();
        let (github, recorded) = over(Value::Array(pages));
        let page = listed(
            &github,
            Since::First {
                now: "2026-12-09T00:00:00Z".parse().unwrap(),
            },
        );
        spent(&recorded);
        assert_eq!(
            (page.cursor.as_str(), page.more),
            ("open 2026-03-01T12:00:00Z 2026-09-10T00:00:00Z p5", true)
        );
    }

    /// A whole page of pull requests in one second is no item, yet it moves the listing to
    /// the next page all the same.
    #[test]
    fn a_full_page_of_pull_requests_in_one_second_moves_the_page() {
        let at = "2026-12-01T12:00:00Z";
        let pages: Vec<Value> = (0..5u32)
            .map(|p| {
                listing(
                    "all",
                    Some(at),
                    p + 1,
                    one_second(1 + 100 * u64::from(p), 100, at, true),
                )
            })
            .collect();
        let (github, recorded) = over(Value::Array(pages));
        let page = listed(&github, Since::Cursor(at));
        spent(&recorded);
        assert_eq!(
            (page.items.len(), page.cursor.as_str(), page.more),
            (0, "2026-12-01T12:00:00Z p6", true)
        );
        let (github, recorded) = over(json!([listing(
            "all",
            Some(at),
            6,
            vec![changed(7, "open", at)]
        )]));
        let rest = listed(&github, Since::Cursor(&page.cursor));
        spent(&recorded);
        assert_eq!((numbers(&rest), rest.more), (vec![7], false));
    }

    /// A cursor's page is read only as a number from one up: anything else is refused before
    /// anything is asked, as is a cursor purlis did not write.
    #[test]
    fn a_cursor_with_a_malformed_page_is_refused() {
        let (github, recorded) = over(json!([]));
        for cursor in [
            "2026-12-01T12:00:00Z p0",
            "2026-12-01T12:00:00Z p",
            "2026-12-01T12:00:00Z p2&per_page=1",
            "2026-12-01T12:00:00Z 2",
            "2026-12-01T12:00:00Z p2 p3",
            "open - 2026-09-10T00:00:00Z px",
            "2026-12-01T12:00:00Z p99999999999999999999",
        ] {
            let refused =
                crate::forge::WorkItems::list(&github, &me(), "o/r", Since::Cursor(cursor))
                    .unwrap_err();
            assert!(
                refused.to_string().contains("no cursor purlis wrote"),
                "{cursor}: {refused}"
            );
        }
        spent(&recorded);
    }

    /// A row purlis cannot key is left out and counted, and the rest of the listing is read.
    #[test]
    fn a_row_with_no_page_to_key_it_by_is_skipped_and_counted() {
        let since = "2026-12-01T00:00:00Z";
        let mut odd = changed(4, "open", "2026-12-01T08:00:00Z");
        odd["html_url"] = json!("https://github.com/o/r/discussions/4");
        let (github, recorded) = over(json!([listing(
            "all",
            Some(since),
            1,
            vec![odd, changed(5, "open", "2026-12-01T09:00:00Z")]
        )]));
        let page = listed(&github, Since::Cursor(since));
        spent(&recorded);
        assert_eq!((numbers(&page), page.skipped), (vec![5], 1));
        assert_eq!(page.cursor, "2026-12-01T09:00:00Z");
    }

    #[test]
    fn issues_are_listed_without_pull_requests_and_written_with_their_type_as_literals() {
        let mut pr = issue(2, "a PR");
        pr["pull_request"] = json!({"url": "x"});
        let (github, recorded) = over(json!([
            rest(
                None,
                "repos/o/r/issues?state=open&per_page=100&page=1",
                json!([]),
                json!([issue(1, "one"), pr])
            ),
            rest(
                Some("POST"),
                "repos/o/r/issues",
                json!([{"text": ["title", "@not-a-file"]}, {"text": ["labels[]", "bug"]},
                        {"typed": ["milestone", "3"]}, {"text": ["type", "Bug"]}]),
                issue(3, "@not-a-file")
            ),
            rest(
                Some("PATCH"),
                "repos/o/r/issues/3",
                json!([{"text": ["state", "closed"]}]),
                issue(3, "@not-a-file")
            ),
        ]));
        let open = github.issues(&me(), "o/r", "open").unwrap();
        assert_eq!(open.len(), 1);
        assert_eq!(open[0].issue_type.as_ref().unwrap().name, "Bug");
        let made = github
            .create_issue(
                &me(),
                "o/r",
                &NewIssue {
                    title: "@not-a-file".into(),
                    labels: vec!["bug".into()],
                    milestone: Some(3),
                    issue_type: Some("Bug".into()),
                    ..NewIssue::default()
                },
            )
            .unwrap();
        assert_eq!((made.number, made.id), (3, 1003));
        github
            .update_issue(
                &me(),
                "o/r",
                3,
                &IssueEdit {
                    state: Some("closed".into()),
                    ..IssueEdit::default()
                },
            )
            .unwrap();
        spent(&recorded);
    }

    /// A transport that answers from `recorded` and keeps the method of each call it was asked,
    /// in order, which the recorded transport alone does not pin.
    struct InOrder {
        recorded: Arc<Recorded>,
        asked: std::sync::Mutex<Vec<String>>,
    }

    impl crate::forge::transport::Transport for InOrder {
        fn send(
            &self,
            forge: &Forge,
            call: &Call,
        ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
            let said = serde_json::to_value(&call.endpoint).unwrap();
            self.asked
                .lock()
                .unwrap()
                .push(said["rest"]["method"].as_str().unwrap_or("GET").to_owned());
            crate::forge::transport::Transport::send(&*self.recorded, forge, call)
        }

        fn check_auth(&self, forge: &Forge) -> Result<(), ForgeError> {
            crate::forge::transport::Transport::check_auth(&*self.recorded, forge)
        }
    }

    #[test]
    fn an_edit_that_takes_every_label_off_deletes_them_and_no_milestone_is_sent_as_null() {
        let (_, recorded) = over(json!([
            rest(
                Some("PATCH"),
                "repos/o/r/issues/3",
                json!([{"typed": ["milestone", "null"]}]),
                issue(3, "t")
            ),
            // GitHub answers the label clear with 204 and no body.
            {"call": {"endpoint": {"rest": {"method": "DELETE", "path": "repos/o/r/issues/3/labels"}},
                      "fields": []},
             "reply": {"code": 0, "out": "", "status": 204}},
        ]));
        let in_order = Arc::new(InOrder {
            recorded: recorded.clone(),
            asked: std::sync::Mutex::new(Vec::new()),
        });
        let github = GitHub(Asker {
            forge: Forge::default_of(Kind::GitHub),
            transports: Arc::new(Fixed(in_order.clone())),
        });
        let changed = github
            .update_issue(
                &me(),
                "o/r",
                3,
                &IssueEdit {
                    labels: Some(Vec::new()),
                    milestone: Some(None),
                    ..IssueEdit::default()
                },
            )
            .unwrap();
        spent(&recorded);
        assert_eq!(*in_order.asked.lock().unwrap(), ["PATCH", "DELETE"]);
        assert!(changed.labels.is_empty(), "{:?}", changed.labels);
    }

    #[test]
    fn sub_issues_and_dependencies_are_read_and_written_by_rest_id() {
        let (github, recorded) = over(json!([
            rest(
                None,
                "repos/o/r/issues/1/sub_issues?per_page=100&page=1",
                json!([]),
                json!([issue(2, "child")])
            ),
            rest(
                Some("POST"),
                "repos/o/r/issues/1/sub_issues",
                json!([{"typed": ["sub_issue_id", "1003"]}]),
                issue(1, "parent")
            ),
            rest(
                Some("DELETE"),
                "repos/o/r/issues/1/sub_issue",
                json!([{"typed": ["sub_issue_id", "1003"]}]),
                issue(1, "parent")
            ),
            rest(
                None,
                "repos/o/r/issues/1/dependencies/blocked_by?per_page=100&page=1",
                json!([]),
                json!([issue(4, "blocker")])
            ),
            rest(
                Some("POST"),
                "repos/o/r/issues/1/dependencies/blocked_by",
                json!([{"typed": ["issue_id", "1004"]}]),
                issue(1, "parent")
            ),
            rest(
                Some("DELETE"),
                "repos/o/r/issues/1/dependencies/blocked_by/1004",
                json!([]),
                issue(1, "parent")
            ),
        ]));
        assert_eq!(github.sub_issues(&me(), "o/r", 1).unwrap()[0].number, 2);
        github.add_sub_issue(&me(), "o/r", 1, 1003).unwrap();
        github.remove_sub_issue(&me(), "o/r", 1, 1003).unwrap();
        assert_eq!(github.blocked_by(&me(), "o/r", 1).unwrap()[0].number, 4);
        github.add_blocked_by(&me(), "o/r", 1, 1004).unwrap();
        github.remove_blocked_by(&me(), "o/r", 1, 1004).unwrap();
        spent(&recorded);
    }

    #[test]
    fn issue_types_and_milestones_are_read_and_a_milestone_is_made() {
        let (github, recorded) = over(json!([
            rest(
                None,
                "orgs/o/issue-types",
                json!([]),
                json!([{"id": 7, "node_id": "IT_7", "name": "Bug"}])
            ),
            rest(
                None,
                "repos/o/r/milestones?state=all&per_page=100&page=1",
                json!([]),
                json!([{"number": 1, "title": "M1", "state": "open"}])
            ),
            rest(
                Some("POST"),
                "repos/o/r/milestones",
                json!([{"text": ["title", "M2"]}]),
                json!({"number": 2, "title": "M2", "state": "open"})
            ),
        ]));
        assert_eq!(github.issue_types(&me(), "o").unwrap()[0].name, "Bug");
        assert_eq!(github.milestones(&me(), "o/r").unwrap()[0].title, "M1");
        let made = github
            .create_milestone(
                &me(),
                "o/r",
                &NewMilestone {
                    title: "M2".into(),
                    ..NewMilestone::default()
                },
            )
            .unwrap();
        assert_eq!(made.number, 2);
        spent(&recorded);
    }

    #[test]
    fn a_board_is_read_and_an_issue_is_put_on_it_with_a_field_set() {
        let (github, recorded) = over(json!([
            gql(
                graphql::project::QUERY,
                json!([{"text": ["owner", "o"]}, {"typed": ["number", "5"]}]),
                json!({"data": {"repositoryOwner": {"__typename": "Organization", "projectV2": {
                "id": "PVT_5", "title": "Roadmap", "url": "https://github.com/orgs/o/projects/5",
                "fields": {"nodes": [
                    {"__typename": "ProjectV2Field", "id": "F_title", "name": "Title"},
                    {"__typename": "ProjectV2SingleSelectField", "id": "F_status",
                     "name": "Status", "options": [{"id": "opt_todo", "name": "Todo"}]},
                    {"__typename": "ProjectV2IterationField", "id": "F_iter", "name": "Sprint",
                     "configuration": {"iterations": [
                         {"id": "it_1", "title": "Sprint 1", "startDate": "2026-10-01"}]}}
                ]}}}}})
            ),
            gql(
                graphql::add_project_item::QUERY,
                json!([{"text": ["project", "PVT_5"]}, {"text": ["content", "I_1"]}]),
                json!({"data": {"addProjectV2ItemById": {"item": {"id": "PVTI_1"}}}})
            ),
            gql(
                graphql::set_project_field::QUERY,
                json!([{"text": ["project", "PVT_5"]}, {"text": ["item", "PVTI_1"]},
                       {"text": ["field", "F_status"]},
                       {"text": ["value[singleSelectOptionId]", "opt_todo"]}]),
                json!({"data": {"updateProjectV2ItemFieldValue": {"projectV2Item": {"id": "PVTI_1"}}}})
            ),
        ]));
        let board = github.board(&me(), "o", 5).unwrap();
        assert_eq!(board.title, "Roadmap");
        let status = board.fields.iter().find(|f| f.name == "Status").unwrap();
        assert_eq!(
            status.options,
            [("opt_todo".to_string(), "Todo".to_string())]
        );
        let sprint = board.fields.iter().find(|f| f.name == "Sprint").unwrap();
        assert_eq!(sprint.iterations[0].1, "Sprint 1");
        let item = github
            .add_to_board(&me(), &board.id, &ForgeRef("I_1".into()))
            .unwrap();
        github
            .set_board_field(
                &me(),
                &board.id,
                &item,
                &status.id,
                &FieldValue::Option("opt_todo".into()),
            )
            .unwrap();
        spent(&recorded);
    }

    #[test]
    fn a_boards_items_are_read_page_by_page_with_each_fields_value() {
        let page = |nodes: Value, next: Option<&str>| {
            json!({"data": {"repositoryOwner": {"__typename": "User", "projectV2": {"items": {
                "pageInfo": {"hasNextPage": next.is_some(), "endCursor": next},
                "nodes": nodes}}}}})
        };
        let (github, recorded) = over(json!([
            gql(
                graphql::project_items::QUERY,
                json!([{"text": ["owner", "me"]}, {"typed": ["number", "2"]}]),
                page(
                    json!([{"id": "PVTI_1",
                    "content": {"__typename": "Issue", "id": "I_1", "number": 1, "title": "one",
                                "repository": {"nameWithOwner": "me/r"}},
                    "fieldValues": {"nodes": [
                        {"__typename": "ProjectV2ItemFieldSingleSelectValue", "name": "Todo",
                         "optionId": "opt_todo",
                         "field": {"__typename": "ProjectV2SingleSelectField", "name": "Status"}},
                        {"__typename": "ProjectV2ItemFieldRepositoryValue"}
                    ]}}]),
                    Some("c1")
                )
            ),
            gql(
                graphql::project_items::QUERY,
                json!([{"text": ["owner", "me"]}, {"typed": ["number", "2"]},
                       {"text": ["after", "c1"]}]),
                page(
                    json!([{"id": "PVTI_2",
                    "content": {"__typename": "DraftIssue", "id": "DI_2", "title": "idea"},
                    "fieldValues": {"nodes": [
                        {"__typename": "ProjectV2ItemFieldNumberValue", "number": 3.0,
                         "field": {"__typename": "ProjectV2Field", "name": "Points"}}
                    ]}}]),
                    None
                )
            ),
        ]));
        let items = github.board_items(&me(), "me", 2).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(
            items[0].content,
            ItemContent::Issue {
                id: ForgeRef("I_1".into()),
                repo: "me/r".into(),
                number: 1,
                title: "one".into()
            }
        );
        assert_eq!(
            items[0].values,
            [(
                "Status".to_string(),
                ItemValue::Option {
                    id: "opt_todo".into(),
                    name: "Todo".into()
                }
            )]
        );
        assert_eq!(
            items[1].values,
            [("Points".to_string(), ItemValue::Number(3.0))]
        );
        spent(&recorded);
    }
}
