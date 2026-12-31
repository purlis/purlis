// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Pool setup, on the draft it keeps its answers in.

use super::*;
use drafts::Draft;

fn config() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn a_pool_kept(config: &Path, name: &str) {
    let pool = crate::runners::tests::pool(name, runners::Set::default());
    runners::record_pool(config, &pool).unwrap();
}

/// `pool-setup.json` as an older purlis left it.
fn older_file(config: &Path, held: &serde_json::Value) {
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .unwrap()
        .replace_file(CHOICES_FILE, held.to_string().as_bytes())
        .unwrap();
}

fn drafts_of(config: &Path) -> Vec<Draft> {
    let found = drafts::all(config);
    assert!(found.not_read.is_empty(), "{:?}", found.not_read);
    found.drafts
}

fn an_image() -> String {
    format!("{}@sha256:{}", install::OPERATOR_REPOSITORY, "d".repeat(64))
}

/// A machine trusted over TLS, on purlis's own copies of the files its Docker context named.
fn a_machine_on_copies(config: &Path) -> (Chosen, PathBuf) {
    let docker = tempfile::tempdir().unwrap();
    let file = |name: &str, holds: &str| {
        let path = docker.path().join(name);
        std::fs::write(&path, holds).unwrap();
        path
    };
    let named = crate::tlsroute::Files {
        ca: file("ca.pem", "the CA"),
        cert: file("cert.pem", "the certificate"),
        key: crate::tlsroute::KeyFrom::File(file("key.pem", "the key")),
    };
    let kept = crate::dockercontext::keep_tls(config, &named, "lab.example").unwrap();
    let folder = kept.ca.parent().unwrap().to_path_buf();
    let machine = Chosen {
        route: "tcp://lab.example:2376".into(),
        identity: None,
        trusted: None,
        tls: Some(kept),
        trusted_tls: None,
        docker_context: Some("lab".into()),
        owned: false,
    };
    (machine, folder)
}

/* ---------- one draft ---------- */

#[test]
fn a_whole_setup_is_kept_in_one_draft_and_none_of_it_beside_what_pools_proved() {
    let config = config();
    choose_cluster(config.path(), "team").unwrap();
    choose_name(config.path(), Some("builds")).unwrap();
    choose_operator_image(config.path(), Some(&an_image())).unwrap();
    admin::asked(config.path(), None, 7).unwrap();

    let [draft] = &drafts_of(config.path())[..] else {
        panic!("one draft")
    };
    assert_eq!(draft.place, Some(Kind::Cluster));
    assert_eq!(draft.cluster.context.as_deref(), Some("team"));
    assert_eq!(draft.name.as_deref(), Some("builds"));
    assert!(draft.admin.is_some());
    let old = crate::machine::dir(config.path()).join(CHOICES_FILE);
    assert!(
        !old.exists(),
        "nothing was proved, so nothing is kept there"
    );
}

#[test]
fn forgetting_what_was_never_kept_makes_no_draft() {
    let config = config();
    forget_machine(config.path()).unwrap();
    admin::forget(config.path()).unwrap();
    declined::forget_kept(config.path()).unwrap();
    choose_operator_image(config.path(), None).unwrap();
    assert!(drafts_of(config.path()).is_empty());
}

#[test]
fn a_function_given_the_draft_shown_refuses_it_once_its_answer_moved() {
    let config = config();
    choose_name(config.path(), Some("builds")).unwrap();
    let shown = drafts::current(config.path()).unwrap();
    choose_name(config.path(), Some("theirs")).unwrap();

    let refused = choose_name((config.path(), shown.clone()), Some("mine"));
    assert!(refused.is_err());
    choose_kind((config.path(), shown), Kind::Docker).expect("another answer");
    let refused = choose_name((config.path(), None), Some("mine"));
    assert!(refused.is_err(), "none was shown, and one is there");

    let kept = read_choices(config.path()).unwrap();
    assert_eq!(kept.name.as_deref(), Some("theirs"));
    assert_eq!(kept.kind, Some(Kind::Docker));
}

/// An add on Docker holds the pools' lock for up to an hour.
#[test]
fn every_choice_is_kept_while_the_pools_lock_is_held() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    let _held = runners::lock(config.path());
    let (said, heard) = std::sync::mpsc::channel();
    let path = config.path().to_owned();
    std::thread::spawn(move || {
        choose_name(&path, Some("builds")).unwrap();
        choose_cluster(&path, "team").unwrap();
        choose_machine(&path, Some("ssh://me@build-box"), None).unwrap();
        choose_pool(&path, "dev-box").unwrap();
        start_adding(&path).unwrap();
        said.send(()).unwrap();
    });
    heard
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("no choice waits on the pools' lock");
}

