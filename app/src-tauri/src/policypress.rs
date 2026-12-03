// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The project's `[policy]` in the window** (rulings Q308, Q308a, Q308b; ADR 0125): what waits
//! for the person's press, what the file says that purlis could not read, and the press itself.
//!
//! A tightening of `[policy]` applies at once; **a loosening holds only once the person presses
//! Accept** here ([`accept_project_policy`], the window's alone), which the app seals on this
//! machine ([`purlis_core::enforcement::press`]). A chat can never accept it.

use purlis_core::enforcement;
use tauri::Manager;

use crate::planes::{PlaneId, Planes};

/// One family the project now runs looser than you accepted, or one dispatch deny it lifted.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyWaiting {
    /// The family's key, as `[policy]` spells it.
    pub family: String,
    /// What you accepted: `off`, `log` or `enforce`; the sandbox's level `off`, `floor` or `full`.
    pub accepted: String,
    /// What the project's file says now.
    pub committed: String,
}

/// One rule the press changes, by its `@id`.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PressRule {
    /// Its `@id`.
    pub id: String,
    /// `loosens`, `tightens` or `changes`.
    pub kind: String,
    /// What happened to it: `added`, `removed`, `edited`, `now permits`, `now forbids`, `now
    /// asks` or `no longer asks`.
    pub what: String,
}

/// One mode the press changes: a family's, or a rule's (`rules.<@id>`).
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PressMode {
    /// The family's key, or `rules.<@id>`.
    pub key: String,
    /// The mode in force before: `off`, `log` or `enforce`.
    pub before: String,
    /// The mode after.
    pub after: String,
    /// `loosens` or `tightens`.
    pub kind: String,
}

/// One `[policy.limits]` number the press changes, said as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PressLimit {
    /// The key, `<family>.<kebab>`.
    pub key: String,
    /// The number before, or `no cap`.
    pub before: String,
    /// The number after, or `no cap`.
    pub after: String,
    /// `loosens` or `tightens`.
    pub kind: String,
}

/// One tightening of your own file that the press lets go.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PressLocal {
    /// What it sets: `template`, a family's key, or `rules.<@id>`.
    pub key: String,
    /// What your sealed tightening holds.
    pub was: String,
    /// What runs once you accept.
    pub now: String,
}

/// The commit a press accepts.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PressCommit {
    /// Its full sha.
    pub sha: String,
    /// Its subject line.
    pub subject: String,
    /// The author the commit names itself, as written. Purlis cannot check who wrote it.
    pub author: String,
}

/// **The loosening press** (M75-15): what Accept would accept, against the policy in force.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyPress {
    /// Why it is raised: `loosening`, `past-the-cap`, `local-removal`, `shipped-default` or `lost-store`.
    pub reason: String,
    /// Each rule that differs.
    pub rules: Vec<PressRule>,
    /// Each mode that differs.
    pub modes: Vec<PressMode>,
    /// Each limit that differs.
    pub limits: Vec<PressLimit>,
    /// Each tightening of your own file the press lets go: listed in every press.
    pub local: Vec<PressLocal>,
    /// Each other part that differs and no typed row covers, said by name: they wait like any
    /// change.
    pub other: Vec<String>,
    /// The commit, none for the removal of a tightening from your own file.
    pub commit: Option<PressCommit>,
    /// After a lost store, what was lost, in one sentence.
    pub lost: Option<String>,
}

fn number_said(number: Option<i64>) -> String {
    number.map_or_else(|| "no cap".to_owned(), |n| n.to_string())
}

fn press_of(root: &std::path::Path) -> Option<(PolicyPress, String)> {
    use purlis_core::policy::press::{self, Reason};
    let held = press::of(root)?;
    let shown = PolicyPress {
        reason: match held.reason {
            Reason::Loosening => "loosening",
            Reason::PastTheCap => "past-the-cap",
            Reason::LocalRemoval => "local-removal",
            Reason::ShippedDefault => "shipped-default",
            Reason::LostStore => "lost-store",
        }
        .to_owned(),
        rules: held
            .diff
            .rules
            .iter()
            .map(|one| PressRule {
                id: one.id.clone(),
                kind: one.kind.word().to_owned(),
                what: one.what.to_owned(),
            })
            .collect(),
        modes: held
            .diff
            .modes
            .iter()
            .map(|one| PressMode {
                key: one.key.clone(),
                before: one.before.to_owned(),
                after: one.after.to_owned(),
                kind: one.kind.word().to_owned(),
            })
            .collect(),
        limits: held
            .diff
            .limits
            .iter()
            .map(|one| PressLimit {
                key: one.key.clone(),
                before: number_said(one.before),
                after: number_said(one.after),
                kind: one.kind.word().to_owned(),
            })
            .collect(),
        local: held
            .diff
            .local
            .iter()
            .map(|one| PressLocal {
                key: one.key.clone(),
                was: one.was.clone(),
                now: one.now.clone(),
            })
            .collect(),
        other: held.diff.other.iter().map(|one| one.part.clone()).collect(),
        commit: held.commit.map(|one| PressCommit {
            sha: one.sha,
            subject: one.subject,
            author: one.author,
        }),
        lost: held.lost.map(|lost| lost.said()),
    };
    Some((shown, held.digest))
}

/// The shipped rules this purlis dropped that the project's own rule of the same `@id` now stands
/// alone for.
fn orphaned_of(root: &std::path::Path) -> Vec<String> {
    purlis_core::policy::press::orphaned(root)
}

/// One pair said never to: the asking persona, and the persona it never dispatches to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NeverPair {
    /// The persona that asks.
    pub asking: String,
    /// The persona it never dispatches to.
    pub target: String,
}

