// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use std::collections::BTreeSet;

use super::super::super::{StepId, unfinished};
use super::*;

const PIN: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAINiGzfjDDJsgYLYCmdkf8Fel9sE6Ma14Y2+c33Y/qZ2n";

fn config() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

fn old_text(config: &Path, text: &str) {
    PrivateDirectory::open(&crate::machine::dir(config))
        .unwrap()
        .replace_file(CHOICES_FILE, text.as_bytes())
        .unwrap();
}

/// `pool-setup.json` as an older purlis left it.
fn older_file(config: &Path, held: &Value) {
    old_text(config, &held.to_string());
}

fn file_now(config: &Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(old_file(config)).unwrap()).unwrap()
}

fn a_pool_kept(config: &Path, name: &str) {
    let pool = crate::runners::tests::pool(name, runners::Set::default());
    runners::record_pool(config, &pool).unwrap();
}

fn drafts(config: &Path) -> Vec<Draft> {
    let found = all(config);
    assert!(found.not_read.is_empty(), "{:?}", found.not_read);
    found.drafts
}

fn an_image() -> String {
    format!("ghcr.io/purlis/operator@sha256:{}", "a".repeat(64))
}

/// Every answer a cluster's setup could hold, no pool made.
fn a_whole_setup() -> Value {
    json!({
        "version": 1,
        "kind": "cluster",
        "context": "team",
        "kubeconfig": "/home/sam/.kube/team",
        "plugin_dir": "/opt/tools/bin",
        "operator_image": an_image(),
        "name": "builds",
        "name_free": true,
        "connect": {
            "route": "ssh://me@build-box/var/run/docker.sock",
            "dockerContext": "build-box",
            "trusted": {"hostKey": PIN, "engine": "NEW:ENGINE"},
            "owned": true,
        },
        "declined": {"pool": "builds", "on": "cluster:team", "reason": "no room"},
        "admin": {"context": "team", "since": 7, "project": "/work/api", "ready": 9},
        "made": {"context": "team", "cluster": "uid-1", "key": "ed25519:0b"},
        "skipped": {"dev-box": ["identity"]},
        "tried": {"dev-box": 5},
        "tried_from_chats": 4,
    })
}

/* ---------- the design's table, a row a test ---------- */

#[test]
fn nothing_chosen_makes_no_draft() {
    let config = config();
    assert!(drafts(config.path()).is_empty(), "no file");

    let proved = json!({"version": 1, "tried": {"dev-box": 5}, "tried_from_chats": 4});
    older_file(config.path(), &proved);
    assert!(drafts(config.path()).is_empty());
    assert_eq!(file_now(config.path()), proved);

    // What Add a pool left behind of a setup it replaced.
    let left = json!({
        "version": 1,
        "operator_image": an_image(),
        "connect": {"route": "ssh://me@build-box"},
        "tried_from_chats": 4,
    });
    older_file(config.path(), &left);
    assert!(drafts(config.path()).is_empty());
}

#[test]
fn a_setup_that_made_no_pool_becomes_one_draft_with_every_answer() {
    let config = config();
    older_file(config.path(), &a_whole_setup());

    let [draft] = &drafts(config.path())[..] else {
        panic!("one draft")
    };

    assert_eq!(draft.place, Some(Kind::Cluster));
    assert_eq!(draft.name.as_deref(), Some("builds"));
    assert!(draft.name_free);
    assert_eq!(
        draft.cluster,
        Cluster {
            context: Some("team".into()),
            kubeconfig: Some("/home/sam/.kube/team".into()),
            plugin_dir: Some("/opt/tools/bin".into()),
            image: Some(an_image()),
        }
    );
    let machine = draft.machine.as_ref().unwrap();
    assert_eq!(machine.route, "ssh://me@build-box/var/run/docker.sock");
    assert!(machine.owned && machine.trusted.is_some());
    assert_eq!(machine.docker_context.as_deref(), Some("build-box"));
    assert_eq!(draft.admin.as_ref().unwrap().ready, Some(9));
    assert_eq!(draft.made.as_ref().unwrap().cluster, "uid-1");
    assert_eq!(draft.refused.as_ref().unwrap().reason, "no room");
    assert_eq!(setup_on::read(config.path()), None);
    assert_eq!(draft.work(), []);
    assert_eq!(
        file_now(config.path()),
        json!({
            "version": 1,
            "skipped": {"dev-box": ["identity"]},
            "tried": {"dev-box": 5},
            "tried_from_chats": 4,
        })
    );
}

