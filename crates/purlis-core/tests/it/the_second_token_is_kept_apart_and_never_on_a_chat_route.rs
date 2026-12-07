// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The second token, for a held CI-file push, is kept apart and never on a chat's route**
//! (ADR 0128 D1.1, D8.3).
//!
//! GitHub refuses a push that changes a workflow file unless the token has `workflow`. The
//! everyday sign-in never asks for it. On the person's press the first time a held CI push needs
//! it, a second sign-in asks for it and keeps the result as its own keyring item. This holds, for
//! a canary of each token:
//!
//! - the everyday token is unchanged and still lacks `workflow`, and the second is read only by
//!   the call for a held CI push;
//! - what a chat's route is handed (the credential source the proxy asks, and every file of the
//!   config home) never holds the second;
//! - if GitHub **folds** `workflow` into the everyday token, nothing is kept and the push is not
//!   offered, rather than the everyday token silently gaining it;
//! - a grant for another login, or without `workflow`, keeps nothing;
//! - GitLab has no second token: its one scope covers CI files, and the app alone uses it;
//! - signing out deletes both.

use std::path::Path;
use std::sync::Arc;

use purlis_core::forge::Kind;
use purlis_core::forge::accounts::workflow::{
    self, AfterRefused, Availability, CiPushCredential, Outcome, ReadBack, Renewing,
};
use purlis_core::forge::accounts::{self, ForgeAccount, Method};
use purlis_core::forge::credential::SignedIn;
use purlis_core::forge::credential::renewal::Renewal;
use purlis_core::forge::oauth::{Answer, Endpoint, Endpoints};
use purlis_core::forge::refresh::Refresher;
use purlis_core::forge::registration;
use purlis_core::forge::route::HostScope;
use secrecy::{ExposeSecret, SecretString};

use crate::support::one_login::{Tokens, grant, grant_that_does_not_expire};

const EVERYDAY: &str = "canaryEVERYDAYtoken7a1";
const SECOND: &str = "canarySECONDtoken9c4";

/// Now, in seconds since the epoch.
fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_secs()
}

fn scope() -> HostScope {
    HostScope::for_a_test()
}

/// An endpoint that must never be asked: a token that does not expire is never renewed.
struct Never;

impl Endpoint for Never {
    fn post(&self, url: &str, _form: &[(&str, &str)]) -> Result<Answer, String> {
        panic!("the forge was asked at {url}")
    }
}

struct Scene {
    home: tempfile::TempDir,
    tokens: Tokens,
    account: ForgeAccount,
}

fn scene() -> Scene {
    let home = tempfile::tempdir().unwrap();
    let tokens = Tokens::default();
    tokens.know(EVERYDAY, "octocat", "repo, read:org");
    let keyring = accounts::keyring_at(home.path());
    let reach = tokens.reach();
    let account = accounts::sign_in_with_grant(
        &scope(),
        home.path(),
        keyring.as_ref(),
        &reach,
        Kind::GitHub,
        "github.com",
        grant_that_does_not_expire(EVERYDAY, "repo,read:org"),
        Method::Device,
        "Ov23litEn94I5HXrpdsX",
    )
    .unwrap();
    Scene {
        home,
        tokens,
        account,
    }
}

impl Scene {
    fn keyring(&self) -> Box<dyn purlis_core::secrets::keyring::Store> {
        accounts::keyring_at(self.home.path())
    }

    fn second_sign_in(&self, access: &str, scope_said: &str) -> Result<Outcome, String> {
        self.second_sign_in_for("ONLY", access, scope_said)
    }

    fn second_sign_in_for(
        &self,
        code: &str,
        access: &str,
        scope_said: &str,
    ) -> Result<Outcome, String> {
        let keyring = self.keyring();
        let reach = self.tokens.reach();
        workflow::keep(
            &scope(),
            self.home.path(),
            keyring.as_ref(),
            &reach,
            &self.account,
            code,
            grant_that_does_not_expire(access, scope_said),
        )
    }

    fn listed(&self) -> ForgeAccount {
        accounts::listed(self.home.path()).unwrap().remove(0)
    }
}

/// The credential a held CI push is made with now, from a forge that must not be asked.
fn push_credential(
    home: &Path,
    keyring: &dyn purlis_core::secrets::keyring::Store,
    account: &ForgeAccount,
) -> Result<CiPushCredential, String> {
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    workflow::for_ci_push(
        &scope(),
        home,
        keyring,
        account,
        &Renewing::through(Arc::new(Never), Endpoints::of(github), now()),
    )
}

/// Renewing at a forge that must not be asked, at `at`.
fn never_renewing(at: u64) -> Renewing {
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    Renewing::through(Arc::new(Never), Endpoints::of(github), at)
}

fn token_of(credential: CiPushCredential) -> String {
    match credential {
        CiPushCredential::Token(token) => token.expose_secret().to_string(),
        other => panic!("wanted a token, got {other:?}"),
    }
}

#[test]
fn the_everyday_sign_in_never_asks_for_workflow_and_the_second_asks_for_what_is_held_and_it() {
    purlis_core::unsteered!();
    let scene = scene();
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    assert!(!github.scopes().contains(&workflow::SCOPE));
    assert!(
        !scene
            .account
            .scopes
            .clone()
            .unwrap_or_default()
            .iter()
            .any(|s| s == "workflow")
    );
    assert_eq!(
        workflow::scopes_to_ask(&scene.account),
        ["repo", "read:org", "workflow"]
    );
    assert_eq!(
        workflow::availability(scene.keyring().as_ref(), &scene.account),
        Availability::NeedsPress,
        "until the person's press, a CI push cannot be performed"
    );
}

#[test]
fn a_press_keeps_the_second_token_as_its_own_item_beside_the_unchanged_everyday_one() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    assert_eq!(
        scene.second_sign_in(SECOND, "repo,read:org,workflow"),
        Ok(Outcome::Kept)
    );
    let keyring = scene.keyring();
    // The everyday token is what it was, and the account still records no workflow scope.
    assert_eq!(
        accounts::token(keyring.as_ref(), &scene.account)
            .unwrap()
            .unwrap()
            .expose_secret(),
        EVERYDAY
    );
    assert!(
        !scene
            .listed()
            .scopes
            .unwrap_or_default()
            .iter()
            .any(|s| s == "workflow")
    );
    // The second is another item of the same service.
    let service = accounts::service(&scene.account);
    let item = keyring
        .get(&service, "workflow")
        .unwrap()
        .unwrap()
        .into_inner();
    // Kept as the pair the everyday item is (#8543): its access token, and a renewal's needs.
    assert!(item.contains(SECOND), "the second token is the item's");
    let everyday_item = keyring
        .get(&service, "token")
        .unwrap()
        .unwrap()
        .into_inner();
    assert!(!everyday_item.contains(SECOND));
    assert_eq!(
        workflow::availability(keyring.as_ref(), &scene.account),
        Availability::Ready
    );
    // A held CI push is performed with the second, and never with the everyday one.
    let credential = push_credential(scene.home.path(), keyring.as_ref(), &scene.account).unwrap();
    assert_eq!(token_of(credential), SECOND);
}

