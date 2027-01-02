// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The Inbox's alerts' one question: what is wrong in every project this process holds (#1695:
//! the Alerts drawer's rows are Notices in the Inbox now).
//!
//! **Cross-project by construction.** An alert is about a plane — its pin, its front door,
//! its workspaces' layout, its root — and not about the workspace or the chat on screen, so
//! the reading is the window's and asks about every plane at once. The command takes no plane
//! for exactly that reason: a reading that could be asked about one project could be wired to
//! the one in front and quietly stop being about the rest.
//!
//! The deciding is `purlis_core::alerts`, the port of charter's `_alerts`, which also draws
//! the terminal status line's rows — so the Inbox and `purlis statusline` cannot disagree
//! about whether a plane has anything to say.

use std::path::Path;

use purlis_core::alerts;

use crate::planes::PlaneId;

/// One alert, as the Inbox draws it.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub(crate) struct AlertRow {
    /// `warn` or `bad` — charter's two accents above plain text. `bad` is the one that loses
    /// work if it is left: a nested plane, a memory commit that reached no remote.
    severity: String,
    /// What it is about, in charter's word for it: `charter`, `front door`, `reinit`,
    /// `nested plane`, `plane root`.
    subject: String,
    /// What is wrong.
    detail: String,
    /// **The workspaces it is about, by name**, where it is about some (#3650): the `reinit`
    /// alert's, every workspace behind the current layout, so the title bar hangs it from each
    /// one's chip. Empty for an alert about the project as a whole.
    workspaces: Vec<String>,
    /// **What fixes it, in the window** (NO-6, #1238): the Inbox draws it as the Notice's button,
    /// in place of the command the terminal status line names.
    way: AlertWay,
    /// **When what it says was found**, in seconds since the epoch, where purlis keeps that
    /// (#5702): a chat's arrived files, from the look that last told them. The Inbox says the
    /// Notice's age from it, and without it from when the window first drew the Notice.
    #[specta(optional)]
    since: Option<f64>,
}

/// **An alert's way out**, decided by the core's kind of alert ([`way_out`]) and never by its
/// words: the Inbox turns each into one button.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub(crate) enum AlertWay {
    /// A Settings group of the project the alert is about, by its address (SE-22) — and the
    /// setting in it that mends the alert, by the id the Settings builders give it
    /// (`settings/project.ts`), so the link lands on that control (#1289). `null` when the
    /// group as a whole is the way out.
    Settings {
        group: String,
        setting: Option<String>,
    },
    /// A fix of the doctor's registry, by the id `charter doctor --fix` takes (FX-1).
    Fix { id: crate::doctor::DoctorFix },
    /// Another project to open: the one whose `workspaces/` this one is nested in.
    OpenProject { path: String },
    /// The project's Saving view, where a save is resolved.
    Saving,
    /// **An open resolve** (#10581): the Saving view, where it is finished or aborted.
    /// `files` still conflict in it, and the row's `since` is when it was opened.
    OpenResolve { files: u32 },
    /// **A save's red request** (`save-request-red`; the operator's rulings P1 and P2,
    /// 2026-10-13): the Inbox offers what the Saving view offers for it, Fix and Merge as it
    /// stands, so it is seen and answered without opening that view. `workspace` and `repo`
    /// name a workspace repo's request, and are both null for the project's own.
    SaveRequest {
        workspace: Option<String>,
        repo: Option<String>,
        /// Whose it is, as a sentence names it: `this project`, or the repo's name.
        name: String,
        /// `pull request` or `merge request`.
        request: String,
        /// The request's page.
        pr: String,
        /// The branch it goes into, where purlis can tell.
        target: Option<String>,
        /// Whether purlis saves it by itself. A repo's fix reaches its request by the repo's
        /// next save, so where this is off the Notice says a save is needed.
        autosave: bool,
        merge: Box<crate::saving::SaveMerge>,
    },
    /// **Messages a chat left queued that no running dispatch could keep** (#3958): Put away
    /// takes the Notice back ([`put_away_left_messages`]), by `report`, the name purlis keeps
    /// it under.
    LeftMessages { report: String },
    /// **What can run later and appeared in a sandboxed chat's folders** (ADR 0067 §5, amended
    /// 2026-11-05): Put away takes the Notice back ([`put_away_arrived_files`]) by the `chat`'s
    /// id, and the files stay where they are.
    ArrivedFiles { chat: String },
    /// **A file the save holds back** (ADR 0141, #10580), by its `path`: the Saving view, where it
    /// is settled. One for a file, whatever it holds, under `title`.
    HeldFile { path: String, title: String },
    /// **A value the person marked *Not a secret* here** (#10580), under `title`: *Remove the
    /// entry* takes it back, by `id`, and Dismiss puts the Notice away.
    NotASecret {
        id: String,
        title: String,
        path: String,
        saved: bool,
    },
}

