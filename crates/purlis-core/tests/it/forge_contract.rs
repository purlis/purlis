// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! The forge contract suite: every method of the forge seam's areas, run once per forge
//! against recorded exchanges (ADR 0070 §7, the recorded run; FG-3), and nightly against a real
//! forge (the live run; FG-4).
//!
//! Each case is written **once**, as a function of the forge, and [`contract!`] instantiates it
//! for GitHub and for GitLab. The two forges' recordings, under `tests/forge_contract/<forge>/`,
//! describe the same scene in each forge's own words, so a case asserts one neutral answer for
//! both. A request a backend sends that nobody recorded fails the case, and so does a recorded
//! exchange nobody asked for.
//!
//! **Where the answers come from.** Each recording names its source. Today they are taken from
//! each forge's own API documentation (GitHub REST `2022-11-28` and its GraphQL schema; the
//! GitLab 19.4 REST docs), not captured from a live forge: no account is signed in where this
//! suite was written. A PR that moves a recording says which contract moved and why (ADR 0046).
//!
//! **The live run** (`live.rs`) is the same cases, through the same seam, over the native
//! transport to a real github.com repo and a real gitlab.com repo the operator provisioned. A
//! case names what it asks about through a [`Scene`] rather than a literal, so the recorded
//! scene and the live fixture both answer it. It is ignored in a plain `cargo test`;
//! `.github/workflows/forge-live.yml` runs it nightly. A case it cannot run is listed in
//! [`NOT_LIVE`] with its reason and ticket, and says so when it is asked, never silently.
//!
//! **Parity is checked, not trusted.** `every_method_of_the_seam_has_a_case_on_both_forges`
//! reads the area traits out of `src/forge/backend.rs` and fails when a method has no case here
//! or a case has no recording for one forge.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use purlis_core::forge::backend::{
    About, BranchRules, Issues, NewWorkItem, PushProtection, Visibility,
};
use purlis_core::forge::checks::{Annotation, Checks, Ci, EachCheck, FailedCheck};
use purlis_core::forge::pr::Asking;
use purlis_core::forge::pr::{
    AutoMerge, Closed, Gate, MergeAs, MergedAt, Opened, Pinned, Polled, Pr, Ready, Request, State,
};
use purlis_core::forge::recorded::Recorded;
use purlis_core::forge::{
    Caller, Capability, Failure, Forge, ForgeBackend, ForgeError, ForgeRef, Fork, ForkPlace, Kind,
    MadeRepo, NewRepo, Owner, OwnerKind, Reach, RepoOwner, Support,
};
use purlis_core::work;
use serde_json::{Value, json};

#[path = "../forge_contract/list.rs"]
mod list;
#[path = "../forge_contract/live.rs"]
mod live;
mod lock;
#[path = "../forge_contract/native.rs"]
mod native;
#[path = "../forge_contract/scene.rs"]
mod scene;
#[path = "../forge_contract/update.rs"]
mod update;

use scene::{MERGE, SAVE, SHA, Scene};

/// The repo GitLab's closed-list page was recorded from, and a request merged in it (R-601).
const GITLAB_PAGE: (&str, u64) = ("gitlab-org/cli", 4586);

/// Every case, by the seam method it covers. The parity test compares this with the traits.
pub(crate) const CASES: &[&str] = &[
    "owned",
    "about",
    "reachable",
    "top_level",
    "open_or_update",
    "open_draft",
    "state",
    "body",
    "head",
    "landing_at",
    "ruleset_protects",
    "forge_protects_branch",
    "required_checks",
    "lock_facts",
    "base_rules",
    "reviews",
    "changes",
    "commits_between",
    "set_body",
    "by_head",
    "request_auto_merge",
    "merge_when_ready",
    "lands_through_queue",
    "merge_at",
    "enqueue_at",
    "checks_at",
    "annotations",
    "open_on_branch",
    "ci_word",
    "support",
    "create",
    "read",
    "update",
    "search",
    "add_comment",
    "milestone_progress",
    "list",
    "owners_to_create_under",
    "create_repo",
    "delete_created_repo",
    "keep_images",
    "comment",
    "fork_for",
    "make_fork",
    "open_draft_from_fork",
    "by_head_from_fork",
    "recently_closed",
    "open_mergeability",
    "ci_at",
];

/// The cases the live run does not run on a forge, each with why and the ticket that will run
/// it (ADR 0070 §7, as amended: per forge, a reason and a ticket per row). On GitHub it is eight,
/// on GitLab nine.
/// A case part a forge's paid tier alone holds is in [`UNVERIFIED_TIER`] and never counts as
/// tested.
const NOT_LIVE: &[(&str, Kind, &str)] = &[
    (
        "read",
        Kind::GitHub,
        "it needs a fixture issue with a type, a parent, a child, a blocker, a closing request \
         and a board with a status and an iteration (#8841)",
    ),
    (
        "search",
        Kind::GitHub,
        "a forge's search index answers a fixture's issues only once it has indexed them, and in \
         its own order; it needs fixture issues indexed under fixed words (#8841)",
    ),
    (
        "create_repo",
        Kind::GitHub,
        "it makes a repo on the fixture owner, which a token that cannot delete one may not; it \
         runs against the fake (#8845)",
    ),
    (
        "delete_created_repo",
        Kind::GitHub,
        "it deletes the repo a run made, which needs a token with admin and delete rights; it \
         runs against the fake (#8845)",
    ),
    (
        "make_fork",
        Kind::GitHub,
        "it makes a fork on the fixture account each run, which a token that cannot delete it \
         may not; it runs against the fake (#8845)",
    ),
    (
        "open_draft_from_fork",
        Kind::GitHub,
        "each run would leave one more draft from a fork the account does not have; it runs \
         against the fake (#8845)",
    ),
    (
        "enqueue_at",
        Kind::GitLab,
        "a merge train is Premium, and the GitLab group holds no `queue` to make a per-run \
         request in (#8842)",
    ),
    (
        "annotations",
        Kind::GitLab,
        "it needs a failed pipeline job on the GitLab fixture (#8842)",
    ),
    (
        "read",
        Kind::GitLab,
        "it needs a fixture issue with a type, a parent, a child, a blocker, a closing request \
         and a board with a status and an iteration, on the GitLab fixture (#8842, #8841)",
    ),
    (
        "search",
        Kind::GitLab,
        "a forge's search index answers a fixture's issues only once it has indexed them; it \
         needs the GitLab fixture (#8842, #8841)",
    ),
    (
        "create_repo",
        Kind::GitLab,
        "it makes a repo on the fixture owner, which a token that cannot delete one may not; it \
         runs against the fake (#8845)",
    ),
    (
        "delete_created_repo",
        Kind::GitLab,
        "it deletes the repo a run made, which needs a token with delete rights; it runs \
         against the fake (#8845)",
    ),
    (
        "make_fork",
        Kind::GitLab,
        "it makes a fork on the fixture account each run, which a token that cannot delete it \
         may not; it runs against the fake (#8845)",
    ),
    (
        "open_draft_from_fork",
        Kind::GitLab,
        "each run would leave one more draft from a fork the account does not have; it runs \
         against the fake (#8845)",
    ),
    (
        "update",
        Kind::GitHub,
        "it changes a fixture issue's title, body, state, labels and milestone, which needs an \
         issue and a milestone made per run and put back after it (#8841)",
    ),
    (
        "lock_facts",
        Kind::GitHub,
        "its rulesets are hand-written from GitHub's documented shape, and the fixture has no \
         ruleset set up for the lock to read (#8842)",
    ),
    (
        "lock_facts",
        Kind::GitLab,
        "its recording is hand-written from GitLab's documented shape, and the GitLab fixture \
         that would check it is not provisioned yet (#8842)",
    ),
    (
        "base_rules",
        Kind::GitHub,
        "it reads the lock, whose rulesets the fixture has not set up (#8842)",
    ),
    (
        "base_rules",
        Kind::GitLab,
        "it reads the lock, whose GitLab fixture is not provisioned yet (#8842)",
    ),
];

/// The parts of a case that only a forge's paid tier can run, each with why and the ticket. They
/// are never counted as tested (spec §7, "GitLab, free tier only").
const UNVERIFIED_TIER: &[(&str, Kind, &str)] = &[
    (
        "enqueue_at",
        Kind::GitLab,
        "a merge train is Premium; the free tier cannot answer it (#8842)",
    ),
    (
        "read",
        Kind::GitLab,
        "epics, iterations, board status and work-item status are Premium (#8842)",
    ),
];

/// Why the live run leaves `case` out on `kind`, if it does.
fn not_live(kind: Kind, case: &str) -> Option<&'static str> {
    NOT_LIVE
        .iter()
        .find(|(c, k, _)| *c == case && *k == kind)
        .map(|(_, _, why)| *why)
}

fn recordings() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/forge_contract")
}

/// How a case's requests are answered.
#[derive(Clone, Copy)]
pub enum How {
    /// Through the recorded transport, as a CLI call's reply.
    Recorded,
    /// Through the native transport, over HTTP, against a server that answers the same
    /// recording (`native.rs`), on the forge's own instance: github.com or gitlab.com.
    Native,
    /// As `Native`, on a self-managed instance: a GitHub Enterprise Server or a self-managed
    /// GitLab, at `forge.example.com`.
    SelfManaged,
    /// Through the native transport to a real forge, about the fixture provisioned there
    /// (`live.rs`).
    Live,
}

/// A backend over a case's recording or a live forge, the caller to ask as, the scene to ask
/// about, and the check that every recorded exchange was asked for.
pub struct Over {
    pub backend: Box<dyn ForgeBackend>,
    pub caller: Caller,
    /// The instance the backend is on.
    pub host: String,
    pub scene: Scene,
    check: Box<dyn Fn()>,
    /// Closes every open issue the `create` case opened, by the forge's own listing, and answers
    /// their numbers: on a live forge, so the fixture keeps no backlog. Nothing on a recording.
    /// Given the number of the issue the case just made, it waits, bounded, for the forge's
    /// listing to name it ([`live::PAUSES`]).
    sweep: Box<Sweep>,
    /// One REST `GET` of the forge, as the harness's own read of what a case did (not the
    /// backend's): an error on a recording.
    peek: Box<Peek>,
    /// What runs when the case ends, however it ends: on a live forge it closes the case's own
    /// request and deletes its branches, then sweeps what earlier runs left ([`live::Finally`]).
    _finally: Option<Box<dyn std::any::Any>>,
}

/// A harness read: a REST path of the forge, and its JSON.
type Peek = dyn Fn(&str) -> Result<Value, String>;

/// A backend's sweep: given the issue a case just made, if any, the numbers it closed.
type Sweep = dyn Fn(Option<u64>) -> Result<Vec<u64>, String>;

/// Every recorded exchange was asked for.
pub trait Spent {
    fn spent(&self);
}

impl Spent for Recorded {
    fn spent(&self) {
        assert_eq!(self.unspent(), Vec::new(), "recorded and never asked");
    }
}

impl<T: Spent> Spent for Arc<T> {
    fn spent(&self) {
        T::spent(self);
    }
}

impl Spent for Over {
    fn spent(&self) {
        (self.check)();
    }
}

fn spent(recorded: &impl Spent) {
    recorded.spent();
}

/// The text of `kind`'s recording of `case`.
pub fn recording(kind: &str, case: &str) -> String {
    let file = recordings().join(kind).join(format!("{case}.json"));
    std::fs::read_to_string(&file)
        .unwrap_or_else(|e| panic!("the recording {}: {e}", file.display()))
}

/// The self-managed override at `file`, or `None` when there is none. Any other read error
/// fails, so an override that is there is never quietly replaced by the main recording.
fn own_recording(file: &Path) -> Option<String> {
    match std::fs::read_to_string(file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => panic!("the override {}: {e}", file.display()),
    }
}

/// A forge's backend for `case`, answered as `how` says, or `None`, said aloud, for a case the
/// live run leaves out.
fn over(kind: &str, case: &str, how: How) -> Option<Over> {
    let forge_kind = Kind::parse(kind).unwrap();
    if let How::Live = how {
        if let Some(why) = not_live(forge_kind, case) {
            println!("not run live on {kind}: {case}: {why}");
            return None;
        }
        return Some(live::over(forge_kind, case));
    }
    let text = recording(kind, case);
    Some(match how {
        How::Recorded => {
            let recorded = Arc::new(Recorded::parse(&text).unwrap());
            let forge = Forge::default_of(forge_kind);
            let check = recorded.clone();
            Over {
                backend: forge.backend_over(recorded),
                caller: caller(),
                host: forge.host.clone(),
                scene: Scene::recorded(forge_kind),
                check: Box::new(move || check.spent()),
                sweep: Box::new(|_| Ok(Vec::new())),
                peek: Box::new(|_| Err("a recording has no forge to read".into())),
                _finally: None,
            }
        }
        How::Native => native::over(kind, default_host(kind), &text),
        How::SelfManaged => {
            // A case a self-managed instance is asked differently, because a capability charter
            // has not probed there takes its fallback, has its own recording beside the case's.
            let own = recordings()
                .join(kind)
                .join(format!("{case}.self_managed.json"));
            let text = own_recording(&own).unwrap_or(text);
            native::over(kind, SELF_MANAGED, &text)
        }
        How::Live => unreachable!("answered above"),
    })
}

/// The host a self-managed instance is on, in the native cases that run on one.
const SELF_MANAGED: &str = "forge.example.com";

/// The forge's own instance.
fn default_host(kind: &str) -> &'static str {
    match kind {
        "github" => "github.com",
        _ => "gitlab.com",
    }
}

fn caller() -> Caller {
    Caller::command()
}

mod cases {
    use super::*;

    /// A listing in path order: neither forge's default order is part of the contract.
    fn by_path(
        mut repos: Vec<purlis_core::forge::RepoRecord>,
    ) -> Vec<purlis_core::forge::RepoRecord> {
        repos.sort_by(|a, b| a.path_with_namespace.cmp(&b.path_with_namespace));
        repos
    }

    pub fn owned(kind: &str, how: How) {
        let Some(over) = over(kind, "owned", how) else {
            return;
        };
        let scene = &over.scene;
        let repos = over
            .backend
            .owned(&over.caller, &Owner::new(&scene.owner))
            .unwrap();
        // GitHub's live fixture holds `queue` beside the two (spec §7).
        let want: Vec<_> = [Some(scene.api()), scene.queue(), Some(scene.web())]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(
            by_path(repos),
            want,
            "every field typed; a null description is empty"
        );
        spent(&over);
    }

    pub fn reachable(kind: &str, how: How) {
        let Some(over) = over(kind, "reachable", how) else {
            return;
        };
        let scene = &over.scene;
        let repos = over
            .backend
            .reachable(&over.caller, &Owner::new(&scene.owner))
            .unwrap();
        // The account has Write on `queue` too where the owner holds it (spec §7).
        let want: Vec<_> = [Some(scene.api()), scene.queue()]
            .into_iter()
            .flatten()
            .collect();
        assert_eq!(
            by_path(repos),
            want,
            "only the declared owner's repos the account reaches"
        );
        spent(&over);
    }

    pub fn about(kind: &str, how: How) {
        let Some(over) = over(kind, "about", how) else {
            return;
        };
        // Asked of the repo itself, as the inventory reads it: no forge id, which `about` never
        // needs, since both forges address the repo by its path.
        let repo = purlis_core::forge::RepoRecord {
            id: None,
            ..over.scene.api()
        };
        assert_eq!(
            over.backend.about(&over.caller, &repo),
            Ok(About {
                // Private in the recordings; public on GitHub's live fixture (spec §7).
                visibility: over.scene.api_visibility,
                issues: Issues::Open,
                // The account is no admin, so neither forge names the setting.
                push_protection: PushProtection::Unknown,
                // GitHub's `permissions.push`; GitLab's Developer access.
                can_push: Some(true),
                // GitHub's `permissions.triage`; GitLab's Reporter access and above.
                can_triage: Some(true),
                // GitLab's `enforce_auth_checks_on_uploads`, which gitlab.com turns on for a new
                // project and names to a Developer (the live run of 2026-12-08); GitHub has none.
                uploads_need_sign_in: match kind {
                    "github" => None,
                    _ => Some(true),
                },
            })
        );
        spent(&over);
    }

    pub fn top_level(kind: &str, how: How) {
        let Some(over) = over(kind, "top_level", how) else {
            return;
        };
        let scene = &over.scene;
        let repo = scene.repo(&scene.tree_id, "api", &[]);
        assert_eq!(
            over.backend.top_level(&over.caller, &repo, None).unwrap(),
            ["Cargo.toml", "src"]
        );
        spent(&over);
    }

    pub fn open_or_update(kind: &str, how: How) {
        let Some(over) = over(kind, "open_or_update", how) else {
            return;
        };
        let scene = &over.scene;
        let opened = over
            .backend
            .open_or_update(
                &over.caller,
                &scene.path("api"),
                &scene.opened_from,
                "main",
                "Save",
                "<!-- charter-save -->",
            )
            .unwrap();
        // On a live forge the first night opens the request and every later night updates it;
        // its number is the forge's to give.
        let number = scene.opened.unwrap_or(opened.pr.number);
        assert_eq!(
            opened,
            Opened {
                pr: Pr {
                    number,
                    url: scene.request_url(number)
                },
                ours: true
            }
        );
        spent(&over);
    }

    pub fn open_draft(kind: &str, how: How) {
        let Some(over) = over(kind, "open_draft", how) else {
            return;
        };
        let scene = &over.scene;
        let opened = over
            .backend
            .open_draft(
                &over.caller,
                &scene.target(),
                &scene.opened_from,
                &scene.base,
                "Save",
                "<!-- charter-save -->",
            )
            .unwrap();
        // On a live forge the request's number is the forge's to give, and the harness reads
        // that it is a draft, into the case's own base.
        assert_eq!(opened.number, scene.opened.unwrap_or(opened.number));
        if let How::Live = how {
            assert_eq!(opened.url, scene.request_url(opened.number));
            let read = (over.peek)(&scene.request_api(opened.number))
                .expect("the harness reads the request");
            // Both forges name it `draft`.
            assert_eq!(read["draft"], Value::Bool(true), "{read}");
            assert_eq!(
                scene.request_base(&read),
                Some(scene.base.clone()),
                "{read}"
            );
        }
        spent(&over);
    }

    pub fn state(kind: &str, how: How) {
        let Some(over) = over(kind, "state", how) else {
            return;
        };
        let scene = &over.scene;
        let pr = Pr {
            number: scene.merged,
            url: String::new(),
        };
        assert_eq!(
            over.backend.state(&over.caller, &scene.path("api"), &pr),
            Ok(State::Merged {
                commit: Some(scene.merge.clone())
            })
        );
        spent(&over);
    }

    /// The body a request's description holds, as `charter change push` splices it.
    pub const BODY: &str = "Why this change.\n\n<!-- END charter change -->";

    /// The scene's open request.
    fn open(scene: &Scene) -> Pr {
        Pr {
            number: scene.open,
            url: String::new(),
        }
    }

    pub fn body(kind: &str, how: How) {
        let Some(over) = over(kind, "body", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend
                .body(&over.caller, &scene.path("api"), &open(scene)),
            Ok(BODY.to_string())
        );
        spent(&over);
    }

    pub fn head(kind: &str, how: How) {
        let Some(over) = over(kind, "head", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend
                .head(&over.caller, &scene.path("api"), &open(scene)),
            Ok(scene.head_at.clone())
        );
        spent(&over);
    }

    /// #9038: the fixture's open request, at its head and into its base, is neither merged nor
    /// queued.
    pub fn landing_at(kind: &str, how: How) {
        let Some(over) = over(kind, "landing_at", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend.landing_at(
                &over.caller,
                &scene.path("api"),
                &open(scene),
                &scene.head_at.sha,
                &scene.head_at.base
            ),
            Ok(purlis_core::forge::pr::Landing::Open)
        );
        spent(&over);
    }

    pub fn ruleset_protects(kind: &str, how: How) {
        let Some(over) = over(kind, "ruleset_protects", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend
                .ruleset_protects(&over.caller, &scene.path("api"), "main"),
            Ok(true)
        );
        spent(&over);
    }

    /// The lock facts of the scene's repo (G6b, #7207): read whole, and the default branch is
    /// covered by the lock, which the merge ask shows as protected. Each gap's own row is in
    /// `forge_contract/lock.rs`.
    pub fn lock_facts(kind: &str, how: How) {
        let Some(over) = over(kind, "lock_facts", how) else {
            return;
        };
        let path = over.scene.path("api");
        let facts = over.backend.lock_facts(&over.caller, &path, &[]);
        assert_eq!(facts.repo, path);
        assert_eq!(
            facts.read.as_ref().map(|p| p.default_branch.as_str()),
            Ok("main")
        );
        assert_eq!(
            purlis_core::forge::lock::covers_branch(&facts, "main"),
            Ok(true)
        );
        spent(&over);
    }

    /// #10800: one read of the default branch's rules gives the lock and the checks a request must
    /// pass. The recording has each call once, and GitHub is asked for no rule a second time.
    pub fn base_rules(kind: &str, how: How) {
        use purlis_core::forge::checks::{Required, RequiredCheck};
        let Some(over) = over(kind, "base_rules", how) else {
            return;
        };
        let path = over.scene.path("api");
        let rules = over.backend.base_rules(&over.caller, &path, "main");
        assert_eq!(
            purlis_core::forge::lock::covers_branch(&rules.lock, "main"),
            Ok(true)
        );
        let one = |name: &str, app| RequiredCheck {
            name: name.to_owned(),
            app,
        };
        assert_eq!(
            rules.required,
            Ok(if kind == "gitlab" {
                Required::Unnamed
            } else {
                Required::Named(vec![one("gate", Some(15368)), one("web", None)])
            })
        );
        spent(&over);
    }

    /// #9296: the fixture's default branch is one the forge's own rules keep from a chat.
    pub fn forge_protects_branch(kind: &str, how: How) {
        let Some(over) = over(kind, "forge_protects_branch", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend
                .forge_protects_branch(&over.caller, &scene.path("api"), "main"),
            Ok(BranchRules::Protected)
        );
        spent(&over);
    }

    /// The checks a request into the default branch must pass (#10785): GitHub's, of the branch's
    /// rulesets and of its classic protection, each with the app its rule names; GitLab names
    /// none, so it says so and asks nothing.
    pub fn required_checks(kind: &str, how: How) {
        use purlis_core::forge::checks::{Required, RequiredCheck};
        let Some(over) = over(kind, "required_checks", how) else {
            return;
        };
        let read = over
            .backend
            .required_checks(&over.caller, &over.scene.path("api"), "main");
        if kind == "gitlab" {
            assert_eq!(read, Ok(Required::Unnamed));
        } else if let How::Live = how {
            // The fixture's rules are whoever set them: a list, which may be empty, is the answer.
            assert!(matches!(read, Ok(Required::Named(_))), "{read:?}");
        } else {
            let one = |name: &str, app| RequiredCheck {
                name: name.to_owned(),
                app,
            };
            assert_eq!(
                read,
                Ok(Required::Named(vec![
                    one("gate", Some(15368)),
                    one("web", None)
                ]))
            );
        }
        spent(&over);
    }

    /// GitHub lists a request's reviews with who wrote each, what kind of account, its state and
    /// the commit it reviewed; GitLab's are not read yet (T1-41), so it says so and asks nothing.
    pub fn reviews(kind: &str, how: How) {
        use purlis_core::forge::pr::{Review, ReviewState, Reviewer};
        let Some(over) = over(kind, "reviews", how) else {
            return;
        };
        let scene = &over.scene;
        let path = scene.path("api");
        let read = over.backend.reviews(&over.caller, &path, &open(scene));
        if kind == "gitlab" {
            let why = read.expect_err("GitLab answers that it cannot").to_string();
            assert!(
                why.contains("does not read the reviews") && why.contains(&path),
                "{why}"
            );
        } else if let How::Live = how {
            // The fixture's reviews are whoever wrote them: a list is the answer.
            read.expect("GitHub lists the open request's reviews");
        } else {
            assert_eq!(
                read,
                Ok(vec![Review {
                    login: "ana".to_owned(),
                    by: Reviewer::Person,
                    state: ReviewState::Approved,
                    commit: scene.head.clone(),
                }])
            );
        }
        spent(&over);
    }

    /// GitHub reads a request's changes from its compare of the base and the head; GitLab's are
    /// not read yet (Q277), so it says so in a sentence and asks nothing.
    pub fn changes(kind: &str, how: How) {
        let Some(over) = over(kind, "changes", how) else {
            return;
        };
        let scene = &over.scene;
        let path = scene.path("api");
        let read = over
            .backend
            .changes(&over.caller, &path, "main", &scene.head);
        if kind == "gitlab" {
            let why = read.expect_err("GitLab answers that it cannot").to_string();
            assert!(
                why.contains("can't read a request's changes") && why.contains(&path),
                "{why}"
            );
        } else if let How::Live = how {
            read.expect("GitHub compares the open request's base and head");
        } else {
            assert_eq!(
                read,
                Ok(purlis_core::forge::pr::Changes {
                    text: "diff --git a/src/parser.rs b/src/parser.rs\n@@ -1 +1,2 @@\n fn a() {}\n\
                           +fn parse() {}\n"
                        .to_owned(),
                    whole: true,
                })
            );
        }
        spent(&over);
    }

    /// GitHub counts the commits one is ahead of another by its compare; GitLab does not compare
    /// yet (T1-41), so it says so and asks nothing.
    pub fn commits_between(kind: &str, how: How) {
        let Some(over) = over(kind, "commits_between", how) else {
            return;
        };
        let scene = &over.scene;
        let path = scene.path("api");
        let read = over
            .backend
            .commits_between(&over.caller, &path, &scene.merge, &scene.head);
        if kind == "gitlab" {
            let why = read.expect_err("GitLab answers that it cannot").to_string();
            assert!(
                why.contains("does not compare commits") && why.contains(&path),
                "{why}"
            );
        } else if let How::Live = how {
            read.expect("GitHub compares the landed commit with the open head");
        } else {
            assert_eq!(read, Ok(3));
        }
        spent(&over);
    }

    pub fn keep_images(kind: &str, how: How) {
        let Some(over) = over(kind, "keep_images", how) else {
            return;
        };
        let scene = &over.scene;
        let kept =
            over.backend
                .keep_images(&over.caller, &scene.target(), &open(scene), &proof_images());
        if let (How::Live, "gitlab") = (how, kind) {
            // GitLab keeps each image as an upload of the project, at `/uploads/<secret>/
            // <name>`, with no branch: one address per image, in order, each its own secret.
            // An upload is read back only by a Maintainer, which the account is not.
            let kept = kept.expect("the account uploads to the project");
            let names: Vec<String> = proof_images().iter().map(|i| i.name.clone()).collect();
            let split: Vec<(&str, &str)> = kept
                .iter()
                .map(|url| {
                    url.strip_prefix("/uploads/")
                        .and_then(|rest| rest.split_once('/'))
                        .unwrap_or_else(|| panic!("{url} is no upload address"))
                })
                .collect();
            assert_eq!(
                split
                    .iter()
                    .map(|(_, name)| name.to_string())
                    .collect::<Vec<_>>(),
                names
            );
            let secrets: std::collections::HashSet<&str> = split.iter().map(|(s, _)| *s).collect();
            assert_eq!(secrets.len(), kept.len(), "{kept:?}");
            spent(&over);
            return;
        }
        if let How::Live = how {
            // The proof branch is `purlis/browser-proof/pr-<n>`, outside `live/**`: the fixture's
            // `only-live` ruleset leaves it to the token (the operator's ruling of 2026-12-06,
            // spec §7), and the run deletes it with the request. The harness reads the ref, its
            // commit and its tree itself, so a keep that wrote nothing is not taken for one.
            let kept = kept.expect("the proof branch is the token's to write");
            let repo = scene.target();
            let branch = format!("purlis/browser-proof/pr-{}", scene.open);
            let read = |path: String| (over.peek)(&path).expect("the harness reads the proof");
            let reference = read(format!("repos/{repo}/git/ref/heads/{branch}"));
            let commit = reference["object"]["sha"]
                .as_str()
                .expect("the kept ref names a commit");
            let tree = read(format!("repos/{repo}/git/commits/{commit}"))["tree"]["sha"]
                .as_str()
                .expect("the kept commit names a tree")
                .to_string();
            let listing = read(format!("repos/{repo}/git/trees/{tree}"));
            let held: Vec<(String, u64)> = listing["tree"]
                .as_array()
                .expect("the kept tree lists its files")
                .iter()
                .map(|e| {
                    (
                        e["path"].as_str().unwrap_or_default().to_string(),
                        e["size"].as_u64().unwrap_or_default(),
                    )
                })
                .collect();
            let want: Vec<(String, u64)> = proof_images()
                .iter()
                .map(|i| (i.name.clone(), i.png.len() as u64))
                .collect();
            assert_eq!(held, want, "the kept ref holds the images");
            let shown: Vec<String> = proof_images()
                .iter()
                .map(|i| format!("https://{}/{repo}/raw/{commit}/{}", over.host, i.name))
                .collect();
            assert_eq!(kept, shown);
            return;
        }
        let kept = kept.unwrap();
        let commit = "6".repeat(40);
        let want = match kind {
            "github" => vec![
                format!(
                    "https://{}/acme/api/raw/{commit}/browser-proof-1.png",
                    over.host
                ),
                format!(
                    "https://{}/acme/api/raw/{commit}/browser-proof-2.png",
                    over.host
                ),
            ],
            _ => vec![
                "/uploads/66dbcd21ec5d24ed6ea225176098d52b/browser-proof-1.png".to_string(),
                "/uploads/0a1b2c3d4e5f60718293a4b5c6d7e8f9/browser-proof-2.png".to_string(),
            ],
        };
        assert_eq!(kept, want);
        spent(&over);
    }

    pub fn comment(kind: &str, how: How) {
        let Some(over) = over(kind, "comment", how) else {
            return;
        };
        let scene = &over.scene;
        let page = scene.request_url(scene.open);
        let pr = Pr {
            number: scene.open,
            url: page.clone(),
        };
        let said = over
            .backend
            .comment(&over.caller, &scene.target(), &pr, "Browser proof");
        let anchor = match kind {
            "github" => "#issuecomment-",
            _ => "#note_",
        };
        if let How::Live = how {
            // The comment's id is the forge's to give: the page of the run's own request, and
            // the anchor's start.
            let said = said.expect("the comment is made");
            assert!(
                said.starts_with(&format!("{page}{anchor}")),
                "{said} is no comment of {page}"
            );
        } else {
            assert_eq!(said, Ok(format!("{page}{anchor}99")));
        }
        spent(&over);
    }