#[test]
fn the_second_token_is_in_no_route_a_chat_has_and_in_no_file() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap();
    // What the proxy asks for a chat's repos: the credential source. It answers the everyday token.
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    let refresher = Refresher::through(
        &scope(),
        scene.home.path(),
        Arc::new(Never),
        Endpoints::of(github),
    );
    let source = SignedIn::through(refresher, scene.home.path());
    let credential = source.credential_at("github.com", now()).unwrap();
    assert_eq!(credential.expose(), EVERYDAY);
    assert_ne!(credential.expose(), SECOND);
    let shown = format!("{credential:?}");
    assert!(
        !shown.contains(SECOND) && !shown.contains(EVERYDAY),
        "{shown}"
    );
    // And the account store, as the window lists it, holds neither.
    let listed = format!("{:?}", scene.listed());
    assert!(!listed.contains(SECOND), "{listed}");
    let mut stack = vec![scene.home.path().to_path_buf()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.file_name().is_some_and(|n| n != "keyring-stub.json") {
                let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
                assert!(
                    !text.contains(SECOND),
                    "{} holds the second token",
                    path.display()
                );
            }
        }
    }
}

#[test]
fn when_github_folds_workflow_into_the_everyday_token_nothing_is_kept_and_a_push_is_not_offered() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    // The forge now says the everyday token holds workflow too.
    scene
        .tokens
        .know(EVERYDAY, "octocat", "repo, read:org, workflow");
    let outcome = scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap();
    assert!(
        matches!(outcome, Outcome::Folded(ref a) if a.scopes.as_ref().is_some_and(|s| s.iter().any(|w| w == "workflow")))
    );
    let keyring = scene.keyring();
    assert!(
        keyring
            .get(&accounts::service(&scene.account), "workflow")
            .unwrap()
            .is_none(),
        "the second token was not kept"
    );
    let listed = scene.listed();
    assert_eq!(
        workflow::availability(keyring.as_ref(), &listed),
        Availability::NotOffered
    );
    assert!(matches!(
        push_credential(scene.home.path(), keyring.as_ref(), &listed).unwrap(),
        CiPushCredential::NotOffered
    ));
}

#[test]
fn an_everyday_read_back_that_says_nothing_of_scopes_is_a_refusal_and_keeps_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    // The forge no longer says what the everyday token may do (no `X-OAuth-Scopes`): purlis cannot
    // tell whether the scope was folded in, so it must not call that "not folded".
    scene.tokens.know_without_scopes(EVERYDAY, "octocat");
    let why = scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap_err();
    assert!(why.contains("did not say"), "{why}");
    assert!(why.contains("Nothing was kept"), "{why}");
    assert!(!why.contains("canary"), "{why}");
    let keyring = scene.keyring();
    assert!(
        keyring
            .get(&accounts::service(&scene.account), "workflow")
            .unwrap()
            .is_none(),
        "the second token was dropped"
    );
    assert_eq!(
        workflow::availability(keyring.as_ref(), &scene.listed()),
        Availability::NeedsPress,
        "a push that changes a CI file is still held for a press"
    );
    // GitHub may have folded `workflow` in all the same: the everyday token is served to no chat
    // until a read-back says what it holds.
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown
    );
    let source = source_of(&scene);
    assert!(
        source
            .credential_of("github.com", &scene.account.id, now())
            .unwrap_err()
            .is_sign_in_again()
    );
}

#[test]
fn an_everyday_read_back_that_fails_leaves_the_account_served_to_no_chat() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    // The read-back of the everyday token fails (the forge answers nothing for it).
    scene.tokens.forget(EVERYDAY);
    assert!(
        scene
            .second_sign_in(SECOND, "repo,read:org,workflow")
            .is_err()
    );
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown
    );
    let source = source_of(&scene);
    assert!(
        source
            .credential_of("github.com", &scene.account.id, now())
            .unwrap_err()
            .is_sign_in_again()
    );
}

fn source_of(scene: &Scene) -> SignedIn {
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    SignedIn::through(
        Refresher::through(
            &scope(),
            scene.home.path(),
            Arc::new(Never),
            Endpoints::of(github),
        ),
        scene.home.path(),
    )
}

/// The account is served to a chat's route now: `Ok` with the everyday token, or the refusal.
fn served(scene: &Scene) -> bool {
    source_of(scene)
        .credential_of("github.com", &scene.account.id, now())
        .is_ok()
}

#[test]
fn starting_the_second_sign_in_marks_the_account_unknown_so_a_flow_that_never_ends_in_keep_serves_nothing()
 {
    purlis_core::unsteered!();
    let scene = scene();
    assert!(served(&scene));
    // The press starts the flow; the person cancels, it expires, a poll fails or the app quits:
    // `keep` is never reached.
    workflow::begin(&scope(), scene.home.path(), &scene.account).unwrap();
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown
    );
    assert!(!served(&scene));
}

#[cfg(unix)]
#[test]
fn a_flow_does_not_start_when_the_account_cannot_be_marked_and_nothing_is_served_wrongly() {
    purlis_core::unsteered!();
    use std::os::unix::fs::PermissionsExt;
    let scene = scene();
    // The accounts file cannot be read, so the record of "not known" cannot be made (the write
    // re-modes its folder, so an unreadable file is the failure a test can arrange).
    let dir = accounts::path(scene.home.path());
    let was = std::fs::metadata(&dir).unwrap().permissions();
    std::fs::set_permissions(&dir, std::fs::Permissions::from_mode(0o000)).unwrap();
    let writable = std::fs::File::open(&dir).is_ok();
    let begun = workflow::begin(&scope(), scene.home.path(), &scene.account);
    let kept = scene.second_sign_in(SECOND, "repo,read:org,workflow");
    std::fs::set_permissions(&dir, was).unwrap();
    if writable {
        // Running as a user who ignores modes: nothing to prove here.
        return;
    }
    assert!(begun.is_err(), "the flow would have started");
    assert!(kept.is_err());
    // Nothing was kept either.
    assert!(
        scene
            .keyring()
            .get(&accounts::service(&scene.account), "workflow")
            .unwrap()
            .is_none()
    );
}

#[test]
fn the_second_tokens_own_check_failing_leaves_the_account_unknown() {
    purlis_core::unsteered!();
    let scene = scene();
    // The forge does not know the second token.
    assert!(
        scene
            .second_sign_in("canaryUNKNOWNsecond", "repo,read:org,workflow")
            .is_err()
    );
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown
    );
    assert!(!served(&scene));
}

#[test]
fn the_everyday_tokens_keyring_read_failing_leaves_the_account_unknown() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    scene
        .keyring()
        .delete(&accounts::service(&scene.account), "token")
        .unwrap();
    assert!(
        scene
            .second_sign_in(SECOND, "repo,read:org,workflow")
            .is_err()
    );
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown
    );
}

