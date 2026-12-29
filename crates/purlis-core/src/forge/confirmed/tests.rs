// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::HashMap;
use std::sync::Arc;

use super::*;
use crate::forge::accounts::Method;
use crate::forge::transport::Reply;

fn scope() -> HostScope {
    HostScope::for_a_test()
}

fn account(id: &str, kind: Kind, host: &str, login: &str) -> ForgeAccount {
    ForgeAccount {
        id: id.to_string(),
        kind,
        host: host.to_string(),
        login: login.to_string(),
        method: Method::Pat,
        state: State::SignedIn,
        scopes: Some(vec!["repo".to_string()]),
        client_id: None,
    }
}

fn personal() -> ForgeAccount {
    account("01PERSONAL", Kind::GitHub, "github.com", "octocat")
}

/// An enterprise-managed account on the same host.
fn emu() -> ForgeAccount {
    account("01EMU", Kind::GitHub, "github.com", "octocat_acme")
}

/// What the forge says each repo's number is.
struct Numbers(HashMap<&'static str, u64>);

impl RepoLookup for Numbers {
    fn repo_id(&self, _account: &ForgeAccount, path: &str) -> Result<u64, String> {
        self.0
            .get(path)
            .copied()
            .ok_or_else(|| format!("{path} was not found on the forge as that account"))
    }
}

fn forge() -> Numbers {
    Numbers(HashMap::from([
        ("octocat/hello", 1001),
        ("acme/platform", 2002),
        ("acme/tools", 3003),
    ]))
}

fn record(
    home: &Path,
    clone: &Path,
    url: &str,
    who: &ForgeAccount,
) -> Result<ConfirmedRepo, String> {
    let client_id = application_of(home, who)?;
    record_clone(&scope(), home, clone, url, &forge(), who, &client_id)
}

#[test]
fn a_clone_from_the_window_records_the_host_the_path_the_numeric_id_the_account_and_the_client() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let repo = record(
        home.path(),
        clone.path(),
        "https://github.com/OctoCat/Hello.git",
        &personal(),
    )
    .unwrap();
    assert_eq!(repo.host, "github.com");
    assert_eq!(repo.path, "octocat/hello");
    assert_eq!(repo.repo_id, 1001);
    assert_eq!(repo.account, "01PERSONAL");
    // A pasted token was granted by no application.
    assert_eq!(repo.client_id, "");
    assert_eq!(repos_of_clone(home.path(), clone.path()).unwrap(), [repo]);
}

#[test]
fn a_clone_nobody_confirmed_has_no_repo_in_the_list() {
    let home = tempfile::tempdir().unwrap();
    let from_the_cli = tempfile::tempdir().unwrap();
    assert!(
        repos_of_clone(home.path(), from_the_cli.path())
            .unwrap()
            .is_empty()
    );
    let other = tempfile::tempdir().unwrap();
    record(
        home.path(),
        other.path(),
        "git@github.com:octocat/hello.git",
        &personal(),
    )
    .unwrap();
    // The same repo cloned somewhere else is not served until it is trusted too.
    assert!(
        repos_of_clone(home.path(), from_the_cli.path())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_repo_is_the_one_the_forge_numbers_so_a_rename_is_the_same_repo_and_a_lookalike_is_not() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    record(
        home.path(),
        clone.path(),
        "https://github.com/acme/platform",
        &emu(),
    )
    .unwrap();
    let ask = |path: &str, id: u64| {
        admission(
            home.path(),
            clone.path(),
            Kind::GitHub,
            "github.com",
            path,
            id,
        )
        .unwrap()
    };
    assert!(matches!(
        ask("acme/platform", 2002),
        Admission::Confirmed(r) if r.repo_id == 2002
    ));
    // Renamed or transferred: another path, the same number.
    assert!(matches!(
        ask("acme-new/platform", 2002),
        Admission::Alias(r) if r.path == "acme/platform"
    ));
    // The recorded path, now another repo's: a lookalike.
    assert_eq!(ask("acme/platform", 9999), Admission::NotConfirmed);
    assert_eq!(ask("acme/other", 4004), Admission::NotConfirmed);
    assert_eq!(ask("../etc", 2002), Admission::NotConfirmed);
    // Another host's repo with the same number is not this one.
    assert_eq!(
        admission(
            home.path(),
            clone.path(),
            Kind::GitHub,
            "ghe.example.com",
            "acme/platform",
            2002
        )
        .unwrap(),
        Admission::NotConfirmed
    );
}

#[test]
fn a_personal_and_an_enterprise_account_on_one_host_serve_different_projects() {
    let home = tempfile::tempdir().unwrap();
    let hello = tempfile::tempdir().unwrap();
    let platform = tempfile::tempdir().unwrap();
    let both = vec![personal(), emu()];
    let a = record(
        home.path(),
        hello.path(),
        "https://github.com/octocat/hello",
        &personal(),
    )
    .unwrap();
    let b = record(
        home.path(),
        platform.path(),
        "https://github.com/acme/platform",
        &emu(),
    )
    .unwrap();
    assert_eq!(
        account_for(home.path(), &a, &both),
        Serving::Account(personal())
    );
    assert_eq!(account_for(home.path(), &b, &both), Serving::Account(emu()));
    // A press changes which serves a project, and only that project.
    let changed = choose_account(
        &scope(),
        home.path(),
        &key_of_clone(platform.path()),
        Kind::GitHub,
        "github.com",
        2002,
        &personal(),
    )
    .unwrap();
    assert_eq!(
        account_for(home.path(), &changed, &both),
        Serving::Account(personal())
    );
    let still = repos_of_clone(home.path(), hello.path()).unwrap();
    assert_eq!(
        account_for(home.path(), &still[0], &both),
        Serving::Account(personal())
    );
}

#[test]
fn a_chosen_account_that_is_signed_out_is_never_replaced_by_the_other_one() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let repo = record(
        home.path(),
        clone.path(),
        "https://github.com/acme/platform",
        &emu(),
    )
    .unwrap();
    let mut signed_out = emu();
    signed_out.state = State::SignedOut;
    assert_eq!(
        account_for(home.path(), &repo, &[personal(), signed_out]),
        Serving::ChosenIsSignedOut {
            account_id: "01EMU".into()
        }
    );
    assert_eq!(
        account_for(home.path(), &repo, &[personal()]),
        Serving::ChosenIsSignedOut {
            account_id: "01EMU".into()
        }
    );
}

#[test]
fn one_account_on_a_host_is_the_default_and_asks_nothing_and_two_ask_the_person() {
    assert_eq!(default_account(vec![]), Pick::SignIn);
    assert_eq!(default_account(vec![personal()]), Pick::Only(personal()));
    assert_eq!(
        default_account(vec![personal(), emu()]),
        Pick::Choose(vec![personal(), emu()])
    );
}

