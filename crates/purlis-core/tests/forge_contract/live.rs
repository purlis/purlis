// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The live run (ADR 0070 §7, FG-4): every contract case, through the same seam, against a real
//! forge over the native transport.
//!
//! It is ignored in every `cargo test`; the nightly (`.github/workflows/forge-live.yml`) asks for
//! it with `--ignored`, and only when the operator has provisioned the fixture and its token.
//! What it reads from the environment, per forge (`GITHUB` or `GITLAB`):
//!
//! - `FORGE_LIVE_<FORGE>_TOKEN`: the fixture account's token;
//! - `FORGE_LIVE_<FORGE>_OWNER`: the org or group holding `api` and `web` (and on GitHub
//!   `queue`);
//! - `FORGE_LIVE_<FORGE>_HOST`: the instance, github.com or gitlab.com by default.
//!
//! The scene's numbers and commits are read from the forge when the run starts ([`discover`]),
//! by the harness's own reads of each forge's own fields, not by the backend under test. The
//! fixture itself is described in `crates/purlis-core/docs/forges.md`, "The live nightly".

use std::collections::HashSet;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use purlis_core::forge::backend::{Visibility, workspace_label};
use purlis_core::forge::http::{ApiRoot, Http, TokenSource};
use purlis_core::forge::pr::{HeadAt, HeadBranch};
use purlis_core::forge::route::{HostScope, Resolver, SignIn};
use purlis_core::forge::transport::{Call, Field, Method, Transport};
use purlis_core::forge::{Account, Caller, Forge, ForgeError, Kind};
use secrecy::SecretString;
use serde_json::Value;

use super::Over;
use super::native::NoCli;
use super::scene::{Item, PerRun, SAVE, Scene};

/// The branch of the request that landed when the fixture was provisioned.
pub const LANDED: &str = "charter/landed";
/// The branch of the request whose one check fails with an annotation (GitHub's fixture only).
pub const RED: &str = "charter/red";
/// The title of the issue the `create` case opens; the sweep closes every open one.
pub const ISSUE_TITLE: &str = "Port the picker";

/// The branch `open_or_update` opens its request from on a live forge: not [`SAVE`], whose
/// request's body the `body` case reads.
pub const OPENED_FROM: &str = "charter/open";

/// The environment variable `what` names for `kind`.
pub fn var(kind: Kind, what: &str) -> String {
    format!("FORGE_LIVE_{}_{what}", kind.word().to_ascii_uppercase())
}

fn required(kind: Kind, what: &str) -> String {
    let name = var(kind, what);
    match std::env::var(&name) {
        Ok(v) if !v.trim().is_empty() => v.trim().to_string(),
        _ => panic!(
            "the live contract run needs {name}: it runs against a real forge, and the nightly \
             (.github/workflows/forge-live.yml) sets it from what the operator provisioned \
             (crates/purlis-core/docs/forges.md, \"The live nightly\")"
        ),
    }
}

/// The token, read when a request is sent, never held by a caller.
struct FromEnv(String);

impl TokenSource for FromEnv {
    fn token(&self) -> Result<SecretString, ForgeError> {
        std::env::var(&self.0)
            .map(SecretString::from)
            .map_err(|_| ForgeError::transport(format!("{} is not set", self.0)))
    }
}

/// Where the live run asks, and as whom.
struct Target {
    forge: Forge,
    owner: String,
    tokens: Arc<dyn TokenSource>,
}

fn target(kind: Kind) -> Target {
    let token = var(kind, "TOKEN");
    required(kind, "TOKEN");
    let owner = required(kind, "OWNER");
    let host = std::env::var(var(kind, "HOST"))
        .ok()
        .filter(|h| !h.trim().is_empty())
        .unwrap_or_else(|| kind.default_host().to_string());
    let mut forge = Forge::default_of(kind);
    forge.host = host;
    Target {
        forge,
        owner,
        tokens: Arc::new(FromEnv(token)),
    }
}

/// A repo's path, as each forge puts it in a URL: GitLab's escaped as one segment.
fn repo_path(kind: Kind, owner: &str, name: &str) -> String {
    match kind {
        Kind::GitHub => format!("repos/{owner}/{name}"),
        Kind::GitLab => format!("projects/{}", format!("{owner}/{name}").replace('/', "%2F")),
    }
}

fn branch(name: &str) -> String {
    name.replace('/', "%2F")
}