#[test]
fn each_answer_alone_is_something_chosen() {
    for (key, value) in [
        ("kind", json!("docker")),
        ("context", json!("team")),
        ("kubeconfig", json!("/home/sam/.kube/team")),
        ("plugin_dir", json!("/opt/tools/bin")),
        ("name", json!("builds")),
        ("admin", json!({"context": "team", "since": 7})),
        (
            "made",
            json!({"context": "team", "cluster": "u", "key": "ed25519:0"}),
        ),
        (
            "declined",
            json!({"pool": "builds", "on": "", "reason": "no room"}),
        ),
    ] {
        let config = config();
        let mut held = json!({"version": 1, "tried_from_chats": 4});
        held[key] = value;
        older_file(config.path(), &held);
        assert_eq!(drafts(config.path()).len(), 1, "{key}");
    }
}

#[test]
fn a_pool_made_and_not_tried_stays_a_pool_not_tried_yet() {
    let config = config();
    a_pool_kept(config.path(), "docker-local");
    a_pool_kept(config.path(), "dev-box");
    // Kept before chats counted as tried: the one the setup made is the one that isn't.
    let held = json!({"version": 1, "kind": "docker", "pool": "dev-box"});
    older_file(config.path(), &held);

    assert!(drafts(config.path()).is_empty());

    let untried = BTreeSet::from(["dev-box".to_owned()]);
    assert_eq!(unfinished(config.path()).unwrap(), untried);
    assert_eq!(file_now(config.path()).get("pool"), None);
    let on = setup_on::read(config.path());
    assert_eq!(on.as_deref(), Some("dev-box"), "and Pool setup stays on it");
}

/// The pools kept before chats counted as tried are counted as the setup is moved, so one added
/// after it is not among them.
#[test]
fn a_pool_added_once_the_setup_is_moved_is_not_counted_as_tried() {
    let config = config();
    a_pool_kept(config.path(), "docker-local");
    older_file(config.path(), &json!({"version": 1, "kind": "docker"}));
    assert_eq!(drafts(config.path()).len(), 1);

    a_pool_kept(config.path(), "dev-box");

    let untried = BTreeSet::from(["dev-box".to_owned()]);
    assert_eq!(unfinished(config.path()).unwrap(), untried);
}

#[test]
fn a_pool_made_by_hand_under_the_name_typed_stays_a_pool() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    let held = json!({"version": 1, "kind": "docker", "name": "dev-box", "name_free": true});
    older_file(config.path(), &held);
    assert!(drafts(config.path()).is_empty());
}

#[test]
fn a_pool_made_and_tried_makes_no_draft_and_keeps_its_proof() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    let held = json!({
        "version": 1, "kind": "docker", "pool": "dev-box",
        "tried": {"dev-box": 5}, "tried_from_chats": 4,
    });
    older_file(config.path(), &held);
    assert!(drafts(config.path()).is_empty());
    assert!(unfinished(config.path()).unwrap().is_empty());
}

#[test]
fn a_setup_whose_pool_is_gone_is_a_draft_without_it() {
    let config = config();
    let held = json!({"version": 1, "kind": "docker", "pool": "gone"});
    older_file(config.path(), &held);
    let [draft] = &drafts(config.path())[..] else {
        panic!("one draft")
    };
    assert_eq!(draft.place, Some(Kind::Docker));
    assert_eq!(setup_on::read(config.path()), None);
}

/* ---------- a crash, and builds side by side ---------- */