#[test]
fn an_account_of_another_host_or_forge_or_a_signed_out_one_cannot_serve_a_repo() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let gitlab = account("01GL", Kind::GitLab, "gitlab.com", "octocat");
    let ghes = account("01GHES", Kind::GitHub, "ghe.example.com", "octocat");
    for who in [&gitlab, &ghes] {
        let why = record(
            home.path(),
            clone.path(),
            "https://github.com/octocat/hello",
            who,
        )
        .unwrap_err();
        assert!(
            why.contains("signed in to") || why.contains("is on"),
            "{why}"
        );
    }
    let mut out = personal();
    out.state = State::SignedOut;
    assert!(
        record(
            home.path(),
            clone.path(),
            "https://github.com/octocat/hello",
            &out
        )
        .unwrap_err()
        .contains("signed out")
    );
    assert!(!path(home.path()).exists(), "nothing was recorded");
    record(
        home.path(),
        clone.path(),
        "https://github.com/octocat/hello",
        &personal(),
    )
    .unwrap();
    assert!(
        choose_account(
            &scope(),
            home.path(),
            &key_of_clone(clone.path()),
            Kind::GitHub,
            "github.com",
            1001,
            &ghes
        )
        .is_err()
    );
    assert!(
        choose_account(
            &scope(),
            home.path(),
            &key_of_clone(clone.path()),
            Kind::GitHub,
            "github.com",
            7,
            &personal()
        )
        .is_err()
    );
}

#[test]
fn a_remote_that_names_no_repo_or_one_the_forge_does_not_know_records_nothing() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    for url in [
        "https://github.com/octocat",
        "https://github.com/a/b/c",
        "https://github.com/../hello",
        "",
    ] {
        assert!(
            record(home.path(), clone.path(), url, &personal()).is_err(),
            "{url:?}"
        );
    }
    let why = record(
        home.path(),
        clone.path(),
        "https://github.com/octocat/missing",
        &personal(),
    )
    .unwrap_err();
    assert!(why.contains("not found"), "{why}");
    assert!(!path(home.path()).exists());
}

#[test]
fn a_ghes_host_with_a_port_is_matched_whole() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let ghes = account("01GHES", Kind::GitHub, "ghe.example.com:8443", "octocat");
    let ok = record_clone(
        &scope(),
        home.path(),
        clone.path(),
        "https://ghe.example.com:8443/acme/platform.git",
        &forge(),
        &ghes,
        "Iv1.pinned",
    )
    .unwrap();
    assert_eq!(ok.host, "ghe.example.com:8443");
    // The same server on its default port is another host.
    assert!(
        record_clone(
            &scope(),
            home.path(),
            clone.path(),
            "https://ghe.example.com/acme/tools",
            &forge(),
            &ghes,
            "Iv1.pinned",
        )
        .is_err()
    );
}

#[test]
fn a_file_that_cannot_be_read_is_an_error_never_an_empty_list() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let at = path(home.path());
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(&at, "not json").unwrap();
    assert!(repos_of_clone(home.path(), clone.path()).is_err());
    assert!(
        record(
            home.path(),
            clone.path(),
            "https://github.com/octocat/hello",
            &personal()
        )
        .is_err()
    );
    assert_eq!(std::fs::read_to_string(&at).unwrap(), "not json");
}

#[test]
fn an_entry_this_purlis_cannot_use_is_skipped_and_kept_when_the_file_is_written() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let at = path(home.path());
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(
        &at,
        r#"{"version":1,"repos":[{"clone":"/x","kind":"forgejo","host":"h.example.com",
            "path":"a/b","repo_id":1,"account":"A","client_id":"c"}],"note":"kept"}"#,
    )
    .unwrap();
    assert!(
        repos_of_clone(home.path(), Path::new("/x"))
            .unwrap()
            .is_empty()
    );
    record(
        home.path(),
        clone.path(),
        "https://github.com/octocat/hello",
        &personal(),
    )
    .unwrap();
    let text = std::fs::read_to_string(&at).unwrap();
    assert!(
        text.contains("forgejo") && text.contains("\"note\""),
        "{text}"
    );
}

#[test]
fn forgetting_a_clone_takes_its_repos_away_and_no_other() {
    let home = tempfile::tempdir().unwrap();
    let one = tempfile::tempdir().unwrap();
    let two = tempfile::tempdir().unwrap();
    record(
        home.path(),
        one.path(),
        "https://github.com/octocat/hello",
        &personal(),
    )
    .unwrap();
    record(
        home.path(),
        two.path(),
        "https://github.com/acme/tools",
        &emu(),
    )
    .unwrap();
    forget_clone(&scope(), home.path(), one.path()).unwrap();
    assert!(repos_of_clone(home.path(), one.path()).unwrap().is_empty());
    assert_eq!(repos_of_clone(home.path(), two.path()).unwrap().len(), 1);
}

fn env<'a>(pairs: &'a [(&'a str, &'a str)]) -> impl Fn(&str) -> Option<String> + 'a {
    move |name| {
        pairs
            .iter()
            .find(|(k, _)| *k == name)
            .map(|(_, v)| (*v).to_string())
    }
}

#[test]
fn a_headless_runner_serves_the_repos_its_token_connection_names() {
    let got = headless_repos(
        &scope(),
        Kind::GitHub,
        &env(&[(
            "PURLIS_FORGE_REPOS",
            "github.com/Acme/Platform, ghe.example.com/acme/tools",
        )]),
        Some("https://github.com/ignored/when-listed"),
    )
    .unwrap();
    assert_eq!(
        got,
        [
            ConfiguredRepo {
                host: "github.com".into(),
                path: "acme/platform".into(),
                repo_id: None,
            },
            ConfiguredRepo {
                host: "ghe.example.com".into(),
                path: "acme/tools".into(),
                repo_id: None,
            },
        ]
    );
}

#[test]
fn a_headless_runner_with_no_list_serves_the_one_repo_of_its_checkout() {
    let got = headless_repos(
        &scope(),
        Kind::GitLab,
        &env(&[]),
        Some("git@git.example.com:group/sub/proj.git"),
    )
    .unwrap();
    assert_eq!(
        got,
        [ConfiguredRepo {
            host: "git.example.com".into(),
            path: "group/sub/proj".into(),
            repo_id: None,
        }]
    );
}

#[test]
fn a_headless_runner_fails_closed_on_a_list_or_a_checkout_it_cannot_read() {
    for list in [
        "github.com/acme",
        "github.com/acme/a/b",
        "acme/platform",
        "github.com/../x,",
        ",",
    ] {
        assert!(
            headless_repos(
                &scope(),
                Kind::GitHub,
                &env(&[("PURLIS_FORGE_REPOS", list)]),
                None
            )
            .is_err(),
            "{list:?}"
        );
    }
    assert!(headless_repos(&scope(), Kind::GitHub, &env(&[]), None).is_err());
    assert!(headless_repos(&scope(), Kind::GitHub, &env(&[]), Some("")).is_err());
    assert!(
        headless_repos(
            &scope(),
            Kind::GitHub,
            &env(&[]),
            Some("https://github.com/only-owner")
        )
        .is_err()
    );
    // A blank variable is no list: the checkout answers.
    assert!(
        headless_repos(
            &scope(),
            Kind::GitHub,
            &env(&[("PURLIS_FORGE_REPOS", "  ")]),
            Some("https://github.com/acme/platform")
        )
        .is_ok()
    );
}