/// The live scene on `kind`, read through `get`, which answers a REST path's JSON. Each forge's
/// own field names are read here, by the harness, so a backend that misreads one disagrees with
/// this rather than with itself.
pub fn discover(
    kind: Kind,
    host: &str,
    owner: &str,
    get: &dyn Fn(&str) -> Result<Value, String>,
) -> Result<Scene, String> {
    let id_of = |name: &str, repo: &Value| -> Result<String, String> {
        match &repo["id"] {
            Value::Number(n) => Ok(n.to_string()),
            other => Err(format!("{owner}/{name} answered no numeric id: {other}")),
        }
    };
    let id = |name: &str| -> Result<String, String> {
        id_of(name, &get(&repo_path(kind, owner, name))?)
    };
    let api = repo_path(kind, owner, "api");
    let first = |path: String, what: &str| -> Result<Value, String> {
        let list = get(&path)?;
        list.as_array()
            .and_then(|l| l.first())
            .cloned()
            .ok_or_else(|| format!("the fixture has no {what} ({path} answered {list})"))
    };
    let text = |v: &Value, field: &str, what: &str| -> Result<String, String> {
        v[field]
            .as_str()
            .map(String::from)
            .ok_or_else(|| format!("{what} has no {field}: {v}"))
    };
    let number = |v: &Value, field: &str, what: &str| -> Result<u64, String> {
        v[field]
            .as_u64()
            .ok_or_else(|| format!("{what} has no {field}: {v}"))
    };
    let open_what = format!("request open from {SAVE} into main");
    let landed_what = format!("request that landed from {LANDED}");
    let (open, head, open_title, open_author, merged, merge) = match kind {
        Kind::GitHub => {
            let open = first(
                format!(
                    "{api}/pulls?state=open&head={owner}:{}&base=main&per_page=1",
                    branch(SAVE)
                ),
                &open_what,
            )?;
            let landed = first(
                format!(
                    "{api}/pulls?state=closed&head={owner}:{}&per_page=1",
                    branch(LANDED)
                ),
                &landed_what,
            )?;
            if landed["merged_at"].is_null() {
                return Err(format!("the {landed_what} was closed, not merged"));
            }
            (
                number(&open, "number", &open_what)?,
                text(&open["head"], "sha", &open_what)?,
                text(&open, "title", &open_what)?,
                text(&open["user"], "login", &open_what)?,
                number(&landed, "number", &landed_what)?,
                text(&landed, "merge_commit_sha", &landed_what)?,
            )
        }
        Kind::GitLab => {
            let open = first(
                format!(
                    "{api}/merge_requests?state=opened&source_branch={}&target_branch=main&per_page=1",
                    branch(SAVE)
                ),
                &open_what,
            )?;
            let landed = first(
                format!(
                    "{api}/merge_requests?state=merged&source_branch={}&per_page=1",
                    branch(LANDED)
                ),
                &landed_what,
            )?;
            (
                number(&open, "iid", &open_what)?,
                text(&open, "sha", &open_what)?,
                text(&open, "title", &open_what)?,
                text(&open["author"], "username", &open_what)?,
                number(&landed, "iid", &landed_what)?,
                text(&landed, "merge_commit_sha", &landed_what)
                    .map_err(|e| format!("{e} (it landed without a merge commit)"))?,
            )
        }
    };
    let api_repo = get(&api)?;
    let api_id = id_of("api", &api_repo)?;
    let api_number = number(&api_repo, "id", "the id of api")?;
    // Read by a field of each forge's own other than the one the backend's `about` prefers:
    // GitHub's `private` flag, GitLab's `visibility` word.
    let api_visibility = match kind {
        Kind::GitHub => match api_repo["private"].as_bool() {
            Some(true) => Visibility::Private,
            Some(false) => Visibility::Public,
            None => return Err(format!("{owner}/api answered no private flag: {api_repo}")),
        },
        Kind::GitLab => api_repo["visibility"]
            .as_str()
            .and_then(Visibility::parse)
            .ok_or_else(|| format!("{owner}/api answered no visibility: {api_repo}"))?,
    };
    // GitHub's fixture holds `queue`, with a merge queue (spec §7); GitLab's free tier has no
    // merge train to give one, so its group holds the two repos alone.
    let queue_id = match kind {
        Kind::GitHub => Some(id("queue")?),
        Kind::GitLab => None,
    };
    // `charter/red`, GitHub only: the one failed check run at its head, which the `annotations`
    // case reads. A fixture without it leaves that case to say so, not the whole run.
    let red = match kind {
        Kind::GitHub => get(&format!(
            "{api}/commits/{}/check-runs?per_page=100",
            branch(RED)
        ))
        .ok()
        .and_then(|runs| {
            runs["check_runs"].as_array().and_then(|list| {
                list.iter().find_map(|run| {
                    (run["conclusion"].as_str() == Some("failure"))
                        .then(|| Some((run["id"].as_u64()?, run["name"].as_str()?.to_string())))
                        .flatten()
                })
            })
        }),
        Kind::GitLab => None,
    };
    Ok(Scene {
        kind,
        host: host.to_string(),
        owner: owner.to_string(),
        tree_id: api_id.clone(),
        api_id,
        web_id: id("web")?,
        queue_id,
        api_visibility,
        open,
        head_at: HeadAt {
            sha: head.clone(),
            base: "main".into(),
            title: open_title,
            author: open_author,
            // The fixture's `api` merges by a merge commit (`docs/forges.md`), never only by
            // squashing.
            squash: false,
            conflicts: false,
            from: Some(HeadBranch {
                repo_id: api_number,
                branch: SAVE.into(),
            }),
        },
        head,
        merged,
        merge,
        opened_from: OPENED_FROM.into(),
        opened: None,
        created: None,
        queue: false,
        // GitHub's `api` names its (absent) merge queue; GitLab's free tier names no train.
        queue_named: matches!(kind, Kind::GitHub),
        base: "main".into(),
        repo: "api".into(),
        red,
        // The issue `update` changes is made per run ([`make_item`]).
        item: None,
    })
}

/// The pauses the sweep after a create takes, one before each listing after the first, while
/// the forge's listing does not yet name the issue the case made: 20 s in all. A forge's issue
/// list follows a create only eventually; GitHub's once answered the night's new issue's number
/// absent, beside the one an earlier run left (run 47273428816).
pub const PAUSES: [Duration; 6] = [
    Duration::from_secs(1),
    Duration::from_secs(2),
    Duration::from_secs(3),
    Duration::from_secs(4),
    Duration::from_secs(5),
    Duration::from_secs(5),
];

/// Close every open issue of `api` carrying the label `create` gives workspace `alpha`
/// (`ws:alpha` on GitHub, `charter::ws::alpha` on GitLab) and titled [`ISSUE_TITLE`], by the numbers
/// the forge's own listing names (GitHub's `number`, GitLab's `iid`), never a pull request, and
/// answer the numbers closed. `create` runs it before and after itself, so an issue a failed run
/// left behind is closed by the next.
///
/// With `made`, the number of the issue the case just opened, a listing that does not name it
/// yet is asked again after each of [`PAUSES`] in turn, through `pause`, closing what each
/// listing names that an earlier one did not, until `made` is among them or the pauses run out.
/// It answers what it closed either way; the case says whether `made` was.
pub fn sweep(
    kind: Kind,
    api: &str,
    made: Option<u64>,
    get: &dyn Fn(&str) -> Result<Value, String>,
    close: &dyn Fn(u64) -> Result<(), String>,
    pause: &dyn Fn(Duration),
) -> Result<Vec<u64>, String> {
    let mut closed = Vec::new();
    let mut pauses = PAUSES.iter();
    loop {
        for n in listed(kind, api, get)? {
            if !closed.contains(&n) {
                close(n)?;
                closed.push(n);
            }
        }
        match (made, pauses.next()) {
            (Some(made), Some(wait)) if !closed.contains(&made) => pause(*wait),
            _ => return Ok(closed),
        }
    }
}

/// The numbers of the open issues [`sweep`] closes, as one listing of the forge names them.
fn listed(
    kind: Kind,
    api: &str,
    get: &dyn Fn(&str) -> Result<Value, String>,
) -> Result<Vec<u64>, String> {
    let label = workspace_label(kind, "alpha").replace(':', "%3A");
    let (path, number) = match kind {
        Kind::GitHub => (
            format!("{api}/issues?state=open&labels={label}&per_page=100"),
            "number",
        ),
        Kind::GitLab => (
            format!("{api}/issues?state=opened&labels={label}&per_page=100"),
            "iid",
        ),
    };
    let listed = get(&path)?;
    let open = listed
        .as_array()
        .ok_or_else(|| format!("{path} answered no list: {listed}"))?;
    open.iter()
        .filter(|issue| {
            issue["title"].as_str() == Some(ISSUE_TITLE) && issue.get("pull_request").is_none()
        })
        .map(|issue| {
            issue[number]
                .as_u64()
                .ok_or_else(|| format!("an issue with no {number}: {issue}"))
        })
        .collect()
}

/// How long a per-run branch or request is left before the sweep takes it: a day, so a night
/// still running is never swept by another.
pub const A_DAY: i64 = 86_400;

