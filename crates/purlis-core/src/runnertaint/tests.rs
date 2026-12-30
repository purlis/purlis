// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;
use purlis_session_protocol::session::{ProgramKind, RunSandbox};

fn container(digit: char) -> ContainerId {
    ContainerId::new(&digit.to_string().repeat(64)).unwrap()
}

#[test]
fn a_chat_with_no_sandbox_that_holds_its_files_taints_its_runner_and_a_shell_or_browser_never() {
    let by = |backend: &str| RunSandbox::By(backend.to_owned());
    assert!(taints(ProgramKind::Harness, Some(&RunSandbox::Off)));
    assert!(
        taints(ProgramKind::Harness, Some(&by("proxy"))),
        "the proxy holds no files"
    );
    assert!(
        taints(ProgramKind::Harness, None),
        "a host that does not say"
    );
    for held in ["landlock", "bubblewrap", "seatbelt"] {
        assert!(!taints(ProgramKind::Harness, Some(&by(held))), "{held}");
    }
    assert!(
        !taints(ProgramKind::Shell, Some(&RunSandbox::Off)),
        "a person's shell"
    );
    assert!(!taints(ProgramKind::Browser, None));
}

#[test]
fn a_runner_a_chat_ran_on_without_the_sandbox_is_kept_as_one_and_no_other() {
    let config = tempfile::tempdir().unwrap();
    assert!(
        !ran_unsandboxed(config.path(), &container('a')),
        "none kept yet"
    );
    mark(config.path(), &container('a')).unwrap();
    assert!(ran_unsandboxed(config.path(), &container('a')));
    assert!(!ran_unsandboxed(config.path(), &container('b')));
}

#[test]
fn a_record_that_cannot_be_read_counts_every_runner_as_tainted() {
    let config = tempfile::tempdir().unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    for text in [
        "not json",
        r#"{"version": 2, "containers": []}"#,
        r#"{"version": 1, "containers": ["short"]}"#,
        r#"{"version": 1, "containers": [], "more": true}"#,
    ] {
        folder.replace_file(FILE, text.as_bytes()).unwrap();
        assert!(ran_unsandboxed(config.path(), &container('c')), "{text}");
    }
}

#[test]
fn a_runner_no_longer_kept_is_let_go_of_as_another_is_marked() {
    let config = tempfile::tempdir().unwrap();
    mark(config.path(), &container('a')).unwrap();
    mark(config.path(), &container('b')).unwrap();
    // Neither runner is kept in `runners.json`: only the one marked last is kept.
    assert!(!ran_unsandboxed(config.path(), &container('a')));
    assert!(ran_unsandboxed(config.path(), &container('b')));
}

const IMAGE: &str = "ghcr.io/purlis/purlis-runner@sha256:0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

/// Keeps pools `first` and `second` in `runners.json`: `first`'s runner of container `a`
/// draining after an update beside its new one of `b`, and `second`'s of `c`.
fn keep_runners(config: &Path) {
    let row = |name: &str, container: char, extra: serde_json::Value| {
        let mut row = serde_json::json!({
            "name": name,
            "pool": "docker",
            "container": container.to_string().repeat(64),
            "image": IMAGE,
            "user": "10001:10001",
            "home": "/home/purlis",
            "device": format!("01JB0RUNNER000000000000000{}", name.len() % 10),
            "key": "12".repeat(32),
            "paired": 1,
        });
        for (key, value) in extra.as_object().unwrap() {
            row[key] = value.clone();
        }
        row
    };
    let text = serde_json::json!({
        "version": 1,
        "pools": [
            { "name": "first", "kind": "docker", "image": IMAGE },
            { "name": "second", "kind": "docker", "image": IMAGE },
        ],
        "runners": [
            row("first", 'a', serde_json::json!({ "draining": true })),
            row("first-01234567", 'b', serde_json::json!({ "of": "first" })),
            row("second", 'c', serde_json::json!({})),
        ],
    });
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .unwrap()
        .replace_file(crate::machine::RUNNERS_FILE, text.to_string().as_bytes())
        .unwrap();
}