/// The way out of one of the core's alerts.
fn way_out(alert: &alerts::Alert) -> AlertWay {
    use purlis_core::doctor::fix::FixId;
    match alert {
        // The version lock and the default persona's picker are both in Project › General —
        // where the doctor's `version lock` and `front door` rows link too — and the link lands
        // on the control itself (#1289).
        alerts::Alert::PinBesideDev { .. } | alerts::Alert::PinDrift { .. } => {
            general_at(&["charter", "version"])
        }
        alerts::Alert::FrontDoor { .. } => general_at(&["persona", "default"]),
        alerts::Alert::Reinit { .. } => AlertWay::Fix {
            id: FixId::WorkspaceReinit.into(),
        },
        alerts::Alert::NestedPlane { outer, .. } => AlertWay::OpenProject {
            path: outer.display().to_string(),
        },
        alerts::Alert::PlaneRoot { .. } => AlertWay::Saving,
    }
}

/// **The workspaces an alert is about** (#3650): the stale ones of `reinit`, none for the rest.
fn about(alert: &alerts::Alert) -> Vec<String> {
    match alert {
        alerts::Alert::Reinit { stale } => stale.clone(),
        _ => Vec::new(),
    }
}

/// Project › General, at the setting whose key in `charter.toml` is `key`: the id the Settings
/// builders give a Shared setting, its group's address then its dotted key (`driver.ts`,
/// `fileSetting`).
fn general_at(key: &[&str]) -> AlertWay {
    let group = purlis_core::doctor::SettingsGroup::General.id();
    AlertWay::Settings {
        group: group.to_owned(),
        setting: Some(format!("{group}.{}", key.join("."))),
    }
}

/// One open project's alerts.
#[derive(Debug, Clone, serde::Serialize, specta::Type)]
pub(crate) struct PlaneAlerts {
    plane: PlaneId,
    alerts: Vec<AlertRow>,
    /// Why charter stopped looking before the last alert, or null when it looked at every one.
    /// **The alerts above stand, and their number is not this project's number of alerts** —
    /// a count drawn from a reading that stopped would be smaller than the truth with nothing
    /// on it saying so.
    stopped: Option<String>,
}

/// One project's reading. The app flags no workspace's layout of its own, so every stale
/// workspace counts; and it stands in the plane it opened, so a plane nested inside another's
/// `workspaces/` is said to be.
pub(crate) fn of(plane: PlaneId, root: &Path) -> PlaneAlerts {
    let (alerts, stopped) = rows(root);
    PlaneAlerts {
        plane,
        alerts,
        stopped,
    }
}

/// The core's alert as the Inbox shows it beside the title bar's save indicator
/// (charter-app#332): a plane root's uncommitted and unpushed findings are what the indicator
/// already says, so the Inbox keeps only what it does not — a detached HEAD, a branch that is
/// not the default — and drops the row when nothing is left. The terminal status line, which has
/// no indicator, still gets the whole row from the core.
fn beside_the_indicator(alert: &alerts::Alert) -> Option<alerts::Alert> {
    match alert {
        alerts::Alert::PlaneRoot {
            name,
            detached,
            off,
            ..
        } => (*detached || off.is_some()).then(|| alerts::Alert::PlaneRoot {
            name: name.clone(),
            dirty: false,
            detached: *detached,
            off: off.clone(),
            memory: None,
        }),
        other => Some(other.clone()),
    }
}