/// **The never-dispatch list's pairs the window offers to keep after a new seal key** (#7714,
/// H1 of #7734's round 3): what Keep these nevers ([`keep_project_nevers`]) seals, exactly.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct NeversToKeep {
    /// The pairs the list's file holds now, in its order: none where it holds none, or is gone.
    pub pairs: Vec<NeverPair>,
    /// Their digest: what the press names, so a list that changed since it was shown keeps
    /// nothing.
    pub digest: String,
}

/// What the window says about the project's `[policy]` on this machine.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyState {
    /// Each family that waits for your press to loosen.
    pub waiting: Vec<PolicyWaiting>,
    /// Each value of `[policy]` purlis could not read, in one sentence, enforced meanwhile.
    pub refused: Vec<String>,
    /// The families that mean nothing without a sandbox (`network`, `ports`, `processes`),
    /// where the project's level is no sandbox: said beside the press that would make it so.
    pub not_in_force: Vec<String>,
    /// Whether this machine keeps an acceptance whose seal does not hold, which counts as none.
    pub unsealed: bool,
    /// Whether the seal's key on this machine is another program's, most likely an earlier
    /// build's before an update (#7714): nothing holds, and the window offers Make a new key and
    /// accept ([`accept_project_policy_with_new_key`]) in place of Accept.
    pub key_foreign: bool,
    /// Whether the acceptance does not hold because purlis made a new seal key on this machine
    /// since it was sealed (#7714), never because something edited it: the window says so.
    pub new_key: bool,
    /// Whether purlis vouches that this project's never-dispatch list was anchored by a seal key
    /// it has replaced since (#7714): it reads as unread until the person keeps the pairs shown
    /// ([`keep_project_nevers`]). Accept never seals them.
    pub nevers_new_key: bool,
    /// The pairs Keep these nevers keeps, where `nevers_new_key` and the list's file reads.
    pub nevers_to_keep: Option<NeversToKeep>,
    /// Whether that list holds a name purlis cannot show faithfully (#7734's round 4): no pair
    /// is offered to keep or to seal, and the window says so.
    pub nevers_unshowable: bool,
    /// Whether this project's never-dispatch list reads as unread because a list of a replaced
    /// seal key that purlis cannot vouch for names it, and no keychain item can be named to
    /// delete (#7852): the window offers Seal these nevers ([`seal_unvouched_project_nevers`]).
    pub nevers_unvouched: bool,
    /// The pairs Seal these nevers seals, where `nevers_unvouched` and the list's file reads.
    pub nevers_to_seal: Option<NeversToKeep>,
    /// The digest of the committed text this was read from: what Accept names, so a press on a
    /// file that changed since it was shown accepts nothing.
    pub digest: String,
    /// The template the project's committed file names (`open`, `watch`, `hold`, `team` or
    /// `strict`), or `watch` where it names none (Q308a: the window says it, Q308 instruction 45).
    pub template: String,
    /// Whether the file named no template, so `watch`, the shipped default, holds.
    pub template_default: bool,
    /// Each family the project sets apart from its template, in the docs' order.
    pub overrides: Vec<PolicyOverride>,
    /// Each family an administrator's lock holds enforced on this machine, whatever the file
    /// says (Q308a: Settings shows it as locked).
    pub locked: Vec<String>,
    /// The loosening press (M75-15): the diff against the policy in force, the commit and its
    /// author, raised while a loosening, a commit past the accepted floor's cap, the removal of a
    /// tightening from your own file or a lost store waits for Accept.
    pub press: Option<PolicyPress>,
    /// Each shipped rule an earlier purlis shipped and this one does not, that the project holds a
    /// rule of the same `@id` for (M75-17): it stays as a plain rule of the project.
    pub orphaned: Vec<String>,
}

/// One family the project's `[policy]` sets apart from its template.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyOverride {
    /// The family's key, as `[policy]` spells it.
    pub family: String,
    /// What the file says: `off`, `log` or `enforce`.
    pub said: String,
    /// How your chats here run it now: stricter than `said` where a lock holds it, where the
    /// family is not switchable yet, or where a loosening waits for your press.
    pub runs: String,
}

/// What the waiting row for the merge opt-in is named: the route changes, not the hook's mode.
const MERGE_ROUTE_ROW: &str = "merges through the forge route";

/// What the waiting row for lineage is named: a parent taking up its ended child's branch through
/// the forge route (`[policy] lineage`).
const LINEAGE_ROW: &str = "lineage through the forge route";

/// What a waiting row for a protected branch the project dropped is named, before the branch.
const PROTECTED_ROW: &str = "protected branch";

/// What a waiting row for a workflow the project now lists as dispatchable is named, before the
/// `owner/name:file` (#8381).
const DISPATCH_ROW: &str = "workflow_dispatch";

/// The project's `[policy]` as the window says it: one [`enforcement::standing`], so the template,
/// the families set apart, what waits and the digest Accept names are all of one read of the
/// file. Only reads: the core alone resolves the policy, and nothing here keeps anything.
fn state_of(root: &std::path::Path) -> PolicyState {
    state_of_standing(enforcement::standing(root), Some(root))
}

/// The pairs a nevers press shows, as the window is told them.
fn nevers_shown(kept: purlis_core::dispatchnever::ToKeep) -> NeversToKeep {
    NeversToKeep {
        pairs: kept
            .pairs
            .into_iter()
            .map(|(asking, target)| NeverPair { asking, target })
            .collect(),
        digest: kept.digest,
    }
}