fn the_record(config: &Path) -> Option<String> {
    std::fs::read_to_string(crate::machine::dir(config).join(FILE)).ok()
}

/// A link to a pool reaches whichever of its runners holds its chat, an old one still draining
/// after an update among them, and the window is not told which (#3702): a chat that ran there
/// without the sandbox marks every runner the pool keeps, and a runner of the pool marked leaves
/// the whole pool untrusted.
#[test]
fn a_chat_with_no_sandbox_on_a_pool_marks_every_runner_it_keeps_the_draining_ones_too() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    assert!(!pool_ran_unsandboxed(config.path(), "first"));

    mark_pool(config.path(), "first", &ran(7)).unwrap();
    assert!(
        ran_unsandboxed(config.path(), &container('a')),
        "the draining one"
    );
    assert!(
        ran_unsandboxed(config.path(), &container('b')),
        "the new one"
    );
    assert!(
        !ran_unsandboxed(config.path(), &container('c')),
        "another pool's"
    );
    assert!(pool_ran_unsandboxed(config.path(), "first"));
    assert!(!pool_ran_unsandboxed(config.path(), "second"));
    assert!(
        mark_pool(config.path(), "none", &ran(7)).is_err(),
        "a pool with no runner kept"
    );
}

/// An update while the old runner still drains: a chat that ran without the sandbox on the old
/// one, before the update, leaves the pool untrusted though its new runner was never marked.
#[test]
fn an_old_runner_still_draining_that_was_marked_leaves_its_pool_untrusted_after_an_update() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    mark(config.path(), &container('a')).unwrap();
    assert!(!ran_unsandboxed(config.path(), &container('b')));
    assert!(pool_ran_unsandboxed(config.path(), "first"));
    assert!(!pool_ran_unsandboxed(config.path(), "second"));
}

/// Neither record is ever written over where one cannot be read, and a record of runners that
/// cannot be read leaves every pool untrusted (#3702).
#[test]
fn a_mark_is_refused_and_nothing_written_where_either_record_cannot_be_read() {
    let config = tempfile::tempdir().unwrap();
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();

    folder
        .replace_file(crate::machine::RUNNERS_FILE, b"not json")
        .unwrap();
    assert!(mark(config.path(), &container('a')).is_err());
    assert!(mark_pool(config.path(), "first", &ran(7)).is_err());
    assert_eq!(the_record(config.path()), None, "nothing written");
    assert!(pool_ran_unsandboxed(config.path(), "first"));

    keep_runners(config.path());
    let unreadable = r#"{"version": 2, "containers": []}"#;
    folder.replace_file(FILE, unreadable.as_bytes()).unwrap();
    assert!(mark(config.path(), &container('a')).is_err());
    assert!(mark_pool(config.path(), "first", &ran(7)).is_err());
    assert_eq!(the_record(config.path()).as_deref(), Some(unreadable));
    assert!(pool_ran_unsandboxed(config.path(), "second"), "every pool");
}

#[test]
fn a_chat_with_no_sandbox_on_a_native_host_marks_its_pool_and_no_other() {
    use crate::runners::sshhost::{keep_host_locked, tests as host};
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    for name in ["box", "other"] {
        keep_host_locked(
            config.path(),
            &host::a_pool(name),
            &host::a_runner(name),
            &host::a_desktop(),
            &crate::runners::lock(config.path()),
        )
        .unwrap();
    }
    assert!(!pool_ran_unsandboxed(config.path(), "box"));
    mark_pool(config.path(), "box", &ran(7)).unwrap();
    assert!(pool_ran_unsandboxed(config.path(), "box"));
    assert!(!pool_ran_unsandboxed(config.path(), "other"));
}

