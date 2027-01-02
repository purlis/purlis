// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::sync::{Arc, Barrier};

use serde_json::{Value, json};

use super::*;

fn config() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

/// The file `id`'s draft is in.
fn file_of(config: &Path, id: &DraftId) -> PathBuf {
    crate::machine::dir(config)
        .join("pool-drafts")
        .join(format!("{id}.json"))
}

fn on_disk(config: &Path, id: &DraftId) -> Value {
    serde_json::from_str(&std::fs::read_to_string(file_of(config, id)).unwrap()).unwrap()
}

/// Writes `text` over the draft `id`, as another build or a bad disk would.
fn overwrite(config: &Path, id: &DraftId, text: &str) {
    PrivateDirectory::open(&crate::machine::dir(config).join("pool-drafts"))
        .unwrap()
        .replace_file(&format!("{id}.json"), text.as_bytes())
        .unwrap();
}

fn a_cluster(draft: &mut Draft) -> Result<(), Refused> {
    draft.place = Some(Kind::Cluster);
    draft.cluster = Cluster {
        context: Some("team".into()),
        kubeconfig: Some("/home/sam/.kube/team".into()),
        plugin_dir: Some("/opt/tools/bin".into()),
        image: Some(format!("ghcr.io/purlis/operator@sha256:{}", "a".repeat(64))),
    };
    Ok(())
}

fn a_machine(route: &str) -> Chosen {
    Chosen {
        route: route.into(),
        identity: None,
        trusted: None,
        tls: None,
        trusted_tls: None,
        docker_context: None,
        owned: false,
    }
}

fn a_trusted_machine() -> Chosen {
    Chosen {
        trusted: Some(crate::sshroute::Pin {
            host_key: crate::sshroute::HostKey::parse(
                "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n",
            )
            .unwrap(),
            engine: crate::sshroute::EnginePin::Docker("NEW:ENGINE".into()),
        }),
        docker_context: Some("build-box".into()),
        owned: true,
        ..a_machine("ssh://me@build-box/var/run/docker.sock")
    }
}

/* ---------- keeping ---------- */

#[test]
fn a_draft_is_read_back_with_every_answer_it_was_given() {
    let config = config();
    let made = start(config.path(), |draft| {
        a_cluster(draft)?;
        draft.name = Some("builds".into());
        draft.name_free = true;
        draft.machine = Some(a_trusted_machine());
        draft.admin = Some(admin::Asked {
            context: "team".into(),
            since: 7,
            project: Some("/work/api".into()),
            ready: Some(9),
            kubeconfig: Some("/home/me/team.yaml".into()),
            plugin_dir: Some("/opt/plugins".into()),
        });
        draft.made = Some(MadeKey {
            context: "team".into(),
            cluster: "uid-1".into(),
            key: format!("ed25519:{}", "b".repeat(64)),
            replaced: true,
        });
        draft.refused = Some(Declined {
            pool: "builds".into(),
            on: "cluster:team".into(),
            reason: "no room".into(),
        });
        Ok(())
    })
    .unwrap();

    let found = all(config.path());

    assert_eq!(found.drafts, [made]);
    assert!(found.not_read.is_empty(), "{:?}", found.not_read);
}