/// The draft is written, purlis closes, and the old keys are still there at the next launch.
#[test]
fn a_crash_between_the_two_writes_moves_nothing_twice() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    let moved = drafts(config.path()).remove(0);
    // Changed since, so a second move would show.
    let moved = change(config.path(), &moved, |draft| {
        draft.name = Some("renamed".into());
        Ok(())
    })
    .unwrap();
    older_file(config.path(), &a_whole_setup());

    assert_eq!(drafts(config.path()), [moved]);
    let cleared = file_now(config.path());
    assert_eq!(cleared.get("kind"), None, "and it is cleared");
}

#[test]
fn a_crash_before_the_draft_is_written_loses_nothing() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    // The folder can't be made, so the first write fails.
    let in_the_way = folder(config.path());
    std::fs::write(&in_the_way, "").unwrap();

    let found = all(config.path());

    assert!(found.drafts.is_empty() && !found.not_read.is_empty());
    assert_eq!(file_now(config.path()), a_whole_setup());
    std::fs::remove_file(&in_the_way).unwrap();
    assert_eq!(drafts(config.path()).len(), 1);
}

#[test]
fn two_readers_at_once_move_it_once() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    let together = std::sync::Barrier::new(6);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                together.wait();
                assert_eq!(drafts(config.path()).len(), 1);
            });
        }
    });
    assert_eq!(drafts(config.path()).len(), 1);
}

#[test]
fn a_setup_an_older_purlis_keeps_there_later_is_moved_beside_the_first() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    assert_eq!(drafts(config.path()).len(), 1);
    older_file(config.path(), &json!({"version": 1, "kind": "docker"}));
    assert_eq!(drafts(config.path()).len(), 2);
}

/// The setup an older purlis kept is the one the person was at last, whatever the clock said as
/// another draft was started.
#[test]
fn a_setup_moved_beside_a_draft_that_started_later_is_the_one_pool_setup_is_on() {
    let config = config();
    let first = start(config.path(), |draft| {
        draft.name = Some("first".into());
        Ok(())
    })
    .unwrap();
    let mut ahead = first.clone();
    ahead.started = now() + 100_000;
    write(config.path(), first.id(), &to_json(&ahead)).unwrap();
    older_file(config.path(), &json!({"version": 1, "kind": "docker"}));

    let found = drafts(config.path());

    assert_eq!(found.len(), 2);
    let last = found.last().unwrap();
    assert_eq!(
        (last.name.as_deref(), last.place),
        (None, Some(Kind::Docker))
    );
}

/* ---------- what can't be read ---------- */

#[test]
fn a_damaged_or_newer_old_file_is_named_left_as_it_is_and_costs_no_draft() {
    for text in [
        "{",
        r#"{"version": 2, "kind": "docker"}"#,
        r#"{"version": 1, "kind": "boat"}"#,
        r#"{"version": 1, "kind": "docker", "connect": {"route": "ssh://b", "owned": true}}"#,
    ] {
        let config = config();
        let draft = start(config.path(), |_| Ok(())).unwrap();
        old_text(config.path(), text);

        let found = all(config.path());

        assert_eq!(found.drafts, [draft], "{text}");
        let named: Vec<_> = found.not_read.iter().map(|one| &one.path).collect();
        assert_eq!(named, [&old_file(config.path())], "{text}");
        let left = std::fs::read_to_string(old_file(config.path())).unwrap();
        assert_eq!(left, text);
    }
}

#[test]
fn what_a_newer_purlis_kept_beside_the_setup_stays() {
    let config = config();
    let mut held = a_whole_setup();
    held["later"] = json!({"a": 1.5});
    older_file(config.path(), &held);
    assert_eq!(drafts(config.path()).len(), 1);
    assert_eq!(file_now(config.path())["later"]["a"].to_string(), "1.5");
}

#[test]
fn an_address_with_a_password_in_it_is_not_carried_over() {
    let config = config();
    let held = json!({
        "version": 1, "kind": "remote-docker",
        "connect": {"route": "tcp://sam:hunter2@build-box:2376"},
    });
    older_file(config.path(), &held);
    let [draft] = &drafts(config.path())[..] else {
        panic!("one draft")
    };
    assert_eq!(draft.place, Some(Kind::RemoteDocker));
    assert_eq!(draft.machine, None);
}