/// It is the same machine when it is added again, with what the chat could change in it.
#[test]
fn a_native_host_stays_marked_through_its_removal_another_pools_mark_and_its_return() {
    use crate::runners::sshhost::{keep_host_locked, tests as host};
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    let [the_box, other] = ["box", "other"].map(host::a_runner);
    let kept = |runner: &crate::runners::sshhost::HostKept| {
        keep_host_locked(
            config.path(),
            &host::a_pool(&runner.name),
            runner,
            &host::a_desktop(),
            &crate::runners::lock(config.path()),
        )
        .unwrap();
    };
    kept(&the_box);
    kept(&other);
    mark_pool(config.path(), "box", &ran(7)).unwrap();

    crate::runners::forget_pool(config.path(), "box").unwrap();
    mark_pool(config.path(), "other", &ran(7)).unwrap();
    kept(&the_box);

    assert!(pool_ran_unsandboxed(config.path(), "box"));
}

const PROJECT: &str = "01J9PRJCT00000000000000000";

/// When the tests' starts are lost: a minute before the first test asks.
static LOST_AT: std::sync::LazyLock<u64> = std::sync::LazyLock::new(|| now() - 60);

/// A start of chat `chat` whose answer was lost [`LOST_AT`], by its run, which some host was
/// asked before, sent to no runner that is known.
fn a_lost_start(run: &str, chat: u32) -> LostStart {
    LostStart {
        run: run.to_owned(),
        project: PROJECT.to_owned(),
        root: "/home/ada/app".to_owned(),
        chat,
        at: *LOST_AT,
        instance: instance_of("a host"),
        runner: None,
    }
}

/// The record as it is once `secs` more have passed since its lost starts were sent.
fn time_passes(config: &Path, secs: u64) {
    let mut kept: serde_json::Value =
        serde_json::from_str(&the_record(config).expect("a record")).unwrap();
    for lost in kept["lost"].as_array_mut().expect("a lost start") {
        lost["at"] = (lost["at"].as_u64().unwrap() - secs).into();
    }
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config))
        .unwrap()
        .replace_file(FILE, kept.to_string().as_bytes())
        .unwrap();
}

fn ran(chat: u32) -> Marked {
    Marked {
        cause: Cause::Ran,
        chat: Some(chat),
        at: Some(1_798_427_400),
        root: None,
    }
}

/// Nothing is looser while it is not known what a lost start did (#10845), and once its runner
/// shows it did no harm, the pool is as it was.
#[test]
fn a_lost_start_leaves_its_pool_untrusted_until_it_is_withdrawn() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    mark_lost_start(config.path(), "first", &a_lost_start("R1", 12)).unwrap();

    assert!(pool_ran_unsandboxed(config.path(), "first"));
    assert!(
        ran_unsandboxed(config.path(), &container('a')),
        "the draining one too"
    );
    assert!(ran_unsandboxed(config.path(), &container('b')));
    assert!(!pool_ran_unsandboxed(config.path(), "second"));
    assert_eq!(
        lost_starts(config.path(), "first").unwrap(),
        [a_lost_start("R1", 12)]
    );
    assert!(lost_starts(config.path(), "second").unwrap().is_empty());

    withdraw_lost_start(config.path(), "R1").unwrap();

    assert!(!pool_ran_unsandboxed(config.path(), "first"));
    assert!(!ran_unsandboxed(config.path(), &container('b')));
    assert!(lost_starts(config.path(), "first").unwrap().is_empty());
}

/// Each lost start is settled for itself: another one, or a chat that did run without the
/// sandbox, keeps the pool untrusted.
#[test]
fn a_withdrawn_start_takes_no_other_mark_with_it() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    mark_lost_start(config.path(), "first", &a_lost_start("R1", 12)).unwrap();
    mark_lost_start(config.path(), "first", &a_lost_start("R2", 13)).unwrap();
    withdraw_lost_start(config.path(), "R1").unwrap();
    assert!(
        pool_ran_unsandboxed(config.path(), "first"),
        "R2 is not known"
    );

    mark_pool(config.path(), "first", &ran(14)).unwrap();
    withdraw_lost_start(config.path(), "R2").unwrap();
    assert!(pool_ran_unsandboxed(config.path(), "first"), "chat 14 ran");
}

