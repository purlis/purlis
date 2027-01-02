// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use crate::dockerpool::tests::{FakeDocker, inspected};

fn facts(engine: Engine) -> Facts {
    Facts {
        engine,
        stopped: None,
        passed_over: None,
        elsewhere: None,
        connect: None,
        pool: None,
        identity: Identity::signed_out_of_github(),
        repos: true,
        cluster: cluster::ClusterFacts::default(),
    }
}

fn on_a_pool(runner: Runner, sign_ins: SignIns) -> Facts {
    Facts {
        pool: Some(PoolFacts {
            name: "dev-box".into(),
            runner,
            sign_ins,
            others: None,
            cluster: None,
            paired: true,
        }),
        ..facts(Engine::Ready)
    }
}

fn states(setup: &Setup) -> Vec<StepState> {
    setup.steps.iter().map(|step| step.state).collect()
}

fn answer(facts: &Facts) -> Setup {
    of(Kind::Docker, facts, &Choices::default())
}

fn next(setup: &Setup, id: StepId) -> ActionId {
    setup
        .step(id)
        .and_then(|step| step.next.as_ref())
        .expect("a next action")
        .id
}

fn signed_in() -> SignIns {
    SignIns::Read(vec![("work".into(), Profile::Standing(Standing::SignedIn))])
}

use StepState::{Attention, Current, Done, Later, Skipped};

/// What a test machine has instead of kubectl.
const NO_KUBECTL: &str = "purlis found no kubectl on this machine";

#[test]
fn docker_has_the_five_steps_of_the_ruling_in_order() {
    let names: Vec<_> = Kind::Docker.steps().iter().map(|s| s.name()).collect();
    assert_eq!(
        names,
        [
            "Where chats run",
            "Pool",
            "Sign-ins",
            "Forge sign-in",
            "Try it"
        ]
    );
}

#[test]
fn without_docker_where_needs_attention_and_says_where_to_get_it() {
    let setup = answer(&facts(Engine::Missing));
    assert_eq!(setup.at, Some(StepId::Where));
    assert_eq!(states(&setup), [Attention, Later, Later, Later, Later]);
    assert_eq!(next(&setup, StepId::Where), ActionId::GetDocker);
}

#[test]
fn a_stopped_docker_asks_to_start_it() {
    let setup = answer(&facts(Engine::NotAnswering));
    assert_eq!(states(&setup)[0], Attention);
    assert_eq!(next(&setup, StepId::Where), ActionId::StartDocker);
}

#[test]
fn a_ready_docker_is_recommended_and_nothing_is_chosen_until_the_person_chooses() {
    let setup = answer(&facts(Engine::Ready));
    assert_eq!(states(&setup), [Current, Later, Later, Later, Later]);
    assert_eq!(next(&setup, StepId::Where), ActionId::UseDocker);

    let chose = Choices {
        kind: Some(Kind::Docker),
        ..Choices::default()
    };
    let setup = of(Kind::Docker, &facts(Engine::Ready), &chose);
    assert_eq!(states(&setup), [Done, Current, Later, Later, Later]);
    assert_eq!(next(&setup, StepId::Pool), ActionId::CreatePool);
}

#[test]
fn a_later_step_says_nothing_yet() {
    let setup = answer(&facts(Engine::Ready));
    let later = setup.step(StepId::Identity).unwrap();
    assert!(later.findings.is_empty());
    assert!(later.next.is_none());
}

/// **Pool setup says how many runners on the pool's engine belong to another desktop** (#7192),
/// under the Pool step and still done: it only says it.
#[test]
fn the_pool_step_says_how_many_runners_belong_to_another_desktop_and_stays_done() {
    let mut facts = on_a_pool(Runner::Running, SignIns::Read(Vec::new()));
    facts.pool.as_mut().unwrap().others = Some("2 runners belong to another desktop".to_owned());
    let setup = answer(&facts);
    let step = setup.step(StepId::Pool).unwrap();
    assert_eq!(step.line.as_deref(), Some("dev-box"));
    assert_eq!(step.findings, ["2 runners belong to another desktop"]);
    assert!(step.next.is_none());
    let none = answer(&on_a_pool(Runner::Running, SignIns::Read(Vec::new())));
    assert!(none.step(StepId::Pool).unwrap().findings.is_empty());
}

#[test]
fn a_pool_made_elsewhere_answers_where_and_pool_with_no_choice_stored() {
    let setup = answer(&on_a_pool(Runner::Running, SignIns::Read(Vec::new())));
    assert_eq!(states(&setup), [Done, Done, Current, Later, Later]);
    assert_eq!(
        setup.step(StepId::Pool).unwrap().line.as_deref(),
        Some("dev-box")
    );
    assert_eq!(next(&setup, StepId::Signins), ActionId::ChooseProfiles);
}

#[test]
fn a_runner_removed_by_hand_needs_attention_on_the_pool_step_alone() {
    let setup = answer(&on_a_pool(Runner::Gone, SignIns::NotAsked));
    assert_eq!(states(&setup), [Done, Attention, Later, Later, Later]);
    assert_eq!(next(&setup, StepId::Pool), ActionId::MakeRunnerAgain);
}

#[test]
fn a_pool_with_no_runner_yet_says_so_and_checks_again() {
    let setup = answer(&on_a_pool(Runner::None, SignIns::NotAsked));
    assert_eq!(states(&setup)[1], Attention);
    assert_eq!(next(&setup, StepId::Pool), ActionId::CheckAgain);
}

#[test]
fn a_runner_on_another_docker_says_so() {
    let setup = answer(&on_a_pool(Runner::OnAnotherEngine, SignIns::NotAsked));
    assert_eq!(states(&setup)[1], Attention);
    assert_eq!(next(&setup, StepId::Pool), ActionId::UseOtherDocker);
}

#[test]
fn docker_stopping_affects_where_alone_and_keeps_the_pool_done() {
    let mut stopped = on_a_pool(Runner::NotAsked, SignIns::NotAsked);
    stopped.engine = Engine::NotAnswering;
    let setup = answer(&stopped);
    assert_eq!(states(&setup), [Attention, Done, Later, Later, Later]);
    assert_eq!(setup.at, Some(StepId::Where));
}

#[test]
fn an_asleep_runner_is_not_called_signed_out() {
    let setup = answer(&on_a_pool(Runner::Asleep, SignIns::NotAsked));
    assert_eq!(states(&setup), [Done, Done, Current, Later, Later]);
    assert_eq!(next(&setup, StepId::Signins), ActionId::WakeRunner);
}

#[test]
fn a_signed_out_profile_offers_its_sign_in_and_the_command_for_it() {
    let setup = answer(&on_a_pool(
        Runner::Running,
        SignIns::Read(vec![
            ("work".into(), Profile::Standing(Standing::SignedIn)),
            ("personal".into(), Profile::Standing(Standing::SignedOut)),
        ]),
    ));
    let step = setup.step(StepId::Signins).unwrap();
    assert_eq!(step.state, Current);
    let action = step.next.as_ref().unwrap();
    assert_eq!(action.id, ActionId::SignIn);
    assert_eq!(
        action.command.as_deref(),
        Some("purlis profile sign-in personal --pool dev-box")
    );
}

#[test]
fn a_profile_whose_harness_cannot_say_counts_because_a_chat_on_it_starts() {
    let setup = answer(&on_a_pool(
        Runner::Running,
        SignIns::Read(vec![(
            "work".into(),
            Profile::Standing(Standing::CannotTell),
        )]),
    ));
    let step = setup.step(StepId::Signins).unwrap();
    assert_eq!(step.state, Done);
    assert_eq!(step.findings.len(), 1, "{step:?}");
}

#[test]
fn a_runner_that_could_not_answer_needs_attention_with_something_to_try() {
    let setup = answer(&on_a_pool(
        Runner::Running,
        SignIns::CannotTell("it did not answer in time".into()),
    ));
    assert_eq!(states(&setup)[2], Attention);
    assert_eq!(next(&setup, StepId::Signins), ActionId::CheckAgain);
}

