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

fn here(config: &Path) -> Here<'_> {
    Here {
        config,
        plane: None,
        docker: None,
        engine: Err("no engine here".to_owned()),
        kubectl: Err("no kubectl here"),
    }
}

/// Damages the one draft there is, and answers its file.
fn damage_the_draft(config: &Path) -> PathBuf {
    let name = format!("{}.json", drafts_of(config)[0].id());
    let folder = crate::machine::dir(config).join("pool-drafts");
    purlis_same_user::PrivateDirectory::open(&folder)
        .unwrap()
        .replace_file(&name, b"{")
        .unwrap();
    folder.join(name)
}

fn an_image() -> String {
    format!("{}@sha256:{}", install::OPERATOR_REPOSITORY, "d".repeat(64))
}

/// Sets when `path` was last written, a link itself and not what it names.
fn written(path: &Path, at: std::time::SystemTime) {
    use rustix::fs::{AtFlags, CWD, Timespec, Timestamps, utimensat};
    let since = at.duration_since(std::time::UNIX_EPOCH).unwrap();
    let at = Timespec {
        tv_sec: since.as_secs().try_into().unwrap(),
        tv_nsec: 0,
    };
    let times = Timestamps {
        last_access: at,
        last_modification: at,
    };
    utimensat(CWD, path, &times, AtFlags::SYMLINK_NOFOLLOW).unwrap();
}

fn two_days_old(path: &Path) {
    let day = std::time::Duration::from_secs(24 * 60 * 60);
    written(path, std::time::SystemTime::now() - 2 * day);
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
    two_days_old(&folder);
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
    let shown = drafts::current(config.path());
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
    let here = here(config.path());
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
    damage_the_draft(config.path());

    tried(config.path(), "dev-box", 9).unwrap();
    assert!(unfinished(config.path()).unwrap().is_empty());
    let proved = proved::read(config.path()).unwrap();
    assert_eq!(proved.skipped["dev-box"], [StepId::Identity]);
}

/// One draft that can't be read is named, and the person starts another beside it.
#[test]
fn a_draft_that_cannot_be_read_is_named_and_another_is_started_beside_it() {
    let config = config();
    choose_name(config.path(), Some("builds")).unwrap();
    let damaged = damage_the_draft(config.path());

    let found = resumed(&here(config.path())).unwrap();
    let named: Vec<_> = found.not_read.iter().map(|one| one.path.clone()).collect();
    assert_eq!(named, std::slice::from_ref(&damaged));
    assert_eq!((found.name, found.draft), (None, None));

    start_adding(config.path()).unwrap();
    choose_name(config.path(), Some("second")).unwrap();
    let found = resumed(&here(config.path())).unwrap();
    assert_eq!(found.name.as_deref(), Some("second"));
    assert_eq!(found.not_read.len(), 1, "and it is named still");
    assert_eq!(std::fs::read_to_string(damaged).unwrap(), "{");
}

#[test]
fn a_draft_goes_once_its_pool_is_made_and_pool_setup_stays_on_the_pool() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    choose_kind(config.path(), Kind::Docker).unwrap();
    choose_pool(config.path(), "dev-box").unwrap();
    assert!(drafts_of(config.path()).is_empty());
    let found = resumed(&here(config.path())).unwrap();
    assert_eq!(found.setup.pool.as_deref(), Some("dev-box"));

    let left = start_adding(config.path()).unwrap().expect("one was left");
    assert_eq!(
        (left.pool.as_deref(), left.kind),
        (Some("dev-box"), Some(Kind::Docker))
    );
    assert_eq!(resumed(&here(config.path())).unwrap().setup.pool, None);
}

/// An older purlis removes a pool without a word to this file.
#[test]
fn pool_setup_on_a_pool_that_is_gone_is_on_none_nor_on_the_next_of_its_name() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    choose_pool(config.path(), "dev-box").unwrap();
    std::fs::remove_file(crate::machine::dir(config.path()).join("runners.json")).unwrap();
    assert_eq!(resumed(&here(config.path())).unwrap().setup.pool, None);

    a_pool_kept(config.path(), "dev-box");
    let found = resumed(&here(config.path())).unwrap();
    assert_eq!(found.setup.pool, None);
    assert_eq!(found.setup.others, ["dev-box"]);
}

#[test]
fn a_pool_removed_is_forgotten_by_the_setup_that_made_it() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    choose_kind(config.path(), Kind::Docker).unwrap();
    choose_pool(config.path(), "dev-box").unwrap();
    let locked = runners::lock(config.path());
    runners::forget_pool_locked(config.path(), "dev-box", &locked).unwrap();
    drop(locked);
    assert_eq!(read_choices(config.path()).unwrap().pool, None);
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
    let draft = drafts::current(config.path()).unwrap();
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