#[test]
fn a_draft_is_a_private_file_of_its_own_in_the_documented_form() {
    let config = config();
    let made = start(config.path(), |draft| {
        a_cluster(draft)?;
        draft.name = Some("builds".into());
        Ok(())
    })
    .unwrap();

    let mut kept = on_disk(config.path(), made.id());
    assert!(kept["started"].as_u64().unwrap() > 1_700_000_000);
    kept.as_object_mut().unwrap().remove("started");
    assert_eq!(
        kept,
        json!({
            "version": 1,
            "name": "builds",
            "place": "cluster",
            "cluster": {
                "context": "team",
                "kubeconfig": "/home/sam/.kube/team",
                "pluginDir": "/opt/tools/bin",
                "image": format!("ghcr.io/purlis/operator@sha256:{}", "a".repeat(64)),
            },
        })
    );
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt as _;
        let mode = std::fs::metadata(file_of(config.path(), made.id()))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

#[test]
fn a_machine_with_no_draft_has_none_and_reading_makes_nothing() {
    let config = config();
    let found = all(config.path());
    assert!(found.drafts.is_empty() && found.not_read.is_empty());
    assert!(
        !crate::machine::dir(config.path())
            .join("pool-drafts")
            .exists()
    );
}

/* ---------- a file that cannot be read ---------- */

#[test]
fn a_damaged_or_newer_file_is_named_and_costs_no_other_draft() {
    let config = config();
    let good = start(config.path(), a_cluster).unwrap();
    for (text, says) in [
        ("{", "isn't in the form"),
        ("[]", "isn't in the form"),
        (
            r#"{"version": 1, "started": 1, "place": 4}"#,
            "isn't in the form",
        ),
        (
            r#"{"version": 1, "started": 1, "machine": {}}"#,
            "isn't in the form",
        ),
        (r#"{"version": 2, "started": 1}"#, "newer purlis"),
    ] {
        let bad = start(config.path(), a_cluster).unwrap();
        overwrite(config.path(), bad.id(), text);

        let found = all(config.path());

        assert_eq!(found.drafts, std::slice::from_ref(&good), "{text}");
        let [not_read] = &found.not_read[..] else {
            panic!("{text}: {:?}", found.not_read)
        };
        assert_eq!(not_read.path, file_of(config.path(), bad.id()));
        assert!(not_read.why.contains(says), "{text}: {}", not_read.why);
        std::fs::remove_file(file_of(config.path(), bad.id())).unwrap();
    }
}

#[test]
fn a_file_that_cannot_be_read_is_never_written_over() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    for text in ["{", r#"{"version": 2, "started": 1}"#] {
        overwrite(config.path(), draft.id(), text);
        let renamed = change(config.path(), &draft, |one| {
            one.name = Some("b".into());
            Ok(())
        });
        assert!(renamed.is_err(), "{text}");
        assert!(discard(config.path(), &draft).is_err(), "{text}");
        assert!(under_way(config.path(), &draft, WorkKind::Install, None, |_| ()).is_err());
        let kept = std::fs::read_to_string(file_of(config.path(), draft.id())).unwrap();
        assert_eq!(kept, text);
    }
}

#[test]
fn what_a_newer_build_wrote_beside_an_answer_outlives_a_write() {
    let config = config();
    let draft = start(config.path(), |draft| {
        a_cluster(draft)?;
        draft.machine = Some(a_trusted_machine());
        Ok(())
    })
    .unwrap();
    let mut newer = on_disk(config.path(), draft.id());
    newer["suggested"] = json!("team-1");
    newer["cluster"]["vouchWait"] = json!(1.5);
    newer["machine"]["later"] = json!({"more": [1, "two"]});
    overwrite(config.path(), draft.id(), &newer.to_string());

    let draft = change(config.path(), &draft, |one| {
        one.name = Some("builds".into());
        one.cluster.plugin_dir = None;
        one.machine.as_mut().unwrap().owned = false;
        Ok(())
    })
    .unwrap();

    let kept = on_disk(config.path(), draft.id());
    assert_eq!(kept["suggested"], json!("team-1"));
    assert_eq!(kept["cluster"]["vouchWait"].to_string(), "1.5");
    assert_eq!(kept["cluster"].get("pluginDir"), None);
    assert_eq!(kept["machine"]["later"], json!({"more": [1, "two"]}));
    assert_eq!(kept["machine"].get("owned"), None);
    assert_eq!(kept["name"], json!("builds"));
}

/// Work of a kind a newer purlis added costs the draft nothing here, and is still there for that one.
#[test]
fn work_of_a_kind_only_a_newer_purlis_knows_is_skipped_and_kept() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    let theirs = json!({"kind": "set-up-cluster", "id": "01newer", "since": 7, "steps": [1, 2]});
    let ours = json!({"kind": "install", "part": "operator", "id": "01ours", "since": 7});
    let mut newer = on_disk(config.path(), draft.id());
    newer["work"] = json!([theirs, ours]);
    overwrite(config.path(), draft.id(), &newer.to_string());

    let read = only(config.path());
    assert_eq!(parts_of(&read), ["operator"]);

    let named = change(config.path(), &read, |one| {
        one.name = Some("builds".into());
        Ok(())
    })
    .unwrap();
    let kept = on_disk(config.path(), draft.id());
    assert_eq!(kept["work"], json!([theirs, ours]));

    // Ours was left by a purlis that closed, and this start takes it over.
    install(config.path(), &named, "operator", |_| {
        let during = on_disk(config.path(), draft.id());
        assert_eq!(during["work"][0], theirs);
        assert_eq!(during["work"].as_array().unwrap().len(), 2);
    })
    .unwrap();
    assert_eq!(on_disk(config.path(), draft.id())["work"], json!([theirs]));

    // One of a kind known here that isn't as purlis writes it is damage still.
    newer["work"] = json!([{"kind": "install", "since": "long ago"}]);
    overwrite(config.path(), draft.id(), &newer.to_string());
    assert_eq!(all(config.path()).not_read.len(), 1);
}

