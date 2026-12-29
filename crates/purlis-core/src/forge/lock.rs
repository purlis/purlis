// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The lock state of a repo** (#7207, restated under ADR 0128): a pure function from what the
//! forge recorded about a repo's rulesets and protection to one [`Lock`], with no forge I/O.
//! GitHub's reads fill [`Facts`] in `forge/github/lock.rs` ([`super::Forge::lock_facts_for`],
//! G6a). The last read of each repo is kept in [`cache`], and the gaps the person accepted in
//! [`accepted`] (G7).
//!
//! **Who acts.** Under ADR 0128 a chat holds no token: the forge route acts with the person's own
//! sign-in, for the chat's recorded repos only. So the lock answers what the forge itself still
//! stops **for that sign-in** on the protected refs, and every [`Lock`] names it
//! ([`Lock::who_acts`]). Where the sign-in can bypass, the forge is no boundary for a chat, and
//! the state says so with [`Gap::PersonCanBypass`]: the route's allowlist and the person's press
//! are the boundary there.
//!
//! **The refs.** The default branch, every branch that publishes (a merge in effect), and every
//! tag. A ref is locked when an *active* ruleset that restricts it targets it and does not
//! exclude it: one that restricts its updates and deletions, and, for a tag or a branch other
//! than the default, its creations too ([`RefRules`]). Rulesets of the repository and of its
//! organization layer: every one that touches a ref is read, and a bypass actor on any of them
//! is named. Classic branch protection is read for its bypassers only; it locks nothing here,
//! since the lock is the rulesets (`docs/research/forge-credential-lock.md`, section 8).
//!
//! **The CI route** (#7214): where a forge's reader reads it ([`CiRoute`], GitLab's), a variable
//! that is not protected and a runner that takes jobs from any ref are gaps like any other: a
//! pipeline on a branch a chat pushes reaches them.
//!
//! **Residuals** the lock does not close ([`RESIDUALS`], and those of what was read) are
//! information, accepted by default, and never move the state.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

/// The person's sign-in, as the forge route acts with it.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct SignIn {
    /// The forge's login for the person, shown only.
    pub login: String,
    /// The forge's own id of the person's user: what a bypass list names the person by
    /// (#9449). Another user can carry the person's login (renamed, or a login given up and
    /// taken), never the id.
    pub id: u64,
}

/// **What the forge recorded about one repo**, as the person's sign-in read it.
///
/// A reader that meets an enforcement, an actor type or a bypass mode these types do not name
/// fills [`Facts::read`] with `Err`, never with the nearest variant: a lock read from a guess
/// could read locked where the forge is not.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Facts {
    /// `owner/name`.
    pub repo: String,
    /// Who acts for a chat on this repo: the person's sign-in, through the route.
    pub who_acts: SignIn,
    /// The rulesets and protection, or why they could not be read (no admin, a missing scope, the
    /// forge did not answer).
    pub read: Result<Protection, String>,
    /// **Whether `read`'s failure may pass by itself** ([`ForgeError::passing`], #9491): the
    /// forge did not answer, or failed on its own side. Never set where the lock was read.
    ///
    /// [`ForgeError::passing`]: crate::forge::ForgeError::passing
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub passing: bool,
}

impl Facts {
    /// The forge's own id of the repo, where it was read: what binds the person's acceptances to
    /// this repo, and not to another later made at the same path ([`accepted`]).
    pub fn repo_id(&self) -> Option<u64> {
        self.read.as_ref().ok().map(|protection| protection.repo_id)
    }

    /// **Whether the sign-in can bypass a rule that requires checks on `branch`** (#10785), where
    /// the lock was read for it: a ruleset of required checks, or classic protection that is not
    /// enforced for admins where it is one. The forge then takes a merge of the sign-in's whatever
    /// app posted a check. `None` where the lock was not read, and where the forge did not say of
    /// one such ruleset and no other can be bypassed.
    pub fn skips_checks(&self, branch: &str) -> Option<bool> {
        let protection = self.read.as_ref().ok()?;
        let not_enforced = protection.classic.iter().any(|classic| {
            classic.branch == branch
                && classic.bypass.iter().any(|one| {
                    one.list == ClassicList::AdminsNotEnforced
                        && is_person(&one.actor, &self.who_acts)
                })
        });
        let names = |branches: &[String]| branches.iter().any(|one| one == branch);
        if not_enforced || names(&protection.checks_bypassed) {
            return Some(true);
        }
        (!names(&protection.checks_bypass_unsaid)).then_some(false)
    }
}