#[test]
fn every_step_a_person_is_on_says_what_to_do_next() {
    let cases = [
        facts(Engine::Missing),
        facts(Engine::NotAnswering),
        facts(Engine::Ready),
        on_a_pool(Runner::None, SignIns::NotAsked),
        on_a_pool(Runner::Gone, SignIns::NotAsked),
        on_a_pool(Runner::OnAnotherEngine, SignIns::NotAsked),
        on_a_pool(Runner::OnlyDraining, SignIns::NotAsked),
        on_a_pool(Runner::Running, SignIns::Tainted("why".into())),
        on_a_pool(Runner::Running, SignIns::Checking("why".into())),
        on_a_pool(Runner::Running, SignIns::NeedsProject),
        Facts {
            identity: Identity::CannotTell,
            ..on_a_pool(Runner::Running, signed_in())
        },
        facts(Engine::Elsewhere),
        Facts {
            identity: Identity::SignedOut {
                host: "bitbucket.org".into(),
                forge: None,
                browser: false,
            },
            ..on_a_pool(Runner::Running, signed_in())
        },
        on_a_pool(Runner::CannotTell("x".into()), SignIns::NotAsked),
        on_a_pool(Runner::Asleep, SignIns::NotAsked),
        on_a_pool(Runner::Running, SignIns::Read(Vec::new())),
        on_a_pool(Runner::Running, signed_in()),
    ];
    for case in cases {
        let setup = answer(&case);
        let at = setup.at.expect("somewhere to be");
        let step = setup.step(at).unwrap();
        assert!(step.next.is_some(), "{case:?} leaves {at:?} with no way on");
        assert!(!step.findings.is_empty(), "{case:?} says nothing on {at:?}");
    }
}

/// Signed in to github.com as octocat, as Settings › Accounts would list it.
fn signed_in_to_github() -> Identity {
    Identity::SignedIn {
        host: "github.com".into(),
        login: "octocat".into(),
    }
}

/// Every word a step shows the person.
fn every_word(step: &Step) -> String {
    let mut words = step.findings.join(" ");
    if let Some(next) = &step.next {
        words.push_str(&format!(" {} {}", next.label, next.does));
    }
    if let Some(see) = &step.see {
        words.push_str(&format!(" {} {}", see.note, see.text));
    }
    words
}

#[test]
fn signing_in_to_the_forge_finishes_its_step_as_the_account_chats_use() {
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = signed_in_to_github();
    let setup = answer(&set);
    assert_eq!(states(&setup), [Done, Done, Done, Done, Current]);
    let step = setup.step(StepId::Identity).unwrap();
    assert_eq!(step.line.as_deref(), Some("octocat on github.com"));
    assert_eq!(step.forge, None, "nothing to sign in to");
    assert_eq!(next(&setup, StepId::Try), ActionId::StartTestChat);
}

#[test]
fn a_signed_out_person_is_offered_sign_in_on_their_forge_and_no_app_or_tool_line() {
    let setup = answer(&on_a_pool(Runner::Running, signed_in()));
    let step = setup.step(StepId::Identity).unwrap();
    assert_eq!(step.state, Current);
    assert_eq!(next(&setup, StepId::Identity), ActionId::SignInToForge);
    assert_eq!(
        step.next.as_ref().map(|next| next.label.as_str()),
        Some("Sign in to github.com")
    );
    assert_eq!(
        step.forge,
        Some(ForgeHost {
            kind: crate::forge::Kind::GitHub,
            host: "github.com".into(),
            browser: true,
        })
    );
    assert_eq!(step.see, None, "no line to add by hand");
    let words = every_word(step);
    for gone in [
        "GitHub App",
        "identity",
        "tool line",
        "vault",
        "never reaches a chat",
    ] {
        assert!(!words.contains(gone), "{gone:?} in {words}");
    }
    assert!(step.skippable, "it never dead-ends: it can be skipped");
}

#[test]
fn a_gitlab_host_is_signed_in_to_as_gitlab() {
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = Identity::SignedOut {
        host: "gitlab.com".into(),
        forge: Some(crate::forge::Kind::GitLab),
        browser: true,
    };
    let setup = answer(&set);
    let forge = setup.step(StepId::Identity).unwrap().forge.clone();
    assert_eq!(
        forge.map(|forge| (forge.kind, forge.host, forge.browser)),
        Some((crate::forge::Kind::GitLab, "gitlab.com".into(), true))
    );
}

/// **A GitHub Enterprise Server with no application pinned takes a token** (#8244): the core
/// refuses a browser sign-in there, so the step never offers one.
#[test]
fn a_host_with_no_application_is_signed_in_to_with_a_token() {
    let github = Some(crate::forge::Kind::GitHub);
    let read = identity_of(&[], &[found("ghe.acme.internal", github)]);
    assert_eq!(
        read,
        Identity::SignedOut {
            host: "ghe.acme.internal".into(),
            forge: github,
            browser: false
        }
    );
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = read;
    let setup = answer(&set);
    let step = setup.step(StepId::Identity).unwrap();
    assert_eq!(step.forge.as_ref().map(|forge| forge.browser), Some(false));
    assert!(
        step.next
            .as_ref()
            .is_some_and(|next| next.does.contains("with a token")),
        "{:?}",
        step.next
    );
    let config = tempfile::tempdir().unwrap();
    assert_eq!(
        identity_in(config.path(), &[found("ghe.acme.internal", github)]),
        Identity::SignedOut {
            host: "ghe.acme.internal".into(),
            forge: github,
            browser: false
        },
        "nothing pinned on this machine either"
    );
}

#[test]
fn repos_only_on_a_host_purlis_knows_no_forge_at_say_what_to_declare_and_check_again() {
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = Identity::SignedOut {
        host: "bitbucket.org".into(),
        forge: None,
        browser: false,
    };
    let setup = answer(&set);
    let step = setup.step(StepId::Identity).unwrap();
    assert!(
        step.findings[0].contains("Settings › Forges"),
        "{:?}",
        step.findings
    );
    assert_eq!(step.forge, None, "nothing purlis can sign in to");
    assert_eq!(next(&setup, StepId::Identity), ActionId::CheckAgain);
}

/// **An accounts file that can't be read is said without its path** (#8244).
#[test]
fn an_accounts_file_that_cannot_be_read_is_cannot_tell_and_never_its_path() {
    let config = tempfile::tempdir().unwrap();
    let file = crate::forge::accounts::path(config.path());
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "not the accounts file").unwrap();
    assert_eq!(identity_in(config.path(), &[]), Identity::CannotTell);
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = identity_in(config.path(), &[]);
    let words = every_word(answer(&set).step(StepId::Identity).unwrap());
    assert!(!words.contains(&*file.to_string_lossy()), "{words}");
}

#[test]
fn accounts_that_cannot_be_read_are_said_and_read_again() {
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = Identity::CannotTell;
    let setup = answer(&set);
    let step = setup.step(StepId::Identity).unwrap();
    assert_eq!(
        step.findings,
        ["purlis couldn't read this machine's forge accounts. Settings › Accounts says why."],
        "said without the file's path"
    );
    assert_eq!(next(&setup, StepId::Identity), ActionId::CheckAgain);
}

#[test]
fn a_skipped_step_moves_on_and_what_is_found_done_wins_over_the_skip() {
    let mut chose = Choices::default();
    chose
        .skipped
        .insert("dev-box".into(), vec![StepId::Identity, StepId::Signins]);
    let setup = of(
        Kind::Docker,
        &on_a_pool(Runner::Running, SignIns::Read(Vec::new())),
        &chose,
    );
    assert_eq!(states(&setup), [Done, Done, Skipped, Skipped, Current]);

    let setup = of(
        Kind::Docker,
        &on_a_pool(Runner::Running, signed_in()),
        &chose,
    );
    assert_eq!(states(&setup), [Done, Done, Done, Skipped, Current]);
}

#[test]
fn a_skip_on_one_pool_says_nothing_of_another() {
    let mut chose = Choices::default();
    chose.skipped.insert("other".into(), vec![StepId::Identity]);
    let setup = of(
        Kind::Docker,
        &on_a_pool(Runner::Running, signed_in()),
        &chose,
    );
    assert_eq!(states(&setup)[3], Current);
}