/// What was said of one machine is not true of the next: a trust a newer build added must not
/// pass to it.
#[test]
fn what_a_newer_build_wrote_of_a_machine_or_cluster_goes_with_it() {
    let config = config();
    let draft = start(config.path(), |draft| {
        a_cluster(draft)?;
        draft.machine = Some(a_trusted_machine());
        Ok(())
    })
    .unwrap();
    let mut newer = on_disk(config.path(), draft.id());
    newer["cluster"]["later"] = json!(true);
    newer["machine"]["later"] = json!(true);
    overwrite(config.path(), draft.id(), &newer.to_string());

    change(config.path(), &draft, |one| {
        one.cluster.context = Some("other".into());
        one.machine = Some(a_machine("ssh://me@other-box"));
        Ok(())
    })
    .unwrap();

    let kept = on_disk(config.path(), draft.id());
    assert_eq!(kept["cluster"].get("later"), None);
    assert_eq!(kept["machine"], json!({"route": "ssh://me@other-box"}));
}

/* ---------- what the window showed ---------- */

#[test]
fn a_change_to_an_answer_that_moved_since_it_was_shown_is_refused() {
    let config = config();
    let shown = start(config.path(), a_cluster).unwrap();
    let now = change(config.path(), &shown, |one| {
        one.name = Some("theirs".into());
        Ok(())
    })
    .unwrap();

    let mine = change(config.path(), &shown, |one| {
        one.name = Some("mine".into());
        Ok(())
    });

    let why = mine.unwrap_err().to_string();
    assert!(why.contains("changed since"), "{why}");
    assert_eq!(all(config.path()).drafts, [now]);
}

#[test]
fn a_change_to_another_answer_goes_through_and_keeps_both() {
    let config = config();
    let shown = start(config.path(), a_cluster).unwrap();
    change(config.path(), &shown, |one| {
        one.name = Some("builds".into());
        Ok(())
    })
    .unwrap();

    let now = change(config.path(), &shown, |one| {
        one.machine = Some(a_machine("ssh://me@build-box"));
        Ok(())
    })
    .unwrap();

    assert_eq!(now.name.as_deref(), Some("builds"));
    assert_eq!(now.machine, Some(a_machine("ssh://me@build-box")));
}

#[test]
fn a_change_refused_by_its_own_rule_writes_nothing() {
    let config = config();
    let shown = start(config.path(), a_cluster).unwrap();
    let refused = change(config.path(), &shown, |one| {
        one.name = Some("half".into());
        Err(Refused::Other("no".into()))
    });
    assert_eq!(refused.unwrap_err().to_string(), "no");
    assert_eq!(all(config.path()).drafts, [shown]);
}

/* ---------- discarding ---------- */