/// The older of two drafts stays, and shows nothing of itself in the new pool's setup.
#[test]
fn add_a_pool_beside_an_older_draft_starts_with_none_of_its_answers() {
    let config = config();
    let named = |name: &str| {
        drafts::start(config.path(), |draft| {
            draft.name = Some(name.into());
            draft.place = Some(Kind::Cluster);
            Ok(())
        })
        .unwrap()
    };
    let older = named("older");
    named("newer");

    let left = start_adding(config.path()).unwrap().expect("one was left");

    assert_eq!(left.name.as_deref(), Some("newer"));
    let found = resumed(&here(config.path())).unwrap();
    assert_eq!(found.name, None);
    assert_eq!(read_choices(config.path()).unwrap().kind, None);
    assert_ne!(found.draft.as_deref(), Some(older.id().as_str()));
    assert!(drafts_of(config.path()).contains(&older));
}

/// Trust and create keeps the pin before its add, and takes it back where the add fails. It can't
/// take it back from a draft started meanwhile.
#[test]
fn add_a_pool_while_one_is_added_carries_its_machine_and_not_what_that_add_keeps_of_it() {
    let config = config();
    let (machine, _) = a_machine_on_copies(config.path());
    let trusted = Chosen {
        trusted_tls: Some(crate::tlsroute::Pin {
            ca: crate::tlsroute::Fingerprint::of_der(b"ca"),
            engine: "ENGINE".into(),
        }),
        owned: true,
        ..machine.clone()
    };
    a_draft_on(config.path(), trusted.clone());
    let choices = read_choices(config.path()).unwrap();
    let adding = (drafts::WorkKind::AddPool, None);
    under_way(config.path(), &choices, adding, |_| {
        start_adding(config.path()).unwrap();
    })
    .unwrap();
    assert_eq!(read_choices(config.path()).unwrap().connect, Some(machine));

    // With none under way it is the person's own trust, and is carried.
    let other = self::config();
    a_draft_on(other.path(), trusted.clone());
    start_adding(other.path()).unwrap();
    assert_eq!(read_choices(other.path()).unwrap().connect, Some(trusted));
}

/* ---------- the copies of a machine's TLS files ---------- */

fn a_draft_on(config: &Path, machine: Chosen) -> Draft {
    drafts::start(config, |draft| {
        draft.place = Some(Kind::RemoteDocker);
        draft.machine = Some(machine);
        Ok(())
    })
    .unwrap()
}

/// `machine` with every file of it in `folder`.
fn on_files_in(machine: &Chosen, folder: &Path) -> Chosen {
    Chosen {
        tls: Some(crate::tlsroute::Files {
            ca: folder.join("ca.pem"),
            cert: folder.join("cert.pem"),
            key: crate::tlsroute::KeyFrom::File(folder.join("key.pem")),
        }),
        ..machine.clone()
    }
}

#[test]
fn a_draft_that_names_a_folder_above_the_copies_costs_nothing_there() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    let kept = crate::dockercontext::kept_tls_dir(config.path());
    let odd = kept.join("not-a-copy");
    std::fs::create_dir(&odd).unwrap();
    std::fs::create_dir(kept.join("A".repeat(32))).unwrap();
    std::fs::write(kept.join("b".repeat(32)), "a file").unwrap();
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("ca.pem"), "theirs").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(outside.path(), kept.join("c".repeat(32))).unwrap();
    // Old enough to go, all of them.
    for name in ["not-a-copy".into(), "A".repeat(32), "b".repeat(32)] {
        two_days_old(&kept.join(name));
    }
    #[cfg(unix)]
    two_days_old(&kept.join("c".repeat(32)));
    choose_operator_image(config.path(), Some(&an_image())).unwrap();
    let home = crate::machine::dir(config.path());

    for named in [
        kept.join(".."),
        kept.join("."),
        kept.join("c".repeat(32)),
        odd.clone(),
        kept.clone(),
    ] {
        let draft = a_draft_on(config.path(), on_files_in(&machine, &named));
        drafts::discard(config.path(), &draft).unwrap();
        assert!(home.join("pool-drafts").is_dir(), "{}", named.display());
        assert!(odd.is_dir(), "{}", named.display());
    }

    assert_eq!(drafts_of(config.path()).len(), 1, "the other draft stands");
    assert!(outside.path().join("ca.pem").exists());
    assert!(kept.join("A".repeat(32)).is_dir());
    assert!(kept.join("b".repeat(32)).is_file());
    #[cfg(unix)]
    assert!(kept.join("c".repeat(32)).is_symlink());
    assert!(!folder.exists(), "and a copy nothing names went");
}

/// A machine or a kind chosen in place of the one trusted.
#[test]
fn copies_go_once_another_machine_or_kind_is_chosen() {
    for change in [
        (|config| choose_machine(config, Some("ssh://me@build-box"), None))
            as fn(&Path) -> Result<(), Refused>,
        |config| choose_kind(config, Kind::Docker),
    ] {
        let config = config();
        let (machine, folder) = a_machine_on_copies(config.path());
        a_draft_on(config.path(), machine);
        change(config.path()).unwrap();
        assert!(!folder.exists());
    }
}

/// purlis closed after it kept the copies and before anything named them.
#[test]
fn copies_nothing_ever_named_go_with_the_next_sweep() {
    let config = config();
    let (_, folder) = a_machine_on_copies(config.path());
    choose_name(config.path(), Some("builds")).unwrap();
    start_adding(config.path()).unwrap();
    assert!(!folder.exists());
}

