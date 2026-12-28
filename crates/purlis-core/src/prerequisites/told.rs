// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A project's prerequisites as every reader is told them** (ADR 0130 §2): the payload of the
//! window's event, of its read, and of a chat's ask ([`crate::hookwire::Ask::Prerequisites`]),
//! which the project's home answers with no window there (#10617). One shape, made here, so each
//! says the same.

use super::{List, Reason, State};
use crate::enforcement;

/// **A project's whole list of prerequisites, in the core's order**, never a delta: what a chat
/// that asks is answered. The window's own type names the project by its id, which says the same.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct Prerequisites {
    /// The project it is of, by its root.
    pub plane: String,
    /// Each prerequisite, open or deferred: none where the project needs nothing of the person.
    pub list: Vec<Prerequisite>,
}

impl Prerequisites {
    /// The list `list` of the project named `plane`.
    pub fn of(plane: String, list: &List) -> Self {
        Self {
            plane,
            list: every(list),
        }
    }
}

/// Each prerequisite of `list`, as it is told.
pub fn every(list: &List) -> Vec<Prerequisite> {
    list.entries().iter().map(Prerequisite::of).collect()
}

/// **One prerequisite**, by its kind.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Prerequisite {
    /// The project's `[policy]` is not accepted on this machine (ADR 0130 §3).
    Policy(PolicyPrerequisite),
}

/// Where a prerequisite stands this run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum PrerequisiteState {
    /// Unanswered: it waits for the person.
    Open,
    /// Answered for this run with the answer that grants nothing.
    Deferred,
}

/// Why the policy prerequisite is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum PolicyReason {
    /// An acceptance was kept on this machine, and what is here now is not it: the project's
    /// chats work in strict mode until the person answers.
    Broken,
    /// The committed policy loosens what this machine accepted, or the shipped `watch` where
    /// nothing holds.
    Waiting,
}

/// **The policy prerequisite**: one read of the project's policy, so the reasons, the rows and
/// the digest the window presses are all of the same file.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PolicyPrerequisite {
    /// Open, or deferred for this run.
    pub state: PrerequisiteState,
    /// Broken, Waiting, or both, Broken first.
    pub reasons: Vec<PolicyReason>,
    /// The digest an Accept must name.
    pub digest: String,
    /// Whether Accept must first replace a seal key another program made (#7714): the press is
    /// Make a new key and accept.
    pub needs_new_key: bool,
    /// Whether the acceptance broke because purlis replaced its seal key on this machine
    /// (#7714), never because something edited it.
    pub after_new_key: bool,
    /// Whether nothing was ever kept on this machine for the project: under Waiting, the chats
    /// keep the shipped `watch` until the press, and the window says so.
    pub nothing_kept: bool,
    /// Under Broken, what the keyring said where it did not take the acceptance's seal (#8684),
    /// with no secret: purlis keeps it again on its own once the keyring answers.
    pub seal_not_kept: Option<String>,
    /// The project's policy as it stands, from the same read: the waiting rows among it.
    pub policy: PolicyState,
}

impl Prerequisite {
    fn of(entry: &super::Prerequisite) -> Self {
        match entry {
            super::Prerequisite::Policy(policy) => Self::Policy(PolicyPrerequisite {
                state: match policy.state {
                    State::Open => PrerequisiteState::Open,
                    State::Deferred => PrerequisiteState::Deferred,
                },
                reasons: policy
                    .reasons
                    .iter()
                    .map(|reason| match reason {
                        Reason::Broken => PolicyReason::Broken,
                        Reason::Waiting => PolicyReason::Waiting,
                    })
                    .collect(),
                digest: policy.digest.clone(),
                needs_new_key: policy.needs_new_key,
                after_new_key: policy.after_new_key,
                nothing_kept: policy.nothing_kept,
                seal_not_kept: policy.standing.seal_not_kept.clone(),
                policy: state_of_standing(policy.standing.clone()),
            }),
            #[cfg(test)]
            super::Prerequisite::StandIn => unreachable!("only the policy is told"),
        }
    }
}

/// One family the project now runs looser than you accepted, or one dispatch deny it lifted.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PolicyWaiting {
    /// The family's key, as `[policy]` spells it.
    pub family: String,
    /// What you accepted: `off`, `log` or `enforce`; the sandbox's level `off`, `floor` or `full`.
    pub accepted: String,
    /// What the project's file says now.
    pub committed: String,
}

/// One pair said never to: the asking persona, and the persona it never dispatches to.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NeverPair {
    /// The persona that asks.
    pub asking: String,
    /// The persona it never dispatches to.
    pub target: String,
}

/// **The never-dispatch list's pairs the window offers to keep after a new seal key** (#7714,
/// H1 of #7734's round 3): what Keep these nevers (the app's `keep_project_nevers`) seals, exactly.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct NeversToKeep {
    /// The pairs the list's file holds now, in its order: none where it holds none, or is gone.
    pub pairs: Vec<NeverPair>,
    /// Their digest: what the press names, so a list that changed since it was shown keeps
    /// nothing.
    pub digest: String,
}

/// Where the project's `[merge_lineage] reach = "any"` stands (#10505), as `HEAD` has it: an edit
/// not committed yet is in none of these.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
#[serde(rename_all = "snake_case")]
pub enum MergeLineageState {
    /// The committed file does not say it, or says it in a way purlis cannot read.
    Off,
    /// Committed, and waiting for your Accept.
    Waiting,
    /// Committed and accepted.
    On,
}