#[test]
fn a_clean_read_back_after_an_unknown_outcome_records_the_scopes_and_serves_again() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    // First try: the everyday token cannot be read back.
    scene.tokens.forget(EVERYDAY);
    assert!(
        scene
            .second_sign_in(SECOND, "repo,read:org,workflow")
            .is_err()
    );
    assert!(!served(&scene));
    // Retry: the read-back works and says no `workflow`.
    scene.tokens.know(EVERYDAY, "octocat", "repo, read:org");
    assert!(matches!(
        scene
            .second_sign_in(SECOND, "repo,read:org,workflow")
            .unwrap(),
        Outcome::Kept
    ));
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::No
    );
    assert!(served(&scene));
}

#[test]
fn after_a_fold_the_everyday_token_is_served_to_no_chat_until_a_sign_in_without_workflow() {
    purlis_core::unsteered!();
    let scene = scene();
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    let source = || {
        SignedIn::through(
            Refresher::through(
                &scope(),
                scene.home.path(),
                Arc::new(Never),
                Endpoints::of(github),
            ),
            scene.home.path(),
        )
    };
    // Before: the everyday token is served.
    assert_eq!(
        source()
            .credential_at("github.com", now())
            .unwrap()
            .expose(),
        EVERYDAY
    );
    // GitHub folds `workflow` into it.
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    scene
        .tokens
        .know(EVERYDAY, "octocat", "repo, read:org, workflow");
    let outcome = scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap();
    assert!(matches!(outcome, Outcome::Folded(_)));
    // The account is marked by what it holds, and no route of a chat is given its token.
    let listed = scene.listed();
    assert!(accounts::everyday_holds_workflow(&listed));
    let why = source().credential_at("github.com", now()).unwrap_err();
    assert!(why.is_sign_in_again(), "{why:?}");
    let said = why.to_string();
    assert!(
        said.contains("Revoke") && said.contains("sign in again"),
        "{said}"
    );
    assert!(!said.contains(EVERYDAY) && !said.contains(SECOND), "{said}");
    let by_id = source()
        .credential_of("github.com", &listed.id, now())
        .unwrap_err();
    assert!(by_id.is_sign_in_again(), "{by_id:?}");
    // The person revokes purlis on GitHub and signs in again, without allowing CI files: served.
    const NARROW: &str = "canaryNARROWtoken5d2";
    scene.tokens.know(NARROW, "octocat", "repo, read:org");
    let keyring = scene.keyring();
    let reach = scene.tokens.reach();
    accounts::sign_in_with_grant(
        &scope(),
        scene.home.path(),
        keyring.as_ref(),
        &reach,
        Kind::GitHub,
        "github.com",
        grant_that_does_not_expire(NARROW, "repo,read:org"),
        Method::Device,
        "Ov23litEn94I5HXrpdsX",
    )
    .unwrap();
    assert!(!accounts::everyday_holds_workflow(&scene.listed()));
    assert_eq!(
        source()
            .credential_at("github.com", now())
            .unwrap()
            .expose(),
        NARROW
    );
}

#[test]
fn a_sign_in_records_workflow_when_either_the_header_or_the_grant_names_it() {
    purlis_core::unsteered!();
    let scene = scene();
    let sign_in_again = |access: &'static str, header: &'static str, grant_scopes: &str| {
        scene.tokens.know(access, "octocat", header);
        let keyring = scene.keyring();
        let reach = scene.tokens.reach();
        accounts::sign_in_with_grant(
            &scope(),
            scene.home.path(),
            keyring.as_ref(),
            &reach,
            Kind::GitHub,
            "github.com",
            grant_that_does_not_expire(access, grant_scopes),
            Method::Device,
            "Ov23litEn94I5HXrpdsX",
        )
        .unwrap();
        scene.listed()
    };
    // The token's own header says `workflow`; the grant says less.
    let listed = sign_in_again(
        "canaryHEADERnames1",
        "repo, read:org, workflow",
        "repo,read:org",
    );
    assert!(accounts::everyday_holds_workflow(&listed));
    assert_eq!(
        accounts::workflow_doubt(&listed),
        accounts::WorkflowDoubt::Holds
    );
    // The grant says `workflow`; the header does not.
    let listed = sign_in_again(
        "canaryGRANTnames2",
        "repo, read:org",
        "repo,read:org,workflow",
    );
    assert!(accounts::everyday_holds_workflow(&listed));
    // Neither does.
    let listed = sign_in_again("canaryNEITHERnames3", "repo, read:org", "repo,read:org");
    assert!(!accounts::everyday_holds_workflow(&listed));
    assert_eq!(
        accounts::workflow_doubt(&listed),
        accounts::WorkflowDoubt::No
    );
}

#[test]
fn a_grant_for_another_login_or_without_workflow_keeps_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know("canaryOTHERlogin", "mallory", "repo, read:org, workflow");
    let why = scene
        .second_sign_in("canaryOTHERlogin", "repo,read:org,workflow")
        .unwrap_err();
    assert!(why.contains("not as octocat"), "{why}");
    scene
        .tokens
        .know("canaryNOworkflow", "octocat", "repo, read:org");
    let why = scene
        .second_sign_in("canaryNOworkflow", "repo,read:org")
        .unwrap_err();
    assert!(why.contains("did not allow workflow"), "{why}");
    assert!(!why.contains("canary"), "{why}");
    assert!(
        scene
            .keyring()
            .get(&accounts::service(&scene.account), "workflow")
            .unwrap()
            .is_none()
    );
    // A token the forge does not know is refused, and says nothing of it.
    assert!(
        scene
            .second_sign_in("canaryUNKNOWN", "repo,workflow")
            .is_err()
    );
}

#[test]
fn a_gitlab_account_has_no_second_token_and_its_one_serves_the_app_for_a_held_push() {
    purlis_core::unsteered!();
    let home = tempfile::tempdir().unwrap();
    let tokens = Tokens::default();
    tokens.know("canaryGITLABapi", "octocat", "api");
    let keyring = accounts::keyring_at(home.path());
    let reach = tokens.reach();
    let account = accounts::sign_in_with_grant(
        &scope(),
        home.path(),
        keyring.as_ref(),
        &reach,
        Kind::GitLab,
        "gitlab.com",
        grant("canaryGITLABapi", "canaryGITLABrefresh", "api"),
        Method::Pkce,
        "Ov23litEn94I5HXrpdsX",
    )
    .unwrap();
    assert_eq!(
        workflow::availability(keyring.as_ref(), &account),
        Availability::Ready
    );
    let why = workflow::keep(
        &scope(),
        home.path(),
        keyring.as_ref(),
        &reach,
        &account,
        "ONLY",
        grant("canaryOTHER", "r", "api"),
    )
    .unwrap_err();
    assert!(why.contains("no separate permission"), "{why}");
    assert_eq!(
        token_of(push_credential(home.path(), keyring.as_ref(), &account).unwrap()),
        "canaryGITLABapi"
    );
}

#[test]
fn signing_out_deletes_the_second_token_with_the_first() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap();
    let keyring = scene.keyring();
    accounts::sign_out(
        &scope(),
        scene.home.path(),
        keyring.as_ref(),
        &scene.account.id,
    )
    .unwrap();
    let service = accounts::service(&scene.account);
    assert!(keyring.get(&service, "token").unwrap().is_none());
    assert!(keyring.get(&service, "workflow").unwrap().is_none());
}