#[test]
fn what_a_press_confirmed_and_what_a_runner_names_are_reconciled_to_their_intersection() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let confirmed = vec![
        record(
            home.path(),
            clone.path(),
            "https://github.com/acme/platform",
            &emu(),
        )
        .unwrap(),
        record(
            home.path(),
            clone.path(),
            "https://github.com/acme/tools",
            &emu(),
        )
        .unwrap(),
    ];
    let configured = headless_repos(
        &scope(),
        Kind::GitHub,
        &env(&[(
            "PURLIS_FORGE_REPOS",
            "github.com/acme/platform,github.com/acme/never-confirmed",
        )]),
        None,
    )
    .unwrap();
    let served = reconcile(&confirmed, &configured);
    assert_eq!(served.len(), 1);
    assert_eq!(served[0].path, "acme/platform");
}

#[test]
fn a_path_is_lower_cased_stripped_of_dot_git_and_never_climbs() {
    assert_eq!(
        normalised_path(Kind::GitHub, "/Acme/Platform.git/").as_deref(),
        Some("acme/platform")
    );
    assert_eq!(
        normalised_path(Kind::GitLab, "G/Sub/Proj").as_deref(),
        Some("g/sub/proj")
    );
    for bad in ["a", "a/b/c", "a/..", "a/b c", "a//b", ""] {
        assert_eq!(normalised_path(Kind::GitHub, bad), None, "{bad:?}");
    }
    assert_eq!(normalised_path(Kind::GitLab, "a"), None);
}

#[test]
fn a_repo_is_served_only_when_the_clone_is_trusted_and_its_id_is_confirmed() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let ask = || {
        serves(
            home.path(),
            clone.path(),
            Kind::GitHub,
            "github.com",
            "acme/platform",
            2002,
        )
        .unwrap()
    };
    // Trusted, with no id read from the forge yet: not served.
    crate::forge::gitcredential::remote::record(
        home.path(),
        clone.path(),
        "github.com/acme/platform".to_string(),
    )
    .unwrap();
    assert_eq!(ask(), Admission::NotConfirmed);
    // Confirmed too: served.
    record(
        home.path(),
        clone.path(),
        "https://github.com/acme/platform",
        &emu(),
    )
    .unwrap();
    assert!(matches!(ask(), Admission::Confirmed(_)));
    // Another folder with no trust of its own is not served, whatever this one holds.
    let elsewhere = tempfile::tempdir().unwrap();
    assert_eq!(
        serves(
            home.path(),
            elsewhere.path(),
            Kind::GitHub,
            "github.com",
            "acme/platform",
            2002
        )
        .unwrap(),
        Admission::NotConfirmed
    );
}

#[test]
fn a_confirmed_id_on_a_clone_nobody_trusts_is_not_served() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    record(
        home.path(),
        clone.path(),
        "https://github.com/acme/platform",
        &emu(),
    )
    .unwrap();
    assert_eq!(
        serves(
            home.path(),
            clone.path(),
            Kind::GitHub,
            "github.com",
            "acme/platform",
            2002
        )
        .unwrap(),
        Admission::NotConfirmed
    );
}

/// A forge that answers each request from a table of path to answer, and keeps the paths asked.
struct Answers {
    table: HashMap<String, (i32, String)>,
    asked: std::sync::Mutex<Vec<String>>,
    tokens: std::sync::Mutex<Vec<String>>,
    token: Arc<dyn TokenSource>,
}