/// The rulesets and protection of a repo, and the refs the lock must cover.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Protection {
    /// The forge's own id of the repo (GitHub's repository id, GitLab's project id), which stays
    /// with it through a rename and is never given to another.
    pub repo_id: u64,
    pub default_branch: String,
    /// The branches that publish (nightly, dev, gh-pages, a release branch), by name.
    pub publishing_branches: Vec<String>,
    /// Every ruleset that applies, the organization's included.
    pub rulesets: Vec<Ruleset>,
    /// Classic branch protection, one entry per protected branch.
    pub classic: Vec<ClassicProtection>,
    /// The forge's own answer to "can this sign-in bypass" (GitHub's `current_user_can_bypass`
    /// other than `never`), where it gave one.
    pub sign_in_can_bypass: Option<bool>,
    /// **The branches, of those the lock is read for, whose rulesets of required checks the sign-in
    /// can bypass** (#10785), by GitHub's `current_user_can_bypass`. Apart from
    /// `sign_in_can_bypass`, which is of the rulesets that lock a ref alone: required checks are
    /// often a ruleset of their own. It raises no gap; [`Facts::skips_checks`] reads it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks_bypassed: Vec<String>,
    /// **The branches, of those the lock is read for, with a ruleset of required checks of which
    /// the forge did not say whether the sign-in can bypass it** (#10785): GitHub's
    /// `current_user_can_bypass` was null or missing. Unknown, and never "cannot".
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks_bypass_unsaid: Vec<String>,
    /// **The CI route** (#7214): what a pipeline on a branch a chat pushes reaches, where this
    /// forge's reader reads it (GitLab's). `None` where it is not read (GitHub's reader today).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ci: Option<CiRoute>,
    /// **Every protection rule read names roles only** (#7214): GitLab's rules name no user and
    /// no group, as on GitLab Free, where a rule can name roles alone. Shown as a residual
    /// ([`Residual::RulesNameRolesOnly`]); it moves no state, since the Maintainer role's own
    /// gap already does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub roles_only: bool,
    /// **The group whose protected branch rules are not read** (#9436): a GitLab project in a
    /// group may answer to rules its group sets (Premium), which its own list of protected
    /// branches may leave out, and which may let others push where the project's rules do not.
    /// The lock does not read them, so it names the gap ([`Gap::GroupBranchRulesUnread`]).
    /// `None` for a project of a user's own, and wherever a forge has no such rules (GitHub's
    /// organization rulesets are read as rulesets).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub unread_group_rules: Option<Named>,
    /// **Tags are covered by a rule whose `*` may stop at a `/`** (#10046): GitLab's `*` tag
    /// rule names every tag only if its `*` runs past a `/`, which GitLab documents and no
    /// answer recorded from a GitLab shows, so a tag holding a `/` (`release/v1`) may be open
    /// where the rule reads as covering every tag. The lock names the gap
    /// ([`Gap::NestedTagsUnconfirmed`]). `false` wherever a forge's rule says what it covers.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub nested_tags_unconfirmed: bool,
}

/// **What a pipeline on a chat's branch reaches** (#7214, `docs/research/gitlab-ci-route.md`):
/// a branch a chat pushes is unprotected, so its pipeline gets every variable that is not
/// protected and runs on every runner that takes jobs from unprotected refs.
///
/// "Protected" closes a variable or a runner only while a chat cannot make a protected ref: a
/// protected branch rule that names more than the branches the lock covers
/// ([`CiRoute::protected_patterns`]) is a way to one, and so a way to the protected variables
/// and runners too.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiRoute {
    /// Whether the project runs pipelines at all. Off, the route is closed and nothing else here
    /// was read.
    pub on: bool,
    /// Whether a job's token may push to this repository (GitLab's
    /// `ci_push_repository_for_job_token_allowed`, row 8): a job on a chat's branch then pushes
    /// as the person, past the proxy's ref rules.
    pub job_token_pushes: bool,
    /// The project's own CI/CD variables that are not protected, by key and environment scope:
    /// a value is never read.
    pub unprotected_variables: Vec<CiVariable>,
    /// The project's and its groups' runners, each with what it takes jobs from. The instance's
    /// shared runners are not among them ([`Residual::CiInstanceUnread`]).
    pub runners: Vec<CiRunner>,
    /// The group the project is in, by its id and full path, whose variables (and those of the
    /// groups above it) a pipeline gets and the lock does not read; `None` for a project of a
    /// user's own.
    pub group: Option<Named>,
    /// The protected branch rules a branch other than the ones the lock covers can match (a
    /// wildcard, or another branch's name): a branch a chat makes under one is protected, so its
    /// pipelines, a merge request's from it included, get the protected variables and runners.
    /// The proxy refuses a chat's new branch only on its own list, which does not know the
    /// forge's patterns (#9296).
    pub protected_patterns: Vec<ProtectedPattern>,
}

/// A protected branch rule by the forge's id and its pattern, both its identity: a rule whose
/// pattern changes reads open again.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct ProtectedPattern {
    pub id: u64,
    pub pattern: String,
}

/// A CI/CD variable, by what names it: its key and its environment scope (`*` for every one).
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct CiVariable {
    pub key: String,
    pub environment_scope: String,
}

/// A runner the project's pipelines can run on, by the forge's id, and which refs it takes jobs
/// from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CiRunner {
    pub runner: Named,
    pub takes: RunnerTakes,
}

/// Which refs a runner takes jobs from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RunnerTakes {
    /// Protected refs only (GitLab's `ref_protected`): no job of a chat's branch runs on it.
    ProtectedRefs,
    /// Any ref (GitLab's `not_protected`).
    AnyRef,
    /// The forge did not show it to the sign-in.
    Unread,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Ruleset {
    /// The forge's own id of the ruleset: what a gap names it by ([`RulesetRef`]).
    pub id: RulesetId,
    /// Its name, shown only.
    pub name: String,
    pub level: Level,
    pub target: Target,
    pub enforcement: Enforcement,
    /// Which of the rules that hold a ref still it has. It restricts a ref, and so can lock it,
    /// only with all the rules [`RefRules`] asks for that ref; one without them locks
    /// nothing.
    pub rules: RefRules,
    /// `conditions.ref_name.include`: `~DEFAULT_BRANCH`, `~ALL`, or a full ref pattern
    /// (`refs/heads/release/*`).
    pub include: Vec<String>,
    /// `conditions.ref_name.exclude`.
    pub exclude: Vec<String>,
    /// Its bypass list, or `None` where the forge did not show it to this sign-in (GitHub shows
    /// it only to who can edit the ruleset).
    pub bypass: Option<Vec<Bypass>>,
}