#[test]
fn the_answer_keeps_the_prototypes_names_as_json() {
    let setup = answer(&on_a_pool(Runner::Running, SignIns::Read(Vec::new())));
    let json = serde_json::to_value(&setup).unwrap();
    assert_eq!(json["kind"], "docker");
    assert_eq!(json["at"], "signins");
    let ids: Vec<_> = json["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].clone())
        .collect();
    assert_eq!(
        ids,
        ["where", "pool", "signins", "identity", "try"].map(serde_json::Value::from)
    );
    assert_eq!(json["steps"][2]["state"], "current");
    assert_eq!(json["steps"][2]["next"]["id"], "choose-profiles");
}

/* ---------- choices ---------- */

#[test]
fn choices_are_kept_and_taken_back() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(read_choices(config.path()).unwrap(), Choices::default());
    choose_kind(config.path(), Kind::Docker).unwrap();
    a_pool_kept(config.path(), "dev-box");
    skip(config.path(), "dev-box", StepId::Identity).unwrap();
    skip(config.path(), "dev-box", StepId::Identity).unwrap();
    let held = read_choices(config.path()).unwrap();
    assert_eq!(held.kind, Some(Kind::Docker));
    assert_eq!(held.skipped["dev-box"], [StepId::Identity]);
    unskip(config.path(), "dev-box", StepId::Identity).unwrap();
    assert!(read_choices(config.path()).unwrap().skipped.is_empty());
}

/// **A setup saved with Agent identity skipped loads with Forge sign-in skipped** (#8244): the
/// step kept its id, so the file an older build wrote reads as it was left.
#[test]
fn a_setup_saved_with_the_identity_step_skipped_loads_with_it_skipped() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    let dir = crate::machine::dir(config.path());
    std::fs::create_dir_all(&dir).unwrap();
    purlis_same_user::PrivateDirectory::open(&dir)
        .and_then(|folder| {
            folder.replace_file(
                CHOICES_FILE,
                br#"{"version": 1, "kind": "docker", "pool": "dev-box", "skipped": {"dev-box": ["identity"]}}"#,
            )
        })
        .unwrap();
    let chose = read_choices(config.path()).expect("an older build's file loads");
    assert_eq!(chose.skipped["dev-box"], [StepId::Identity]);
    let setup = of(
        Kind::Docker,
        &on_a_pool(Runner::Running, signed_in()),
        &chose,
    );
    assert_eq!(setup.step(StepId::Identity).unwrap().state, Skipped);
    assert_eq!(
        try_lines(&of(
            Kind::Docker,
            &on_a_pool(Runner::Running, signed_in()),
            &chose
        ))[2]
            .0,
        Verdict::Skip
    );
}

/// **An account serves a repo on its own server, host and port, never the host alone** (#1850).
#[test]
fn an_account_serves_only_a_repo_on_its_own_host_and_port() {
    use crate::forge::accounts::State::SignedIn;
    let github = Some(crate::forge::Kind::GitHub);
    let on =
        |account: &str, repo: &str| identity_of(&[account_on(account)], &[found(repo, github)]);
    fn account_on(host: &str) -> crate::forge::accounts::ForgeAccount {
        account(host, "sam", SignedIn)
    }
    assert_eq!(
        on("ghe.acme.internal:8443", "ghe.acme.internal:8443"),
        Identity::SignedIn {
            host: "ghe.acme.internal:8443".into(),
            login: "sam".into()
        }
    );
    for (account, repo) in [
        ("ghe.acme.internal", "ghe.acme.internal:8443"),
        ("ghe.acme.internal:8443", "ghe.acme.internal"),
        ("ghe.acme.internal:8443", "ghe.acme.internal:9443"),
    ] {
        assert_eq!(
            on(account, repo),
            Identity::SignedOut {
                host: repo.into(),
                forge: github,
                browser: false
            },
            "an account on {account} never serves a repo on {repo}"
        );
    }
}

#[test]
fn a_pool_this_machine_doesnt_keep_is_never_skipped_on() {
    let config = tempfile::tempdir().unwrap();
    assert!(skip(config.path(), "nowhere", StepId::Identity).is_err());
    assert_eq!(read_choices(config.path()).unwrap(), Choices::default());
}

#[test]
fn a_step_later_ones_need_cannot_be_skipped() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    for step in [StepId::Where, StepId::Pool, StepId::Try] {
        assert!(skip(config.path(), "dev-box", step).is_err(), "{step:?}");
    }
    assert_eq!(read_choices(config.path()).unwrap(), Choices::default());
}

#[test]
fn a_file_purlis_did_not_write_is_refused_and_not_read_as_no_choice() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    skip(config.path(), "dev-box", StepId::Identity).unwrap();
    let path = crate::machine::dir(config.path()).join(CHOICES_FILE);
    let keep_mode = std::fs::metadata(&path).unwrap().permissions();
    std::fs::write(&path, "{\"version\":2}").unwrap();
    std::fs::set_permissions(&path, keep_mode).unwrap();
    assert!(read_choices(config.path()).is_err());
}

#[test]
fn forgetting_a_pool_clears_its_skips_so_a_new_pool_of_its_name_starts_clean() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    a_pool_kept(config.path(), "other");
    skip(config.path(), "dev-box", StepId::Identity).unwrap();
    skip(config.path(), "other", StepId::Identity).unwrap();
    let locked = runners::lock(config.path());
    runners::forget_pool_locked(config.path(), "dev-box", &locked).unwrap();
    drop(locked);
    let held = read_choices(config.path()).unwrap();
    assert!(!held.skipped.contains_key("dev-box"));
    assert!(held.skipped.contains_key("other"));
}

/* ---------- reading ---------- */

/// A `docker` that fails whatever it is asked, as one with no engine behind it does.
fn a_docker_that_does_not_answer(folder: &Path) -> Docker {
    use std::os::unix::fs::PermissionsExt as _;
    let program = folder.join("docker");
    std::fs::write(&program, "#!/bin/sh\necho 'Cannot connect' >&2\nexit 1\n").unwrap();
    std::fs::set_permissions(&program, std::fs::Permissions::from_mode(0o755)).unwrap();
    Docker::at(program).with_settings_in(folder.join("settings"))
}

#[test]
fn read_tells_docker_missing_from_docker_not_answering_from_docker_ready() {
    let config = tempfile::tempdir().unwrap();
    let scripts = tempfile::tempdir().unwrap();
    let silent = a_docker_that_does_not_answer(scripts.path());
    let fake = FakeDocker::new(&inspected());
    let ready = fake.docker();
    let cases = [
        (None, ActionId::GetDocker),
        (Some(&silent), ActionId::StartDocker),
        (Some(&ready), ActionId::UseDocker),
    ];
    for (docker, expected) in cases {
        let here = Here {
            config: config.path(),
            plane: None,
            docker,
            engine: Ok("/var/run/docker.sock".into()),
            kubectl: Err(NO_KUBECTL),
        };
        let setup = read(&here, None).unwrap();
        assert_eq!(next(&setup, StepId::Where), expected);
        assert_eq!(setup.pool, None);
    }
}

/// **What stopped Docker is said in its own words**, and a socket purlis won't use is never called
/// a Docker that isn't running: opening the Docker app would mend nothing.
#[test]
fn read_says_why_docker_is_not_used() {
    let config = tempfile::tempdir().unwrap();
    let scripts = tempfile::tempdir().unwrap();
    let silent = a_docker_that_does_not_answer(scripts.path());
    let where_step = |docker: &Docker, engine: Result<PathBuf, String>| {
        let here = Here {
            config: config.path(),
            plane: None,
            docker: Some(docker),
            engine,
            kubectl: Err(NO_KUBECTL),
        };
        read(&here, None)
            .unwrap()
            .step(StepId::Where)
            .unwrap()
            .clone()
    };
    // Docker ran and failed, whatever the look at its socket said: in the very same words even.
    let words = silent.answers().unwrap_err().0;
    for looked in [Ok("/var/run/docker.sock".into()), Err(words)] {
        let stopped = where_step(&silent, looked);
        assert!(
            stopped.findings[0].contains("isn't answering"),
            "{:?}",
            stopped.findings
        );
        assert_eq!(stopped.findings[1], "Docker said: Cannot connect");
        assert_eq!(stopped.next.unwrap().id, ActionId::StartDocker);
    }
    // purlis ran none: what a run is given can't be made where a file stands in its folder's place.
    let in_the_way = scripts.path().join("a-file");
    std::fs::write(&in_the_way, "").unwrap();
    let not_run = silent.clone().with_settings_in(in_the_way);
    let why = not_run.answers().unwrap_err().0;
    let refused = where_step(&not_run, Ok("/var/run/docker.sock".into()));
    assert_eq!(refused.findings.len(), 1, "{:?}", refused.findings);
    assert!(refused.findings[0].contains(&why), "{:?}", refused.findings);
    assert!(
        !refused.findings[0].contains("isn't answering"),
        "{:?}",
        refused.findings
    );
    assert_eq!(refused.next.unwrap().id, ActionId::CheckAgain);
}

