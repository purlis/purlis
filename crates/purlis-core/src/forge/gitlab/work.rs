// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! GitLab's work items as GitLab has them: issues, blocking links, child items, milestones,
//! epics and iterations (Premium), boards and pipelines (FW-2b, FI4).
//!
//! **GitLab's own types, crate-private methods.** FW-5 defines the neutral work model, and
//! FW-6b maps GitLab's reads onto it behind the `WorkItems` area trait (ADR 0070 §1, `read.rs`).
//! The writes here join the seam when their first caller does (#1202), and every method takes
//! the [`Caller`] and sends its requests as [`Call`]s, so either transport carries them and the
//! routing rules hold.
//!
//! **Every field is a literal string unless charter wrote it** (charter #323): a title, a
//! description, a label, a path or a global id is a [`Field::Text`]; only numbers charter holds
//! are [`Field::Typed`].
//!
//! **REST where GitLab's v4 has the operation, GraphQL where only work items do.** A child item
//! (GitLab's hierarchy, its sub-issues) and an issue's iteration are written through GraphQL;
//! everything else is REST v4. Epics are work items of type Epic (#1032): they are listed,
//! made and given an issue through GraphQL, never through v4's epics endpoints, which GitLab
//! deprecated in 17.0. A read maps an issue's epic as its work item's hierarchy parent
//! (`read.rs`, FW-6b), and an issue is put in an epic the same way, as its parent.
//!
//! A repo or group is addressed by its full path, encoded as one segment (`acme%2Fapi`), which
//! is what GitLab asks for and what keeps a nested group's names out of the network log.

use serde::Deserialize;
use serde_json::Value;

use super::GitLab;
use crate::forge::backend::{Caller, ForgeRef, ItemPage, Since};
use crate::forge::itemlist::{self, Listed, PER_PAGE, Row};
use crate::forge::transport::{Call, Field, Method};
use crate::forge::{ForgeError, LIST_TIMEOUT, quote};
use crate::work::cache::Cached;

/// An issue: the fields charter reads.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Issue {
    /// The instance-wide id, which an epic and a work item name.
    pub id: u64,
    /// The number within its repo, which the repo's own paths name.
    pub iid: u64,
    pub project_id: u64,
    pub title: String,
    #[serde(default)]
    pub description: Option<String>,
    /// `opened` or `closed`.
    pub state: String,
    pub web_url: String,
    /// GitLab lists an issue's labels by name.
    #[serde(default)]
    pub labels: Vec<String>,
    #[serde(default)]
    pub milestone: Option<Milestone>,
    #[serde(default)]
    pub iteration: Option<Iteration>,
    /// `issue`, `incident`, `test_case` or `task`.
    #[serde(default)]
    pub issue_type: Option<String>,
}

impl Issue {
    /// The id the seam carries for it: GitLab's instance-wide id.
    pub fn forge_ref(&self) -> ForgeRef {
        ForgeRef(self.id.to_string())
    }

    /// Its work item's GraphQL id: an issue is a work item, under the same id.
    pub fn work_item_id(&self) -> String {
        format!("gid://gitlab/WorkItem/{}", self.id)
    }
}

/// An issue linked to another, and the link.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Linked {
    #[serde(flatten)]
    pub issue: Issue,
    /// The link's own id, which removing it names.
    #[serde(rename = "issue_link_id")]
    pub link_id: u64,
    /// `relates_to`, `blocks` or `is_blocked_by`, said from the asking issue's side.
    pub link_type: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Milestone {
    pub id: u64,
    pub iid: u64,
    pub title: String,
    /// `active` or `closed`.
    pub state: String,
    #[serde(default)]
    pub due_date: Option<String>,
    #[serde(default)]
    pub start_date: Option<String>,
}

/// A milestone as its progress is read: what [`GitLab::milestone_progress`] maps.
#[derive(Debug, Deserialize)]
struct Progress {
    iid: u64,
    title: String,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    due_date: Option<String>,
    /// `active` or `closed`.
    state: String,
    web_url: String,
    updated_at: String,
}

/// `issues_statistics`'s answer: how many issues are open and closed.
#[derive(Debug, Deserialize)]
struct Statistics {
    statistics: StatisticsOf,
}

#[derive(Debug, Deserialize)]
struct StatisticsOf {
    counts: OpenedAndClosed,
}

#[derive(Debug, Deserialize)]
struct OpenedAndClosed {
    opened: u64,
    closed: u64,
}