/* ---------- Add a pool, and discarding ---------- */

#[test]
fn add_a_pool_carries_the_machine_the_wait_and_the_operators_image_and_discard_clears_them() {
    let config = config();
    choose_cluster(config.path(), "team").unwrap();
    admin::asked(config.path(), None, 7).unwrap();
    choose_operator_image(config.path(), Some(&an_image())).unwrap();
    choose_machine(config.path(), Some("ssh://me@build-box"), None).unwrap();
    choose_name(config.path(), Some("builds")).unwrap();
    let before = drafts_of(config.path()).remove(0);

    let left = start_adding(config.path()).unwrap().expect("one was left");

    assert_eq!(left.name.as_deref(), Some("builds"));
    let [draft] = &drafts_of(config.path())[..] else {
        panic!("one draft, in the old one's place")
    };
    assert_ne!(draft.id(), before.id());
    assert_eq!((draft.place, &draft.name), (None, &None));
    assert_eq!(draft.cluster.context, None);
    assert_eq!(draft.cluster.image, Some(an_image()));
    assert_eq!(draft.machine, before.machine);
    assert_eq!(draft.admin, before.admin);

    drafts::discard(config.path(), draft).unwrap();
    let kept = read_choices(config.path()).unwrap();
    let none = Choices {
        tried_from_chats: kept.tried_from_chats,
        ..Choices::default()
    };
    assert_eq!(kept, none);
}

#[test]
fn discarding_removes_the_copied_tls_files_of_its_machine() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    let draft = drafts::start(config.path(), |draft| {
        draft.machine = Some(machine);
        Ok(())
    })
    .unwrap();
    assert!(folder.join("key.pem").exists());
    drafts::discard(config.path(), &draft).unwrap();
    assert!(!folder.exists());
}

#[test]
fn copies_another_draft_names_stay_and_add_a_pool_keeps_those_it_carries() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    let with = |machine: Chosen| {
        drafts::start(config.path(), |draft| {
            draft.place = Some(Kind::RemoteDocker);
            draft.machine = Some(machine);
            Ok(())
        })
        .unwrap()
    };
    let (first, _second) = (with(machine.clone()), with(machine));
    drafts::discard(config.path(), &first).unwrap();
    assert!(folder.join("key.pem").exists(), "the second runs on them");
    start_adding(config.path()).unwrap();
    assert!(folder.join("key.pem").exists(), "carried into the new one");
}

#[test]
fn files_that_are_not_purlis_own_copies_are_never_removed() {
    let config = config();
    let own = tempfile::tempdir().unwrap();
    let ca = own.path().join("ca.pem");
    std::fs::write(&ca, "the CA").unwrap();
    let (mut machine, _) = a_machine_on_copies(config.path());
    machine.tls = Some(crate::tlsroute::Files {
        cert: ca.clone(),
        key: crate::tlsroute::KeyFrom::File(ca.clone()),
        ca: ca.clone(),
    });
    let draft = drafts::start(config.path(), |draft| {
        draft.machine = Some(machine);
        Ok(())
    })
    .unwrap();
    drafts::discard(config.path(), &draft).unwrap();
    assert!(ca.exists());
}

/// A machine alone in the old file is what a replaced setup left: no draft, and no trust.
#[test]
fn a_machine_alone_in_an_older_file_leaves_no_trust_behind() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    older_file(
        config.path(),
        &serde_json::json!({
            "version": 1,
            "operator_image": an_image(),
            "connect": {
                "route": machine.route,
                "tls": runners::tls_to_row(machine.tls.as_ref().unwrap()),
                "dockerContext": "lab",
            },
        }),
    );

    assert!(drafts_of(config.path()).is_empty());

    assert!(!folder.exists(), "its copied files are gone");
    let kept = std::fs::read_to_string(crate::machine::dir(config.path()).join(CHOICES_FILE));
    let kept = kept.unwrap();
    assert!(
        !kept.contains("lab.example") && !kept.contains("sha256"),
        "{kept}"
    );
}

/* ---------- a pool the setup had made ---------- */