/// **A Docker used in place of the first one there is said, naming both sockets**, before a pool is
/// made on it: on Where, and on Pool where the kind is chosen already. A pool that is made has its
/// own engine, and is told nothing of it.
#[test]
fn a_docker_used_in_place_of_the_first_is_said_before_a_pool_is_made_on_it() {
    let (first, used) = (
        "/var/run/docker.sock",
        "/home/me/.colima/default/docker.sock",
    );
    let facts = Facts {
        passed_over: Some((first.into(), used.into())),
        ..facts(Engine::Ready)
    };
    let chose = Choices {
        kind: Some(Kind::Docker),
        ..Choices::default()
    };
    for (id, choices) in [(StepId::Where, Choices::default()), (StepId::Pool, chose)] {
        let setup = of(Kind::Docker, &facts, &choices);
        let findings = &setup.step(id).unwrap().findings;
        assert_eq!(findings.len(), 2, "{findings:?}");
        assert!(
            findings[1].contains(first) && findings[1].contains(used),
            "{findings:?}"
        );
        // Its path is the one listed, not where it leads, so nothing is said of its folder.
        assert!(!findings[1].contains("folder"), "{findings:?}");
    }
    let made = Facts {
        passed_over: facts.passed_over.clone(),
        ..on_a_pool(Runner::None, SignIns::NotAsked)
    };
    let setup = answer(&made);
    for step in &setup.steps {
        assert!(
            !step.findings.iter().any(|one| one.contains(used)),
            "{step:?}"
        );
    }
}

#[test]
fn read_refuses_a_pool_this_machine_has_not() {
    let config = tempfile::tempdir().unwrap();
    let here = Here {
        config: config.path(),
        plane: None,
        docker: None,
        engine: Err("none".into()),
        kubectl: Err(NO_KUBECTL),
    };
    let why = read(&here, Some("nowhere")).unwrap_err().to_string();
    assert!(why.contains("no pool named nowhere"), "{why}");
}

#[test]
fn read_picks_up_a_choice_made_since_the_last_read() {
    let config = tempfile::tempdir().unwrap();
    let fake = FakeDocker::new(&inspected());
    let docker = fake.docker();
    let here = Here {
        config: config.path(),
        plane: None,
        docker: Some(&docker),
        engine: Ok("/var/run/docker.sock".into()),
        kubectl: Err(NO_KUBECTL),
    };
    assert_eq!(read(&here, None).unwrap().at, Some(StepId::Where));
    choose_kind(config.path(), Kind::Docker).unwrap();
    assert_eq!(read(&here, None).unwrap().at, Some(StepId::Pool));
}

/// One account, on `host`, as the accounts file keeps it.
fn account(
    host: &str,
    login: &str,
    state: crate::forge::accounts::State,
) -> crate::forge::accounts::ForgeAccount {
    crate::forge::accounts::ForgeAccount {
        id: format!("01{login}"),
        kind: crate::forge::Kind::GitHub,
        host: host.into(),
        login: login.into(),
        method: crate::forge::accounts::Method::Device,
        state,
        scopes: None,
        client_id: None,
    }
}

fn found(host: &str, kind: Option<crate::forge::Kind>) -> HostFound {
    HostFound {
        host: host.into(),
        kind,
    }
}

#[test]
fn the_sign_in_read_is_an_account_signed_in_on_a_host_the_repos_are_on() {
    use crate::forge::accounts::State::{SignedIn, SignedOut};
    let github = Some(crate::forge::Kind::GitHub);
    let ghe = account("ghe.acme.internal", "sam-acme", SignedIn);
    let hosts = [
        found("github.com", github),
        found("ghe.acme.internal", github),
    ];
    assert_eq!(
        identity_of(std::slice::from_ref(&ghe), &hosts),
        Identity::SignedIn {
            host: "ghe.acme.internal".into(),
            login: "sam-acme".into()
        }
    );
    assert_eq!(
        identity_of(&[account("github.com", "sam", SignedOut)], &hosts),
        Identity::signed_out_of_github(),
        "an account signed out is not a sign-in"
    );
    assert_eq!(
        identity_of(&[ghe], &[found("github.com", github)]),
        Identity::signed_out_of_github(),
        "an account on another host serves none of these repos"
    );
    assert_eq!(
        identity_of(
            &[],
            &[
                found("bitbucket.org", None),
                found("gitlab.com", Some(crate::forge::Kind::GitLab))
            ]
        ),
        Identity::SignedOut {
            host: "gitlab.com".into(),
            forge: Some(crate::forge::Kind::GitLab),
            browser: true
        },
        "a host purlis knows a forge at comes first"
    );
}

#[test]
fn with_no_repo_on_a_forge_any_account_signed_in_counts() {
    use crate::forge::accounts::State::SignedIn;
    assert_eq!(identity_of(&[], &[]), Identity::signed_out_of_github());
    assert_eq!(
        identity_of(&[account("gitlab.com", "sam", SignedIn)], &[]),
        Identity::SignedIn {
            host: "gitlab.com".into(),
            login: "sam".into()
        }
    );
}

/// **The step reads the accounts as Settings › Accounts lists them** (#8244): an account signed
/// in with a token is a sign-in, and once its keychain item is gone it is not.
#[test]
fn the_step_reads_this_machine_s_forge_accounts_as_settings_does() {
    use crate::forge::accounts::{self, Pasted};
    use crate::forge::route::HostScope;
    use crate::forge::transport::Transport as Wire;
    use std::sync::Arc;

    let config = tempfile::tempdir().unwrap();
    assert_eq!(
        identity_in(config.path(), &[]),
        Identity::signed_out_of_github()
    );
    let keyring = accounts::keyring_at(config.path());
    let recording = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/forge_contract/accounts/github/token_check.json");
    let recorded = Arc::new(
        crate::forge::recorded::Recorded::parse(&std::fs::read_to_string(recording).unwrap())
            .unwrap(),
    );
    let reach = |_: &crate::forge::Forge,
                 _: Arc<dyn crate::forge::http::TokenSource>|
     -> Result<Arc<dyn Wire>, crate::forge::ForgeError> {
        Ok(recorded.clone() as Arc<dyn Wire>)
    };
    let signed = accounts::sign_in_with_token(
        &HostScope::for_a_test(),
        config.path(),
        keyring.as_ref(),
        &reach,
        crate::forge::Kind::GitHub,
        "github.example.com",
        Pasted::new("kept-for-pool-setup".to_string()),
    )
    .unwrap();
    let hosts = [found(
        "github.example.com",
        Some(crate::forge::Kind::GitHub),
    )];
    assert_eq!(
        identity_in(config.path(), &hosts),
        Identity::SignedIn {
            host: "github.example.com".into(),
            login: signed.login.clone()
        }
    );
    keyring
        .delete(&accounts::service(&signed), "token")
        .unwrap();
    assert_eq!(
        identity_in(config.path(), &hosts),
        Identity::SignedOut {
            host: "github.example.com".into(),
            forge: Some(crate::forge::Kind::GitHub),
            browser: false
        },
        "an account whose keychain item is gone is signed out, as Settings lists it"
    );
}

#[test]
fn a_docker_elsewhere_is_said_and_its_runner_is_not_asked_about() {
    let mut there = on_a_pool(Runner::NotAsked, SignIns::NotAsked);
    there.engine = Engine::Elsewhere;
    let setup = answer(&there);
    assert_eq!(states(&setup), [Attention, Done, Later, Later, Later]);
    assert_eq!(next(&setup, StepId::Where), ActionId::UseLocalDocker);
}

#[test]
fn a_docker_that_answers_and_is_not_on_this_machine_reads_as_elsewhere() {
    let config = tempfile::tempdir().unwrap();
    let fake = FakeDocker::new(&inspected());
    let docker = fake.docker();
    let here = Here {
        config: config.path(),
        plane: None,
        docker: Some(&docker),
        engine: Err("tcp://user:secret@host".into()),
        kubectl: Err(NO_KUBECTL),
    };
    let setup = read(&here, None).unwrap();
    assert_eq!(next(&setup, StepId::Where), ActionId::UseLocalDocker);
    let said = serde_json::to_string(&setup).unwrap();
    assert!(!said.contains("secret"), "{said}");
}