impl Ruleset {
    /// This ruleset as a gap names it.
    pub fn named(&self) -> RulesetRef {
        RulesetRef {
            id: self.id.clone(),
            level: self.level,
            target: self.target,
            name: self.name.clone(),
        }
    }

    /// The refs it covers, as read, with `~DEFAULT_BRANCH` resolved to `default_branch` where
    /// it names it.
    pub fn covers(&self, default_branch: &str) -> Covers {
        let sorted = |patterns: &[String]| {
            let mut patterns = patterns.to_vec();
            patterns.sort();
            patterns.dedup();
            patterns
        };
        let names_the_default =
            |patterns: &[String]| patterns.iter().any(|p| p == "~DEFAULT_BRANCH");
        Covers {
            include: sorted(&self.include),
            exclude: sorted(&self.exclude),
            default_branch: (names_the_default(&self.include) || names_the_default(&self.exclude))
                .then(|| default_branch.to_owned()),
        }
    }
}

/// **Which ruleset, as the forge identifies it.**
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum RulesetId {
    /// The forge's id: GitHub's ruleset id, GitLab's protected branch rule id, a GitLab
    /// protected tag rule's where GitLab answers one.
    Id(u64),
    /// A GitLab protected tag rule that GitLab answered no id for, by its pattern: GitLab's API
    /// names a protected tag rule by its pattern, and holds one rule per pattern.
    Pattern(String),
}

/// **A ruleset as a gap names it**: by the forge's id, its level and its target, which are its
/// identity, and by its name, which is shown only (#9434). Two are equal, and so an acceptance
/// of one covers the other, only where id, level and target all are: a ruleset renamed keeps its
/// acceptances; one deleted and made again under the old name, or an organization's ruleset of a
/// repository ruleset's name, does not.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RulesetRef {
    pub id: RulesetId,
    pub level: Level,
    pub target: Target,
    /// Shown only: no part of what the ref is.
    pub name: String,
}

impl RulesetRef {
    fn identity(&self) -> (&RulesetId, Level, Target) {
        (&self.id, self.level, self.target)
    }
}

impl PartialEq for RulesetRef {
    fn eq(&self, other: &Self) -> bool {
        self.identity() == other.identity()
    }
}

impl Eq for RulesetRef {}

impl PartialOrd for RulesetRef {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for RulesetRef {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.identity().cmp(&other.identity())
    }
}

/// **The refs a ruleset covers, as read**: its include and exclude patterns, each sorted, as a
/// bypass gap carries them, so a ruleset accepted while it covered some refs reads open again
/// once it covers others (#9434). GitLab's reader names the refs a rule matches
/// (`~DEFAULT_BRANCH`, `refs/heads/<branch>`, `~ALL`), so there they are the covered refs the
/// lock reads.
///
/// **The default branch is resolved** (#9449, the steward's ruling of 2026-12-10): where a
/// pattern is `~DEFAULT_BRANCH`, the branch it named when read is carried too, so a ruleset
/// accepted while it covered `main` reads open again once the default branch is another.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Covers {
    pub include: Vec<String>,
    pub exclude: Vec<String>,
    /// The default branch `~DEFAULT_BRANCH` named when read, where a pattern is that; `None`
    /// where none is.
    pub default_branch: Option<String>,
}

/// **The rules of a ruleset that hold the refs it targets still**: restricting their creation,
/// their update (merges included) and their deletion.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefRules {
    pub creation: bool,
    pub update: bool,
    pub deletion: bool,
}

impl RefRules {
    /// Every one of the three.
    pub const ALL: RefRules = RefRules {
        creation: true,
        update: true,
        deletion: true,
    };

    /// Whether these rules restrict a ref, read strictly (`docs/research/forge-credential-lock.md`,
    /// "What the lock closes" and section 8): its updates and its deletions, and, for a tag or a
    /// branch other than the default, its creations too, since such a ref can be made where none
    /// was. The default branch always exists, so creating it is not a way past.
    fn restrict(self, r: &Ref) -> bool {
        self.update && self.deletion && (self.creation || matches!(r, Ref::DefaultBranch(_)))
    }

    /// Whether these rules, in a ruleset targeting `target`, restrict any ref it could target,
    /// by the same reading as [`RefRules::restrict`]: a branch ruleset restricts at least the
    /// default branch, a tag ruleset the tags. One that restricts none locks nothing, so whether
    /// the sign-in can bypass it says nothing about the lock.
    pub fn restricts_some_ref(self, target: Target) -> bool {
        self.restrict(&match target {
            Target::Branch => Ref::DefaultBranch(""),
            Target::Tag => Ref::Tags,
        })
    }
}

/// Where a ruleset was set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Level {
    Repository,
    Organization,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Target {
    Branch,
    Tag,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Enforcement {
    Active,
    Evaluate,
    Disabled,
}

/// One entry of a bypass list.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Bypass {
    pub actor: Actor,
    pub mode: BypassMode,
}