/// How long a save may stay blocked before the Inbox says so (ADR 0051). A secret the scan
/// caught is said at once: that save never goes through without somebody.
const BLOCKED_FOR: f64 = 600.0;

/// What the Inbox calls an open resolve.
pub(crate) const OPEN_RESOLVE: &str = "open resolve";

/// **The Inbox's alert for a resolve opened at `at`**, in seconds since the epoch: at once, since
/// no save reaches the team while it is open. The window says since when once that is a day.
fn resolve_open(files: usize, at: u64) -> AlertRow {
    #[allow(clippy::cast_precision_loss)]
    let since = at as f64;
    AlertRow {
        severity: "bad".to_owned(),
        subject: OPEN_RESOLVE.to_owned(),
        detail: "a resolve is open, and every save waits with it".to_owned(),
        workspaces: Vec::new(),
        since: Some(since),
        way: AlertWay::OpenResolve {
            files: u32::try_from(files).unwrap_or(u32::MAX),
        },
    }
}

/// What the Inbox calls a held file, and what it calls a value marked *Not a secret*.
pub(crate) const HELD_FILE: &str = "held file";
pub(crate) const NOT_A_SECRET: &str = "not a secret";

/// The file's own name, for a title.
fn file_name(path: &str) -> String {
    purlis_core::planegit::short_name(path)
}

/// "deploy.env, line 3, holds an AWS access key", or "may hold a credential" for a guess.
pub(crate) fn holds(path: &str, one: &purlis_core::planegit::Finding) -> String {
    use purlis_core::secretshape::Certainty;
    let line = one
        .line
        .map(|line| format!(", line {line},"))
        .unwrap_or_default();
    match one.certainty {
        Certainty::Definite => {
            let article = if one
                .kind
                .starts_with(['a', 'e', 'i', 'o', 'u', 'A', 'E', 'I', 'O', 'U'])
            {
                "an"
            } else {
                "a"
            };
            format!("{path}{line} holds {article} {}", one.kind)
        }
        Certainty::Guess => format!("{path}{line} may hold a credential"),
    }
}

/// What the Inbox says of a held file every push waits on: an incoming commit changes it too, or,
/// `beside`, a file that waits with it.
fn stops_said(one: &purlis_core::planegit::HeldFile, beside: bool) -> String {
    let path = &one.path;
    let it = if beside {
        "a file that waits with it"
    } else {
        "it too"
    };
    match one.found.as_slice() {
        [found] => format!(
            "{}, and an incoming commit changes {it}. Saves stay on this machine until you \
             settle it.",
            holds(path, found)
        ),
        _ => format!(
            "{path} is held back, and an incoming commit changes {it}. Saves stay on this \
             machine until you settle it."
        ),
    }
}

/// What the Inbox says of one held file. `waits` while Continue of an open resolve waits on it,
/// `stuck` while no save reaches the team, so it does not say that the rest is saved.
fn held_said(one: &purlis_core::planegit::HeldFile, waits: bool, stuck: bool) -> String {
    use purlis_core::planegit::HeldFor;
    use purlis_core::secretshape::Certainty;
    let path = &one.path;
    let rest = if stuck {
        "."
    } else {
        ". The rest of the project saves without it."
    };
    match (one.reason, one.found.as_slice()) {
        (HeldFor::Allowlist, _) => {
            format!(
                "{path} changed. A save takes a change to it only from your press of Not a secret \
                 or Remove the entry."
            )
        }
        (HeldFor::Link, _) => {
            format!("{path} is a link, so a save cannot check the text it points at.")
        }
        (HeldFor::Large(size), _) => format!(
            "{path} is a new file of {}. Ignore it or include it in Saving.",
            purlis_core::browserfiles::bytes_said(size)
        ),
        (HeldFor::Outside, _) => {
            format!("{path} leads outside the project, so a save cannot check it.")
        }
        (HeldFor::Value, [found]) if waits => {
            format!("{}, and Continue waits on it.", holds(path, found))
        }
        (HeldFor::Value, [found])
            if found.line.is_none() && found.certainty == Certainty::Guess =>
        {
            format!("{path} may hold a credential that purlis cannot point to{rest}")
        }
        (HeldFor::Value, [found]) => format!("{}{rest}", holds(path, found)),
        (HeldFor::Value, [_, _, ..]) => format!(
            "{path} holds {} values that look like credentials{rest}",
            one.found.len()
        ),
        (HeldFor::Unreadable, _) => format!(
            "{path} held a value that looks like a credential, and purlis can no longer read the \
             file as text to check it."
        ),
        (HeldFor::Value, []) => {
            format!("purlis could not read {path}, so the save leaves it out.")
        }
    }
}