#[test]
fn copies_stay_while_a_draft_cannot_be_read_or_a_pool_is_being_changed() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    choose_name(config.path(), Some("builds")).unwrap();
    let damaged = damage_the_draft(config.path());
    let draft = a_draft_on(config.path(), machine.clone());
    drafts::discard(config.path(), &draft).unwrap();
    assert!(folder.exists(), "the damaged one may name them");

    std::fs::remove_file(damaged).unwrap();
    let draft = a_draft_on(config.path(), machine);
    let held = runners::lock(config.path());
    drafts::discard(config.path(), &draft).unwrap();
    assert!(folder.exists(), "a pool may be made on them");
    drop(held);
    drafts::copies::sweep(config.path());
    assert!(!folder.exists());
}

/// An older purlis that adds a pool runs on copies nothing names yet, and marks no work.
#[test]
fn copies_kept_in_the_last_day_stay_and_go_once_they_are_older() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    let hour = std::time::Duration::from_secs(60 * 60);
    let now = std::time::SystemTime::now();
    for fresh in [now - hour, now - 23 * hour, now + 48 * hour] {
        written(&folder, fresh);
        let draft = a_draft_on(config.path(), machine.clone());
        drafts::discard(config.path(), &draft).unwrap();
        assert!(folder.join("key.pem").exists());
    }

    written(&folder, now - 25 * hour);
    resumed(&here(config.path())).unwrap();
    assert!(!folder.exists(), "they go with a later look at Pool setup");
}

/// Both locks it takes: a pool or a draft may be written while one of them can't be had.
#[test]
fn copies_stay_where_a_lock_cannot_be_had() {
    for lock in [crate::machine::RUNNERS_LOCK, "pool-drafts.lock"] {
        let config = config();
        let (_, folder) = a_machine_on_copies(config.path());
        // Made by the first one to take it.
        drop(drafts::lock(config.path()));
        let file = crate::machine::charterd(config.path()).join(lock);
        let _ = std::fs::remove_file(&file);
        std::fs::create_dir(&file).unwrap();
        drafts::copies::sweep(config.path());
        assert!(folder.exists(), "{lock}");
        std::fs::remove_dir(&file).unwrap();
        drafts::copies::sweep(config.path());
        assert!(!folder.exists(), "{lock}");
    }
}

#[test]
fn copies_a_pool_runs_on_stay() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    let remote = crate::tlsroute::Remote {
        route: crate::tlsroute::Route::parse(&machine.route).unwrap(),
        files: machine.tls.clone().unwrap(),
        pin: crate::tlsroute::Pin {
            ca: crate::tlsroute::Fingerprint::of_der(b"the CA"),
            engine: "ENGINE".into(),
        },
    };
    let pool = crate::runners::tests::pool("lab", runners::Set::default())
        .on_engine(Some(runners::RemoteEngine::Tls(remote)));
    runners::record_pool(config.path(), &pool).unwrap();
    let draft = a_draft_on(config.path(), machine);
    drafts::discard(config.path(), &draft).unwrap();
    assert!(folder.join("key.pem").exists());
}

/// Both on a draft and on none, as `purlis pool add` is.
#[test]
fn a_draft_discarded_while_its_machine_is_contacted_leaves_the_copies_until_that_ends() {
    let config = config();
    let (machine, folder) = a_machine_on_copies(config.path());
    let draft = a_draft_on(config.path(), machine.clone());
    drafts::under_way(
        config.path(),
        &draft,
        drafts::WorkKind::Trust,
        None,
        |draft| {
            drafts::discard(config.path(), draft).unwrap();
            assert!(folder.join("key.pem").exists(), "it is read still");
        },
    )
    .unwrap();
    assert!(!folder.exists());

    let (_, folder) = a_machine_on_copies(config.path());
    let draft = a_draft_on(config.path(), machine);
    drafts::contacting(config.path(), || {
        drafts::discard(config.path(), &draft).unwrap();
        assert!(folder.join("key.pem").exists());
    })
    .unwrap();
    assert!(!folder.exists());
}

/* ---------- a press that ends after another draft was started ---------- */

/// Add a pool, and the first answers of its draft, while the first one's work runs.
fn another_started_meanwhile(config: &Path) -> Draft {
    start_adding(config).unwrap();
    choose_name(config, Some("second")).unwrap();
    choose_machine(config, Some("ssh://me@second-box"), None).unwrap();
    drafts_of(config).pop().unwrap()
}

#[test]
fn a_pool_made_late_changes_nothing_of_a_draft_started_since() {
    let config = config();
    a_pool_kept(config.path(), "first");
    choose_kind(config.path(), Kind::Docker).unwrap();
    let choices = read_choices(config.path()).unwrap();
    let adding = (drafts::WorkKind::AddPool, None);
    let second = under_way(config.path(), &choices, adding, |on| {
        let second = another_started_meanwhile(config.path());
        choose_pool(on, "first").unwrap();
        second
    })
    .unwrap();

    assert_eq!(drafts_of(config.path()), [second]);
    assert_eq!(read_choices(config.path()).unwrap().pool, None);
}