/// Who a bypass list names.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Actor {
    /// A user, by the forge's id, with the login for showing where the forge gave one (GitHub's
    /// classic protection, the person), else `user 42`. The person is the user whose id is the
    /// sign-in's ([`SignIn::id`]), whatever its name.
    User(Named),
    /// A team (GitHub) or a group (GitLab), by the forge's id.
    Team(Named),
    /// A GitHub App, by the forge's id.
    Integration(Named),
    /// A deploy key, by the forge's id (GitLab's access level entry names one).
    DeployKey(u64),
    /// **Every deploy key of the repo**, as GitHub's bypass entry names them, carried as the
    /// sorted ids of the keys that can write when read (#9449): a key added later is a new gap,
    /// not one the person already accepted. Where the keys cannot be read, the lock cannot be.
    EveryDeployKey(Vec<u64>),
    OrganizationAdmin,
    /// A repository role (built in or custom), by name.
    RepositoryRole(String),
}

/// **A user, a team or an app as a bypass list names it**: by the forge's id, which is its
/// identity, and by a name, shown only (#9434). A team renamed keeps the person's acceptance;
/// another team made under an old team's name does not.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Named {
    pub id: u64,
    /// Shown only: the forge's slug or name where it gave one, else the kind and id (`team 7`).
    pub name: String,
}

impl PartialEq for Named {
    fn eq(&self, other: &Self) -> bool {
        self.id == other.id
    }
}

impl Eq for Named {}

impl PartialOrd for Named {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Named {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.id.cmp(&other.id)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum BypassMode {
    Always,
    /// Only by merging a pull request.
    PullRequest,
    /// No rule applies at all, and nothing is audited.
    Exempt,
}

/// Classic branch protection of one branch.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassicProtection {
    pub branch: String,
    /// Who it lets bypass, and by which of its lists.
    pub bypass: Vec<ClassicBypass>,
}

/// One actor classic protection lets past, and the list that names it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassicBypass {
    pub list: ClassicList,
    pub actor: Actor,
}

/// **Which list of classic protection names an actor** (#9449): each lets it past another way,
/// so an acceptance of an actor on one list does not cover it added to another.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ClassicList {
    /// The pull request review bypass allowances.
    PullRequestAllowance,
    /// The actors push restrictions allow.
    PushRestriction,
    /// The repository's admins, where protection is not enforced for them.
    AdminsNotEnforced,
}

/// **A named way past the lock.** Only [`Gap::PersonCanBypass`] is accepted by default; any other
/// leaves the repo not locked until the person accepts it.
///
/// **A gap is its identity** (#9434): an acceptance covers a gap only where the two are equal.
/// A ruleset is named by the forge's id, level and target ([`RulesetRef`]), a team or an app by
/// the forge's id ([`Named`]), and a gap that names no ref carries the refs its ruleset covers
/// ([`Covers`]). Names are carried for showing, and are no part of the identity.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Gap {
    /// The person's sign-in, which the route acts with, can bypass on a protected ref. The forge
    /// is then no boundary for a chat: the route's allowlist and the person's press are
    /// ([`Gap::boundary`]).
    PersonCanBypass,
    /// A ruleset that would lock a protected ref is not active (disabled, or evaluate only), and
    /// the ref it leaves uncovered.
    NotEnforced {
        ruleset: RulesetRef,
        enforcement: Enforcement,
        uncovered: ProtectedRef,
    },
    /// A ruleset that targets a protected ref excludes it, and the ref it leaves uncovered.
    ExcludedRef {
        ruleset: RulesetRef,
        pattern: String,
        uncovered: ProtectedRef,
    },
    /// A bypass list names someone other than the person, with the mode it bypasses by, and the
    /// refs the ruleset covers.
    OtherBypassActor {
        ruleset: RulesetRef,
        covers: Covers,
        actor: Actor,
        mode: BypassMode,
    },
    /// A bypass actor with mode `exempt`: no rule applies to it and nothing is audited.
    ExemptBypass {
        ruleset: RulesetRef,
        covers: Covers,
        actor: Actor,
    },
    /// The default branch is targeted by no active ruleset that restricts it.
    DefaultBranchNotLocked { branch: String },
    /// A publishing branch is outside every active ruleset's pattern.
    PublishingBranchOutside { branch: String },
    /// Tags are not all targeted by an active ruleset that restricts them.
    TagsNotLocked,
    /// Classic branch protection lets someone other than the person bypass, by the list that
    /// names them.
    ClassicProtectionBypass {
        branch: String,
        list: ClassicList,
        actor: Actor,
    },
    /// An organization ruleset layers on a protected ref, and its bypass list was not shown.
    OrganizationRulesetUnread { ruleset: RulesetRef, covers: Covers },
    /// A CI/CD variable that is not protected: a pipeline on any branch a chat pushes reads it.
    CiVariableUnprotected { variable: CiVariable },
    /// A runner that takes jobs from any ref: a pipeline on a chat's branch runs on it.
    CiRunnerUnprotected { runner: Named },
    /// A runner whose protection the forge did not show to the sign-in: read as one that may
    /// take a chat's jobs, never as one that does not.
    CiRunnerUnread { runner: Named },
    /// A job's token may push to the repository: a job on a chat's branch pushes as the person,
    /// past the proxy's ref rules, as far as the person's own rights allow.
    CiJobTokenPushes,
    /// The project is in a group, whose variables and those of the groups above it a pipeline
    /// gets: the lock does not read them, so it cannot say none is unprotected.
    CiGroupVariablesUnread { group: Named },
    /// A protected branch rule a branch a chat makes can match: such a branch is protected, so
    /// its pipelines get the protected variables and runners.
    CiProtectedBranchPattern { rule: ProtectedPattern },
    /// The project is in a group, whose protected branch rules (or those of a group above it)
    /// may apply to its branches: the lock does not read them, so it cannot say none lets
    /// someone else push (#9436).
    GroupBranchRulesUnread { group: Named },
    /// The rule that covers every tag may not cover a tag holding a `/`: whether GitLab's `*`
    /// runs past one is unconfirmed (#10046).
    NestedTagsUnconfirmed,
}