#[test]
fn the_second_token_is_read_by_one_call_alone() {
    purlis_core::unsteered!();
    // A source scan: only `for_ci_push` reads the item, and nothing calls it but the window.
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut readers = Vec::new();
    let mut stack = vec![src];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(dir).unwrap().flatten() {
            let path = entry.path();
            if path.is_dir() {
                stack.push(path);
            } else if path.extension().is_some_and(|e| e == "rs")
                && std::fs::read_to_string(&path)
                    .unwrap()
                    .lines()
                    .filter(|l| !l.trim_start().starts_with("//"))
                    .any(|l| {
                        l.contains("for_ci_push")
                            && !path.ends_with("workflow.rs")
                            && !path.ends_with("provision.rs")
                    })
            {
                readers.push(path);
            }
        }
    }
    assert!(readers.is_empty(), "{readers:?}");
}

/// A fresh sign-in as the same login, whose token says `repo, read:org`: what a person does
/// while a CI-permission code is still open on GitHub's page.
fn sign_in_again(scene: &Scene) -> ForgeAccount {
    scene
        .tokens
        .know("canaryAGAINtoken5", "octocat", "repo, read:org");
    let keyring = scene.keyring();
    let reach = scene.tokens.reach();
    accounts::sign_in_with_grant(
        &scope(),
        scene.home.path(),
        keyring.as_ref(),
        &reach,
        Kind::GitHub,
        "github.com",
        grant_that_does_not_expire("canaryAGAINtoken5", "repo,read:org"),
        Method::Device,
        "Ov23litEn94I5HXrpdsX",
    )
    .unwrap();
    scene.listed()
}

#[test]
fn a_sign_in_while_a_ci_code_is_still_approvable_records_the_scopes_as_not_known() {
    purlis_core::unsteered!();
    let scene = scene();
    // The person started the flow, then cancelled: GitHub's code still works for a quarter hour.
    workflow::begin(&scope(), scene.home.path(), &scene.account).unwrap();
    workflow::pending(
        &scope(),
        scene.home.path(),
        &scene.account,
        "ONLY",
        std::time::Duration::from_secs(900),
    )
    .unwrap();
    let again = sign_in_again(&scene);
    assert_eq!(
        accounts::workflow_doubt(&again),
        accounts::WorkflowDoubt::Unknown,
        "the old code could still fold `workflow` into this grant"
    );
    assert!(!served(&scene));
}

#[test]
fn a_sign_in_after_the_code_is_dead_records_the_scopes_it_read() {
    purlis_core::unsteered!();
    let scene = scene();
    workflow::begin(&scope(), scene.home.path(), &scene.account).unwrap();
    workflow::pending(
        &scope(),
        scene.home.path(),
        &scene.account,
        "ONLY",
        std::time::Duration::from_secs(900),
    )
    .unwrap();
    // GitHub said the code expired, or the person refused it.
    workflow::dead(&scope(), scene.home.path(), &scene.account, "ONLY").unwrap();
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown,
        "dead is not a read-back: the scopes stay unknown until one"
    );
    let again = sign_in_again(&scene);
    assert_eq!(
        accounts::workflow_doubt(&again),
        accounts::WorkflowDoubt::No
    );
    assert!(served(&scene));
}

#[test]
fn a_sign_in_after_the_code_has_lapsed_by_the_clock_records_the_scopes_it_read() {
    purlis_core::unsteered!();
    let scene = scene();
    workflow::begin(&scope(), scene.home.path(), &scene.account).unwrap();
    workflow::pending(
        &scope(),
        scene.home.path(),
        &scene.account,
        "ONLY",
        std::time::Duration::from_secs(900),
    )
    .unwrap();
    // The app was quit and opened again long after: the record's time is behind us.
    let file = accounts::path(scene.home.path());
    let text = std::fs::read_to_string(&file).unwrap();
    let mut json: serde_json::Value = serde_json::from_str(&text).unwrap();
    json["accounts"][0]["ci_flows"] = serde_json::json!({"ONLY": 1});
    std::fs::write(&file, serde_json::to_string(&json).unwrap()).unwrap();
    let again = sign_in_again(&scene);
    assert_eq!(
        accounts::workflow_doubt(&again),
        accounts::WorkflowDoubt::No
    );
}

#[test]
fn a_second_token_that_is_kept_ends_the_pending_record() {
    purlis_core::unsteered!();
    let scene = scene();
    workflow::begin(&scope(), scene.home.path(), &scene.account).unwrap();
    workflow::pending(
        &scope(),
        scene.home.path(),
        &scene.account,
        "ONLY",
        std::time::Duration::from_secs(900),
    )
    .unwrap();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap();
    // The code was used: a later sign-in is believed.
    let again = sign_in_again(&scene);
    assert_eq!(
        accounts::workflow_doubt(&again),
        accounts::WorkflowDoubt::No
    );
}

/// A second sign-in's code `code`, started (and then cancelled: it stays approvable) for a quarter hour.
fn start_flow(scene: &Scene, code: &str) {
    workflow::begin(&scope(), scene.home.path(), &scene.account).unwrap();
    workflow::pending(
        &scope(),
        scene.home.path(),
        &scene.account,
        code,
        std::time::Duration::from_secs(900),
    )
    .unwrap();
}

#[test]
fn approving_a_later_code_while_an_earlier_one_is_live_leaves_the_account_unknown() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    start_flow(&scene, "B");
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    let outcome = scene
        .second_sign_in_for("B", SECOND, "repo,read:org,workflow")
        .unwrap();
    assert!(matches!(outcome, Outcome::KeptAccountHeld), "{outcome:?}");
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown,
        "code A could still fold `workflow` in unseen"
    );
    assert!(!served(&scene));
    // A lapses (GitHub said so): the next sign-in is believed.
    workflow::dead(&scope(), scene.home.path(), &scene.account, "A").unwrap();
    assert_eq!(
        accounts::workflow_doubt(&sign_in_again(&scene)),
        accounts::WorkflowDoubt::No
    );
}

/// The app's renewal thread, reading scopes back at the scene's stand-in forge.
fn renewal(scene: &Scene) -> Renewal {
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    Renewal::through(
        Refresher::through(
            &scope(),
            scene.home.path(),
            Arc::new(Never),
            Endpoints::of(github),
        ),
        scene.home.path(),
    )
    .reading_back_at(Arc::new(scene.tokens.reach()))
}

/// The account's record of codes, rewritten as if every one of them lapsed long ago.
fn every_code_lapses(scene: &Scene) {
    let file = accounts::path(scene.home.path());
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    let codes = json["accounts"][0]["ci_flows"].as_object_mut().unwrap();
    for until in codes.values_mut() {
        *until = serde_json::json!(1);
    }
    std::fs::write(&file, serde_json::to_string(&json).unwrap()).unwrap();
}