/// What a mutating case needs made for it (spec §7, "Per-run requests").
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Plan {
    /// The repo the case asks about: `api`, or `queue` for the one that goes through a merge
    /// queue.
    pub repo: &'static str,
    /// Whether the run opens the request, or the case opens it itself (`open_draft`).
    pub opens_request: bool,
    /// Whether the request goes into `main` through the repo's merge queue, which lands it
    /// later: nothing of it is closed or deleted at the end, and the sweep takes what is left.
    pub through_queue: bool,
}

/// The per-run plan of `case` on `kind`, or `None` for a case that mutates nothing there.
/// GitLab's group holds no `queue`, and its free tier no merge train, so `enqueue_at` has no
/// per-run scene on GitLab (spec §7, "GitLab, free tier only").
pub fn plan(kind: Kind, case: &str) -> Option<Plan> {
    let own = |repo, opens_request, through_queue| {
        Some(Plan {
            repo,
            opens_request,
            through_queue,
        })
    };
    match case {
        "open_draft" => own("api", false, false),
        "request_auto_merge" | "merge_when_ready" | "merge_at" | "comment" | "keep_images"
        // Merges its own request, so the closed list it reads names one this run merged
        // (run 51323144086: the fixture's own merged request had aged off the page).
        | "recently_closed" => own("api", true, false),
        "enqueue_at" if kind == Kind::GitHub => own("queue", true, true),
        _ => None,
    }
}

/// The name of the passing commit status [`passes_at_head`] sets on the per-run head.
pub const PASSING_STATUS: &str = "forge-live";

/// Whether `case`'s per-run head on `kind` is given one passing commit status
/// ([`PASSING_STATUS`]), which GitLab keeps as an external pipeline that passed:
/// `merge_when_ready` on GitLab.
///
/// That case merges a request whose one check passed. On GitLab a head cut from `main`, which
/// holds no pipeline file, gets no pipeline. purlis then waits, because `charter/save` ran a
/// pipeline, unless the project record it reads proves that none will run, and the fixture's
/// Developer is not given that proof (run 49233911744). A status is set through the API with
/// no runner, so no job runs and no account needs verifying. GitHub's twin has no sign to
/// wait on: no other request into its per-run base ever had a check.
pub fn passes_at_head(kind: Kind, case: &str) -> bool {
    kind == Kind::GitLab && case == "merge_when_ready"
}

/// The words the title of the issue [`make_item`] opens starts with; the sweep closes an open
/// one a day old.
pub const ITEM_TITLE: &str = "forge-live update";

/// The label the `update` case sets on its per-run issue: one the fixture's `api` holds (the
/// wizard makes it), so no run makes a label.
pub const ITEM_LABEL: &str = "alpha";

/// Whether `case` on `kind` changes an issue and a milestone the run makes for it: `update` on
/// GitLab (G3b, #8842). GitHub's `update` waits for its fixture (#8841).
pub fn makes_item(kind: Kind, case: &str) -> bool {
    kind == Kind::GitLab && case == "update"
}

/// What [`make_item`] has made so far, each as soon as the forge has made it, so a step that
/// fails still leaves [`clean_up_item`] all it needs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct MadeItem {
    /// The issue, by its `iid`.
    pub issue: Option<u64>,
    /// The milestone, by its project-wide `id`, which GitLab deletes it by.
    pub milestone: Option<u64>,
}

/// The per-run issue and milestone of `case` in run `run`, made in `owner`'s `api` on GitLab
/// through `write` (the `update` case's per-run scene, G3b): the milestone `live/<run>/<case>`
/// and an open issue titled [`ITEM_TITLE`] and the run, with no label, milestone or assignee.
/// The case then retitles, closes, labels and sets the milestone of that issue alone.
pub fn make_item(
    kind: Kind,
    owner: &str,
    run: &str,
    case: &str,
    write: &dyn Fn(&Call) -> Result<Value, String>,
    made: &mut MadeItem,
) -> Result<Item, String> {
    if kind != Kind::GitLab {
        return Err(format!("{case} makes no per-run issue on {kind:?} (#8841)"));
    }
    let api = repo_path(kind, owner, "api");
    let title = format!("live/{run}/{case}");
    let milestone = write(&Call::write(
        Method::Post,
        format!("{api}/milestones"),
        vec![Field::text("title", &title)],
    ))
    .map_err(|e| format!("making the milestone {title}: {e}"))?;
    let id = milestone["id"]
        .as_u64()
        .ok_or_else(|| format!("the new milestone has no id: {milestone}"))?;
    made.milestone = Some(id);
    let iid = milestone["iid"]
        .as_u64()
        .ok_or_else(|| format!("the new milestone has no iid: {milestone}"))?;
    let issue = write(&Call::write(
        Method::Post,
        format!("{api}/issues"),
        vec![
            Field::text("title", &format!("{ITEM_TITLE} {run}")),
            Field::text(
                "description",
                &format!("The forge-live run {run}'s own issue, which {case} changes and closes."),
            ),
        ],
    ))
    .map_err(|e| format!("making the issue of {case}: {e}"))?;
    let number = issue["iid"]
        .as_u64()
        .ok_or_else(|| format!("the new issue has no iid: {issue}"))?;
    made.issue = Some(number);
    Ok(Item {
        number,
        milestone: iid,
        milestone_title: title,
        label: ITEM_LABEL.into(),
        assignees: Vec::new(),
    })
}

/// Ends what [`make_item`] made in `owner`'s `api`, through `write`: it closes the issue (the
/// case closed it already when it passed; GitLab answers a close of a closed issue as done), then
/// deletes the milestone. A Developer cannot delete an issue, so the issue stays, closed. It
/// answers each step that failed, for the run to tell, and never stops half-way.
pub fn clean_up_item(
    kind: Kind,
    owner: &str,
    made: &MadeItem,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Vec<String> {
    let api = repo_path(kind, owner, "api");
    let mut failed = Vec::new();
    if let Some(iid) = made.issue
        && let Err(e) = write(&Call::write(
            Method::Put,
            format!("{api}/issues/{iid}"),
            vec![Field::text("state_event", "close")],
        ))
    {
        failed.push(format!("closing the issue {iid}: {e}"));
    }
    if let Some(id) = made.milestone
        && let Err(e) = write(&Call::write(
            Method::Delete,
            format!("{api}/milestones/{id}"),
            vec![],
        ))
    {
        failed.push(format!("deleting the milestone {id}: {e}"));
    }
    failed
}

/// What [`sweep_item_leftovers`] took: the issues it closed by `iid`, the milestones it deleted
/// by `id`.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct SweptItems {
    pub closed: Vec<u64>,
    pub deleted: Vec<u64>,
}