/// [`state_of`], of a read already made: what the prerequisite list hands on of the same read
/// it found the prerequisite in (`crate::prerequisites`). The loosening press and the orphaned
/// rules are read from the project at `root`; with none (the prerequisite modal's read) there is
/// no press, so its Accept accepts the settings alone and the press still waits in the Notice.
pub(crate) fn state_of_standing(
    standing: enforcement::Standing,
    root: Option<&std::path::Path>,
) -> PolicyState {
    let overrides = enforcement::Family::ALL
        .into_iter()
        .filter_map(|family| {
            let said = standing.said.overrides.get(&family)?;
            Some(PolicyOverride {
                family: family.key().to_owned(),
                said: said.word().to_owned(),
                runs: standing.runs.mode(family).word().to_owned(),
            })
        })
        .collect();
    let (press, press_digest) = root.and_then(press_of).unzip();
    PolicyState {
        press,
        orphaned: root.map(orphaned_of).unwrap_or_default(),
        waiting: standing
            .waiting
            .into_iter()
            .map(|(family, accepted, committed)| {
                // The merge opt-in's row has equal modes, because the hook already runs the
                // mode (`watch` is `log`): what changes is the forge route, held until now.
                if family == enforcement::Family::GuardsMerge && accepted == committed {
                    return PolicyWaiting {
                        family: MERGE_ROUTE_ROW.to_owned(),
                        accepted: "held".to_owned(),
                        committed: committed.word().to_owned(),
                    };
                }
                PolicyWaiting {
                    family: family.key().to_owned(),
                    accepted: accepted.word().to_owned(),
                    committed: committed.word().to_owned(),
                }
            })
            // The sandbox waits by its level (the follow-up's item 1): `off`, `floor` or `full`.
            .chain(standing.level.map(|(accepted, committed)| PolicyWaiting {
                family: enforcement::Family::Sandbox.key().to_owned(),
                accepted: accepted.word().to_owned(),
                committed: committed.word().to_owned(),
            }))
            // A deny you accepted that the project's file took away waits for the same press
            // (the review of #7113): `dispatch.denies steward -> devops from denied to lifted`.
            .chain(standing.lifted.into_iter().map(|deny| PolicyWaiting {
                family: format!("{} {deny}", purlis_core::dispatchgrant::DENY_RULE),
                accepted: "denied".to_owned(),
                committed: "lifted".to_owned(),
            }))
            // Lineage the person accepted a denial of, that the project's file now allows, and a
            // protected branch it no longer names, wait for the same press.
            .chain(standing.lineage_waiting.then(|| PolicyWaiting {
                family: LINEAGE_ROW.to_owned(),
                accepted: "denied".to_owned(),
                committed: "allowed".to_owned(),
            }))
            .chain(
                standing
                    .protection_lifted
                    .into_iter()
                    .map(|name| PolicyWaiting {
                        family: format!("{PROTECTED_ROW} {name}"),
                        accepted: "protected".to_owned(),
                        committed: "lifted".to_owned(),
                    }),
            )
            // A workflow the project now lists as one a chat may start (#8381):
            // `workflow_dispatch owner/name:stories.yml from refused to dispatchable`.
            .chain(
                standing
                    .dispatch_added
                    .into_iter()
                    .map(|workflow| PolicyWaiting {
                        family: format!("{DISPATCH_ROW} {workflow}"),
                        accepted: "refused".to_owned(),
                        committed: "dispatchable".to_owned(),
                    }),
            )
            .collect(),
        refused: standing.refused,
        not_in_force: standing
            .not_in_force
            .into_iter()
            .map(|family| family.key().to_owned())
            .collect(),
        unsealed: standing.unsealed,
        key_foreign: standing.key_foreign,
        new_key: standing.new_key,
        nevers_new_key: standing.nevers_new_key,
        nevers_to_keep: standing.nevers_to_keep.map(nevers_shown),
        nevers_unshowable: standing.nevers_unshowable,
        nevers_unvouched: standing.nevers_unvouched,
        nevers_to_seal: standing.nevers_to_seal.map(nevers_shown),
        // What Accept names is both reads: the old press's digest, and the new press's.
        digest: format!("{}+{}", standing.digest, press_digest.unwrap_or_default()),
        template: standing.said.template.word().to_owned(),
        template_default: !standing.said.template_said,
        overrides,
        locked: standing
            .locked
            .into_iter()
            .map(|family| family.key().to_owned())
            .collect(),
    }
}

/// One line of the project's enforcement log: a refusal a family set to `log` let through.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyLogLine {
    /// When, UTC, RFC 3339.
    pub at: String,
    /// The id of the rule that would have refused.
    pub rule: String,
    /// The family's key.
    pub family: String,
    /// The number of the chat it was in, while that chat is open here; `null` for one that has
    /// closed, or that purlis could not name: the window says it is unknown.
    pub session: Option<u32>,
    /// The host it was about, where the rule is about one.
    pub host: Option<String>,
}

/// The most lines the window is handed, newest first: the count says them all.
const MOST_LINES: usize = 500;

/// What the project's enforcement log holds, newest first, at most [`MOST_LINES`], with how
/// many lines it holds in all.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, specta::Type)]
pub struct PolicyLog {
    /// How many refusals were let through and logged, every chat's.
    pub count: u32,
    /// The newest of them.
    pub lines: Vec<PolicyLogLine>,
    /// How many lines the log holds that are not as purlis writes them, left out of the count
    /// and the lines: what a process other than the app wrote there.
    pub dropped: u32,
}

/// Every chat's enforcement log at `root`, newest first, and how many lines were dropped.
fn logged_at(root: &std::path::Path) -> (Vec<enforcement::Logged>, usize) {
    let Ok(files) = std::fs::read_dir(enforcement::log_dir(root)) else {
        return (Vec::new(), 0);
    };
    let mut lines = Vec::new();
    let mut dropped = 0;
    for chat in files.filter_map(Result::ok).filter_map(|file| {
        let name = file.file_name().into_string().ok()?;
        name.strip_suffix(".jsonl").map(str::to_owned)
    }) {
        let Some(path) = enforcement::log_file(root, &chat) else {
            continue;
        };
        let text = std::fs::read_to_string(path).unwrap_or_default();
        // A chat's log is appended to, so its own lines are newest last: reversed, they keep
        // their order through the sort below wherever two share a second.
        for line in text.lines().rev() {
            match serde_json::from_str::<enforcement::Logged>(line) {
                Ok(logged) if as_purlis_writes(&logged, &chat) => lines.push(logged),
                _ => dropped += 1,
            }
        }
    }
    // RFC 3339 at one precision, UTC (checked above): the text sorts as the time does. Stable,
    // so lines of one second keep the order above.
    lines.sort_by(|one, next| next.at.cmp(&one.at));
    (lines, dropped)
}