#[test]
fn a_draft_beside_another_goes_alone_as_its_pool_is_made() {
    let config = config();
    a_pool_kept(config.path(), "first");
    let start = || drafts::start(config.path(), |_| Ok(())).unwrap();
    let (first, second) = (start(), start());
    go_on_with(config.path(), Some(first.id().as_str()), "first").unwrap();
    assert_eq!(drafts_of(config.path()), [second]);
    assert_eq!(read_choices(config.path()).unwrap().pool, None);
    // Gone by now, and the pool stands: nothing to say.
    go_on_with(config.path(), Some(first.id().as_str()), "first").unwrap();
}

#[test]
fn a_trust_or_a_refusal_that_ends_late_is_in_no_draft_started_since() {
    let config = config();
    choose_machine(config.path(), Some("ssh://me@build-box"), None).unwrap();
    let choices = read_choices(config.path()).unwrap();
    let before = choices.connect.clone().unwrap();
    let remote = crate::runners::Remote {
        route: crate::sshroute::Route::parse("ssh://me@build-box/var/run/docker.sock").unwrap(),
        pin: crate::sshroute::Pin {
            host_key: crate::sshroute::HostKey::parse(
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
            )
            .unwrap(),
            engine: crate::sshroute::EnginePin::Docker("NEW:ENGINE".into()),
        },
    };
    let why = Refused::Other("no room".into());
    let adding = (drafts::WorkKind::AddPool, None);
    let second = under_way(config.path(), &choices, adding, |on| {
        let second = another_started_meanwhile(config.path());
        assert!(trusted(on.clone(), &remote).is_err());
        assert!(restore_machine(on.clone(), &before).is_err());
        declined::keep_unless_kept(on, "first", "ssh://me@build-box", &why);
        second
    })
    .unwrap();
    assert_eq!(drafts_of(config.path()), [second]);
}

/// Does `press`, and starts another draft at the first thing it asks of Docker, which waits for it.
fn with_another_started_meanwhile<T: Send + std::fmt::Debug>(
    stand: &doctoring::tests::Stand,
    config: &Path,
    press: impl FnOnce() -> T + Send,
) -> (T, Draft) {
    stand.set("waits", "");
    std::thread::scope(|scope| {
        let pressed = scope.spawn(press);
        while !stand.has("asked") && !pressed.is_finished() {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        let second = drafts::start(config, |draft| {
            draft.name = Some("second".into());
            Ok(())
        })
        .unwrap();
        stand.set("go", "");
        let answer = pressed.join().unwrap();
        assert!(stand.has("asked"), "Docker was asked nothing: {answer:?}");
        (answer, second)
    })
}

/// A machine whose Docker answers over TLS on this one, its address and its files in a draft.
fn a_machine_that_answers(config: &Path) -> (std::sync::Arc<crate::tlsroute::tests::Pki>, Chosen) {
    let pki = std::sync::Arc::new(crate::tlsroute::tests::Pki::out_of_chats_reach());
    let answers = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let route = format!("tcp://localhost:{}", answers.local_addr().unwrap().port());
    choose_machine(config, Some(&route), None).unwrap();
    choose_tls_files(config, Some(pki.files("client"))).unwrap();
    let chosen = read_choices(config).unwrap().connect.unwrap();
    let served = pki.clone();
    std::thread::spawn(move || {
        // Once: each press meets the machine once.
        let (tcp, _) = answers.accept().unwrap();
        crate::tlsroute::tests::serve(&served, "server", "ca", tcp);
    });
    (pki, chosen)
}

/// The engine of [`a_machine_that_answers`], and the pool asked for there.
fn a_stand() -> doctoring::tests::Stand {
    let stand = doctoring::tests::Stand::new();
    stand.set(
        "info",
        r#"{"ID":"ENGINE","OSType":"linux","Architecture":"x86_64","KernelVersion":"6.14.0-29-generic","OperatingSystem":"Ubuntu 24.04.3 LTS"}"#,
    );
    stand.set("no-room", "");
    stand
}

fn a_pool_asked_for() -> asked::Asked {
    asked::Asked {
        name: "lab".into(),
        image: format!("ghcr.io/purlis/purlis-runner@sha256:{}", "0".repeat(64)),
        ..Default::default()
    }
}

/// The draft Pool setup is on, as a window names it in a press.
fn on_the_one_shown(config: &Path) -> On<'_> {
    let shown = drafts::current(config).unwrap();
    On::named(config, Some(shown.id().as_str())).unwrap()
}

#[test]
fn a_machine_trusted_late_is_trusted_in_the_draft_it_was_pressed_in() {
    crate::unsteered!();
    let config = config();
    let (pki, chosen) = a_machine_that_answers(config.path());
    let (stand, on) = (a_stand(), on_the_one_shown(config.path()));
    let (docker, ca) = (stand.docker(), pki.fingerprint("ca").spelled());
    let (answer, second) = with_another_started_meanwhile(&stand, config.path(), || {
        connecting::trust_chosen(on, &docker, &chosen, &ca)
    });
    answer.unwrap().unwrap();
    let [first, last] = &drafts_of(config.path())[..] else {
        panic!("two drafts")
    };
    assert_eq!(last, &second);
    let machine = first.machine.as_ref().unwrap();
    assert_eq!(machine.trusted_tls.as_ref().unwrap().engine, "ENGINE");
}