/// A bad draft can't lose what a pool proved: that is in a file no draft is in.
#[test]
fn a_damaged_draft_costs_no_pool_its_proof_or_its_skips() {
    let config = config();
    a_pool_kept(config.path(), "dev-box");
    older_file(config.path(), &a_whole_setup());
    let id = drafts(config.path())[0].id().clone();
    PrivateDirectory::open(&folder(config.path()))
        .unwrap()
        .replace_file(&id.file(), b"{")
        .unwrap();
    assert!(unfinished(config.path()).unwrap().is_empty());
    let kept = proved::read(config.path()).unwrap();
    assert_eq!(kept.skipped["dev-box"], [StepId::Identity]);
}

/* ---------- an old file that can't be cleared, and an older purlis at once ---------- */

/// Takes every name a write of the old file would go through, so that none of it is written.
fn the_old_file_cannot_be_written(config: &Path) -> Vec<PathBuf> {
    let parts: Vec<PathBuf> = (0..=64)
        .map(|n| format!(".{CHOICES_FILE}.{}.{n}.part", std::process::id()))
        .map(|name| crate::machine::dir(config).join(name))
        .collect();
    for part in &parts {
        std::fs::write(part, "").unwrap();
    }
    parts
}

fn marks(config: &Path) -> usize {
    std::fs::read_dir(folder(config))
        .unwrap()
        .filter(|one| {
            let path = one.as_ref().unwrap().path();
            path.extension().is_some_and(|kind| kind == "moved")
        })
        .count()
}

#[test]
fn a_setup_whose_old_keys_cannot_be_cleared_does_not_come_back_once_it_is_finished() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    let in_the_way = the_old_file_cannot_be_written(config.path());

    let found = all(config.path());

    let [draft] = &found.drafts[..] else {
        panic!("one draft: {found:?}")
    };
    assert_eq!(found.not_read.len(), 1, "and the old file is named");
    assert_eq!(file_now(config.path()), a_whole_setup());
    // Finished: the draft goes.
    a_pool_kept(config.path(), "builds");
    made(config.path(), Some(draft.id()), "builds").unwrap();
    assert!(all(config.path()).drafts.is_empty(), "it came back");
    assert_eq!(
        setup_on::read(config.path()).as_deref(),
        Some("builds"),
        "nor is Pool setup taken off its pool"
    );

    for one in in_the_way {
        std::fs::remove_file(one).unwrap();
    }
    assert!(drafts(config.path()).is_empty());
    assert_eq!(file_now(config.path()).get("kind"), None);
    assert_eq!(marks(config.path()), 0);
}

#[test]
fn a_setup_whose_old_keys_cannot_be_cleared_does_not_come_back_once_it_is_discarded() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    let in_the_way = the_old_file_cannot_be_written(config.path());
    let draft = all(config.path()).drafts.remove(0);

    discard(config.path(), &draft).unwrap();

    assert!(all(config.path()).drafts.is_empty(), "it came back");
    for one in in_the_way {
        std::fs::remove_file(one).unwrap();
    }
    assert!(drafts(config.path()).is_empty());
}

#[test]
fn no_mark_is_left_once_a_setup_is_moved() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    assert_eq!(drafts(config.path()).len(), 1);
    assert_eq!(marks(config.path()), 0);
}

/// An older purlis writes the file under the pools' lock.
#[test]
fn a_setup_is_not_moved_while_the_pools_lock_is_held_and_is_at_the_next_read() {
    let config = config();
    older_file(config.path(), &a_whole_setup());
    let held = runners::lock(config.path());

    let found = all(config.path());

    assert!(found.drafts.is_empty(), "{found:?}");
    let named: Vec<_> = found.not_read.iter().map(|one| &one.path).collect();
    assert_eq!(named, [&old_file(config.path())]);
    assert_eq!(file_now(config.path()), a_whole_setup());
    drop(held);
    assert_eq!(drafts(config.path()).len(), 1);
}