/// **Whether `line`, read from chat `chat`'s log, is one the app could have written**: the same
/// checks as a line a chat's process hands over (`handoff.rs`'s `policy_line`), so a process
/// that writes the file itself puts nothing on the page but a known rule, a family, a
/// `host:port` and a time.
fn as_purlis_writes(line: &enforcement::Logged, chat: &str) -> bool {
    let Some(family) = enforcement::Family::of_key(&line.family) else {
        return false;
    };
    let short = |text: &str| text.chars().count() <= enforcement::MOST_CHARS;
    line.chat == chat
        && short(&line.rule)
        && enforcement::known_rule(family, &line.rule)
        && line
            .host
            .as_deref()
            .is_none_or(|host| short(host) && enforcement::is_host_and_port(host))
        && jiff::civil::DateTime::strptime("%Y-%m-%dT%H:%M:%SZ", &line.at).is_ok()
}

/// The log as the window is handed it: the count of every line, the newest [`MOST_LINES`], each
/// with its chat's number where `session_of` names one open here.
fn log_of(
    (logged, dropped): (Vec<enforcement::Logged>, usize),
    session_of: impl Fn(&str) -> Option<u32>,
) -> PolicyLog {
    let count = u32::try_from(logged.len()).unwrap_or(u32::MAX);
    let lines = logged
        .into_iter()
        .take(MOST_LINES)
        .map(|line| PolicyLogLine {
            session: session_of(&line.chat),
            at: line.at,
            rule: line.rule,
            family: line.family,
            host: line.host,
        })
        .collect();
    PolicyLog {
        count,
        lines,
        dropped: u32::try_from(dropped).unwrap_or(u32::MAX),
    }
}

/// **What the project's `[policy]` let through and logged** (Q308a: the "would have blocked"
/// count, which opens the log): every chat's lines, newest first. A read, off the window's
/// thread.
#[tauri::command]
#[specta::specta]
pub async fn policy_log(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PolicyLog, String> {
    let held = planes.held(&plane)?;
    let root = held.root().to_path_buf();
    let logged = crate::answer("policy_log", READING_POLICY, move || Ok(logged_at(&root))).await?;
    Ok(log_of(logged, |chat| held.chats().session_of_id(chat)))
}

/// What the commands here name their work, off the window's thread.
const READING_POLICY: &str = "reading the project's policy";

/// **The project's `[policy]` as it stands for you**: what waits for your press, and what the
/// file says that purlis could not read. Off the window's thread: it reads the project's files,
/// the administrator's policy and this machine's acceptance.
#[tauri::command]
#[specta::specta]
pub async fn project_policy_state(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
) -> Result<PolicyState, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("project_policy_state", READING_POLICY, move || {
        Ok(state_of(&root))
    })
    .await
}

/// The person's press, made here: the window's command layer is its one maker.
#[allow(
    clippy::disallowed_methods,
    reason = "the window's command layer is the one place that makes the person's press"
)]
fn the_persons_press() -> purlis_core::secrets::answers::Press {
    purlis_core::secrets::answers::Press::of_the_persons_press()
}

/// **Your press: accept the project's `[policy]` as its committed file said it when it was
/// shown** (`shown`, the state's digest), looser where it is looser, at once. Sealed on this
/// machine by the app; refused where it cannot be sealed, or where the file changed since it was
/// shown. The window's alone. Made through the project's prerequisite list, which is evaluated
/// again after it and tells every window (ADR 0130 §2).
#[tauri::command]
#[specta::specta]
pub async fn accept_project_policy(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let held = planes.held(&plane)?;
    let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
    let pressing = std::sync::Arc::clone(&held);
    let state = crate::answer("accept_project_policy", READING_POLICY, move || {
        let state = pressed(&root, &kept, &shown, || {
            every_other_list(&app.state::<Planes>(), &plane)
        })?;
        // The press reaches this project's running chats from their next step (#7729).
        pressing.chats().accepted();
        Ok(state)
    })
    .await?;
    // A press moves what the chats' sandboxes were compiled under (M75-23): the window asks
    // again which are out of date.
    held.rows_changed();
    Ok(state)
}

/// [`accept_project_policy`] on the project at `root`, whose list `kept` holds, off the window's
/// thread; then the list of each project `others` lists is evaluated again ([`evaluate_each`]).
pub(crate) fn pressed(
    root: &std::path::Path,
    kept: &purlis_core::prerequisites::Kept,
    shown: &str,
    others: impl FnOnce() -> Others,
) -> Result<PolicyState, String> {
    // Every answer is followed by the list, evaluated again (ADR 0130 §2): one refused before
    // the list's own press, because the project changed since it was shown, too.
    let mut listed = false;
    let pressed = both_kept(root, shown, false, |settings| {
        listed = true;
        kept.accept(root, settings)
    });
    if !listed {
        kept.evaluate(root);
    }
    evaluate_each(others());
    pressed?;
    Ok(state_of(root))
}