/// Close and delete what earlier runs' [`make_item`] left in `owner`'s `api` on GitLab that is
/// older than a day at `now`, by GitLab's own lists: active milestones titled exactly
/// `live/<run>/<case>`, and open issues whose title starts with [`ITEM_TITLE`]. Answers what it
/// took.
pub fn sweep_item_leftovers(
    kind: Kind,
    owner: &str,
    now: i64,
    get: &dyn Fn(&str) -> Result<Value, String>,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Result<SweptItems, String> {
    let mut took = SweptItems::default();
    if kind != Kind::GitLab {
        return Ok(took);
    }
    let api = repo_path(kind, owner, "api");
    let old = |entry: &Value| -> Result<bool, String> {
        let at = entry["created_at"]
            .as_str()
            .ok_or_else(|| format!("no created_at: {entry}"))?;
        Ok(now - epoch(at)? > A_DAY)
    };
    let milestones = get(&format!(
        "{api}/milestones?state=active&search=live%2F&per_page=100"
    ))?;
    for m in milestones.as_array().into_iter().flatten() {
        let title = m["title"].as_str().unwrap_or_default();
        let run_made = title
            .strip_prefix("live/")
            .is_some_and(|rest| rest.split('/').count() == 2);
        if run_made && old(m)? {
            let id = m["id"].as_u64().ok_or("a milestone with no id")?;
            write(&Call::write(
                Method::Delete,
                format!("{api}/milestones/{id}"),
                vec![],
            ))?;
            took.deleted.push(id);
        }
    }
    let issues = get(&format!(
        "{api}/issues?state=opened&in=title&search=forge-live%20update&per_page=100"
    ))?;
    for issue in issues.as_array().into_iter().flatten() {
        let title = issue["title"].as_str().unwrap_or_default();
        if title.starts_with(&format!("{ITEM_TITLE} ")) && old(issue)? {
            let iid = issue["iid"].as_u64().ok_or("an issue with no iid")?;
            write(&Call::write(
                Method::Put,
                format!("{api}/issues/{iid}"),
                vec![Field::text("state_event", "close")],
            ))?;
            took.closed.push(iid);
        }
    }
    Ok(took)
}

/// One `refs/heads/live/…` ref the forge lists, and when its tip was committed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedRef {
    pub name: String,
    pub tip_at: i64,
}

/// One item of the forge's list of requests and issues, in any state. `head` is the repo
/// (`owner/name`) and branch a request is from, and `None` for an issue, a request whose head
/// repo is gone, or one whose head repo is not the repo it asks to merge into. `base` is the
/// branch it asks to merge into.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ListedItem {
    pub number: u64,
    pub head: Option<(String, String)>,
    pub base: Option<String>,
    pub open: bool,
    pub opened_at: i64,
}

/// What the sweep takes.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Sweeping {
    /// The numbers of the requests to close.
    pub close: Vec<u64>,
    /// The refs to delete, each `refs/heads/live/…`.
    pub delete: Vec<String>,
}

/// The prefix of the proof branch a request's browser proof is kept on.
const PROOF_REFS: &str = "refs/heads/purlis/browser-proof/pr-";

/// What the `finally` sweep takes of `fixture` (`owner/name`) at `now`, by what the forge
/// lists: an open request whose head repo **is** the fixture and whose head branch starts
/// `live/`, a ref that starts exactly `refs/heads/live/`, and a proof ref
/// (`refs/heads/purlis/browser-proof/pr-<n>`) of a request that is such a one, each older than a
/// day. A stranger's request (a fork's, whatever its branch is called) and any issue stay, and
/// so does a proof ref whose request is not one of the run's.
///
/// A `live/` ref also stays while a request that stays names it as its head or its base, or
/// while any ref of its own run (`live/<run>/…`) is young: a base's tip is `main`'s, which is
/// old the day the run makes it.
pub fn sweeping(fixture: &str, refs: &[ListedRef], items: &[ListedItem], now: i64) -> Sweeping {
    let old = |at: i64| now - at > A_DAY;
    // A request of the fixture's own, from a `live/` branch: the only kind the sweep may touch.
    let ours = |item: &ListedItem| {
        item.head.as_ref().is_some_and(|(repo, branch)| {
            repo.eq_ignore_ascii_case(fixture) && branch.starts_with("live/")
        })
    };
    let close: Vec<u64> = items
        .iter()
        .filter(|item| item.open && ours(item) && old(item.opened_at))
        .map(|item| item.number)
        .collect();
    let stays = |item: &&ListedItem| item.open && !close.contains(&item.number);
    // A branch a request that stays still names is not deleted from under it.
    let held = |name: &str| {
        let branch = name.strip_prefix("refs/heads/");
        items.iter().filter(stays).any(|item| {
            let head = ours(item)
                && item
                    .head
                    .as_ref()
                    .is_some_and(|(_, b)| Some(b.as_str()) == branch);
            let base = branch.is_some_and(|b| item.base.as_deref() == Some(b));
            head || base
        })
    };
    let run_of = |name: &str| {
        name.strip_prefix("refs/heads/live/")
            .and_then(|rest| rest.split_once('/'))
            .map(|(run, _)| run.to_string())
    };
    let run_is_young = |name: &str| {
        run_of(name).is_some_and(|run| {
            refs.iter()
                .any(|r| run_of(&r.name).as_ref() == Some(&run) && !old(r.tip_at))
        })
    };
    // The request a proof ref is of, when the ref is exactly `pr-<digits>`.
    let proof_of = |name: &str| {
        let digits = name.strip_prefix(PROOF_REFS)?;
        if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        digits.parse::<u64>().ok()
    };
    let delete = refs
        .iter()
        .filter(|r| {
            if r.name.starts_with("refs/heads/live/") {
                return old(r.tip_at) && !held(&r.name) && !run_is_young(&r.name);
            }
            // A proof ref goes only with a request of the run's own kind, in any state.
            old(r.tip_at)
                && proof_of(&r.name).is_some_and(|n| {
                    items
                        .iter()
                        .any(|item| item.number == n && ours(item) && !stays(&item))
                })
        })
        .map(|r| r.name.clone())
        .collect();
    Sweeping { close, delete }
}

/// A plain `GET` through `http`, as JSON.
fn get(http: &Http, forge: &Forge, path: &str) -> Result<Value, String> {
    let reply = http
        .send(forge, &Call::get(path, purlis_core::forge::LIST_TIMEOUT))
        .map_err(|e| format!("{path}: {}", e.said()))?;
    if !reply.ok() {
        return Err(format!("{path}: {}", reply.said(forge.kind)));
    }
    serde_json::from_str(&reply.out).map_err(|e| format!("{path}: not JSON: {e}"))
}

/// The scene on `kind`, read once per run.
fn scene(kind: Kind, target: &Target, http: &Http) -> Scene {
    static GITHUB: OnceLock<Result<Scene, String>> = OnceLock::new();
    static GITLAB: OnceLock<Result<Scene, String>> = OnceLock::new();
    let cell = match kind {
        Kind::GitHub => &GITHUB,
        Kind::GitLab => &GITLAB,
    };
    cell.get_or_init(|| {
        discover(kind, &target.forge.host, &target.owner, &|path| {
            get(http, &target.forge, path)
        })
    })
    .clone()
    .unwrap_or_else(|e| panic!("the live fixture on {}: {e}", target.forge.host))
}