#[test]
fn a_tainted_pool_needs_attention_and_offers_a_new_runner() {
    let setup = answer(&on_a_pool(Runner::Running, SignIns::Tainted("why".into())));
    assert_eq!(states(&setup)[2], Attention);
    assert_eq!(next(&setup, StepId::Signins), ActionId::RemovePool);
}

/// A new runner is not what helps there: the check ends by itself (#10845).
#[test]
fn a_pool_whose_lost_start_is_being_checked_says_so_and_offers_another_look() {
    let why = "purlis is checking what chat 7's start did";
    let setup = answer(&on_a_pool(Runner::Running, SignIns::Checking(why.into())));
    assert_eq!(states(&setup)[2], Attention);
    assert_eq!(setup.step(StepId::Signins).unwrap().findings, [why]);
    assert_eq!(next(&setup, StepId::Signins), ActionId::CheckAgain);
}

#[test]
fn a_profile_being_fetched_says_so_and_a_chat_can_start() {
    let setup = answer(&on_a_pool(
        Runner::Running,
        SignIns::Read(vec![("work".into(), Profile::Standing(Standing::Fetching))]),
    ));
    let step = setup.step(StepId::Signins).unwrap();
    assert_eq!(step.state, Done);
    assert!(step.findings[0].contains("fetching"), "{step:?}");
}

#[test]
fn a_skip_does_not_hide_what_needs_attention() {
    let mut chose = Choices::default();
    chose
        .skipped
        .insert("dev-box".into(), vec![StepId::Signins]);
    let setup = of(
        Kind::Docker,
        &on_a_pool(Runner::Running, SignIns::Tainted("why".into())),
        &chose,
    );
    assert_eq!(states(&setup)[2], Attention);
    assert_eq!(next(&setup, StepId::Signins), ActionId::RemovePool);
}

#[test]
fn coming_back_finds_the_name_given_before_the_pool_is_made() {
    let config = tempfile::tempdir().unwrap();
    let here = Here {
        config: config.path(),
        plane: None,
        docker: None,
        engine: Err("none".into()),
        kubectl: Err(NO_KUBECTL),
    };
    let found = resumed(&here).unwrap();
    assert_eq!((found.setup.pool, found.name), (None, None));

    choose_name(config.path(), Some("dev-box")).unwrap();
    let found = resumed(&here).unwrap();
    assert_eq!(found.setup.pool, None, "not made yet");
    assert_eq!(found.name.as_deref(), Some("dev-box"));
}

#[test]
fn a_name_typed_never_picks_a_pool_and_the_pool_made_is_gone_on_with() {
    use crate::runners::Set;
    let config = tempfile::tempdir().unwrap();
    let here = Here {
        config: config.path(),
        plane: None,
        docker: None,
        engine: Err("none".into()),
        kubectl: Err(NO_KUBECTL),
    };
    runners::record_pool(
        config.path(),
        &crate::runners::tests::pool("dev-box", Set::default()),
    )
    .unwrap();

    choose_name(config.path(), Some("dev-box")).unwrap();
    assert_eq!(
        resumed(&here).unwrap().setup.pool,
        None,
        "typed, not chosen"
    );

    choose_pool(config.path(), "dev-box").unwrap();
    let found = resumed(&here).unwrap();
    assert_eq!(found.setup.pool.as_deref(), Some("dev-box"));
    assert_eq!(found.name, None);

    let locked = runners::lock(config.path());
    runners::forget_pool_locked(config.path(), "dev-box", &locked).unwrap();
    drop(locked);
    assert_eq!(read_choices(config.path()).unwrap().pool, None);
}

#[test]
fn a_pool_this_machine_has_not_cant_be_gone_on_with() {
    let config = tempfile::tempdir().unwrap();
    assert!(choose_pool(config.path(), "nowhere").is_err());
}

#[test]
fn without_docker_the_next_action_names_the_official_page() {
    let setup = answer(&facts(Engine::Missing));
    let next = setup.step(StepId::Where).unwrap().next.as_ref().unwrap();
    assert!(
        next.url
            .as_deref()
            .unwrap()
            .starts_with("https://docs.docker.com/"),
        "{next:?}"
    );
}

#[test]
fn a_name_no_pool_could_have_is_refused_and_not_kept() {
    let config = tempfile::tempdir().unwrap();
    assert!(choose_name(config.path(), Some(&"x".repeat(70_000))).is_err());
    assert_eq!(read_choices(config.path()).unwrap().name, None);
}

fn a_pool_kept(config: &Path, name: &str) {
    runners::record_pool(
        config,
        &crate::runners::tests::pool(name, runners::Set::default()),
    )
    .unwrap();
}

fn here(config: &Path) -> Here<'_> {
    Here {
        config,
        plane: None,
        docker: None,
        engine: Err("no engine here".to_owned()),
        kubectl: Err(NO_KUBECTL),
    }
}

#[test]
fn a_pool_made_by_hand_under_the_name_typed_is_noticed() {
    let config = tempfile::tempdir().unwrap();
    choose_name(config.path(), Some("dev-box")).unwrap();
    a_pool_kept(config.path(), "dev-box");
    let found = resumed(&here(config.path())).unwrap();
    assert_eq!(found.setup.pool.as_deref(), Some("dev-box"));
    assert!(found.noticed);
}

#[test]
fn a_name_typed_never_picks_a_pool_that_was_there_before_it() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    choose_name(config.path(), Some("dev-box")).unwrap();
    let found = resumed(&here(config.path())).unwrap();
    assert_eq!(found.setup.pool, None);
    assert!(!found.noticed);
    assert_eq!(found.setup.others, ["dev-box"]);
}

#[test]
fn a_pool_this_setup_went_on_with_is_not_a_notice() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    choose_pool(config.path(), "dev-box").unwrap();
    let found = resumed(&here(config.path())).unwrap();
    assert_eq!(found.setup.pool.as_deref(), Some("dev-box"));
    assert!(!found.noticed);
    assert!(found.setup.others.is_empty());
}

#[test]
fn a_removed_pool_s_name_doesn_t_pick_the_next_pool_of_that_name() {
    let config = tempfile::tempdir().unwrap();
    choose_name(config.path(), Some("dev-box")).unwrap();
    a_pool_kept(config.path(), "dev-box");
    forget_pool_locked(config.path(), "dev-box").unwrap();
    let chose = read_choices(config.path()).unwrap();
    assert_eq!(chose.name, None);
    assert!(!chose.name_free);
}

#[test]
fn signing_in_by_hand_is_the_command_the_step_shows() {
    let setup = answer(&on_a_pool(
        Runner::Running,
        SignIns::Read(vec![
            ("work".into(), Profile::Standing(Standing::SignedIn)),
            ("oss".into(), Profile::Standing(Standing::SignedOut)),
        ]),
    ));
    let see = setup
        .step(StepId::Signins)
        .and_then(|step| step.see.clone())
        .expect("commands");
    assert_eq!(see.text, "purlis profile sign-in oss --pool dev-box");
}

/// **#4718**: a pool with no profiles yet shows the line that records one, to fill in.
#[test]
fn a_pool_with_no_profiles_yet_shows_how_to_record_one_by_hand() {
    let setup = answer(&on_a_pool(Runner::Running, SignIns::Read(Vec::new())));
    let see = setup
        .step(StepId::Signins)
        .and_then(|step| step.see.clone())
        .expect("commands");
    assert_eq!(see.text, "purlis pool add-profile dev-box PROFILE");
}

#[test]
fn where_says_how_it_asks_and_that_it_only_reads() {
    let setup = answer(&facts(Engine::Ready));
    let see = setup
        .step(StepId::Where)
        .and_then(|step| step.see.clone())
        .expect("commands");
    assert_eq!(see.text, "docker version");
    assert!(see.note.contains("only reads"));
}

fn tried_on(pool: &str) -> Choices {
    let mut chose = Choices::default();
    chose.tried.insert(pool.into(), 1);
    chose
}

fn try_lines(setup: &Setup) -> Vec<(Verdict, String)> {
    setup
        .step(StepId::Try)
        .expect("Try it")
        .checks
        .iter()
        .map(|check| (check.verdict, check.title.clone()))
        .collect()
}