#[test]
fn trust_and_create_refused_late_takes_back_the_trust_in_its_own_draft_and_says_so_there() {
    crate::unsteered!();
    let config = config();
    let (pki, chosen) = a_machine_that_answers(config.path());
    let (stand, on) = (a_stand(), on_the_one_shown(config.path()));
    let (docker, ca) = (stand.docker(), pki.fingerprint("ca").spelled());
    let (asked, desktop) = (
        a_pool_asked_for(),
        crate::runners::sshhost::tests::a_desktop(),
    );
    let (answer, second) = with_another_started_meanwhile(&stand, config.path(), || {
        connecting::trust_and_create(on, &docker, &chosen, &ca, true, &asked, &desktop)
    });
    let why = answer.unwrap_err();
    let [first, last] = &drafts_of(config.path())[..] else {
        panic!("two drafts")
    };
    assert_eq!(last, &second);
    assert_eq!(first.machine.as_ref(), Some(&chosen), "{why}");
    let refused = first.refused.as_ref().unwrap();
    assert_eq!((refused.pool.as_str(), &refused.on), ("lab", &chosen.route));
}

#[test]
fn an_add_refused_late_keeps_its_refusal_in_the_draft_it_was_asked_in() {
    crate::unsteered!();
    let config = config();
    choose_kind(config.path(), Kind::Docker).unwrap();
    let (stand, on) = (a_stand(), on_the_one_shown(config.path()));
    let (docker, asked) = (stand.docker(), a_pool_asked_for());
    let desktop = crate::runners::sshhost::tests::a_desktop();
    let (answer, second) = with_another_started_meanwhile(&stand, config.path(), || {
        asked::create_in_setup(on, &docker, &asked, &desktop)
    });
    answer.unwrap_err();
    let [first, last] = &drafts_of(config.path())[..] else {
        panic!("two drafts")
    };
    assert_eq!(last, &second);
    assert_eq!(first.refused.as_ref().unwrap().pool, "lab");
}

/* ---------- a cluster pool's own kubeconfig ---------- */

/// A kubectl that knows the context `team` in the file `own` alone, where its cluster runs purlis's
/// operator for a teammate, and signs in to it with `plugin`. What it was asked is in `ran`.
#[cfg(unix)]
fn a_kubectl_for(own: &str, plugin: &Path, folder: &Path) -> crate::clusterpool::Kubectl {
    let script = format!(
        r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in
  *"--kubeconfig {own} "*) ;;
  *"config view --output json") printf '%s' '{{"contexts":[{{"name":"another"}}],"current-context":"another"}}'; exit 0 ;;
  *) echo 'error: context "team" does not exist' >&2; exit 1 ;;
esac
case "$*" in
  *"config view --minify"*) printf '%s' '{{"contexts":[{{"name":"team","context":{{"user":"ada"}}}}],"users":[{{"name":"ada","user":{{"exec":{{"command":"{plugin}"}}}}}}],"current-context":"team"}}' ;;
  *"config view --output json") printf '%s' '{{"contexts":[{{"name":"team"}}],"current-context":"team"}}' ;;
  *"api-resources --api-group runners.purlis.dev --output name") printf 'claims.runners.purlis.dev\npools.runners.purlis.dev\n' ;;
  *"auth can-i"*) echo no; exit 1 ;;
  *) echo 'Error from server (Forbidden): forbidden' >&2; exit 1 ;;
esac
"#,
        ran = folder.join("ran").display(),
        plugin = plugin.display(),
    );
    crate::clusterpool::Kubectl::at(stand_in::program(folder, "kubectl", &script))
}

/// The person's yes to the program `at` signs in with, to the question they are shown about it.
#[cfg(unix)]
fn say_yes(config: &Path, kubectl: &crate::clusterpool::Kubectl, at: &Named) {
    let asks = signs_in_asked(config, kubectl, at).expect("the question");
    signs_in_confirmed(config, kubectl, at, Yes::Shown(&asks.id)).unwrap();
}

/// What `folder`'s kubectl was asked since this was last read.
#[cfg(unix)]
fn just_ran(folder: &Path) -> String {
    let ran = std::fs::read_to_string(folder.join("ran")).unwrap_or_default();
    std::fs::write(folder.join("ran"), "").unwrap();
    ran
}

#[cfg(unix)]
fn only_read_the_kubeconfig(folder: &Path) {
    let ran = just_ran(folder);
    assert!(!ran.is_empty());
    for run in ran.lines() {
        assert!(run.contains("config view"), "{run}");
    }
}