/// A write through `http`, as JSON (`null` for an answer with no body).
fn write(http: &Http, forge: &Forge, call: &Call) -> Result<Value, String> {
    let reply = http
        .send(forge, call)
        .map_err(|e| format!("{:?}: {}", call.endpoint, e.said()))?;
    if !reply.ok() {
        return Err(format!("{:?}: {}", call.endpoint, reply.said(forge.kind)));
    }
    if reply.out.trim().is_empty() {
        return Ok(Value::Null);
    }
    serde_json::from_str(&reply.out).map_err(|e| format!("{:?}: not JSON: {e}", call.endpoint))
}

/// The run's id: the workflow run's, and its attempt, or the time on a machine of the person's.
fn run_id() -> &'static str {
    static RUN: OnceLock<String> = OnceLock::new();
    RUN.get_or_init(|| match std::env::var("GITHUB_RUN_ID") {
        Ok(id) if !id.trim().is_empty() => format!(
            "{}-{}",
            id.trim(),
            std::env::var("GITHUB_RUN_ATTEMPT").unwrap_or_else(|_| "1".into())
        ),
        _ => format!("local-{}", jiff::Timestamp::now().as_second()),
    })
}

/// The repos whose old leftovers this process has swept already: once each, by the first case
/// to end.
fn swept() -> &'static Mutex<HashSet<String>> {
    static SWEPT: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();
    SWEPT.get_or_init(Mutex::default)
}

/// What a case's per-run scene has made on the fixture so far: each branch and the request as
/// soon as the forge has made it, so a step that fails leaves [`clean_up`] all it needs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Made {
    /// The request the run opened, by the forge's number (GitHub's `number`, GitLab's `iid`).
    pub number: Option<u64>,
    /// The branches the run made, and on GitHub the proof branch `keep_images` writes.
    pub branches: Vec<String>,
}

/// The write that closes request `number` of the repo at `api`.
fn close_request(kind: Kind, api: &str, number: u64) -> Call {
    match kind {
        Kind::GitHub => Call::write(
            Method::Patch,
            format!("{api}/pulls/{number}"),
            vec![Field::text("state", "closed")],
        ),
        Kind::GitLab => Call::write(
            Method::Put,
            format!("{api}/merge_requests/{number}"),
            vec![Field::text("state_event", "close")],
        ),
    }
}

/// The write that deletes the branch `name` of the repo at `api`: GitLab's path escapes it as
/// one segment.
fn delete_branch(kind: Kind, api: &str, name: &str) -> Call {
    let path = match kind {
        Kind::GitHub => format!("{api}/git/refs/heads/{name}"),
        Kind::GitLab => format!("{api}/repository/branches/{}", branch(name)),
    };
    Call::write(Method::Delete, path, vec![])
}