/// What the window says about the project's `[policy]` on this machine.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
pub struct PolicyState {
    /// Each family that waits for your press to loosen.
    pub waiting: Vec<PolicyWaiting>,
    /// Each value of `[policy]` purlis could not read, in one sentence, enforced meanwhile.
    pub refused: Vec<String>,
    /// What the project's `[merge_lineage]` holds that purlis could not read, in one sentence:
    /// that key is off, and nothing else is enforced for it (#10502).
    pub merge_lineage_refused: Option<String>,
    /// Whether a chat may merge a request from any step below it (#10505): off, waiting for your
    /// press, or on.
    pub merge_lineage: MergeLineageState,
    /// Whether merges through the forge route are opted in and accepted here: where they are not,
    /// every merge is held for you, whatever `merge_lineage` says.
    pub merges_accepted: bool,
    /// Whether lineage is allowed here (`[policy] lineage`): where it is not, only a chat's own
    /// requests merge.
    pub lineage_allowed: bool,
    /// Whether an administrator's lock is what denies lineage, whatever the file says.
    pub lineage_locked: bool,
    /// How many of the project's requests wait in a merge queue, which turning `merge_lineage`
    /// off does not take out; `null` where they were not counted: only the app's
    /// `project_policy_state` counts them.
    pub merges_queued: Option<u32>,
    /// The families that mean nothing without a sandbox (`network`, `ports`, `processes`),
    /// where the project's level is no sandbox: said beside the press that would make it so.
    pub not_in_force: Vec<String>,
    /// Whether this machine keeps an acceptance whose seal does not hold, which counts as none.
    pub unsealed: bool,
    /// Whether the seal's key on this machine is another program's, most likely an earlier
    /// build's before an update (#7714): nothing holds, and the window offers Make a new key and
    /// accept (the app's `accept_project_policy_with_new_key`) in place of Accept.
    pub key_foreign: bool,
    /// Whether the acceptance does not hold because purlis made a new seal key on this machine
    /// since it was sealed (#7714), never because something edited it: the window says so.
    pub new_key: bool,
    /// Whether purlis vouches that this project's never-dispatch list was anchored by a seal key
    /// it has replaced since (#7714): it reads as unread until the person keeps the pairs shown
    /// (the app's `keep_project_nevers`). Accept never seals them.
    pub nevers_new_key: bool,
    /// The pairs Keep these nevers keeps, where `nevers_new_key` and the list's file reads.
    pub nevers_to_keep: Option<NeversToKeep>,
    /// Whether that list holds a name purlis cannot show faithfully (#7734's round 4): no pair
    /// is offered to keep or to seal, and the window says so.
    pub nevers_unshowable: bool,
    /// Whether this project's never-dispatch list reads as unread because a list of a replaced
    /// seal key that purlis cannot vouch for names it, and no keychain item can be named to
    /// delete (#7852): the window offers Seal these nevers (the app's
    /// `seal_unvouched_project_nevers`).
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
}

/// One family the project's `[policy]` sets apart from its template.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
#[cfg_attr(feature = "specta", derive(specta::Type))]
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

/// What a waiting row for a CI storage host the project now names for a GitLab instance is named,
/// before the `instance=storage` (G9b-I).
const CI_STORAGE_ROW: &str = "gitlab_ci_storage";

/// What the waiting row for `[merge_lineage]` is named: how far below a chat a request it merges
/// may come from (#10502).
const MERGE_LINEAGE_ROW: &str = "merge_lineage";

/// The pairs a nevers press shows, as the window is told them.
fn nevers_shown(kept: crate::dispatchnever::ToKeep) -> NeversToKeep {
    NeversToKeep {
        pairs: kept
            .pairs
            .into_iter()
            .map(|(asking, target)| NeverPair { asking, target })
            .collect(),
        digest: kept.digest,
    }
}

/// The project's `[policy]` as the window says it, of a read already made: one
/// [`enforcement::standing`], so the template, the families set apart, what waits and the digest
/// Accept names are all of one read of the file, the one the prerequisite was found in. Nothing
/// here reads or keeps anything.
pub fn state_of_standing(standing: enforcement::Standing) -> PolicyState {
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
    PolicyState {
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
                family: format!("{} {deny}", crate::dispatchgrant::DENY_RULE),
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
            // A host the project now names as a GitLab instance's CI storage (G9b-I):
            // `gitlab_ci_storage git.corp.example=objects.corp.example from refused to followed`.
            .chain(
                standing
                    .ci_storage_added
                    .into_iter()
                    .map(|named| PolicyWaiting {
                        family: format!("{CI_STORAGE_ROW} {named}"),
                        accepted: "refused".to_owned(),
                        committed: "followed".to_owned(),
                    }),
            )
            // `merge_lineage from one step below to any step below` (#10502).
            .chain(standing.merge_lineage_waiting.then(|| PolicyWaiting {
                family: MERGE_LINEAGE_ROW.to_owned(),
                accepted: "one step below".to_owned(),
                committed: "any step below".to_owned(),
            }))
            .collect(),
        refused: standing.refused,
        merge_lineage_refused: standing.said.merge_lineage_refused,
        merge_lineage: if standing.merge_lineage_waiting {
            MergeLineageState::Waiting
        } else if standing.runs.merge_lineage() {
            MergeLineageState::On
        } else {
            MergeLineageState::Off
        },
        merges_accepted: standing.runs.merges_opted_in(),
        lineage_allowed: standing.runs.lineage(),
        lineage_locked: standing.lineage_locked,
        merges_queued: None,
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
        digest: standing.digest,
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