#[test]
fn discarding_a_draft_clears_everything_it_owns_and_no_other_draft() {
    let config = config();
    let other = start(config.path(), a_cluster).unwrap();
    let draft = start(config.path(), |draft| {
        a_cluster(draft)?;
        draft.machine = Some(a_trusted_machine());
        draft.admin = Some(admin::Asked {
            context: "team".into(),
            since: 7,
            project: None,
            ready: None,
            kubeconfig: None,
            plugin_dir: None,
        });
        Ok(())
    })
    .unwrap();

    discard(config.path(), &draft).unwrap();

    assert_eq!(all(config.path()).drafts, [other]);
    assert!(!file_of(config.path(), draft.id()).exists());
    discard(config.path(), &draft).expect("already gone is discarded");
    let late = change(config.path(), &draft, |one| {
        one.name = Some("late".into());
        Ok(())
    });
    assert!(late.is_err(), "a late change never brings a draft back");
    assert!(!file_of(config.path(), draft.id()).exists());
}

#[test]
fn a_draft_that_moved_since_it_was_shown_is_not_discarded() {
    let config = config();
    let shown = start(config.path(), a_cluster).unwrap();
    let now = change(config.path(), &shown, |one| {
        one.name = Some("builds".into());
        Ok(())
    })
    .unwrap();
    assert!(discard(config.path(), &shown).is_err());
    assert_eq!(all(config.path()).drafts, [now]);
}

/* ---------- work under way ---------- */

fn only(config: &Path) -> Draft {
    let mut found = all(config).drafts;
    assert_eq!(found.len(), 1);
    found.remove(0)
}

/// Installs `part` on `draft`.
fn install<T>(
    config: &Path,
    draft: &Draft,
    part: &str,
    work: impl FnOnce(&Draft) -> T,
) -> Result<T, Refused> {
    under_way(config, draft, WorkKind::Install, Some(part), work)
}

fn parts_of(draft: &Draft) -> Vec<&str> {
    let parts = draft.work().iter().map(|one| one.part.as_deref());
    parts.collect::<Option<_>>().unwrap()
}

#[test]
fn work_is_in_the_draft_before_it_starts_and_gone_when_it_ends() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();

    let seen = install(config.path(), &draft, "operator", |given| {
        assert_eq!(
            given,
            &only(config.path()),
            "it is given the draft as it is"
        );
        on_disk(config.path(), draft.id())
    })
    .unwrap();

    let [work] = &seen["work"].as_array().expect("a list")[..] else {
        panic!("one start: {seen}")
    };
    assert_eq!(
        (&work["kind"], &work["part"]),
        (&json!("install"), &json!("operator"))
    );
    assert!(work["since"].as_u64().unwrap() > 1_700_000_000);
    assert!(!work["id"].as_str().unwrap().is_empty());
    assert_eq!(only(config.path()), draft);
}

#[test]
fn work_that_panics_is_not_left_under_way() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    let ended = std::panic::catch_unwind(|| {
        install(config.path(), &draft, "operator", |_| panic!("it broke"))
    });
    assert!(ended.is_err());
    assert_eq!(only(config.path()).work(), []);
    install(config.path(), &draft, "operator", |_| ()).expect("and starts again");
}

#[test]
fn answers_given_during_the_work_stay_and_a_discarded_draft_stays_gone() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    install(config.path(), &draft, "operator", |draft| {
        change(config.path(), draft, |one| {
            one.name = Some("builds".into());
            Ok(())
        })
        .unwrap();
    })
    .unwrap();
    let draft = only(config.path());
    assert_eq!(draft.name.as_deref(), Some("builds"));

    install(config.path(), &draft, "operator", |draft| {
        discard(config.path(), draft).unwrap();
    })
    .unwrap();
    assert!(all(config.path()).drafts.is_empty());
}

#[test]
fn two_parts_go_on_side_by_side_and_each_end_clears_its_own() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    install(config.path(), &draft, "operator", |_| {
        // The window still shows the draft as it was before the first.
        install(config.path(), &draft, "definitions", |_| {
            assert_eq!(parts_of(&only(config.path())), ["operator", "definitions"]);
        })
        .unwrap();
        assert_eq!(parts_of(&only(config.path())), ["operator"]);
    })
    .unwrap();
    assert_eq!(only(config.path()).work(), []);
}