/// The setup made its pool, and the upgrade ends it: the pool's own row is where it is finished.
#[test]
fn a_pool_an_older_setup_made_is_finished_from_its_row_with_its_skips_and_its_proof() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    a_pool_kept(config.path(), "proved");
    older_file(
        config.path(),
        &serde_json::json!({
            "version": 1, "kind": "docker", "pool": "dev-box",
            "skipped": {"dev-box": ["identity"], "proved": ["signins"]},
            "tried": {"proved": 5}, "tried_from_chats": 4,
        }),
    );
    assert!(drafts_of(config.path()).is_empty());

    let untried = |of: &[&str]| of.iter().map(|one| (*one).to_owned()).collect();
    let expected: BTreeSet<String> = untried(&["dev-box"]);
    assert_eq!(unfinished(config.path()).unwrap(), expected);
    let here = Here {
        config: config.path(),
        plane: None,
        docker: None,
        engine: Err("no engine here".to_owned()),
        kubectl: Err("no kubectl here"),
    };
    let setup = read(&here, Some("dev-box")).unwrap();
    assert_eq!(
        (setup.pool.as_deref(), setup.kind),
        (Some("dev-box"), Kind::Docker)
    );
    let identity = setup.step(StepId::Identity).unwrap();
    assert_eq!(identity.state, StepState::Skipped);

    // Gone on with, and finished by its first chat.
    choose_pool(config.path(), "dev-box").unwrap();
    assert_eq!(
        resumed(&here).unwrap().setup.pool.as_deref(),
        Some("dev-box")
    );
    chat_started_on(config.path(), "dev-box", 9).unwrap();
    assert!(unfinished(config.path()).unwrap().is_empty());
    let kept = read_choices(config.path()).unwrap();
    assert_eq!((kept.tried["proved"], kept.tried["dev-box"]), (5, 9));
    assert_eq!(kept.skipped["proved"], [StepId::Signins]);
}

#[test]
fn a_draft_that_cannot_be_read_costs_no_pool_its_skips_or_its_proof() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    skip(config.path(), "dev-box", StepId::Identity).unwrap();
    choose_name(config.path(), Some("builds")).unwrap();
    let id = drafts_of(config.path())[0].id().to_string();
    purlis_same_user::PrivateDirectory::open(
        &crate::machine::dir(config.path()).join("pool-drafts"),
    )
    .unwrap()
    .replace_file(&format!("{id}.json"), b"{")
    .unwrap();

    tried(config.path(), "dev-box", 9).unwrap();
    assert!(unfinished(config.path()).unwrap().is_empty());
    let proved = proved::read(config.path()).unwrap();
    assert_eq!(proved.skipped["dev-box"], [StepId::Identity]);
    assert!(
        read_choices(config.path()).is_err(),
        "the draft itself is never read as none"
    );
}

#[test]
fn a_pool_removed_is_forgotten_by_the_draft_that_made_it() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    choose_kind(config.path(), Kind::Docker).unwrap();
    choose_pool(config.path(), "dev-box").unwrap();
    let locked = runners::lock(config.path());
    runners::forget_pool_locked(config.path(), "dev-box", &locked).unwrap();
    drop(locked);
    assert_eq!(drafts_of(config.path())[0].pool, None);
}

/* ---------- work ---------- */

#[test]
fn work_says_it_is_under_way_and_a_setup_with_no_draft_yet_has_one_by_then() {
    let config = config();
    let none = read_choices(config.path()).unwrap();
    let adding = (drafts::WorkKind::AddPool, None);
    let kind = under_way(config.path(), &none, adding, |_| {
        drafts_of(config.path())[0].work()[0].kind
    });
    assert_eq!(kind.unwrap(), drafts::WorkKind::AddPool);
    assert_eq!(drafts_of(config.path())[0].work(), []);
}

#[test]
fn a_refusal_of_a_draft_discarded_during_the_add_brings_none_back() {
    let config = config();
    choose_kind(config.path(), Kind::Docker).unwrap();
    let draft = drafts::current(config.path()).unwrap().unwrap();
    drafts::discard(config.path(), &draft).unwrap();
    let why = Refused::Other("no room".into());
    declined::keep_unless_kept((config.path(), Some(draft)), "builds", "", &why);
    assert!(drafts_of(config.path()).is_empty());
}

/// What stops the drafts from being written stops no proof from going with its pool.
#[test]
fn a_pool_removed_leaves_no_proof_to_the_next_of_its_name() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    skip(config.path(), "dev-box", StepId::Identity).unwrap();
    tried(config.path(), "dev-box", 9).unwrap();
    choose_name(config.path(), Some("dev-box")).unwrap();
    // Every name a write of the draft would go through is taken.
    let id = drafts_of(config.path())[0].id().to_string();
    let drafts = crate::machine::dir(config.path()).join("pool-drafts");
    for n in 0..=64 {
        let part = format!(".{id}.json.{}.{n}.part", std::process::id());
        std::fs::write(drafts.join(part), "").unwrap();
    }

    let forgotten = forget_pool_locked(config.path(), "dev-box");

    assert!(forgotten.is_err(), "the draft could not be written");
    let proved = proved::read(config.path()).unwrap();
    assert!(proved.tried.is_empty() && proved.skipped.is_empty());
}