#[test]
fn setup_ends_only_once_a_real_chat_has_started_on_the_pool() {
    let facts = on_a_pool(Runner::Running, signed_in());
    let before = of(Kind::Docker, &facts, &Choices::default());
    assert_ne!(before.step(StepId::Try).unwrap().state, Done);
    let after = of(Kind::Docker, &facts, &tried_on("dev-box"));
    assert_eq!(after.step(StepId::Try).unwrap().state, Done);
    assert_eq!(
        try_lines(&after)[0],
        (Verdict::Ok, "A chat started on dev-box".into())
    );
}

#[test]
fn a_chat_tried_on_another_pool_proves_nothing_here() {
    let facts = on_a_pool(Runner::Running, signed_in());
    let setup = of(Kind::Docker, &facts, &tried_on("other"));
    assert_ne!(setup.step(StepId::Try).unwrap().state, Done);
}

#[test]
fn a_skipped_step_is_a_check_not_made_and_never_reads_as_done() {
    let facts = on_a_pool(Runner::Running, signed_in());
    let mut chose = tried_on("dev-box");
    chose
        .skipped
        .insert("dev-box".into(), vec![StepId::Identity]);
    let lines = try_lines(&of(Kind::Docker, &facts, &chose));
    assert_eq!(
        lines[2],
        (Verdict::Skip, "Forge sign-in was skipped".into())
    );
    assert!(lines.iter().all(|(verdict, _)| *verdict != Verdict::Todo));
}

#[test]
fn a_forge_sign_in_is_a_check_that_passed_and_none_is_not() {
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = signed_in_to_github();
    let lines = try_lines(&of(Kind::Docker, &set, &tried_on("dev-box")));
    assert_eq!(
        lines[2],
        (
            Verdict::Ok,
            "You're signed in to your forge: octocat on github.com".into()
        )
    );
    let unset = try_lines(&of(
        Kind::Docker,
        &on_a_pool(Runner::Running, signed_in()),
        &tried_on("dev-box"),
    ));
    assert_ne!(unset[2].0, Verdict::Ok);
}

/// #8288: a chat on a pool forwards gh and git push to the person's sign-in (#8734), so the
/// signed-in line says so, and that Try it checks both there; never a token connection.
#[test]
fn a_forge_sign_in_says_a_chat_on_a_pool_uses_it_and_try_it_checks_it() {
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = signed_in_to_github();
    let setup = of(Kind::Docker, &set, &tried_on("dev-box"));
    let more = setup.step(StepId::Try).expect("Try it").checks[2]
        .more
        .clone()
        .expect("what the line says beside it");
    assert_eq!(
        more,
        "In a chat on a pool, gh and git push use your sign-in. Try it checks both on the pool's \
         runner."
    );
}

/// #8288: where this desktop is not paired with the pool's runner, its chats keep the runner's
/// token connection, so the signed-in line still passes and says nothing of the pool's chats:
/// Try it's forge lines say the runner uses its own token connection.
#[test]
fn a_forge_sign_in_says_nothing_of_a_pools_chats_where_its_runner_is_not_paired() {
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = signed_in_to_github();
    set.pool.as_mut().expect("a pool").paired = false;
    let setup = of(Kind::Docker, &set, &tried_on("dev-box"));
    let identity = &setup.step(StepId::Try).expect("Try it").checks[2];
    assert_eq!(identity.verdict, Verdict::Ok);
    assert_eq!(identity.more, None, "{identity:?}");
}

#[test]
fn with_no_repo_gh_and_git_push_are_skipped_and_the_end_reads_works_except_for_this() {
    // C on #4469: nothing to check them against, so a check not made, never one passed.
    let mut set = on_a_pool(Runner::Running, signed_in());
    set.identity = signed_in_to_github();
    set.repos = false;
    let lines = try_lines(&of(Kind::Docker, &set, &tried_on("dev-box")));
    assert_eq!(
        lines[2],
        (
            Verdict::Skip,
            "gh and git push weren't checked: this project has no repo yet".into()
        )
    );
}

#[test]
fn the_profiles_signed_in_are_said_by_name() {
    let facts = on_a_pool(Runner::Running, signed_in());
    let lines = try_lines(&of(Kind::Docker, &facts, &tried_on("dev-box")));
    assert_eq!(lines[1], (Verdict::Ok, "work signed in".into()));
}

#[test]
fn a_proof_is_kept_for_a_pool_kept_and_goes_with_the_pool() {
    let config = tempfile::tempdir().unwrap();
    assert!(tried(config.path(), "dev-box", 7).is_err(), "no such pool");
    a_pool_kept(config.path(), "dev-box");
    tried(config.path(), "dev-box", 7).unwrap();
    assert_eq!(
        read_choices(config.path()).unwrap().tried.get("dev-box"),
        Some(&7)
    );
    forget_pool_locked(config.path(), "dev-box").unwrap();
    assert!(read_choices(config.path()).unwrap().tried.is_empty());
}

#[test]
fn only_a_runner_asleep_is_offered_to_be_woken() {
    let asleep = answer(&on_a_pool(Runner::Asleep, SignIns::NotAsked));
    assert_eq!(next(&asleep, StepId::Signins), ActionId::WakeRunner);
    let unread = answer(&on_a_pool(Runner::Running, SignIns::NotAsked));
    assert_eq!(next(&unread, StepId::Signins), ActionId::CheckAgain);
}

#[test]
fn a_pool_whose_person_is_not_signed_in_to_a_forge_is_offered_as_setup_not_finished() {
    assert_eq!(
        in_the_picker_by(&Identity::signed_out_of_github()),
        InThePicker::NotFinished(NO_IDENTITY_IN_THE_PICKER.into())
    );
    assert_eq!(
        in_the_picker_by(&Identity::CannotTell),
        InThePicker::NotFinished(NO_IDENTITY_IN_THE_PICKER.into())
    );
    assert_eq!(
        in_the_picker_by(&signed_in_to_github()),
        InThePicker::Offered
    );
}

#[test]
fn a_docker_pool_with_no_runner_that_starts_chats_is_not_offered_and_one_not_kept_is() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    let names = ["team".to_owned(), "dev-box".to_owned()];
    assert_eq!(
        in_the_picker(config.path(), &names),
        vec![
            ("team".to_owned(), InThePicker::Offered),
            (
                "dev-box".to_owned(),
                InThePicker::NotOffered(CANNOT_START_IN_THE_PICKER.into())
            ),
        ],
        "a pool not kept here is offered; a Docker pool kept with no runner is not"
    );
}

/// **A pool whose host doctor found short of Landlock 6 isn't offered, and the picker says why**
/// (#7084): no chat starts there, so none is tried, and the person reads the host's kernel and
/// the release it needs before Start.
#[test]
fn a_pool_whose_host_kernel_is_short_is_not_offered_and_says_why() {
    let config = tempfile::tempdir().unwrap();
    let remote = crate::runners::tests::remote_on("old-kernel-box");
    let route = remote.route.spelled();
    runners::record_pool(
        config.path(),
        &crate::runners::tests::pool("builds", runners::Set::default()).on(Some(remote)),
    )
    .unwrap();
    doctoring::note(
        &route,
        &Err(crate::sshroute::connect::Finding::KernelShort {
            host: "old-kernel-box".into(),
            short: crate::dockerpool::kernel::Short {
                release: Some("6.8.0-45-generic".into()),
                ubuntu_24_04: true,
            },
        }),
    );
    assert_eq!(
        in_the_picker(config.path(), &["builds".to_owned()]),
        vec![(
            "builds".to_owned(),
            InThePicker::NotOffered(
                "old-kernel-box runs Linux 6.8.0-45-generic, and purlis's sandbox needs Linux \
                 6.12 or later, so no chat on this pool will start. `purlis pool doctor` \
                 says how to update it."
                    .into()
            )
        )]
    );
    // A release new enough that lacks Landlock is told to turn it on, not to update.
    doctoring::note(
        &route,
        &Err(crate::sshroute::connect::Finding::KernelShort {
            host: "old-kernel-box".into(),
            short: crate::dockerpool::kernel::Short {
                release: Some("6.14.0-29-generic".into()),
                ubuntu_24_04: true,
            },
        }),
    );
    assert_eq!(
        in_the_picker(config.path(), &["builds".to_owned()]),
        vec![(
            "builds".to_owned(),
            InThePicker::NotOffered(
                "old-kernel-box's kernel doesn't have Landlock turned on, so no chat on this \
                 pool will start. `purlis pool doctor` says how to turn it on."
                    .into()
            )
        )]
    );
    // Once doctor finds the host as it should be, the pool stands as its runner does.
    doctoring::note(&route, &Ok(doctoring::Passed::every()));
    assert_eq!(
        in_the_picker(config.path(), &["builds".to_owned()]),
        vec![(
            "builds".to_owned(),
            InThePicker::NotOffered(CANNOT_START_IN_THE_PICKER.into())
        )]
    );
}