/// A native SSH host is never let go of once a mark on it is confirmed, so it is the one a start
/// withdrawn matters most for.
#[test]
fn a_native_hosts_lost_start_is_withdrawn_and_a_confirmed_one_outlives_its_removal() {
    use crate::runners::sshhost::{keep_host_locked, tests as host};
    crate::unsteered!();
    let config = tempfile::tempdir().unwrap();
    // One host, which keeps its device id when it is added again.
    let runner = host::a_runner("box");
    let keep = || {
        keep_host_locked(
            config.path(),
            &host::a_pool("box"),
            &runner,
            &host::a_desktop(),
            &crate::runners::lock(config.path()),
        )
        .unwrap();
    };
    keep();
    mark_lost_start(config.path(), "box", &a_lost_start("R1", 12)).unwrap();
    // Not known yet, so its removal does not forget it either.
    crate::runners::forget_pool(config.path(), "box").unwrap();
    keep();
    assert!(pool_ran_unsandboxed(config.path(), "box"));
    withdraw_lost_start(config.path(), "R1").unwrap();
    assert!(!pool_ran_unsandboxed(config.path(), "box"));

    mark_lost_start(config.path(), "box", &a_lost_start("R2", 13)).unwrap();
    confirm_lost_start(config.path(), "R2", Cause::StartLost).unwrap();
    withdraw_lost_start(config.path(), "R2").unwrap();
    crate::runners::forget_pool(config.path(), "box").unwrap();
    keep();
    assert!(pool_ran_unsandboxed(config.path(), "box"), "for good");
}

/// What the window and `purlis pool doctor` say of a pool: which start marked it, when, and why.
#[test]
fn a_mark_says_which_chat_set_it_when_and_why() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    assert_eq!(standing(config.path(), "first"), None);

    mark_lost_start(config.path(), "first", &a_lost_start("R1", 12)).unwrap();
    assert_eq!(
        standing(config.path(), "first"),
        Some(Standing::Checking(a_lost_start("R1", 12)))
    );
    let said = signs_nothing_in_on(config.path(), "first");
    for words in [
        "checking",
        "chat 12 of /home/ada/app",
        "within 10 minutes",
        &on_the(*LOST_AT),
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }
    assert!(!said.contains("Remove the pool"), "{said}");

    confirm_lost_start(config.path(), "R1", Cause::Ran).unwrap();
    assert_eq!(
        standing(config.path(), "first"),
        Some(Standing::Marked(Some(Marked {
            at: Some(*LOST_AT),
            ..ran(12).in_project(Path::new("/home/ada/app"))
        })))
    );
    let said = signs_nothing_in_on(config.path(), "first");
    for words in [
        "chat 12 of /home/ada/app ran there without the sandbox",
        &on_the(*LOST_AT),
        "Remove the pool and add it again",
    ] {
        assert!(said.contains(words), "{words}: {said}");
    }
}

/// A start its runner could not speak for counts as one that ran, and says that it was lost.
#[test]
fn a_start_its_runner_cannot_say_of_is_confirmed_as_lost() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    mark_lost_start(config.path(), "second", &a_lost_start("R1", 12)).unwrap();
    confirm_lost_start(config.path(), "R1", Cause::StartLost).unwrap();
    assert!(lost_starts(config.path(), "second").unwrap().is_empty());
    let said = refused_on(Some(config.path()), "second");
    assert!(said.contains("nothing showed that it did not"), "{said}");
    assert!(said.contains("Remove the pool"), "{said}");
}