    pub fn set_body(kind: &str, how: How) {
        let Some(over) = over(kind, "set_body", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend
                .set_body(&over.caller, &scene.path("api"), &open(scene), BODY),
            Ok(())
        );
        spent(&over);
    }

    pub fn by_head(kind: &str, how: How) {
        let Some(over) = over(kind, "by_head", how) else {
            return;
        };
        let scene = &over.scene;
        let found = over
            .backend
            .by_head(&over.caller, &scene.path("api"), SAVE)
            .unwrap()
            .expect("a request");
        assert_eq!(
            (found.number, found.state.clone(), found.head.as_str()),
            (scene.open, State::Open, scene.head.as_str())
        );
        // How it merges, from what the same answer carries (M2, R-287, D28.32): GitLab's list
        // says it; GitHub's does not, so it is not known, and no further request asks.
        // A live merge request's status is the forge's of the day, so only the recordings pin it.
        let said = match kind {
            "gitlab" => purlis_core::forge::pr::Mergeable::Clean,
            _ => purlis_core::forge::pr::Mergeable::Unknown,
        };
        if !matches!(how, How::Live) || kind != "gitlab" {
            assert_eq!(found.mergeable, said);
        }
        let _: Request = found;
        spent(&over);
    }

    pub fn request_auto_merge(kind: &str, how: How) {
        let Some(over) = over(kind, "request_auto_merge", how) else {
            return;
        };
        let scene = &over.scene;
        let asked = over.backend.request_auto_merge(
            &over.caller,
            &scene.target(),
            &open(scene),
            &scene.head,
        );
        if !scene.queue_named {
            // A forge that does not say whether the branch has a train may hide one (#9289).
            unnamed_queue_is_left_to_a_person(asked);
        } else if let How::Live = how {
            // The per-run base has no required check, so a clean request has nothing to wait
            // for: GitHub refuses it with one of its "nothing to wait for" words, and the
            // backend answers it as `NotQueued`. A base under `live/` that no ruleset names has
            // no rule at all, and GitHub says so ("Protected branch rules not configured"); one
            // a rule names is "in clean status". The fixture's `api` allows auto-merge (the
            // wizard sets it), so "Auto merge is not allowed" is no answer here, nor is an
            // error, and nothing is merged into `main`.
            let Ok(AutoMerge::NotQueued(why)) = &asked else {
                panic!("a clean request into an unprotected base is not queued: {asked:?}");
            };
            assert!(
                [
                    "clean status",
                    "unstable status",
                    "Protected branch rules not configured"
                ]
                .iter()
                .any(|word| why.contains(word)),
                "{why}"
            );
        } else {
            assert_eq!(asked, Ok(AutoMerge::Queued));
        }
        spent(&over);
    }

    /// purlis merges a `pr-merge` save's request itself: here the request is ready, its one
    /// check passed, and it is merged at the head, by the repo's own preferred method.
    pub fn merge_when_ready(kind: &str, how: How) {
        let Some(over) = over(kind, "merge_when_ready", how) else {
            return;
        };
        let scene = &over.scene;
        base_is_live(scene, how);
        // On a live forge the request is the run's own: its head is `live/<run>/…/head`, which
        // `merge_when_ready` holds to the save's own branch, and its body carries the save's
        // marker, so it is ours.
        let branch = match how {
            How::Live => scene.opened_from.as_str(),
            _ => "purlis/save/test",
        };
        let pinned = Pinned {
            sha: &scene.head,
            branch,
            base: &scene.base,
        };
        // The forge's own words need time: the head is too new for "no check" to mean none, and
        // `mergeStateStatus` is unknown until it is worked out. Asked again, a bounded number of
        // times, while the answer is a wait.
        let merged = until(
            how,
            LIVE_ATTEMPTS,
            || {
                over.backend.merge_when_ready(
                    &over.caller,
                    &scene.target(),
                    &open(scene),
                    &pinned,
                    Gate::Checks { settled: true },
                )
            },
            |got| !matches!(got, Ok(Ready::Waiting(_) | Ready::Stalled(_))),
        );
        if !scene.queue_named {
            // A forge that does not say whether the branch has a train may hide one (#9289).
            // On GitLab's fixture the head's one pipeline is the passing status the run set
            // (`live::passes_at_head`): one not read as passed is the status's to explain.
            let Ok(Ready::Refused(why)) = &merged else {
                panic!(
                    "a train the forge does not name is never merged past: {merged:?}{}",
                    match (how, &merged) {
                        (How::Live, Ok(Ready::Red(_) | Ready::Waiting(_) | Ready::Stalled(_))) =>
                            ". The head's passing status was not read as its pipeline: check \
                              the external pipeline on the request's pipelines, \
                              crates/purlis-core/docs/forges.md",
                        _ => "",
                    }
                );
            };
            assert!(why.contains("landed by a person"), "{why}");
            spent(&over);
            return;
        }
        assert_eq!(merged, Ok(Ready::Merged));
        landed_in_the_base(&over, how);
        spent(&over);
    }

    /// How every landing case asks to merge: a merge commit, carrying the trailer.
    fn merge_as(scene: &Scene) -> MergeAs {
        let sigil = scene.kind.change_sigil();
        MergeAs {
            squash: false,
            title: Some(format!("api-2: api ({sigil}{})", scene.open)),
            message: Some("bump the api\n\nCharter-Change: api-2".to_string()),
        }
    }

    /// How many times a live case asks while the forge's answer is one that time changes, and
    /// how long it waits between: a count, not a wall-time assert, so a slow night is not red
    /// for being slow, and a forge that never settles is.
    const LIVE_ATTEMPTS: usize = 30;
    const LIVE_PAUSE: std::time::Duration = std::time::Duration::from_secs(10);

    /// `ask`, and on a live forge again, up to `attempts` times in all after a pause, until
    /// `settled` holds of its answer. A recording answers once.
    fn until<T>(
        how: How,
        attempts: usize,
        mut ask: impl FnMut() -> T,
        settled: impl Fn(&T) -> bool,
    ) -> T {
        let mut got = ask();
        if let How::Live = how {
            for _ in 1..attempts {
                if settled(&got) {
                    break;
                }
                std::thread::sleep(LIVE_PAUSE);
                got = ask();
            }
        }
        got
    }

    /// On a live forge, before a merge case asks anything, its base is a per-run one: a merge
    /// lands in `live/**` only, never in `main`.
    fn base_is_live(scene: &Scene, how: How) {
        if let How::Live = how {
            assert!(
                scene.base.starts_with("live/"),
                "a merge case lands in live/** only, not {}",
                scene.base
            );
        }
    }

    /// On a live forge, the harness reads that the case's own request merged into its own
    /// per-run base, and that no request of the run's reached `main`.
    fn landed_in_the_base(over: &Over, how: How) {
        let How::Live = how else {
            return;
        };
        let scene = &over.scene;
        let read =
            (over.peek)(&scene.request_api(scene.open)).expect("the harness reads the request");
        // GitHub's `merged` flag; GitLab's `state` word.
        let merged = match scene.kind {
            Kind::GitHub => read["merged"] == Value::Bool(true),
            Kind::GitLab => read["state"] == "merged",
        };
        assert!(merged, "{read}");
        assert_eq!(
            scene.request_base(&read),
            Some(scene.base.clone()),
            "{read}"
        );
    }

    pub fn lands_through_queue(kind: &str, how: How) {
        let Some(over) = over(kind, "lands_through_queue", how) else {
            return;
        };
        let scene = &over.scene;
        let said = over
            .backend
            .lands_through_queue(&over.caller, &scene.path("api"), &open(scene));
        if scene.queue_named {
            assert_eq!(said, Ok(scene.queue));
        } else {
            unnamed_queue_is_left_to_a_person(said);
        }
        spent(&over);
    }

    /// A forge that does not say whether the branch has a queue may hide one: never "no queue",
    /// always a refusal that leaves the landing to a person.
    fn unnamed_queue_is_left_to_a_person<T: std::fmt::Debug>(said: Result<T, ForgeError>) {
        let refused = said.expect_err("a queue the forge does not name is never read as none");
        assert_eq!(refused.failure(), &Failure::Unrecognised, "{refused}");
        assert!(refused.said().contains("landed by a person"), "{refused}");
    }

    pub fn merge_at(kind: &str, how: How) {
        let Some(over) = over(kind, "merge_at", how) else {
            return;
        };
        let scene = &over.scene;
        base_is_live(scene, how);
        // GitHub answers 405 while it has not yet worked out whether the request merges.
        let merged = until(
            how,
            LIVE_ATTEMPTS,
            || {
                over.backend.merge_at(
                    &over.caller,
                    &scene.target(),
                    &open(scene),
                    &scene.head,
                    &merge_as(scene),
                )
            },
            Result::is_ok,
        );
        assert_eq!(merged, Ok(MergedAt::Now));
        landed_in_the_base(&over, how);
        spent(&over);
    }

    pub fn enqueue_at(kind: &str, how: How) {
        let Some(over) = over(kind, "enqueue_at", how) else {
            return;
        };
        let scene = &over.scene;
        // The queue takes a request only once the check it requires has passed at the head.
        // Each distinct answer is kept, so a red night says what the forge said first, not
        // only the last of thirty.
        let mut said: Vec<String> = Vec::new();
        let queued = until(
            how,
            LIVE_ATTEMPTS,
            || {
                let got = over.backend.enqueue_at(
                    &over.caller,
                    &scene.target(),
                    &open(scene),
                    &scene.head,
                    &merge_as(scene),
                );
                let line = format!("{got:?}");
                if said.last() != Some(&line) {
                    said.push(line);
                }
                got
            },
            Result::is_ok,
        );
        // A live queue's place is whatever it is that night: only that it took it is pinned.
        assert_eq!(
            queued.map(|_| ()),
            Ok(()),
            "every answer, in order: {said:#?}"
        );
        spent(&over);
    }

    pub fn checks_at(kind: &str, how: How) {
        let Some(over) = over(kind, "checks_at", how) else {
            return;
        };
        let scene = &over.scene;
        let mut read =
            over.backend
                .checks_at(&over.caller, &scene.path("api"), &scene.head, scene.open);
        // The app's id is the forge's to number, so it is not pinned.
        for check in &mut read.each {
            check.app = None;
        }
        // GitHub's check is listed by name; GitLab's pipelines list none.
        let each = match kind {
            "github" => vec![EachCheck {
                name: "check".into(),
                app: None,
                ci: Ci::Passed,
            }],
            _ => Vec::new(),
        };
        assert_eq!(
            read,
            Checks {
                total: Some(1),
                ci: Ci::Passed,
                why: None,
                failed: Vec::new(),
                each,
            }
        );
        spent(&over);
    }

    pub fn annotations(kind: &str, how: How) {
        let Some(over) = over(kind, "annotations", how) else {
            return;
        };
        let scene = &over.scene;
        let (run, name) = scene
            .red
            .clone()
            .expect("the fixture holds no failed check (charter/red, spec §7)");
        let read_by = |run| FailedCheck::of(Some(&name), None).read_by(run);
        // What broke comes first, whatever order the forge lists its findings in.
        let found = over
            .backend
            .annotations(&over.caller, &scene.path("api"), &read_by(Some(run)))
            .expect("the findings read");
        if let How::Live = how {
            // `charter/red`'s workflow prints one `::error file=src/lib.rs,line=1::` and
            // nothing else, so the one finding is at that line; its words are the workflow's.
            // GitHub's own `.github` line, "Process completed with exit code 1.", is left out.
            assert_eq!(found.len(), 1, "{found:?}");
            assert_eq!(found[0].at.as_deref(), Some("src/lib.rs:1"), "{found:?}");
            assert!(!found[0].message.is_empty(), "{found:?}");
            assert_eq!(
                over.backend
                    .annotations(&over.caller, &scene.path("api"), &read_by(None)),
                Ok(Vec::new())
            );
            spent(&over);
            return;
        }
        let first = match kind {
            "github" => Annotation {
                title: Some("unused variable".into()),
                at: Some("src/lib.rs:3".into()),
                message: "`x` is never read".into(),
            },
            _ => Annotation {
                title: Some("lint (stage test)".into()),
                at: None,
                message: "the job failed: script_failure".into(),
            },
        };
        assert_eq!(found.first(), Some(&first), "{found:?}");
        // GitHub's own line for a job that failed says only that it failed, which the check's
        // conclusion says already: it is no finding (the night of 2026-12-07).
        assert!(
            found
                .iter()
                .all(|a| !a.message.starts_with("Process completed with exit code")),
            "{found:?}"
        );
        // A check the forge reads nothing by (a commit status) is not asked about.
        assert_eq!(
            over.backend
                .annotations(&over.caller, &scene.path("api"), &read_by(None)),
            Ok(Vec::new())
        );
        spent(&over);
    }

    pub fn open_on_branch(kind: &str, how: How) {
        let Some(over) = over(kind, "open_on_branch", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend
                .open_on_branch(&over.caller, &scene.path("api"), SAVE),
            Ok(Some(Value::from(scene.open)))
        );
        spent(&over);
    }

    pub fn ci_word(kind: &str, how: How) {
        let Some(over) = over(kind, "ci_word", how) else {
            return;
        };
        let scene = &over.scene;
        assert_eq!(
            over.backend.ci_word(&over.caller, &scene.path("api"), SAVE),
            Ok(Some("success".to_string()))
        );
        spent(&over);
    }

    pub fn support(kind: &str, how: How) {
        let Some(over) = over(kind, "support", how) else {
            return;
        };
        let backend = &over.backend;
        let me = &over.caller;
        let repo = Reach::Repo(over.scene.path("api"));
        // What no probe answers is never yes of a repo: it turns on the repo's settings, which
        // purlis has not asked. These questions ask nothing.
        for what in [
            Capability::AutoMerge,
            Capability::SubIssues,
            Capability::Boards,
        ] {
            assert_ne!(
                backend.support(me, &repo, what),
                Support::Available,
                "{what:?}: what charter has not asked a repo about is never yes"
            );
        }
        // Epics, said of the instance: GitHub has none anywhere; gitlab.com has them; a
        // self-managed GitLab has them where it says it is the Enterprise Edition and its licence
        // says Premium (FG-2, #802).
        let epics = backend.support(me, &Reach::Instance, Capability::Epics);
        // Sub-issues, said of the instance: github.com has them; a GitHub Enterprise Server has
        // what its version has, which charter has not asked.
        let sub_issues = backend.support(me, &Reach::Instance, Capability::SubIssues);
        match (kind, over.host.as_str()) {
            ("github", host) => {
                assert!(matches!(epics, Support::Unavailable(_)), "{epics:?}");
                // The recorded scene's owner is an organisation (`users/acme`): its repos have
                // issue types on github.com (#1202), and a GHES has them from a version not
                // asked. A live fixture's owner is whichever kind it is, and says so.
                let types = backend.support(me, &repo, Capability::IssueTypes);
                if host == "github.com" {
                    assert_eq!(sub_issues, Support::Available);
                    if over.scene == Scene::recorded(Kind::GitHub) {
                        assert_eq!(types, Support::Available);
                    } else {
                        assert!(!matches!(types, Support::Unknown(_)), "{types:?}");
                    }
                } else {
                    assert!(matches!(sub_issues, Support::Unknown(_)), "{sub_issues:?}");
                    assert!(matches!(types, Support::Unknown(_)), "{types:?}");
                }
            }
            ("gitlab", "gitlab.com") => {
                assert_eq!(epics, Support::Available);
                // The recorded scene's group is on Premium (`namespaces/acme`), so its repo has
                // epics. A live fixture's plan is its own, and shown only to its owners.
                let repo_epics = backend.support(me, &repo, Capability::Epics);
                if over.scene == Scene::recorded(Kind::GitLab) {
                    assert_eq!(repo_epics, Support::Available);
                }
            }
            ("gitlab", _) => {
                // The self-managed recording: GitLab 19.4 Enterprise Edition, licensed Premium,
                // asked once: the backend keeps each probe's answer for the next question
                // (#802). A work item's own status needs 18.1 as well.
                assert_eq!(epics, Support::Available);
                assert_eq!(
                    backend.support(me, &Reach::Instance, Capability::ItemStatus),
                    Support::Available
                );
                // A repo's own plan is not asked of a self-managed GitLab.
                assert!(matches!(
                    backend.support(me, &repo, Capability::Epics),
                    Support::Unknown(_)
                ));
            }
            _ => unreachable!("two forges"),
        }
        spent(&over);
    }

    /// The owners a project can be made under (#1819): the account first, then its
    /// organisations (GitHub) or the groups it may make a project in (GitLab).
    pub fn owners_to_create_under(kind: &str, how: How) {
        let Some(over) = over(kind, "owners_to_create_under", how) else {
            return;
        };
        let owners = over.backend.owners_to_create_under(&over.caller).unwrap();
        if let How::Live = how {
            // The machine account first, then the owners it may make a repo under. On GitHub it
            // is a member of the fixture org (`docs/forges.md`); on GitLab it is a Developer of
            // `api` alone, not of the group, so the group is not among them.
            let you = &owners[0];
            assert_eq!(
                you.kind,
                OwnerKind::You,
                "the account itself first: {owners:?}"
            );
            assert!(!you.name.is_empty() && you.id.is_some(), "{you:?}");
            let fixture = owners
                .iter()
                .find(|o| o.name.eq_ignore_ascii_case(&over.scene.owner));
            if kind == "github" {
                let org = fixture.expect("GitHub lists the fixture org the account belongs to");
                assert_eq!(org.kind, OwnerKind::Organisation, "{org:?}");
                assert!(org.id.is_some(), "{org:?}");
            } else {
                assert_eq!(
                    fixture, None,
                    "the account is no member of the fixture group"
                );
            }
            spent(&over);
            return;
        }
        let named: Vec<(&str, OwnerKind, Option<&str>)> = owners
            .iter()
            .map(|o| {
                (
                    o.name.as_str(),
                    o.kind,
                    o.id.as_ref().map(|id| id.0.as_str()),
                )
            })
            .collect();
        let expected: [(&str, OwnerKind, Option<&str>); 3] = if kind == "github" {
            [
                ("octocat", OwnerKind::You, Some("583231")),
                ("acme", OwnerKind::Organisation, Some("9919")),
                ("tools-guild", OwnerKind::Organisation, Some("9920")),
            ]
        } else {
            [
                ("octocat", OwnerKind::You, Some("4021")),
                ("acme", OwnerKind::Organisation, Some("42")),
                ("acme/tools", OwnerKind::Organisation, Some("43")),
            ]
        };
        assert_eq!(named, expected);
        assert_eq!(owners[0].title, "The Octocat", "the account's own name");
        spent(&over);
    }

    /// The owner it is made under, as the forge listed it (GitLab's group by its id).
    fn acme() -> RepoOwner {
        RepoOwner {
            name: "acme".into(),
            title: "Acme".into(),
            kind: OwnerKind::Organisation,
            id: Some(ForgeRef("42".into())),
        }
    }

    /// An empty private repo under an organisation, answered with what deleting it needs.
    pub fn create_repo(kind: &str, how: How) {
        let Some(over) = over(kind, "create_repo", how) else {
            return;
        };
        let made = over
            .backend
            .create_repo(
                &over.caller,
                &NewRepo {
                    owner: acme(),
                    name: "garden".into(),
                    visibility: Visibility::Private,
                },
            )
            .unwrap();
        assert_eq!(made.path(), "acme/garden");
        assert_eq!(made.web_url(), format!("https://{kind}.com/acme/garden"));
        assert_eq!(
            made.clone_url(),
            format!("https://{kind}.com/acme/garden.git")
        );
        let id = if kind == "github" {
            "1296269"
        } else {
            "278964"
        };
        assert_eq!(made.id(), &ForgeRef(id.into()));
        spent(&over);
    }

    /// The repo a create answered, deleted: on GitHub once the repo at its path still has its
    /// id, on GitLab by that id.
    pub fn delete_created_repo(kind: &str, how: How) {
        let Some(over) = over(kind, "delete_created_repo", how) else {
            return;
        };
        let id = if kind == "github" {
            "1296269"
        } else {
            "278964"
        };
        let made = MadeRepo::for_a_test(
            id,
            "acme/garden",
            &format!("https://{kind}.com/acme/garden.git"),
        );
        over.backend
            .delete_created_repo(&over.caller, &made)
            .unwrap();
        spent(&over);
    }

    /// Where the account's fork of `api` is: none yet, so one would be made under the account's
    /// own name, as public as the source. Live, the fixture account has no fork of its own repo
    /// either, so one would be made under its name, wherever the scene's owner is.
    pub fn fork_for(kind: &str, how: How) {
        let Some(over) = over(kind, "fork_for", how) else {
            return;
        };
        let scene = &over.scene;
        let place = over.backend.fork_for(&over.caller, &scene.path("api"));
        if let How::Live = how {
            let Ok(ForkPlace::ToMake { path, .. }) = &place else {
                panic!("live, no fork would be made: {place:?}");
            };
            assert!(path.ends_with("/api"), "{path}");
        } else {
            assert_eq!(
                place,
                Ok(ForkPlace::ToMake {
                    path: "octocat/api".into(),
                    visibility: Visibility::Public,
                })
            );
        }
        spent(&over);
    }

    /// The account's fork of `api`, made, and on GitLab waited for until its copy finished.
    pub fn make_fork(kind: &str, how: How) {
        let Some(over) = over(kind, "make_fork", how) else {
            return;
        };
        let scene = &over.scene;
        let fork = over
            .backend
            .make_fork(&over.caller, &scene.path("api"))
            .unwrap();
        assert_eq!(fork.path(), "octocat/api");
        assert_eq!(fork.web_url(), format!("https://{kind}.com/octocat/api"));
        assert_eq!(
            fork.clone_url(),
            format!("https://{kind}.com/octocat/api.git")
        );
        assert_eq!(fork.visibility(), Visibility::Public);
        spent(&over);
    }

    /// A draft request into `api` from a branch of the account's fork.
    pub fn open_draft_from_fork(kind: &str, how: How) {
        let Some(over) = over(kind, "open_draft_from_fork", how) else {
            return;
        };
        let scene = &over.scene;
        let opened = over
            .backend
            .open_draft_from_fork(
                &over.caller,
                &scene.path("api"),
                &the_fork(kind),
                PUBLISHED,
                "main",
                "Add the skill deploy",
                "Published with purlis.",
            )
            .unwrap();
        assert_eq!(opened.number, 13);
        spent(&over);
    }

    /// The request into `api` from the fork's branch, and never one from another fork's branch of
    /// the same name.
    pub fn by_head_from_fork(kind: &str, how: How) {
        let Some(over) = over(kind, "by_head_from_fork", how) else {
            return;
        };
        let scene = &over.scene;
        let found = over
            .backend
            .by_head_from_fork(&over.caller, &scene.path("api"), &the_fork(kind), PUBLISHED)
            .unwrap();
        // Live, the fixture has no request from that fork: asked and answered, there is none.
        if let How::Live = how {
            assert_eq!(found, None);
            return spent(&over);
        }
        let found = found.expect("a request");
        assert_eq!(
            (found.number, found.state, found.head.as_str()),
            (13, State::Open, SHA)
        );
        spent(&over);
    }

    /// The closed list of a real page (R-601, R-212): each forge's recording is a page recorded
    /// from a real repo, not the scene's, so the recorded run asks that repo, and a merged
    /// request of the page is in the list, as the repo's own.
    ///
    /// Live, the case first merges its own per-run request, as `merge_at` does, and that request
    /// is the one listed. The list is one page of the requests updated last, so a request the
    /// run merged a moment ago is on it, however many requests earlier nights left; the
    /// fixture's long-merged `charter/landed` request fell off GitHub's page once a hundred
    /// later ones were closed (run 51323144086).
    pub fn recently_closed(kind: &str, how: How) {
        let Some(over) = over(kind, "recently_closed", how) else {
            return;
        };
        let (repo, merged) = match how {
            How::Live => (over.scene.target(), merged_here(&over, how)),
            _ => match kind {
                "github" => ("purlis/purlis".to_string(), 8456),
                _ => (GITLAB_PAGE.0.to_string(), GITLAB_PAGE.1),
            },
        };
        // A forge's list follows a merge only eventually: asked again, a bounded number of
        // times, while the request is not on it.
        let listed = |got: &Result<Polled<Vec<Closed>>, ForgeError>| match got {
            Ok(Polled::Changed(list)) => list.iter().any(|c| c.number == merged),
            _ => false,
        };
        let got = until(
            how,
            LIVE_ATTEMPTS,
            || {
                over.backend
                    .recently_closed(&over.caller, &repo, Asking::IfChanged)
            },
            listed,
        );
        let Ok(Polled::Changed(list)) = got else {
            panic!("{kind}: the closed list of {repo} is the page: {got:?}");
        };
        assert!(
            list.iter().any(|c| c.number == merged && c.own),
            "{kind}: #{merged} is listed as {repo}'s own: {list:?}"
        );
        spent(&over);
    }

    /// On a live forge, the case's own per-run request, merged now into its per-run base, as
    /// `merge_at` merges it, and read back as merged: the request a closed list must name.
    fn merged_here(over: &Over, how: How) -> u64 {
        let scene = &over.scene;
        base_is_live(scene, how);
        // GitHub answers 405 while it has not yet worked out whether the request merges.
        let merged = until(
            how,
            LIVE_ATTEMPTS,
            || {
                over.backend.merge_at(
                    &over.caller,
                    &scene.target(),
                    &open(scene),
                    &scene.head,
                    &merge_as(scene),
                )
            },
            Result::is_ok,
        );
        assert_eq!(merged, Ok(MergedAt::Now), "the per-run request merges");
        landed_in_the_base(over, how);
        scene.open
    }

    /// **The branch's CI word and the commit it is about, in one read** (#8855): what
    /// `gl-refresh` records, so a reader takes the word only for the commit it is about.
    pub fn ci_at(kind: &str, how: How) {
        let Some(over) = over(kind, "ci_at", how) else {
            return;
        };
        let scene = &over.scene;
        let ci = over
            .backend
            .ci_at(&over.caller, &scene.path("api"), SAVE)
            .unwrap();
        assert!(ci.word.is_some(), "a word: {ci:?}");
        let at = ci.at.as_deref().expect("the commit the word is about");
        assert!(
            at.len() == 40 && at.bytes().all(|b| b.is_ascii_hexdigit()),
            "a whole commit id: {at}"
        );
        // Live, the branch's CI and its commit are the forge's of the day.
        if !matches!(how, How::Live) {
            assert_eq!(ci.word.as_deref(), Some("success"));
            assert_eq!(at, scene.head);
        }
        spent(&over);
    }

    /// **How each open request merges, in one read** (#8855): GitHub's answer lists the
    /// fixture's open request, clean in the recording; GitLab's list of merge requests says it
    /// already (D28.32), so nothing is asked of it, and it answers an error.
    pub fn open_mergeability(kind: &str, how: How) {
        let Some(over) = over(kind, "open_mergeability", how) else {
            return;
        };
        let scene = &over.scene;
        let said = over
            .backend
            .open_mergeability(&over.caller, &scene.path("api"));
        if kind == "gitlab" {
            assert!(said.is_err(), "GitLab is not asked: {said:?}");
            return spent(&over);
        }
        let said = said.unwrap();
        assert!(
            said.iter().any(|merging| merging.number == scene.open),
            "#{} is listed: {said:?}",
            scene.open
        );
        // A live request's mergeability is GitHub's of the day, so only the recording pins it.
        if !matches!(how, How::Live) {
            assert_eq!(
                said,
                [purlis_core::forge::pr::Merging {
                    number: scene.open,
                    mergeable: purlis_core::forge::pr::Mergeable::Clean,
                    head: Some(scene.head.clone()),
                }]
            );
        }
        spent(&over);
    }

    /// The issue number a created issue's page ends with.
    fn number_of(url: &str) -> Option<u64> {
        url.rsplit('/').next().and_then(|n| n.parse().ok())
    }

    pub fn create(kind: &str, how: How) {
        let Some(over) = over(kind, "create", how) else {
            return;
        };
        let scene = &over.scene;
        // Swept before, for what an earlier run left, and after, whatever `create` answered.
        (over.sweep)(None).unwrap_or_else(|e| panic!("sweeping before the case: {e}"));
        let made = over.backend.create(
            &over.caller,
            &scene.path("api"),
            &NewWorkItem {
                title: live::ISSUE_TITLE.into(),
                body: "What the todo said.\n\nSecond paragraph.".into(),
                workspace_label: Some("alpha".into()),
            },
        );
        let swept = (over.sweep)(made.as_ref().ok().and_then(|made| number_of(&made.url)));
        let made = made.unwrap();
        let swept = swept.unwrap_or_else(|e| panic!("sweeping after the case: {e}"));
        // On a live forge the issue's number and id are the forge's to give: the number is read
        // off the page the answer names, must agree with its key, and must be one the sweep
        // found open under the case's title.
        let (number, forge_ref) = match &scene.created {
            Some((number, forge_ref)) => (*number, Some(forge_ref.clone())),
            None => {
                let number = number_of(&made.url)
                    .unwrap_or_else(|| panic!("no issue number ends {}", made.url));
                let waited: std::time::Duration = live::PAUSES.iter().sum();
                assert!(
                    swept.contains(&number),
                    "#{number} was never listed open under the case's title, though the sweep \
                     waited {waited:?} for it; it closed {swept:?}"
                );
                (number, None)
            }
        };
        assert_eq!(made.key.as_str(), scene.issue_key(number));
        assert_eq!(made.url, scene.issue_url(number));
        // The answer, in the neutral model (FW-5): what a board draws the new issue's card from.
        assert_eq!(made.title, live::ISSUE_TITLE);
        assert_eq!(made.kind, work::Kind::Issue);
        assert_eq!(made.state, work::State::Open);
        let label = match kind {
            "github" => "ws:alpha",
            _ => "charter::ws::alpha",
        };
        assert_eq!(made.labels, [label]);
        assert!(!made.is_sub_issue());
        assert_eq!(
            made.milestone, None,
            "the case opens its issue in no milestone"
        );
        match forge_ref {
            Some(forge_ref) => assert_eq!(made.forge_ref, Some(ForgeRef(forge_ref))),
            None => assert!(
                made.forge_ref.as_ref().is_some_and(|r| !r.0.is_empty()),
                "{:?}",
                made.forge_ref
            ),
        }
        spent(&over);
    }