impl crate::forge::transport::Transport for Answers {
    fn send(
        &self,
        _forge: &Forge,
        call: &Call,
    ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
        use secrecy::ExposeSecret;
        self.asked.lock().unwrap().push(call.path().to_string());
        self.tokens
            .lock()
            .unwrap()
            .push(self.token.token().unwrap().expose_secret().to_string());
        let (code, out) = self
            .table
            .get(call.path())
            .cloned()
            .unwrap_or((1, String::new()));
        Ok(crate::forge::transport::Reply::of(code, out, String::new()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

#[test]
fn the_window_reads_a_repos_number_from_the_forge_as_the_account_with_its_own_token() {
    let home = tempfile::tempdir().unwrap();
    let keyring = accounts::keyring_at(home.path());
    let who = personal();
    keyring
        .set(&accounts::service(&who), "token", "canaryPERSONALtoken")
        .unwrap();
    let seen = Arc::new(std::sync::Mutex::new(None::<Arc<Answers>>));
    let kept = seen.clone();
    let reach = move |_: &Forge, tokens: Arc<dyn TokenSource>| {
        let answers = Arc::new(Answers {
            table: HashMap::from([
                (
                    "repos/octocat/hello".to_string(),
                    (0, r#"{"id": 1001}"#.to_string()),
                ),
                ("repos/octocat/gone".to_string(), (1, String::new())),
                (
                    "repos/octocat/odd".to_string(),
                    (0, r#"{"id": "x"}"#.to_string()),
                ),
            ]),
            asked: Default::default(),
            tokens: Default::default(),
            token: tokens,
        });
        *kept.lock().unwrap() = Some(answers.clone());
        Ok(answers as Arc<dyn crate::forge::transport::Transport>)
    };
    let lookup = AsThePerson {
        keyring: keyring.as_ref(),
        reach: &reach,
        reads: &HostReads::new(READS_PER_HOST),
    };
    assert_eq!(lookup.repo_id(&who, "octocat/hello"), Ok(1001));
    let answers = seen.lock().unwrap().clone().unwrap();
    assert_eq!(*answers.asked.lock().unwrap(), ["repos/octocat/hello"]);
    // Asked as the account, with the account's own token and no other.
    assert_eq!(*answers.tokens.lock().unwrap(), ["canaryPERSONALtoken"]);
    let gone = lookup.repo_id(&who, "octocat/gone").unwrap_err();
    assert!(
        gone.contains("did not show octocat/gone to octocat"),
        "{gone}"
    );
    assert!(!gone.contains("canary"), "{gone}");
    assert!(lookup.repo_id(&who, "octocat/odd").is_err());
}

#[test]
fn a_gitlab_project_is_asked_by_its_encoded_path_and_a_signed_out_account_asks_nothing() {
    let home = tempfile::tempdir().unwrap();
    let keyring = accounts::keyring_at(home.path());
    let who = account("01GL", Kind::GitLab, "git.example.com", "octocat");
    let asked = Arc::new(std::sync::Mutex::new(Vec::<String>::new()));
    let log = asked.clone();
    let reach = move |_: &Forge, tokens: Arc<dyn TokenSource>| {
        let answers = Arc::new(Answers {
            table: HashMap::from([(
                "projects/group%2Fsub%2Fproj".to_string(),
                (0, r#"{"id": 77}"#.to_string()),
            )]),
            asked: Default::default(),
            tokens: Default::default(),
            token: tokens,
        });
        log.lock().unwrap().push("reached".into());
        Ok(answers as Arc<dyn crate::forge::transport::Transport>)
    };
    let lookup = AsThePerson {
        keyring: keyring.as_ref(),
        reach: &reach,
        reads: &HostReads::new(READS_PER_HOST),
    };
    // No token in the keyring: signed out, and the forge is never reached.
    assert!(
        lookup
            .repo_id(&who, "group/sub/proj")
            .unwrap_err()
            .contains("signed out")
    );
    assert!(asked.lock().unwrap().is_empty());
    keyring
        .set(&accounts::service(&who), "token", "glpat-canary")
        .unwrap();
    assert_eq!(lookup.repo_id(&who, "group/sub/proj"), Ok(77));
}

#[test]
fn a_trusted_clone_is_confirmed_from_the_address_the_trust_list_holds() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    // Not trusted: nothing to read.
    assert!(
        confirm_trusted(&scope(), home.path(), clone.path(), &forge(), &emu(), "")
            .unwrap_err()
            .contains("not trusted yet")
    );
    crate::forge::gitcredential::remote::record(
        home.path(),
        clone.path(),
        "github.com/Acme/Platform".to_string(),
    )
    .unwrap();
    let repo = confirm_trusted(&scope(), home.path(), clone.path(), &forge(), &emu(), "").unwrap();
    assert_eq!((repo.path.as_str(), repo.repo_id), ("acme/platform", 2002));
    assert_eq!(all(home.path()).unwrap(), [repo]);
}

#[test]
fn a_runner_that_says_the_number_of_its_repo_is_served_only_a_repo_with_that_number() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let confirmed = vec![
        record(
            home.path(),
            clone.path(),
            "https://github.com/acme/platform",
            &emu(),
        )
        .unwrap(),
    ];
    let said = |id: &str| {
        headless_repos(
            &scope(),
            Kind::GitHub,
            &env(&[
                ("PURLIS_FORGE_REPOS", "github.com/acme/platform"),
                ("GITHUB_REPOSITORY", "Acme/Platform"),
                ("GITHUB_REPOSITORY_ID", id),
            ]),
            None,
        )
        .unwrap()
    };
    let same = said("2002");
    assert_eq!(same[0].repo_id, Some(2002));
    assert_eq!(reconcile(&confirmed, &same)[0].repo_id, 2002);
    // The same path with another number is a lookalike: not served.
    assert!(reconcile(&confirmed, &said("999")).is_empty());
}

#[test]
fn choosing_an_account_names_the_repo_by_its_forge_and_host_too() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    record(
        home.path(),
        clone.path(),
        "https://github.com/octocat/hello",
        &personal(),
    )
    .unwrap();
    let key = key_of_clone(clone.path());
    let choose = |kind, host| choose_account(&scope(), home.path(), &key, kind, host, 1001, &emu());
    assert!(choose(Kind::GitLab, "github.com").is_err());
    assert!(choose(Kind::GitHub, "ghe.example.com").is_err());
    assert!(choose(Kind::GitHub, "GitHub.com").is_ok());
}

#[test]
fn a_repo_recorded_with_no_account_is_listed_and_served_by_none() {
    let home = tempfile::tempdir().unwrap();
    let clone = tempfile::tempdir().unwrap();
    let repo = record_unchosen(
        &scope(),
        home.path(),
        clone.path(),
        &Candidate {
            kind: Kind::GitHub,
            host: "github.com".into(),
            path: "octocat/hello".into(),
            repo_id: 1001,
        },
    )
    .unwrap();
    assert_eq!(all(home.path()).unwrap(), std::slice::from_ref(&repo));
    assert_eq!(
        account_for(home.path(), &repo, &[personal(), emu()]),
        Serving::Unchosen
    );
}

/// A forge that takes `pause` over every read, as a far host does (#8407), and answers from
/// `table` as [`Answers`] does. It counts the reads it is in the middle of, and keeps the most
/// there ever were at once in `peak`.
struct Slow {
    pause: std::time::Duration,
    table: HashMap<String, (i32, String)>,
    in_flight: Arc<std::sync::atomic::AtomicUsize>,
    peak: Arc<std::sync::atomic::AtomicUsize>,
}

impl crate::forge::transport::Transport for Slow {
    fn send(
        &self,
        _forge: &Forge,
        call: &Call,
    ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
        use std::sync::atomic::Ordering::SeqCst;
        let now = self.in_flight.fetch_add(1, SeqCst) + 1;
        self.peak.fetch_max(now, SeqCst);
        std::thread::sleep(self.pause);
        self.in_flight.fetch_sub(1, SeqCst);
        let (code, out) = self
            .table
            .get(call.path())
            .cloned()
            .unwrap_or((1, String::new()));
        Ok(crate::forge::transport::Reply::of(code, out, String::new()))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

#[test]
fn a_starts_repos_are_read_side_by_side_no_more_than_reads_at_once_each_answered_as_its_own_read_would_be()
 {
    let pause = std::time::Duration::from_millis(100);
    let home = tempfile::tempdir().unwrap();
    let keyring = accounts::keyring_at(home.path());
    let who = personal();
    let out = account("01OUT", Kind::GitHub, "github.com", "signedout");
    keyring
        .set(&accounts::service(&who), "token", "canaryPERSONALtoken")
        .unwrap();
    let mut table = HashMap::new();
    // More repos than one start reads at once, so the bound is what holds the peak.
    let many = (READS_AT_ONCE as u64) * 2 + 3;
    for n in 1..=many {
        table.insert(
            format!("repos/octocat/r{n}"),
            (
                0,
                format!(r#"{{"id": {n}, "default_branch": "main", "node_id": "N{n}"}}"#),
            ),
        );
    }
    let reached = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let count = reached.clone();
    let in_flight = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let peak = Arc::new(std::sync::atomic::AtomicUsize::new(0));
    let most = peak.clone();
    let reach = move |_: &Forge, _: Arc<dyn TokenSource>| {
        count.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Ok(Arc::new(Slow {
            pause,
            table: table.clone(),
            in_flight: in_flight.clone(),
            peak: most.clone(),
        }) as Arc<dyn crate::forge::transport::Transport>)
    };
    let lookup = AsThePerson {
        keyring: keyring.as_ref(),
        reach: &reach,
        reads: &HostReads::new(READS_PER_HOST),
    };
    // Repos the forge shows, one it does not, and one of a signed-out account.
    let mut wanted: Vec<(&ForgeAccount, String)> = (1..=many)
        .map(|n| (&who, format!("octocat/r{n}")))
        .collect();
    wanted.insert(3, (&who, "octocat/gone".to_string()));
    wanted.push((&out, "signedout/r1".to_string()));
    let asked: Vec<(&ForgeAccount, &str)> = wanted
        .iter()
        .map(|(account, path)| (*account, path.as_str()))
        .collect();

    let all = lookup.read_all(&asked);

    // Side by side, and never more than one start may ask at once: with more repos than that,
    // the most reads ever in flight together is exactly the bound.
    assert_eq!(
        peak.load(std::sync::atomic::Ordering::SeqCst),
        READS_AT_ONCE
    );
    // One transport for the signed-in account; the signed-out one reaches nothing.
    assert_eq!(reached.load(std::sync::atomic::Ordering::SeqCst), 1);
    // Each answer, in the order asked, is what that repo's own read answers.
    let one_by_one: Vec<Result<RepoRead, String>> = asked
        .iter()
        .map(|(account, path)| lookup.read(account, path))
        .collect();
    assert_eq!(all, one_by_one);
    let last = asked.len() - 1;
    assert_eq!(asked.len() as u64, many + 2);
    assert_eq!(all[0].as_ref().unwrap().id, 1);
    assert_eq!(all[4].as_ref().unwrap().id, 4);
    assert!(
        all[3]
            .as_ref()
            .unwrap_err()
            .contains("did not show octocat/gone")
    );
    assert!(all[last].as_ref().unwrap_err().contains("signed out"));
}

/// What `branch_listed` answers of `branch` in repo 1001 where the forge answers each path of
/// `table` as written there, and fails any other.
fn listed_of(
    who: &ForgeAccount,
    branch: &str,
    table: &[(String, (i32, &str))],
) -> Result<bool, String> {
    let home = tempfile::tempdir().unwrap();
    let keyring = accounts::keyring_at(home.path());
    keyring
        .set(&accounts::service(who), "token", "canaryPERSONALtoken")
        .unwrap();
    let table: HashMap<String, (i32, String)> = table
        .iter()
        .map(|(at, (code, out))| (at.clone(), (*code, (*out).to_string())))
        .collect();
    let reach = move |_: &Forge, tokens: Arc<dyn TokenSource>| {
        Ok(Arc::new(Answers {
            table: table.clone(),
            asked: Default::default(),
            tokens: Default::default(),
            token: tokens,
        }) as Arc<dyn crate::forge::transport::Transport>)
    };
    AsThePerson {
        keyring: keyring.as_ref(),
        reach: &reach,
        reads: &HostReads::new(READS_PER_HOST),
    }
    .branch_listed(
        &mut SeenRepos::default(),
        who,
        "octocat/hello",
        1001,
        branch,
    )
}

/// The path the repo is read at, and the one its branches are listed at for `asked`, which is
/// percent-encoded as the forge's route takes it.
fn routes(kind: Kind, asked: &str) -> (String, String) {
    match kind {
        Kind::GitHub => (
            "repos/octocat/hello".to_string(),
            format!("repos/octocat/hello/git/matching-refs/heads/{asked}?per_page=100"),
        ),
        Kind::GitLab => (
            "projects/octocat%2Fhello".to_string(),
            format!("projects/octocat%2Fhello/repository/branches?search={asked}&per_page=100"),
        ),
    }
}

/// [`listed_of`] `feat/wip`, the forge answering `repo` for the repo's read and `refs` for the
/// listing.
fn listed_over(who: &ForgeAccount, repo: (i32, &str), refs: (i32, &str)) -> Result<bool, String> {
    let (repo_at, refs_at) = routes(
        who.kind,
        match who.kind {
            Kind::GitHub => "feat/wip",
            Kind::GitLab => "feat%2Fwip",
        },
    );
    listed_of(who, "feat/wip", &[(repo_at, repo), (refs_at, refs)])
}

const THE_REPO: (i32, &str) = (0, r#"{"id": 1001}"#);

fn lab() -> ForgeAccount {
    account("01GL", Kind::GitLab, "git.example.com", "octocat")
}

#[test]
fn a_branch_is_gone_only_where_the_forge_answers_a_listing_without_it() {
    for (who, there, another) in [
        (
            &personal(),
            r#"[{"ref": "refs/heads/feat/wip"}]"#,
            r#"[{"ref": "refs/heads/feat/wip-2"}]"#,
        ),
        (
            &lab(),
            r#"[{"name": "feat/wip"}]"#,
            r#"[{"name": "old/feat/wip"}]"#,
        ),
    ] {
        assert_eq!(listed_over(who, THE_REPO, (0, there)), Ok(true));
        assert_eq!(listed_over(who, THE_REPO, (0, another)), Ok(false));
        assert_eq!(listed_over(who, THE_REPO, (0, "[]")), Ok(false));
    }
}

#[test]
fn a_gitlab_branch_whose_name_ends_in_a_dollar_is_found_by_its_whole_name() {
    // To GitLab, a search of `feat/wip$` is the names that end in `feat/wip`: not this one.
    let (repo_at, as_written) = routes(Kind::GitLab, "feat%2Fwip%24");
    let (_, without_it) = routes(Kind::GitLab, "feat%2Fwip");
    let answered = listed_of(
        &lab(),
        "feat/wip$",
        &[
            (repo_at, THE_REPO),
            (as_written, (0, "[]")),
            (without_it, (0, r#"[{"name": "feat/wip$"}]"#)),
        ],
    );
    assert_eq!(answered, Ok(true));
}

#[test]
fn a_listing_that_fails_or_does_not_read_says_nothing_of_the_branch() {
    for (who, nameless, other) in [
        (
            personal(),
            r#"[{"object": {}}]"#,
            r#"{"ref": "refs/heads/x-feat/wip"}"#,
        ),
        (lab(), r#"[{"commit": {}}]"#, r#"{"name": "x-feat/wip"}"#),
    ] {
        for refs in [
            (1, ""),
            (0, ""),
            (0, "null"),
            (0, "{}"),
            (0, "<html>502</html>"),
            (0, nameless),
        ] {
            let answered = listed_over(&who, THE_REPO, refs);
            assert!(answered.is_err(), "{:?} {refs:?}", who.kind);
        }
        // A repo the account is not shown, and another repo at the same path.
        assert!(listed_over(&who, (1, ""), (0, "[]")).is_err());
        assert!(listed_over(&who, (0, r#"{"id": 2}"#), (0, "[]")).is_err());
        // A listing is paged: a full page without the name may hide it further on.
        let full = format!("[{}]", vec![other; 100].join(","));
        let answered = listed_over(&who, THE_REPO, (0, &full));
        assert!(answered.is_err(), "{:?}: a full page", who.kind);
    }
}

/// A slow forge host that holds each read until `gate` reads have been in flight together, so
/// the most a limit lets through is reached however the threads are scheduled, then keeps it a
/// little longer for any read the limit failed to hold back to pile on. It keeps the most reads
/// there ever were at once in `peak`.
struct Crowded {
    gate: usize,
    in_flight: std::sync::Mutex<usize>,
    reached: std::sync::Condvar,
    peak: std::sync::atomic::AtomicUsize,
}

impl crate::forge::transport::Transport for Crowded {
    fn send(
        &self,
        _forge: &Forge,
        call: &Call,
    ) -> Result<crate::forge::transport::Reply, crate::forge::transport::NoAnswer> {
        use std::sync::atomic::Ordering::SeqCst;
        {
            let mut now = self.in_flight.lock().unwrap();
            *now += 1;
            self.peak.fetch_max(*now, SeqCst);
            self.reached.notify_all();
            // A safety net only: no assertion rests on how long anything takes.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while self.peak.load(SeqCst) < self.gate && std::time::Instant::now() < deadline {
                now = self
                    .reached
                    .wait_timeout(now, std::time::Duration::from_millis(50))
                    .unwrap()
                    .0;
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(20));
        *self.in_flight.lock().unwrap() -= 1;
        let n = call.path().rsplit('r').next().unwrap_or("1").to_string();
        Ok(crate::forge::transport::Reply::of(
            0,
            format!(r#"{{"id": {n}, "default_branch": "main"}}"#),
            String::new(),
        ))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

#[test]
fn many_starts_at_once_ask_one_host_no_more_than_its_limit_between_them() {
    let home = tempfile::tempdir().unwrap();
    let keyring = accounts::keyring_at(home.path());
    let who = account("01SLOW", Kind::GitHub, "forge.slow.example", "octocat");
    keyring
        .set(&accounts::service(&who), "token", "canarySLOWtoken")
        .unwrap();
    // Fewer than one start reads at once, so only a limit shared across starts holds the peak.
    let limit = 3;
    let host = Arc::new(Crowded {
        gate: limit,
        in_flight: Default::default(),
        reached: Default::default(),
        peak: Default::default(),
    });
    let forge = host.clone();
    let reach = move |_: &Forge, _: Arc<dyn TokenSource>| {
        Ok(forge.clone() as Arc<dyn crate::forge::transport::Transport>)
    };
    let reads = HostReads::new(limit);
    let paths: Vec<String> = (1..=6).map(|n| format!("octocat/r{n}")).collect();
    let wanted: Vec<(&ForgeAccount, &str)> = paths.iter().map(|p| (&who, p.as_str())).collect();

    // Five chats put back at once, each reading its six repos side by side with its own lookup,
    // as each start of the app builds its own, under the one limit they share.
    let all: Vec<Vec<Result<RepoRead, String>>> = std::thread::scope(|scope| {
        let starts: Vec<_> = (0..5)
            .map(|_| {
                scope.spawn(|| {
                    let keyring = accounts::keyring_at(home.path());
                    AsThePerson {
                        keyring: keyring.as_ref(),
                        reach: &reach,
                        reads: &reads,
                    }
                    .read_all(&wanted)
                })
            })
            .collect();
        starts.into_iter().map(|s| s.join().unwrap()).collect()
    });

    assert_eq!(host.peak.load(std::sync::atomic::Ordering::SeqCst), limit);
    for answers in all {
        let ids: Vec<u64> = answers.into_iter().map(|a| a.unwrap().id).collect();
        assert_eq!(ids, [1, 2, 3, 4, 5, 6]);
    }
}

/// What a host answers each ask of a path, in turn: a reply or no answer at all. It logs every
/// path asked, in the order asked. A path in `after_dead` is held until `reads` has marked its
/// host as not answering, as a read still in flight when another one times out is.
struct Scripted {
    script: std::sync::Mutex<HashMap<String, std::collections::VecDeque<Result<Reply, NoAnswer>>>>,
    asked: std::sync::Mutex<Vec<String>>,
    after_dead: Option<(String, Arc<HostReads>)>,
}

impl Scripted {
    fn new(script: &[(&str, Vec<Result<Reply, NoAnswer>>)]) -> Self {
        Self {
            script: std::sync::Mutex::new(
                script
                    .iter()
                    .map(|(path, answers)| {
                        (format!("repos/{path}"), answers.iter().cloned().collect())
                    })
                    .collect(),
            ),
            asked: Default::default(),
            after_dead: None,
        }
    }

    fn times(&self, path: &str) -> usize {
        let asked = self.asked.lock().unwrap();
        asked.iter().filter(|a| a.ends_with(path)).count()
    }
}

/// A reply with HTTP status `status`, and `retry_after` as its `Retry-After` header.
fn status(status: u16, retry_after: Option<&str>) -> Result<Reply, NoAnswer> {
    let ok = status == 200;
    Ok(Reply {
        code: if ok { 0 } else { 1 },
        out: if ok {
            r#"{"id": 9, "default_branch": "main"}"#.to_string()
        } else {
            String::new()
        },
        err: String::new(),
        status: Some(status),
        headers: retry_after
            .map(|after| vec![("retry-after".to_string(), after.to_string())])
            .unwrap_or_default(),
    })
}

fn answered() -> Result<Reply, NoAnswer> {
    status(200, None)
}

fn timed_out() -> Result<Reply, NoAnswer> {
    Err(NoAnswer::Timeout("timed out after 10s".to_string()))
}

impl crate::forge::transport::Transport for Scripted {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        self.asked.lock().unwrap().push(call.path().to_string());
        if let Some((held, reads)) = &self.after_dead
            && call.path().ends_with(held.as_str())
        {
            // A safety net only: no assertion rests on how long anything takes.
            let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
            while !reads.is_dead(&forge.host) && std::time::Instant::now() < deadline {
                std::thread::yield_now();
            }
        }
        self.script
            .lock()
            .unwrap()
            .get_mut(call.path())
            .and_then(|answers| answers.pop_front())
            .expect("asked more often than scripted")
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

/// A lookup of `who`, signed in, whose every read goes to `host`, under `reads`.
fn reading<R>(
    who: &ForgeAccount,
    host: &Arc<Scripted>,
    reads: &HostReads,
    then: impl FnOnce(&AsThePerson) -> R,
) -> R {
    let home = tempfile::tempdir().unwrap();
    let keyring = accounts::keyring_at(home.path());
    keyring
        .set(&accounts::service(who), "token", "canarySCRIPTEDtoken")
        .unwrap();
    let forge = host.clone();
    let reach = move |_: &Forge, _: Arc<dyn TokenSource>| {
        Ok(forge.clone() as Arc<dyn crate::forge::transport::Transport>)
    };
    then(&AsThePerson {
        keyring: keyring.as_ref(),
        reach: &reach,
        reads,
    })
}

/// A [`HostReads`] that keeps every pause asked of it instead of sleeping.
fn pausing_into(paused: &Arc<std::sync::Mutex<Vec<std::time::Duration>>>) -> HostReads {
    let paused = paused.clone();
    HostReads::new(READS_PER_HOST).pausing(move |pause| paused.lock().unwrap().push(pause))
}

#[test]
fn a_read_answered_429_is_asked_once_more_after_the_others_and_one_answered_for_good_is_not() {
    let who = personal();
    let script: Vec<(&str, Vec<Result<Reply, NoAnswer>>)> = vec![
        ("o/limited", vec![status(429, None), answered()]),
        ("o/fine", vec![answered()]),
        ("o/gone", vec![status(404, None)]),
        ("o/refused", vec![Err(NoAnswer::Refused("no".into()))]),
        ("o/busy", vec![status(429, None), status(429, None)]),
    ];
    let host = Arc::new(Scripted::new(&script));
    let paused = Arc::default();
    let wanted: Vec<(&ForgeAccount, &str)> = script.iter().map(|(p, _)| (&who, *p)).collect();

    let all = reading(&who, &host, &pausing_into(&paused), |lookup| {
        lookup.read_all(&wanted)
    });

    // A read the host turned away for now is asked exactly twice; an answer that would be the
    // same again is asked once.
    for (path, answers) in &script {
        assert_eq!(host.times(path), answers.len(), "{path}");
    }
    // The second asks come after every first one, and after a pause: after the burst.
    let asked = host.asked.lock().unwrap().clone();
    let firsts: std::collections::BTreeSet<_> = asked[..script.len()].iter().collect();
    assert_eq!(firsts.len(), script.len(), "{asked:?}");
    assert_eq!(paused.lock().unwrap().len(), 1);
    // What answered the second time is read; what did not is said, in the host's terms.
    assert_eq!(all[0].as_ref().unwrap().id, 9);
    assert!(all[1].is_ok());
    assert!(all[2].as_ref().unwrap_err().contains("did not show o/gone"));
    assert!(all[3].as_ref().unwrap_err().contains("could not reach"));
    let busy = all[4].as_ref().unwrap_err();
    assert!(
        busy.contains("HTTP 429") && busy.contains("o/busy"),
        "{busy}"
    );
}

#[test]
fn the_pause_before_asking_again_is_the_hosts_retry_after_capped_and_a_second_without_one() {
    let pause_for = |script: Vec<(&str, Vec<Result<Reply, NoAnswer>>)>| {
        let who = personal();
        let host = Arc::new(Scripted::new(&script));
        let paused = Arc::default();
        let wanted: Vec<(&ForgeAccount, &str)> = script.iter().map(|(p, _)| (&who, *p)).collect();
        reading(&who, &host, &pausing_into(&paused), |lookup| {
            lookup.read_all(&wanted)
        });
        paused.lock().unwrap().clone()
    };
    let secs = std::time::Duration::from_secs;

    assert_eq!(
        pause_for(vec![("o/a", vec![status(429, Some("2")), answered()])]),
        [secs(2)]
    );
    // A host that asks for longer is not waited on for longer than a person notices; the
    // longest any read asks for is the one pause.
    assert_eq!(
        pause_for(vec![
            ("o/a", vec![status(429, Some("1")), answered()]),
            ("o/b", vec![status(429, Some("3600")), answered()]),
        ]),
        [MOST_PAUSE]
    );
    // No Retry-After, or one that is a date, is a second.
    assert_eq!(
        pause_for(vec![("o/a", vec![status(429, None), answered()])]),
        [secs(1)]
    );
    assert_eq!(
        pause_for(vec![(
            "o/a",
            vec![
                status(429, Some("Wed, 21 Oct 2015 07:28:00 GMT")),
                answered()
            ]
        )]),
        [secs(1)]
    );
    // Nothing to ask again is no pause.
    assert!(pause_for(vec![("o/a", vec![answered()])]).is_empty());
}

#[test]
fn a_read_the_host_timed_out_is_asked_once_more_when_another_read_of_it_answered_since() {
    let who = personal();
    let reads = Arc::new(pausing_into(&Arc::default()));
    let mut host = Scripted::new(&[
        ("o/slow", vec![timed_out(), answered()]),
        ("o/fine", vec![answered()]),
    ]);
    // The fine read is still in flight when the slow one times out, and answers after it.
    host.after_dead = Some(("o/fine".to_string(), reads.clone()));
    let host = Arc::new(host);

    let all = reading(&who, &host, &reads, |lookup| {
        lookup.read_all(&[(&who, "o/slow"), (&who, "o/fine")])
    });

    assert_eq!(host.times("o/slow"), 2);
    assert!(all.iter().all(Result::is_ok), "{all:?}");
    assert!(!reads.is_dead("github.com"));
}

#[test]
fn a_read_left_unanswered_by_a_host_nothing_answered_since_is_not_asked_again() {
    let who = personal();
    let reads = pausing_into(&Arc::default());
    let host = Arc::new(Scripted::new(&[
        ("o/slow", vec![timed_out()]),
        ("o/dropped", vec![Err(NoAnswer::Missing("reset".into()))]),
    ]));

    let all = reading(&who, &host, &reads, |lookup| {
        lookup.read_all(&[(&who, "o/slow"), (&who, "o/dropped")])
    });

    assert_eq!(host.times("o/slow"), 1);
    assert_eq!(host.times("o/dropped"), 1);
    assert!(
        all[0]
            .as_ref()
            .unwrap_err()
            .contains("could not reach github.com")
    );
    assert!(reads.is_dead("github.com"));
    // A host that answers again is a host again.
    let back = Arc::new(Scripted::new(&[("o/slow", vec![answered()])]));
    reading(&who, &back, &reads, |lookup| lookup.read(&who, "o/slow")).unwrap();
    assert!(!reads.is_dead("github.com"));
}

/// A host that never answers: each read is held until every other read of the test is waiting
/// for a turn, then times out.
struct Dead {
    reads: Arc<HostReads>,
    waiting_for: usize,
    asked: std::sync::atomic::AtomicUsize,
}

impl crate::forge::transport::Transport for Dead {
    fn send(&self, forge: &Forge, _call: &Call) -> Result<Reply, NoAnswer> {
        self.asked.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        // A safety net only: no assertion rests on how long anything takes.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        while self.reads.waiting(&forge.host) < self.waiting_for
            && std::time::Instant::now() < deadline
        {
            std::thread::yield_now();
        }
        timed_out()
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

#[test]
fn many_starts_against_a_host_that_never_answers_ask_it_no_more_than_its_limit() {
    let home = tempfile::tempdir().unwrap();
    let who = account("01DEAD", Kind::GitHub, "forge.dead.example", "octocat");
    accounts::keyring_at(home.path())
        .set(&accounts::service(&who), "token", "canaryDEADtoken")
        .unwrap();
    let (limit, starts, each) = (2, 5, 3);
    let reads = Arc::new(HostReads::new(limit).pausing(|_| {}));
    let host = Arc::new(Dead {
        reads: reads.clone(),
        waiting_for: starts * each - limit,
        asked: Default::default(),
    });
    let forge = host.clone();
    let reach = move |_: &Forge, _: Arc<dyn TokenSource>| {
        Ok(forge.clone() as Arc<dyn crate::forge::transport::Transport>)
    };
    let paths: Vec<String> = (1..=each).map(|n| format!("octocat/r{n}")).collect();
    let wanted: Vec<(&ForgeAccount, &str)> = paths.iter().map(|p| (&who, p.as_str())).collect();

    // Five chats put back at once with the VPN off, each reading its three repos.
    let all: Vec<Vec<Result<RepoRead, String>>> = std::thread::scope(|scope| {
        let started: Vec<_> = (0..starts)
            .map(|_| {
                scope.spawn(|| {
                    let keyring = accounts::keyring_at(home.path());
                    AsThePerson {
                        keyring: keyring.as_ref(),
                        reach: &reach,
                        reads: &reads,
                    }
                    .read_all(&wanted)
                })
            })
            .collect();
        started.into_iter().map(|s| s.join().unwrap()).collect()
    });

    // The reads that had a turn time out; every read waiting behind them fails with their
    // words, and none is asked again.
    assert_eq!(host.asked.load(std::sync::atomic::Ordering::SeqCst), limit);
    for answer in all.into_iter().flatten() {
        let why = answer.unwrap_err();
        assert!(
            why.contains("could not reach forge.dead.example: timed out after 10s"),
            "{why}"
        );
    }
}

#[test]
fn a_host_and_its_https_port_share_one_limit() {
    assert_eq!(host_key("Forge.Example"), host_key("forge.example:443"));
    assert_ne!(host_key("forge.example"), host_key("forge.example:8443"));
}

/// A healthy host whose first read is reset once every other read of the test has a turn or is
/// waiting for one: the reads in flight with it answer once the reset has marked the host, and
/// every later ask answers at once. It counts every ask.
struct ResetOnce {
    reads: Arc<HostReads>,
    limit: usize,
    waiting_for: usize,
    asked: std::sync::atomic::AtomicUsize,
}

impl crate::forge::transport::Transport for ResetOnce {
    fn send(&self, forge: &Forge, call: &Call) -> Result<Reply, NoAnswer> {
        use std::sync::atomic::Ordering::SeqCst;
        let n = self.asked.fetch_add(1, SeqCst);
        // A safety net only: no assertion rests on how long anything takes.
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
        if n < self.limit {
            while self.reads.waiting(&forge.host) < self.waiting_for
                && std::time::Instant::now() < deadline
            {
                std::thread::yield_now();
            }
            if n == 0 {
                return Err(NoAnswer::Missing("connection reset by peer".to_string()));
            }
            while !self.reads.is_dead(&forge.host) && std::time::Instant::now() < deadline {
                std::thread::yield_now();
            }
            // Gives the waiters woken by the reset the lock first, so a build that fails them
            // on the mark shows it; the fixed build reads every repo however this falls.
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let n = call.path().rsplit('r').next().unwrap_or("1").to_string();
        Ok(Reply::of(
            0,
            format!(r#"{{"id": {n}, "default_branch": "main"}}"#),
            String::new(),
        ))
    }

    fn check_auth(&self, _forge: &Forge) -> Result<(), ForgeError> {
        Ok(())
    }
}

#[test]
fn one_reset_on_a_host_that_answers_the_rest_costs_no_read_waiting_behind_it() {
    let home = tempfile::tempdir().unwrap();
    let who = account("01RESET", Kind::GitHub, "forge.reset.example", "octocat");
    accounts::keyring_at(home.path())
        .set(&accounts::service(&who), "token", "canaryRESETtoken")
        .unwrap();
    // The app's limit, and five chats put back at once, each reading its six repos.
    let (limit, starts, each) = (READS_PER_HOST, 5, 6);
    let reads = Arc::new(HostReads::new(limit).pausing(|_| {}));
    let host = Arc::new(ResetOnce {
        reads: reads.clone(),
        limit,
        waiting_for: starts * each - limit,
        asked: Default::default(),
    });
    let forge = host.clone();
    let reach = move |_: &Forge, _: Arc<dyn TokenSource>| {
        Ok(forge.clone() as Arc<dyn crate::forge::transport::Transport>)
    };
    let paths: Vec<String> = (1..=each).map(|n| format!("octocat/r{n}")).collect();
    let wanted: Vec<(&ForgeAccount, &str)> = paths.iter().map(|p| (&who, p.as_str())).collect();

    let all: Vec<Vec<Result<RepoRead, String>>> = std::thread::scope(|scope| {
        let started: Vec<_> = (0..starts)
            .map(|_| {
                scope.spawn(|| {
                    let keyring = accounts::keyring_at(home.path());
                    AsThePerson {
                        keyring: keyring.as_ref(),
                        reach: &reach,
                        reads: &reads,
                    }
                    .read_all(&wanted)
                })
            })
            .collect();
        started.into_iter().map(|s| s.join().unwrap()).collect()
    });

    // Every repo is read: the reset read is asked once more, and no other read is lost to it.
    for answers in &all {
        let ids: Vec<u64> = answers
            .iter()
            .map(|a| {
                a.as_ref()
                    .map(|read| read.id)
                    .unwrap_or_else(|why| panic!("{why}"))
            })
            .collect();
        assert_eq!(ids, [1, 2, 3, 4, 5, 6]);
    }
    assert_eq!(
        host.asked.load(std::sync::atomic::Ordering::SeqCst),
        starts * each + 1
    );
    assert!(!reads.is_dead(&who.host));
}

/// A token source that cannot give a token, as a keyring that is locked or a refresh that failed.
struct NoToken;

impl TokenSource for NoToken {
    fn token(&self) -> Result<SecretString, ForgeError> {
        Err(ForgeError::transport("the keyring is locked".to_string()))
    }
}

#[test]
fn a_read_that_failed_before_anything_was_sent_says_nothing_of_its_host() {
    let home = tempfile::tempdir().unwrap();
    let keyring = accounts::keyring_at(home.path());
    let who = personal();
    keyring
        .set(&accounts::service(&who), "token", "canaryNOTSENTtoken")
        .unwrap();
    // The app's own transport, whose token cannot be read: nothing reaches the network.
    let reach = |forge: &Forge, _: Arc<dyn TokenSource>| {
        crate::forge::http::Http::new(
            forge.kind,
            crate::forge::http::ApiRoot::github(&forge.host),
            Arc::new(NoToken),
        )
        .map(|http| Arc::new(http) as Arc<dyn crate::forge::transport::Transport>)
    };
    let reads = HostReads::new(READS_PER_HOST).pausing(|_| {});

    let answer = AsThePerson {
        keyring: keyring.as_ref(),
        reach: &reach,
        reads: &reads,
    }
    .read_all(&[(&who, "o/one")]);

    assert!(answer[0].is_err());
    // Another account's reads of the host are not failed for it.
    assert!(!reads.is_dead(&who.host));
}