/// A setup that ended on Try it, on pool `name`, as Pool setup leaves it.
fn a_setup_finished_on(config: &Path, name: &str) {
    a_pool_kept(config, name);
    choose_kind(config, Kind::Docker).unwrap();
    choose_pool(config, name).unwrap();
    tried(config, name, 1).unwrap();
}

#[test]
fn adding_a_pool_after_a_finished_setup_starts_a_new_one_with_nothing_filled_in() {
    let config = tempfile::tempdir().unwrap();
    a_setup_finished_on(config.path(), "dev-box");

    start_adding(config.path()).unwrap();

    let found = resumed(&here(config.path())).unwrap();
    assert_eq!((found.setup.pool, found.name), (None, None));
    assert!(!found.noticed);
    assert_eq!(found.setup.others, ["dev-box"]);
    assert_eq!(
        read_choices(config.path()).unwrap().kind,
        None,
        "Where is asked again"
    );
}

#[test]
fn a_finished_pool_keeps_its_proof_and_skips_when_a_new_setup_starts() {
    let config = tempfile::tempdir().unwrap();
    a_setup_finished_on(config.path(), "dev-box");
    skip(config.path(), "dev-box", StepId::Identity).unwrap();

    start_adding(config.path()).unwrap();

    let chose = read_choices(config.path()).unwrap();
    assert_eq!(chose.tried.get("dev-box"), Some(&1));
    assert_eq!(chose.skipped.get("dev-box"), Some(&vec![StepId::Identity]));
}

#[test]
fn adding_a_pool_while_another_setup_is_unfinished_starts_a_new_one_at_the_first_step() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    choose_kind(config.path(), Kind::Docker).unwrap();
    choose_pool(config.path(), "dev-box").unwrap();

    start_adding(config.path()).unwrap();

    let found = resumed(&here(config.path())).unwrap();
    assert_eq!((found.setup.pool, found.name), (None, None));
    assert_eq!(found.setup.at, Some(StepId::Where));
    assert_eq!(found.setup.others, ["dev-box"], "the pool stays");
}

#[test]
fn a_pool_whose_setup_was_left_unfinished_is_offered_to_finish_beside_a_new_setup() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    choose_pool(config.path(), "dev-box").unwrap();
    start_adding(config.path()).unwrap();
    a_setup_finished_on(config.path(), "builds");

    start_adding(config.path()).unwrap();

    assert_eq!(
        unfinished(config.path()).unwrap(),
        BTreeSet::from(["dev-box".to_owned()])
    );
}

#[test]
fn adding_a_pool_with_only_a_name_typed_starts_a_new_one_with_no_name() {
    let config = tempfile::tempdir().unwrap();
    choose_name(config.path(), Some("dev-box")).unwrap();

    start_adding(config.path()).unwrap();

    assert_eq!(resumed(&here(config.path())).unwrap().name, None);
}

#[test]
fn adding_a_pool_with_only_docker_chosen_starts_at_where() {
    let config = tempfile::tempdir().unwrap();
    choose_kind(config.path(), Kind::Docker).unwrap();

    start_adding(config.path()).unwrap();

    assert_eq!(read_choices(config.path()).unwrap().kind, None);
}

#[test]
fn adding_a_pool_says_the_half_typed_setup_it_dropped() {
    let config = tempfile::tempdir().unwrap();
    choose_kind(config.path(), Kind::Docker).unwrap();
    choose_name(config.path(), Some("builds")).unwrap();

    let left = start_adding(config.path()).unwrap();

    assert_eq!(
        left,
        Some(Left {
            pool: None,
            name: Some("builds".to_owned()),
            kind: Some(Kind::Docker),
        })
    );
}

#[test]
fn adding_a_pool_says_a_setup_dropped_with_only_its_kind_chosen() {
    let config = tempfile::tempdir().unwrap();
    choose_kind(config.path(), Kind::RemoteDocker).unwrap();

    let left = start_adding(config.path()).unwrap().expect("a setup");

    assert_eq!(
        (left.pool, left.name, left.kind),
        (None, None, Some(Kind::RemoteDocker))
    );
}

#[test]
fn adding_a_pool_says_a_setup_dropped_with_only_its_name_typed() {
    let config = tempfile::tempdir().unwrap();
    choose_name(config.path(), Some("builds")).unwrap();

    let left = start_adding(config.path()).unwrap();

    assert_eq!(
        left,
        Some(Left {
            pool: None,
            name: Some("builds".to_owned()),
            kind: None,
        })
    );
}

#[test]
fn adding_a_pool_names_the_pool_whose_setup_it_replaced() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    choose_pool(config.path(), "dev-box").unwrap();

    let left = start_adding(config.path()).unwrap().expect("a setup");

    assert_eq!(left.pool.as_deref(), Some("dev-box"));
}

#[test]
fn adding_a_pool_with_nothing_chosen_replaced_nothing() {
    let config = tempfile::tempdir().unwrap();

    assert_eq!(start_adding(config.path()).unwrap(), None);
    // Nor does a second Add, once the first dropped what there was.
    choose_name(config.path(), Some("builds")).unwrap();
    start_adding(config.path()).unwrap();
    assert_eq!(start_adding(config.path()).unwrap(), None);
}

/// Who is told is one for the process, and other tests keep proofs too, so this counts only its
/// own calls' thread.
#[test]
fn the_window_is_told_as_a_pool_gains_its_proof_and_not_again() {
    thread_local! {
        static TOLD: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    }
    telling_of_tried(Box::new(|| TOLD.with(|told| told.set(told.get() + 1))));
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    choose_pool(config.path(), "dev-box").unwrap();

    chat_started_on(config.path(), "gone", 6).unwrap();
    assert_eq!(TOLD.with(std::cell::Cell::get), 0, "no pool gained one");
    chat_started_on(config.path(), "dev-box", 7).unwrap();
    assert_eq!(TOLD.with(std::cell::Cell::get), 1);
    chat_started_on(config.path(), "dev-box", 8).unwrap();
    assert_eq!(TOLD.with(std::cell::Cell::get), 1, "it had its proof");
    tried(config.path(), "dev-box", 9).unwrap();
    assert_eq!(
        TOLD.with(std::cell::Cell::get),
        2,
        "Try it says so each time"
    );
}

#[test]
fn a_pool_that_has_started_a_chat_counts_as_tried() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "dev-box");
    choose_pool(config.path(), "dev-box").unwrap();

    chat_started_on(config.path(), "dev-box", 7).unwrap();

    assert_eq!(
        read_choices(config.path()).unwrap().tried.get("dev-box"),
        Some(&7)
    );
    assert!(unfinished(config.path()).unwrap().is_empty());
}

#[test]
fn a_chat_started_on_a_pool_already_tried_writes_nothing() {
    let config = tempfile::tempdir().unwrap();
    a_setup_finished_on(config.path(), "dev-box");
    let file = crate::machine::dir(config.path()).join(CHOICES_FILE);
    let before = std::fs::read(&file).unwrap();

    chat_started_on(config.path(), "dev-box", 9).unwrap();

    assert_eq!(std::fs::read(&file).unwrap(), before);
}

#[test]
fn a_chat_started_on_a_pool_this_machine_does_not_keep_records_nothing() {
    let config = tempfile::tempdir().unwrap();

    chat_started_on(config.path(), "gone", 9).unwrap();

    assert!(read_choices(config.path()).unwrap().tried.is_empty());
}

#[test]
fn a_chat_started_on_a_pool_already_tried_waits_on_no_lock() {
    let config = tempfile::tempdir().unwrap();
    a_setup_finished_on(config.path(), "dev-box");
    // An add or an update holds the pools' lock for minutes; a chat's start never waits on it.
    let _held = runners::lock(config.path());
    let (said, heard) = std::sync::mpsc::channel();
    let path = config.path().to_owned();
    std::thread::spawn(move || said.send(chat_started_on(&path, "dev-box", 9)));

    let answer = heard.recv_timeout(std::time::Duration::from_secs(10));

    assert!(matches!(answer, Ok(Ok(()))), "{answer:?}");
}