/// An iteration of a group's cadence (Premium).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Iteration {
    pub id: u64,
    #[serde(default)]
    pub title: Option<String>,
    pub start_date: String,
    pub due_date: String,
    #[serde(default)]
    pub web_url: Option<String>,
}

impl Iteration {
    /// Its GraphQL id, which setting an issue's iteration names.
    pub fn global_id(&self) -> String {
        format!("gid://gitlab/Iteration/{}", self.id)
    }
}

/// An epic of a group (Premium): a work item of type Epic (#1032).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Epic {
    /// Its work item's GraphQL id, which putting an issue in it names.
    pub id: String,
    pub iid: u64,
    pub title: String,
    pub description: Option<String>,
    /// `OPEN` or `CLOSED`.
    pub state: String,
    pub web_url: String,
    pub labels: Vec<String>,
}

impl Epic {
    /// An epic work item as [`EPICS`] and [`CREATE_WORK_ITEM`] answer one.
    fn of(node: &Value, doing: &str) -> Result<Epic, ForgeError> {
        let text = |key: &str| node[key].as_str().map(str::to_string);
        let unread = || {
            ForgeError::new(format!(
                "{doing}: GitLab answered an epic purlis cannot read"
            ))
        };
        let id = text("id").filter(|id| !id.is_empty()).ok_or_else(unread)?;
        let iid = text("iid")
            .and_then(|iid| iid.parse().ok())
            .ok_or_else(unread)?;
        let labels = node["widgets"]
            .as_array()
            .into_iter()
            .flatten()
            .filter(|w| w["__typename"] == "WorkItemWidgetLabels")
            .flat_map(|w| w["labels"]["nodes"].as_array().cloned().unwrap_or_default())
            .filter_map(|l| l["title"].as_str().map(str::to_string))
            .collect();
        Ok(Epic {
            id,
            iid,
            title: text("title").unwrap_or_default(),
            description: text("description").filter(|d| !d.is_empty()),
            state: text("state").unwrap_or_default(),
            web_url: text("webUrl").unwrap_or_default(),
            labels,
        })
    }
}

/// A work item under another, as GitLab's hierarchy lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Child {
    /// Its GraphQL id.
    pub id: String,
    pub iid: String,
    pub title: String,
    /// `OPEN` or `CLOSED`.
    pub state: String,
    pub web_url: String,
    /// Its type's name: `Issue`, `Task`, `Epic`, …
    pub kind: String,
}

/// A board of a repo, with its lists and its scope.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Board {
    pub id: u64,
    pub name: String,
    pub lists: Vec<BoardList>,
    /// The milestone the board is scoped to (Premium), by its id. GitLab names "none", "any",
    /// "upcoming" and "started" by ids of zero or less.
    pub milestone_id: Option<i64>,
    /// The labels the board is scoped to (Premium): it holds only issues carrying all of them.
    pub scope_labels: Vec<String>,
    /// The assignee the board is scoped to (Premium), by username.
    pub assignee: Option<String>,
}

/// One list of a board. A label list holds the issues carrying its label; a list with no label
/// (an assignee's, a milestone's, an iteration's) is not one charter moves issues onto.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BoardList {
    pub id: u64,
    pub label: Option<String>,
    pub position: Option<i64>,
}

/// A pipeline of a repo.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Pipeline {
    pub id: u64,
    pub sha: String,
    #[serde(rename = "ref")]
    pub git_ref: String,
    pub status: String,
    pub web_url: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewIssue {
    pub title: String,
    pub description: Option<String>,
    pub labels: Vec<String>,
    pub milestone_id: Option<u64>,
    pub issue_type: Option<String>,
}

/// A change to an issue: only what is `Some` is sent.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct IssueEdit {
    pub title: Option<String>,
    pub description: Option<String>,
    /// `close` or `reopen`.
    pub state_event: Option<String>,
    /// Every label it carries afterwards; an empty list clears them.
    pub labels: Option<Vec<String>>,
    /// The milestone's instance-wide id; `Some(None)` takes the issue out of its milestone.
    pub milestone_id: Option<Option<u64>>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewMilestone {
    pub title: String,
    pub description: Option<String>,
    pub due_date: Option<String>,
    pub start_date: Option<String>,
}

/// A new epic. A work item takes its labels by id, not by name, so a new epic carries none
/// until a caller needs them (#1202).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct NewEpic {
    pub title: String,
    pub description: Option<String>,
}