/// **Both halves of an Accept** (M75-15): `shown` is both reads (`state_of`), the settings'
/// digest and the loosening press's, joined by `+`. Both are checked before either is kept, so a
/// press on a project that changed since it was shown accepts neither; then the press is accepted
/// and the settings kept by `settings`, the prerequisite list's own press. Where that press makes
/// a new seal key (`key_first`), it goes first, so the loosening press is kept under the new key.
/// A digest with no `+` (the prerequisite modal's) is the settings' alone.
fn both_kept(
    root: &std::path::Path,
    shown: &str,
    key_first: bool,
    settings: impl FnOnce(&str) -> std::io::Result<purlis_core::prerequisites::List>,
) -> Result<(), String> {
    let kept = |why: std::io::Error| {
        format!("purlis could not keep your acceptance on this machine: {why}")
    };
    let (said, shown_press) = shown.split_once('+').unwrap_or((shown, ""));
    if enforcement::digest_of(root) != said {
        return Err(kept(std::io::Error::other(
            "the project's policy changed since it was shown, so nothing was accepted; look at \
             it again",
        )));
    }
    let accept_press =
        || purlis_core::policy::press::accept(root, &the_persons_press(), shown_press);
    if key_first {
        settings(said).map_err(kept)?;
        if !shown_press.is_empty() {
            accept_press().map_err(|why| {
                format!(
                    "purlis made a new key and kept your acceptance of the project's settings, \
                     but could not keep its rules and limits on this machine: {why}. Accept \
                     again to finish."
                )
            })?;
        }
        return Ok(());
    }
    let press_kept = !shown_press.is_empty();
    if press_kept {
        accept_press().map_err(kept)?;
    }
    // The second half can fail after the first was kept: said as it is, never as nothing kept.
    settings(said).map(|_| ()).map_err(|why| {
        if press_kept {
            format!(
                "purlis kept your acceptance of the project's rules and limits, but could not \
                 keep the rest of it on this machine: {why}. Accept again to finish."
            )
        } else {
            kept(why)
        }
    })
}

/// The list of each project of `others` evaluated again: after any Accept, which may make the
/// seal's key, read it again where it was another program's (#7073), or replace it (#7714),
/// whatever the press came to. `others` is listed once the press, and any Keychain prompt it
/// waited on, is done, so a project opened meanwhile is among them.
fn evaluate_each(others: Others) {
    for (other, list) in others {
        list.evaluate(&other);
    }
}

/// **Your press where the seal's key is another program's: make a new key and accept the
/// project's `[policy]` as it was shown** (#7714), on the project `plane` names, never the one in
/// front when it lands. The old `purlis-seal` items are replaced, which macOS may ask you to
/// allow; the digest is checked again once its prompt returns; then a new key seals this
/// project's acceptance. Every other project accepted on this machine then needs accepting
/// again, and each one's list is evaluated again. The window's alone. The window draws it in the
/// prerequisite modal (#7719).
#[tauri::command]
#[specta::specta]
pub async fn accept_project_policy_with_new_key(
    app: tauri::AppHandle,
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let held = planes.held(&plane)?;
    let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
    let pressing = std::sync::Arc::clone(&held);
    let state = crate::answer(
        "accept_project_policy_with_new_key",
        READING_POLICY,
        move || {
            let state = new_key_pressed(&root, &kept, &shown, || {
                every_other_list(&app.state::<Planes>(), &plane)
            })?;
            // The press reaches this project's running chats from their next step (#7729).
            pressing.chats().accepted();
            Ok(state)
        },
    )
    .await?;
    // A press moves what the chats' sandboxes were compiled under (M75-23): the window asks
    // again which are out of date.
    held.rows_changed();
    Ok(state)
}

/// Each held project but one, by its root, with the list the app holds for it.
pub(crate) type Others = Vec<(
    std::path::PathBuf,
    std::sync::Arc<purlis_core::prerequisites::Kept>,
)>;

/// Each held project but `plane`, by its root, with the list the app holds for it.
pub(crate) fn every_other_list(planes: &Planes, plane: &PlaneId) -> Others {
    planes
        .open_now()
        .into_iter()
        .filter(|other| other != plane)
        .filter_map(|other| planes.held(&other).ok())
        .map(|held| (held.root().to_path_buf(), held.prerequisites()))
        .collect()
}

/// [`accept_project_policy_with_new_key`] on the project at `root`, whose list `kept` holds, off
/// the window's thread; then the list of each project `others` lists is evaluated again, since
/// a new seal key breaks every acceptance the old one sealed ([`evaluate_each`]).
fn new_key_pressed(
    root: &std::path::Path,
    kept: &purlis_core::prerequisites::Kept,
    shown: &str,
    others: impl FnOnce() -> Others,
) -> Result<PolicyState, String> {
    let mut listed = false;
    let pressed = both_kept(root, shown, true, |settings| {
        listed = true;
        kept.accept_with_new_key(root, settings)
    });
    if !listed {
        kept.evaluate(root);
    }
    evaluate_each(others());
    pressed?;
    Ok(state_of(root))
}

/// **Your press: keep the never-dispatch pairs the window showed, sealed with the new seal key**
/// (#7714, H1 of #7734's round 3), on the project `plane` names. Its own press, never a part of
/// Accept: `shown` is the digest of the pairs shown ([`NeversToKeep`]), so a list that changed
/// since keeps nothing. The window's alone.
#[tauri::command]
#[specta::specta]
pub async fn keep_project_nevers(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let root = planes.held(&plane)?.root().to_path_buf();
    crate::answer("keep_project_nevers", READING_POLICY, move || {
        nevers_kept(&root, &shown)
    })
    .await
}

/// [`keep_project_nevers`] on the project at `root`, off the window's thread.
fn nevers_kept(root: &std::path::Path, shown: &str) -> Result<PolicyState, String> {
    purlis_core::dispatchnever::keep_shown_after_a_new_key(root, shown)
        .map_err(|why| format!("purlis could not keep your never-dispatch list: {why}"))?;
    Ok(state_of(root))
}