/// A record written before marks said why, and one marked with a runner's own mark, read as they
/// did: marked for good, with nothing known of the chat.
#[test]
fn a_mark_from_before_marks_said_why_stays_a_mark() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    let before = format!(r#"{{"version": 1, "containers": ["{}"]}}"#, "c".repeat(64));
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
        .unwrap()
        .replace_file(FILE, before.as_bytes())
        .unwrap();
    assert_eq!(
        standing(config.path(), "second"),
        Some(Standing::Marked(None))
    );
    // Another pool's lost start, come and gone, leaves it as it was.
    mark_lost_start(config.path(), "first", &a_lost_start("R1", 12)).unwrap();
    withdraw_lost_start(config.path(), "R1").unwrap();
    assert_eq!(
        standing(config.path(), "second"),
        Some(Standing::Marked(None))
    );
}

/// A lost start this cannot read, or cannot tell from a harmless one, is never dropped.
#[test]
fn a_record_whose_lost_starts_cannot_be_read_counts_every_runner() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    let folder =
        purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path())).unwrap();
    for text in [
        r#"{"version": 1, "containers": [], "lost": [{"run": "R1"}]}"#,
        r#"{"version": 1, "containers": [], "why": [{"runner": "short", "cause": "ran"}]}"#,
    ] {
        folder.replace_file(FILE, text.as_bytes()).unwrap();
        assert_eq!(
            standing(config.path(), "first"),
            Some(Standing::NotReadable)
        );
        assert!(withdraw_lost_start(config.path(), "R1").is_err());
        assert_eq!(the_record(config.path()).as_deref(), Some(text));
    }
}

/// It says nothing of whether there are any, so a window goes on holding the pool untrusted.
#[test]
fn a_record_that_cannot_be_read_says_nothing_of_its_lost_starts() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    assert_eq!(lost_starts(config.path(), "first"), Some(Vec::new()));
    purlis_same_user::PrivateDirectory::open(&crate::machine::dir(config.path()))
        .unwrap()
        .replace_file(FILE, b"not json")
        .unwrap();
    assert_eq!(lost_starts(config.path(), "first"), None);
    let said = signs_nothing_in_on(config.path(), "first");
    assert!(said.contains(FILE), "{said}");
}

/// A mark may be withdrawn for ten minutes after the start was sent. Past them it is one like any
/// other, also where nobody asked of it meanwhile: a project's folder that is moved or deleted
/// leaves no pool, and no native host, being checked for ever.
#[test]
fn a_lost_start_not_known_of_within_ten_minutes_is_a_mark_for_good() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    mark_lost_start(config.path(), "second", &a_lost_start("R1", 12)).unwrap();
    time_passes(config.path(), 8 * 60);
    assert!(matches!(
        standing(config.path(), "second"),
        Some(Standing::Checking(_))
    ));

    time_passes(config.path(), 2 * 60);
    let Some(Standing::Marked(Some(marked))) = standing(config.path(), "second") else {
        panic!("{:?}", standing(config.path(), "second"));
    };
    assert_eq!((marked.cause, marked.chat), (Cause::StartLost, Some(12)));
    let said = signs_nothing_in_on(config.path(), "second");
    assert!(said.contains("Remove the pool"), "{said}");

    withdraw_lost_start(config.path(), "R1").unwrap();
    assert!(
        pool_ran_unsandboxed(config.path(), "second"),
        "nothing said after them takes it away"
    );
    assert!(lost_starts(config.path(), "second").unwrap().is_empty());
}

/// A clock set back leaves no start to come that could be withdrawn for longer.
#[test]
fn a_lost_start_dated_past_the_ten_minutes_to_come_is_a_mark_for_good() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    let to_come = LostStart {
        at: now() + 3600,
        ..a_lost_start("R1", 12)
    };
    mark_lost_start(config.path(), "first", &to_come).unwrap();
    assert!(matches!(
        standing(config.path(), "first"),
        Some(Standing::Marked(Some(_)))
    ));
}