/// The person's report of 2026-12-02 (#8664): two codes, the later one allowed, the earlier one
/// left live. The second token was kept and the everyday one was served to no chat, until a new
/// sign-in that nothing asked for.
#[test]
fn once_the_earlier_code_lapses_chats_are_served_again_without_a_sign_in() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    start_flow(&scene, "B");
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    let outcome = scene
        .second_sign_in_for("B", SECOND, "repo,read:org,workflow")
        .unwrap();
    assert!(matches!(outcome, Outcome::KeptAccountHeld), "{outcome:?}");
    assert!(!served(&scene));
    // While A can still be approved, nothing is read back.
    assert_eq!(
        renewal(&scene).read_back_scopes(),
        vec![("octocat".to_string(), Ok(ReadBack::Waiting))]
    );
    assert!(!served(&scene), "code A could still fold `workflow` in");
    every_code_lapses(&scene);
    let found = renewal(&scene).read_back_scopes();
    assert!(
        matches!(found.as_slice(), [(_, Ok(ReadBack::Recorded(_)))]),
        "{found:?}"
    );
    assert!(served(&scene), "chats are served the everyday token again");
    assert_eq!(
        workflow::availability(scene.keyring().as_ref(), &scene.listed()),
        Availability::Ready,
        "and CI files stay allowed"
    );
}

#[test]
fn a_read_back_that_finds_workflow_on_the_everyday_token_records_it_and_serves_no_chat() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    every_code_lapses(&scene);
    // Code A was approved before it lapsed, and GitHub folded `workflow` into the everyday grant.
    scene
        .tokens
        .know(EVERYDAY, "octocat", "repo, read:org, workflow");
    let found = renewal(&scene).read_back_scopes();
    assert!(
        matches!(found.as_slice(), [(_, Ok(ReadBack::Folded(_)))]),
        "{found:?}"
    );
    assert!(!served(&scene));
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Holds
    );
}

#[test]
fn a_read_back_while_a_code_is_being_asked_for_records_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    // The press has begun and the forge is being asked; no code is named yet.
    workflow::begin(&scope(), scene.home.path(), &scene.account).unwrap();
    assert_eq!(
        renewal(&scene).read_back_scopes(),
        vec![("octocat".to_string(), Ok(ReadBack::Waiting))]
    );
    assert!(!served(&scene));
}

/// The security review of #8676: a read-back already in flight when the press begins must not
/// record scopes beside the code being asked for, wherever between `begin`'s writes it lands.
#[test]
fn a_read_back_that_lands_while_a_press_begins_records_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    // An earlier flow left the scopes not known, and its code has lapsed: a read-back is due.
    start_flow(&scene, "A");
    every_code_lapses(&scene);
    let mut between = Vec::new();
    workflow::begin_interrupted(&scope(), scene.home.path(), &scene.account, || {
        between = renewal(&scene).read_back_scopes();
    })
    .unwrap();
    assert!(
        !served(&scene),
        "the everyday token is served while a code can be approved (read back: {between:?})"
    );
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown
    );
}

/// The account left not known with no code live, and a read-back made through `reach`.
fn read_back_through(
    scene: &Scene,
    reach: purlis_core::forge::credential::renewal::Reacher,
) -> Vec<(String, Result<ReadBack, String>)> {
    start_flow(scene, "A");
    every_code_lapses(scene);
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    Renewal::through(
        Refresher::through(
            &scope(),
            scene.home.path(),
            Arc::new(Never),
            Endpoints::of(github),
        ),
        scene.home.path(),
    )
    .reading_back_at(reach)
    .read_back_scopes()
}

fn still_unknown(scene: &Scene) {
    assert_eq!(
        accounts::workflow_doubt(&scene.listed()),
        accounts::WorkflowDoubt::Unknown
    );
    assert!(!served(scene));
}

#[test]
fn a_read_back_the_network_fails_records_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    let found = read_back_through(
        &scene,
        Arc::new(
            |_: &purlis_core::forge::Forge, _: Arc<dyn purlis_core::forge::http::TokenSource>| {
                Err(purlis_core::forge::ForgeError::transport(
                    "the network is down",
                ))
            },
        ),
    );
    assert!(matches!(found.as_slice(), [(_, Err(_))]), "{found:?}");
    still_unknown(&scene);
}

#[test]
fn a_read_back_the_forge_refuses_records_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.tokens.forget(EVERYDAY);
    let found = read_back_through(&scene, Arc::new(scene.tokens.reach()));
    assert!(matches!(found.as_slice(), [(_, Err(_))]), "{found:?}");
    still_unknown(&scene);
}

#[test]
fn a_read_back_that_answers_as_another_login_records_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.tokens.know(EVERYDAY, "mallory", "repo, read:org");
    let found = read_back_through(&scene, Arc::new(scene.tokens.reach()));
    match found.as_slice() {
        [(_, Err(why))] => assert!(why.contains("mallory"), "{why}"),
        other => panic!("{other:?}"),
    }
    still_unknown(&scene);
}

#[test]
fn a_read_back_that_says_nothing_of_scopes_records_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.tokens.know_without_scopes(EVERYDAY, "octocat");
    let found = read_back_through(&scene, Arc::new(scene.tokens.reach()));
    assert_eq!(found, vec![("octocat".to_string(), Ok(ReadBack::Unsaid))]);
    still_unknown(&scene);
}

#[test]
fn an_account_whose_scopes_are_known_is_not_read_back() {
    purlis_core::unsteered!();
    let scene = scene();
    assert!(renewal(&scene).read_back_scopes().is_empty());
}

#[test]
fn a_denied_later_code_leaves_the_earlier_one_pending() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    start_flow(&scene, "B");
    workflow::dead(&scope(), scene.home.path(), &scene.account, "B").unwrap();
    assert_eq!(
        accounts::workflow_doubt(&sign_in_again(&scene)),
        accounts::WorkflowDoubt::Unknown,
        "code A is still live"
    );
}

#[test]
fn an_earlier_code_that_dies_after_a_later_one_started_leaves_the_later_one_pending() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    start_flow(&scene, "B");
    // A's poll, in flight, comes back Denied or Expired after B began.
    workflow::dead(&scope(), scene.home.path(), &scene.account, "A").unwrap();
    assert_eq!(
        accounts::workflow_doubt(&sign_in_again(&scene)),
        accounts::WorkflowDoubt::Unknown,
        "code B is still live"
    );
}

#[test]
fn a_later_code_never_shortens_the_record_of_an_earlier_one() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    workflow::pending(
        &scope(),
        scene.home.path(),
        &scene.account,
        "B",
        std::time::Duration::from_secs(1),
    )
    .unwrap();
    let said = workflow::waiting_said(scene.home.path(), &scene.account).unwrap();
    assert!(
        said.contains("about 1"),
        "A's quarter hour still counts: {said}"
    );
    assert!(said.contains("Wait until it expires"), "{said}");
}