/// **Your press: seal the never-dispatch pairs the window showed, where purlis cannot vouch for
/// the list that keeps them unread, and clear this project's dispatch grants** (#7852, the
/// person's ruling of 2026-11-27), on the project `plane` names. `shown` is the digest of the
/// pairs shown, so a list that changed since seals nothing. Every grant on this machine goes, the
/// grants made for one chat included, so every dispatch across personas asks again until you
/// grant it. The window's alone: it says purlis cannot vouch the list is whole.
#[tauri::command]
#[specta::specta]
pub async fn seal_unvouched_project_nevers(
    planes: tauri::State<'_, Planes>,
    plane: PlaneId,
    shown: String,
) -> Result<PolicyState, String> {
    let held = planes.held(&plane)?;
    crate::answer("seal_unvouched_project_nevers", READING_POLICY, move || {
        nevers_sealed(held.root(), &shown, held.dispatch_grants())
    })
    .await
}

/// [`seal_unvouched_project_nevers`] on the project at `root`, whose grants made for one chat
/// `store` holds, off the window's thread. Those go once the core's checks pass, with its
/// file's grants and **before the seal** (#7952's round 2): no moment has the nevers read while
/// a grant made for one chat still counts.
fn nevers_sealed(
    root: &std::path::Path,
    shown: &str,
    store: &crate::dispatchgrants::Store,
) -> Result<PolicyState, String> {
    nevers_sealed_by(
        root,
        shown,
        store,
        purlis_core::dispatchnever::seal_shown_unvouched,
    )
}

/// The core's sealing press, with what it clears beside its file's grants.
type Sealer = fn(&std::path::Path, &str, &dyn Fn()) -> std::io::Result<()>;