/// A ref the lock must cover, as a gap names it: a branch by name, or every tag.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ProtectedRef {
    Branch(String),
    Tags,
}

/// What stands where the forge does not: named with [`Gap::PersonCanBypass`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Boundary {
    /// The route's allowlist, and the person's press for a merge, a release or a CI-file push.
    RouteAllowlistAndPress,
}

impl Gap {
    /// Whether the person need not accept it: only that the person can bypass, which ADR 0128
    /// makes the design.
    pub fn accepted_by_default(&self) -> bool {
        matches!(self, Gap::PersonCanBypass)
    }

    /// What is the boundary for a chat where this gap stands, if not the forge.
    pub fn boundary(&self) -> Option<Boundary> {
        matches!(self, Gap::PersonCanBypass).then_some(Boundary::RouteAllowlistAndPress)
    }

    /// Whether this gap leaves the branch `branch` uncovered: no active ruleset that restricts
    /// it targets it without excluding it. A bypass gap leaves no branch uncovered; it names who
    /// gets past a ruleset that does cover it.
    pub fn leaves_uncovered(&self, branch: &str) -> bool {
        match self {
            Gap::DefaultBranchNotLocked { branch: b }
            | Gap::PublishingBranchOutside { branch: b } => b == branch,
            Gap::NotEnforced {
                uncovered: ProtectedRef::Branch(b),
                ..
            }
            | Gap::ExcludedRef {
                uncovered: ProtectedRef::Branch(b),
                ..
            } => b == branch,
            _ => false,
        }
    }
}

/// **What the lock does not close** (slice 0), shown as information, accepted by default.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Residual {
    /// A published release can be deleted, its tag surviving (R5b).
    ReleaseDelete,
    /// A draft release can be made on an existing tag (R3).
    DraftOnExistingTag,
    /// A published release's notes can be edited (R6).
    ReleaseNotesEdit,
    /// A chat can enable auto-merge on a pull request itself (A1): harmless while the person
    /// bypasses only by `pull_request` (A1-merge, B3-person), so listed as information.
    AutoMergeEnable,
    /// `repository_dispatch` can start a workflow (D1).
    RepositoryDispatch,
    /// A pull request's base can be retargeted onto a protected branch; it still cannot be
    /// merged by the chat (P8). A chat's forge route refuses it while a merge ask waits on the
    /// request (#9444), so the person's press never merges into a base they were not asked of.
    RetargetBase,
    /// Every protection rule names roles only (GitLab Free names no user or group in a rule), so
    /// every Maintainer is past them, and no rule can name the person alone (#7214).
    RulesNameRolesOnly,
    /// A pipeline on a chat's branch gets a job token that acts as the person, within the
    /// forge's own list of what a job token may do (`docs/research/gitlab-ci-route.md`, row 11).
    /// Within the project only turning CI/CD off closes it, and only turning off its push
    /// ([`Gap::CiJobTokenPushes`]) narrows it. A tag it makes under a protected tag rule the
    /// person may create under is a protected ref, whose pipeline gets the protected variables
    /// and runners.
    ///
    /// The same token reaches more than the repository, none of it closed by "protected": the
    /// project's Secure Files, GitLab-kept Terraform state, pushes to the container and package
    /// registries, a release (which makes its tag where none exists), and OIDC `id_tokens`,
    /// which a cloud trust policy that does not pin a protected ref honours from a chat's branch
    /// (`docs/research/gitlab-ci-route.md`, section 4).
    CiJobTokenActsAsPerson,
    /// The variables the instance hands down and the instance's shared runners are not read
    /// (rows 4 and 6). A group's variables are a gap ([`Gap::CiGroupVariablesUnread`]).
    CiInstanceUnread,
    /// The forge's CI route is not read at all (GitHub's reader): which secrets and runners a
    /// workflow on a chat's branch reaches is not part of this lock.
    CiRouteUnread,
}

/// Every residual, the same for every repo the lock reads.
pub const RESIDUALS: [Residual; 6] = [
    Residual::ReleaseDelete,
    Residual::DraftOnExistingTag,
    Residual::ReleaseNotesEdit,
    Residual::AutoMergeEnable,
    Residual::RepositoryDispatch,
    Residual::RetargetBase,
];

/// **One repo's lock**: its state, and who acts for a chat there.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lock {
    pub repo: String,
    pub who_acts: SignIn,
    pub state: LockState,
    /// [`RESIDUALS`], and those of what was read ([`residuals_of`]).
    residuals: Vec<Residual>,
}

impl Lock {
    /// The residuals shown beside the state: information, never a failure.
    pub fn residuals(&self) -> &[Residual] {
        &self.residuals
    }
}