/// A work item's children, a page at a time.
pub(crate) const CHILDREN: &str = "query($id:WorkItemID!,$after:String){workItem(id:$id){widgets{__typename ... on WorkItemWidgetHierarchy{children(first:100,after:$after){pageInfo{hasNextPage endCursor} nodes{id iid title state webUrl workItemType{name}}}}}}}";

/// Put a work item under a parent, or take it out from under one (`$parent` null).
pub(crate) const SET_PARENT: &str = "mutation($id:WorkItemID!,$parent:WorkItemID){workItemUpdate(input:{id:$id,hierarchyWidget:{parentId:$parent}}){errors}}";

/// Set an issue's iteration, or clear it (`$iteration` null).
pub(crate) const SET_ITERATION: &str = "mutation($path:ID!,$iid:String!,$iteration:IterationID){issueSetIteration(input:{projectPath:$path,iid:$iid,iterationId:$iteration}){errors issue{iteration{id}}}}";

/// A group's epics in one state, a page at a time: its work items of type Epic.
pub(crate) const EPICS: &str = "query($path:ID!,$state:IssuableState,$after:String){group(fullPath:$path){workItems(types:[EPIC],state:$state,first:100,after:$after){pageInfo{hasNextPage endCursor} nodes{id iid title description state webUrl widgets{__typename ... on WorkItemWidgetLabels{labels{nodes{title}}}}}}}}";

/// The id a namespace gives its Epic work item type, which making one names.
pub(crate) const EPIC_TYPE: &str =
    "query($path:ID!){namespace(fullPath:$path){workItemTypes(name:EPIC){nodes{id}}}}";

/// Make a work item of the given type in a namespace, with its description.
pub(crate) const CREATE_WORK_ITEM: &str = "mutation($path:ID!,$type:WorkItemsTypeID!,$title:String!,$description:String!){workItemCreate(input:{namespacePath:$path,workItemTypeId:$type,title:$title,descriptionWidget:{description:$description}}){errors workItem{id iid title description state webUrl widgets{__typename ... on WorkItemWidgetLabels{labels{nodes{title}}}}}}}";

/// A listing longer than this many pages is refused rather than read without end.
const MOST_PAGES: usize = 1000;

/// GitLab's comma-separated label list, refused for a label that holds a comma: GitLab would
/// read it as two.
fn labels_of(labels: &[String], doing: &str) -> Result<String, ForgeError> {
    if let Some(bad) = labels.iter().find(|l| l.contains(',')) {
        return Err(ForgeError::new(format!(
            "{doing}: GitLab reads a comma in a label as two labels, so '{bad}' cannot be sent"
        )));
    }
    Ok(labels.join(","))
}

/// A row of a repo's issues listing, as the item cache reads it ([`GitLab::list`]). A row
/// purlis cannot key is left out, not the listing; one with no time it changed fails it, since
/// the listing could not say where to go on from.
fn row_of(row: &Value, doing: &str) -> Result<Row, ForgeError> {
    let Some(at) = row["updated_at"]
        .as_str()
        .and_then(|at| at.parse::<jiff::Timestamp>().ok())
    else {
        return Err(ForgeError::new(format!(
            "{doing}: GitLab answered #{} with no time it changed",
            row["iid"]
        )));
    };
    let listed = match super::item_of(row, None, doing) {
        Ok(mut item) => {
            item.assignees = super::assignees_of(row);
            Listed::Item(Cached::of(item, at))
        }
        Err(_) => Listed::Unkeyable,
    };
    Ok(Row { at, listed })
}

impl GitLab {
    fn repo_of(repo: &str) -> String {
        format!("projects/{}", quote(repo))
    }

    fn group_of(group: &str) -> String {
        format!("groups/{}", quote(group))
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
        let joint = if base.contains('?') { '&' } else { '?' };
        let mut out = Vec::new();
        for page in 1..=MOST_PAGES {
            let call = Call::get(
                format!("{base}{joint}per_page=100&page={page}"),
                LIST_TIMEOUT,
            )
            .keepable();
            let batch: Vec<T> = self.typed(caller, &call, doing)?;
            let short = batch.len() < 100;
            out.extend(batch);
            if short {
                return Ok(out);
            }
        }
        Err(ForgeError::new(format!(
            "{doing}: ran past {MOST_PAGES} pages"
        )))
    }