/// Its setup was on a kubeconfig that isn't the default one, with a plugin in a folder the person
/// named, and the draft that said so went as the pool was made. So it did on an upgrade.
#[cfg(unix)]
#[test]
fn a_made_cluster_pools_setup_reads_its_cluster_through_the_pools_own_kubeconfig() {
    let own = "/home/ada/.kube/config";
    for upgraded in [false, true] {
        let (config, folder) = (config(), tempfile::tempdir().unwrap());
        crate::runners::tests::a_cluster_pool_in(config.path());
        let chosen = folder.path().join("chosen.yaml");
        std::fs::write(&chosen, "apiVersion: v1\n").unwrap();
        if upgraded {
            older_file(
                config.path(),
                &serde_json::json!({
                    "version": 1, "kind": "cluster", "context": "team", "kubeconfig": chosen,
                    "plugin_dir": folder.path(), "pool": "team", "tried_from_chats": 4,
                }),
            );
        } else {
            choose_cluster_in(config.path(), Some(&chosen), "team").unwrap();
            choose_pool(config.path(), "team").unwrap();
        }
        let plugin = stand_in::program(folder.path(), "a-plugin", "#!/bin/sh\n");
        let kubectl = a_kubectl_for(own, &plugin, folder.path());
        let pool = Named::kept(config.path(), Some("team")).unwrap();
        say_yes(config.path(), &kubectl, &pool);
        let here = Here {
            kubectl: Ok(&kubectl),
            ..here(config.path())
        };

        let setup = resumed(&here).unwrap().setup;

        assert_eq!(setup.pool.as_deref(), Some("team"));
        assert_eq!(setup.contexts.names, ["team"]);
        assert_eq!(setup.contexts.kubeconfig.as_deref(), Some(own));
        for id in [StepId::Where, StepId::Check, StepId::Install] {
            let step = setup.step(id).unwrap();
            assert_eq!(step.state, StepState::Done, "{step:?}");
        }
        assert_ne!(
            setup.step(StepId::Signins).unwrap().state,
            StepState::Later,
            "Sign-ins opens"
        );
        let ran = std::fs::read_to_string(folder.path().join("ran")).unwrap();
        for run in ran.lines() {
            assert!(run.contains(&format!("--kubeconfig {own} ")), "{run}");
        }
    }
}

/// Installing again from a made pool's own steps asks nothing on Where: its draft went as it was
/// made, and another pool's draft, on another cluster, is another pool's.
#[cfg(unix)]
#[test]
fn a_made_cluster_pools_install_goes_through_the_pools_own_kubeconfig() {
    let own = "/home/ada/.kube/config";
    for another_drafted in [false, true] {
        let (config, folder) = (config(), tempfile::tempdir().unwrap());
        crate::runners::tests::a_cluster_pool_in(config.path());
        choose_pool(config.path(), "team").unwrap();
        if another_drafted {
            let other = folder.path().join("other.yaml");
            std::fs::write(&other, "apiVersion: v1\n").unwrap();
            choose_cluster_in(config.path(), Some(&other), "other").unwrap();
        }
        let before = drafts_of(config.path());
        let ran = folder.path().join("ran");
        let script = format!(
            "#!/bin/sh\nprintf '%s\\n' \"$*\" >> '{}'\ncase \"$*\" in *' -f -'*|*/dev/stdin*) cat > /dev/null ;; *kube-system*) printf '{{\"metadata\":{{\"uid\":\"uid-1\"}}}}' ;; esac\n",
            ran.display()
        );
        let kubectl =
            crate::clusterpool::Kubectl::at(stand_in::program(folder.path(), "kubectl", &script));

        for part in [install::PartId::Definitions, install::PartId::SigningKey] {
            install_part(config.path(), &kubectl, part)
                .unwrap_or_else(|why| panic!("{part:?}: {why}"));
        }

        let ran = std::fs::read_to_string(&ran).unwrap();
        assert!(ran.contains(" apply "), "{ran}");
        assert!(ran.contains(" create secret "), "{ran}");
        for run in ran.lines() {
            assert!(run.contains(&format!("--kubeconfig {own} ")), "{run}");
            assert!(run.contains("--context team "), "{run}");
        }
        let [made] = &keysmade::read(config.path()).unwrap()[..] else {
            panic!("the one key made")
        };
        assert_eq!(
            (made.context.as_str(), made.cluster.as_str()),
            ("team", "uid-1")
        );
        assert_eq!(
            drafts_of(config.path()),
            before,
            "no draft is started or changed"
        );
    }
}

/* ---------- the yes to the program a context signs in with ---------- */

const NOT_ASKED_YET: &str = "signs in with a program";