/// **One Notice for each file the save holds back** (ADR 0141, #10580), the ones every push waits
/// on first, then keys: red for both, a decision for anything else, there from the first look and
/// never told twice.
fn held_files(root: &Path) -> Vec<AlertRow> {
    use purlis_core::planegit;
    use purlis_core::secretshape::Certainty;
    let standing = planegit::kept_standing(root);
    if standing.held.is_empty() {
        return Vec::new();
    }
    let since = planegit::held_since(root);
    let continue_waits_on = planegit::resolve::resolving(root)
        .map(|open| open.waits_on)
        .unwrap_or_default();
    let stuck = standing.blocked.is_some();
    let is_key = |one: &planegit::HeldFile| {
        one.found
            .iter()
            .any(|found| found.certainty == Certainty::Definite)
    };
    let stops = |one: &planegit::HeldFile| standing.waits_on.contains(&one.path);
    let (stopping, rest): (Vec<_>, Vec<_>) = standing.held.iter().partition(|one| stops(one));
    let (keys, others): (Vec<_>, Vec<_>) = rest.into_iter().partition(|one| is_key(one));
    stopping
        .into_iter()
        .chain(keys)
        .chain(others)
        .map(|one| AlertRow {
            severity: if stops(one) || is_key(one) {
                "bad"
            } else {
                "warn"
            }
            .to_owned(),
            subject: HELD_FILE.to_owned(),
            detail: if stops(one) {
                stops_said(one, standing.waits_beside)
            } else {
                held_said(one, continue_waits_on.contains(&one.path), stuck)
            },
            workspaces: Vec::new(),
            since: since.get(&one.path).copied(),
            way: AlertWay::HeldFile {
                path: one.path.clone(),
                title: if stops(one) {
                    "Saves not reaching the team".to_owned()
                } else {
                    format!("{} held back", file_name(&one.path))
                },
            },
        })
        .collect()
}

/// Who can read a value marked *Not a secret*, and what taking the entry out does not do.
/// `here_alone` where what is committed here is not known to have reached the remote.
fn marked_said(path: &str, here_alone: bool) -> String {
    let who = if here_alone {
        format!(
            "The value in {path} is committed here, and everyone with access to the project can \
             read it once it is pushed."
        )
    } else {
        format!("Everyone with access to the project can read the value in {path} now.")
    };
    format!("{who} If it was real, revoke it: removing the entry does not take the value back.")
}

/// What is said of a value marked *Not a secret* while no commit holds it in that file: nothing
/// of it is shared, so nothing is to be revoked.
fn marked_unsaved_said(path: &str) -> String {
    format!(
        "The entry for {path} is saved, and the file is not: it stays unsaved here until a save \
         takes it."
    )
}

/// What is said of a value marked *Not a secret* that no commit was seen to hold and that the
/// file no longer holds.
fn marked_gone_said(path: &str) -> String {
    format!("The entry for {path} is saved. The file no longer holds the value it is for.")
}