    pub fn add_comment(kind: &str, how: How) {
        let Some(over) = over(kind, "add_comment", how) else {
            return;
        };
        let scene = &over.scene;
        let api = scene.path("api");
        // An issue of its own to comment on, opened as `create` opens one, so the sweep closes it
        // on a live forge and the case can run there without a fixture issue (#5694).
        (over.sweep)(None).unwrap_or_else(|e| panic!("sweeping before the case: {e}"));
        let made = over.backend.create(
            &over.caller,
            &api,
            &NewWorkItem {
                title: live::ISSUE_TITLE.into(),
                body: "What the todo said.\n\nSecond paragraph.".into(),
                workspace_label: Some("alpha".into()),
            },
        );
        let number = made.as_ref().ok().map(|made| {
            number_of(&made.url).unwrap_or_else(|| panic!("no issue number ends {}", made.url))
        });
        let said = number.map(|number| {
            over.backend
                .add_comment(&over.caller, &api, number, "Seen again on 0.42.0.")
        });
        let swept = (over.sweep)(number);
        let made = made.unwrap();
        let (number, said) = (number.unwrap(), said.unwrap().unwrap());
        swept.unwrap_or_else(|e| panic!("sweeping after the case: {e}"));
        // GitHub answers the comment's own page, on its issue's; GitLab's note names no page, so
        // it is named by its issue and its id.
        let id = match kind {
            "github" => said.strip_prefix(&format!("{}#issuecomment-", made.url)),
            _ => said.strip_prefix(&format!("{api}#{number}, note ")),
        };
        assert!(
            id.is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit())),
            "the comment's answer: {said}"
        );
        spent(&over);
    }

    pub fn search(kind: &str, how: How) {
        let Some(over) = over(kind, "search", how) else {
            return;
        };
        let scene = &over.scene;
        let found = over
            .backend
            .search(&over.caller, &scene.path("api"), "picker crash", 5)
            .unwrap();
        // Issues only, open and closed alike, in the forge's order, each keyed as `create` keys
        // the issue it opens. GitHub's answer holds a pull request too, which is left out.
        let read: Vec<(String, String, &str, work::State)> = found
            .iter()
            .map(|i| {
                (
                    i.key.as_str().to_string(),
                    i.url.clone(),
                    i.title.as_str(),
                    i.state,
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                (
                    scene.issue_key(12),
                    scene.issue_url(12),
                    "Port the picker",
                    work::State::Open
                ),
                (
                    scene.issue_key(9),
                    scene.issue_url(9),
                    "The picker crashes on an empty list",
                    work::State::Closed
                ),
            ]
        );
        assert!(found.iter().all(|i| i.kind == work::Kind::Issue));
        spent(&over);
    }

    pub fn milestone_progress(kind: &str, how: How) {
        let Some(over) = over(kind, "milestone_progress", how) else {
            return;
        };
        let path = over.scene.path("api");
        let read = over.backend.milestone_progress(&over.caller, &path, false);
        if let How::Live = how {
            // The fixture provisions no milestones (`docs/forges.md`): whatever the repo holds,
            // the listing reads, and holds only open ones, each on the repo's own page, in
            // each forge's own words (GitHub's `/milestone/N`, GitLab's `/-/milestones/N`).
            let read = read.expect("the forge lists the open milestones");
            let page = match kind {
                "github" => format!("https://{}/{path}/milestone/", over.host),
                _ => format!("https://{}/{path}/-/milestones/", over.host),
            };
            for m in &read.listed {
                assert_eq!(m.state, "open", "{m:?}");
                assert!(m.url.starts_with(&page), "{m:?}");
            }
            spent(&over);
            return;
        }
        // The open milestones, each with its issue counts, in the forge's order: one page, not
        // full, so nothing is cut.
        let read = read.unwrap();
        assert!(!read.cut, "two milestones fill no page");
        let read = read.listed;
        let shown: Vec<_> = read
            .iter()
            .map(|m| {
                (
                    m.number,
                    m.title.as_str(),
                    m.state.as_str(),
                    m.due_on.as_deref(),
                    m.open_issues,
                    m.closed_issues,
                )
            })
            .collect();
        // What differs is each forge's own spelling: GitHub's due date is a time and GitLab's a
        // day, and each names the milestone's page and its last change its own way. GitLab's
        // `active` is open, and its counts are the milestone's issue statistics (#6476).
        let (due, url, updated) = match kind {
            "github" => (
                "2026-12-01T08:00:00Z",
                "https://github.com/acme/api/milestone/4",
                "2026-11-10T09:00:00Z",
            ),
            _ => (
                "2026-12-01",
                "https://gitlab.com/acme/api/-/milestones/4",
                "2026-11-10T09:00:00.000Z",
            ),
        };
        assert_eq!(
            shown,
            [
                (4, "M4", "open", Some(due), Some(3), Some(9)),
                (5, "M5", "open", None, Some(1), Some(0)),
            ]
        );
        assert_eq!(read[0].description, "");
        assert_eq!(read[1].description, "The next one.");
        assert_eq!(read[0].url, url);
        assert_eq!(read[0].updated_at, updated);
        spent(&over);
    }

    pub fn read(kind: &str, how: How) {
        let Some(over) = over(kind, "read", how) else {
            return;
        };
        let scene = &over.scene;
        let item = over
            .backend
            .read(&over.caller, &scene.path("api"), 12)
            .unwrap();
        // What both forges answer: the issue, its fields, and who it is assigned to.
        assert_eq!(item.key.as_str(), scene.issue_key(12));
        assert_eq!(item.url, scene.issue_url(12));
        assert_eq!(item.title, live::ISSUE_TITLE);
        assert_eq!(item.body, "What the todo said.\n\nSecond paragraph.");
        assert_eq!(item.kind, work::Kind::Issue);
        assert_eq!(item.state, work::State::Closed);
        assert_eq!(
            item.milestone.as_ref().map(|m| m.title.as_str()),
            Some("v1")
        );
        assert_eq!(item.assignees, ["octocat"]);
        let key = |number: u64| work::TrackerKey::parse(&scene.issue_key(number)).unwrap();
        // How it stands to other items, the same on both forges: GitHub's parent, sub-issue,
        // dependencies and closing pull request; GitLab's hierarchy, blocking links and closing
        // merge request.
        assert_eq!(
            item.relations,
            [
                work::Relation::Parent(key(3)),
                work::Relation::Child(key(14)),
                work::Relation::BlockedBy(key(11)),
                work::Relation::Blocks(key(15)),
                work::Relation::ClosedBy(Pr {
                    number: 20,
                    url: scene.request_url(20),
                }),
            ]
        );
        let day = |d| purlis_core::wallclock::day(2026, 10, d);
        let sprint = item.iteration.as_ref().expect("the item's iteration");
        assert_eq!(sprint.title.as_deref(), Some("Sprint 3"));
        assert_eq!((sprint.start, sprint.end), (day(5), day(18)));
        assert_eq!(item.placements.len(), 1);
        assert_eq!(item.placements[0].board_title, "Roadmap");
        // A status of the item's own, and the close reason its category gives, are asked only
        // where GitLab's work item status is known to be there: not of a self-managed GitLab,
        // which charter has not probed. There the item has its boards' status, and a closed
        // issue sits in no label list.
        let own_status = !(kind == "gitlab" && over.host != "gitlab.com");
        if own_status {
            assert_eq!(item.status.as_deref(), Some("Done"));
            assert_eq!(item.closed_as, Some(work::ClosedAs::Completed));
        } else {
            assert_eq!((item.status.as_deref(), item.closed_as), (None, None));
        }
        match kind {
            "github" => {
                assert_eq!(item.labels, ["ws:alpha"]);
                assert_eq!(item.issue_type.as_deref(), Some("Bug"));
                // An issue has no status of its own on GitHub: it is its board's.
                assert_eq!(item.placements[0].status.as_deref(), Some("Done"));
                assert_eq!(
                    item.placements[0].iteration.as_ref(),
                    Some(sprint),
                    "the item's iteration is its board's"
                );
            }
            _ => {
                assert_eq!(item.labels, ["charter::ws::alpha"]);
                // GitLab's work item type, and its own iteration and status (Premium). A closed
                // issue sits in no label list of a board, and its close reason is its status's
                // category.
                assert_eq!(item.issue_type.as_deref(), Some("Issue"));
                assert_eq!(item.placements[0].status, None);
                assert_eq!(item.placements[0].iteration, None);
            }
        }
        spent(&over);
    }
}