/// **The residuals of a repo's protection**: [`RESIDUALS`], and, where its forge says so, that
/// its rules name roles only and what a pipeline on a chat's branch still reaches, or, where its
/// reader does not read the CI route, that it is not read.
fn residuals_of(protection: Option<&Protection>) -> Vec<Residual> {
    let mut residuals = RESIDUALS.to_vec();
    if let Some(protection) = protection {
        if protection.roles_only {
            residuals.push(Residual::RulesNameRolesOnly);
        }
        match &protection.ci {
            None => residuals.push(Residual::CiRouteUnread),
            Some(ci) if ci.on => {
                residuals.push(Residual::CiJobTokenActsAsPerson);
                residuals.push(Residual::CiInstanceUnread);
            }
            Some(_) => {}
        }
    }
    residuals
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum LockState {
    /// No gap.
    Locked,
    /// Gaps, each accepted (by default, or by the person).
    LockedExcept { accepted: Vec<Gap> },
    /// At least one gap not accepted.
    NotLocked { open: Vec<Gap>, accepted: Vec<Gap> },
    /// The rulesets or their bypass lists could not be read, and why.
    CannotRead(String),
}

/// **The lock state of one repo**, from its recorded facts and the gaps the person accepted for
/// it.
pub fn read(facts: &Facts, accepted: &[Gap]) -> Lock {
    let state = match &facts.read {
        Err(why) => LockState::CannotRead(why.clone()),
        Ok(protection) => match gaps(protection, &facts.who_acts) {
            Err(why) => LockState::CannotRead(why),
            Ok(gaps) => state_of(gaps, accepted),
        },
    };
    Lock {
        repo: facts.repo.clone(),
        who_acts: facts.who_acts.clone(),
        state,
        residuals: residuals_of(facts.read.as_ref().ok()),
    }
}

/// **Whether the lock covers the branch `branch`** (G6b, design 7.1): what the merge ask shows
/// of a request into it, read by [`read`] and nothing else, so the ask and the lock row never
/// disagree. `Ok(true)` where no gap of the lock leaves it uncovered, `Ok(false)` where one does,
/// and `Err` with the lock's own words where the lock cannot be read, or where `facts` were not
/// read for `branch` (it is neither the default branch nor a publishing one): never covered by a
/// guess.
pub fn covers_branch(facts: &Facts, branch: &str) -> Result<bool, String> {
    let gaps = match read(facts, &[]).state {
        LockState::CannotRead(why) => return Err(why),
        LockState::Locked => Vec::new(),
        LockState::LockedExcept { accepted } => accepted,
        LockState::NotLocked { open, accepted } => open.into_iter().chain(accepted).collect(),
    };
    let read_for = facts.read.as_ref().is_ok_and(|protection| {
        protection.default_branch == branch
            || protection.publishing_branches.iter().any(|b| b == branch)
    });
    if !read_for {
        return Err(format!(
            "the lock of {} was not read for the branch {branch}",
            facts.repo
        ));
    }
    Ok(!gaps.iter().any(|gap| gap.leaves_uncovered(branch)))
}

fn state_of(gaps: BTreeSet<Gap>, accepted: &[Gap]) -> LockState {
    if gaps.is_empty() {
        return LockState::Locked;
    }
    let (accepted, open): (Vec<Gap>, Vec<Gap>) = gaps
        .into_iter()
        .partition(|gap| gap.accepted_by_default() || accepted.contains(gap));
    if open.is_empty() {
        LockState::LockedExcept { accepted }
    } else {
        LockState::NotLocked { open, accepted }
    }
}

/// A ref the lock must cover.
enum Ref<'a> {
    DefaultBranch(&'a str),
    Publishing(&'a str),
    Tags,
}

impl Ref<'_> {
    fn protected(&self) -> ProtectedRef {
        match self {
            Ref::DefaultBranch(branch) | Ref::Publishing(branch) => {
                ProtectedRef::Branch((*branch).to_owned())
            }
            Ref::Tags => ProtectedRef::Tags,
        }
    }

    fn uncovered(&self) -> Gap {
        match self {
            Ref::DefaultBranch(branch) => Gap::DefaultBranchNotLocked {
                branch: (*branch).to_owned(),
            },
            Ref::Publishing(branch) => Gap::PublishingBranchOutside {
                branch: (*branch).to_owned(),
            },
            Ref::Tags => Gap::TagsNotLocked,
        }
    }
}

/// The refs the lock must cover: the default branch, each publishing branch, and the tags.
fn refs(protection: &Protection) -> impl Iterator<Item = Ref<'_>> {
    std::iter::once(Ref::DefaultBranch(&protection.default_branch))
        .chain(
            protection
                .publishing_branches
                .iter()
                // A publishing branch that is the default one is read as the default one, so a
                // read naming it twice says of it what a read naming it once does.
                .filter(|branch| **branch != protection.default_branch)
                .map(|branch| Ref::Publishing(branch)),
        )
        .chain(std::iter::once(Ref::Tags))
}

/// The rulesets that target `r` with the rules that restrict it, and of those the ones that
/// cover it: active, and not excluding it.
fn targeting_and_covering<'p>(
    protection: &'p Protection,
    r: &Ref,
) -> (Vec<&'p Ruleset>, Vec<&'p Ruleset>) {
    let targeting: Vec<&Ruleset> = protection
        .rulesets
        .iter()
        .filter(|ruleset| ruleset.rules.restrict(r) && includes(ruleset, r, protection))
        .collect();
    let covering = targeting
        .iter()
        .copied()
        .filter(|ruleset| {
            ruleset.enforcement == Enforcement::Active
                && excluded_by(ruleset, r, &protection.default_branch).is_none()
        })
        .collect();
    (targeting, covering)
}