#[test]
fn a_part_that_runs_does_not_start_twice() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    install(config.path(), &draft, "operator", |running| {
        for shown in [&draft, running] {
            let again = install(config.path(), shown, "operator", |_| panic!("it ran twice"));
            assert!(again.is_err());
        }
        assert_eq!(parts_of(&only(config.path())), ["operator"]);
    })
    .unwrap();
    assert_eq!(only(config.path()).work(), []);
}

/// purlis closed in the middle: the draft says so until the work is started again.
#[test]
fn work_a_closed_purlis_left_is_taken_over_and_other_work_left_stays_as_written() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    let mut left = on_disk(config.path(), draft.id());
    left["work"] = json!([
        {"kind": "install", "part": "operator", "id": "01-closed", "since": 5},
        {"kind": "make-pool", "id": "02-closed", "since": 6, "later": 1.5},
    ]);
    overwrite(config.path(), draft.id(), &left.to_string());
    assert_eq!(only(config.path()).work().len(), 2);

    install(config.path(), &draft, "operator", |given| {
        assert_eq!(given.work().len(), 2);
        assert_ne!(given.work()[1].id, "01-closed");
    })
    .unwrap();

    assert_eq!(
        on_disk(config.path(), draft.id())["work"],
        json!([{"kind": "make-pool", "id": "02-closed", "since": 6, "later": 1.5}])
    );
}

#[test]
fn work_leaves_no_lock_file_behind() {
    let config = config();
    let draft = start(config.path(), a_cluster).unwrap();
    let locks = || {
        let files = std::fs::read_dir(crate::machine::charterd(config.path())).unwrap();
        files
            .map(|one| one.unwrap().file_name().into_string().unwrap())
            .filter(|name| name.starts_with("pool-work-"))
            .count()
    };
    install(config.path(), &draft, "operator", |_| {
        assert_eq!(locks(), 1)
    })
    .unwrap();
    assert_eq!(locks(), 0);
}

#[test]
fn work_never_starts_on_a_cluster_or_machine_the_window_did_not_show() {
    let config = config();
    let shown = start(config.path(), a_cluster).unwrap();
    change(config.path(), &shown, |one| {
        one.cluster.context = Some("production".into());
        Ok(())
    })
    .unwrap();
    let mut ran = false;
    assert!(install(config.path(), &shown, "operator", |_| ran = true).is_err());
    assert!(!ran);
}

/* ---------- several writers ---------- */

/// An add on Docker holds the pools' lock for as long as it takes, up to an hour.
#[test]
fn a_draft_is_written_while_the_pools_lock_is_held() {
    let config = config();
    let _held = runners::lock(config.path());
    let (said, heard) = std::sync::mpsc::channel();
    let path = config.path().to_owned();
    std::thread::spawn(move || {
        let draft = start(&path, a_cluster).unwrap();
        let draft = change(&path, &draft, |one| {
            one.name = Some("builds".into());
            Ok(())
        })
        .unwrap();
        discard(&path, &draft).unwrap();
        said.send(()).unwrap();
    });
    heard
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("a draft never waits on the pools' lock");
}

#[test]
fn drafts_and_answers_written_at_once_are_all_kept() {
    let config = config();
    let shared = start(config.path(), a_cluster).unwrap();
    let writers = 8;
    let together = Arc::new(Barrier::new(writers));
    std::thread::scope(|scope| {
        for n in 0..writers {
            let (together, shared, config) = (together.clone(), &shared, config.path());
            scope.spawn(move || {
                together.wait();
                let own = start(config, a_cluster).unwrap();
                change(config, &own, |one| {
                    one.name = Some(format!("own-{n}"));
                    Ok(())
                })
                .unwrap();
                change(config, shared, |one| {
                    match n % 2 {
                        0 => one.name = Some("builds".into()),
                        _ => one.machine = Some(a_machine("ssh://me@build-box")),
                    }
                    Ok(())
                })
                .unwrap();
            });
        }
    });
    let found = all(config.path());
    assert!(found.not_read.is_empty(), "{:?}", found.not_read);
    assert_eq!(found.drafts.len(), writers + 1);
    let shared = found.drafts.iter().find(|one| one.id() == shared.id());
    let shared = shared.unwrap();
    assert_eq!(shared.name.as_deref(), Some("builds"));
    assert!(shared.machine.is_some());
}