#[test]
fn a_record_of_codes_that_cannot_be_read_counts_as_pending() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    let file = accounts::path(scene.home.path());
    let mut json: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    json["accounts"][0]["ci_flows"] = serde_json::json!("soon");
    std::fs::write(&file, serde_json::to_string(&json).unwrap()).unwrap();
    // A retirement does not hide a code it cannot read.
    workflow::dead(&scope(), scene.home.path(), &scene.account, "A").unwrap();
    assert_eq!(
        accounts::workflow_doubt(&sign_in_again(&scene)),
        accounts::WorkflowDoubt::Unknown
    );
    assert!(workflow::waiting_said(scene.home.path(), &scene.account).is_some());
}

#[test]
fn what_a_chat_is_told_while_a_code_is_live_says_wait_and_not_try_again() {
    purlis_core::unsteered!();
    let scene = scene();
    start_flow(&scene, "A");
    let said = workflow::scopes_unknown_said(scene.home.path(), &scene.account);
    assert!(said.contains("Wait until it expires"), "{said}");
    assert!(
        said.contains("about 16 minutes") || said.contains("about 15 minutes"),
        "{said}"
    );
    assert!(workflow::held_back(scene.home.path(), &scene.account).contains("Wait until"));
    workflow::dead(&scope(), scene.home.path(), &scene.account, "A").unwrap();
    assert_eq!(
        workflow::held_back(scene.home.path(), &scene.account),
        workflow::HELD_BACK
    );
}

#[test]
fn a_second_token_the_forge_refused_is_dropped_and_the_everyday_one_kept() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap();
    let keyring = scene.keyring();
    let account = scene.listed();
    assert_eq!(
        workflow::availability(keyring.as_ref(), &account),
        Availability::Ready
    );

    // What the window is told, for this account alone: other tests raise troubles of their own.
    static TOLD: std::sync::Mutex<Vec<(String, String)>> = std::sync::Mutex::new(Vec::new());
    purlis_core::forge::refresh::tell_of_trouble(&scope(), |account, trouble| {
        TOLD.lock()
            .unwrap()
            .push((account.id.clone(), format!("{trouble:?}")));
    });
    let told = || {
        TOLD.lock()
            .unwrap()
            .iter()
            .filter(|(id, _)| *id == account.id)
            .map(|(_, trouble)| trouble.clone())
            .collect::<Vec<_>>()
    };

    let refuse = || {
        workflow::refused(
            &scope(),
            scene.home.path(),
            keyring.as_ref(),
            &account,
            &SecretString::from(SECOND),
            Some(&never_renewing(now())),
        )
        .unwrap()
    };
    // A token that does not expire has no refresh token: nothing renews it.
    assert!(matches!(refuse(), AfterRefused::Ended));
    assert_eq!(told(), ["SecondSignInRefused"]);
    // A second refusal (a new second token, refused again) is new news, and is told again.
    scene
        .second_sign_in(SECOND, "repo,read:org,workflow")
        .unwrap();
    assert!(matches!(refuse(), AfterRefused::Ended));
    let refusals = told();
    let refusals: Vec<_> = refusals
        .iter()
        .filter(|trouble| *trouble == "SecondSignInRefused")
        .collect();
    assert_eq!(refusals, ["SecondSignInRefused", "SecondSignInRefused"]);

    // No ask offers the dead token again: the next CI-file push needs a new second sign-in.
    assert_eq!(
        workflow::availability(keyring.as_ref(), &account),
        Availability::NeedsPress
    );
    assert!(matches!(
        push_credential(scene.home.path(), keyring.as_ref(), &account).unwrap(),
        CiPushCredential::NeedsPress
    ));
    // The everyday sign-in is not touched.
    assert_eq!(
        accounts::token(keyring.as_ref(), &account)
            .unwrap()
            .unwrap()
            .expose_secret(),
        EVERYDAY
    );
}

/// **A restart, as the keyring sees one** (#8265): what this process remembers of the account's
/// two items is forgotten, so the next read asks the store itself, as a new app's first read does.
fn restart(scene: &Scene) {
    let keyring = scene.keyring();
    let service = accounts::service(&scene.account);
    keyring.forget(&service, "workflow");
    keyring.forget(&service, "token");
}

#[test]
fn the_second_sign_in_is_there_after_a_restart_and_a_held_push_is_made_with_it() {
    purlis_core::unsteered!();
    let scene = scene();
    scene
        .tokens
        .know(SECOND, "octocat", "repo, read:org, workflow");
    assert_eq!(
        scene.second_sign_in(SECOND, "repo,read:org,workflow"),
        Ok(Outcome::Kept)
    );
    restart(&scene);
    let keyring = scene.keyring();
    assert_eq!(
        workflow::availability(keyring.as_ref(), &scene.account),
        Availability::Ready
    );
    restart(&scene);
    let credential = push_credential(scene.home.path(), keyring.as_ref(), &scene.account).unwrap();
    assert_eq!(token_of(credential), SECOND);
}

/// A keychain that cannot be read now (locked, or it would ask the person with its dialogs off),
/// as the first read after a restart may find it: it can tell neither that an item is there nor
/// that it is not.
struct Unreadable;

impl purlis_core::secrets::keyring::Store for Unreadable {
    fn get(
        &self,
        _: &str,
        _: &str,
    ) -> Result<Option<purlis_core::secrets::keyring::Secret>, purlis_core::secrets::VaultError>
    {
        Err(purlis_core::secrets::VaultError::would_ask(
            "the keychain would have asked",
        ))
    }

    fn set(
        &self,
        _: &str,
        _: &str,
        _: &str,
    ) -> Result<purlis_core::secrets::keyring::Held, purlis_core::secrets::VaultError> {
        unreachable!("nothing is written")
    }

    fn delete(&self, _: &str, _: &str) -> Result<bool, purlis_core::secrets::VaultError> {
        unreachable!("nothing is deleted")
    }
}

#[test]
fn a_second_sign_in_the_keychain_cannot_read_now_is_unreadable_never_missing() {
    purlis_core::unsteered!();
    let scene = scene();
    // Read as "there is none", it was refused as "needs a second sign-in" though the person
    // had made it (#8265): a read that fails says it failed.
    let Availability::Unreadable(why) = workflow::availability(&Unreadable, &scene.account) else {
        panic!("{:?}", workflow::availability(&Unreadable, &scene.account))
    };
    assert!(why.contains("keychain"), "{why}");
    assert!(
        why.contains("would have asked"),
        "the store's own words: {why}"
    );
    let Err(said) = push_credential(scene.home.path(), &Unreadable, &scene.account) else {
        panic!("no credential is handed out of a keychain that cannot be read");
    };
    assert!(said.contains("keychain"), "{said}");
}

/// A stand-in forge's token endpoint: it answers every renewal with `answer`, and records the form
/// of each.
struct Renews {
    status: u16,
    answer: String,
    asked: std::sync::Mutex<Vec<Vec<(String, String)>>>,
}

impl Renews {
    fn with(status: u16, answer: &str) -> Arc<Renews> {
        Arc::new(Renews {
            status,
            answer: answer.to_string(),
            asked: std::sync::Mutex::new(Vec::new()),
        })
    }