/// **Which of `protection`'s rulesets have their bypass list read**, by index: each that covers
/// a ref the lock covers. Only an entry of one of those raises a gap, so only for those does
/// GitHub's reader ask for the deploy keys a deploy key entry names (#9449), and a list of keys
/// it cannot read on a disabled or unrelated ruleset never makes the lock cannot read.
pub(in crate::forge) fn bypass_read(protection: &Protection) -> Vec<bool> {
    let mut read = vec![false; protection.rulesets.len()];
    for r in refs(protection) {
        for ruleset in targeting_and_covering(protection, &r).1 {
            if let Some(at) = protection
                .rulesets
                .iter()
                .position(|one| std::ptr::eq(one, ruleset))
            {
                read[at] = true;
            }
        }
    }
    read
}

/// Every gap of `protection` for `who`, or why it cannot be read.
fn gaps(protection: &Protection, who: &SignIn) -> Result<BTreeSet<Gap>, String> {
    if protection.default_branch.is_empty() {
        return Err("the forge named no default branch".to_owned());
    }
    let mut gaps = BTreeSet::new();
    for r in refs(protection) {
        let (targeting, covering) = targeting_and_covering(protection, &r);
        if covering.is_empty() {
            gaps.insert(why_uncovered(&targeting, &r, &protection.default_branch));
        }
        for ruleset in covering {
            let Some(bypass) = &ruleset.bypass else {
                if ruleset.level == Level::Organization {
                    gaps.insert(Gap::OrganizationRulesetUnread {
                        ruleset: ruleset.named(),
                        covers: ruleset.covers(&protection.default_branch),
                    });
                    continue;
                }
                return Err(format!(
                    "the bypass list of ruleset {} was not shown to {}",
                    ruleset.name, who.login
                ));
            };
            for entry in bypass {
                gaps.insert(bypass_gap(ruleset, entry, who, &protection.default_branch));
            }
        }
    }
    for classic in &protection.classic {
        for ClassicBypass { list, actor } in &classic.bypass {
            gaps.insert(if is_person(actor, who) {
                Gap::PersonCanBypass
            } else {
                Gap::ClassicProtectionBypass {
                    branch: classic.branch.clone(),
                    list: *list,
                    actor: actor.clone(),
                }
            });
        }
    }
    if protection.sign_in_can_bypass == Some(true) {
        gaps.insert(Gap::PersonCanBypass);
    }
    if let Some(group) = &protection.unread_group_rules {
        gaps.insert(Gap::GroupBranchRulesUnread {
            group: group.clone(),
        });
    }
    if protection.nested_tags_unconfirmed {
        gaps.insert(Gap::NestedTagsUnconfirmed);
    }
    if let Some(ci) = protection.ci.as_ref().filter(|ci| ci.on) {
        gaps.extend(
            ci.unprotected_variables
                .iter()
                .map(|variable| Gap::CiVariableUnprotected {
                    variable: variable.clone(),
                }),
        );
        if ci.job_token_pushes {
            gaps.insert(Gap::CiJobTokenPushes);
        }
        if let Some(group) = &ci.group {
            gaps.insert(Gap::CiGroupVariablesUnread {
                group: group.clone(),
            });
        }
        gaps.extend(
            ci.protected_patterns
                .iter()
                .map(|rule| Gap::CiProtectedBranchPattern { rule: rule.clone() }),
        );
        for CiRunner { runner, takes } in &ci.runners {
            let runner = runner.clone();
            match takes {
                RunnerTakes::ProtectedRefs => {}
                RunnerTakes::AnyRef => {
                    gaps.insert(Gap::CiRunnerUnprotected { runner });
                }
                RunnerTakes::Unread => {
                    gaps.insert(Gap::CiRunnerUnread { runner });
                }
            }
        }
    }
    Ok(gaps)
}

/// Why no active ruleset covers `r`: the first that excludes it, else the first not active, else
/// that none targets it.
fn why_uncovered(targeting: &[&Ruleset], r: &Ref, default_branch: &str) -> Gap {
    if let Some(gap) = targeting.iter().find_map(|ruleset| {
        excluded_by(ruleset, r, default_branch).map(|pattern| Gap::ExcludedRef {
            ruleset: ruleset.named(),
            pattern: pattern.to_owned(),
            uncovered: r.protected(),
        })
    }) {
        return gap;
    }
    if let Some(ruleset) = targeting.first() {
        return Gap::NotEnforced {
            ruleset: ruleset.named(),
            enforcement: ruleset.enforcement,
            uncovered: r.protected(),
        };
    }
    r.uncovered()
}

fn bypass_gap(ruleset: &Ruleset, entry: &Bypass, who: &SignIn, default_branch: &str) -> Gap {
    if entry.mode == BypassMode::Exempt {
        Gap::ExemptBypass {
            ruleset: ruleset.named(),
            covers: ruleset.covers(default_branch),
            actor: entry.actor.clone(),
        }
    } else if is_person(&entry.actor, who) {
        Gap::PersonCanBypass
    } else {
        Gap::OtherBypassActor {
            ruleset: ruleset.named(),
            covers: ruleset.covers(default_branch),
            actor: entry.actor.clone(),
            mode: entry.mode,
        }
    }
}

/// Whether `actor` is the person: a user by the sign-in's id, never by a login (#9449).
fn is_person(actor: &Actor, who: &SignIn) -> bool {
    matches!(actor, Actor::User(user) if user.id == who.id)
}