/* ---------- credentials ---------- */

#[test]
fn a_credential_is_never_kept_in_a_draft() {
    let config = config();
    let with = |route: &'static str| {
        start(config.path(), move |draft| {
            draft.machine = Some(a_machine(route));
            Ok(())
        })
    };
    assert!(with("tcp://sam:hunter2@build-box:2376").is_err());
    let draft = with("ssh://sam@build-box").unwrap();
    let changed = change(config.path(), &draft, |one| {
        one.machine = Some(a_machine("ssh://sam:hunter2@build-box"));
        Ok(())
    });
    assert!(changed.is_err());

    change(config.path(), &draft, |one| {
        one.refused = Some(Declined {
            pool: "builds".into(),
            on: String::new(),
            reason: "pull failed: https://sam:hunter2@registry.example/v2".into(),
        });
        Ok(())
    })
    .unwrap();
    let kept = std::fs::read_to_string(file_of(config.path(), draft.id())).unwrap();
    assert!(!kept.contains("hunter2"), "{kept}");
    assert_eq!(all(config.path()).drafts.len(), 1);
}

#[test]
fn an_id_is_one_plain_name() {
    for bad in [
        "",
        "..",
        "../runners",
        "a/b",
        "A",
        "a.json",
        &"a".repeat(65),
    ] {
        assert!(DraftId::parse(bad).is_none(), "{bad}");
    }
    assert_eq!(DraftId::parse("moved-0a1b").unwrap().as_str(), "moved-0a1b");
}

/// The clock was set back since the last draft was started.
#[test]
fn a_draft_started_later_is_the_last_one_whatever_the_clock_says() {
    let config = config();
    let first = start(config.path(), a_cluster).unwrap();
    let mut ahead = on_disk(config.path(), first.id());
    ahead["started"] = json!(now() + 100_000);
    overwrite(config.path(), first.id(), &ahead.to_string());

    let second = start(config.path(), a_cluster).unwrap();

    assert_eq!(all(config.path()).drafts.last(), Some(&second));
    assert_eq!(only_started(config.path(), &second), second.started());
}

fn only_started(config: &Path, draft: &Draft) -> u64 {
    on_disk(config, draft.id())["started"].as_u64().unwrap()
}

/// An answer given while a new pool's setup starts is refused or kept, and never dropped unsaid:
/// given first, given after, and given between the look at the draft and its going.
#[test]
fn an_answer_given_as_a_draft_is_replaced_is_never_lost_unsaid() {
    let answer = |config: &Path, shown: &Draft| {
        change(config, shown, |one| {
            one.name = Some("builds".into());
            Ok(())
        })
    };
    let next = || {
        let mut next = Draft::new();
        next.cluster.image = Some("an image".into());
        next
    };

    let first = config();
    let shown = start(first.path(), a_cluster).unwrap();
    let answered = answer(first.path(), &shown).unwrap();
    assert!(replace(first.path(), &shown, next()).is_err());
    assert_eq!(all(first.path()).drafts, [answered]);

    let after = config();
    let shown = start(after.path(), a_cluster).unwrap();
    replace(after.path(), &shown, next()).unwrap();
    assert!(answer(after.path(), &shown).is_err());
    assert_eq!(only(after.path()).name, None);

    let between = config();
    let shown = start(between.path(), a_cluster).unwrap();
    let held = lock(between.path());
    let (starts, started) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        let replaced = scope.spawn(|| {
            starts.send(()).unwrap();
            replace(between.path(), &shown, next())
        });
        started.recv().unwrap();
        // Long enough for all it would do without the lock.
        std::thread::sleep(std::time::Duration::from_millis(300));
        let files = std::fs::read_dir(folder(between.path())).unwrap().count();
        assert_eq!(files, 1, "nothing is written before it has the lock");
        let mut answered = on_disk(between.path(), shown.id());
        answered["name"] = json!("builds");
        overwrite(between.path(), shown.id(), &answered.to_string());
        drop(held);
        assert!(replaced.join().unwrap().is_err());
    });
    assert_eq!(only(between.path()).name.as_deref(), Some("builds"));
}