/// The yes is to the kubeconfig and its context, so it holds for every draft on them. One draft's
/// step asks also while another's is under way.
#[cfg(unix)]
#[test]
fn no_draft_reaches_its_cluster_before_the_yes_and_two_on_one_context_ask_once() {
    let (config, folder) = (config(), tempfile::tempdir().unwrap());
    let file = folder.path().join("team.yaml");
    std::fs::write(&file, "apiVersion: v1\n").unwrap();
    let plugin = stand_in::program(folder.path(), "a-plugin", "#!/bin/sh\n");
    let kubectl = a_kubectl_for(&file.display().to_string(), &plugin, folder.path());
    let [first, second] = [(); 2].map(|()| {
        drafts::start(config.path(), |draft| {
            draft.place = Some(Kind::Cluster);
            draft.cluster.context = Some("team".into());
            draft.cluster.kubeconfig = Some(file.clone());
            Ok(())
        })
        .unwrap()
    });
    let on = |draft: &Draft| On::named(config.path(), Some(draft.id().as_str())).unwrap();
    let image = format!("ghcr.io/purlis/purlis-runner@sha256:{}", "a".repeat(64));

    for draft in [&first, &second] {
        for part in install::PartId::ALL {
            let why = install_part(on(draft), &kubectl, part).unwrap_err();
            assert!(why.to_string().contains(NOT_ASKED_YET), "{part:?}: {why}");
        }
        let why = create_cluster_pool(on(draft), &kubectl, "lab", &image).unwrap_err();
        assert!(why.to_string().contains(NOT_ASKED_YET), "{why}");
    }
    let meanwhile = drafts::under_way(
        config.path(),
        &first,
        drafts::WorkKind::Install,
        Some("definitions"),
        |_| install_part(on(&second), &kubectl, install::PartId::Definitions),
    );
    let why = meanwhile.unwrap().unwrap_err();
    assert!(why.to_string().contains(NOT_ASKED_YET), "{why}");
    only_read_the_kubeconfig(folder.path());
    for draft in [&first, &second] {
        // No key, no refused add and no work is left on it.
        assert_eq!(&drafts::read(config.path(), draft.id()).unwrap(), draft);
    }

    let at = Named::of(config.path(), Some(file.clone()), "team").unwrap();
    say_yes(config.path(), &kubectl, &at);

    just_ran(folder.path());
    for draft in [&first, &second] {
        // This cluster forbids it, which it was asked to say.
        let why = install_part(on(draft), &kubectl, install::PartId::Definitions).unwrap_err();
        assert!(!why.to_string().contains(NOT_ASKED_YET), "{why}");
        let ran = just_ran(folder.path());
        assert!(ran.lines().any(|run| !run.contains("config view")), "{ran}");
    }
}

/// A made pool has a kubeconfig of its own, so a yes given to a draft's isn't one to the pool's. Its
/// question is about the program its own steps run, whatever folder a draft names.
#[cfg(unix)]
#[test]
fn a_made_cluster_pools_steps_wait_for_the_yes_to_its_own_kubeconfig() {
    let own = "/home/ada/.kube/config";
    let (config, folder) = (config(), tempfile::tempdir().unwrap());
    crate::runners::tests::a_cluster_pool_in(config.path());
    choose_pool(config.path(), "team").unwrap();
    let plugin = stand_in::program(folder.path(), "a-plugin", "#!/bin/sh\n");
    let kubectl = a_kubectl_for(own, &plugin, folder.path());

    // Another pool's draft, on a context of the same name in another file, has its yes.
    let drafted = tempfile::tempdir().unwrap();
    let other = drafted.path().join("other.yaml");
    std::fs::write(&other, "apiVersion: v1\n").unwrap();
    choose_cluster_in(config.path(), Some(&other), "team").unwrap();
    choose_plugin_folder(config.path(), drafted.path()).unwrap();
    let others = a_kubectl_for(&other.display().to_string(), &plugin, drafted.path());
    let draft = Named::kept(config.path(), None).unwrap();
    say_yes(config.path(), &others, &draft);

    let here = Here {
        kubectl: Ok(&kubectl),
        ..here(config.path())
    };
    let setup = read(&here, Some("team")).unwrap();
    assert_eq!(setup.at, Some(StepId::Where));
    let asks = setup.contexts.asks.expect("the question");
    assert_eq!(asks.kubeconfig, own);
    for part in install::PartId::ALL {
        let why = install_part(config.path(), &kubectl, part).unwrap_err();
        assert!(why.to_string().contains(NOT_ASKED_YET), "{part:?}: {why}");
    }
    only_read_the_kubeconfig(folder.path());

    let pool = Named::kept(config.path(), Some("team")).unwrap();
    assert_eq!(pool.plugin_dir, None, "the draft's folder is the draft's");
    signs_in_confirmed(config.path(), &kubectl, &pool, Yes::Shown(&asks.id)).unwrap();

    just_ran(folder.path());
    let setup = read(&here, Some("team")).unwrap();
    assert_eq!(setup.contexts.asks, None);
    assert_eq!(setup.step(StepId::Where).unwrap().state, StepState::Done);
    just_ran(folder.path());
    let why = install_part(config.path(), &kubectl, install::PartId::Definitions).unwrap_err();
    assert!(!why.to_string().contains(NOT_ASKED_YET), "{why}");
    let ran = just_ran(folder.path());
    assert!(ran.lines().any(|run| !run.contains("config view")), "{ran}");
}

/* ---------- the signing key's public half ---------- */