/// The one draft's file, as it is on disk.
pub(super) fn the_draft_on_file(config: &Path) -> serde_json::Value {
    let folder = crate::machine::dir(config).join("pool-drafts");
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(files.len(), 1, "{files:?}");
    serde_json::from_str(&std::fs::read_to_string(files.remove(0)).unwrap()).unwrap()
}

/// `pool-setup.json` as a purlis before #9925 left it: a Docker setup that made `pool` and never
/// tried it, and no `tried_from_chats`.
fn an_older_setup_on_file(config: &Path, pool: &str) {
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .unwrap()
        .replace_file(
            CHOICES_FILE,
            serde_json::json!({"version": 1, "kind": "docker", "pool": pool})
                .to_string()
                .as_bytes(),
        )
        .unwrap();
}

#[test]
fn pools_kept_before_chats_counted_as_tried_are_counted_tried_once_but_the_one_being_set_up() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "docker-local");
    a_pool_kept(config.path(), "dev-box");
    an_older_setup_on_file(config.path(), "dev-box");

    assert_eq!(
        unfinished(config.path()).unwrap(),
        BTreeSet::from(["dev-box".to_owned()]),
        "docker-local ran chats before purlis counted them"
    );
    a_pool_kept(config.path(), "builds");
    assert_eq!(
        unfinished(config.path()).unwrap(),
        BTreeSet::from(["builds".to_owned(), "dev-box".to_owned()]),
        "a pool kept since is counted by its own chats"
    );
}

#[test]
fn a_new_setup_keeps_the_pool_it_left_unfinished_while_older_pools_are_counted_tried() {
    let config = tempfile::tempdir().unwrap();
    a_pool_kept(config.path(), "docker-local");
    a_pool_kept(config.path(), "dev-box");
    an_older_setup_on_file(config.path(), "dev-box");

    start_adding(config.path()).unwrap();

    assert_eq!(
        unfinished(config.path()).unwrap(),
        BTreeSet::from(["dev-box".to_owned()])
    );
}

#[test]
fn a_pool_on_this_machine_says_its_runner_is_on_this_machine() {
    let setup = of(Kind::Docker, &facts(Engine::Ready), &Choices::default());
    assert_eq!(setup.machine, this_machine());
}

#[test]
fn a_new_pool_is_recommended_a_name_no_pool_has() {
    let config = tempfile::tempdir().unwrap();
    assert_eq!(resumed(&here(config.path())).unwrap().recommended, "docker");

    a_pool_kept(config.path(), "docker");
    a_pool_kept(config.path(), "docker-2");
    let recommended = resumed(&here(config.path())).unwrap().recommended;
    assert_eq!(recommended, "docker-3");
    assert!(runners::usable_pool_name(&recommended).is_ok());
}

/// **A pool on another machine whose engine was trusted again** (#6270): its runner is on the
/// engine trusted before, so the Pool step offers to make it again on this one, never to switch
/// Docker back.
#[test]
fn a_runner_on_the_engine_trusted_before_is_made_again_on_the_one_trusted_now() {
    let facts = Facts {
        connect: Some(connecting::Connecting {
            route: Some("ssh://me@build-box".into()),
            trusted: Some(crate::sshroute::Pin {
                host_key: crate::sshroute::HostKey::parse(
                    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
                )
                .unwrap(),
                engine: crate::sshroute::EnginePin::Docker("NEW:ENGINE".into()),
            }),
            ..connecting::Connecting::default()
        }),
        ..on_a_pool(Runner::OnAnotherEngine, SignIns::NotAsked)
    };
    let setup = of(Kind::RemoteDocker, &facts, &Choices::default());
    let pool = setup.step(StepId::Pool).unwrap();
    assert_eq!(pool.state, Attention);
    assert_eq!(pool.next.as_ref().unwrap().id, ActionId::MakeRunnerAgain);
    assert!(
        pool.findings[0].contains("on another engine"),
        "{:?}",
        pool.findings
    );
}

mod the_plugin_folder_typed {
    use super::super::*;

    #[test]
    fn its_own_placeholder_is_expanded_under_the_home() {
        let home = Path::new("/Users/sam");
        assert_eq!(
            plugin_folder_typed(" ~/google-cloud-sdk/bin ", Some(home)).unwrap(),
            Path::new("/Users/sam/google-cloud-sdk/bin")
        );
    }

    #[test]
    fn an_absolute_folder_is_taken_as_typed() {
        assert_eq!(
            plugin_folder_typed("/opt/tools/bin", None).unwrap(),
            Path::new("/opt/tools/bin")
        );
    }

    #[test]
    fn a_variable_or_a_shortcut_nobody_expands_is_refused() {
        let home = Path::new("/Users/sam");
        for typed in [
            "$HOME",
            "$HOME/bin",
            "${HOME}/bin",
            "$(pwd)/bin",
            "`pwd`",
            "~sam/bin",
            "~",
        ] {
            assert!(plugin_folder_typed(typed, Some(home)).is_err(), "{typed}");
        }
    }

    #[test]
    fn the_home_folder_itself_is_no_plugin_folder() {
        let home = Path::new("/Users/sam");
        assert!(plugin_folder_typed("/Users/sam", Some(home)).is_err());
        assert!(plugin_folder_typed("~/", Some(home)).is_err());
    }

    #[test]
    fn going_up_through_dot_dot_is_refused() {
        let home = Path::new("/Users/sam");
        for typed in ["~/..", "~/bin/../..", "/Users/sam/../sam"] {
            assert!(plugin_folder_typed(typed, Some(home)).is_err(), "{typed}");
        }
    }

    #[test]
    fn a_tilde_with_no_home_is_refused_not_guessed() {
        assert!(plugin_folder_typed("~/bin", None).is_err());
    }

    #[test]
    fn the_typed_folder_is_kept_expanded_where_it_exists() {
        let home = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(home.path().join("sdk/bin")).unwrap();
        let config = tempfile::tempdir().unwrap();
        choose_plugin_folder_typed(config.path(), "~/sdk/bin", Some(home.path())).unwrap();
        assert_eq!(
            read_choices(config.path()).unwrap().plugin_dir,
            Some(home.path().join("sdk/bin"))
        );
    }

    #[test]
    fn a_new_setup_forgets_a_kubeconfig_or_plugin_folder_alone() {
        let config = tempfile::tempdir().unwrap();
        write_choices(
            config.path(),
            Choices {
                plugin_dir: Some(PathBuf::from("/opt/tools/bin")),
                ..Choices::default()
            },
        )
        .unwrap();
        start_adding(config.path()).unwrap();
        assert_eq!(read_choices(config.path()).unwrap().plugin_dir, None);
    }
}

/// **What doctor last found of a pool's machine is told in a word, never its own words**
/// (#7865): those name the host, which `purlis report diagnostics` must not hold.
#[test]
fn a_pools_last_check_is_told_by_its_findings_cause_word_or_passed() {
    let remote = crate::runners::tests::remote_on("last-word-box");
    let route = remote.route.spelled();
    let pool = crate::runners::tests::pool("builds", runners::Set::default()).on(Some(remote));
    let here = crate::runners::tests::pool("here-box", runners::Set::default());
    assert_eq!(doctoring::last_found_of(&pool), None, "no check ran yet");

    doctoring::note(
        &route,
        &Err(crate::sshroute::connect::Finding::NoAnswer {
            host: "last-word-box".into(),
            port: 22,
        }),
    );
    let found = doctoring::last_found_of(&pool);
    doctoring::note(&route, &Ok(doctoring::Passed::every()));
    let passed = doctoring::last_found_of(&pool);
    doctoring::forget(&route);

    assert_eq!((found, passed), (Some("no-answer"), Some("passed")));
    assert_eq!(
        doctoring::last_found_of(&here),
        None,
        "a pool on this machine"
    );
}

/// Every runner counts as one a chat ran on without the sandbox then, a new one too, so removing
/// the pool helps nothing (#10845).
#[test]
fn a_pool_whose_marks_cannot_be_read_is_not_offered_a_new_runner() {
    let config = tempfile::tempdir().unwrap();
    assert!(untrusted(config.path(), "dev-box").is_none(), "none marked");
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
        .unwrap()
        .replace_file("runners-unsandboxed.json", b"not json")
        .unwrap();
    let kept = untrusted(config.path(), "dev-box");
    assert!(matches!(kept, Some(SignIns::Checking(_))), "{kept:?}");
}