/// [`nevers_sealed`], by `seal`: the core's press, or a test's.
fn nevers_sealed_by(
    root: &std::path::Path,
    shown: &str,
    store: &crate::dispatchgrants::Store,
    seal: Sealer,
) -> Result<PolicyState, String> {
    seal(root, shown, &|| store.clear_grants())
        .map_err(|why| format!("purlis could not seal your never-dispatch list: {why}"))?;
    Ok(state_of(root))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A plane whose committed settings file says `text`.
    fn plane(text: &str) -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("a folder");
        std::fs::write(dir.path().join("charter.toml"), text).expect("the settings file");
        dir
    }

    #[test]
    fn the_window_is_told_the_template_and_each_override_with_how_it_runs() {
        let dir =
            plane("[policy]\ntemplate = \"team\"\nguards.release = \"log\"\nskills = \"off\"\n");
        let state = state_of(dir.path());
        assert_eq!(state.template, "team");
        assert!(!state.template_default);
        assert_eq!(
            state.overrides,
            [
                PolicyOverride {
                    family: "guards.release".into(),
                    said: "log".into(),
                    runs: "log".into(),
                },
                // Not switchable yet: the file says off, and it runs enforced.
                PolicyOverride {
                    family: "skills".into(),
                    said: "off".into(),
                    runs: "enforce".into(),
                },
            ]
        );
    }

    #[test]
    fn the_new_key_press_is_the_windows_alone_as_accept_is() {
        // #7714: making a new seal key replaces what every plane's seal rests on, so no chat
        // reaches it through a link, as no chat reaches Accept.
        for press in [
            "accept_project_policy",
            "accept_project_policy_with_new_key",
            "keep_project_nevers",
            "seal_unvouched_project_nevers",
        ] {
            assert!(purlis_session_protocol::ui::window_only(press), "{press}");
            assert!(
                !purlis_session_protocol::ui::served_on_a_link(press),
                "{press}"
            );
        }
    }

    #[test]
    fn the_new_key_press_reads_the_project_it_names_and_no_other() {
        // #7714, ruling 6: the press is bound to its own project. What another project shows is
        // never accepted on this one.
        let (one, other) = (
            plane("[policy]\ntemplate = \"open\"\n"),
            plane("[policy]\ntemplate = \"team\"\n"),
        );
        let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None);
        let (first, second) = (planes.open(one.path()), planes.open(other.path()));
        let held = planes.held(&first).expect("held");
        let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
        let others = || every_other_list(&planes, &first);
        let shown_there = state_of(planes.held(&second).expect("held").root()).digest;
        let why =
            new_key_pressed(&root, &kept, &shown_there, others).expect_err("nothing accepted");
        assert!(why.contains("changed since it was shown"), "{why}");
        // What this project shows passes, and is then refused only because a test is not the
        // app, which alone seals.
        let why = new_key_pressed(&root, &kept, &state_of(&root).digest, others)
            .expect_err("not the app");
        assert!(!why.contains("changed since it was shown"), "{why}");
    }

    /// Each list told of `planes`' projects since the last take.
    type Heard = std::sync::Arc<std::sync::Mutex<Vec<crate::prerequisites::Prerequisites>>>;

    /// **`press` on the first of three held projects evaluates the other two again** (#7885's
    /// review, F3 and F4): their folders are not watched, so a change to them is heard by
    /// nothing but the press.
    fn every_other_project_is_evaluated_again_after(
        press: impl FnOnce(
            &std::path::Path,
            &purlis_core::prerequisites::Kept,
            &str,
            &dyn Fn() -> Others,
        ),
    ) {
        const WATCH: &str = "[policy]\ntemplate = \"watch\"\n";
        let dirs = [
            plane("[policy]\ntemplate = \"open\"\n"),
            plane(WATCH),
            plane(WATCH),
        ];
        let refused: Vec<_> = dirs
            .iter()
            .map(|dir| std::fs::canonicalize(dir.path()).expect("real"))
            .collect();
        for dir in &refused[1..] {
            crate::watchset::refuse::refuse(dir);
        }
        let heard = Heard::default();
        let planes = Planes::telling(std::sync::Arc::new(|_| {}), crate::Shipped::default(), None)
            .telling_prerequisites({
                let heard = std::sync::Arc::clone(&heard);
                std::sync::Arc::new(move |told| heard.lock().expect("heard").push(told))
            });
        let ids: Vec<PlaneId> = dirs.iter().map(|dir| planes.open(dir.path())).collect();
        let by = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while heard.lock().expect("heard").len() < ids.len() {
            assert!(std::time::Instant::now() < by, "never: each open's list");
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        heard.lock().expect("heard").clear();
        for dir in &dirs[1..] {
            std::fs::write(
                dir.path().join("charter.toml"),
                "[policy]\ntemplate = \"open\"\n",
            )
            .expect("loosened");
        }
        let held = planes.held(&ids[0]).expect("held");
        let (root, kept) = (held.root().to_path_buf(), held.prerequisites());
        press(&root, &kept, &state_of(&root).digest, &|| {
            every_other_list(&planes, &ids[0])
        });
        let told: Vec<PlaneId> = std::mem::take(&mut *heard.lock().expect("heard"))
            .into_iter()
            .filter(|told| !told.list.is_empty())
            .map(|told| told.plane)
            .collect();
        for dir in &refused[1..] {
            crate::watchset::refuse::allow(dir);
        }
        for other in &ids[1..] {
            assert!(
                told.contains(other),
                "{other:?} not evaluated again: {told:?}"
            );
        }
    }

    #[test]
    fn the_new_key_press_evaluates_every_other_held_project_again() {
        // #7714: a new key breaks every acceptance the old one sealed, whatever the press came
        // to (a test is not the app, so here it comes to a refusal).
        every_other_project_is_evaluated_again_after(|root, kept, shown, others| {
            let _ = new_key_pressed(root, kept, shown, others);
        });
    }

    #[test]
    fn an_accept_evaluates_every_other_held_project_again() {
        // An Accept may make the seal's key, or read it again where it was another program's
        // (#7073): every other project's list may move with it.
        every_other_project_is_evaluated_again_after(|root, kept, shown, others| {
            let _ = pressed(root, kept, shown, others);
        });
    }

    #[test]
    fn keeping_the_nevers_where_no_new_key_listed_them_keeps_nothing() {
        // H2 of #7734's round 3: the press seals only a list purlis vouches a new key left
        // unread, so a project no new key listed shows nothing to keep and keeps nothing.
        let dir = plane("[policy]\ntemplate = \"open\"\n");
        assert_eq!(state_of(dir.path()).nevers_to_keep, None);
        let none = purlis_core::dispatchnever::digest_of_pairs(&[]);
        let why = nevers_kept(dir.path(), &none).expect_err("nothing kept");
        assert!(why.contains("kept nothing"), "{why}");
    }

    #[test]
    fn a_project_that_names_no_template_is_said_to_run_the_default_watch() {
        let dir = plane("[plane]\nmode = \"commit\"\n");
        let state = state_of(dir.path());
        assert_eq!(state.template, "watch");
        assert!(state.template_default);
        assert!(state.overrides.is_empty());
    }

    const ONE: &str = "01JABCDEFGHJKMNPQRSTVWXYZ0";
    const TWO: &str = "01JABCDEFGHJKMNPQRSTVWXYZ1";

    /// A log line as the app writes it, of `family`'s `rule`, in chat `chat`.
    fn line(at: &str, family: &str, rule: &str, chat: &str, host: Option<&str>) -> String {
        let host = host.map_or(String::new(), |host| format!(",\"host\":\"{host}\""));
        format!(
            "{{\"at\":\"{at}\",\"rule\":\"{rule}\",\"family\":\"{family}\",\"chat\":\"{chat}\"{host}}}\n"
        )
    }

    /// A plane whose enforcement log holds `logs`, each a chat's id and its file's text.
    fn logged(logs: &[(&str, String)]) -> tempfile::TempDir {
        let dir = plane("");
        let folder = enforcement::log_dir(dir.path());
        std::fs::create_dir_all(&folder).expect("the log folder");
        for (chat, text) in logs {
            std::fs::write(folder.join(format!("{chat}.jsonl")), text).expect("a chat's log");
        }
        dir
    }

    fn times(lines: &[enforcement::Logged]) -> Vec<(&str, Option<&str>)> {
        lines
            .iter()
            .map(|line| (line.at.as_str(), line.host.as_deref()))
            .collect()
    }

    #[test]
    fn the_log_is_every_chats_lines_newest_first() {
        let merge = enforcement::RULE_MERGE_HOLD;
        let dir = logged(&[
            (
                ONE,
                line("2026-11-17T09:00:00Z", "guards.merge", merge, ONE, None)
                    + &line("2026-11-17T11:00:00Z", "guards.merge", merge, ONE, None),
            ),
            (
                TWO,
                line("2026-11-17T10:00:00Z", "guards.merge", merge, TWO, None),
            ),
        ]);
        std::fs::write(
            enforcement::log_dir(dir.path()).join("notes.txt"),
            "not a log",
        )
        .expect("another file");
        let (lines, dropped) = logged_at(dir.path());
        assert_eq!(
            times(&lines),
            [
                ("2026-11-17T11:00:00Z", None),
                ("2026-11-17T10:00:00Z", None),
                ("2026-11-17T09:00:00Z", None),
            ]
        );
        assert_eq!(dropped, 0);
    }

    #[test]
    fn of_one_second_the_line_written_last_is_first() {
        let ask = enforcement::RULE_HOST_ASK;
        let at = "2026-11-17T09:00:00Z";
        let dir = logged(&[(
            ONE,
            line(at, "asks", ask, ONE, Some("a.example:443"))
                + &line(at, "asks", ask, ONE, Some("b.example:443"))
                + &line(at, "asks", ask, ONE, Some("c.example:443")),
        )]);
        let (lines, _) = logged_at(dir.path());
        assert_eq!(
            times(&lines),
            [
                (at, Some("c.example:443")),
                (at, Some("b.example:443")),
                (at, Some("a.example:443")),
            ]
        );
    }

    #[test]
    fn a_line_the_app_would_not_write_is_left_out_and_counted() {
        // A chat's process cannot write the log, but a line written there by any other means
        // puts nothing on the page that a handed-over line could not (the review of #7093).
        let at = "2026-11-17T09:00:00Z";
        let ask = enforcement::RULE_HOST_ASK;
        let long = "a".repeat(enforcement::MOST_CHARS + 1);
        let bad = [
            "not a line\n".to_owned(),
            line(at, "guards.git", "rm -rf /home/someone", ONE, None),
            line(at, "guards.save", enforcement::RULE_MERGE_HOLD, ONE, None),
            line(at, "nothing", ask, ONE, None),
            line(at, "asks", ask, ONE, Some("https://x/a?b")),
            line(at, "asks", ask, ONE, Some("example.com")),
            line(at, "asks", ask, ONE, Some(&format!("{long}:443"))),
            line(at, "asks", ask, TWO, None),
            line("yesterday, about noon", "asks", ask, ONE, None),
            line("2026-11-17T09:00:00+04:00", "asks", ask, ONE, None),
        ];
        let kept = line(at, "asks", ask, ONE, Some("example.com:443"));
        let dir = logged(&[(ONE, bad.concat() + &kept)]);
        let (lines, dropped) = logged_at(dir.path());
        assert_eq!(times(&lines), [(at, Some("example.com:443"))]);
        assert_eq!(dropped, bad.len());
    }

    #[test]
    fn the_count_says_every_line_and_the_window_is_handed_the_newest_500() {
        let lines: Vec<enforcement::Logged> = (0..=MOST_LINES)
            .map(|n| enforcement::Logged {
                at: format!("2026-11-17T09:{:02}:{:02}Z", n / 60, n % 60),
                rule: enforcement::RULE_HOST_ASK.to_owned(),
                family: "asks".to_owned(),
                chat: ONE.to_owned(),
                host: None,
            })
            .rev()
            .collect();
        let log = log_of((lines, 3), |_| None);
        assert_eq!(log.count, 501);
        assert_eq!(log.lines.len(), 500);
        assert_eq!(log.lines[0].at, "2026-11-17T09:08:20Z");
        assert_eq!(log.dropped, 3);
    }

    #[test]
    fn a_line_names_its_chat_by_number_only_while_it_is_open() {
        let of = |chat: &str| enforcement::Logged {
            at: "2026-11-17T09:00:00Z".to_owned(),
            rule: enforcement::RULE_HOST_ASK.to_owned(),
            family: "asks".to_owned(),
            chat: chat.to_owned(),
            host: None,
        };
        let log = log_of((vec![of(ONE), of(TWO)], 0), |chat| {
            (chat == ONE).then_some(12)
        });
        let sessions: Vec<Option<u32>> = log.lines.iter().map(|line| line.session).collect();
        assert_eq!(sessions, [Some(12), None]);
    }

    #[test]
    fn seal_these_nevers_clears_the_grants_made_for_one_chat_before_the_seal() {
        // #7952's round 2, L1: the core hands the press the grants the app holds in memory to
        // clear once its checks pass, before it seals, so no moment has the nevers read while a
        // grant made for one chat still counts.
        fn sealer(_: &std::path::Path, _: &str, clear_also: &dyn Fn()) -> std::io::Result<()> {
            clear_also();
            Ok(())
        }
        let dir = plane("");
        let store = crate::dispatchgrants::Store::default();
        store.a_grant_for_one_chat_for_this_test("chat-1", "steward", "ops");
        nevers_sealed_by(dir.path(), "shown", &store, sealer).expect("sealed");
        assert!(!store.holds_a_grant_for_this_test());
    }

    #[test]
    fn a_seal_refused_before_the_clear_keeps_the_grants_made_for_one_chat() {
        // #7952's round 2: a press the core refuses before it clears leaves the store as it was,
        // and the person is told what was refused.
        fn sealer(_: &std::path::Path, _: &str, _: &dyn Fn()) -> std::io::Result<()> {
            Err(std::io::Error::other("the list changed since it was shown"))
        }
        let dir = plane("");
        let store = crate::dispatchgrants::Store::default();
        store.a_grant_for_one_chat_for_this_test("chat-1", "steward", "ops");
        let why = nevers_sealed_by(dir.path(), "shown", &store, sealer).expect_err("refused");
        assert!(why.contains("changed since it was shown"), "{why}");
        assert!(store.holds_a_grant_for_this_test());
    }

    #[test]
    fn the_seal_press_hands_the_core_the_store_to_clear() {
        // #7952's round 2, L3: `nevers_sealed` is the core's press with the store's clear, never
        // a press that seals and forgets the grants held in memory. Outside the app the core
        // refuses before any clear, so the store keeps its grant: this pins the wiring, the
        // core's own tests pin the order.
        let dir = plane("");
        let store = crate::dispatchgrants::Store::default();
        store.a_grant_for_one_chat_for_this_test("chat-1", "steward", "ops");
        let why = nevers_sealed(dir.path(), "shown", &store).expect_err("not the app");
        assert!(why.contains("only purlis's window can seal"), "{why}");
        assert!(store.holds_a_grant_for_this_test());
    }

    #[test]
    fn a_project_with_no_log_has_logged_nothing() {
        let dir = plane("");
        assert_eq!(logged_at(dir.path()), (Vec::new(), 0));
    }
}