/// A kubectl where no signing key is there yet, which runs `first` as it is asked to make one.
#[cfg(unix)]
fn a_kubectl_without_a_key(folder: &Path, when: &str, first: &str) -> crate::clusterpool::Kubectl {
    let script = format!(
        r#"#!/bin/sh
printf '%s\n' "$*" >> '{ran}'
case "$*" in *{when}*) {first} ;; esac
case "$*" in
  *kube-system*) printf '%s' '{{"metadata":{{"uid":"5f0c1d2e-3a4b-4c5d-8e6f-7a8b9c0d1e2f"}}}}' ;;
  *"create secret"*) cat > /dev/null ;;
esac
"#,
        ran = folder.join("ran").display(),
    );
    crate::clusterpool::Kubectl::at(stand_in::program(folder, "kubectl", &script))
}

/// The cluster may have taken it all the same. Every setup knows it, and no draft holds it, also
/// where another was started meanwhile.
#[cfg(unix)]
#[test]
fn a_signing_keys_public_half_is_in_the_list_where_making_the_key_fails() {
    let (config, folder) = (config(), tempfile::tempdir().unwrap());
    choose_cluster(config.path(), "team").unwrap();
    let on = on_the_one_shown(config.path());
    let second = drafts::start(config.path(), |_| Ok(())).unwrap();
    let failing = "cat > /dev/null; echo 'timed out' >&2; exit 1";
    let kubectl = a_kubectl_without_a_key(folder.path(), "'create secret'", failing);

    let why = install_part(on, &kubectl, install::PartId::SigningKey).unwrap_err();

    assert!(why.to_string().contains("timed out"), "{why}");
    let [made] = &keysmade::read(config.path()).unwrap()[..] else {
        panic!("one key")
    };
    assert_eq!(made.context, "team");
    assert_eq!(made.cluster, "5f0c1d2e-3a4b-4c5d-8e6f-7a8b9c0d1e2f");
    let [first, last] = &drafts_of(config.path())[..] else {
        panic!("two drafts")
    };
    assert_eq!(first.made, None, "no draft is given a key any more");
    assert!(first.work().is_empty(), "the work ended");
    assert_eq!(last, &second);
}

/// It is discarded as purlis asks which cluster this is, just before the key is made.
#[cfg(unix)]
#[test]
fn a_draft_discarded_as_its_key_is_made_is_not_brought_back_and_no_key_is_made() {
    let (config, folder) = (config(), tempfile::tempdir().unwrap());
    choose_cluster(config.path(), "team").unwrap();
    let on = on_the_one_shown(config.path());
    let id = drafts_of(config.path())[0].id().to_string();
    let file = crate::machine::dir(config.path())
        .join("pool-drafts")
        .join(format!("{id}.json"));
    let discard = format!("rm '{}'", file.display());
    let kubectl = a_kubectl_without_a_key(folder.path(), "kube-system", &discard);

    install_part(on, &kubectl, install::PartId::SigningKey).unwrap_err();

    assert!(drafts_of(config.path()).is_empty());
    let ran = std::fs::read_to_string(folder.path().join("ran")).unwrap();
    assert_eq!(keysmade::read(config.path()).unwrap(), []);
    assert!(ran.contains("kube-system"), "{ran}");
    assert!(!ran.contains("create secret"), "{ran}");
}

/* ---------- which pool Pool setup is on ---------- */

/// It is where a window was, so it costs nothing but that.
#[test]
fn a_damaged_note_of_the_pool_pool_setup_is_on_is_none_and_is_written_over() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    for damaged in [
        "{",
        "",
        "[]",
        r#"{"version":2,"pool":"dev-box"}"#,
        r#"{"version":1}"#,
    ] {
        choose_pool(config.path(), "dev-box").unwrap();
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
            .unwrap()
            .replace_file("pool-setup-on.json", damaged.as_bytes())
            .unwrap();
        let found = resumed(&here(config.path())).unwrap();
        assert_eq!(found.setup.pool, None, "{damaged}");
        assert_eq!(found.setup.others, ["dev-box"], "the pool stands");
        assert_eq!(start_adding(config.path()).unwrap(), None);

        choose_pool(config.path(), "dev-box").unwrap();
        let found = resumed(&here(config.path())).unwrap();
        assert_eq!(found.setup.pool.as_deref(), Some("dev-box"), "{damaged}");
    }
}

/* ---------- the name typed, as the window sends it ---------- */

#[test]
fn a_name_typed_goes_to_the_draft_shown_and_only_over_the_name_shown() {
    let config = config();
    let id = rename(config.path(), None, None, Some("b")).unwrap();
    let id = id.expect("the draft it started");
    let named = |shown, name| rename(config.path(), Some(&id), Some(shown), Some(name));
    assert_eq!(named("b", "builds").unwrap(), Some(id.clone()));
    assert!(named("b", "bui").is_err(), "it moved since");
    assert!(
        rename(config.path(), None, None, Some("x")).is_err(),
        "one is there"
    );
    let other = drafts::start(config.path(), |_| Ok(())).unwrap();
    named("builds", "builders").unwrap();
    let found = drafts_of(config.path());
    assert_eq!(found[0].name.as_deref(), Some("builders"));
    assert_eq!(
        found.last(),
        Some(&other),
        "the current one is left as it is"
    );
    assert!(rename(config.path(), Some("gone"), None, Some("x")).is_err());
}