/// Ends what a case's per-run scene made in `owner/repo` (the `finally` of spec §7), through
/// `get` and `write`: it closes the request, then deletes the branches. It answers each step
/// that failed, for the run to tell: a clean-up never stops half-way, and what it leaves the
/// next night's sweep takes. A request that goes through a merge queue is left to the queue and
/// to the sweep a day later: closing it would take it out of the queue.
///
/// Deleting a request's head branch closes it on GitHub, but not on GitLab, where the request
/// stays open from a branch that is gone. So on GitLab the requests still open from the run's
/// head are read from the forge's own listing and closed, which takes a draft the case opened
/// itself (`open_draft`) as well as the run's own; a request that merged is not listed.
pub fn clean_up(
    kind: Kind,
    owner: &str,
    repo: &str,
    made: &Made,
    through_queue: bool,
    get: &dyn Fn(&str) -> Result<Value, String>,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Vec<String> {
    let mut failed = Vec::new();
    if through_queue {
        return failed;
    }
    let api = repo_path(kind, owner, repo);
    let mut numbers: Vec<u64> = made.number.into_iter().collect();
    if kind == Kind::GitLab {
        let mut listed = Vec::new();
        for name in made.branches.iter().filter(|b| b.ends_with("/head")) {
            let path = format!(
                "{api}/merge_requests?state=opened&source_branch={}&per_page=100",
                branch(name)
            );
            match get(&path) {
                Ok(list) => listed.extend(
                    list.as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(|mr| mr["iid"].as_u64()),
                ),
                Err(e) => failed.push(format!("listing the requests from {name}: {e}")),
            }
        }
        // With every listing read, it is the forge's word on what is still open.
        if failed.is_empty() {
            numbers = listed;
        } else {
            numbers.extend(listed);
        }
        numbers.sort_unstable();
        numbers.dedup();
    }
    for number in numbers {
        if let Err(e) = write(&close_request(kind, &api, number)) {
            // On GitHub a request that merged is closed already, and the forge says so.
            failed.push(format!("closing the request {number}: {e}"));
        }
    }
    for name in &made.branches {
        if let Err(e) = write(&delete_branch(kind, &api, name)) {
            failed.push(format!("deleting the branch {name}: {e}"));
        }
    }
    failed
}

/// A case's own per-run branches and request, ended when the case ends, however it ends (the
/// `finally` of spec §7), by [`clean_up`], and then the repo's old leftovers, swept once.
pub struct Finally {
    http: Arc<Http>,
    forge: Forge,
    owner: String,
    repo: String,
    made: Made,
    through_queue: bool,
    /// The issue and milestone [`make_item`] made, if the case has them.
    item: Option<MadeItem>,
}

/// A clean-up that failed is told, never a panic in a drop: the next night sweeps it.
fn told(what: &str) {
    use std::io::Write as _;
    let _ = writeln!(std::io::stderr(), "per-run clean-up, {what}");
}

impl Drop for Finally {
    fn drop(&mut self) {
        let (http, forge) = (&self.http, &self.forge);
        let kind = forge.kind;
        for failed in clean_up(
            kind,
            &self.owner,
            &self.repo,
            &self.made,
            self.through_queue,
            &|path| get(http, forge, path),
            &|call| write(http, forge, call),
        ) {
            told(&failed);
        }
        let first = swept()
            .lock()
            .map(|mut done| done.insert(format!("{}:{}/{}", kind.word(), self.owner, self.repo)))
            .unwrap_or(false);
        if first
            && let Err(e) = sweep_leftovers(
                kind,
                &self.owner,
                &self.repo,
                jiff::Timestamp::now().as_second(),
                &|path| get(http, forge, path),
                &|call| write(http, forge, call),
            )
        {
            told(&format!("sweeping the leftovers: {e}"));
        }
        if let Some(item) = &self.item {
            for failed in clean_up_item(kind, &self.owner, item, &|call| write(http, forge, call)) {
                told(&failed);
            }
            let first = swept()
                .lock()
                .map(|mut done| done.insert(format!("items:{}:{}", kind.word(), self.owner)))
                .unwrap_or(false);
            if first
                && let Err(e) = sweep_item_leftovers(
                    kind,
                    &self.owner,
                    jiff::Timestamp::now().as_second(),
                    &|path| get(http, forge, path),
                    &|call| write(http, forge, call),
                )
            {
                told(&format!("sweeping the issues and milestones left: {e}"));
            }
        }
    }
}

/// The epoch second of an RFC 3339 time the forge wrote.
fn epoch(text: &str) -> Result<i64, String> {
    text.parse::<jiff::Timestamp>()
        .map(|t| t.as_second())
        .map_err(|e| format!("{text}: not a time: {e}"))
}

/// Close and delete what earlier runs left in `owner/repo` that is older than a day at `now`, by
/// the forge's own lists (the newest five hundred requests, in any state), as [`sweeping`]
/// chooses it, through `get` and `write`. Answers what it took.
pub fn sweep_leftovers(
    kind: Kind,
    owner: &str,
    repo: &str,
    now: i64,
    get: &dyn Fn(&str) -> Result<Value, String>,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Result<Sweeping, String> {
    let api = repo_path(kind, owner, repo);
    let fixture = format!("{owner}/{repo}");
    let (refs, items) = match kind {
        Kind::GitHub => listed_on_github(&api, get)?,
        Kind::GitLab => listed_on_gitlab(&api, &fixture, get)?,
    };
    let taking = sweeping(&fixture, &refs, &items, now);
    for number in &taking.close {
        write(&close_request(kind, &api, *number))?;
    }
    for name in &taking.delete {
        let name = name.strip_prefix("refs/heads/").unwrap_or(name);
        write(&delete_branch(kind, &api, name))?;
    }
    Ok(taking)
}

/// The leftovers GitHub lists in the repo at `api`: its `live/` and proof refs, each with its
/// tip's commit time, and its newest five hundred pull requests.
fn listed_on_github(
    api: &str,
    get: &dyn Fn(&str) -> Result<Value, String>,
) -> Result<(Vec<ListedRef>, Vec<ListedItem>), String> {
    let mut listed = Vec::new();
    // The run's own branches, and the proof branches the `keep_images` case writes.
    for prefix in ["live/", "purlis/browser-proof/"] {
        let refs = get(&format!("{api}/git/matching-refs/heads/{prefix}"))?;
        for entry in refs.as_array().into_iter().flatten() {
            let (Some(name), Some(sha)) = (entry["ref"].as_str(), entry["object"]["sha"].as_str())
            else {
                continue;
            };
            let commit = get(&format!("{api}/git/commits/{sha}"))?;
            let at = commit["committer"]["date"]
                .as_str()
                .ok_or_else(|| format!("{name}: its tip names no date"))?;
            listed.push(ListedRef {
                name: name.to_string(),
                tip_at: epoch(at)?,
            });
        }
    }
    let mut items = Vec::new();
    // At most five pages: the sweep takes what it can reach, and the next night takes the rest.
    for page in 1..=5 {
        let pulls = get(&format!("{api}/pulls?state=all&per_page=100&page={page}"))?;
        let list = pulls.as_array().cloned().unwrap_or_default();
        for pull in &list {
            // From a repo other than the one it asks to merge into, it is a stranger's.
            let same_repo = pull["head"]["repo"]["id"]
                .as_u64()
                .is_some_and(|id| pull["base"]["repo"]["id"].as_u64() == Some(id));
            let head = pull["head"]["repo"]["full_name"]
                .as_str()
                .zip(pull["head"]["ref"].as_str())
                .filter(|_| same_repo)
                .map(|(repo, branch)| (repo.to_string(), branch.to_string()));
            items.push(ListedItem {
                number: pull["number"].as_u64().ok_or("a request with no number")?,
                head,
                base: pull["base"]["ref"].as_str().map(String::from),
                open: pull["state"].as_str() == Some("open"),
                opened_at: epoch(
                    pull["created_at"]
                        .as_str()
                        .ok_or("a request with no date")?,
                )?,
            });
        }
        if list.len() < 100 {
            break;
        }
    }
    Ok((listed, items))
}

/// The leftovers GitLab lists in the project at `api`, which is `fixture` (`owner/name`): its
/// branches that start `live/`, each with its tip's commit time, and its newest five hundred
/// merge requests. GitLab writes no proof branch: `keep_images` uploads to the project.
fn listed_on_gitlab(
    api: &str,
    fixture: &str,
    get: &dyn Fn(&str) -> Result<Value, String>,
) -> Result<(Vec<ListedRef>, Vec<ListedItem>), String> {
    // `^live/` asks for the names that start so; [`sweeping`] keeps only exactly `live/…`.
    let branches = get(&format!(
        "{api}/repository/branches?search=%5Elive%2F&per_page=100"
    ))?;
    let mut listed = Vec::new();
    for entry in branches.as_array().into_iter().flatten() {
        let Some(name) = entry["name"].as_str() else {
            continue;
        };
        let at = entry["commit"]["committed_date"]
            .as_str()
            .ok_or_else(|| format!("{name}: its tip names no date"))?;
        listed.push(ListedRef {
            name: format!("refs/heads/{name}"),
            tip_at: epoch(at)?,
        });
    }
    let mut items = Vec::new();
    for page in 1..=5 {
        let mrs = get(&format!(
            "{api}/merge_requests?state=all&per_page=100&page={page}"
        ))?;
        let list = mrs.as_array().cloned().unwrap_or_default();
        for mr in &list {
            // From a project other than the one it asks to merge into, it is a stranger's.
            let same_project = mr["source_project_id"]
                .as_u64()
                .is_some_and(|id| mr["target_project_id"].as_u64() == Some(id));
            let head = mr["source_branch"]
                .as_str()
                .filter(|_| same_project)
                .map(|branch| (fixture.to_string(), branch.to_string()));
            items.push(ListedItem {
                number: mr["iid"].as_u64().ok_or("a merge request with no iid")?,
                head,
                base: mr["target_branch"].as_str().map(String::from),
                open: mr["state"].as_str() == Some("opened"),
                opened_at: epoch(
                    mr["created_at"]
                        .as_str()
                        .ok_or("a merge request with no date")?,
                )?,
            });
        }
        if list.len() < 100 {
            break;
        }
    }
    Ok((listed, items))
}

/// Makes the branch `name` of the GitHub repo at `api` (`repos/<owner>/<repo>`) point at `sha`,
/// through `get` and `write`.
///
/// GitHub refuses a new ref with a bare `Reference update failed` (HTTP 422) for more than one
/// cause, and the night of 2026-12-07 had nothing more to read (run 47858550461). So a refusal is
/// looked into. A branch of the same name, which an earlier try left, is moved to `sha`. Anything
/// else is named for the person to clear on the fixture: a branch named as a folder above it (git
/// holds a name as a branch or as a folder of branches, never both), or a rule that applies to
/// it. Nothing on the fixture is deleted here.
pub fn branch_at(
    api: &str,
    name: &str,
    sha: &str,
    get: &dyn Fn(&str) -> Result<Value, String>,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Result<(), String> {
    let made = write(&Call::write(
        Method::Post,
        format!("{api}/git/refs"),
        vec![
            Field::text("ref", &format!("refs/heads/{name}")),
            Field::text("sha", sha),
        ],
    ));
    let refused = match made {
        Ok(_) => return Ok(()),
        Err(refused) => refused,
    };
    let repo = api.strip_prefix("repos/").unwrap_or(api);
    // `git/ref/` answers only the exact name; its `ref` is checked all the same.
    let held = |branch: &str| {
        get(&format!("{api}/git/ref/heads/{branch}"))
            .is_ok_and(|r| r["ref"].as_str() == Some(format!("refs/heads/{branch}").as_str()))
    };
    if held(name) {
        return write(&Call::write(
            Method::Patch,
            format!("{api}/git/refs/heads/{name}"),
            vec![Field::text("sha", sha), Field::typed("force", "true")],
        ))
        .map(drop)
        .map_err(|e| {
            format!(
                "{refused}: `{name}` is on {repo} already, and moving it to {sha} was refused \
                 too: {e}"
            )
        });
    }
    let parts: Vec<&str> = name.split('/').collect();
    for end in 1..parts.len() {
        let above = parts[..end].join("/");
        if held(&above) {
            return Err(format!(
                "{refused}: the branch `{above}` is on {repo}, and git cannot make `{name}` \
                 under a branch of that name. An admin of the fixture deletes `{above}` (the \
                 token may not: only-live refuses it any branch outside live/**)"
            ));
        }
    }
    if let Ok(rules) = get(&format!("{api}/rules/branches/{name}")) {
        let named: Vec<String> = rules
            .as_array()
            .into_iter()
            .flatten()
            .map(|r| {
                format!(
                    "{} (ruleset {})",
                    r["type"].as_str().unwrap_or("a rule"),
                    r["ruleset_id"]
                )
            })
            .collect();
        if !named.is_empty() {
            return Err(format!(
                "{refused}: rules apply to `{name}` on {repo}: {}. only-live must exclude \
                 live/**/* (a bare live/** leaves out one level only): read the rulesets back \
                 with `wizard-forge-live-github.sh --rotate`",
                named.join(", ")
            ));
        }
    }
    Err(format!(
        "{refused}: no branch of that name or above it is on {repo}, and no rule applies to it: \
         check that the token still has Contents write on {repo}"
    ))
}

/// Makes the branch `name` of the GitLab project at `api` (`projects/<owner>%2F<repo>`) point at
/// `sha`, through `write`. The account is a Developer, who may make any branch no protected
/// branch names: a refusal says where on the fixture to look.
fn gitlab_branch_at(
    api: &str,
    name: &str,
    sha: &str,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Result<(), String> {
    let project = api
        .strip_prefix("projects/")
        .unwrap_or(api)
        .replace("%2F", "/");
    write(&Call::write(
        Method::Post,
        format!("{api}/repository/branches"),
        vec![Field::text("branch", name), Field::text("ref", sha)],
    ))
    .map(drop)
    .map_err(|refused| {
        format!(
            "{refused}: making `{name}` on {project} was refused. The account is a Developer of \
             {project}, who may make any branch no protected branch names: only `main` is \
             protected on the fixture, never a pattern that matches `live/*` (Settings → \
             Repository → Protected branches; `wizard-forge-live-gitlab.sh` reads them back)"
        )
    })
}

/// The commit `main` of the repo at `api` is at.
fn main_at(
    kind: Kind,
    api: &str,
    get: &dyn Fn(&str) -> Result<Value, String>,
) -> Result<String, String> {
    let (path, field) = match kind {
        Kind::GitHub => (format!("{api}/git/ref/heads/main"), "/object/sha"),
        Kind::GitLab => (format!("{api}/repository/branches/main"), "/commit/id"),
    };
    let main = get(&path)?;
    main.pointer(field)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| format!("{path} names no commit: {main}"))
}

/// Adds `file`, holding `text`, to the branch `on` of the repo at `api` in one commit with
/// `message`, and answers the commit. GitHub's is made under the account's `noreply` address;
/// GitLab's is the machine user's own, under its commit email, with no author named.
fn commit_file(
    kind: Kind,
    api: &str,
    on: &str,
    file: &str,
    text: &str,
    message: &str,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Result<String, String> {
    let (call, field) = match kind {
        Kind::GitHub => {
            use base64::Engine as _;
            let call = Call::write(
                Method::Put,
                format!("{api}/contents/{file}"),
                vec![
                    Field::text("message", message),
                    Field::text(
                        "content",
                        &base64::engine::general_purpose::STANDARD.encode(text),
                    ),
                    Field::text("branch", on),
                    Field::text("committer[name]", "charter-forge-live"),
                    Field::text(
                        "committer[email]",
                        "charter-forge-live@users.noreply.github.com",
                    ),
                ],
            );
            (call, "/commit/sha")
        }
        Kind::GitLab => {
            let call = Call::write(
                Method::Post,
                format!("{api}/repository/commits"),
                vec![
                    Field::text("branch", on),
                    Field::text("commit_message", message),
                    Field::text("actions[][action]", "create"),
                    Field::text("actions[][file_path]", file),
                    Field::text("actions[][content]", text),
                ],
            );
            (call, "/id")
        }
    };
    let made = write(&call)?;
    made.pointer(field)
        .and_then(Value::as_str)
        .map(String::from)
        .ok_or_else(|| format!("the commit write named no commit: {made}"))
}

/// Opens a request from `head` into `base` of the repo at `api`, and answers its number.
fn open_request(
    kind: Kind,
    api: &str,
    head: &str,
    base: &str,
    title: &str,
    write: &dyn Fn(&Call) -> Result<Value, String>,
) -> Result<u64, String> {
    let body = "A per-run request of the nightly forge-live run: it closes it, or the next \
                night's sweep does.\n\n<!-- purlis-save -->";
    let (call, number) = match kind {
        Kind::GitHub => (
            Call::write(
                Method::Post,
                format!("{api}/pulls"),
                vec![
                    Field::text("title", title),
                    Field::text("head", head),
                    Field::text("base", base),
                    Field::text("body", body),
                ],
            ),
            "number",
        ),
        Kind::GitLab => (
            Call::write(
                Method::Post,
                format!("{api}/merge_requests"),
                vec![
                    Field::text("source_branch", head),
                    Field::text("target_branch", base),
                    Field::text("title", title),
                    Field::text("description", body),
                ],
            ),
            "iid",
        ),
    };
    let opened = write(&call)?;
    opened[number]
        .as_u64()
        .ok_or_else(|| format!("the new request has no {number}: {opened}"))
}

/// The per-run branches and request of `case` in run `run`, made on `kind`'s fixture of `owner`
/// through `get` and `write` (spec §7): `live/<run>/<case>/base` at the repo's `main` and
/// `live/<run>/<case>/head` one commit more, and unless the case opens it itself, the request
/// from the head into the base, or into `main` where it goes through the merge queue. Each
/// thing made goes into `made` as soon as the forge has made it, so a step that fails still
/// cleans up ([`clean_up`]).
#[allow(clippy::too_many_arguments)]
pub fn make_per_run(
    kind: Kind,
    owner: &str,
    run: &str,
    case: &str,
    plan: Plan,
    get: &dyn Fn(&str) -> Result<Value, String>,
    write: &dyn Fn(&Call) -> Result<Value, String>,
    made: &mut Made,
) -> Result<PerRun, String> {
    let api = repo_path(kind, owner, plan.repo);
    let stem = format!("live/{run}/{case}");
    let (base, head_branch) = (format!("{stem}/base"), format!("{stem}/head"));
    let main = main_at(kind, &api, get).map_err(|e| format!("{owner}/{}: {e}", plan.repo))?;
    let branch_at = |name: &str, sha: &str| match kind {
        Kind::GitHub => branch_at(&api, name, sha, get, write),
        Kind::GitLab => gitlab_branch_at(&api, name, sha, write),
    };
    let landing = if plan.through_queue {
        "main".to_string()
    } else {
        branch_at(&base, &main)?;
        made.branches.push(base.clone());
        base.clone()
    };
    branch_at(&head_branch, &main)?;
    made.branches.push(head_branch.clone());
    // One commit more than the base: the file is the run's own and conflicts with nothing.
    let head = commit_file(
        kind,
        &api,
        &head_branch,
        &format!("live-{}-{case}.txt", run.replace('/', "-")),
        &format!("the forge-live run {run}, case {case}\n"),
        &format!("Per-run request of {case}, run {run}"),
        write,
    )?;
    if passes_at_head(kind, case) {
        // Before the request opens, so GitLab takes the status's pipeline as its head pipeline.
        write(&Call::write(
            Method::Post,
            format!("{api}/statuses/{head}"),
            vec![
                Field::text("state", "success"),
                Field::text("ref", &head_branch),
                Field::text("name", PASSING_STATUS),
            ],
        ))?;
    }
    let number = if plan.opens_request {
        let number = open_request(
            kind,
            &api,
            &head_branch,
            &landing,
            &format!("forge-live {case} {run}"),
            write,
        )?;
        made.number = Some(number);
        if kind == Kind::GitHub && case == "keep_images" {
            // The proof branch the case writes, outside `live/**`: the run deletes it too.
            // GitLab keeps the images as uploads of the project, with no branch.
            made.branches
                .push(format!("purlis/browser-proof/pr-{number}"));
        }
        Some(number)
    } else {
        None
    };
    Ok(PerRun {
        repo: plan.repo.to_string(),
        base: landing,
        head_branch,
        head,
        number,
        queue: plan.through_queue,
    })
}

/// `kind`'s backend on the real forge, over the native transport, with the live scene, and for
/// a case that mutates, the case's own per-run scene.
pub fn over(kind: Kind, case: &str) -> Over {
    let target = target(kind);
    let host = target.forge.host.clone();
    let http = Arc::new(
        Http::new(kind, ApiRoot::of(kind, &host), target.tokens.clone())
            .unwrap_or_else(|e| panic!("the native transport to {host}: {e:?}")),
    );
    let mut scene = scene(kind, &target, &http);
    let mut finally = None;
    if let Some(plan) = plan(kind, case) {
        // Held before anything is made, so a step that fails, and the panic it ends in, still
        // clean up what the steps before it made.
        let mut guard = Finally {
            http: http.clone(),
            forge: target.forge.clone(),
            owner: target.owner.clone(),
            repo: plan.repo.to_string(),
            made: Made::default(),
            through_queue: plan.through_queue,
            item: None,
        };
        let (forge, made) = (&target.forge, &mut guard.made);
        let run = make_per_run(
            kind,
            &target.owner,
            run_id(),
            case,
            plan,
            &|path| get(&http, forge, path),
            &|call| write(&http, forge, call),
            made,
        )
        .unwrap_or_else(|e| panic!("the per-run scene of {case}: {e}"));
        scene = scene.per_run(&run);
        finally = Some(Box::new(guard) as Box<dyn std::any::Any>);
    } else if makes_item(kind, case) {
        // Held before anything is made, as above.
        let mut guard = Finally {
            http: http.clone(),
            forge: target.forge.clone(),
            owner: target.owner.clone(),
            repo: "api".into(),
            made: Made::default(),
            through_queue: false,
            item: Some(MadeItem::default()),
        };
        let forge = &target.forge;
        let made = guard.item.as_mut().expect("held above");
        let item = make_item(
            kind,
            &target.owner,
            run_id(),
            case,
            &|call| write(&http, forge, call),
            made,
        )
        .unwrap_or_else(|e| panic!("the per-run issue of {case}: {e}"));
        scene = scene.per_run_item(item);
        finally = Some(Box::new(guard) as Box<dyn std::any::Any>);
    }
    let account = Account {
        kind,
        host: host.clone(),
        login: "charter-forge-live".into(),
    };
    let resolver = Resolver::new(kind, &host)
        // A live case that reached for the CLI would not be testing the native client.
        .cli_over(Arc::new(NoCli))
        .signed_in(
            &HostScope::for_a_test(),
            account.clone(),
            SignIn {
                tokens: target.tokens.clone(),
                imported_from_cli: false,
            },
        );
    let backend = target.forge.backend_for(Arc::new(resolver));
    let forge = target.forge.clone();
    let api = repo_path(kind, &target.owner, "api");
    Over {
        backend,
        caller: Caller::window().as_account(account),
        host,
        scene,
        check: Box::new(|| {}),
        peek: Box::new({
            let (http, forge) = (http.clone(), target.forge.clone());
            move |path| get(&http, &forge, path)
        }),
        _finally: finally,
        // The issues `create` opens are closed again, so the fixture does not grow a backlog.
        sweep: Box::new(move |made| {
            let close = |number: u64| -> Result<(), String> {
                let call = match kind {
                    Kind::GitHub => Call::write(
                        Method::Patch,
                        format!("{api}/issues/{number}"),
                        vec![Field::text("state", "closed")],
                    ),
                    Kind::GitLab => Call::write(
                        Method::Put,
                        format!("{api}/issues/{number}"),
                        vec![Field::text("state_event", "close")],
                    ),
                };
                let reply = http
                    .send(&forge, &call)
                    .map_err(|e| format!("closing issue {number}: {}", e.said()))?;
                if reply.ok() {
                    Ok(())
                } else {
                    Err(format!(
                        "closing issue {number}: {}",
                        reply.said(forge.kind)
                    ))
                }
            };
            sweep(
                kind,
                &api,
                made,
                &|path| get(&http, &forge, path),
                &close,
                &std::thread::sleep,
            )
        }),
    }
}