/// **One Notice for each value marked *Not a secret* here** whose entry stands, until it is
/// dismissed: what the press did, and the way back.
fn marked_not_a_secret(root: &Path) -> Vec<AlertRow> {
    let marked = purlis_core::planegit::heldacts::marked_here(root);
    if marked.is_empty() {
        return Vec::new();
    }
    let standing = purlis_core::planegit::kept_standing(root);
    let here_alone =
        !standing.pushes || standing.blocked.is_some() || standing.push_failed.is_some();
    marked
        .into_iter()
        .rev()
        .map(|one| AlertRow {
            severity: "warn".to_owned(),
            subject: NOT_A_SECRET.to_owned(),
            detail: if one.saved {
                marked_said(&one.path, here_alone)
            } else if one.gone {
                marked_gone_said(&one.path)
            } else {
                marked_unsaved_said(&one.path)
            },
            workspaces: Vec::new(),
            #[allow(clippy::cast_precision_loss)]
            since: Some(one.at as f64),
            way: AlertWay::NotASecret {
                title: if one.saved {
                    format!("{} saved as not a secret", file_name(&one.path))
                } else {
                    format!("{} marked as not a secret", file_name(&one.path))
                },
                id: one.id,
                path: one.path,
                saved: one.saved,
            },
        })
        .collect()
}

/// **Dismiss on the Notice of a value marked *Not a secret***: purlis no longer offers the way
/// back for it here. The entry stays.
#[tauri::command]
#[specta::specta]
pub async fn dismiss_not_a_secret(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    id: String,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "dismiss_not_a_secret",
        "putting the notice away",
        move || {
            purlis_core::planegit::heldacts::forget(&root, &id);
            Ok(())
        },
    )
    .await
}

/// The Inbox's alert for a plane whose save is blocked, once it has been for [`BLOCKED_FOR`]. A
/// file the save holds back has a row of its own ([`held_files`]). The app's alone, not the
/// core's: the terminal status line reads the core's alerts, and the Saving view is where this
/// one is resolved.
fn save_blocked(root: &Path, now: f64) -> Option<AlertRow> {
    use purlis_core::planegit;
    // At once from the last standing while a newer one is read (H6c): the alerts never wait on
    // a busy plane's recomputation.
    let standing = planegit::kept_standing(root);
    let row = |detail: String| AlertRow {
        severity: "bad".to_owned(),
        subject: "save".to_owned(),
        detail,
        workspaces: Vec::new(),
        since: None,
        way: AlertWay::Saving,
    };
    let why = standing.blocked.as_deref()?;
    // A held file every push waits on says so in its own row.
    if !standing.waits_on.is_empty() {
        return None;
    }
    // An open resolve is said at once: until it is done, nothing saved here reaches the team.
    if standing.stopped_by == Some(planegit::RESOLVING) {
        return planegit::resolve::resolving(root)
            .map(|open| resolve_open(standing.conflicts.len(), open.at));
    }
    // Otherwise from when the cause began, read from the cause itself: the push record for a
    // conflict or a stranded push, the journal line that recorded a branch mismatch. No cause
    // with a time, no alert — never a clock that restarts on every look.
    let since = if !standing.conflicts.is_empty() || planegit::unlanded(root).is_some() {
        planegit::push_record(root).and_then(|r| r["at"].as_f64())
    } else {
        planegit::journal(root)
            .last()
            .filter(|line| line["outcome"] == "blocked")
            .and_then(|line| line["at"].as_f64())
    };
    if since.is_none_or(|since| now - since < BLOCKED_FOR) {
        return None;
    }
    Some(row(format!("the plane's save is blocked: {why}")))
}

/// What a red request's alert is about: its subject in the Inbox, and the kind the docs name
/// it by.
pub(crate) const SAVE_REQUEST_RED: &str = "save-request-red";

/// The word a red request's standing says.
const RED: &str = "red";