    fn asked(&self) -> Vec<Vec<(String, String)>> {
        self.asked.lock().unwrap().clone()
    }
}

impl Endpoint for Renews {
    fn post(&self, _url: &str, form: &[(&str, &str)]) -> Result<Answer, String> {
        self.asked.lock().unwrap().push(
            form.iter()
                .map(|(k, v)| ((*k).to_string(), (*v).to_string()))
                .collect(),
        );
        Ok(Answer::of(self.status, &self.answer))
    }
}

const SECOND_REFRESH: &str = "canarySECONDrefresh3b8";
const SECOND_RENEWED: &str = "canarySECONDrenewed5d2";

impl Scene {
    /// The second sign-in, granted as GitHub grants it on this registration: a token that lasts
    /// two hours, and a refresh token.
    fn second_sign_in_that_expires(&self) -> Outcome {
        self.tokens
            .know(SECOND, "octocat", "repo, read:org, workflow");
        let keyring = self.keyring();
        let reach = self.tokens.reach();
        workflow::keep(
            &scope(),
            self.home.path(),
            keyring.as_ref(),
            &reach,
            &self.account,
            "ONLY",
            grant(SECOND, SECOND_REFRESH, "repo,read:org,workflow"),
        )
        .unwrap()
    }

    fn push_credential_at(
        &self,
        endpoint: Arc<dyn Endpoint>,
        at: u64,
    ) -> Result<CiPushCredential, String> {
        let github = registration::on(Kind::GitHub, "github.com").unwrap();
        let keyring = self.keyring();
        workflow::for_ci_push(
            &scope(),
            self.home.path(),
            keyring.as_ref(),
            &self.listed(),
            &Renewing::through(endpoint, Endpoints::of(github), at),
        )
    }
}

#[test]
fn a_second_sign_in_that_expires_is_renewed_before_a_held_push_and_not_asked_for_again() {
    purlis_core::unsteered!();
    // #8543: GitHub's tokens on purlis's registration last eight hours and come with a refresh
    // token. The second token was kept without it, so the first held CI push after it expired was
    // refused, the token deleted, and the person asked to allow CI files again, every day.
    let scene = scene();
    assert_eq!(scene.second_sign_in_that_expires(), Outcome::Kept);
    let three_hours_on = now() + 3 * 60 * 60;
    let forge = Renews::with(
        200,
        &format!(
            r#"{{"access_token": "{SECOND_RENEWED}", "refresh_token": "canarySECONDrefreshNEXT",
                 "scope": "repo,read:org,workflow", "expires_in": 28800}}"#
        ),
    );
    let credential = scene
        .push_credential_at(forge.clone(), three_hours_on)
        .unwrap();
    assert_eq!(token_of(credential), SECOND_RENEWED);
    let asked = forge.asked();
    assert_eq!(asked.len(), 1, "one renewal");
    let form: std::collections::HashMap<_, _> = asked[0].iter().cloned().collect();
    assert_eq!(form["grant_type"], "refresh_token");
    assert_eq!(form["refresh_token"], SECOND_REFRESH);
    assert_eq!(form["client_id"], "Ov23litEn94I5HXrpdsX");
    // The renewed pair is kept: the next push in its lifetime asks the forge nothing.
    let credential = scene
        .push_credential_at(Arc::new(Never), three_hours_on + 60)
        .unwrap();
    assert_eq!(token_of(credential), SECOND_RENEWED);
    // And the everyday sign-in is not touched.
    assert_eq!(
        accounts::token(scene.keyring().as_ref(), &scene.account)
            .unwrap()
            .unwrap()
            .expose_secret(),
        EVERYDAY
    );
}

#[test]
fn a_second_token_with_time_left_is_handed_out_without_asking_the_forge() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.second_sign_in_that_expires();
    let credential = scene.push_credential_at(Arc::new(Never), now()).unwrap();
    assert_eq!(token_of(credential), SECOND);
}

#[test]
fn a_renewal_github_refuses_ends_the_ci_permission_and_the_ask_says_why() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.second_sign_in_that_expires();
    let forge = Renews::with(200, r#"{"error": "bad_refresh_token"}"#);
    let credential = scene
        .push_credential_at(forge, now() + 3 * 60 * 60)
        .unwrap();
    let CiPushCredential::Ended(why) = credential else {
        panic!("{credential:?}")
    };
    assert!(why.contains("ended"), "{why}");
    assert!(why.contains("Allow CI files again"), "{why}");
    assert!(!why.contains("canary"), "{why}");
    let keyring = scene.keyring();
    assert_eq!(
        workflow::availability(keyring.as_ref(), &scene.listed()),
        Availability::NeedsPress,
        "the dead pair is gone"
    );
    assert_eq!(
        accounts::token(keyring.as_ref(), &scene.account)
            .unwrap()
            .unwrap()
            .expose_secret(),
        EVERYDAY
    );
}

#[test]
fn a_forge_that_cannot_be_reached_ends_no_ci_permission() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.second_sign_in_that_expires();
    let forge = Renews::with(503, "");
    // Still within its two hours: the token in hand serves.
    let credential = scene
        .push_credential_at(forge.clone(), now() + 2 * 60 * 60 - 60)
        .unwrap();
    assert_eq!(token_of(credential), SECOND);
    // Past them: the push waits, and nothing is deleted.
    let Err(why) = scene.push_credential_at(forge, now() + 3 * 60 * 60) else {
        panic!("an expired token is not handed out")
    };
    assert!(why.contains("renew"), "{why}");
    assert_eq!(
        workflow::availability(scene.keyring().as_ref(), &scene.listed()),
        Availability::Ready
    );
}

#[test]
fn a_second_token_kept_as_bare_text_before_8543_is_still_read() {
    purlis_core::unsteered!();
    let scene = scene();
    let keyring = scene.keyring();
    keyring
        .set(&accounts::service(&scene.account), "workflow", SECOND)
        .unwrap();
    let credential = push_credential(scene.home.path(), keyring.as_ref(), &scene.account).unwrap();
    assert_eq!(token_of(credential), SECOND);
}

#[test]
fn a_second_tokens_item_that_is_no_pair_is_never_handed_out_whole_as_a_token() {
    purlis_core::unsteered!();
    // #8576: an item that starts with `{` and is not the pair (a newer purlis's, or a damaged one)
    // may hold a refresh token. It is never sent to the forge as the push credential.
    let scene = scene();
    let keyring = scene.keyring();
    let service = accounts::service(&scene.account);
    for item in [
        r#"{"access_token": "canarySECONDnewer1e7", "refresh": "canarySECONDrefreshNEWER"}"#,
        r#"{"access": "", "refresh": "canarySECONDrefreshEMPTY"}"#,
        r#"{"access": "canarySECONDcut", "refresh": "canarySECONDrefreshCUT""#,
    ] {
        keyring.set(&service, "workflow", item).unwrap();
        let Err(why) = push_credential(scene.home.path(), keyring.as_ref(), &scene.account) else {
            panic!("{item} was handed out as a token")
        };
        assert!(why.contains("cannot be read from the keychain"), "{why}");
        assert!(why.contains("Allow CI files again"), "{why}");
        assert!(!why.contains("canary"), "{why}");
    }
}