/// Whether `ruleset`'s include list targets `r`.
fn includes(ruleset: &Ruleset, r: &Ref, protection: &Protection) -> bool {
    match (r, ruleset.target) {
        (Ref::Tags, Target::Tag) => ruleset.include.iter().any(|p| covers_every_tag(p)),
        (Ref::DefaultBranch(branch) | Ref::Publishing(branch), Target::Branch) => ruleset
            .include
            .iter()
            .any(|p| branch_matches(p, branch, &protection.default_branch).unwrap_or(false)),
        _ => false,
    }
}

/// The first of `ruleset`'s exclude patterns that takes `r` out of its target. For tags, any
/// exclude does: the lock covers every tag. A pattern that does not parse excludes, so that a
/// pattern purlis misreads never reads as locked.
fn excluded_by<'a>(ruleset: &'a Ruleset, r: &Ref, default_branch: &str) -> Option<&'a str> {
    ruleset
        .exclude
        .iter()
        .find(|p| match r {
            Ref::Tags => true,
            Ref::DefaultBranch(branch) | Ref::Publishing(branch) => {
                branch_matches(p, branch, default_branch).unwrap_or(true)
            }
        })
        .map(String::as_str)
}

/// Whether `ruleset` applies to `branch`. A pattern purlis does not read applies, and excludes
/// nothing: what this answers is whether a bypass of it matters there.
pub(in crate::forge) fn applies_to(ruleset: &Ruleset, branch: &str, default_branch: &str) -> bool {
    let matches = |pattern: &String| branch_matches(pattern, branch, default_branch);
    ruleset.target == Target::Branch
        && ruleset.enforcement == Enforcement::Active
        && ruleset.include.iter().any(|p| matches(p).unwrap_or(true))
        && !ruleset.exclude.iter().any(|p| matches(p).unwrap_or(false))
}

/// [`applies_to`], or `None` where a pattern purlis does not read could change the answer.
pub(in crate::forge) fn known_to_apply(
    ruleset: &Ruleset,
    branch: &str,
    default_branch: &str,
) -> Option<bool> {
    if ruleset.target != Target::Branch || ruleset.enforcement != Enforcement::Active {
        return Some(false);
    }
    let one_matches = |patterns: &[String]| {
        let read: Vec<Option<bool>> = patterns
            .iter()
            .map(|pattern| branch_matches(pattern, branch, default_branch))
            .collect();
        if read.contains(&Some(true)) {
            return Some(true);
        }
        (!read.contains(&None)).then_some(false)
    };
    match (one_matches(&ruleset.include), one_matches(&ruleset.exclude)) {
        (Some(false), _) | (_, Some(true)) => Some(false),
        (Some(true), Some(false)) => Some(true),
        _ => None,
    }
}

/// Whether an include pattern of a tag ruleset targets every tag, at any depth: `refs/tags/*` and
/// `refs/tags/**` stop at the first `/`, so they miss `refs/tags/a/b`.
fn covers_every_tag(pattern: &str) -> bool {
    matches!(pattern, "~ALL" | "refs/tags/**/*")
}

/// Whether a ruleset's ref pattern matches the branch `branch`, read as GitHub reads it: Ruby's
/// `File.fnmatch(pattern, "refs/heads/<branch>", File::FNM_PATHNAME)`, against the full ref.
/// `None` where the pattern does not parse, or uses syntax the `glob` crate reads otherwise than
/// Ruby (a backslash escape, a `[^…]` negation, a `]` opening a class); each caller decides
/// which way that fails.
fn branch_matches(pattern: &str, branch: &str, default_branch: &str) -> Option<bool> {
    match pattern {
        "~ALL" => Some(true),
        "~DEFAULT_BRANCH" => Some(branch == default_branch),
        // No branch ref ends in `/`, so Ruby matches none, where `glob` reads a trailing `**/`
        // as every ref under its prefix.
        _ if pattern.ends_with('/') => Some(false),
        // Ruby escapes with `\` and negates with `[^`, and reads `[]` as a class holding `]`;
        // `glob` reads all three literally. Not read at all, rather than read wrong.
        _ if pattern.contains('\\') || pattern.contains("[^") || pattern.contains("[]") => None,
        _ => {
            let options = glob::MatchOptions {
                case_sensitive: true,
                require_literal_separator: true,
                require_literal_leading_dot: false,
            };
            let pattern = glob::Pattern::new(&as_glob(pattern)).ok()?;
            Some(pattern.matches_with(&format!("refs/heads/{branch}"), options))
        }
    }
}

/// A ref pattern in the `glob` crate's syntax. Under `FNM_PATHNAME`, `*` stops at a `/`, and `**/`
/// opening a segment matches zero or more whole directories, as a whole-component `**` does in
/// `glob`. Any other run of stars (`**` inside a segment or at its end, `***/`) is one `*`.
fn as_glob(pattern: &str) -> String {
    let mut glob = String::with_capacity(pattern.len());
    let mut rest = pattern;
    let mut opens_segment = true;
    while let Some(c) = rest.chars().next() {
        if c != '*' {
            glob.push(c);
            rest = &rest[c.len_utf8()..];
            opens_segment = c == '/';
            continue;
        }
        let stars = rest.len() - rest.trim_start_matches('*').len();
        if opens_segment && stars == 2 && rest[2..].starts_with('/') {
            glob.push_str("**/");
            rest = &rest[3..];
        } else {
            glob.push('*');
            rest = &rest[stars..];
            opens_segment = false;
        }
    }
    glob
}

pub mod accepted;
pub mod cache;
mod stored;
pub mod warned;

#[cfg(test)]
mod tests;