/// One module per forge, holding every case of [`CASES`]. `ignore = "<why>"` ignores each.
macro_rules! contract {
    ($module:ident, $forge:ident, $how:ident) => {
        contract!(@cases $module, $forge, $how,);
    };
    ($module:ident, $forge:ident, $how:ident, ignore = $why:literal) => {
        contract!(@cases $module, $forge, $how, ignore = $why);
    };
    (@cases $module:ident, $forge:ident, $how:ident, $($attr:meta)?) => {
        mod $module {
            #[test]
            $(#[$attr])?
            fn owned_lists_every_repo_of_the_owner_in_the_neutral_shape() {
                purlis_core::unsteered!();
                super::cases::owned(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn reachable_keeps_only_the_declared_owners_repos() {
                purlis_core::unsteered!();
                super::cases::reachable(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn top_level_lists_the_default_branchs_top_level_names() {
                purlis_core::unsteered!();
                super::cases::top_level(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn open_or_update_opens_one_request_when_none_is_open() {
                purlis_core::unsteered!();
                super::cases::open_or_update(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn open_draft_opens_a_draft_request_and_looks_for_none() {
                purlis_core::unsteered!();
                super::cases::open_draft(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn state_reads_a_merged_request_with_the_commit_it_landed_as() {
                purlis_core::unsteered!();
                super::cases::state(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn body_reads_the_requests_description_whole() {
                purlis_core::unsteered!();
                super::cases::body(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn head_reads_the_commit_the_base_and_the_method_the_request_merges_by() {
                purlis_core::unsteered!();
                super::cases::head(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn landing_at_reads_an_open_request_at_its_head_as_neither_merged_nor_queued() {
                purlis_core::unsteered!();
                super::cases::landing_at(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn ruleset_protects_says_a_ruleset_protects_the_branch() {
                purlis_core::unsteered!();
                super::cases::ruleset_protects(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn lock_facts_reads_a_lock_that_covers_the_default_branch() {
                purlis_core::unsteered!();
                super::cases::lock_facts(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn base_rules_gives_the_lock_and_the_required_checks_of_one_read() {
                purlis_core::unsteered!();
                super::cases::base_rules(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn forge_protects_branch_says_the_forges_own_rules_keep_the_branch() {
                purlis_core::unsteered!();
                super::cases::forge_protects_branch(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn required_checks_names_what_a_request_into_the_branch_must_pass() {
                purlis_core::unsteered!();
                super::cases::required_checks(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn reviews_lists_who_reviewed_the_request_and_of_which_commit() {
                purlis_core::unsteered!();
                super::cases::reviews(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn changes_reads_the_requests_changes_from_the_forge() {
                purlis_core::unsteered!();
                super::cases::changes(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn commits_between_counts_the_commits_one_is_ahead_of_the_other() {
                purlis_core::unsteered!();
                super::cases::commits_between(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn set_body_replaces_the_requests_description_and_nothing_else() {
                purlis_core::unsteered!();
                super::cases::set_body(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn by_head_finds_the_request_from_the_branch_with_its_head_commit() {
                purlis_core::unsteered!();
                super::cases::by_head(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn request_auto_merge_queues_the_merge_at_the_pushed_commit() {
                purlis_core::unsteered!();
                super::cases::request_auto_merge(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn merge_when_ready_merges_a_ready_request_at_the_pushed_commit() {
                purlis_core::unsteered!();
                super::cases::merge_when_ready(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn lands_through_queue_reads_whether_the_target_branch_has_a_queue() {
                purlis_core::unsteered!();
                super::cases::lands_through_queue(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn merge_at_merges_now_only_at_the_head_charter_read() {
                purlis_core::unsteered!();
                super::cases::merge_at(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn enqueue_at_puts_the_request_in_the_queue_only_at_the_head_charter_read() {
                purlis_core::unsteered!();
                super::cases::enqueue_at(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn checks_at_counts_one_passing_check_at_the_head() {
                purlis_core::unsteered!();
                super::cases::checks_at(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn annotations_reads_what_a_failed_check_found_failures_first() {
                purlis_core::unsteered!();
                super::cases::annotations(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn open_on_branch_names_the_open_requests_number() {
                purlis_core::unsteered!();
                super::cases::open_on_branch(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn ci_word_maps_the_forges_success_to_success() {
                purlis_core::unsteered!();
                super::cases::ci_word(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn support_never_reads_silence_as_yes() {
                purlis_core::unsteered!();
                super::cases::support(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn about_says_whether_the_repo_is_public_and_takes_issues() {
                purlis_core::unsteered!();
                super::cases::about(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn create_opens_an_issue_and_names_it_by_its_tracker_key_with_its_forge_ref_beside() {
                purlis_core::unsteered!();
                super::cases::create(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn read_maps_an_issue_onto_the_work_model_with_its_relations_and_boards() {
                purlis_core::unsteered!();
                super::cases::read(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn search_finds_the_repos_issues_that_match_and_no_request() {
                purlis_core::unsteered!();
                super::cases::search(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn update_changes_the_issues_fields_and_answers_it_with_its_body() {
                purlis_core::unsteered!();
                super::update::update(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn add_comment_posts_on_the_issue_and_answers_where_the_comment_is() {
                purlis_core::unsteered!();
                super::cases::add_comment(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn milestone_progress_lists_the_open_milestones_with_their_issue_counts() {
                purlis_core::unsteered!();
                super::cases::milestone_progress(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn list_reads_the_repos_items_from_a_first_fill_bounded_by_p5() {
                purlis_core::unsteered!();
                super::list::list(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn owners_to_create_under_lists_the_account_then_its_organisations() {
                purlis_core::unsteered!();
                super::cases::owners_to_create_under(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn create_repo_makes_an_empty_private_repo_under_the_owner() {
                purlis_core::unsteered!();
                super::cases::create_repo(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn delete_created_repo_deletes_the_repo_the_create_answered() {
                purlis_core::unsteered!();
                super::cases::delete_created_repo(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn keep_images_keeps_each_picture_and_answers_where_the_request_shows_it() {
                purlis_core::unsteered!();
                super::cases::keep_images(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn comment_posts_on_the_request_and_answers_the_comments_page() {
                purlis_core::unsteered!();
                super::cases::comment(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn fork_for_says_a_fork_would_be_made_under_the_account() {
                purlis_core::unsteered!();
                super::cases::fork_for(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn make_fork_makes_the_accounts_fork_and_waits_for_it() {
                purlis_core::unsteered!();
                super::cases::make_fork(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn open_draft_from_fork_opens_a_draft_from_the_forks_branch() {
                purlis_core::unsteered!();
                super::cases::open_draft_from_fork(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn by_head_from_fork_finds_only_the_forks_request() {
                purlis_core::unsteered!();
                super::cases::by_head_from_fork(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn recently_closed_lists_a_merged_request_of_the_recorded_page() {
                purlis_core::unsteered!();
                super::cases::recently_closed(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn ci_at_names_the_commit_the_word_is_about() {
                purlis_core::unsteered!();
                super::cases::ci_at(stringify!($forge), super::How::$how);
            }
            #[test]
            $(#[$attr])?
            fn open_mergeability_reads_every_open_request_in_one_read() {
                purlis_core::unsteered!();
                super::cases::open_mergeability(stringify!($forge), super::How::$how);
            }
        }
    };
}

/// The branch a publish through a fork pushes, in the fork cases.
const PUBLISHED: &str = "purlis/publish/deploy-0123456789ab";

/// The account's fork of `api`, as each forge's recording answers it.
fn the_fork(kind: &str) -> Fork {
    let id = if kind == "github" { "1296270" } else { "4242" };
    Fork::for_a_test(
        id,
        "octocat/api",
        &format!("https://{kind}.com/octocat/api.git"),
        Some("1"),
    )
}

/// A backend over `exchanges`, and their check.
fn over_these(kind: Kind, exchanges: Value) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
    let text = json!({"source": "as the fork cases' recordings", "exchanges": exchanges});
    let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
    let backend = Forge::default_of(kind).backend_over(recorded.clone());
    (backend, recorded)
}

/// `fork_for`'s recording on `kind`, with `mine` the forks GitHub lists as the account's own
/// (GitHub alone asks), and the account's repo at the fork's name answered as `there`, or never
/// asked where `there` is `None`.
fn fork_for_finding(kind: &str, mine: Value, there: Option<Value>) -> Value {
    let mut exchanges: Value =
        serde_json::from_str::<Value>(&recording(kind, "fork_for")).unwrap()["exchanges"].clone();
    let all = exchanges.as_array_mut().unwrap();
    if kind == "github" {
        all[2]["reply"]["out"] =
            json!(json!({"data": {"repository": {"forks": {"nodes": mine}}}}).to_string());
    }
    match there {
        Some(there) => {
            let last = all.len() - 1;
            all[last]["reply"] = json!({"code": 0, "out": there.to_string(), "err": ""});
        }
        None => {
            all.pop();
        }
    }
    exchanges
}

#[test]
fn a_fork_of_the_source_already_under_the_account_is_found_on_both_forges() {
    purlis_core::unsteered!();
    for (kind, mine, there) in [
        (
            Kind::GitHub,
            json!([{"databaseId": 1296270, "nameWithOwner": "octocat/api",
                    "url": "https://github.com/octocat/api", "visibility": "PUBLIC",
                    "owner": {"__typename": "User", "login": "octocat"}}]),
            None,
        ),
        (
            Kind::GitLab,
            json!([]),
            Some(
                json!({"id": 4242, "path_with_namespace": "octocat/api", "visibility": "public",
                   "web_url": "https://gitlab.com/octocat/api",
                   "http_url_to_repo": "https://gitlab.com/octocat/api.git",
                   "forked_from_project": {"id": 1, "path_with_namespace": "acme/api"}}),
            ),
        ),
    ] {
        let name = kind.word();
        let (backend, recorded) = over_these(kind, fork_for_finding(name, mine, there));
        let Ok(ForkPlace::Yours(fork)) = backend.fork_for(&caller(), "acme/api") else {
            panic!("{name}: the fork is not found");
        };
        assert_eq!(fork.path(), "octocat/api", "{name}");
        assert_eq!(
            fork.clone_url(),
            format!("https://{name}.com/octocat/api.git")
        );
        spent(&recorded);
    }
}

/// A GitHub fork the person renamed is theirs all the same, and found by what GitHub lists.
#[test]
fn a_github_fork_the_person_renamed_is_found() {
    purlis_core::unsteered!();
    let mine = json!([{"databaseId": 7, "nameWithOwner": "octocat/our-api",
                       "url": "https://github.com/octocat/our-api", "visibility": "PRIVATE",
                       "owner": {"__typename": "User", "login": "octocat"}}]);
    let (backend, recorded) = over_these(Kind::GitHub, fork_for_finding("github", mine, None));
    let Ok(ForkPlace::Yours(fork)) = backend.fork_for(&caller(), "acme/api") else {
        panic!("the renamed fork is not found");
    };
    assert_eq!(fork.path(), "octocat/our-api");
    assert_eq!(fork.visibility(), Visibility::Private);
    spent(&recorded);
}

#[test]
fn a_repo_under_the_accounts_name_that_is_not_the_sources_fork_is_taken_on_both_forges() {
    purlis_core::unsteered!();
    for (kind, there) in [
        // Not a fork at all.
        (
            Kind::GitHub,
            json!({"id": 5, "full_name": "octocat/api", "fork": false, "visibility": "public",
                   "html_url": "https://github.com/octocat/api",
                   "clone_url": "https://github.com/octocat/api.git"}),
        ),
        // A fork, of another repo.
        (
            Kind::GitLab,
            json!({"id": 5, "path_with_namespace": "octocat/api", "visibility": "public",
                   "web_url": "https://gitlab.com/octocat/api",
                   "http_url_to_repo": "https://gitlab.com/octocat/api.git",
                   "forked_from_project": {"id": 77, "path_with_namespace": "other/api"}}),
        ),
    ] {
        let name = kind.word();
        let (backend, recorded) = over_these(kind, fork_for_finding(name, json!([]), Some(there)));
        assert_eq!(
            backend.fork_for(&caller(), "acme/api"),
            Ok(ForkPlace::Taken {
                path: "octocat/api".into()
            }),
            "{name}"
        );
        spent(&recorded);
    }
}

#[test]
fn a_github_fork_answered_for_another_repo_is_refused() {
    purlis_core::unsteered!();
    let mut exchanges: Value = serde_json::from_str::<Value>(&recording("github", "make_fork"))
        .unwrap()["exchanges"]
        .clone();
    exchanges[0]["reply"]["out"] = json!(
        json!({"id": 9, "full_name": "octocat/other", "fork": true, "visibility": "public",
               "html_url": "https://github.com/octocat/other",
               "clone_url": "https://github.com/octocat/other.git",
               "parent": {"id": 3, "full_name": "acme/other"}})
        .to_string()
    );
    let (backend, _) = over_these(Kind::GitHub, exchanges);
    let refused = backend.make_fork(&caller(), "acme/api").unwrap_err();
    assert!(
        refused.to_string().contains("not a fork of acme/api"),
        "{refused}"
    );
}

#[test]
fn a_gitlab_fork_whose_copy_failed_is_refused() {
    purlis_core::unsteered!();
    let mut exchanges: Value = serde_json::from_str::<Value>(&recording("gitlab", "make_fork"))
        .unwrap()["exchanges"]
        .clone();
    let mut failed: Value =
        serde_json::from_str(exchanges[1]["reply"]["out"].as_str().unwrap()).unwrap();
    failed["import_status"] = json!("failed");
    exchanges[1]["reply"]["out"] = json!(failed.to_string());
    let (backend, _) = over_these(Kind::GitLab, exchanges);
    let refused = backend.make_fork(&caller(), "acme/api").unwrap_err();
    assert!(refused.to_string().contains("copy failed"), "{refused}");
}

/// The two pictures the browser proof cases keep, as the recordings carry them.
fn proof_images() -> Vec<purlis_core::forge::pr::Image> {
    vec![
        purlis_core::forge::pr::Image {
            name: "browser-proof-1.png".into(),
            png: b"\x89PNG\r\n\x1a\none".to_vec(),
        },
        purlis_core::forge::pr::Image {
            name: "browser-proof-2.png".into(),
            png: b"\x89PNG\r\n\x1a\ntwo".to_vec(),
        },
    ]
}

/// GitHub's first proof on a request: the branch is not there, so its commit has no parent and
/// the branch is made at it, never on top of anything of the repo's own (#2026).
#[test]
fn githubs_first_proof_on_a_request_starts_a_branch_with_no_parent() {
    purlis_core::unsteered!();
    let text = recording("github", "keep_images.first");
    let recorded = Arc::new(Recorded::parse(&text).unwrap());
    let backend = Forge::default_of(Kind::GitHub).backend_over(recorded.clone());
    let pr = Pr {
        number: 12,
        url: String::new(),
    };
    let commit = "6".repeat(40);
    assert_eq!(
        backend.keep_images(&caller(), "acme/api", &pr, &proof_images()),
        Ok(vec![
            format!("https://github.com/acme/api/raw/{commit}/browser-proof-1.png"),
            format!("https://github.com/acme/api/raw/{commit}/browser-proof-2.png"),
        ])
    );
    spent(&recorded);
}

/// A proof branch somebody else made first, holding a workflow beside a picture, or ending in a
/// merge, is never built on: refused before anything is written, so nothing of it is carried
/// into the person's push (#2026).
#[test]
fn a_proof_branch_purlis_did_not_make_is_never_built_on() {
    purlis_core::unsteered!();
    for scene in ["planted", "merge"] {
        let text = recording("github", &format!("keep_images.{scene}"));
        let recorded = Arc::new(Recorded::parse(&text).unwrap());
        let backend = Forge::default_of(Kind::GitHub).backend_over(recorded.clone());
        let pr = Pr {
            number: 12,
            url: String::new(),
        };
        let kept = backend.keep_images(&caller(), "acme/api", &pr, &proof_images());
        assert_eq!(
            kept.map_err(|why| why.said().to_string()),
            Err(
                "the branch purlis/browser-proof/pr-12 of acme/api holds what purlis did not \
                 put there, so no proof is added to it"
                    .to_string()
            ),
            "{scene}"
        );
        spent(&recorded);
    }
}

contract!(github, github, Recorded);
contract!(gitlab, gitlab, Recorded);
// The native transport, against a server answering the same recordings over HTTP: on each
// forge's own instance, and on a self-managed instance of each: a GitHub Enterprise Server and a
// self-managed GitLab (ADR 0070 §7: it gates every change).
contract!(github_native, github, Native);
contract!(gitlab_native, gitlab, Native);
contract!(github_self_managed, github, SelfManaged);
contract!(gitlab_self_managed, gitlab, SelfManaged);
// The live run: the same cases against a real forge (FG-4). Only the nightly holds the tokens.
contract!(
    github_live,
    github,
    Live,
    ignore = "live: a real github.com repo; run by .github/workflows/forge-live.yml"
);
contract!(
    gitlab_live,
    gitlab,
    Live,
    ignore = "live: a real gitlab.com repo; run by .github/workflows/forge-live.yml"
);

/// The method names of one `pub trait <name> { … }` block in `backend.rs`.
fn methods_of(source: &str, name: &str) -> Vec<String> {
    let start = source
        .find(&format!("pub trait {name} {{"))
        .unwrap_or_else(|| panic!("backend.rs declares no trait {name}"));
    let body = &source[start..];
    let end = body.find("\n}\n").expect("the trait's closing brace");
    body[..end]
        .lines()
        .filter_map(|line| line.trim().strip_prefix("fn "))
        .map(|rest| rest.split('(').next().unwrap().trim().to_string())
        .collect()
}

#[test]
fn every_method_of_the_seam_has_a_case_on_both_forges() {
    purlis_core::unsteered!();
    let source =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("src/forge/backend.rs"))
            .unwrap();
    let mut methods: Vec<String> = ["Repos", "Making", "Requests", "Capabilities", "WorkItems"]
        .iter()
        .flat_map(|t| methods_of(&source, t))
        .collect();
    methods.sort();
    let mut cases: Vec<String> = CASES.iter().map(|c| c.to_string()).collect();
    cases.sort();
    assert_eq!(
        methods, cases,
        "a seam method with no contract case, or the reverse"
    );
    for kind in ["github", "gitlab"] {
        for &case in CASES {
            let file = recordings().join(kind).join(format!("{case}.json"));
            assert!(file.is_file(), "no {kind} recording for {case}");
        }
    }
    // The macro gives both forges the same tests; this file holds exactly one instantiation per
    // forge, so neither can drift from the other.
    let me = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/it/forge_contract.rs"),
    )
    .unwrap();
    for kind in ["github", "gitlab"] {
        assert_eq!(
            me.matches(&format!("contract!({kind}, {kind}, Recorded);"))
                .count(),
            1,
            "{kind} is instantiated once"
        );
    }
    for (module, kind, how) in [
        ("github_native", "github", "Native"),
        ("gitlab_native", "gitlab", "Native"),
        ("github_self_managed", "github", "SelfManaged"),
        ("gitlab_self_managed", "gitlab", "SelfManaged"),
    ] {
        assert_eq!(
            me.matches(&format!("contract!({module}, {kind}, {how});"))
                .count(),
            1,
            "the native transport runs every case: {module}"
        );
    }
    // The live run (FG-4) is the same macro over a real forge: one instantiation per forge, ignored
    // so that only the nightly, which holds the tokens, asks for it.
    let flat: String = me.split_whitespace().collect();
    for kind in ["github", "gitlab"] {
        assert_eq!(
            flat.matches(&format!("contract!({kind}_live,{kind},Live,ignore="))
                .count(),
            1,
            "the live run runs every case on {kind}"
        );
    }
}

/// The recordings of one forge's own scene beside a case's, each read by a test of its own:
/// `<case>.<scene>.json`.
const SCENES: &[(&str, &str, &str)] = &[
    ("github", "reviews", "kinds"),
    ("github", "reviews", "bad_commit"),
    ("github", "reviews", "pages"),
    ("github", "reviews", "too_many"),
    ("github", "changes", "whole"),
    ("github", "changes", "cut"),
    ("github", "ruleset_protects", "housekeeping"),
    ("github", "ruleset_protects", "classic"),
    ("github", "ruleset_protects", "slash"),
    ("github", "ruleset_protects", "not_found"),
    ("github", "ruleset_protects", "forbidden"),
    ("gitlab", "ruleset_protects", "none"),
    ("gitlab", "ruleset_protects", "fix_404"),
    ("gitlab", "ruleset_protects", "wildcard"),
    ("gitlab", "ruleset_protects", "unprotected"),
    ("github", "forge_protects_branch", "creation"),
    ("github", "forge_protects_branch", "classic"),
    ("github", "forge_protects_branch", "new"),
    ("github", "forge_protects_branch", "not_admin"),
    ("github", "forge_protects_branch", "unprotected"),
    ("github", "forge_protects_branch", "failed"),
    ("github", "forge_protects_branch", "workflows"),
    ("github", "forge_protects_branch", "code_scanning"),
    ("github", "forge_protects_branch", "unknown_type"),
    ("gitlab", "forge_protects_branch", "wildcard"),
    ("gitlab", "forge_protects_branch", "none"),
    ("gitlab", "forge_protects_branch", "failed"),
    ("gitlab", "forge_protects_branch", "forbidden"),
    ("gitlab", "forge_protects_branch", "forbidden_new"),
    ("gitlab", "forge_protects_branch", "paged"),
    ("gitlab", "forge_protects_branch", "group_new"),
    ("gitlab", "forge_protects_branch", "group_made"),
    ("gitlab", "forge_protects_branch", "group_unread_made"),
    ("gitlab", "forge_protects_branch", "group_open"),
    ("gitlab", "forge_protects_branch", "group_flagged"),
    ("github", "keep_images", "first"),
    ("github", "keep_images", "planted"),
    ("github", "keep_images", "merge"),
    ("gitlab", "request_auto_merge", "train"),
    ("gitlab", "request_auto_merge", "train_pre19"),
    ("gitlab", "request_auto_merge", "unknown_train"),
    ("gitlab", "lands_through_queue", "unknown_train"),
    ("gitlab", "lands_through_queue", "community_edition"),
    ("github", "merge_when_ready", "pending"),
    ("github", "merge_when_ready", "failing"),
    ("github", "merge_when_ready", "no_checks"),
    ("github", "merge_when_ready", "expected"),
    ("github", "merge_when_ready", "expected_own"),
    ("github", "merge_when_ready", "late_failure"),
    ("github", "merge_when_ready", "cancelled"),
    ("github", "merge_when_ready", "passed_quietly"),
    ("github", "merge_when_ready", "unrequired"),
    ("github", "merge_when_ready", "queue"),
    ("gitlab", "merge_when_ready", "pending"),
    ("gitlab", "merge_when_ready", "failing"),
    ("gitlab", "merge_when_ready", "no_checks"),
    ("gitlab", "merge_when_ready", "expected"),
    ("gitlab", "merge_when_ready", "late_failure"),
    ("gitlab", "merge_when_ready", "cancelled"),
    ("gitlab", "merge_when_ready", "skipped"),
    ("gitlab", "merge_when_ready", "external"),
    ("gitlab", "merge_when_ready", "unrequired"),
    ("gitlab", "merge_when_ready", "queue"),
    ("gitlab", "merge_when_ready", "unknown_train"),
    ("github", "recently_closed", "unchanged"),
    ("gitlab", "recently_closed", "unchanged"),
    ("github", "request_auto_merge", "unprotected"),
    ("github", "enqueue_at", "awaiting_checks"),
];

/// Every recording names a case of [`CASES`], by its stem with or without `.self_managed`, or
/// is one of [`SCENES`], or is one of the forge's lock scenes ([`lock::scenes`]). A self-managed override
/// whose case was renamed would otherwise go unread, and the self-managed run would quietly fall
/// back to the case's main recording.
#[test]
fn every_recording_on_both_forges_names_a_case() {
    purlis_core::unsteered!();
    for kind in ["github", "gitlab"] {
        let dir = recordings().join(kind);
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            let stem = name
                .strip_suffix(".json")
                .unwrap_or_else(|| panic!("{kind}: {name} is no recording"));
            if SCENES
                .iter()
                .any(|(k, case, scene)| *k == kind && stem == format!("{case}.{scene}"))
            {
                continue;
            }
            if stem
                .strip_prefix("lock.")
                .is_some_and(|scene| lock::scenes(kind).contains(&scene))
            {
                continue;
            }
            let case = stem.strip_suffix(".self_managed").unwrap_or(stem);
            assert!(
                CASES.contains(&case),
                "{kind}: {name} names no case of the contract"
            );
        }
    }
}

/// Every scene of [`SCENES`] is listed once, for a case of [`CASES`], and its recording is on
/// disk: a scene whose file was renamed or deleted fails here, not only in its own test.
#[test]
fn every_scene_is_listed_once_and_its_recording_is_on_disk() {
    purlis_core::unsteered!();
    let mut seen = std::collections::HashSet::new();
    for &(kind, case, scene) in SCENES {
        assert!(
            seen.insert((kind, case, scene)),
            "{kind}: {case}.{scene} is listed twice"
        );
        assert!(CASES.contains(&case), "{kind}: {case} is no case");
        let file = recordings().join(kind).join(format!("{case}.{scene}.json"));
        assert!(file.is_file(), "{kind}: no recording for {case}.{scene}");
    }
}

/// A self-managed override that is not there is no override; one that is there but cannot be
/// read fails the case rather than passing it on the main recording.
#[test]
fn a_self_managed_override_that_cannot_be_read_fails_rather_than_falling_back() {
    purlis_core::unsteered!();
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(
        own_recording(&dir.path().join("absent.self_managed.json")),
        None
    );
    let file = dir.path().join("there.self_managed.json");
    std::fs::write(&file, "{}").unwrap();
    assert_eq!(own_recording(&file).as_deref(), Some("{}"));
    // A directory in the file's place is there, and reading it is an error, not a miss.
    let unreadable = dir.path().join("dir.self_managed.json");
    std::fs::create_dir(&unreadable).unwrap();
    let said = std::panic::catch_unwind(|| own_recording(&unreadable));
    assert!(
        said.is_err(),
        "an unreadable override passed as no override"
    );
}

/// A case the live run does not run says why, and names the ticket that will run it (ADR 0070
/// §7: a test is never skipped silently). It is said per forge, each row once, and the paid-tier
/// parts are said apart and never counted as tested.
#[test]
fn every_case_the_live_run_leaves_out_says_why_and_names_its_ticket() {
    purlis_core::unsteered!();
    let ticket = regex::Regex::new(r"#\d+\b").unwrap();
    let mut seen = std::collections::HashSet::new();
    for &(case, kind, why) in NOT_LIVE {
        assert!(CASES.contains(&case), "{case} is no case of the contract");
        assert!(
            seen.insert((case, kind)),
            "{case} is left out twice on {kind:?}"
        );
        assert!(!why.trim().is_empty(), "{case}: no reason");
        assert!(
            ticket.is_match(why),
            "{case}: the reason names no ticket: {why}"
        );
    }
    let mut tiered = std::collections::HashSet::new();
    for &(case, kind, why) in UNVERIFIED_TIER {
        assert!(CASES.contains(&case), "{case} is no case of the contract");
        assert!(
            tiered.insert((case, kind)),
            "{case} is a paid-tier part twice on {kind:?}"
        );
        assert!(!why.trim().is_empty(), "{case}: no paid-tier reason");
        assert!(
            ticket.is_match(why),
            "{case}: the paid-tier reason names no ticket: {why}"
        );
        assert!(
            not_live(kind, case).is_some(),
            "{case} is a paid-tier part on {kind:?} and must stay out of the live run until its \
             free-tier part runs"
        );
    }
    for kind in [Kind::GitHub, Kind::GitLab] {
        let left_out = NOT_LIVE.iter().filter(|(_, k, _)| *k == kind).count();
        assert!(
            left_out < CASES.len() / 2,
            "the live run leaves out most of the contract on {kind:?}"
        );
    }
}

/// On GitHub the live run leaves out nine cases (spec §7): the eight that need only the
/// fixture went live with the per-run scene (A7b, #8839), and each has a plan or, for
/// `annotations`, the fixture's `charter/red`. `update` (W11) waits for an issue and a
/// milestone made per run (#8841).
#[test]
fn github_leaves_out_nine_cases_and_runs_the_eight_the_per_run_scene_unblocks() {
    purlis_core::unsteered!();
    let mut left: Vec<_> = NOT_LIVE
        .iter()
        .filter(|(_, k, _)| *k == Kind::GitHub)
        .map(|(c, _, _)| *c)
        .collect();
    left.sort_unstable();
    assert_eq!(
        left,
        [
            "base_rules",
            "create_repo",
            "delete_created_repo",
            "lock_facts",
            "make_fork",
            "open_draft_from_fork",
            "read",
            "search",
            "update"
        ]
    );
    for case in [
        "open_draft",
        "merge_when_ready",
        "merge_at",
        "request_auto_merge",
        "comment",
        "keep_images",
        "annotations",
        "enqueue_at",
        "recently_closed",
    ] {
        assert!(CASES.contains(&case));
        assert_eq!(not_live(Kind::GitHub, case), None, "{case} is live");
        assert_eq!(
            live::plan(Kind::GitHub, case).is_some(),
            case != "annotations",
            "{case}: a mutating case has a per-run plan, and annotations reads charter/red"
        );
    }
    // Every case with a plan mutates, and none of them is left out on GitHub.
    for &case in CASES {
        if live::plan(Kind::GitHub, case).is_some() {
            assert_eq!(not_live(Kind::GitHub, case), None, "{case}");
        }
    }
}

/// On GitLab the live run leaves out ten cases: the six that would mutate the fixture's open
/// merge request run on a per-run scene of their own, as on GitHub (G2, #8842), and of the
/// mutating cases only `enqueue_at` stays out, with no `queue` and no merge train on the free
/// tier. The three cases born since G2 run too (G3b): `list` and `milestone_progress` read
/// whatever `api` holds, and `update` changes an issue and a milestone made per run.
/// `recently_closed` runs on a per-run scene too, as on GitHub: it merges its own request, so
/// the closed list it reads names one the run merged (run 51323144086).
#[test]
fn gitlab_leaves_out_ten_cases_and_runs_the_six_its_per_run_scene_unblocks() {
    purlis_core::unsteered!();
    let mut left: Vec<_> = NOT_LIVE
        .iter()
        .filter(|(_, k, _)| *k == Kind::GitLab)
        .map(|(c, _, _)| *c)
        .collect();
    left.sort_unstable();
    assert_eq!(
        left,
        [
            "annotations",
            "base_rules",
            "create_repo",
            "delete_created_repo",
            "enqueue_at",
            "lock_facts",
            "make_fork",
            "open_draft_from_fork",
            "read",
            "search",
        ]
    );
    // Born since G2 (W2, W11, #6476) and live since G3b: two that read, and one that writes
    // only to the issue and milestone its run makes, never to a request.
    for case in ["list", "milestone_progress", "update"] {
        assert_eq!(not_live(Kind::GitLab, case), None, "{case} is live");
        assert_eq!(live::plan(Kind::GitLab, case), None, "{case}: no request");
        assert_eq!(live::makes_item(Kind::GitLab, case), case == "update");
    }
    // GitHub's `update` waits for its fixture (#8841): no per-run issue is made there.
    assert!(!live::makes_item(Kind::GitHub, "update"));
    for case in [
        "open_draft",
        "request_auto_merge",
        "merge_when_ready",
        "merge_at",
        "keep_images",
        "comment",
        "recently_closed",
    ] {
        assert_eq!(not_live(Kind::GitLab, case), None, "{case} is live");
        let plan = live::plan(Kind::GitLab, case);
        assert!(plan.is_some(), "{case}: a mutating case has a per-run plan");
        assert_eq!(plan, live::plan(Kind::GitHub, case), "{case}: as on GitHub");
    }
    assert_eq!(live::plan(Kind::GitLab, "enqueue_at"), None);
    for &case in CASES {
        if live::plan(Kind::GitLab, case).is_some() {
            assert_eq!(not_live(Kind::GitLab, case), None, "{case}");
        }
    }
}

/// A case's per-run scene (`live.rs`, spec §7), made and ended against a fixture that answers
/// as each forge's REST API does (GitHub REST `2022-11-28`; GitLab's REST docs for branches,
/// commits and merge requests): the same plan, the same branches and request, each in its
/// forge's own words, and on GitLab, where deleting a branch closes no merge request, a
/// clean-up that closes what is still open from the run's head.
mod the_per_run_scene_by_kind {
    use super::live::{self, Made, Sweeping};
    use super::*;
    use purlis_core::forge::transport::{Call, Endpoint, Field};
    use std::cell::RefCell;

    const MAIN: &str = "1111111111111111111111111111111111111111";
    const HEAD: &str = "2222222222222222222222222222222222222222";
    const RUN: &str = "7-1";

    /// A fixture of `kind` holding `fixture/api`. It refuses the first write whose path holds
    /// `refuse`, lists `open_from_head` as the merge requests open from any head, and keeps
    /// every call as `METHOD path`.
    struct Fixture {
        kind: Kind,
        refuse: Option<&'static str>,
        open_from_head: Vec<u64>,
        calls: RefCell<Vec<String>>,
        writes: RefCell<Vec<Call>>,
    }

    impl Fixture {
        fn new(kind: Kind) -> Self {
            Self {
                kind,
                refuse: None,
                open_from_head: Vec::new(),
                calls: RefCell::default(),
                writes: RefCell::default(),
            }
        }

        fn get(&self, path: &str) -> Result<Value, String> {
            self.calls.borrow_mut().push(format!("GET {path}"));
            match self.kind {
                Kind::GitHub if path == "repos/fixture/api/git/ref/heads/main" => {
                    Ok(json!({"ref": "refs/heads/main", "object": {"sha": MAIN}}))
                }
                Kind::GitLab if path == "projects/fixture%2Fapi/repository/branches/main" => {
                    Ok(json!({"name": "main", "protected": true, "commit": {"id": MAIN}}))
                }
                Kind::GitLab
                    if path.starts_with(
                        "projects/fixture%2Fapi/merge_requests?state=opened&source_branch=",
                    ) =>
                {
                    Ok(Value::from(
                        self.open_from_head
                            .iter()
                            .map(|n| json!({"iid": n, "state": "opened"}))
                            .collect::<Vec<_>>(),
                    ))
                }
                _ => Err(format!("{path}: 404 Not Found")),
            }
        }

        fn write(&self, call: &Call) -> Result<Value, String> {
            let Endpoint::Rest {
                method: Some(method),
                path,
            } = &call.endpoint
            else {
                return Err("not a REST write".into());
            };
            self.calls
                .borrow_mut()
                .push(format!("{} {path}", method.word()));
            self.writes.borrow_mut().push(call.clone());
            if self.refuse.is_some_and(|r| path.contains(r)) {
                return Err(format!("{path}: 403 Forbidden"));
            }
            let field = |name: &str| {
                call.fields.iter().find_map(|f| match f {
                    Field::Text(n, v) if n == name => Some(v.clone()),
                    _ => None,
                })
            };
            Ok(match (self.kind, method.word(), path.rsplit('/').next()) {
                (Kind::GitHub, "POST", Some("refs")) => json!({"ref": field("ref")}),
                (Kind::GitHub, "PUT", _) => json!({"commit": {"sha": HEAD}}),
                (Kind::GitHub, "POST", Some("pulls")) => json!({"number": 31}),
                (Kind::GitLab, "POST", Some("branches")) => json!({"name": field("branch")}),
                (Kind::GitLab, "POST", Some("commits")) => json!({"id": HEAD}),
                (Kind::GitLab, "POST", Some("merge_requests")) => json!({"iid": 31}),
                (Kind::GitLab, "POST", Some("milestones")) => {
                    json!({"id": 901, "iid": 3, "title": field("title")})
                }
                (Kind::GitLab, "POST", Some("issues")) => json!({"id": 84044, "iid": 44}),
                _ => Value::Null,
            })
        }

        fn make(&self, case: &str) -> (Result<scene::PerRun, String>, Made) {
            let mut made = Made::default();
            let plan = live::plan(self.kind, case).expect("a mutating case");
            let got = live::make_per_run(
                self.kind,
                "fixture",
                RUN,
                case,
                plan,
                &|p| self.get(p),
                &|c| self.write(c),
                &mut made,
            );
            (got, made)
        }

        fn clean(&self, case: &str, made: &Made) -> Vec<String> {
            let plan = live::plan(self.kind, case).expect("a mutating case");
            live::clean_up(
                self.kind,
                "fixture",
                plan.repo,
                made,
                plan.through_queue,
                &|p| self.get(p),
                &|c| self.write(c),
            )
        }

        /// The calls since `from`.
        fn calls_from(&self, from: usize) -> Vec<String> {
            self.calls.borrow()[from..].to_vec()
        }

        fn fields_of(&self, ending: &str) -> Vec<Field> {
            self.writes
                .borrow()
                .iter()
                .find(|c| matches!(&c.endpoint, Endpoint::Rest { path, .. } if path.ends_with(ending)))
                .map(|c| c.fields.clone())
                .unwrap_or_default()
        }
    }

    fn per_run(case: &str, number: Option<u64>) -> scene::PerRun {
        scene::PerRun {
            repo: "api".into(),
            base: format!("live/{RUN}/{case}/base"),
            head_branch: format!("live/{RUN}/{case}/head"),
            head: HEAD.into(),
            number,
            queue: false,
        }
    }

    #[test]
    fn on_gitlab_the_run_makes_its_branches_commit_and_merge_request_in_gitlabs_words() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(Kind::GitLab);
        let (got, made) = fixture.make("merge_at");
        assert_eq!(got, Ok(per_run("merge_at", Some(31))));
        assert_eq!(
            fixture.calls_from(0),
            [
                "GET projects/fixture%2Fapi/repository/branches/main",
                "POST projects/fixture%2Fapi/repository/branches",
                "POST projects/fixture%2Fapi/repository/branches",
                "POST projects/fixture%2Fapi/repository/commits",
                "POST projects/fixture%2Fapi/merge_requests",
            ]
        );
        assert_eq!(
            fixture.writes.borrow()[0].fields,
            [
                Field::text("branch", "live/7-1/merge_at/base"),
                Field::text("ref", MAIN)
            ]
        );
        let commit = fixture.fields_of("repository/commits");
        for want in [
            Field::text("branch", "live/7-1/merge_at/head"),
            Field::text("actions[][action]", "create"),
            Field::text("actions[][file_path]", "live-7-1-merge_at.txt"),
        ] {
            assert!(commit.contains(&want), "{want:?} in {commit:?}");
        }
        // The machine user's own commit: no author is named for it.
        assert!(
            !commit
                .iter()
                .any(|f| matches!(f, Field::Text(n, _) if n.starts_with("author_"))),
            "{commit:?}"
        );
        let request = fixture.fields_of("/merge_requests");
        assert_eq!(
            request[..2],
            [
                Field::text("source_branch", "live/7-1/merge_at/head"),
                Field::text("target_branch", "live/7-1/merge_at/base")
            ]
        );
        assert_eq!(
            made,
            Made {
                number: Some(31),
                branches: vec![
                    "live/7-1/merge_at/base".into(),
                    "live/7-1/merge_at/head".into()
                ]
            }
        );
    }

    /// GitLab's `merge_when_ready` head is given one passing commit status, which GitLab keeps
    /// as an external pipeline that passed, as the case and its recording have it. Its head is
    /// cut from `main`, which holds no pipeline file, and the fixture's `charter/save` ran a
    /// pipeline. Given only that, purlis waits for checks unless the project record it reads
    /// proves that none will run, and the fixture's Developer is not given that proof (forge-live
    /// run 49233911744). The status is set at the head's commit, on the head branch, before the
    /// request opens, so it is the request's head pipeline. No job runs, so no runner or verified
    /// account is needed. No other case's head is given one, and the GitHub twin's case has no
    /// sign to wait on.
    #[test]
    fn on_gitlab_merge_when_readys_head_is_given_one_passing_status_and_no_other_case_is() {
        purlis_core::unsteered!();
        let ready = Fixture::new(Kind::GitLab);
        let (got, _) = ready.make("merge_when_ready");
        assert_eq!(got, Ok(per_run("merge_when_ready", Some(31))));
        assert_eq!(
            ready.calls_from(0),
            [
                "GET projects/fixture%2Fapi/repository/branches/main",
                "POST projects/fixture%2Fapi/repository/branches",
                "POST projects/fixture%2Fapi/repository/branches",
                "POST projects/fixture%2Fapi/repository/commits",
                &format!("POST projects/fixture%2Fapi/statuses/{HEAD}"),
                "POST projects/fixture%2Fapi/merge_requests",
            ]
        );
        assert_eq!(
            ready.fields_of(&format!("statuses/{HEAD}")),
            [
                Field::text("state", "success"),
                Field::text("ref", "live/7-1/merge_when_ready/head"),
                Field::text("name", live::PASSING_STATUS),
            ]
        );
        // The head's commit holds the run's own file and nothing else: no pipeline file.
        let commit = ready.fields_of("repository/commits");
        assert_eq!(
            commit
                .iter()
                .filter(|f| matches!(f, Field::Text(n, _) if n == "actions[][file_path]"))
                .collect::<Vec<_>>(),
            [&Field::text(
                "actions[][file_path]",
                "live-7-1-merge_when_ready.txt"
            )]
        );
        for case in [
            "merge_at",
            "request_auto_merge",
            "comment",
            "keep_images",
            "open_draft",
        ] {
            let other = Fixture::new(Kind::GitLab);
            let _ = other.make(case);
            assert!(
                !other.calls_from(0).iter().any(|c| c.contains("/statuses/")),
                "{case}: {:?}",
                other.calls_from(0)
            );
        }
        // GitHub's twin is given none.
        let github = Fixture::new(Kind::GitHub);
        let _ = github.make("merge_when_ready");
        assert!(
            !github
                .calls_from(0)
                .iter()
                .any(|call| call.contains("/statuses/") || call.contains(".github")),
            "{:?}",
            github.calls_from(0)
        );
    }

    #[test]
    fn on_github_the_same_plan_makes_the_same_scene_in_githubs_words() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(Kind::GitHub);
        let (got, made) = fixture.make("merge_at");
        assert_eq!(got, Ok(per_run("merge_at", Some(31))));
        assert_eq!(
            fixture.calls_from(0),
            [
                "GET repos/fixture/api/git/ref/heads/main",
                "POST repos/fixture/api/git/refs",
                "POST repos/fixture/api/git/refs",
                "PUT repos/fixture/api/contents/live-7-1-merge_at.txt",
                "POST repos/fixture/api/pulls",
            ]
        );
        let from = fixture.calls.borrow().len();
        assert!(fixture.clean("merge_at", &made).is_empty());
        assert_eq!(
            fixture.calls_from(from),
            [
                "PATCH repos/fixture/api/pulls/31",
                "DELETE repos/fixture/api/git/refs/heads/live/7-1/merge_at/base",
                "DELETE repos/fixture/api/git/refs/heads/live/7-1/merge_at/head",
            ]
        );
    }

    /// GitHub's `keep_images` writes a proof branch, which the run deletes with its own; GitLab
    /// keeps the images as uploads, with no branch to delete.
    #[test]
    fn only_github_holds_a_proof_branch_for_the_run_to_delete() {
        purlis_core::unsteered!();
        let github = Fixture::new(Kind::GitHub);
        let (_, made) = github.make("keep_images");
        assert_eq!(
            made.branches.last().map(String::as_str),
            Some("purlis/browser-proof/pr-31")
        );
        let gitlab = Fixture::new(Kind::GitLab);
        let (_, made) = gitlab.make("keep_images");
        assert_eq!(
            made.branches,
            ["live/7-1/keep_images/base", "live/7-1/keep_images/head"]
        );
    }

    /// Deleting a source branch closes no merge request on GitLab: the draft `open_draft`
    /// opened itself, which the run has no number of, is found by its head and closed first.
    #[test]
    fn on_gitlab_the_clean_up_closes_what_is_open_from_the_runs_head_then_deletes_its_branches() {
        purlis_core::unsteered!();
        let mut fixture = Fixture::new(Kind::GitLab);
        let (got, made) = fixture.make("open_draft");
        assert_eq!(got, Ok(per_run("open_draft", None)));
        assert!(
            !fixture
                .calls_from(0)
                .iter()
                .any(|c| c.ends_with("/merge_requests")),
            "the case opens its own draft"
        );
        fixture.open_from_head = vec![44];
        let from = fixture.calls.borrow().len();
        assert_eq!(fixture.clean("open_draft", &made), Vec::<String>::new());
        assert_eq!(
            fixture.calls_from(from),
            [
                "GET projects/fixture%2Fapi/merge_requests?state=opened&source_branch=\
                 live%2F7-1%2Fopen_draft%2Fhead&per_page=100",
                "PUT projects/fixture%2Fapi/merge_requests/44",
                "DELETE projects/fixture%2Fapi/repository/branches/live%2F7-1%2Fopen_draft%2Fbase",
                "DELETE projects/fixture%2Fapi/repository/branches/live%2F7-1%2Fopen_draft%2Fhead",
            ]
        );
        assert_eq!(
            fixture.writes.borrow().iter().rev().nth(2).unwrap().fields,
            [Field::text("state_event", "close")]
        );
    }

    /// A merge request the case merged is no longer open, so GitLab does not list it and it is
    /// not closed again; one the listing cannot be read for is closed by the run's own number.
    #[test]
    fn on_gitlab_a_merged_request_is_left_and_an_unread_listing_falls_back_to_the_runs_number() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(Kind::GitLab);
        let (_, made) = fixture.make("merge_at");
        let from = fixture.calls.borrow().len();
        assert!(fixture.clean("merge_at", &made).is_empty());
        assert!(
            !fixture
                .calls_from(from)
                .iter()
                .any(|c| c.starts_with("PUT")),
            "{:?}",
            fixture.calls_from(from)
        );
        // A listing that fails: the run closes its own request and says what it could not read.
        let failed = live::clean_up(
            Kind::GitLab,
            "fixture",
            "api",
            &made,
            false,
            &|p| Err(format!("{p}: 502 Bad Gateway")),
            &|c| fixture.write(c),
        );
        assert_eq!(failed.len(), 1, "{failed:?}");
        assert!(failed[0].contains("listing the requests"), "{failed:?}");
        assert!(
            fixture
                .calls_from(from)
                .contains(&"PUT projects/fixture%2Fapi/merge_requests/31".to_string())
        );
    }

    /// A step that fails leaves in `made` what the steps before it made, for the clean-up.
    #[test]
    fn a_step_gitlab_refuses_still_leaves_what_was_made_to_clean_up() {
        purlis_core::unsteered!();
        let mut fixture = Fixture::new(Kind::GitLab);
        fixture.refuse = Some("repository/commits");
        let (got, made) = fixture.make("comment");
        assert!(got.unwrap_err().contains("403"));
        assert_eq!(
            made,
            Made {
                number: None,
                branches: vec![
                    "live/7-1/comment/base".into(),
                    "live/7-1/comment/head".into()
                ]
            }
        );
        let from = fixture.calls.borrow().len();
        fixture.clean("comment", &made);
        assert_eq!(
            fixture
                .calls_from(from)
                .iter()
                .filter(|c| c.starts_with("DELETE"))
                .count(),
            2
        );
    }

    /// A branch GitLab refuses names where on the fixture to look: a protected branch that
    /// matches `live/`, which only the fixture's owner can lift.
    #[test]
    fn a_branch_gitlab_refuses_names_the_protected_branches_to_check() {
        purlis_core::unsteered!();
        let mut fixture = Fixture::new(Kind::GitLab);
        fixture.refuse = Some("repository/branches");
        let (got, made) = fixture.make("merge_at");
        let said = got.unwrap_err();
        assert!(
            said.contains("403") && said.contains("Protected branches") && said.contains("live/"),
            "{said}"
        );
        assert_eq!(made, Made::default());
    }

    /// The sweep reads GitLab's own lists: the branches that start `live/` with their tips'
    /// times, and the merge requests by `iid`, `source_branch`, `target_branch`, the projects
    /// they are from and into, and `state`. It takes only the run's old leftovers.
    #[test]
    fn on_gitlab_the_sweep_takes_only_the_runs_old_leftovers_in_gitlabs_words() {
        purlis_core::unsteered!();
        let old = "2026-12-01T00:00:00.000+00:00";
        let young = "2026-12-08T23:00:00.000+00:00";
        let now = "2026-12-09T00:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second();
        let get = |path: &str| -> Result<Value, String> {
            match path {
                "projects/fixture%2Fapi/repository/branches?search=%5Elive%2F&per_page=100" => {
                    Ok(json!([
                        {"name": "live/1/merge_at/base", "commit": {"committed_date": old}},
                        {"name": "live/9/merge_at/base", "commit": {"committed_date": young}},
                        {"name": "livex/1/a", "commit": {"committed_date": old}},
                    ]))
                }
                "projects/fixture%2Fapi/merge_requests?state=all&per_page=100&page=1" => {
                    Ok(json!([
                        {"iid": 5, "state": "opened", "source_branch": "live/1/merge_at/head",
                         "target_branch": "live/1/merge_at/base", "source_project_id": 3,
                         "target_project_id": 3, "created_at": old},
                        {"iid": 6, "state": "opened", "source_branch": "live/1/x",
                         "target_branch": "main", "source_project_id": 99,
                         "target_project_id": 3, "created_at": old},
                        {"iid": 7, "state": "merged", "source_branch": "live/2/merge_at/head",
                         "target_branch": "live/2/merge_at/base", "source_project_id": 3,
                         "target_project_id": 3, "created_at": old},
                    ]))
                }
                _ => Err(format!("{path}: 404 Not Found")),
            }
        };
        let fixture = Fixture::new(Kind::GitLab);
        let took = live::sweep_leftovers(Kind::GitLab, "fixture", "api", now, &get, &|c| {
            fixture.write(c)
        });
        assert_eq!(
            took,
            Ok(Sweeping {
                close: vec![5],
                delete: vec!["refs/heads/live/1/merge_at/base".into()],
            })
        );
        assert_eq!(
            fixture.calls_from(0),
            [
                "PUT projects/fixture%2Fapi/merge_requests/5",
                "DELETE projects/fixture%2Fapi/repository/branches/live%2F1%2Fmerge_at%2Fbase",
            ]
        );
    }

    /// `update`'s per-run scene on GitLab (G3b): a milestone `live/<run>/update` and an open
    /// issue of its own, made in GitLab's words, then the issue closed and the milestone
    /// deleted, whatever the case did.
    #[test]
    fn on_gitlab_update_makes_its_own_milestone_and_issue_and_ends_both() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(Kind::GitLab);
        let mut made = live::MadeItem::default();
        let item = live::make_item(
            Kind::GitLab,
            "fixture",
            RUN,
            "update",
            &|c| fixture.write(c),
            &mut made,
        );
        assert_eq!(
            item,
            Ok(scene::Item {
                number: 44,
                milestone: 3,
                milestone_title: "live/7-1/update".into(),
                label: live::ITEM_LABEL.into(),
                assignees: Vec::new(),
            })
        );
        assert_eq!(
            made,
            live::MadeItem {
                issue: Some(44),
                milestone: Some(901)
            }
        );
        assert_eq!(
            fixture.calls_from(0),
            [
                "POST projects/fixture%2Fapi/milestones",
                "POST projects/fixture%2Fapi/issues",
            ]
        );
        assert_eq!(
            fixture.fields_of("/milestones"),
            [Field::text("title", "live/7-1/update")]
        );
        let issue = fixture.fields_of("/issues");
        assert_eq!(issue[0], Field::text("title", "forge-live update 7-1"));
        // No label, milestone or assignee: the case sets them, and the run makes no label.
        assert_eq!(issue.len(), 2, "{issue:?}");
        let from = fixture.calls.borrow().len();
        let failed = live::clean_up_item(Kind::GitLab, "fixture", &made, &|c| fixture.write(c));
        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(
            fixture.calls_from(from),
            [
                "PUT projects/fixture%2Fapi/issues/44",
                "DELETE projects/fixture%2Fapi/milestones/901",
            ]
        );
        assert_eq!(
            fixture.fields_of("/issues/44"),
            [Field::text("state_event", "close")]
        );
    }

    /// An issue GitLab refuses still leaves the milestone made before it to delete.
    #[test]
    fn an_issue_gitlab_refuses_still_leaves_the_milestone_to_delete() {
        purlis_core::unsteered!();
        let mut fixture = Fixture::new(Kind::GitLab);
        fixture.refuse = Some("/issues");
        let mut made = live::MadeItem::default();
        let got = live::make_item(
            Kind::GitLab,
            "fixture",
            RUN,
            "update",
            &|c| fixture.write(c),
            &mut made,
        );
        assert!(got.unwrap_err().contains("403"));
        assert_eq!(
            made,
            live::MadeItem {
                issue: None,
                milestone: Some(901)
            }
        );
        let from = fixture.calls.borrow().len();
        live::clean_up_item(Kind::GitLab, "fixture", &made, &|c| fixture.write(c));
        assert_eq!(
            fixture.calls_from(from),
            ["DELETE projects/fixture%2Fapi/milestones/901"]
        );
    }

    /// GitHub's `update` waits for its fixture (#8841): nothing is made there.
    #[test]
    fn on_github_no_per_run_issue_is_made() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(Kind::GitHub);
        let mut made = live::MadeItem::default();
        let got = live::make_item(
            Kind::GitHub,
            "fixture",
            RUN,
            "update",
            &|c| fixture.write(c),
            &mut made,
        );
        assert!(got.unwrap_err().contains("#8841"));
        assert!(fixture.calls_from(0).is_empty());
        assert_eq!(made, live::MadeItem::default());
    }

    /// The sweep of what `update`'s runs left takes, by GitLab's own lists, only a run's
    /// milestone (`live/<run>/<case>`, exactly) and its open issue (titled `forge-live update
    /// …`), each older than a day: never a fixture milestone or anyone else's issue.
    #[test]
    fn on_gitlab_the_sweep_takes_only_the_runs_old_milestones_and_issues() {
        purlis_core::unsteered!();
        let old = "2026-12-01T00:00:00.000Z";
        let young = "2026-12-08T23:00:00.000Z";
        let now = "2026-12-09T00:00:00Z"
            .parse::<jiff::Timestamp>()
            .unwrap()
            .as_second();
        let get = |path: &str| -> Result<Value, String> {
            match path {
                "projects/fixture%2Fapi/milestones?state=active&search=live%2F&per_page=100" => {
                    Ok(json!([
                        {"id": 901, "iid": 3, "title": "live/1-1/update", "created_at": old},
                        {"id": 902, "iid": 4, "title": "live/9-1/update", "created_at": young},
                        {"id": 903, "iid": 5, "title": "live/plans", "created_at": old},
                        {"id": 904, "iid": 6, "title": "v1 live/", "created_at": old},
                    ]))
                }
                "projects/fixture%2Fapi/issues?state=opened&in=title&search=forge-live%20update&per_page=100" => {
                    Ok(json!([
                        {"iid": 44, "title": "forge-live update 1-1", "created_at": old},
                        {"iid": 45, "title": "forge-live update 9-1", "created_at": young},
                        {"iid": 46, "title": "Why forge-live update fails", "created_at": old},
                    ]))
                }
                _ => Err(format!("{path}: 404 Not Found")),
            }
        };
        let fixture = Fixture::new(Kind::GitLab);
        let took =
            live::sweep_item_leftovers(Kind::GitLab, "fixture", now, &get, &|c| fixture.write(c));
        assert_eq!(
            took,
            Ok(live::SweptItems {
                closed: vec![44],
                deleted: vec![901],
            })
        );
        assert_eq!(
            fixture.calls_from(0),
            [
                "DELETE projects/fixture%2Fapi/milestones/901",
                "PUT projects/fixture%2Fapi/issues/44",
            ]
        );
    }
}

/// The per-run scene asks about the run's own request, base and head, and nothing of the
/// fixture's open request: the base is never `main` unless the request goes through a queue.
#[test]
fn a_per_run_scene_names_the_runs_own_request_base_and_head() {
    purlis_core::unsteered!();
    let fixture = Scene::recorded(Kind::GitHub);
    let own = scene::PerRun {
        repo: "api".into(),
        base: "live/77/merge_at/base".into(),
        head_branch: "live/77/merge_at/head".into(),
        head: "9".repeat(40),
        number: Some(31),
        queue: false,
    };
    let scene = fixture.per_run(&own);
    assert_eq!(
        (
            scene.target().as_str(),
            scene.base.as_str(),
            scene.opened_from.as_str(),
            scene.head.as_str(),
            scene.open,
            scene.opened
        ),
        (
            "acme/api",
            "live/77/merge_at/base",
            "live/77/merge_at/head",
            "9".repeat(40).as_str(),
            31,
            Some(31)
        )
    );
    assert_eq!(scene.head_at.base, "live/77/merge_at/base");
    assert_eq!(scene.head_at.sha, scene.head);
    assert_eq!(scene.request_url(31), "https://github.com/acme/api/pull/31");
    // The fixture's own request is unchanged by it.
    assert_eq!((fixture.open, fixture.base.as_str()), (12, "main"));
    // A request the case opens itself has no number to give, and the scene keeps the old one.
    let draft = fixture.per_run(&scene::PerRun {
        number: None,
        ..own.clone()
    });
    assert_eq!((draft.open, draft.opened), (12, Some(12)));
    // Through a queue the request goes into `main` of `queue`.
    let queued = fixture.per_run(&scene::PerRun {
        repo: "queue".into(),
        base: "main".into(),
        queue: true,
        ..own
    });
    assert_eq!(queued.target(), "acme/queue");
    assert!(queued.queue);
    assert_eq!(
        queued.request_url(31),
        "https://github.com/acme/queue/pull/31"
    );
}

/// The `finally` sweep (spec §7): a pure choice over what the forge lists, so a stranger's
/// request and issue are shown to survive without a forge.
mod the_sweep {
    use super::live::{A_DAY, ListedItem, ListedRef, Sweeping, sweeping};

    const NOW: i64 = 100 * A_DAY;
    const FIXTURE: &str = "fixture/api";

    fn old() -> i64 {
        NOW - A_DAY - 1
    }

    fn young() -> i64 {
        NOW - A_DAY / 2
    }

    fn listed(name: &str, tip_at: i64) -> ListedRef {
        ListedRef {
            name: name.into(),
            tip_at,
        }
    }

    fn item(number: u64, repo: &str, branch: &str, opened_at: i64) -> ListedItem {
        ListedItem {
            number,
            head: Some((repo.into(), branch.into())),
            base: Some("main".into()),
            open: true,
            opened_at,
        }
    }

    /// A request from the fixture's own `head`, open, into `base`.
    fn into(number: u64, head: &str, base: &str, opened_at: i64) -> ListedItem {
        ListedItem {
            base: Some(base.into()),
            ..item(number, FIXTURE, head, opened_at)
        }
    }

    /// The same request, closed or merged.
    fn closed(item: ListedItem) -> ListedItem {
        ListedItem {
            open: false,
            ..item
        }
    }

    #[test]
    fn it_closes_an_old_request_from_a_live_branch_of_the_fixture_and_deletes_the_old_ref() {
        purlis_core::unsteered!();
        let refs = [listed("refs/heads/live/5/merge_at/head", old())];
        let items = [item(8, "fixture/api", "live/5/merge_at/head", old())];
        assert_eq!(
            sweeping(FIXTURE, &refs, &items, NOW),
            Sweeping {
                close: vec![8],
                delete: vec!["refs/heads/live/5/merge_at/head".into()],
            }
        );
    }

    #[test]
    fn a_stranger_s_fork_request_survives_even_from_a_branch_named_live() {
        purlis_core::unsteered!();
        let items = [
            item(9, "stranger/api", "live/5/merge_at/head", old()),
            item(10, "stranger/api", "live/anything", old()),
        ];
        assert_eq!(
            sweeping(FIXTURE, &[], &items, NOW),
            Sweeping::default(),
            "a fork's request is never closed"
        );
    }

    #[test]
    fn a_stranger_s_issue_and_a_request_with_no_head_repo_survive() {
        purlis_core::unsteered!();
        let items = [
            ListedItem {
                number: 11,
                head: None,
                base: None,
                open: true,
                opened_at: old(),
            },
            ListedItem {
                number: 12,
                head: None,
                base: None,
                open: true,
                opened_at: old(),
            },
        ];
        assert_eq!(sweeping(FIXTURE, &[], &items, NOW), Sweeping::default());
    }

    #[test]
    fn a_request_from_a_branch_outside_live_survives_even_from_the_fixture() {
        purlis_core::unsteered!();
        let items = [
            item(13, "fixture/api", "charter/save", old()),
            item(14, "fixture/api", "livex/1", old()),
            item(15, "fixture/api", "xlive/1", old()),
        ];
        assert_eq!(sweeping(FIXTURE, &[], &items, NOW), Sweeping::default());
    }

    #[test]
    fn it_takes_only_refs_that_start_exactly_refs_heads_live_slash() {
        purlis_core::unsteered!();
        let refs = [
            listed("refs/heads/live/1/a/head", old()),
            listed("refs/heads/live", old()),
            listed("refs/heads/livex/1", old()),
            listed("refs/heads/charter/save", old()),
            listed("refs/heads/main", old()),
            listed("refs/tags/live/1", old()),
            listed("refs/heads/x/refs/heads/live/1", old()),
        ];
        assert_eq!(
            sweeping(FIXTURE, &refs, &[], NOW).delete,
            ["refs/heads/live/1/a/head"]
        );
    }

    #[test]
    fn nothing_younger_than_a_day_is_taken() {
        purlis_core::unsteered!();
        let refs = [listed("refs/heads/live/6/a/head", young())];
        let items = [item(16, "fixture/api", "live/6/a/head", young())];
        assert_eq!(sweeping(FIXTURE, &refs, &items, NOW), Sweeping::default());
        // To the second: exactly a day old is not yet older than a day.
        let edge = [listed("refs/heads/live/6/b/head", NOW - A_DAY)];
        assert_eq!(sweeping(FIXTURE, &edge, &[], NOW), Sweeping::default());
    }

    #[test]
    fn an_old_ref_that_a_young_request_still_names_stays() {
        purlis_core::unsteered!();
        let refs = [listed("refs/heads/live/7/a/head", old())];
        let items = [item(17, "fixture/api", "live/7/a/head", young())];
        assert_eq!(sweeping(FIXTURE, &refs, &items, NOW), Sweeping::default());
    }

    #[test]
    fn an_old_base_beside_a_young_head_of_its_own_run_stays() {
        purlis_core::unsteered!();
        // A base's tip is main's, old the day it is made; its head is made a moment later.
        let refs = [
            listed("refs/heads/live/9/a/base", old()),
            listed("refs/heads/live/9/a/head", young()),
        ];
        assert_eq!(sweeping(FIXTURE, &refs, &[], NOW), Sweeping::default());
        // The same base of another run, with no young ref of its own, goes.
        let others = [
            listed("refs/heads/live/9/a/base", old()),
            listed("refs/heads/live/10/a/head", young()),
        ];
        assert_eq!(
            sweeping(FIXTURE, &others, &[], NOW).delete,
            ["refs/heads/live/9/a/base"]
        );
    }

    #[test]
    fn an_old_base_that_a_request_which_stays_names_stays() {
        purlis_core::unsteered!();
        let refs = [listed("refs/heads/live/11/a/base", old())];
        // A young request of the run into it, even from a stranger's fork.
        let from_us = [into(20, "live/11/a/head", "live/11/a/base", young())];
        assert_eq!(sweeping(FIXTURE, &refs, &from_us, NOW), Sweeping::default());
        let stranger = [ListedItem {
            head: Some(("stranger/api".into(), "work".into())),
            ..into(21, "x", "live/11/a/base", old())
        }];
        assert_eq!(
            sweeping(FIXTURE, &refs, &stranger, NOW),
            Sweeping::default()
        );
        // A request that is closed names nothing, and one the sweep closes now neither.
        let gone = [closed(into(22, "live/11/a/head", "live/11/a/base", old()))];
        assert_eq!(
            sweeping(FIXTURE, &refs, &gone, NOW).delete,
            ["refs/heads/live/11/a/base"]
        );
        let closing = [into(23, "live/11/a/head", "live/11/a/base", old())];
        assert_eq!(
            sweeping(FIXTURE, &refs, &closing, NOW),
            Sweeping {
                close: vec![23],
                delete: vec!["refs/heads/live/11/a/base".into()],
            }
        );
    }

    #[test]
    fn a_proof_ref_goes_only_with_a_request_of_the_run_s_own_kind() {
        purlis_core::unsteered!();
        let refs = [
            listed("refs/heads/purlis/browser-proof/pr-30", old()),
            listed("refs/heads/purlis/browser-proof/pr-31", old()),
            listed("refs/heads/purlis/browser-proof/pr-32", old()),
            listed("refs/heads/purlis/browser-proof/pr-33", old()),
            listed("refs/heads/purlis/browser-proof/pr-34", young()),
            listed("refs/heads/purlis/browser-proof/pr-77", old()),
            listed("refs/heads/purlis/browser-proof/pr-3x", old()),
            listed("refs/heads/purlis/browser-proof/pr-+30", old()),
            listed("refs/heads/purlis/browser-proof/pr-30/extra", old()),
            listed("refs/heads/purlis/browser-proof/pr-", old()),
            listed("refs/heads/purlis/other/pr-30", old()),
        ];
        let items = [
            // A merged request of an earlier live run: its proof goes.
            closed(into(
                30,
                "live/1/keep_images/head",
                "live/1/keep_images/base",
                old(),
            )),
            // One of this run, still open and young: its proof stays while it does.
            into(
                34,
                "live/2/keep_images/head",
                "live/2/keep_images/base",
                young(),
            ),
            // A stranger's request, and one of the fixture's from a branch outside `live/`.
            closed(ListedItem {
                head: Some(("stranger/api".into(), "live/1/x/head".into())),
                ..item(31, "x", "x", old())
            }),
            closed(item(32, "fixture/api", "charter/save", old())),
            // An issue, or a request whose head repo is gone.
            ListedItem {
                head: None,
                ..closed(item(33, "x", "x", old()))
            },
        ];
        // `pr-77` names a request the list does not hold: a stranger's, so it stays.
        assert_eq!(
            sweeping(FIXTURE, &refs, &items, NOW).delete,
            ["refs/heads/purlis/browser-proof/pr-30"]
        );
    }

    #[test]
    fn the_fixture_is_matched_without_regard_to_case() {
        purlis_core::unsteered!();
        let items = [item(18, "Fixture/API", "live/8/a/head", old())];
        assert_eq!(sweeping(FIXTURE, &[], &items, NOW).close, [18]);
    }

    #[test]
    fn a_mix_takes_the_run_s_leftovers_and_nothing_else() {
        purlis_core::unsteered!();
        let refs = [
            listed("refs/heads/live/1/a/base", old()),
            listed("refs/heads/live/1/a/head", old()),
            listed("refs/heads/live/2/a/head", young()),
            listed("refs/heads/main", old()),
        ];
        let items = [
            item(1, "fixture/api", "live/1/a/head", old()),
            item(2, "fixture/api", "live/2/a/head", young()),
            item(3, "stranger/api", "live/1/a/head", old()),
            ListedItem {
                number: 4,
                head: None,
                base: None,
                open: true,
                opened_at: old(),
            },
        ];
        assert_eq!(
            sweeping(FIXTURE, &refs, &items, NOW),
            Sweeping {
                close: vec![1],
                delete: vec![
                    "refs/heads/live/1/a/base".into(),
                    "refs/heads/live/1/a/head".into()
                ],
            }
        );
    }
}

/// GitLab statuses its own documentation lists that the Python port did not (GitLab 19.4
/// `doc/api/pipelines.md`, the `status` filter: thirteen values). These are GitLab's alone, so
/// they are not parity cases.
mod gitlab_statuses {
    use super::*;

    /// A backend over an inline recording.
    fn inline(exchanges: Value) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
        let text =
            json!({"source": "GitLab 19.4 REST API docs, pipelines.md", "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let forge = Forge::default_of(purlis_core::forge::Kind::GitLab);
        (forge.backend_over(recorded.clone()), recorded)
    }

    fn get(path: &str, out: Value) -> Value {
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": {"code": 0, "out": out.to_string()}})
    }

    fn ci_word_of(status: &str) -> Option<String> {
        let (backend, recorded) = inline(json!([get(
            "projects/acme%2Fapi/pipelines?ref=main&per_page=1",
            json!([{"id": 1, "status": status}])
        )]));
        let word = backend.ci_word(&caller(), "acme/api", "main").unwrap();
        spent(&recorded);
        word
    }

    fn checks_of(status: &str) -> Ci {
        let (backend, recorded) = inline(json!([get(
            "projects/acme%2Fapi/merge_requests/12/pipelines?per_page=100",
            json!([{"id": 1, "sha": SHA, "status": status}])
        )]));
        let checks = backend.checks_at(&caller(), "acme/api", SHA, 12);
        spent(&recorded);
        checks.ci
    }

    #[test]
    fn a_pipeline_waiting_for_a_callback_is_pending_and_still_running() {
        purlis_core::unsteered!();
        assert_eq!(ci_word_of("waiting_for_callback"), Some("pending".into()));
        assert_eq!(checks_of("waiting_for_callback"), Ci::Running);
    }

    #[test]
    fn a_pipeline_being_canceled_reads_as_canceled_and_did_not_pass() {
        purlis_core::unsteered!();
        assert_eq!(ci_word_of("canceling"), Some("canceled".into()));
        assert_eq!(checks_of("canceling"), Ci::Failed);
    }

    #[test]
    fn auto_merge_waits_on_a_pipeline_waiting_for_a_callback() {
        purlis_core::unsteered!();
        let (backend, recorded) = inline(json!([
            get("projects/acme%2Fapi", json!({"squash_option": "never", "merge_trains_enabled": false})),
            get(
                "projects/acme%2Fapi/merge_requests/12",
                json!({"iid": 12, "head_pipeline": {"status": "waiting_for_callback"}})
            ),
            get("metadata", json!({"version": "17.10.0"})),
            {"call": {"endpoint": {"rest": {"method": "PUT",
                                            "path": "projects/acme%2Fapi/merge_requests/12/merge"}},
                      "fields": [{"typed": ["merge_when_pipeline_succeeds", "true"]},
                                 {"typed": ["squash", "false"]},
                                 {"text": ["sha", SHA]}]},
             "reply": {"code": 0, "out": "{\"iid\": 12}"}}
        ]));
        let pr = Pr {
            number: 12,
            url: String::new(),
        };
        assert_eq!(
            backend.request_auto_merge(&caller(), "acme/api", &pr, SHA),
            Ok(AutoMerge::Queued)
        );
        spent(&recorded);
    }
}

/// Which flag GitLab's auto-merge sends (#805): `auto_merge` where the instance says it is 17.11
/// or later, and the deprecated `merge_when_pipeline_succeeds` anywhere else, an instance that
/// said nothing included, because a GitLab older than `auto_merge` ignores it and merges at once.
/// The contract's `request_auto_merge` recording is the first arm, on GitLab 19.4.
mod gitlab_auto_merge_flag {
    use super::*;

    fn get(path: &str, reply: Value) -> Value {
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": reply})
    }

    fn ok(out: Value) -> Value {
        json!({"code": 0, "out": out.to_string()})
    }

    /// The exchanges of one auto-merge request, the instance answering `metadata` and the
    /// merge asked with `flag`.
    fn saved(metadata: Value, flag: &str) -> Value {
        json!([
            get("projects/acme%2Fapi", ok(json!({"squash_option": "default_off", "merge_trains_enabled": false}))),
            get(
                "projects/acme%2Fapi/merge_requests/12",
                ok(json!({"iid": 12, "head_pipeline": {"status": "running"}}))
            ),
            get("metadata", metadata),
            {"call": {"endpoint": {"rest": {"method": "PUT",
                                            "path": "projects/acme%2Fapi/merge_requests/12/merge"}},
                      "fields": [{"typed": [flag, "true"]},
                                 {"typed": ["squash", "false"]},
                                 {"text": ["sha", SHA]}]},
             "reply": {"code": 0, "out": "{\"iid\": 12, \"state\": \"opened\"}"}}
        ])
    }

    fn queued(exchanges: Value) {
        let text = json!({"source": "GitLab 19.4 REST API docs, metadata.md and merge_requests.md: \
                                     Merge a merge request (auto_merge since 17.11; \
                                     merge_when_pipeline_succeeds deprecated in 17.11)",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(Kind::GitLab).backend_over(recorded.clone());
        let pr = Pr {
            number: 12,
            url: String::new(),
        };
        assert_eq!(
            backend.request_auto_merge(&caller(), "acme/api", &pr, SHA),
            Ok(AutoMerge::Queued)
        );
        spent(&recorded);
    }

    fn version(version: &str) -> Value {
        ok(json!({"version": version, "revision": "c401a659d0c", "enterprise": false}))
    }

    #[test]
    fn gitlab_17_11_and_later_is_asked_with_auto_merge() {
        purlis_core::unsteered!();
        for at in ["17.11.0", "18.0.1-ee", "19.4.0-ee"] {
            queued(saved(version(at), "auto_merge"));
        }
    }

    #[test]
    fn a_gitlab_older_than_auto_merge_is_asked_with_the_deprecated_flag() {
        purlis_core::unsteered!();
        for at in ["17.10.4", "16.11.10-ee", "15.2.0"] {
            queued(saved(version(at), "merge_when_pipeline_succeeds"));
        }
    }

    #[test]
    fn an_instance_that_does_not_say_its_version_is_asked_with_the_deprecated_flag() {
        purlis_core::unsteered!();
        let not_found = json!({"code": 1, "out": "{\"message\":\"404 Not Found\"}",
                               "err": "glab: 404 Not Found (HTTP 404)", "status": 404});
        for answer in [
            not_found,
            ok(json!({"revision": "c401a659d0c"})),
            ok(json!({"version": "next"})),
        ] {
            queued(saved(answer, "merge_when_pipeline_succeeds"));
        }
    }
}

/// A GitLab repo with merge trains (#805): from 19.1, `auto_merge` adds the merge request to
/// the train, and the answer says so. Before 19.1 the same call merged past the train, so
/// nothing is sent and the request stays open for a person.
mod gitlab_merge_train {
    use super::*;

    const PR: Pr = Pr {
        number: 12,
        url: String::new(),
    };

    fn joins(how: How) {
        joins_from(how, "request_auto_merge.train");
    }

    fn joins_from(how: How, scene: &str) {
        let text = recording("gitlab", scene);
        let host = match how {
            How::SelfManaged => SELF_MANAGED,
            _ => "gitlab.com",
        };
        // A native case asks as the account it signed in with: the command's caller would be
        // sent down the CLI route, which a native case refuses.
        let (backend, check, asker): (Box<dyn ForgeBackend>, Box<dyn Fn()>, Caller) = match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let check = recorded.clone();
                (
                    Forge::default_of(Kind::GitLab).backend_over(recorded),
                    Box::new(move || check.spent()),
                    caller(),
                )
            }
            _ => {
                let over = native::over("gitlab", host, &text);
                (over.backend, over.check, over.caller)
            }
        };
        assert_eq!(
            backend.request_auto_merge(&asker, "acme/api", &PR, SHA),
            Ok(AutoMerge::JoinedTrain)
        );
        check();
    }

    #[test]
    fn a_repo_with_merge_trains_joins_the_train_and_says_so() {
        purlis_core::unsteered!();
        joins(How::Recorded);
    }

    #[test]
    fn a_repo_with_merge_trains_joins_the_train_over_the_native_transport() {
        purlis_core::unsteered!();
        joins(How::Native);
    }

    #[test]
    fn a_self_managed_repo_with_merge_trains_joins_the_train() {
        purlis_core::unsteered!();
        joins(How::SelfManaged);
    }

    fn get(path: &str, reply: Value) -> Value {
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": reply})
    }

    fn ok(out: Value) -> Value {
        json!({"code": 0, "out": out.to_string()})
    }

    /// Below 19.1 the merge call merges past a train, so a train repo's request is added to the
    /// train through the merge trains API instead (`doc/api/merge_trains.md`, "Add a merge
    /// request to a merge train"), set to join once its pipeline succeeds.
    #[test]
    fn a_repo_with_merge_trains_below_19_1_joins_through_the_merge_trains_api() {
        purlis_core::unsteered!();
        joins_from(How::Recorded, "request_auto_merge.train_pre19");
    }

    #[test]
    fn a_repo_with_merge_trains_below_19_1_joins_over_the_native_transport() {
        purlis_core::unsteered!();
        joins_from(How::Native, "request_auto_merge.train_pre19");
    }

    #[test]
    fn a_self_managed_repo_with_merge_trains_below_19_1_joins_the_train() {
        purlis_core::unsteered!();
        joins_from(How::SelfManaged, "request_auto_merge.train_pre19");
    }

    /// The scene with `metadata` answering `metadata` and the merge trains API answering
    /// `added` to a call carrying `flag`.
    fn below_19_1(metadata: Value, flag: &str, added: Value) -> Value {
        let post = json!({"call": {"endpoint": {"rest": {"method": "POST",
                              "path": "projects/acme%2Fapi/merge_trains/merge_requests/12"}},
                          "fields": [{"typed": [flag, "true"]}, {"typed": ["squash", "false"]},
                                     {"text": ["sha", SHA]}]},
                          "reply": added});
        json!({"source": "GitLab 19.4 REST API docs, projects.md (merge_trains_enabled), \
                          metadata.md, merge_requests.md, merge_trains.md: Add a merge request \
                          to a merge train (auto_merge from 17.11, when_pipeline_succeeds \
                          before it)",
               "exchanges": [
            get("projects/acme%2Fapi",
                ok(json!({"squash_option": "default_off", "merge_trains_enabled": true}))),
            get("projects/acme%2Fapi/merge_requests/12",
                ok(json!({"iid": 12, "head_pipeline": {"status": "running"}}))),
            get("metadata", metadata),
            post,
        ]})
    }

    fn car() -> Value {
        ok(
            json!([{"id": 267, "merge_request": {"id": 273, "iid": 12, "project_id": 3},
                   "status": "idle", "target_branch": "main"}]),
        )
    }

    fn not_found() -> Value {
        json!({"code": 1, "out": "{\"message\":\"404 Not Found\"}",
               "err": "glab: 404 Not Found (HTTP 404)", "status": 404})
    }

    /// An instance older than `auto_merge` (17.11), or one that does not say its version, is
    /// asked with `when_pipeline_succeeds`, which every GitLab with the merge trains API knows:
    /// a parameter it did not know would be dropped, and the request added at once.
    #[test]
    fn a_train_repo_on_a_gitlab_older_than_auto_merge_or_unsaid_joins_with_when_pipeline_succeeds()
    {
        purlis_core::unsteered!();
        for metadata in [
            ok(json!({"version": "17.10.2-ee", "enterprise": true})),
            ok(json!({"version": "16.11.0-ee", "enterprise": true})),
            not_found(),
        ] {
            let text = below_19_1(metadata.clone(), "when_pipeline_succeeds", car());
            let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
            let backend = Forge::default_of(Kind::GitLab).backend_over(recorded.clone());
            assert_eq!(
                backend.request_auto_merge(&caller(), "acme/api", &PR, SHA),
                Ok(AutoMerge::JoinedTrain),
                "{metadata}"
            );
            spent(&recorded);
        }
    }

    /// Where the merge trains API does not answer (a GitLab without it, or one that will not
    /// add this request), nothing is merged and the request stays open for a person, saying
    /// why: the merge call, which would merge past the train, is never sent instead.
    #[test]
    fn a_train_repo_whose_merge_trains_api_refuses_stays_open_for_a_person() {
        purlis_core::unsteered!();
        let refused = json!({"code": 1, "out": "{\"message\":\"400 Bad request\"}",
                             "err": "glab: 400 Bad request (HTTP 400)", "status": 400});
        for (metadata, flag) in [
            (
                ok(json!({"version": "15.4.0-ee", "enterprise": true})),
                "when_pipeline_succeeds",
            ),
            (
                ok(json!({"version": "19.0.3-ee", "enterprise": true})),
                "auto_merge",
            ),
        ] {
            for answer in [not_found(), refused.clone()] {
                let text = below_19_1(metadata.clone(), flag, answer.clone());
                let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
                let backend = Forge::default_of(Kind::GitLab).backend_over(recorded.clone());
                let got = backend.request_auto_merge(&caller(), "acme/api", &PR, SHA);
                let Ok(AutoMerge::NotQueued(why)) = got else {
                    panic!("{metadata} {answer}: {got:?}");
                };
                assert!(why.contains("merge train"), "{why}");
                spent(&recorded);
            }
        }
    }

    #[test]
    fn a_repo_whose_trains_are_off_is_queued_as_before() {
        purlis_core::unsteered!();
        let text = recording("gitlab", "request_auto_merge.train").replace(
            "\\\"merge_trains_enabled\\\": true",
            "\\\"merge_trains_enabled\\\": false",
        );
        assert!(text.contains("merge_trains_enabled\\\": false"));
        let recorded = Arc::new(Recorded::parse(&text).unwrap());
        let backend = Forge::default_of(Kind::GitLab).backend_over(recorded.clone());
        assert_eq!(
            backend.request_auto_merge(&caller(), "acme/api", &PR, SHA),
            Ok(AutoMerge::Queued)
        );
        spent(&recorded);
    }

    /// The backend over the scene `<case>.unknown_train.json`, the caller to ask as, and the
    /// check that every recorded exchange was asked for.
    fn unknown_train(how: How, case: &str) -> (Box<dyn ForgeBackend>, Caller, Box<dyn Fn()>) {
        over_scene(how, &format!("{case}.unknown_train"))
    }

    /// The backend over the GitLab scene `<stem>.json`, as [`unknown_train`] reads it.
    fn over_scene(how: How, stem: &str) -> (Box<dyn ForgeBackend>, Caller, Box<dyn Fn()>) {
        let text = recording("gitlab", stem);
        match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let check = recorded.clone();
                (
                    Forge::default_of(Kind::GitLab).backend_over(recorded),
                    caller(),
                    Box::new(move || check.spent()),
                )
            }
            _ => {
                let over = native::over("gitlab", "gitlab.com", &text);
                (over.backend, over.caller, over.check)
            }
        }
    }

    /// GitLab leaves `merge_trains_enabled` out for a token that cannot read the project's
    /// settings and on a tier that does not report merge trains (#9289). A repo that does not
    /// say may have a train, so it is never asked to merge when the pipeline succeeds, which
    /// below 19.1 merges past a train: nothing is asked after the project, and the request is
    /// left to a person, as `lands_through_queue` leaves it.
    #[test]
    fn a_repo_that_does_not_say_whether_it_has_a_train_is_not_asked_to_merge() {
        purlis_core::unsteered!();
        for how in [How::Recorded, How::Native] {
            let (backend, me, check) = unknown_train(how, "request_auto_merge");
            let refused = backend
                .request_auto_merge(&me, "acme/api", &PR, SHA)
                .expect_err("a train GitLab does not name is never read as none");
            assert_eq!(refused.failure(), &Failure::Unrecognised, "{refused}");
            assert!(refused.said().contains("landed by a person"), "{refused}");
            check();
        }
    }

    /// The same project answer refuses `lands_through_queue`: never "no queue".
    #[test]
    fn a_repo_that_does_not_say_whether_it_has_a_train_lands_through_a_person() {
        purlis_core::unsteered!();
        for how in [How::Recorded, How::Native] {
            let (backend, me, check) = unknown_train(how, "lands_through_queue");
            let refused = backend
                .lands_through_queue(&me, "acme/api", &PR)
                .expect_err("a train GitLab does not name is never read as none");
            assert_eq!(refused.failure(), &Failure::Unrecognised, "{refused}");
            assert!(refused.said().contains("landed by a person"), "{refused}");
            check();
        }
    }

    /// Merge trains are Premium and Ultimate, in the Enterprise Edition only. An instance whose
    /// `metadata` says it is the Community Edition has none, so a project answer that does not
    /// name `merge_trains_enabled` there lands with no train. gitlab.com, Free included, says
    /// it is the Enterprise Edition, and stays unknown above.
    #[test]
    fn a_community_edition_repo_that_does_not_say_lands_with_no_train() {
        purlis_core::unsteered!();
        for how in [How::Recorded, How::Native] {
            let (backend, me, check) = over_scene(how, "lands_through_queue.community_edition");
            assert_eq!(backend.lands_through_queue(&me, "acme/api", &PR), Ok(false));
            check();
        }
    }
}

/// GitLab matches `source_branch` by name in every project, forks included
/// (`doc/api/merge_requests.md`, List project merge requests). A merge request from a fork's
/// branch of the same name is not the branch's.
mod gitlab_forks {
    use super::*;

    fn inline(exchanges: Value) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
        let text = json!({"source": "GitLab 19.4 REST API docs, merge_requests.md",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let forge = Forge::default_of(purlis_core::forge::Kind::GitLab);
        (forge.backend_over(recorded.clone()), recorded)
    }

    fn listing(out: Value) -> Value {
        json!([{"call": {"endpoint": {"rest": {"method": null,
                    "path": "projects/acme%2Fapi/merge_requests?state=opened&source_branch=main&per_page=100"}},
                 "fields": []},
                "reply": {"code": 0, "out": out.to_string()}}])
    }

    #[test]
    fn the_status_line_never_shows_a_forks_merge_request() {
        purlis_core::unsteered!();
        let (backend, recorded) = inline(listing(json!([
            {"iid": 99, "source_project_id": 9, "target_project_id": 3},
            {"iid": 12, "source_project_id": 3, "target_project_id": 3}
        ])));
        assert_eq!(
            backend.open_on_branch(&caller(), "acme/api", "main"),
            Ok(Some(Value::from(12)))
        );
        spent(&recorded);
    }

    #[test]
    fn only_forks_merge_requests_on_the_branch_is_no_open_request() {
        purlis_core::unsteered!();
        let (backend, recorded) = inline(listing(json!([
            {"iid": 99, "source_project_id": 9, "target_project_id": 3}
        ])));
        assert_eq!(
            backend.open_on_branch(&caller(), "acme/api", "main"),
            Ok(None)
        );
        spent(&recorded);
    }
}

/// Whether an account can open an issue, in each forge's own fields (`Repos::about`): GitHub's
/// `has_issues` and `permissions.pull`, GitLab's `issues_access_level` and membership.
mod who_can_open_an_issue {
    use super::*;

    fn about_of(kind: purlis_core::forge::Kind, path: &str, out: Value) -> About {
        let text = json!({"source": "GitHub REST 2022-11-28 repos.md; GitLab 19.4 projects.md",
            "exchanges": [{"call": {"endpoint": {"rest": {"method": null, "path": path}},
                                    "fields": []},
                           "reply": {"code": 0, "out": out.to_string()}}]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(kind).backend_over(recorded.clone());
        let repo = purlis_core::forge::RepoRecord {
            id: None,
            name: "api".into(),
            path_with_namespace: "acme/api".into(),
            default_branch: None,
            description: String::new(),
            web_url: String::new(),
            ssh_url: String::new(),
            topics: Vec::new(),
            forge: kind,
        };
        let about = backend.about(&caller(), &repo).unwrap();
        spent(&recorded);
        about
    }

    #[test]
    fn github_says_off_when_issues_are_off_and_no_right_when_it_may_not_read() {
        purlis_core::unsteered!();
        let github = |out| about_of(purlis_core::forge::Kind::GitHub, "repos/acme/api", out);
        assert_eq!(
            github(json!({"private": false, "has_issues": false})),
            About {
                visibility: Visibility::Public,
                issues: Issues::Off,
                push_protection: PushProtection::Unknown,
                can_push: None,
                can_triage: None,
                uploads_need_sign_in: None,
            }
        );
        assert_eq!(
            github(json!({"visibility": "internal", "permissions": {"pull": false}})).issues,
            Issues::NoRight
        );
    }

    #[test]
    fn gitlab_says_no_right_for_members_only_issues_to_a_stranger() {
        purlis_core::unsteered!();
        let gitlab = |out| about_of(purlis_core::forge::Kind::GitLab, "projects/acme%2Fapi", out);
        let stranger = json!({"visibility": "public", "issues_access_level": "private",
                              "permissions": {"project_access": null, "group_access": null}});
        assert_eq!(gitlab(stranger).issues, Issues::NoRight);
        let member = json!({"visibility": "internal", "issues_access_level": "private",
                            "permissions": {"project_access": null,
                                            "group_access": {"access_level": 10}}});
        assert_eq!(
            gitlab(member),
            About {
                visibility: Visibility::Internal,
                issues: Issues::Open,
                push_protection: PushProtection::Unknown,
                can_push: Some(false),
                // A Guest (10) may not triage.
                can_triage: Some(false),
                uploads_need_sign_in: None,
            }
        );
        let off = json!({"visibility": "private", "issues_access_level": "disabled"});
        assert_eq!(gitlab(off).issues, Issues::Off);
        // A Developer may push, and a project that checks who opens its uploads says so (#2026).
        let developer = json!({"visibility": "private", "enforce_auth_checks_on_uploads": true,
                               "permissions": {"project_access": {"access_level": 30},
                                               "group_access": null}});
        let developer = gitlab(developer);
        assert_eq!(
            (developer.can_push, developer.uploads_need_sign_in),
            (Some(true), Some(true))
        );
        // A Reporter may triage the project's issues, and may not push.
        let reporter = json!({"visibility": "private",
                              "permissions": {"project_access": {"access_level": 20},
                                              "group_access": null}});
        let reporter = gitlab(reporter);
        assert_eq!(
            (reporter.can_triage, reporter.can_push),
            (Some(true), Some(false))
        );
    }

    /// Whether the forge refuses a push that carries a secret (SQ-8), in each forge's own field:
    /// GitHub's `security_and_analysis.secret_scanning_push_protection.status`, GitLab's
    /// `secret_push_protection_enabled` (`pre_receive_secret_detection_enabled` before 18.0).
    /// Both forges show it only to an account that may change it; silence is `Unknown`.
    #[test]
    fn push_protection_is_read_from_each_forges_own_field_and_silence_is_unknown() {
        purlis_core::unsteered!();
        let github =
            |out| about_of(purlis_core::forge::Kind::GitHub, "repos/acme/api", out).push_protection;
        let status = |s: &str| {
            json!({"visibility": "public", "security_and_analysis":
                   {"secret_scanning_push_protection": {"status": s}}})
        };
        assert_eq!(github(status("enabled")), PushProtection::On);
        assert_eq!(github(status("disabled")), PushProtection::Off);
        assert_eq!(github(status("something new")), PushProtection::Unknown);
        assert_eq!(
            github(json!({"visibility": "public"})),
            PushProtection::Unknown
        );

        let gitlab = |out| {
            about_of(purlis_core::forge::Kind::GitLab, "projects/acme%2Fapi", out).push_protection
        };
        let public = |key: &str, on: bool| json!({"visibility": "public", key: on});
        assert_eq!(
            gitlab(public("secret_push_protection_enabled", true)),
            PushProtection::On
        );
        assert_eq!(
            gitlab(public("secret_push_protection_enabled", false)),
            PushProtection::Off
        );
        assert_eq!(
            gitlab(public("pre_receive_secret_detection_enabled", true)),
            PushProtection::On
        );
        assert_eq!(
            gitlab(json!({"visibility": "public"})),
            PushProtection::Unknown
        );
    }
}

/// The network log, for the recorded REST calls of the parity table on both forges (FG-3): each
/// is listed by its template, and no name of the scene (the owner, the repo, a branch, a
/// request's number, a commit) survives into it. A GraphQL call is listed as `graphql`, which
/// holds no name, so it is not read here.
mod network_log {
    use super::*;

    /// Every name the recordings' paths carry, however each forge spells it.
    const SCENE: &[&str] = &[
        "acme", "api", "web", "main", "charter", "save", "12", "7", SHA, MERGE,
    ];

    /// Each case's recording, then its self-managed override where there is one, then the
    /// forge's own [`SCENES`] and its lock scenes ([`lock::scenes`]), so a path only
    /// an override or a scene asks is checked too.
    fn paths(kind: &str) -> Vec<String> {
        let lock_scenes = lock::scenes(kind);
        let scenes = SCENES
            .iter()
            .filter(|(k, _, _)| *k == kind)
            .map(|(_, case, scene)| recording(kind, &format!("{case}.{scene}")))
            .chain(
                lock_scenes
                    .iter()
                    .map(|scene| recording(kind, &format!("lock.{scene}"))),
            );
        CASES
            .iter()
            .flat_map(|case| {
                let own = recordings()
                    .join(kind)
                    .join(format!("{case}.self_managed.json"));
                std::iter::once(recording(kind, case)).chain(own_recording(&own))
            })
            .chain(scenes)
            .flat_map(|text| {
                let file: Value = serde_json::from_str(&text).unwrap();
                file["exchanges"]
                    .as_array()
                    .cloned()
                    .unwrap_or_default()
                    .into_iter()
                    .filter_map(|e| {
                        e["call"]["endpoint"]["rest"]["path"]
                            .as_str()
                            .map(String::from)
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    /// The path of every REST call in every recording of `kind` on disk, sorted, read apart from
    /// [`paths`]: each file in the forge's folder, whatever registers it. A REST call with no path
    /// is kept as one that [`paths`] cannot list.
    fn rest_calls_on_disk(kind: &str) -> Vec<String> {
        let mut all = Vec::new();
        for entry in std::fs::read_dir(recordings().join(kind)).unwrap() {
            let path = entry.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            let file: Value =
                serde_json::from_str(&text).unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            for exchange in file["exchanges"].as_array().into_iter().flatten() {
                let Some(rest) = exchange["call"]["endpoint"].get("rest") else {
                    continue;
                };
                all.push(match rest["path"].as_str() {
                    Some(listed) => listed.to_string(),
                    None => format!("<a REST call with no path in {}>", path.display()),
                });
            }
        }
        all.sort();
        all
    }

    #[test]
    fn every_recorded_call_on_both_forges_is_listed_with_no_name_of_the_scene() {
        purlis_core::unsteered!();
        for kind in ["github", "gitlab"] {
            let paths = paths(kind);
            // Exactly the REST calls the forge's recordings hold, read from every file on disk,
            // so a reader that skipped a recording, an override or a scene, or a call it could
            // not read, fails here rather than checking less. That every file on disk is a case,
            // an override or a scene is `every_recording_on_both_forges_names_a_case`.
            let on_disk = rest_calls_on_disk(kind);
            assert!(
                !on_disk.is_empty(),
                "{kind}: no recorded REST call was read"
            );
            let mut read = paths.clone();
            read.sort();
            assert_eq!(read, on_disk, "{kind}: the recorded REST calls");
            for path in paths {
                let listed = purlis_core::netlog::template(&path);
                assert!(
                    !listed.contains('?'),
                    "{kind}: {path} keeps its query: {listed}"
                );
                for segment in listed.split('/') {
                    assert!(
                        !SCENE.iter().any(|name| segment.contains(name)),
                        "{kind}: {path} is listed as {listed}, which names {segment}"
                    );
                }
            }
        }
    }
}

/// GitHub's `owned` for a personal account: the org endpoint answers `404`, and the same listing
/// is asked of the user endpoint (GitHub REST `2022-11-28`, "List repositories for a user").
/// GitLab's counterpart is [`gitlab_user_namespace`].
mod github_personal_account {
    use super::*;

    fn page(path: &str, reply: Value) -> Value {
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": reply})
    }

    #[test]
    fn owned_falls_back_to_the_user_endpoint_on_a_404_and_answers_the_same_shape() {
        purlis_core::unsteered!();
        let repos = json!([{"id": 1, "name": "api", "full_name": "acme/api",
            "default_branch": "main", "description": null,
            "html_url": "https://github.com/acme/api",
            "ssh_url": "git@github.com:acme/api.git", "topics": []}]);
        let text = json!({"source": "GitHub REST 2022-11-28, repos: List organization \
                                 repositories (404 for a user), List repositories for a user",
        "exchanges": [
            page("orgs/acme/repos?per_page=100&page=1",
                 json!({"code": 1, "out": "{\"message\":\"Not Found\",\"status\":\"404\"}",
                        "err": "gh: Not Found (HTTP 404)", "status": 404})),
            page("users/acme/repos?per_page=100&page=1",
                 json!({"code": 0, "out": repos.to_string()})),
        ]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(Kind::GitHub).backend_over(recorded.clone());
        let owned = backend.owned(&caller(), &Owner::new("acme")).unwrap();
        assert_eq!(owned.len(), 1);
        assert_eq!(owned[0].path_with_namespace, "acme/api");
        assert_eq!(owned[0].forge, Kind::GitHub);
        spent(&recorded);
    }
}

/// GitLab's `owned` for a user namespace (#803): the group endpoint answers `404 Group Not
/// Found`, and the same listing is asked of the user endpoint (GitLab 19.4 `doc/api/projects.md`,
/// "List all personal projects for a user"), as GitHub falls back from an organisation to a
/// user. A group is still asked first, and only a not-found answer falls back.
mod gitlab_user_namespace {
    use super::*;

    const GROUP: &str = "groups/solo/projects?per_page=100&page=1&include_subgroups=true\
                         &archived=false&with_shared=false";
    const USER: &str = "users/solo/projects?per_page=100&page=1&archived=false";

    fn page(path: &str, reply: Value) -> Value {
        json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
               "reply": reply})
    }

    fn over(exchanges: Value) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
        let text = json!({"source": "GitLab 19.4 REST API docs, groups.md: List projects (404 \
                                     for a user), projects.md: List all personal projects \
                                     for a user",
                          "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(Kind::GitLab).backend_over(recorded.clone());
        (backend, recorded)
    }

    fn personal() -> Value {
        let repos = json!([{"id": 3, "name": "Dots", "path": "dots",
            "path_with_namespace": "solo/dots", "default_branch": "main", "description": null,
            "web_url": "https://gitlab.com/solo/dots",
            "ssh_url_to_repo": "git@gitlab.com:solo/dots.git", "topics": []}]);
        json!({"code": 0, "out": repos.to_string()})
    }

    /// GitLab's answer for a group that does not exist, as `glab api` says it and as the
    /// native transport sees it.
    fn no_such_group() -> [Value; 2] {
        let body = "{\"message\":\"404 Group Not Found\"}";
        [
            json!({"code": 1, "out": body, "err": "glab: 404 Group Not Found (HTTP 404)"}),
            json!({"code": 1, "out": body, "err": "", "status": 404}),
        ]
    }

    #[test]
    fn owned_falls_back_to_the_user_endpoint_on_a_group_404_and_answers_the_same_shape() {
        purlis_core::unsteered!();
        for missing in no_such_group() {
            let (backend, recorded) = over(json!([page(GROUP, missing), page(USER, personal())]));
            let owned = backend.owned(&caller(), &Owner::new("solo")).unwrap();
            assert_eq!(owned.len(), 1);
            assert_eq!(owned[0].name, "dots");
            assert_eq!(owned[0].path_with_namespace, "solo/dots");
            assert_eq!(owned[0].ssh_url, "git@gitlab.com:solo/dots.git");
            assert_eq!(owned[0].forge, Kind::GitLab);
            spent(&recorded);
        }
    }

    #[test]
    fn only_a_not_found_answer_falls_back() {
        purlis_core::unsteered!();
        let forbidden = json!({"code": 1, "out": "{\"message\":\"403 Forbidden\"}", "err": "",
                               "status": 403});
        let (backend, recorded) = over(json!([page(GROUP, forbidden)]));
        let err = backend.owned(&caller(), &Owner::new("solo")).unwrap_err();
        assert_eq!(err.failure(), &Failure::Forbidden, "{err}");
        assert!(err.said().contains("GitLab group 'solo'"), "{err}");
        spent(&recorded);
    }

    #[test]
    fn a_name_that_is_neither_a_group_nor_a_user_fails_in_the_user_endpoints_words() {
        purlis_core::unsteered!();
        let no_user = json!({"code": 1, "out": "{\"message\":\"404 User Not Found\"}",
                             "err": "", "status": 404});
        let [missing, _] = no_such_group();
        let (backend, recorded) = over(json!([page(GROUP, missing), page(USER, no_user)]));
        let err = backend.owned(&caller(), &Owner::new("solo")).unwrap_err();
        assert_eq!(err.failure(), &Failure::NotFound, "{err}");
        assert!(
            err.said()
                .contains("GitLab user 'solo' (no group has that name)")
                && err.said().contains("404 User Not Found"),
            "{err}"
        );
        spent(&recorded);
    }
}

/// GitLab's `owned` for a group lists the group's own projects and its subgroups', never a
/// project another namespace shared into it (#804). `groups/:id/projects` defaults
/// `with_shared` to `true` (GitLab 19.4 `doc/api/groups.md`); GitHub's organisation listing
/// has no such case, so purlis asks with `with_shared=false`. The recording answers only that
/// request, so a listing asked without it fails here.
mod gitlab_shared_projects {
    use super::*;

    #[test]
    fn a_project_shared_into_the_group_is_not_discovered_as_the_groups() {
        purlis_core::unsteered!();
        let own = json!([{"id": 1, "name": "Api", "path": "api", "path_with_namespace": "acme/api",
            "default_branch": "main", "description": null, "web_url": "https://gitlab.com/acme/api",
            "ssh_url_to_repo": "git@gitlab.com:acme/api.git", "topics": []}]);
        let text = json!({"source": "GitLab 19.4 REST API docs, groups.md: List projects \
                                     (with_shared defaults to true)",
            "exchanges": [{"call": {"endpoint": {"rest": {"method": null,
                "path": "groups/acme/projects?per_page=100&page=1&include_subgroups=true\
                         &archived=false&with_shared=false"}}, "fields": []},
                "reply": {"code": 0, "out": own.to_string()}}]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(Kind::GitLab).backend_over(recorded.clone());
        let owned = backend.owned(&caller(), &Owner::new("acme")).unwrap();
        let paths: Vec<&str> = owned
            .iter()
            .map(|r| r.path_with_namespace.as_str())
            .collect();
        assert_eq!(paths, ["acme/api"], "only the group's own projects");
        spent(&recorded);
    }
}

/// FW-2a's and FW-2b's acceptance: the contract passes against the native client with no `gh`
/// or `glab` on `PATH`, on github.com, gitlab.com, a GitHub Enterprise Server and a self-managed
/// GitLab (FG-3). Every native case
/// runs again in a child of this binary whose environment is emptied and whose `PATH` is one
/// empty directory.
#[test]
fn the_native_contract_passes_with_no_forge_cli_on_path() {
    purlis_core::unsteered!();
    let empty = tempfile::tempdir().unwrap();
    let home = tempfile::tempdir().unwrap();
    let out = purlis_core::forklock::output(
        std::process::Command::new(std::env::current_exe().unwrap())
            .args([
                "forge_contract::github_native::",
                "forge_contract::gitlab_native::",
                "forge_contract::github_self_managed::",
                "forge_contract::gitlab_self_managed::",
                "--test-threads=2",
            ])
            .env_clear()
            .env("PATH", empty.path())
            .env("HOME", home.path()),
    )
    .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success(),
        "the native contract failed with no CLI on PATH:\n{said}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
    assert!(
        said.contains(&format!("{} passed", 4 * CASES.len())),
        "the child did not run every native case:\n{said}"
    );
}

/// The live run's per-run branches (`live.rs`, spec §7), made against a fixture that answers as
/// GitHub's REST API `2022-11-28` does: `git/refs` makes one, and when GitHub refuses with its
/// bare `Reference update failed`, the run either moves a branch an earlier try left at the same
/// name or says what on the fixture blocks it. The night of 2026-12-07 went red on that bare 422
/// with nothing more to read (run 47858550461).
mod the_per_run_branch {
    use super::*;
    use purlis_core::forge::transport::{Call, Endpoint, Field, Method};
    use std::cell::RefCell;

    const API: &str = "repos/fixture/api";
    const NAME: &str = "live/7-1/comment/base";
    const AT: &str = "0123456789abcdef0123456789abcdef01234567";
    const REFUSED: &str = "Reference update failed (HTTP 422)";

    /// A fixture: `refs` are the branches it holds, `rules` what `rules/branches/<name>`
    /// answers, and a new branch is refused when `refuse` says so. It keeps every write.
    struct Fixture {
        refs: Vec<&'static str>,
        rules: Value,
        refuse: bool,
        writes: RefCell<Vec<Call>>,
    }

    impl Fixture {
        fn new(refs: Vec<&'static str>, rules: Value, refuse: bool) -> Self {
            Self {
                refs,
                rules,
                refuse,
                writes: RefCell::default(),
            }
        }

        fn get(&self, path: &str) -> Result<Value, String> {
            if let Some(name) = path.strip_prefix(&format!("{API}/git/ref/heads/")) {
                return self
                    .refs
                    .iter()
                    .find(|r| **r == name)
                    .map(|r| json!({"ref": format!("refs/heads/{r}"), "object": {"sha": "f00d"}}))
                    .ok_or_else(|| format!("{path}: Not Found (HTTP 404)"));
            }
            if path == format!("{API}/rules/branches/{NAME}") {
                return Ok(self.rules.clone());
            }
            Err(format!("nothing answers {path}"))
        }

        fn write(&self, call: &Call) -> Result<Value, String> {
            self.writes.borrow_mut().push(call.clone());
            let Endpoint::Rest { method, path } = &call.endpoint else {
                return Err("not REST".into());
            };
            match (method, path.as_str()) {
                (Some(Method::Post), p) if p == format!("{API}/git/refs") => {
                    if self.refuse {
                        Err(format!("{:?}: {REFUSED}", call.endpoint))
                    } else {
                        Ok(json!({"ref": format!("refs/heads/{NAME}")}))
                    }
                }
                (Some(Method::Patch), p) if p == format!("{API}/git/refs/heads/{NAME}") => {
                    Ok(json!({"ref": format!("refs/heads/{NAME}")}))
                }
                _ => Err(format!("nothing answers {path}")),
            }
        }

        fn make(&self) -> Result<(), String> {
            live::branch_at(API, NAME, AT, &|p| self.get(p), &|c| self.write(c))
        }

        fn methods(&self) -> Vec<Option<Method>> {
            self.writes
                .borrow()
                .iter()
                .map(|c| match &c.endpoint {
                    Endpoint::Rest { method, .. } => *method,
                    Endpoint::Graphql => None,
                })
                .collect()
        }
    }

    #[test]
    fn a_branch_the_fixture_takes_is_made_once_at_the_commit() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(Vec::new(), json!([]), false);
        assert_eq!(fixture.make(), Ok(()));
        let writes = fixture.writes.borrow();
        assert_eq!(writes.len(), 1, "{writes:?}");
        assert_eq!(
            writes[0].fields,
            vec![
                Field::text("ref", &format!("refs/heads/{NAME}")),
                Field::text("sha", AT)
            ]
        );
    }

    #[test]
    fn a_branch_an_earlier_try_left_at_the_same_name_is_moved_to_the_commit() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(vec![NAME], json!([]), true);
        assert_eq!(fixture.make(), Ok(()));
        assert_eq!(
            fixture.methods(),
            vec![Some(Method::Post), Some(Method::Patch)]
        );
        assert_eq!(
            fixture.writes.borrow()[1].fields,
            vec![Field::text("sha", AT), Field::typed("force", "true")]
        );
    }

    #[test]
    fn a_branch_named_as_a_folder_above_it_is_named_as_what_blocks_the_scene() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(vec!["live"], json!([]), true);
        let said = fixture.make().unwrap_err();
        assert!(said.contains(REFUSED), "{said}");
        assert!(
            said.contains("`live`") && said.contains("fixture/api") && said.contains("admin"),
            "{said}"
        );
        assert_eq!(
            fixture.methods(),
            vec![Some(Method::Post)],
            "nothing is deleted"
        );
    }

    #[test]
    fn a_rule_that_applies_to_the_branch_is_named_with_its_ruleset() {
        purlis_core::unsteered!();
        let rules = json!([{"type": "creation", "ruleset_source_type": "Repository",
                            "ruleset_source": "fixture/api", "ruleset_id": 42}]);
        let fixture = Fixture::new(Vec::new(), rules, true);
        let said = fixture.make().unwrap_err();
        assert!(said.contains(REFUSED), "{said}");
        assert!(
            said.contains("creation") && said.contains("42") && said.contains("only-live"),
            "{said}"
        );
    }

    #[test]
    fn with_no_blocker_to_be_found_the_token_is_what_is_left_to_check() {
        purlis_core::unsteered!();
        let fixture = Fixture::new(Vec::new(), json!([]), true);
        let said = fixture.make().unwrap_err();
        assert!(said.contains(REFUSED), "{said}");
        assert!(said.contains("Contents"), "{said}");
    }
}

/// The live run reads its scene from each forge's own fields (`live.rs`): the two repos' ids, the
/// request open from the save branch and the one that landed. Here against answers shaped as
/// each forge's documentation shows them (GitHub REST `2022-11-28` repos and pulls; GitLab 19.4
/// `projects.md` and `merge_requests.md`).
mod the_live_scene {
    use super::*;

    fn answering(answers: Vec<(String, Value)>) -> impl Fn(&str) -> Result<Value, String> {
        move |path: &str| {
            answers
                .iter()
                .find(|(p, _)| p == path)
                .map(|(_, v)| v.clone())
                .ok_or_else(|| format!("nothing answers {path}"))
        }
    }

    fn github(landed: Value) -> Vec<(String, Value)> {
        vec![
            (
                "repos/fixture/api".into(),
                json!({"id": 101, "full_name": "fixture/api", "private": false}),
            ),
            ("repos/fixture/web".into(), json!({"id": 102, "full_name": "fixture/web"})),
            ("repos/fixture/queue".into(), json!({"id": 103, "full_name": "fixture/queue"})),
            (
                "repos/fixture/api/pulls?state=open&head=fixture:charter%2Fsave&base=main&per_page=1"
                    .into(),
                json!([{"number": 2, "state": "open", "title": "Add one CI job",
                        "user": {"login": "ana"}, "head": {"ref": "charter/save", "sha": SHA}}]),
            ),
            (
                "repos/fixture/api/pulls?state=closed&head=fixture:charter%2Flanded&per_page=1"
                    .into(),
                landed,
            ),
        ]
    }

    #[test]
    fn github_names_the_open_request_its_head_and_the_merge_commit_of_the_one_that_landed() {
        purlis_core::unsteered!();
        let landed = json!([{"number": 1, "state": "closed",
                             "merged_at": "2026-10-04T00:00:00Z", "merge_commit_sha": MERGE}]);
        let get = answering(github(landed));
        let scene = live::discover(Kind::GitHub, "github.com", "fixture", &get).unwrap();
        assert_eq!(
            (
                scene.api_id.as_str(),
                scene.web_id.as_str(),
                scene.tree_id.as_str()
            ),
            ("101", "102", "101")
        );
        assert_eq!((scene.open, scene.head.as_str()), (2, SHA));
        assert_eq!(
            scene.head_at,
            purlis_core::forge::pr::HeadAt {
                sha: SHA.into(),
                base: "main".into(),
                title: "Add one CI job".into(),
                author: "ana".into(),
                squash: false,
                conflicts: false,
                from: Some(purlis_core::forge::pr::HeadBranch {
                    repo_id: 101,
                    branch: "charter/save".into(),
                }),
            }
        );
        assert_eq!(
            (scene.queue_id.as_deref(), scene.api_visibility),
            (Some("103"), Visibility::Public),
            "the fixture's `queue`, and `api` by its private flag"
        );
        assert_eq!((scene.merged, scene.merge.as_str()), (1, MERGE));
        assert_eq!(scene.opened_from, live::OPENED_FROM);
        assert_eq!(
            (scene.opened, scene.created.clone(), scene.queue),
            (None, None, false)
        );
        assert_eq!(
            scene.request_url(2),
            "https://github.com/fixture/api/pull/2"
        );
    }

    #[test]
    fn github_names_the_failed_check_run_of_charter_red_and_gitlab_names_none() {
        purlis_core::unsteered!();
        let landed = json!([{"number": 1, "state": "closed",
                             "merged_at": "2026-10-04T00:00:00Z", "merge_commit_sha": MERGE}]);
        let mut answers = github(landed);
        answers.push((
            "repos/fixture/api/commits/charter%2Fred/check-runs?per_page=100".into(),
            json!({"total_count": 2, "check_runs": [
                {"id": 70, "name": "check", "conclusion": "success"},
                {"id": 71, "name": "lint", "conclusion": "failure"}]}),
        ));
        let scene =
            live::discover(Kind::GitHub, "github.com", "fixture", &answering(answers)).unwrap();
        assert_eq!(scene.red, Some((71, "lint".to_string())));
        assert_eq!((scene.base.as_str(), scene.repo.as_str()), ("main", "api"));
        // A fixture that has no `charter/red` leaves the other cases their scene.
        let landed = json!([{"number": 1, "state": "closed",
                             "merged_at": "2026-10-04T00:00:00Z", "merge_commit_sha": MERGE}]);
        let bare = live::discover(
            Kind::GitHub,
            "github.com",
            "fixture",
            &answering(github(landed)),
        )
        .unwrap();
        assert_eq!(bare.red, None);
    }

    #[test]
    fn a_github_request_closed_without_merging_is_no_landed_request() {
        purlis_core::unsteered!();
        let closed = json!([{"number": 1, "state": "closed", "merged_at": null,
                             "merge_commit_sha": MERGE}]);
        let get = answering(github(closed));
        let refused = live::discover(Kind::GitHub, "github.com", "fixture", &get).unwrap_err();
        assert!(refused.contains("closed, not merged"), "{refused}");
    }

    #[test]
    fn gitlab_reads_iids_and_escapes_the_repo_as_one_segment() {
        purlis_core::unsteered!();
        let get = answering(vec![
            (
                "projects/fixture%2Fapi".into(),
                json!({"id": 201, "visibility": "private"}),
            ),
            ("projects/fixture%2Fweb".into(), json!({"id": 202})),
            (
                "projects/fixture%2Fapi/merge_requests?state=opened&source_branch=charter%2Fsave&target_branch=main&per_page=1"
                    .into(),
                json!([{"id": 9001, "iid": 2, "sha": SHA, "title": "Add one CI job",
                        "author": {"username": "ana"}}]),
            ),
            (
                "projects/fixture%2Fapi/merge_requests?state=merged&source_branch=charter%2Flanded&per_page=1"
                    .into(),
                json!([{"id": 9000, "iid": 1, "merge_commit_sha": MERGE}]),
            ),
        ]);
        let scene = live::discover(Kind::GitLab, "gitlab.com", "fixture", &get).unwrap();
        assert_eq!(
            (scene.api_id.as_str(), scene.web_id.as_str()),
            ("201", "202")
        );
        assert_eq!((scene.open, scene.head.as_str()), (2, SHA));
        assert_eq!(
            (
                scene.head_at.title.as_str(),
                scene.head_at.author.as_str(),
                scene.head_at.squash
            ),
            ("Add one CI job", "ana", false)
        );
        assert_eq!(
            (scene.queue_id.clone(), scene.api_visibility),
            (None, Visibility::Private),
            "no `queue` on GitLab; `api` by its visibility word"
        );
        assert_eq!((scene.merged, scene.merge.as_str()), (1, MERGE));
        assert_eq!(
            scene.issue_url(5),
            "https://gitlab.com/fixture/api/-/work_items/5"
        );
    }

    /// The issues `create` leaves behind are found by the harness's own listing, by the label
    /// `create` gives them and the case's title, and closed by the numbers that listing names: never a pull request, never an issue
    /// with another title.
    #[test]
    fn the_sweep_closes_only_open_issues_with_the_cases_title() {
        purlis_core::unsteered!();
        let closed = std::cell::RefCell::new(Vec::new());
        let list = |path: &str| -> Result<Value, String> {
            assert_eq!(
                path, "repos/fixture/api/issues?state=open&labels=ws%3Aalpha&per_page=100",
                "by the label `create` puts on it"
            );
            Ok(json!([
                {"number": 7, "title": live::ISSUE_TITLE},
                {"number": 8, "title": "Something else"},
                {"number": 9, "title": live::ISSUE_TITLE, "pull_request": {"url": "x"}},
                {"number": 10, "title": live::ISSUE_TITLE},
            ]))
        };
        let close = |number: u64| -> Result<(), String> {
            closed.borrow_mut().push(number);
            Ok(())
        };
        let swept = live::sweep(
            Kind::GitHub,
            "repos/fixture/api",
            None,
            &list,
            &close,
            &|_| panic!("no number to wait for"),
        )
        .unwrap();
        assert_eq!(swept, [7, 10]);
        assert_eq!(*closed.borrow(), [7, 10]);

        let gitlab = |path: &str| -> Result<Value, String> {
            assert_eq!(
                path,
                "projects/fixture%2Fapi/issues?state=opened&labels=charter%3A%3Aws%3A%3Aalpha&per_page=100"
            );
            Ok(json!([{"id": 5001, "iid": 3, "title": live::ISSUE_TITLE}]))
        };
        let swept = live::sweep(
            Kind::GitLab,
            "projects/fixture%2Fapi",
            None,
            &gitlab,
            &|_| Ok(()),
            &|_| panic!("no number to wait for"),
        )
        .unwrap();
        assert_eq!(swept, [3], "by its iid, not its id");
    }

    /// A forge's issue list follows a create only eventually: the nightly of 2026-12-04 listed
    /// the issue an earlier run left and not the one just made. The sweep after a create lists
    /// again, after a pause, until the new one is named, and closes the stale one too, once.
    #[test]
    fn the_sweep_after_a_create_waits_for_the_listing_to_name_the_new_issue() {
        purlis_core::unsteered!();
        let asked = std::cell::Cell::new(0);
        let stale_then_fresh = |_: &str| -> Result<Value, String> {
            asked.set(asked.get() + 1);
            Ok(match asked.get() {
                1 | 2 => json!([{"number": 3, "title": live::ISSUE_TITLE}]),
                _ => json!([
                    {"number": 3, "title": live::ISSUE_TITLE},
                    {"number": 4, "title": live::ISSUE_TITLE},
                ]),
            })
        };
        let closed = std::cell::RefCell::new(Vec::new());
        let close = |number: u64| -> Result<(), String> {
            closed.borrow_mut().push(number);
            Ok(())
        };
        let paused = std::cell::RefCell::new(Vec::new());
        let pause = |d: std::time::Duration| paused.borrow_mut().push(d);
        let swept = live::sweep(
            Kind::GitHub,
            "repos/fixture/api",
            Some(4),
            &stale_then_fresh,
            &close,
            &pause,
        )
        .unwrap();
        assert_eq!(swept, [3, 4], "the stale issue and the new one");
        assert_eq!(*closed.borrow(), [3, 4], "each closed once");
        assert_eq!(
            *paused.borrow(),
            live::PAUSES[..2],
            "two pauses, then named"
        );

        // One that is never named is waited for no longer than the pauses, then answered absent.
        paused.borrow_mut().clear();
        let always_stale = |_: &str| -> Result<Value, String> {
            Ok(json!([{"number": 3, "title": live::ISSUE_TITLE}]))
        };
        let swept = live::sweep(
            Kind::GitHub,
            "repos/fixture/api",
            Some(4),
            &always_stale,
            &|_| Ok(()),
            &pause,
        )
        .unwrap();
        assert_eq!(swept, [3]);
        assert_eq!(*paused.borrow(), live::PAUSES);
        assert!(
            live::PAUSES.iter().sum::<std::time::Duration>() <= std::time::Duration::from_secs(20)
        );
    }

    #[test]
    fn a_fixture_with_no_open_request_says_which_one_it_lacks() {
        purlis_core::unsteered!();
        let mut answers = github(json!([]));
        answers
            .iter_mut()
            .find(|(path, _)| path.contains("state=open"))
            .expect("the open request's listing")
            .1 = json!([]);
        let refused =
            live::discover(Kind::GitHub, "github.com", "fixture", &answering(answers)).unwrap_err();
        assert!(
            refused.contains("request open from charter/save into main"),
            "{refused}"
        );
    }
}

/// A save in `pr-merge` mode: purlis merges its request itself, behind its own reading of every
/// check at the commit the save pushed (ADR 0051, amended 2026-10-13). Never on red, required
/// or not; never before its checks had the chance to start; and with no check at all, only
/// when nothing the repository shows says one will run. Each scene runs on the recorded and
/// the native transport, and none records a call asking the forge to auto-merge: one sent
/// would find nothing, and fail the case.
mod merge_when_ready_scenes {
    use super::*;

    const PR: Pr = Pr {
        number: 12,
        url: String::new(),
    };
    /// The request each scene's save may merge: at [`SHA`], from its save branch, into `main`.
    const AT: Pinned = Pinned {
        sha: SHA,
        branch: "purlis/save/test",
        base: "main",
    };
    /// The head has been on the forge long enough for its checks to have started.
    const SETTLED: Gate = Gate::Checks { settled: true };
    /// The head was pushed a moment ago.
    const FRESH: Gate = Gate::Checks { settled: false };

    /// `kind`'s backend over the scene `<case>.<scene>.json`, the caller to ask as, and the
    /// check that every recorded exchange was asked for.
    fn scene(kind: &str, name: &str, how: How) -> (Box<dyn ForgeBackend>, Caller, Box<dyn Fn()>) {
        let text = recording(kind, &format!("merge_when_ready.{name}"));
        match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let check = recorded.clone();
                (
                    Forge::default_of(Kind::parse(kind).unwrap()).backend_over(recorded),
                    caller(),
                    Box::new(move || check.spent()),
                )
            }
            _ => {
                // A native case asks as the account it signed in with.
                let over = native::over(kind, default_host(kind), &text);
                (over.backend, over.caller, over.check)
            }
        }
    }

    const HOWS: [How; 2] = [How::Recorded, How::Native];
    const BOTH: [&str; 2] = ["github", "gitlab"];

    /// The names of what a red answer carries.
    fn names(failed: &[FailedCheck]) -> Vec<&str> {
        failed.iter().map(|check| check.name.as_str()).collect()
    }

    /// The fault this lane fixes: straight after the push no check has registered, and purlis
    /// merged; the check then failed on a request already merged. Now the first look waits,
    /// and the next one finds the failure and leaves the request open, named.
    #[test]
    fn no_check_straight_after_the_push_waits_and_a_check_that_then_fails_is_never_merged() {
        purlis_core::unsteered!();
        // No merge call is recorded: one sent would find nothing, and fail the case.
        for kind in BOTH {
            for how in HOWS {
                let (backend, me, check) = scene(kind, "late_failure", how);
                let first = backend.merge_when_ready(&me, "acme/api", &PR, &AT, FRESH);
                assert!(
                    matches!(&first, Ok(Ready::Waiting(why)) if why.contains("not had time to start")),
                    "{kind}: {first:?}"
                );
                let later = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
                let Ok(Ready::Red(failed)) = &later else {
                    panic!("{kind}: {later:?}");
                };
                assert_eq!(failed.len(), 1, "{kind}: {failed:?}");
                check();
            }
        }
    }

    /// No check, and no sign of CI anywhere: it still waits while the head is new, and is
    /// merged once the head is settled and nothing the repository shows says a check will run.
    #[test]
    fn a_request_with_no_check_and_no_sign_of_ci_is_merged_once_its_head_is_settled() {
        purlis_core::unsteered!();
        for kind in BOTH {
            for how in HOWS {
                let (backend, me, check) = scene(kind, "no_checks", how);
                let first = backend.merge_when_ready(&me, "acme/api", &PR, &AT, FRESH);
                assert!(matches!(first, Ok(Ready::Waiting(_))), "{kind}: {first:?}");
                assert_eq!(
                    backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED),
                    Ok(Ready::Merged),
                    "{kind}"
                );
                check();
            }
        }
    }

    /// No check at a settled head, in a repository whose other requests have them: checks are
    /// expected, so it waits, and nothing is merged.
    #[test]
    fn a_request_with_no_check_waits_where_the_repository_runs_checks_on_requests() {
        purlis_core::unsteered!();
        let scenes = [
            ("github", "expected", "#11, another pull request"),
            ("github", "expected_own", "an earlier commit of #12"),
            ("gitlab", "expected", "ran a pipeline for feature/x"),
        ];
        for (kind, name, sign) in scenes {
            for how in HOWS {
                let (backend, me, check) = scene(kind, name, how);
                let got = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
                assert!(
                    matches!(&got, Ok(Ready::Stalled(why)) if why.contains(sign)),
                    "{kind} {name}: {got:?}"
                );
                check();
            }
        }
    }

    /// GitLab skipped the pipeline at the head (`[ci skip]`): its own word that none will run,
    /// so nothing more is asked before it merges.
    #[test]
    fn a_gitlab_request_whose_pipeline_was_skipped_is_merged_with_no_more_asked() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "skipped", how);
            assert_eq!(
                backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED),
                Ok(Ready::Merged)
            );
            check();
        }
    }

    /// The one pipeline at the head is an external one: a commit status set through the API
    /// (source `external`), as on forge-live's per-run head (`live::passes_at_head`). It is
    /// judged by its status like any other, so a passed one is merged.
    #[test]
    fn a_gitlab_request_whose_one_pipeline_is_a_passing_external_status_is_merged() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "external", how);
            assert_eq!(
                backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED),
                Ok(Ready::Merged)
            );
            check();
        }
    }

    #[test]
    fn a_request_whose_checks_are_running_waits_and_is_merged_once_they_pass() {
        purlis_core::unsteered!();
        for kind in BOTH {
            for how in HOWS {
                let (backend, me, check) = scene(kind, "pending", how);
                let first = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
                assert!(matches!(first, Ok(Ready::Waiting(_))), "{kind}: {first:?}");
                // The next look, once the checks passed.
                assert_eq!(
                    backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED),
                    Ok(Ready::Merged),
                    "{kind}"
                );
                check();
            }
        }
    }

    #[test]
    fn a_request_with_a_failing_check_stays_open_and_names_the_check_with_its_page() {
        purlis_core::unsteered!();
        // No merge call is recorded: one sent would find nothing, and fail the case.
        let named = [
            (
                "github",
                "lint",
                "https://github.com/acme/api/actions/runs/9/job/5",
            ),
            (
                "gitlab",
                "pipeline #77 (failed)",
                "https://gitlab.com/acme/api/-/pipelines/77",
            ),
        ];
        for (kind, name, page) in named {
            for how in HOWS {
                let (backend, me, check) = scene(kind, "failing", how);
                // Red whether or not the head is settled: a failure is a failure at once.
                let got = backend.merge_when_ready(&me, "acme/api", &PR, &AT, FRESH);
                let Ok(Ready::Red(failed)) = &got else {
                    panic!("{kind}: {got:?}");
                };
                // The passing and the skipped check beside it are not named.
                assert_eq!(names(failed), [name], "{kind}");
                assert_eq!(failed[0].url.as_deref(), Some(page), "{kind}");
                check();
            }
        }
    }

    /// Cancelled, timed out and waiting on a person did not pass (fail closed); a stale run is
    /// not counted at all.
    #[test]
    fn a_cancelled_or_timed_out_check_did_not_pass_and_the_request_is_red() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "cancelled", how);
            let got = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
            let Ok(Ready::Red(failed)) = &got else {
                panic!("{got:?}");
            };
            assert_eq!(names(failed), ["build", "e2e", "deploy"]);
            check();

            let (backend, me, check) = scene("gitlab", "cancelled", how);
            let got = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
            let Ok(Ready::Red(failed)) = &got else {
                panic!("{got:?}");
            };
            assert_eq!(names(failed), ["pipeline #77 (canceled)"]);
            check();
        }
    }

    /// Neutral and skipped are checks that ran and had nothing against it: they pass.
    #[test]
    fn a_github_request_whose_checks_are_neutral_or_skipped_is_merged() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "passed_quietly", how);
            assert_eq!(
                backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED),
                Ok(Ready::Merged)
            );
            check();
        }
    }

    /// A failing check the branch does not require: the forge would merge past it (GitHub's
    /// auto-merge waits for required checks only; GitLab calls the request `mergeable`).
    /// purlis's own gate says red, whatever the repository's settings are. Only the person's
    /// own "merge it as it stands" merges it, and that reads no check at all.
    #[test]
    fn a_failing_check_that_is_not_required_is_red_and_only_the_person_merges_past_it() {
        purlis_core::unsteered!();
        for (kind, name) in [("github", "coverage"), ("gitlab", "pipeline #77 (failed)")] {
            for how in HOWS {
                let (backend, me, check) = scene(kind, "unrequired", how);
                let got = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
                let Ok(Ready::Red(failed)) = &got else {
                    panic!("{kind}: {got:?}");
                };
                assert_eq!(names(failed), [name], "{kind}");
                assert_eq!(
                    backend.merge_when_ready(&me, "acme/api", &PR, &AT, Gate::Person),
                    Ok(Ready::Merged),
                    "{kind}"
                );
                check();
            }
        }
    }

    /// A branch that lands through a merge queue or a merge train is never merged directly:
    /// once every check passed, the request is put in the queue at the pushed commit (#805).
    #[test]
    fn a_request_whose_branch_lands_through_a_queue_is_put_in_it_once_its_checks_pass() {
        purlis_core::unsteered!();
        // No merge call is recorded: one sent would find nothing, and fail the case.
        for (kind, word) in [("github", "merge queue"), ("gitlab", "merge train")] {
            for how in HOWS {
                let (backend, me, check) = scene(kind, "queue", how);
                let got = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
                assert!(
                    matches!(&got, Ok(Ready::Queued(said)) if said.contains(word)),
                    "{kind}: {got:?}"
                );
                check();
            }
        }
    }

    /// A GitLab repo whose project answer has no `merge_trains_enabled` (#9289) may have a
    /// train, so a request whose pipelines passed is neither merged directly, past a train
    /// that may be there, nor put on one that may not: it stays open for a person, who lands
    /// it. Neither a merge call nor a train call is recorded.
    #[test]
    fn a_gitlab_repo_that_does_not_say_whether_it_has_a_train_is_left_to_a_person() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "unknown_train", how);
            let got = backend.merge_when_ready(&me, "acme/api", &PR, &AT, SETTLED);
            assert!(
                matches!(&got, Ok(Ready::Refused(why)) if why.contains("landed by a person")),
                "{got:?}"
            );
            check();
        }
    }

    /// A GitLab train repo whose merge request has no passing pipeline yet is not put on the
    /// train, and not merged past it either.
    #[test]
    fn a_gitlab_train_repo_is_never_merged_past_its_train() {
        purlis_core::unsteered!();
        // Neither a merge call nor a train call is recorded.
        let get = |path: &str, out: Value| {
            json!({"call": {"endpoint": {"rest": {"method": null, "path": path}}, "fields": []},
                   "reply": {"code": 0, "out": out.to_string()}})
        };
        let text = json!({"source": "GitLab 19.4 REST API docs, projects.md (merge_trains_enabled)",
                          "exchanges": [
            get("projects/acme%2Fapi", json!({"squash_option": "default_off",
                                              "merge_trains_enabled": true})),
            get("projects/acme%2Fapi/merge_requests/12",
                gl_mr("ci_still_running")),
            get("projects/acme%2Fapi/merge_requests/12/pipelines?per_page=100",
                json!([{"id": 77, "sha": SHA, "status": "running"}])),
        ]});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        let backend = Forge::default_of(Kind::GitLab).backend_over(recorded.clone());
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(matches!(got, Ok(Ready::Waiting(_))), "{got:?}");
        spent(&recorded);
    }

    // ------------------------------------------------------------------------------------ //
    // The review's cases (qw371, round 2), each over an inline recording.                     //
    // ------------------------------------------------------------------------------------ //

    fn rest(method: Option<&str>, path: &str, fields: Value, out: Value) -> Value {
        json!({"call": {"endpoint": {"rest": {"method": method, "path": path}}, "fields": fields},
               "reply": {"code": 0, "out": out.to_string()}})
    }

    fn get(path: &str, out: Value) -> Value {
        rest(None, path, json!([]), out)
    }

    fn over(kind: Kind, exchanges: Vec<Value>) -> (Box<dyn ForgeBackend>, Arc<Recorded>) {
        let text = json!({"source": "inline, after the forge's API docs", "exchanges": exchanges});
        let recorded = Arc::new(Recorded::parse(&text.to_string()).unwrap());
        (
            Forge::default_of(kind).backend_over(recorded.clone()),
            recorded,
        )
    }

    const READY: &str = include_str!("../../src/forge/github/queries/merge_ready.graphql");

    /// GitHub's `MergeReady` answer for #12 at [`SHA`]: purlis's own request from its save
    /// branch into `main`, last touched long ago, in merge state `state`.
    fn gh_ready(state: &str) -> Value {
        json!({"call": {"endpoint": "graphql", "fields": [
                    {"text": ["query", READY]}, {"text": ["owner", "acme"]},
                    {"text": ["name", "api"]}, {"typed": ["number", "12"]}]},
               "reply": {"code": 0, "out": json!({"data": {"repository": {
                    "rebaseMergeAllowed": true, "mergeCommitAllowed": true,
                    "squashMergeAllowed": true,
                    "pullRequest": {"state": "OPEN", "isDraft": false, "headRefOid": SHA,
                        "mergeStateStatus": state, "reviewDecision": null,
                        "isMergeQueueEnabled": false, "baseRefName": "main",
                        "headRefName": "purlis/save/test", "isCrossRepository": false,
                        "updatedAt": "2026-01-01T00:00:00Z", "body": "",
                        "commits": {"nodes": [{"commit": {"oid": SHA,
                                                          "statusCheckRollup": null}}]}}}}})
                    .to_string()}})
    }

    fn gh_runs(page: &str, total: u64, runs: Vec<Value>) -> Value {
        get(
            &format!("repos/acme/api/commits/{SHA}/check-runs?per_page=100{page}"),
            json!({"total_count": total, "check_runs": runs}),
        )
    }

    fn gh_statuses(statuses: Value) -> Value {
        let total = statuses.as_array().map_or(0, Vec::len);
        get(
            &format!("repos/acme/api/commits/{SHA}/status?per_page=100"),
            json!({"state": "success", "total_count": total, "statuses": statuses}),
        )
    }

    fn passing(n: usize) -> Value {
        json!({"id": n, "name": format!("job {n}"), "status": "completed",
               "conclusion": "success"})
    }

    /// Review N1: a bot's green status seconds after the push, before the workflow's own runs
    /// exist, is not every check. It waits, and no merge call is recorded.
    #[test]
    fn one_passed_check_at_a_head_just_pushed_waits_and_nothing_is_merged() {
        purlis_core::unsteered!();
        let (backend, recorded) = over(
            Kind::GitHub,
            vec![
                gh_ready("CLEAN"),
                gh_runs("", 0, vec![]),
                gh_statuses(json!([{"context": "dco", "state": "success"}])),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, FRESH);
        assert!(
            matches!(&got, Ok(Ready::Waiting(why)) if why.contains("may not have started")),
            "{got:?}"
        );
        spent(&recorded);
    }

    /// Review N3: more check runs than one page holds are all read, so a failed one on the
    /// second page is seen, and the request is red rather than waiting for ever.
    #[test]
    fn more_checks_than_one_page_holds_are_all_read() {
        purlis_core::unsteered!();
        let mut second: Vec<Value> = (100..149).map(passing).collect();
        second.push(json!({"id": 149, "name": "late", "status": "completed",
                           "conclusion": "failure"}));
        let (backend, recorded) = over(
            Kind::GitHub,
            vec![
                gh_ready("UNSTABLE"),
                gh_runs("", 150, (0..100).map(passing).collect()),
                gh_runs("&page=2", 150, second),
                gh_statuses(json!([])),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        let Ok(Ready::Red(failed)) = &got else {
            panic!("{got:?}");
        };
        assert_eq!(names(failed), ["late"]);
        spent(&recorded);
    }

    /// More checks than purlis reads at all: it waits, in words that say so, and reads no
    /// further page than its bound.
    #[test]
    fn too_many_checks_to_read_waits_and_says_so() {
        purlis_core::unsteered!();
        let (backend, recorded) = over(
            Kind::GitHub,
            vec![
                gh_ready("CLEAN"),
                gh_runs("", 5000, (0..100).map(passing).collect()),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(
            matches!(&got, Ok(Ready::Stalled(why)) if why.contains("too many checks to read")),
            "{got:?}"
        );
        spent(&recorded);
    }

    /// Every check passed, and GitHub blocks the request with no review asked for: a check its
    /// branch requires has not reported. That waits; it is not "cannot merge".
    #[test]
    fn a_required_check_that_has_not_reported_waits_and_is_not_called_unmergeable() {
        purlis_core::unsteered!();
        let (backend, recorded) = over(
            Kind::GitHub,
            vec![
                gh_ready("BLOCKED"),
                gh_runs("", 1, vec![passing(1)]),
                gh_statuses(json!([])),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(
            matches!(&got, Ok(Ready::Stalled(why)) if why.contains("requires has not reported")),
            "{got:?}"
        );
        spent(&recorded);

        // GitLab's word for the same: a pipeline must pass, and none has run.
        let (backend, recorded) = over(
            Kind::GitLab,
            vec![
                get(
                    "projects/acme%2Fapi",
                    json!({"squash_option": "default_off", "merge_trains_enabled": false}),
                ),
                get(
                    "projects/acme%2Fapi/merge_requests/12",
                    gl_mr("ci_must_pass"),
                ),
                get(
                    "projects/acme%2Fapi/merge_requests/12/pipelines?per_page=100",
                    json!([]),
                ),
                get("projects/acme%2Fapi/pipelines?per_page=20", json!([])),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(
            matches!(&got, Ok(Ready::Stalled(why)) if why.contains("requires a pipeline to pass")),
            "{got:?}"
        );
        spent(&recorded);
    }

    /// GitHub's `MergeReady` answer with one field of the pull request replaced.
    fn gh_ready_with(key: &str, value: Value) -> Value {
        let mut exchange = gh_ready("CLEAN");
        let mut answer: Value =
            serde_json::from_str(exchange["reply"]["out"].as_str().unwrap()).unwrap();
        answer["data"]["repository"]["pullRequest"][key] = value;
        exchange["reply"]["out"] = json!(answer.to_string());
        exchange
    }

    /// Review N8: which request to merge is kept in a file on the machine, and the forge is
    /// the truth. A request that is not purlis's own (a person's branch with no marker, or one
    /// from a fork) is refused before any check is read, for the person's merge too.
    #[test]
    fn a_request_purlis_did_not_open_is_never_merged_whatever_the_machine_kept() {
        purlis_core::unsteered!();
        let theirs = [
            gh_ready_with("headRefName", json!("feature/their-own")),
            gh_ready_with("isCrossRepository", json!(true)),
        ];
        for ready in theirs {
            for gate in [SETTLED, Gate::Person] {
                let (backend, recorded) = over(Kind::GitHub, vec![ready.clone()]);
                let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, gate);
                assert!(
                    matches!(&got, Ok(Ready::Refused(why)) if why.contains("not this save's request")),
                    "{got:?}"
                );
                spent(&recorded);
            }
        }
        // A person's branch whose request carries purlis's marker is purlis's own (a repo's
        // save from a feature branch).
        let mut marked = gh_ready_with("headRefName", json!("feature/x"));
        let mut answer: Value =
            serde_json::from_str(marked["reply"]["out"].as_str().unwrap()).unwrap();
        answer["data"]["repository"]["pullRequest"]["body"] = json!(format!(
            "Saved by purlis.\n\n{}",
            purlis_core::forge::pr::MARKER
        ));
        marked["reply"]["out"] = json!(answer.to_string());
        let (backend, recorded) = over(
            Kind::GitHub,
            vec![
                marked,
                gh_runs("", 1, vec![passing(1)]),
                gh_statuses(json!([])),
            ],
        );
        let from_a_feature_branch = Pinned {
            branch: "feature/x",
            ..AT
        };
        let got =
            backend.merge_when_ready(&caller(), "acme/api", &PR, &from_a_feature_branch, FRESH);
        assert!(matches!(got, Ok(Ready::Waiting(_))), "{got:?}");
        spent(&recorded);

        // The same branch into the same target, and not opened by purlis (no prefix, no
        // marker): a person's own request, which a save leaves as it is, is theirs to merge.
        for gate in [SETTLED, Gate::Person] {
            let (backend, recorded) = over(
                Kind::GitHub,
                vec![gh_ready_with("headRefName", json!("feature/x"))],
            );
            let got =
                backend.merge_when_ready(&caller(), "acme/api", &PR, &from_a_feature_branch, gate);
            assert!(
                matches!(&got, Ok(Ready::Refused(why)) if why.contains("not a request purlis opened")),
                "{got:?}"
            );
            spent(&recorded);
        }

        // GitLab: a merge request from another project is not purlis's own.
        let mut fork = gl_mr("mergeable");
        fork["source_project_id"] = json!(7);
        let (backend, recorded) = over(
            Kind::GitLab,
            vec![
                get(
                    "projects/acme%2Fapi",
                    json!({"squash_option": "default_off", "merge_trains_enabled": false}),
                ),
                get("projects/acme%2Fapi/merge_requests/12", fork),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(
            matches!(&got, Ok(Ready::Refused(why)) if why.contains("not this save's request")),
            "{got:?}"
        );
        spent(&recorded);
    }

    /// Review round 2, R1 and R2: the request merged is **this save's own, into its own
    /// target**. The forge's base must be the configured target, and its head branch must be
    /// the branch this save pushes — not merely a branch purlis names or a body with its
    /// marker: another machine's save request, or a `purlis change` member's, is not this
    /// save's. Refused before any check is read, and for the person's merge too.
    #[test]
    fn only_this_saves_own_request_into_its_own_target_is_merged() {
        purlis_core::unsteered!();
        let marker = purlis_core::forge::pr::MARKER;
        let not_this_saves = [
            // R1: purlis's own branch, into another base.
            (
                gh_ready_with("baseRefName", json!("release")),
                "goes into release",
            ),
            // R2: other requests purlis opened in the same repository.
            (
                gh_ready_with("headRefName", json!("purlis/change/api-2")),
                "from purlis/change/api-2",
            ),
            (
                gh_ready_with("headRefName", json!("purlis/save/another-machine")),
                "from purlis/save/another-machine",
            ),
        ];
        for (ready, said) in not_this_saves {
            for gate in [SETTLED, Gate::Person] {
                let (backend, recorded) = over(Kind::GitHub, vec![ready.clone()]);
                let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, gate);
                assert!(
                    matches!(&got, Ok(Ready::Refused(why)) if why.contains(said)),
                    "{said}: {got:?}"
                );
                spent(&recorded);
            }
        }
        // A marker in the body does not make another branch's request this save's.
        let mut marked = gh_ready_with("headRefName", json!("feature/elsewhere"));
        let mut answer: Value =
            serde_json::from_str(marked["reply"]["out"].as_str().unwrap()).unwrap();
        answer["data"]["repository"]["pullRequest"]["body"] = json!(marker);
        marked["reply"]["out"] = json!(answer.to_string());
        let (backend, recorded) = over(Kind::GitHub, vec![marked]);
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(matches!(got, Ok(Ready::Refused(_))), "{got:?}");
        spent(&recorded);

        // GitLab, the same two rules.
        let mut other_base = gl_mr("mergeable");
        other_base["target_branch"] = json!("release");
        let mut other_head = gl_mr("mergeable");
        other_head["source_branch"] = json!("purlis/change/api-2");
        for (mr, said) in [
            (other_base, "goes into release"),
            (other_head, "from purlis/change/api-2"),
        ] {
            for gate in [SETTLED, Gate::Person] {
                let (backend, recorded) = over(
                    Kind::GitLab,
                    vec![
                        get(
                            "projects/acme%2Fapi",
                            json!({"squash_option": "default_off", "merge_trains_enabled": false}),
                        ),
                        get("projects/acme%2Fapi/merge_requests/12", mr.clone()),
                    ],
                );
                let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, gate);
                assert!(
                    matches!(&got, Ok(Ready::Refused(why)) if why.contains(said)),
                    "{said}: {got:?}"
                );
                spent(&recorded);
            }
        }
    }

    /// Review N4: the machine saying "settled" is not enough. The forge says the request was
    /// touched a moment ago (a push touches it), so a head with no check waits, and whether
    /// the repository runs checks is not even asked. A time the forge does not give settles
    /// nothing either.
    #[test]
    fn a_head_the_forge_says_was_touched_a_moment_ago_is_not_settled_whatever_the_machine_says() {
        purlis_core::unsteered!();
        let now = purlis_core::oldspelling::rfc3339(jiff::Timestamp::now());
        for touched in [json!(now), Value::Null, json!("yesterday")] {
            let (backend, recorded) = over(
                Kind::GitHub,
                vec![
                    gh_ready_with("updatedAt", touched.clone()),
                    gh_runs("", 0, vec![]),
                    gh_statuses(json!([])),
                ],
            );
            let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
            assert!(
                matches!(&got, Ok(Ready::Waiting(why)) if why.contains("not had time to start")),
                "{touched}: {got:?}"
            );
            spent(&recorded);
        }
        let mut fresh = gl_mr("mergeable");
        fresh["updated_at"] = json!(now);
        let (backend, recorded) = over(
            Kind::GitLab,
            vec![
                get(
                    "projects/acme%2Fapi",
                    json!({"squash_option": "default_off", "merge_trains_enabled": false}),
                ),
                get("projects/acme%2Fapi/merge_requests/12", fresh),
                get(
                    "projects/acme%2Fapi/merge_requests/12/pipelines?per_page=100",
                    json!([]),
                ),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(matches!(got, Ok(Ready::Waiting(_))), "{got:?}");
        spent(&recorded);
    }

    /// Review N2 at the seam: a failed branch pipeline under a newer green merge request
    /// pipeline at the same commit is red, and nothing is merged.
    #[test]
    fn two_gitlab_pipelines_at_one_commit_are_both_judged() {
        purlis_core::unsteered!();
        let merge = "projects/acme%2Fapi/merge_requests/12";
        let (backend, recorded) = over(
            Kind::GitLab,
            vec![
                get(
                    "projects/acme%2Fapi",
                    json!({"squash_option": "default_off", "merge_trains_enabled": false}),
                ),
                get(merge, gl_mr("mergeable")),
                get(
                    &format!("{merge}/pipelines?per_page=100"),
                    json!([
                        {"id": 78, "sha": SHA, "source": "merge_request_event",
                         "ref": "refs/merge-requests/12/head", "status": "success"},
                        {"id": 77, "sha": SHA, "source": "push", "ref": "purlis/save/test",
                         "status": "failed"},
                    ]),
                ),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        let Ok(Ready::Red(failed)) = &got else {
            panic!("{got:?}");
        };
        assert_eq!(names(failed), ["pipeline #77 (failed)"]);
        spent(&recorded);
    }

    /// GitLab's record of !12 at [`SHA`]: purlis's own, from its save branch into `main`.
    fn gl_mr(status: &str) -> Value {
        json!({"iid": 12, "state": "opened", "draft": false, "sha": SHA,
               "source_branch": "purlis/save/test", "target_branch": "main",
               "source_project_id": 1, "target_project_id": 1, "description": "",
               "updated_at": "2026-01-01T00:00:00.000Z", "detailed_merge_status": status})
    }

    /// Review N5: GitLab answers the pinned merge by setting the request to merge later. That
    /// would merge whatever head the branch has then, so purlis cancels it at once.
    #[test]
    fn a_gitlab_merge_set_to_happen_later_is_cancelled_at_once() {
        purlis_core::unsteered!();
        let merge = "projects/acme%2Fapi/merge_requests/12";
        let (backend, recorded) = over(
            Kind::GitLab,
            vec![
                get(
                    "projects/acme%2Fapi",
                    json!({"squash_option": "default_off", "merge_trains_enabled": false}),
                ),
                get(merge, gl_mr("mergeable")),
                get(
                    &format!("{merge}/pipelines?per_page=100"),
                    json!([{"id": 77, "sha": SHA, "source": "push", "ref": "purlis/save/test",
                            "status": "success"}]),
                ),
                rest(
                    Some("PUT"),
                    &format!("{merge}/merge"),
                    json!([{"typed": ["squash", "false"]}, {"text": ["sha", SHA]}]),
                    json!({"iid": 12, "state": "opened", "merge_when_pipeline_succeeds": true}),
                ),
                rest(
                    Some("POST"),
                    &format!("{merge}/cancel_merge_when_pipeline_succeeds"),
                    json!([]),
                    json!({"iid": 12, "state": "opened"}),
                ),
            ],
        );
        let got = backend.merge_when_ready(&caller(), "acme/api", &PR, &AT, SETTLED);
        assert!(
            matches!(&got, Ok(Ready::Waiting(why)) if why.contains("cancelled")),
            "{got:?}"
        );
        spent(&recorded);
    }

    /// `request_auto_merge` stays on the seam, and its own recording still answers it. No save
    /// calls it any more (`tests/a_pr_mode_save_…`, `tests/it/a_repo_is_saved_by_its_mode.rs`).
    #[test]
    fn a_repo_with_auto_merge_has_it_queued_when_the_seam_is_asked() {
        purlis_core::unsteered!();
        for kind in BOTH {
            let recorded =
                Arc::new(Recorded::parse(&recording(kind, "request_auto_merge")).unwrap());
            let backend =
                Forge::default_of(Kind::parse(kind).unwrap()).backend_over(recorded.clone());
            assert_eq!(
                backend.request_auto_merge(&caller(), "acme/api", &PR, SHA),
                Ok(AutoMerge::Queued),
                "{kind}"
            );
            spent(&recorded);
        }
    }
}

/// A pull request's reviews and changes, as a merge ask reads them from GitHub with the app's
/// own login (T1-41, Q277): each review's kind of account, state and commit, an answer only
/// where the list was read whole, and the changes View changes shows, cut or whole. Each scene
/// runs on the recorded and the native transport.
mod reviews_and_changes_scenes {
    use super::*;
    use purlis_core::forge::pr::{Changes, Review, ReviewState, Reviewer};

    const HEAD: &str = "0123456789abcdef0123456789abcdef01234567";
    const OLDER: &str = "89abcdef0123456789abcdef0123456789abcdef";
    const HOWS: [How; 2] = [How::Recorded, How::Native];

    /// GitHub's backend over the scene `<case>.<name>.json`, the caller to ask as, and the
    /// check that every recorded exchange was asked for.
    fn scene(case: &str, name: &str, how: How) -> (Box<dyn ForgeBackend>, Caller, Box<dyn Fn()>) {
        let text = recording("github", &format!("{case}.{name}"));
        match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let check = recorded.clone();
                (
                    Forge::default_of(Kind::GitHub).backend_over(recorded),
                    caller(),
                    Box::new(move || check.spent()),
                )
            }
            _ => {
                let over = native::over("github", default_host("github"), &text);
                (over.backend, over.caller, over.check)
            }
        }
    }

    fn pr() -> Pr {
        Pr {
            number: 12,
            url: String::new(),
        }
    }

    fn review(login: &str, by: Reviewer, state: ReviewState, at: &str) -> Review {
        Review {
            login: login.to_owned(),
            by,
            state,
            commit: at.to_owned(),
        }
    }

    /// A person is GitHub's `User` alone; a login ending in `[bot]` is an App's, and any other
    /// kind (`Bot`, `Organization`) is a bot's. A pending review is a comment. Kills: an App or
    /// a bot read as a person, and a state read as another.
    #[test]
    fn githubs_reviews_say_who_wrote_each_what_kind_of_account_and_of_which_commit() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("reviews", "kinds", how);
            assert_eq!(
                backend.reviews(&me, "acme/api", &pr()),
                Ok(vec![
                    review("ana", Reviewer::Person, ReviewState::Approved, HEAD),
                    review("ci-app[bot]", Reviewer::App, ReviewState::Approved, HEAD),
                    review("deploy-bot", Reviewer::Bot, ReviewState::Approved, HEAD),
                    review("acme", Reviewer::Bot, ReviewState::Commented, OLDER),
                    review("bea", Reviewer::Person, ReviewState::ChangesRequested, HEAD),
                    review("cy", Reviewer::Person, ReviewState::Dismissed, HEAD),
                    review("dee", Reviewer::Person, ReviewState::Commented, HEAD),
                ])
            );
            check();
        }
    }

    /// A review that names no commit purlis can read may be the one that takes an approval
    /// back, so the list is no answer, never the rest of it. Kills: such a review skipped.
    #[test]
    fn a_review_whose_commit_is_not_one_fails_the_read_rather_than_being_skipped() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("reviews", "bad_commit", how);
            let got = backend.reviews(&me, "acme/api", &pr());
            assert!(got.is_err(), "{got:?}");
            check();
        }
    }

    /// A full page has another read after it. Kills: the first page taken as the whole list.
    #[test]
    fn a_full_page_of_reviews_is_followed_by_the_next() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("reviews", "pages", how);
            let got = backend.reviews(&me, "acme/api", &pr()).expect("two pages");
            assert_eq!(got.len(), 101);
            assert_eq!(
                got.last(),
                Some(&review(
                    "ana",
                    Reviewer::Person,
                    ReviewState::Approved,
                    HEAD
                ))
            );
            check();
        }
    }

    /// Q277: where the last page purlis reads is full, a review after it may take back an
    /// approval read before it, so no approval is made up of a list read in part: the read is
    /// an error. Kills: the pages read so far returned as the answer.
    #[test]
    fn a_review_list_longer_than_purlis_reads_is_no_answer() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("reviews", "too_many", how);
            let got = backend.reviews(&me, "acme/api", &pr());
            assert!(got.is_err(), "{:?}", got.map(|all| all.len()));
            check();
        }
    }

    /// Q277: View changes reads the changes from GitHub's compare of the base and the head,
    /// each file under a `diff --git` line, and a file with no lines to show says so. Kills: a
    /// diff read from anywhere but the forge, and one said whole when it is cut.
    #[test]
    fn a_requests_changes_are_read_whole_from_githubs_compare_of_its_base_and_head() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("changes", "whole", how);
            assert_eq!(
                backend.changes(&me, "acme/api", "main", HEAD),
                Ok(Changes {
                    text: "diff --git a/src/parser.rs b/src/parser.rs\n@@ -1 +1,2 @@\n fn a() {}\n\
                           +fn parse() {}\ndiff --git a/old.png b/logo.png\nNo lines to show: a \
                           binary file, or a rename alone.\n"
                        .to_owned(),
                    whole: true,
                })
            );
            check();
        }
    }

    /// A file with changed lines and no patch is one GitHub would not show: the changes are
    /// not whole, so nobody viewed the head from them. Kills: `whole` set whatever was left out.
    #[test]
    fn changes_github_left_a_file_out_of_are_not_whole() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("changes", "cut", how);
            let got = backend
                .changes(&me, "acme/api", "main", HEAD)
                .expect("the changes it gave");
            assert!(!got.whole, "{got:?}");
            assert!(got.text.contains("+fn parse() {}"), "{}", got.text);
            check();
        }
    }
}

/// Whether a ruleset protects a branch, by the rules that gate a merge only (Q248): a
/// `pull_request`, `required_status_checks`, `required_deployments`, `merge_queue` or `update`
/// rule, or GitHub's classic branch protection where it requires reviews or checks or restricts
/// pushes. A forge that does not say is an error, never none. Each scene runs on the recorded
/// and the native transport.
mod ruleset_protects_scenes {
    use super::*;

    /// `kind`'s backend over the scene `ruleset_protects.<name>.json`, the caller to ask as,
    /// and the check that every recorded exchange was asked for.
    fn scene(kind: &str, name: &str, how: How) -> (Box<dyn ForgeBackend>, Caller, Box<dyn Fn()>) {
        let text = recording(kind, &format!("ruleset_protects.{name}"));
        match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let check = recorded.clone();
                (
                    Forge::default_of(Kind::parse(kind).unwrap()).backend_over(recorded),
                    caller(),
                    Box::new(move || check.spent()),
                )
            }
            _ => {
                let over = native::over(kind, default_host(kind), &text);
                (over.backend, over.caller, over.check)
            }
        }
    }

    const HOWS: [How; 2] = [How::Recorded, How::Native];

    #[test]
    fn a_ruleset_with_only_deletion_and_force_push_rules_does_not_protect_a_merge() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "housekeeping", how);
            assert_eq!(backend.ruleset_protects(&me, "acme/api", "main"), Ok(false));
            check();
        }
    }

    #[test]
    fn githubs_classic_branch_protection_that_requires_reviews_protects_a_merge() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "classic", how);
            assert_eq!(backend.ruleset_protects(&me, "acme/api", "main"), Ok(true));
            check();
        }
    }

    /// A branch name's slash is percent-encoded in `rules/branches/{branch}`, which GitHub reads
    /// as the one branch `release/2.0`. The live run does not ask it (#712).
    #[test]
    fn a_branch_whose_name_has_a_slash_is_asked_about_by_its_whole_name() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "slash", how);
            assert_eq!(
                backend.ruleset_protects(&me, "acme/api", "release/2.0"),
                Ok(true)
            );
            check();
        }
    }

    /// Q252: GitHub answers a login without admin access `404 Not Found` for a protected
    /// branch's protection too, so only its `Branch not protected` is none.
    #[test]
    fn githubs_plain_404_not_found_for_classic_protection_is_unknown_not_none() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "not_found", how);
            let got = backend.ruleset_protects(&me, "acme/api", "main");
            assert!(got.is_err(), "{got:?}");
            check();
        }
    }

    /// Q252: no rules and a refused classic protection read is unknown, never none. A pin
    /// (Q208): it was never seen red, as a 403 was already an error. The mutation it catches
    /// is reading any refusal of `branches/{b}/protection` as none, such as a `not_protected`
    /// that matches every 4xx status.
    #[test]
    fn no_rules_and_a_refused_classic_protection_read_is_unknown_not_none() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "forbidden", how);
            let got = backend.ruleset_protects(&me, "acme/api", "main");
            assert!(got.is_err(), "{got:?}");
            check();
        }
    }

    /// Q252: GitLab's own `protected` on the branch counts its wildcard rules, so `release/2.0`
    /// under a `release/*` rule is protected, which an exact-name lookup of
    /// `protected_branches` missed.
    #[test]
    fn a_gitlab_branch_a_wildcard_rule_protects_protects_a_merge() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "wildcard", how);
            assert_eq!(
                backend.ruleset_protects(&me, "acme/api", "release/2.0"),
                Ok(true)
            );
            check();
        }
    }

    /// Q252: a branch GitLab answers with `protected: false` is protected by no rule.
    #[test]
    fn a_gitlab_branch_gitlab_calls_unprotected_does_not_protect_a_merge() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "unprotected", how);
            assert_eq!(backend.ruleset_protects(&me, "acme/api", "main"), Ok(false));
            check();
        }
    }

    #[test]
    fn gitlab_answering_404_for_the_branch_is_no_protected_branch() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "none", how);
            assert_eq!(backend.ruleset_protects(&me, "acme/api", "main"), Ok(false));
            check();
        }
    }

    /// The branch's name is in the failure's words; a `404` in them is not GitLab saying none.
    #[test]
    fn a_failed_read_of_a_branch_named_fix_404_is_not_read_as_no_protection() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "fix_404", how);
            let got = backend.ruleset_protects(&me, "acme/api", "fix-404");
            assert!(got.is_err(), "{got:?}");
            check();
        }
    }
}

/// #9296: **whether the forge's own rules keep a branch from a chat**, made yet or not, as a
/// chat's forge route asks it before a push. A read that fails or cannot be read whole is an
/// error, never "not protected". Each scene runs on the recorded and the native transport.
mod forge_protects_branch_scenes {
    use super::*;

    /// `kind`'s backend over the scene `forge_protects_branch.<name>.json`, the caller to ask
    /// as, and the check that every recorded exchange was asked for.
    fn scene(kind: &str, name: &str, how: How) -> (Box<dyn ForgeBackend>, Caller, Box<dyn Fn()>) {
        let text = recording(kind, &format!("forge_protects_branch.{name}"));
        match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let check = recorded.clone();
                (
                    Forge::default_of(Kind::parse(kind).unwrap()).backend_over(recorded),
                    caller(),
                    Box::new(move || check.spent()),
                )
            }
            _ => {
                let over = native::over(kind, default_host(kind), &text);
                (over.backend, over.caller, over.check)
            }
        }
    }

    const HOWS: [How; 2] = [How::Recorded, How::Native];

    /// A ruleset that restricts creations covers a name not made yet: GitHub applies its
    /// pattern, so purlis matches none itself.
    #[test]
    fn a_github_ruleset_that_restricts_creating_the_name_protects_it() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "creation", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "hotfix/1"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    /// Classic protection protects the branch whatever it sets; rules that only shape a write
    /// (deletion, force pushes) do not, on their own.
    #[test]
    fn githubs_classic_protection_of_the_branch_protects_it() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "classic", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "main"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    /// A name not made yet has no classic protection: GitHub answers `404 Branch not found`.
    #[test]
    fn a_github_name_no_rule_covers_and_not_made_yet_is_not_protected() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "new", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task"),
                Ok(BranchRules::Open)
            );
            check();
        }
    }

    /// GitHub answers a sign-in without admin access a plain `404 Not Found` for classic
    /// protection, protected or not: the branch's own `protected` answers in its place.
    #[test]
    fn without_admin_access_githubs_own_protected_on_the_branch_answers() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "not_admin", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "main"),
                Ok(BranchRules::Protected)
            );
            check();
            let (backend, me, check) = scene("github", "unprotected", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task"),
                Ok(BranchRules::Open)
            );
            check();
        }
    }

    /// A ruleset that requires a workflow, or code scanning results, before a merge keeps the
    /// branch from a chat: an admin's bypass skips either as it skips a review.
    #[test]
    fn a_github_ruleset_that_requires_workflows_or_code_scanning_protects_the_branch() {
        purlis_core::unsteered!();
        for how in HOWS {
            for name in ["workflows", "code_scanning"] {
                let (backend, me, check) = scene("github", name, how);
                assert_eq!(
                    backend.forge_protects_branch(&me, "acme/api", "main"),
                    Ok(BranchRules::Protected),
                    "{name}"
                );
                check();
            }
        }
    }

    /// A rule of a type purlis does not know (one GitHub adds later) protects the branch: only
    /// the types purlis knows to shape a write alone are left to the chat (#9851).
    #[test]
    fn a_github_rule_of_a_type_purlis_does_not_know_protects_the_branch() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "unknown_type", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "main"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    #[test]
    fn a_failed_read_of_githubs_rules_is_an_error() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("github", "failed", how);
            let got = backend.forge_protects_branch(&me, "acme/api", "task");
            assert!(got.is_err(), "{got:?}");
            check();
        }
    }

    #[test]
    fn a_gitlab_wildcard_rule_protects_a_name_it_covers_not_made_yet() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "wildcard", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "hotfix/1"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    #[test]
    fn a_gitlab_name_no_rule_covers_is_not_protected() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "none", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Open)
            );
            check();
        }
    }

    #[test]
    fn a_failed_read_of_gitlabs_protected_branches_is_an_error() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "failed", how);
            let got = backend.forge_protects_branch(&me, "acme/api", "task/x");
            assert!(got.is_err(), "{got:?}");
            check();
        }
    }

    /// GitLab answers `403` on its protected branch rules to a sign-in below Maintainer, which
    /// is no failure: the branch's own `protected`, which a Developer reads, answers for one
    /// that exists.
    #[test]
    fn below_maintainer_gitlabs_own_protected_on_the_branch_answers() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "forbidden", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "hotfix/1"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    /// **Where GitLab's rules end is its `x-next-page` to say** (#10046): a host may serve
    /// fewer rules a page than the 100 asked, and a wildcard on a later page still covers the
    /// branch. A reader that took the short first page as the whole list read it as open.
    #[test]
    fn a_gitlab_wildcard_on_a_later_page_of_rules_protects_the_branch() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "paged", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    /// **A project in a group may answer to the group's rules** (#10046), which its own list may
    /// leave out. Where GitLab does not show the group's list (a `404`: an edition or a tier
    /// without group rules, #10084), a name not made yet, which no rule of the project's covers,
    /// has unreadable rules, and the route refuses the push. Never open.
    #[test]
    fn in_a_group_a_gitlab_name_not_made_yet_no_project_rule_covers_has_unreadable_rules() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "group_new", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Unreadable)
            );
            check();
        }
    }

    /// In a group, a branch that no rule of the project's covers but a rule of the group's does
    /// (`task/*`) is protected, read from the group's own list (#10084): the branch's own read
    /// is never asked.
    #[test]
    fn in_a_group_a_gitlab_branch_a_group_rule_protects_reads_protected() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "group_made", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    /// In a group whose rules GitLab refuses the sign-in (`403`, below Maintainer), a branch
    /// already made that no rule of the project's covers is read by its own `protected`, which
    /// GitLab works out from every rule, the group's included (#10046, #10084).
    #[test]
    fn in_a_group_whose_rules_are_refused_a_gitlab_branch_reads_its_own_protected() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "group_unread_made", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    /// **A chat in a GitLab group project makes a new branch** (#10084): the rules of the
    /// project and of its group are each read whole, and where none covers the name (the
    /// group's `release/*` does not cover `task/x`) it is open, as in a project of the sign-in's
    /// own. The branch's own read answers `404` before it reads open (#10188): no branch has
    /// the name yet.
    #[test]
    fn in_a_group_a_gitlab_name_no_project_or_group_rule_covers_is_open() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "group_open", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Open)
            );
            check();
        }
    }

    /// **The branch's own flag is the last word before open** (#10188): the lists of the
    /// project and of its group are read whole and none covers `task/x`, but the branch is
    /// already made and GitLab says it is protected, by a rule the sign-in was not shown. It is
    /// protected, never open.
    #[test]
    fn in_a_group_whose_lists_cover_nothing_a_gitlab_branch_that_says_protected_is_protected() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "group_flagged", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Protected)
            );
            check();
        }
    }

    /// For a name not made yet, a sign-in below Maintainer cannot learn the rules: the answer
    /// says so, and the route refuses the push (#9851).
    #[test]
    fn below_maintainer_a_gitlab_name_not_made_yet_has_unreadable_rules() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("gitlab", "forbidden_new", how);
            assert_eq!(
                backend.forge_protects_branch(&me, "acme/api", "task/x"),
                Ok(BranchRules::Unreadable)
            );
            check();
        }
    }
}

/// **A recorded `304` reads `Unchanged`** (R-211, R-535): each forge's answer to a conditional
/// re-read of its recorded page, as it came, with no body. The native transport answers a
/// `304` from its ETag store with this status, so the backend reads the status, never the body.
#[test]
fn a_recorded_304_of_the_closed_list_reads_unchanged() {
    purlis_core::unsteered!();
    for (kind, repo) in [
        (Kind::GitHub, "purlis/purlis"),
        (Kind::GitLab, GITLAB_PAGE.0),
    ] {
        let recorded = Arc::new(
            Recorded::parse(&recording(kind.word(), "recently_closed.unchanged")).unwrap(),
        );
        let backend = Forge::default_of(kind).backend_over(recorded.clone());
        assert_eq!(
            backend.recently_closed(&caller(), repo, Asking::IfChanged),
            Ok(Polled::Unchanged),
            "{kind:?}"
        );
        spent(&recorded);
    }
}

/// **The closed-list fixtures are recorded pages** (R-601): each forge's `recently_closed.json`
/// is in the folder's existing shape, `{source, exchanges: [{call, reply: {code, out, err,
/// status, headers}}]}` and no other field, with the page's ETag among its headers, a page
/// that is not empty and holds a merged request and a closed, unmerged one, and no credential.
#[test]
fn the_closed_list_fixtures_are_recorded_pages() {
    purlis_core::unsteered!();
    let keys = |v: &Value| -> Vec<String> {
        let mut keys: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    for kind in ["github", "gitlab"] {
        let file: Value = serde_json::from_str(&recording(kind, "recently_closed")).unwrap();
        assert_eq!(
            keys(&file),
            ["exchanges", "source"],
            "{kind}: the file's fields"
        );
        Recorded::parse(&file.to_string()).unwrap();
        let exchanges = file["exchanges"].as_array().unwrap();
        assert_eq!(exchanges.len(), 1, "{kind}: one page");
        let exchange = &exchanges[0];
        assert_eq!(
            keys(exchange),
            ["call", "reply"],
            "{kind}: an exchange's fields"
        );
        assert_eq!(
            keys(&exchange["call"]),
            ["endpoint", "fields"],
            "{kind}: the call's"
        );
        assert_eq!(exchange["call"]["fields"], json!([]), "{kind}: a GET");
        let reply = &exchange["reply"];
        assert_eq!(
            keys(reply),
            ["code", "err", "headers", "out", "status"],
            "{kind}: the reply's fields"
        );
        assert_eq!((&reply["code"], &reply["status"]), (&json!(0), &json!(200)));
        let headers: Vec<(String, String)> =
            serde_json::from_value(reply["headers"].clone()).unwrap();
        assert!(
            headers
                .iter()
                .any(|(name, value)| name == "etag" && !value.is_empty()),
            "{kind}: the page's ETag is kept"
        );
        for (name, _) in &headers {
            let name = name.to_ascii_lowercase();
            assert!(
                !name.contains("authorization")
                    && !name.contains("token")
                    && !name.contains("cookie"),
                "{kind}: a credential header: {name}"
            );
        }
        let out = reply["out"].as_str().unwrap();
        assert!(!out.is_empty(), "{kind}: the page has bytes");
        let page: Vec<Value> = serde_json::from_str(out).unwrap();
        let merged = |r: &&Value| match kind {
            "github" => !r["merged_at"].is_null(),
            _ => r["state"] == "merged",
        };
        let closed_unmerged = |r: &&Value| match kind {
            "github" => r["state"] == "closed" && r["merged_at"].is_null(),
            _ => r["state"] == "closed",
        };
        assert!(page.iter().any(|r| merged(&r)), "{kind}: a merged request");
        assert!(
            page.iter().any(|r| closed_unmerged(&r)),
            "{kind}: a closed, unmerged request"
        );
        // A token's own shapes, anywhere in the file, the page's text included.
        let text = file.to_string();
        for shape in [
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "glpat-",
        ] {
            assert!(
                !text.contains(shape),
                "{kind}: something shaped as a token: {shape}"
            );
        }
    }
}

/// GitHub's answers to a merge request purlis reads as typed outcomes rather than errors: the
/// refusal of auto-merge on a base no rule protects, and a queue entry still waiting for its
/// checks. Each scene runs on the recorded and the native transport.
mod merge_answer_scenes {
    use super::*;

    const HEAD: &str = "6dcb09b5b57875f334f61aebed695e2e4193db5e";
    const HOWS: [How; 2] = [How::Recorded, How::Native];

    /// GitHub's backend over the scene `<case>.<name>.json`, the caller to ask as, and the
    /// check that every recorded exchange was asked for.
    fn scene(case: &str, name: &str, how: How) -> (Box<dyn ForgeBackend>, Caller, Box<dyn Fn()>) {
        let text = recording("github", &format!("{case}.{name}"));
        match how {
            How::Recorded => {
                let recorded = Arc::new(Recorded::parse(&text).unwrap());
                let check = recorded.clone();
                (
                    Forge::default_of(Kind::GitHub).backend_over(recorded),
                    caller(),
                    Box::new(move || check.spent()),
                )
            }
            _ => {
                let over = native::over("github", default_host("github"), &text);
                (over.backend, over.caller, over.check)
            }
        }
    }

    fn pr() -> Pr {
        Pr {
            number: 12,
            url: String::new(),
        }
    }

    /// A base no branch protection rule or ruleset protects has nothing for auto-merge to wait
    /// for, and GitHub refuses it so (github.com, forge-live run 48237526748): not queued, in
    /// GitHub's words, and no error. Kills: the refusal read as an unrecognised failure.
    #[test]
    fn auto_merge_on_a_base_no_rule_protects_is_not_queued_in_githubs_words() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("request_auto_merge", "unprotected", how);
            let got = backend.request_auto_merge(&me, "acme/api", &pr(), HEAD);
            let Ok(AutoMerge::NotQueued(why)) = &got else {
                panic!("not queued: {got:?}");
            };
            assert!(
                why.contains("Protected branch rules not configured for this branch"),
                "{why}"
            );
            check();
        }
    }

    /// GitHub enqueues only at `expectedHeadOid`, and an entry still waiting for its checks
    /// names no head commit yet: the request is in the queue. Kills: an entry refused for the
    /// commit it does not name, which on github.com left the request queued and merged while
    /// the case read every try as a failure (forge-live run 48237526748).
    #[test]
    fn an_entry_waiting_for_its_checks_is_in_the_queue() {
        purlis_core::unsteered!();
        for how in HOWS {
            let (backend, me, check) = scene("enqueue_at", "awaiting_checks", how);
            let how_to = MergeAs {
                squash: false,
                title: None,
                message: None,
            };
            assert_eq!(
                backend.enqueue_at(&me, "acme/api", &pr(), HEAD, &how_to),
                Ok(purlis_core::forge::pr::Enqueued { position: Some(1) })
            );
            check();
        }
    }
}