/// **Another process renews the second token** behind this one's memory: the window and a session
/// host are two processes, and each remembers what it read. Written to the store under the memory,
/// as that process's write lands.
fn renewed_elsewhere(scene: &Scene, access: &str, refresh: &str, expires_at: u64) {
    use purlis_core::secrets::keyring::Store as _;
    let stub =
        purlis_core::machine::dir(scene.home.path()).join(purlis_core::secrets::keyring::STUB_FILE);
    let pair =
        format!(r#"{{"access":"{access}","refresh":"{refresh}","expires_at":{expires_at}}}"#);
    purlis_core::secrets::keyring::FileStore::at(stub)
        .set(&accounts::service(&scene.account), "workflow", &pair)
        .unwrap();
}

#[test]
fn a_renewal_reads_the_pair_afresh_and_never_sends_a_refresh_token_another_process_spent() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.second_sign_in_that_expires();
    // This process reads the pair and remembers it.
    assert_eq!(
        token_of(scene.push_credential_at(Arc::new(Never), now()).unwrap()),
        SECOND
    );
    let three_hours_on = now() + 3 * 60 * 60;
    renewed_elsewhere(
        &scene,
        SECOND_RENEWED,
        "canarySECONDrefreshNEXT",
        three_hours_on + 8 * 60 * 60,
    );
    // Its memory says the token is due; under the locks the pair the other process kept is read,
    // and the forge is asked nothing (`Never` panics if it is).
    let credential = scene
        .push_credential_at(Arc::new(Never), three_hours_on)
        .unwrap();
    assert_eq!(token_of(credential), SECOND_RENEWED);
}

#[test]
fn a_401_to_a_token_another_process_has_since_renewed_deletes_nothing() {
    purlis_core::unsteered!();
    // #8576: A takes T1, B renews to T2, then A's push is answered 401. T2 is good, and stays.
    let scene = scene();
    scene.second_sign_in_that_expires();
    assert_eq!(
        token_of(scene.push_credential_at(Arc::new(Never), now()).unwrap()),
        SECOND
    );
    renewed_elsewhere(
        &scene,
        SECOND_RENEWED,
        "canarySECONDrefreshNEXT",
        now() + 8 * 60 * 60,
    );
    let keyring = scene.keyring();
    let account = scene.listed();
    for renewing in [Some(never_renewing(now())), None] {
        let after = workflow::refused(
            &scope(),
            scene.home.path(),
            keyring.as_ref(),
            &account,
            &SecretString::from(SECOND),
            renewing.as_ref(),
        )
        .unwrap();
        if renewing.is_some() {
            let AfterRefused::PushAgain(again) = after else {
                panic!("{after:?}")
            };
            assert_eq!(again.expose_secret(), SECOND_RENEWED);
        }
        assert_eq!(
            workflow::availability(keyring.as_ref(), &account),
            Availability::Ready,
            "T2 is kept"
        );
        assert_eq!(
            token_of(scene.push_credential_at(Arc::new(Never), now()).unwrap()),
            SECOND_RENEWED
        );
    }
}

#[test]
fn a_401_to_a_token_that_can_be_renewed_renews_it_once_and_the_push_goes_again() {
    purlis_core::unsteered!();
    // #8576: the push waited in Asks past the token's lifetime, or GitHub refused it early. Its
    // pair can still be renewed, so the 401 renews it, whatever its expiry says, and nothing is
    // deleted.
    let scene = scene();
    scene.second_sign_in_that_expires();
    let forge = Renews::with(
        200,
        &format!(
            r#"{{"access_token": "{SECOND_RENEWED}", "refresh_token": "canarySECONDrefreshNEXT",
                 "scope": "repo,read:org,workflow", "expires_in": 28800}}"#
        ),
    );
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    let keyring = scene.keyring();
    let after = workflow::refused(
        &scope(),
        scene.home.path(),
        keyring.as_ref(),
        &scene.listed(),
        &SecretString::from(SECOND),
        Some(&Renewing::through(
            forge.clone(),
            Endpoints::of(github),
            now(),
        )),
    )
    .unwrap();
    let AfterRefused::PushAgain(again) = after else {
        panic!("{after:?}")
    };
    assert_eq!(again.expose_secret(), SECOND_RENEWED);
    let asked = forge.asked();
    assert_eq!(asked.len(), 1, "one renewal");
    let form: std::collections::HashMap<_, _> = asked[0].iter().cloned().collect();
    assert_eq!(form["refresh_token"], SECOND_REFRESH);
    assert_eq!(
        token_of(scene.push_credential_at(Arc::new(Never), now()).unwrap()),
        SECOND_RENEWED,
        "the renewed pair is kept"
    );
}

#[test]
fn a_401_whose_renewal_github_refuses_ends_the_ci_permission() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.second_sign_in_that_expires();
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    let keyring = scene.keyring();
    let after = workflow::refused(
        &scope(),
        scene.home.path(),
        keyring.as_ref(),
        &scene.listed(),
        &SecretString::from(SECOND),
        Some(&Renewing::through(
            Renews::with(200, r#"{"error": "bad_refresh_token"}"#),
            Endpoints::of(github),
            now(),
        )),
    )
    .unwrap();
    assert!(matches!(after, AfterRefused::Ended), "{after:?}");
    assert_eq!(
        workflow::availability(keyring.as_ref(), &scene.listed()),
        Availability::NeedsPress
    );
}

#[test]
fn a_401_with_a_forge_that_cannot_be_reached_deletes_nothing() {
    purlis_core::unsteered!();
    let scene = scene();
    scene.second_sign_in_that_expires();
    let github = registration::on(Kind::GitHub, "github.com").unwrap();
    let keyring = scene.keyring();
    let Err(why) = workflow::refused(
        &scope(),
        scene.home.path(),
        keyring.as_ref(),
        &scene.listed(),
        &SecretString::from(SECOND),
        Some(&Renewing::through(
            Renews::with(503, ""),
            Endpoints::of(github),
            now(),
        )),
    ) else {
        panic!("the refused token is not pushed with again")
    };
    assert!(why.contains("renew"), "{why}");
    assert_eq!(
        workflow::availability(keyring.as_ref(), &scene.listed()),
        Availability::Ready
    );
}

#[test]
fn an_expired_second_token_with_nothing_to_renew_it_says_it_expired() {
    purlis_core::unsteered!();
    let scene = scene();
    let keyring = scene.keyring();
    keyring
        .set(
            &accounts::service(&scene.account),
            "workflow",
            &format!(r#"{{"access":"{SECOND}","expires_at":1}}"#),
        )
        .unwrap();
    let credential = push_credential(scene.home.path(), keyring.as_ref(), &scene.account).unwrap();
    let CiPushCredential::Ended(why) = credential else {
        panic!("{credential:?}")
    };
    assert!(why.contains("expired"), "{why}");
    assert!(!why.contains("revoked"), "{why}");
    assert!(why.contains("Allow CI files again"), "{why}");
}