/// No host was asked before it, or it was sent without the sandbox: nothing is waited for.
#[test]
fn a_lost_start_no_host_can_speak_for_is_a_mark_from_the_first() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    let start = LostStart {
        instance: instance_of(""),
        ..a_lost_start("R1", 12)
    };
    mark_lost_start(config.path(), "first", &start).unwrap();
    withdraw_lost_start(config.path(), "R1").unwrap();
    assert!(matches!(
        standing(config.path(), "first"),
        Some(Standing::Marked(Some(_)))
    ));
}

/// Only the runner a start was sent to is marked for it, by the name a link to it reports, and
/// none at all once that runner has gone.
#[test]
fn a_lost_start_marks_only_the_runner_it_was_sent_to() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    let kept = kept_runners(config.path()).unwrap();
    let [one, other] = ['a', 'b'].map(|id| {
        let id = container(id);
        kept.iter().find(|kept| kept.id == id.as_str()).unwrap()
    });
    let reached = |reached: &str| runner_reached(config.path(), "first", reached);
    assert_eq!(reached(&one.reached), Some(one.sent_to()));
    let (unkeyed, _) = other.reached.split_once('@').unwrap();
    assert_eq!(reached(unkeyed), Some(other.sent_to()));
    assert_eq!(reached(&format!("{unkeyed}@another-key")), None);
    assert_eq!(runner_reached(config.path(), "second", &one.reached), None);

    let sent = |run: &str, runner: SentTo| LostStart {
        runner: Some(runner),
        ..a_lost_start(run, 12)
    };
    let gone = SentTo {
        id: "e".repeat(64),
        native: false,
    };
    mark_lost_start(config.path(), "first", &sent("R1", gone)).unwrap();
    assert_eq!(standing(config.path(), "first"), None);

    mark_lost_start(config.path(), "first", &sent("R2", one.sent_to())).unwrap();
    assert!(ran_unsandboxed(config.path(), &container('a')));
    assert!(!ran_unsandboxed(config.path(), &container('b')));
    confirm_lost_start(config.path(), "R2", Cause::StartLost).unwrap();
    assert!(ran_unsandboxed(config.path(), &container('a')));
    assert!(!ran_unsandboxed(config.path(), &container('b')));
}

/// An answer that comes late and says the chat ran without the sandbox marks the runner it was sent
/// to alone, also where the start was never kept as lost, as a cancelled one is not.
#[test]
fn a_late_answer_marks_only_the_runner_its_start_was_sent_to() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    let start = LostStart {
        runner: runner_reached(
            config.path(),
            "first",
            &kept_runners(config.path())
                .unwrap()
                .into_iter()
                .find(|kept| kept.id == container('a').as_str())
                .unwrap()
                .reached,
        ),
        ..a_lost_start("R1", 12)
    };
    assert!(start.runner.is_some(), "the runner is known");
    mark_late_start(config.path(), "first", &start, Cause::Ran).unwrap();
    assert!(ran_unsandboxed(config.path(), &container('a')));
    assert!(!ran_unsandboxed(config.path(), &container('b')));
    let Some(Standing::Marked(Some(marked))) = standing(config.path(), "first") else {
        panic!("{:?}", standing(config.path(), "first"));
    };
    assert_eq!((marked.cause, marked.chat), (Cause::Ran, Some(12)));
}

/// What a host calls itself is never written here, only its digest.
#[test]
fn a_hosts_name_is_kept_only_as_its_digest() {
    let config = tempfile::tempdir().unwrap();
    keep_runners(config.path());
    mark_lost_start(config.path(), "first", &a_lost_start("R1", 12)).unwrap();
    let kept = the_record(config.path()).unwrap();
    assert!(!kept.contains("a host"), "{kept}");
    assert!(kept.contains(&instance_of("a host").unwrap()), "{kept}");
}