/// **The Inbox's alert for a save's request that is red** (the operator's ruling P1): there
/// from the look that found a failed check until the request merges or its checks pass,
/// because it is what the standing says and nothing kept beside it. A request that waits, is
/// queued, cannot merge or has merged is none: only red is trouble the person is told of here.
fn request_red(
    whose: (Option<&str>, Option<&str>),
    request: &str,
    pr: Option<&str>,
    target: Option<&str>,
    autosave: bool,
    merge: Option<&crate::saving::SaveMerge>,
) -> Option<AlertRow> {
    let (merge, pr) = (merge.filter(|merge| merge.state == RED)?, pr?);
    let (workspace, repo) = whose;
    let name = repo.unwrap_or("this project").to_owned();
    let numbered = match &merge.number {
        Some(number) => format!("{request} {number}"),
        None => request.to_owned(),
    };
    Some(AlertRow {
        severity: "bad".to_owned(),
        subject: SAVE_REQUEST_RED.to_owned(),
        detail: format!(
            "the {numbered} of {name} is red, so purlis did not merge it: {}",
            merge.why
        ),
        since: None,
        workspaces: Vec::new(),
        way: AlertWay::SaveRequest {
            workspace: workspace.map(str::to_owned),
            repo: repo.map(str::to_owned),
            name,
            request: request.to_owned(),
            pr: pr.to_owned(),
            target: target.map(str::to_owned),
            autosave,
            merge: Box::new(merge.clone()),
        },
    })
}

/// Whether a request that stands so with merging is red.
fn is_red(merge: Option<&purlis_core::planegit::Merging>) -> bool {
    merge.is_some_and(|merge| merge.state.word() == RED)
}

/// Every red request of the project at `root`: its own, then each workspace repo's. Read from
/// the shared standings, never the network; a project no table of which says `pr-merge` asks
/// about no repo at all.
fn requests_red(root: &Path) -> Vec<AlertRow> {
    use purlis_core::planesave::{Mode, Settings};
    use purlis_core::{planegit, reposave};
    let settings = Settings::read(root);
    let mut rows = Vec::new();
    // Asked of the kept standing first: the rest of what the Saving view shows, and the git it
    // takes, is read only for a request that is red (#11020).
    if settings.plane.mode.value == Some(Mode::PrMerge)
        && is_red(planegit::kept_standing(root).merge.as_ref())
    {
        let saving = crate::saving::saving_kept(root);
        rows.extend(request_red(
            (None, None),
            &saving.request,
            saving.pr.as_deref(),
            Some(&saving.branch),
            purlis_core::autosave::on(&settings.plane),
            saving.merge.as_ref(),
        ));
    }
    let merging = settings
        .repo_tables()
        .into_iter()
        .any(|name| settings.repo(&name).mode.value == Mode::PrMerge);
    if !merging {
        return rows;
    }
    let Ok(workspaces) = purlis_core::workspaces::Plane::open(root).workspaces() else {
        return rows;
    };
    for workspace in workspaces {
        let Ok(found) = purlis_core::repos::clones(root, &workspace) else {
            continue;
        };
        for repo in found.repos {
            let table = settings.repo(&repo.name);
            if table.mode.value != Mode::PrMerge {
                continue;
            }
            let standing = reposave::kept_standing(root, &workspace, &repo);
            let Some(merge) = standing.merge.filter(|merge| is_red(Some(merge))) else {
                continue;
            };
            let request = purlis_core::forge::request_words_of(root, &repo.path).request_noun();
            let target = table
                .branch
                .value
                .or_else(|| reposave::default_branch(root, &repo.name, &repo.path));
            let merge = crate::saving::SaveMerge::of(merge, standing.pr.as_deref(), request);
            rows.extend(request_red(
                (Some(&workspace), Some(&repo.name)),
                request,
                standing.pr.as_deref(),
                target.as_deref(),
                standing.autosave,
                Some(&merge),
            ));
        }
    }
    rows
}

/// What a sender's undelivered messages are called in the Inbox.
pub(crate) const LEFT_MESSAGES: &str = "undelivered messages";

/// **The Inbox's alert for what a chat that did not come back left queued** (#3958): one a
/// sender, naming it, how many, and each message's line, for the messages the app found no
/// running dispatch record to keep on
/// ([`purlis_core::dispatchqueue::undelivered::notices`]). It is the needs-you item #3958 asks
/// for: the Inbox is where everything waiting on the person is listed.
fn left_messages(root: &Path) -> Vec<AlertRow> {
    let socket = purlis_core::hookchannel::socket_for(Some(root)).socket;
    purlis_core::dispatchqueue::undelivered::notices(&socket)
        .into_iter()
        .map(|(report, notice)| AlertRow {
            severity: "warn".to_owned(),
            subject: LEFT_MESSAGES.to_owned(),
            detail: notice.notice(),
            workspaces: Vec::new(),
            since: None,
            way: AlertWay::LeftMessages { report },
        })
        .collect()
}