    /// A GraphQL mutation, failed in GitLab's words when its payload names errors: GitLab
    /// answers a mutation it refuses with `200` and a list of `errors` beside the data.
    fn mutate(
        &self,
        caller: &Caller,
        query: &str,
        name: &str,
        variables: Vec<Field>,
        doing: &str,
    ) -> Result<Value, ForgeError> {
        let answer = self.0.ask(
            caller,
            &Call::mutation(query, variables, LIST_TIMEOUT),
            doing,
        )?;
        let payload = answer["data"][name].clone();
        if !payload.is_object() {
            return Err(ForgeError::new(format!(
                "{doing}: GitLab answered no {name}"
            )));
        }
        let errors: Vec<&str> = payload["errors"]
            .as_array()
            .map(|all| all.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        if !errors.is_empty() {
            let said = super::super::http::refusal_text(&errors.join(", "));
            return Err(ForgeError::new(format!("{doing}: {said}")));
        }
        Ok(payload)
    }

    /// The items of `repo` the item cache takes, from `since`, at most
    /// [`crate::forge::backend::LIST_PAGES`] pages ([`crate::forge::WorkItems::list`]), walked
    /// as [`itemlist`] says.
    ///
    /// Each page is `GET projects/:id/issues`, oldest change first (`order_by=updated_at`,
    /// `sort=asc`), from the change the page before ended on (`updated_after`, which GitLab
    /// answers on or after that time), the open items as `state=opened` and every state as
    /// `state=all`. The listing holds issues alone: a merge request is never among them, and a
    /// task or an incident is an item as an issue is. GitLab says a change to the millisecond,
    /// so a whole page changes at one time only when GitLab writes many items at once; the
    /// cursor keeps the page then all the same.
    pub(crate) fn list(
        &self,
        caller: &Caller,
        repo: &str,
        since: Since<'_>,
    ) -> Result<ItemPage, ForgeError> {
        let doing = format!("listing the items of {repo}");
        let issues = format!("{}/issues", Self::repo_of(repo));
        itemlist::list(since, &doing, |ask| {
            let state = if ask.open { "opened" } else { "all" };
            let mut path = format!("{issues}?state={state}&order_by=updated_at&sort=asc&scope=all");
            if let Some(at) = ask.from {
                path.push_str(&format!("&updated_after={}", quote(&at.to_string())));
            }
            path.push_str(&format!("&per_page={PER_PAGE}&page={}", ask.page));
            let rows: Vec<Value> =
                self.typed(caller, &Call::get(path, LIST_TIMEOUT).keepable(), &doing)?;
            rows.iter().map(|row| row_of(row, &doing)).collect()
        })
    }

    /// Issue `iid` of `repo`.
    pub(crate) fn issue(&self, caller: &Caller, repo: &str, iid: u64) -> Result<Issue, ForgeError> {
        self.typed(
            caller,
            &Call::get(
                format!("{}/issues/{iid}", Self::repo_of(repo)),
                LIST_TIMEOUT,
            )
            .keepable(),
            &format!("reading issue #{iid} of {repo}"),
        )
    }

    /// Every issue of `repo` in `state` (`opened`, `closed` or `all`).
    pub(crate) fn issues(
        &self,
        caller: &Caller,
        repo: &str,
        state: &str,
    ) -> Result<Vec<Issue>, ForgeError> {
        self.pages(
            caller,
            &format!("{}/issues?state={}", Self::repo_of(repo), quote(state)),
            &format!("listing the issues of {repo}"),
        )
    }

    pub(crate) fn create_issue(
        &self,
        caller: &Caller,
        repo: &str,
        new: &NewIssue,
    ) -> Result<Issue, ForgeError> {
        let doing = format!("opening an issue in {repo}");
        let mut fields = vec![Field::text("title", &new.title)];
        if let Some(description) = &new.description {
            fields.push(Field::text("description", description));
        }
        if !new.labels.is_empty() {
            fields.push(Field::text("labels", &labels_of(&new.labels, &doing)?));
        }
        if let Some(milestone) = new.milestone_id {
            fields.push(Field::typed("milestone_id", &milestone.to_string()));
        }
        if let Some(kind) = &new.issue_type {
            fields.push(Field::text("issue_type", kind));
        }
        self.typed(
            caller,
            &Call::write(
                Method::Post,
                format!("{}/issues", Self::repo_of(repo)),
                fields,
            ),
            &doing,
        )
    }

    pub(crate) fn update_issue(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
        edit: &IssueEdit,
    ) -> Result<Issue, ForgeError> {
        let doing = format!("changing issue #{iid} of {repo}");
        let answer = self.update_issue_answer(caller, repo, iid, edit)?;
        serde_json::from_value(answer).map_err(|e| {
            ForgeError::new(format!("{doing}: the answer is not what purlis reads: {e}"))
        })
    }

    /// [`GitLab::update_issue`], answered as GitLab wrote it: what the neutral model maps,
    /// which reads more of it than [`Issue`] holds.
    pub(crate) fn update_issue_answer(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
        edit: &IssueEdit,
    ) -> Result<Value, ForgeError> {
        let doing = format!("changing issue #{iid} of {repo}");
        let mut fields = Vec::new();
        for (name, value) in [
            ("title", &edit.title),
            ("description", &edit.description),
            ("state_event", &edit.state_event),
        ] {
            if let Some(value) = value {
                fields.push(Field::text(name, value));
            }
        }
        if let Some(labels) = &edit.labels {
            fields.push(Field::text("labels", &labels_of(labels, &doing)?));
        }
        if let Some(milestone) = edit.milestone_id {
            // GitLab takes `0` for no milestone.
            let id = milestone.unwrap_or_default();
            fields.push(Field::typed("milestone_id", &id.to_string()));
        }
        self.0.ask(
            caller,
            &Call::write(
                Method::Put,
                format!("{}/issues/{iid}", Self::repo_of(repo)),
                fields,
            ),
            &doing,
        )
    }

    /// The instance-wide id of milestone `iid` of `repo`: what an issue is set to by. A
    /// milestone only its group holds is not the repo's, and is no such milestone here.
    pub(crate) fn milestone_id(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
        doing: &str,
    ) -> Result<u64, ForgeError> {
        let listed: Vec<Milestone> = self.typed(
            caller,
            &Call::get(
                format!("{}/milestones?iids%5B%5D={iid}", Self::repo_of(repo)),
                LIST_TIMEOUT,
            )
            .keepable(),
            doing,
        )?;
        listed
            .into_iter()
            .find(|m| m.iid == iid)
            .map(|m| m.id)
            .ok_or_else(|| {
                ForgeError::of(
                    crate::forge::Failure::NotFound,
                    format!("{doing}: {repo} has no milestone {iid}"),
                )
            })
    }

    /// The issues that block issue `iid`: its links whose type, from its side, is
    /// `is_blocked_by`.
    pub(crate) fn blocked_by(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
    ) -> Result<Vec<Linked>, ForgeError> {
        let links: Vec<Linked> = self.typed(
            caller,
            &Call::get(
                format!("{}/issues/{iid}/links", Self::repo_of(repo)),
                LIST_TIMEOUT,
            )
            .keepable(),
            &format!("listing what blocks #{iid} of {repo}"),
        )?;
        Ok(links
            .into_iter()
            .filter(|l| l.link_type == "is_blocked_by")
            .collect())
    }

    /// Mark issue `iid` of `repo` as blocked by issue `blocker_iid` of `blocker_repo` (a full
    /// path or an id, as GitLab takes either).
    pub(crate) fn add_blocked_by(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
        blocker_repo: &str,
        blocker_iid: u64,
    ) -> Result<(), ForgeError> {
        self.0
            .ask(
                caller,
                &Call::write(
                    Method::Post,
                    format!("{}/issues/{iid}/links", Self::repo_of(repo)),
                    vec![
                        Field::text("target_project_id", blocker_repo),
                        Field::typed("target_issue_iid", &blocker_iid.to_string()),
                        Field::text("link_type", "is_blocked_by"),
                    ],
                ),
                &format!("marking #{iid} of {repo} blocked"),
            )
            .map(|_| ())
    }

    /// Remove link `link_id` from issue `iid`.
    pub(crate) fn remove_link(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
        link_id: u64,
    ) -> Result<(), ForgeError> {
        self.0
            .ask(
                caller,
                &Call::write(
                    Method::Delete,
                    format!("{}/issues/{iid}/links/{link_id}", Self::repo_of(repo)),
                    Vec::new(),
                ),
                &format!("removing a link from #{iid} of {repo}"),
            )
            .map(|_| ())
    }

    /// The work items under the one whose GraphQL id is `parent`, every page.
    pub(crate) fn children(&self, caller: &Caller, parent: &str) -> Result<Vec<Child>, ForgeError> {
        let doing = format!("listing the child items of {parent}");
        let mut out = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MOST_PAGES {
            let mut variables = vec![Field::text("id", parent)];
            if let Some(cursor) = &after {
                variables.push(Field::text("after", cursor));
            }
            let answer = self.0.ask(
                caller,
                &Call::graphql(CHILDREN, variables, LIST_TIMEOUT),
                &doing,
            )?;
            let item = &answer["data"]["workItem"];
            if !item.is_object() {
                return Err(ForgeError::new(format!(
                    "{doing}: GitLab found no such item"
                )));
            }
            let hierarchy = item["widgets"]
                .as_array()
                .and_then(|w| {
                    w.iter()
                        .find(|w| w["__typename"] == "WorkItemWidgetHierarchy")
                })
                .ok_or_else(|| {
                    ForgeError::new(format!("{doing}: the item has no hierarchy on this GitLab"))
                })?;
            let children = &hierarchy["children"];
            for node in children["nodes"].as_array().into_iter().flatten() {
                let text = |key: &str| node[key].as_str().unwrap_or_default().to_string();
                out.push(Child {
                    id: text("id"),
                    iid: text("iid"),
                    title: text("title"),
                    state: text("state"),
                    web_url: text("webUrl"),
                    kind: node["workItemType"]["name"]
                        .as_str()
                        .unwrap_or_default()
                        .to_string(),
                });
            }
            let info = &children["pageInfo"];
            match (info["hasNextPage"].as_bool(), info["endCursor"].as_str()) {
                (Some(true), Some(cursor)) => after = Some(cursor.to_string()),
                _ => return Ok(out),
            }
        }
        Err(ForgeError::new(format!(
            "{doing}: ran past {MOST_PAGES} pages"
        )))
    }

    /// Put the work item `child` under `parent`, or take it out from under its parent (`None`).
    pub(crate) fn set_parent(
        &self,
        caller: &Caller,
        child: &str,
        parent: Option<&str>,
    ) -> Result<(), ForgeError> {
        let mut variables = vec![Field::text("id", child)];
        variables.push(match parent {
            Some(parent) => Field::text("parent", parent),
            None => Field::typed("parent", "null"),
        });
        let doing = match parent {
            Some(parent) => format!("putting {child} under {parent}"),
            None => format!("taking {child} out from under its parent"),
        };
        self.mutate(caller, SET_PARENT, "workItemUpdate", variables, &doing)
            .map(|_| ())
    }

    /// Every milestone of `repo`, active and closed.
    pub(crate) fn milestones(
        &self,
        caller: &Caller,
        repo: &str,
    ) -> Result<Vec<Milestone>, ForgeError> {
        self.pages(
            caller,
            &format!("{}/milestones", Self::repo_of(repo)),
            &format!("listing the milestones of {repo}"),
        )
    }

    /// The milestones of `repo` with their progress: the active ones, or with `all` every one,
    /// at most [`MILESTONE_PAGES`](crate::forge::backend::MILESTONE_PAGES) pages of them.
    /// GitLab's milestone carries no issue counts, so a milestone is asked its project's issue
    /// statistics by its title, one more call each (#6476): only the first
    /// [`MILESTONE_COUNTS`](crate::forge::backend::MILESTONE_COUNTS) active ones, so a read makes
    /// at most [`milestone_calls`](crate::forge::backend::milestone_calls) calls. A closed
    /// milestone, one past those, or one whose own count failed is listed with no counts
    /// rather than failing the read (#9553's review).
    ///
    /// The project's own milestones only, as [`GitLab::milestone_id`] sets an issue's by: a
    /// group's milestone, which `include_ancestors` would add, has an iid of the group's, which
    /// no issue of the project is set to by.
    pub(crate) fn milestone_progress(
        &self,
        caller: &Caller,
        repo: &str,
        all: bool,
    ) -> Result<crate::forge::backend::Milestones, ForgeError> {
        use crate::forge::backend::{MILESTONE_COUNTS, MILESTONE_PAGES};
        let project = Self::repo_of(repo);
        let base = if all {
            format!("{project}/milestones")
        } else {
            format!("{project}/milestones?state=active")
        };
        let doing = format!("listing the milestones of {repo}");
        let mut listed = Vec::new();
        let mut cut = true;
        for page in 1..=MILESTONE_PAGES {
            let joint = if base.contains('?') { '&' } else { '?' };
            let call = Call::get(
                format!("{base}{joint}per_page=100&page={page}"),
                LIST_TIMEOUT,
            )
            .keepable();
            let batch: Vec<Progress> = self.typed(caller, &call, &doing)?;
            let short = batch.len() < 100;
            listed.extend(batch);
            if short {
                cut = false;
                break;
            }
        }
        let mut counted = 0;
        let listed = listed
            .into_iter()
            .map(|m| {
                let active = m.state == "active";
                let counts = if active && counted < MILESTONE_COUNTS {
                    counted += 1;
                    self.typed::<Statistics>(
                        caller,
                        &Call::get(
                            format!("{project}/issues_statistics?milestone={}", quote(&m.title)),
                            LIST_TIMEOUT,
                        )
                        .keepable(),
                        &format!("counting the issues of milestone {} of {repo}", m.title),
                    )
                    .inspect_err(|why| {
                        tracing::debug!("purlis: a milestone's issues were not counted: {why}")
                    })
                    .ok()
                    .map(|answer| answer.statistics.counts)
                } else {
                    None
                };
                crate::forge::backend::MilestoneProgress {
                    number: m.iid,
                    state: if active { "open".into() } else { m.state },
                    title: m.title,
                    description: m.description.unwrap_or_default(),
                    due_on: m.due_date,
                    open_issues: counts.as_ref().map(|c| c.opened),
                    closed_issues: counts.as_ref().map(|c| c.closed),
                    url: m.web_url,
                    updated_at: m.updated_at,
                }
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
        let mut fields = vec![Field::text("title", &new.title)];
        for (name, value) in [
            ("description", &new.description),
            ("due_date", &new.due_date),
            ("start_date", &new.start_date),
        ] {
            if let Some(value) = value {
                fields.push(Field::text(name, value));
            }
        }
        self.typed(
            caller,
            &Call::write(
                Method::Post,
                format!("{}/milestones", Self::repo_of(repo)),
                fields,
            ),
            &format!("making a milestone in {repo}"),
        )
    }

    /// Every epic of `group` in `state` (`opened`, `closed` or `all`): its work items of type
    /// Epic, a page at a time. Premium.
    pub(crate) fn epics(
        &self,
        caller: &Caller,
        group: &str,
        state: &str,
    ) -> Result<Vec<Epic>, ForgeError> {
        let doing = format!("listing the epics of {group}");
        let mut out = Vec::new();
        let mut after: Option<String> = None;
        for _ in 0..MOST_PAGES {
            let mut variables = vec![Field::text("path", group), Field::text("state", state)];
            if let Some(cursor) = &after {
                variables.push(Field::text("after", cursor));
            }
            let answer = self.0.ask(
                caller,
                &Call::graphql(EPICS, variables, LIST_TIMEOUT),
                &doing,
            )?;
            let items = &answer["data"]["group"]["workItems"];
            if !items.is_object() {
                return Err(ForgeError::new(format!(
                    "{doing}: GitLab found no such group, or it has no epics"
                )));
            }
            for node in items["nodes"].as_array().into_iter().flatten() {
                out.push(Epic::of(node, &doing)?);
            }
            let info = &items["pageInfo"];
            match (info["hasNextPage"].as_bool(), info["endCursor"].as_str()) {
                (Some(true), Some(cursor)) => after = Some(cursor.to_string()),
                _ => return Ok(out),
            }
        }
        Err(ForgeError::new(format!(
            "{doing}: ran past {MOST_PAGES} pages"
        )))
    }

    /// Make an epic in `group`: a work item of the group's Epic type. Premium.
    pub(crate) fn create_epic(
        &self,
        caller: &Caller,
        group: &str,
        new: &NewEpic,
    ) -> Result<Epic, ForgeError> {
        let doing = format!("making an epic in {group}");
        let types = self.0.ask(
            caller,
            &Call::graphql(EPIC_TYPE, vec![Field::text("path", group)], LIST_TIMEOUT),
            &doing,
        )?;
        let epic_type = types["data"]["namespace"]["workItemTypes"]["nodes"][0]["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .ok_or_else(|| {
                ForgeError::new(format!("{doing}: {group} has no epics on this GitLab"))
            })?
            .to_string();
        let payload = self.mutate(
            caller,
            CREATE_WORK_ITEM,
            "workItemCreate",
            vec![
                Field::text("path", group),
                Field::text("type", &epic_type),
                Field::text("title", &new.title),
                Field::text("description", new.description.as_deref().unwrap_or("")),
            ],
            &doing,
        )?;
        Epic::of(&payload["workItem"], &doing)
    }

    /// Put `issue` in `epic`: the epic becomes the issue's work item's hierarchy parent.
    pub(crate) fn add_to_epic(
        &self,
        caller: &Caller,
        epic: &Epic,
        issue: &Issue,
    ) -> Result<(), ForgeError> {
        self.set_parent(caller, &issue.work_item_id(), Some(&epic.id))
    }

    /// The iterations `group` has in `state` (`opened`, `upcoming`, `current`, `closed` or
    /// `all`), its ancestors' cadences included. Premium.
    pub(crate) fn iterations(
        &self,
        caller: &Caller,
        group: &str,
        state: &str,
    ) -> Result<Vec<Iteration>, ForgeError> {
        self.pages(
            caller,
            &format!(
                "{}/iterations?state={}&include_ancestors=true",
                Self::group_of(group),
                quote(state)
            ),
            &format!("listing the iterations of {group}"),
        )
    }

    /// Set issue `iid` of `repo` to the iteration whose GraphQL id is `iteration`, or clear it.
    pub(crate) fn set_iteration(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
        iteration: Option<&str>,
    ) -> Result<(), ForgeError> {
        let iid_text = iid.to_string();
        let variables = vec![
            Field::text("path", repo),
            Field::text("iid", &iid_text),
            match iteration {
                Some(iteration) => Field::text("iteration", iteration),
                None => Field::typed("iteration", "null"),
            },
        ];
        self.mutate(
            caller,
            SET_ITERATION,
            "issueSetIteration",
            variables,
            &format!("setting the iteration of #{iid} of {repo}"),
        )
        .map(|_| ())
    }

    /// Every board of `repo`, with its lists.
    pub(crate) fn boards(&self, caller: &Caller, repo: &str) -> Result<Vec<Board>, ForgeError> {
        let raw: Vec<Value> = self.pages(
            caller,
            &format!("{}/boards", Self::repo_of(repo)),
            &format!("listing the boards of {repo}"),
        )?;
        Ok(raw
            .iter()
            .map(|board| Board {
                id: board["id"].as_u64().unwrap_or_default(),
                name: board["name"].as_str().unwrap_or_default().to_string(),
                lists: board["lists"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .map(|list| BoardList {
                        id: list["id"].as_u64().unwrap_or_default(),
                        label: list["label"]["name"].as_str().map(str::to_string),
                        position: list["position"].as_i64(),
                    })
                    .collect(),
                milestone_id: board["milestone"]["id"].as_i64(),
                scope_labels: board["labels"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|l| l["name"].as_str().map(str::to_string))
                    .collect(),
                assignee: board["assignee"]["username"].as_str().map(str::to_string),
            })
            .collect())
    }

    /// Move issue `iid` onto `list` by giving it the list's label. A list with no label is
    /// refused: there is nothing to give.
    pub(crate) fn put_on_list(
        &self,
        caller: &Caller,
        repo: &str,
        iid: u64,
        list: &BoardList,
    ) -> Result<(), ForgeError> {
        let doing = format!("moving #{iid} of {repo} onto a board list");
        let Some(label) = &list.label else {
            return Err(ForgeError::new(format!(
                "{doing}: list {} is not a label list",
                list.id
            )));
        };
        self.0
            .ask(
                caller,
                &Call::write(
                    Method::Put,
                    format!("{}/issues/{iid}", Self::repo_of(repo)),
                    vec![Field::text(
                        "add_labels",
                        &labels_of(std::slice::from_ref(label), &doing)?,
                    )],
                ),
                &doing,
            )
            .map(|_| ())
    }

    /// Every pipeline of `repo` at `git_ref`, newest first.
    pub(crate) fn pipelines(
        &self,
        caller: &Caller,
        repo: &str,
        git_ref: &str,
    ) -> Result<Vec<Pipeline>, ForgeError> {
        self.pages(
            caller,
            &format!("{}/pipelines?ref={}", Self::repo_of(repo), quote(git_ref)),
            &format!("listing the pipelines of {repo} at {git_ref}"),
        )
    }
}

#[cfg(test)]
#[path = "work_tests.rs"]
mod tests;