/// **Put away on the Notice of a chat's undelivered messages** (#3958): the person has read it,
/// and purlis keeps it no longer.
#[tauri::command]
#[specta::specta]
pub async fn put_away_left_messages(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    report: String,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "put_away_left_messages",
        "putting away undelivered messages",
        move || {
            let socket = purlis_core::hookchannel::socket_for(Some(&root)).socket;
            purlis_core::dispatchqueue::undelivered::put_away(&socket, &report)
                .map_err(|why| why.to_string())
        },
    )
    .await
}

/// What the Inbox calls [`arrived_files`].
pub(crate) const ARRIVED_FILES: &str = "files that can run later";

/// **One Notice a chat, for what can run later and has appeared in its folders**
/// ([`purlis_core::sandbox::arrived`]). Read from its record, so it is there after a restart.
fn arrived_files(root: &Path) -> Vec<AlertRow> {
    purlis_core::sandbox::arrived::told(root)
        .into_iter()
        .map(|told| AlertRow {
            severity: "warn".to_owned(),
            subject: ARRIVED_FILES.to_owned(),
            detail: told.words(root),
            workspaces: Vec::new(),
            #[allow(clippy::cast_precision_loss)]
            since: told.at.map(|at| at as f64),
            way: AlertWay::ArrivedFiles { chat: told.chat },
        })
        .collect()
}

/// **Put away on the Notice of what appeared in a chat's folders**: the person has read it. The
/// files are not touched.
#[tauri::command]
#[specta::specta]
pub async fn put_away_arrived_files(
    planes: tauri::State<'_, crate::planes::Planes>,
    plane: PlaneId,
    chat: String,
) -> Result<(), String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer(
        "put_away_arrived_files",
        "putting away what appeared in a chat's folders",
        move || {
            purlis_core::sandbox::arrived::put_away(&root, &chat).map_err(|why| why.to_string())
        },
    )
    .await
}

/// What the Inbox calls [`not_fetched`].
pub(crate) const NOT_FETCHED: &str = "work still on a runner";

/// **One Notice for each repository whose commits did not come back from a pool for their size**
/// (#9793): there until they do. Its way out is where the project's chats run.
fn not_fetched(root: &Path) -> Vec<AlertRow> {
    crate::runnercode::too_large_to_fetch(root)
        .into_iter()
        .map(|detail| AlertRow {
            severity: "warn".to_owned(),
            subject: NOT_FETCHED.to_owned(),
            detail,
            workspaces: Vec::new(),
            since: None,
            way: AlertWay::Settings {
                group: "project.runs".to_owned(),
                setting: None,
            },
        })
        .collect()
}

/// Seconds since the epoch, as the journal writes them.
fn now() -> f64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs_f64())
        .unwrap_or(0.0)
}

/// The rows, and why the reading stopped where it did.
fn rows(root: &Path) -> (Vec<AlertRow>, Option<String>) {
    let reading = alerts::read(&alerts::Asking {
        root,
        active: None,
        standing: root,
        // The app holds the plane's shared standing (FD-11): the root's dirt is read from it.
        shared: true,
    });
    (
        reading
            .alerts
            .iter()
            .filter_map(beside_the_indicator)
            .map(|alert| {
                let shown = alert.shown();
                AlertRow {
                    severity: match shown.severity {
                        alerts::Severity::Warn => "warn",
                        alerts::Severity::Bad => "bad",
                    }
                    .to_owned(),
                    subject: shown.subject,
                    detail: shown.detail,
                    workspaces: about(&alert),
                    since: None,
                    way: way_out(&alert),
                }
            })
            .chain(save_blocked(root, now()))
            .chain(held_files(root))
            .chain(marked_not_a_secret(root))
            .chain(requests_red(root))
            .chain(left_messages(root))
            .chain(arrived_files(root))
            .chain(not_fetched(root))
            .collect(),
        reading.stopped,
    )
}

#[cfg(test)]
mod tests;
