// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! Auto-save's quiet period, driven by a made-up clock (charter-app#296).

use super::*;
use crate::planesave::Settings;

fn plane(toml: &str) -> Plane {
    Settings::from_text(Some(toml), None).plane
}

fn standing(stage: Stage, changed: &[&str], pushes: bool) -> Standing {
    Standing {
        stage,
        changed: changed.iter().map(|s| (*s).to_owned()).collect(),
        ahead: Some(0),
        pr: None,
        blocked: None,
        branch: "main".into(),
        pushes,
        behind: Some(0),
        push_failed: None,
        conflicts: Vec::new(),
        conflict_keys: std::collections::BTreeMap::new(),
        notice: None,
        tracked: false,
        head: String::new(),
        held: Vec::new(),
        waiting: Vec::new(),
        waits_on: Vec::new(),
        waits_beside: false,
        resolve_offered: false,
        stopped_by: None,
        merge: None,
        stale: None,
    }
}

const PUSH: &str = "[plane]\nmode = \"push\"\n";

#[test]
fn a_change_left_alone_for_the_quiet_period_is_saved_once() {
    let at = Instant::now();
    let plane = plane(PUSH);
    let changed = standing(Stage::Changed, &["a.md"], true);
    let mut quiet = Quiet::default();

    assert_eq!(quiet.tick(at, &plane, &changed, "a1"), Decision::Wait);
    assert_eq!(
        quiet.tick(at + Duration::from_secs(29), &plane, &changed, "a1"),
        Decision::Wait
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(30), &plane, &changed, "a1"),
        Decision::Save
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(31), &plane, &changed, "a1"),
        Decision::Wait,
        "saved once, not every tick"
    );
}

#[test]
fn another_change_starts_the_quiet_period_again() {
    let at = Instant::now();
    let plane = plane(PUSH);
    let changed = standing(Stage::Changed, &["a.md"], true);
    let mut quiet = Quiet::default();

    quiet.tick(at, &plane, &changed, "a1");
    assert_eq!(
        quiet.tick(at + Duration::from_secs(25), &plane, &changed, "a2"),
        Decision::Wait
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(50), &plane, &changed, "a2"),
        Decision::Wait
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(55), &plane, &changed, "a2"),
        Decision::Save
    );
}

#[test]
fn the_quiet_period_is_the_one_the_settings_name() {
    let at = Instant::now();
    let plane = plane("[plane]\nmode = \"push\"\nautosave_after = \"2m\"\n");
    let changed = standing(Stage::Changed, &["a.md"], true);
    let mut quiet = Quiet::default();

    quiet.tick(at, &plane, &changed, "a1");
    assert_eq!(
        quiet.tick(at + Duration::from_secs(119), &plane, &changed, "a1"),
        Decision::Wait
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(120), &plane, &changed, "a1"),
        Decision::Save
    );
}

#[test]
fn a_save_that_did_not_settle_the_plane_is_tried_again_after_five_minutes_not_thirty_seconds() {
    let at = Instant::now();
    let plane = plane(PUSH);
    // Committed and not pushed — the remote is down — and still the same after the save.
    let unpushed = standing(Stage::Committed, &[], true);
    let mut quiet = Quiet::default();

    quiet.tick(at, &plane, &unpushed, "c1");
    assert_eq!(
        quiet.tick(at + Duration::from_secs(30), &plane, &unpushed, "c1"),
        Decision::Save
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(90), &plane, &unpushed, "c1"),
        Decision::Wait
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(329), &plane, &unpushed, "c1"),
        Decision::Wait
    );
    assert_eq!(
        quiet.tick(at + Duration::from_secs(330), &plane, &unpushed, "c1"),
        Decision::Save
    );
}

#[test]
fn auto_save_pauses_while_the_plane_is_blocked() {
    let at = Instant::now();
    let plane = plane(PUSH);
    let blocked = standing(Stage::Blocked, &["a.md"], true);
    let mut quiet = Quiet::default();
    for s in [0, 30, 600] {
        assert_eq!(
            quiet.tick(at + Duration::from_secs(s), &plane, &blocked, "b"),
            Decision::Wait
        );
    }
}

#[test]
fn a_plane_that_names_no_mode_or_turned_auto_save_off_is_never_saved_by_itself() {
    let at = Instant::now();
    let changed = standing(Stage::Changed, &["a.md"], true);
    for toml in [
        "",
        "[memory]\nshare = \"local\"\n",
        "[plane]\nmode = \"off\"\n",
        "[plane]\nmode = \"push\"\nautosave = false\n",
    ] {
        let plane = plane(toml);
        let mut quiet = Quiet::default();
        for s in [0, 30, 600] {
            assert_eq!(
                quiet.tick(at + Duration::from_secs(s), &plane, &changed, "a1"),
                Decision::Wait,
                "{toml:?}"
            );
        }
    }
}

#[test]
fn commits_a_save_would_not_push_are_not_worth_a_save() {
    let at = Instant::now();
    let plane = plane("[plane]\nmode = \"commit\"\n");
    let committed = standing(Stage::Committed, &[], false);
    let mut quiet = Quiet::default();
    for s in [0, 30, 600] {
        assert_eq!(
            quiet.tick(at + Duration::from_secs(s), &plane, &committed, "c"),
            Decision::Wait
        );
    }
}

// -- a workspace repo (charter-app#299) ------------------------------------------------- //

fn repo(toml: &str) -> crate::planesave::Repo {
    Settings::from_text(Some(toml), None).repo("widget")
}

fn repo_standing(stage: Stage, changed: u32) -> crate::reposave::Standing {
    crate::reposave::Standing {
        name: "widget".into(),
        mode: crate::planesave::Mode::Pr,
        mode_from: "charter.toml",
        autosave: true,
        stage,
        branch: Some("feature/x".into()),
        changed,
        held: 0,
        ahead: None,
        pr: None,
        merge: None,
        blocked: None,
        head: Some("0123456".into()),
        pushes: true,
    }
}

#[test]
fn a_repo_is_never_saved_by_itself_unless_its_table_turns_auto_save_on() {
    let at = Instant::now();
    let changed = repo_standing(Stage::Changed, 1);
    for toml in [
        "",
        "[repos.widget]\nmode = \"push\"\n",
        "[repos.widget]\nautosave = true\nmode = \"off\"\n",
    ] {
        let mut quiet = Quiet::default();
        for s in [0, 31, 400, 4000] {
            assert_eq!(
                quiet.tick_repo(at + Duration::from_secs(s), &repo(toml), &changed),
                Decision::Wait,
                "{toml:?}"
            );
        }
    }
}

#[test]
fn a_repo_with_auto_save_on_is_saved_after_its_own_quiet_period() {
    let at = Instant::now();
    let on = repo("[repos.widget]\nmode = \"pr\"\nautosave = true\nautosave_after = \"2m\"\n");
    let changed = repo_standing(Stage::Changed, 1);
    let mut quiet = Quiet::default();

    assert_eq!(quiet.tick_repo(at, &on, &changed), Decision::Wait);
    assert_eq!(
        quiet.tick_repo(at + Duration::from_secs(119), &on, &changed),
        Decision::Wait
    );
    assert_eq!(
        quiet.tick_repo(at + Duration::from_secs(120), &on, &changed),
        Decision::Save
    );
    // Blocked pauses it.
    let mut quiet = Quiet::default();
    let blocked = repo_standing(Stage::Blocked, 1);
    quiet.tick_repo(at, &on, &blocked);
    assert_eq!(
        quiet.tick_repo(at + Duration::from_secs(600), &on, &blocked),
        Decision::Wait
    );
}

// -- a workspace repo at quit (charter-app#299) ------------------------------------------ //

/// A plane saying `toml`, and a clone `alpha/widget` on `main` with one commit and no remote.
fn quitting_clone(toml: &str) -> (tempfile::TempDir, std::path::PathBuf, crate::repos::Repo) {
    let dir = tempfile::tempdir().unwrap();
    let plane = dir.path().canonicalize().unwrap().join("plane");
    std::fs::create_dir_all(&plane).unwrap();
    std::fs::write(plane.join("charter.toml"), toml).unwrap();
    let clone = plane.join("workspaces/alpha/widget");
    std::fs::create_dir_all(&clone).unwrap();
    for args in [
        &["init", "-q", "-b", "main", "."][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
    ] {
        assert!(crate::testgit::run(&clone, args).ok(), "git {args:?}");
    }
    std::fs::write(clone.join("README.md"), "one\n").unwrap();
    for args in [&["add", "-A"][..], &["commit", "-q", "-m", "one"]] {
        assert!(crate::testgit::run(&clone, args).ok(), "git {args:?}");
    }
    let repo = crate::repos::Repo {
        name: "widget".into(),
        path: clone,
    };
    (dir, plane, repo)
}

fn head_of(clone: &std::path::Path) -> String {
    crate::testgit::run(clone, &["rev-parse", "HEAD"]).out
}

const COMMIT_ON: &str = "[repos.widget]\nmode = \"commit\"\nautosave = true\n";

#[test]
fn quitting_commits_what_a_repo_with_auto_save_on_had_changed() {
    let (_dir, plane, repo) = quitting_clone(COMMIT_ON);
    std::fs::write(repo.path.join("a.md"), "a").unwrap();
    let before = head_of(&repo.path);

    let got = repo_at_quit(&plane, "alpha", &repo, &[], Duration::from_secs(20));

    assert_eq!(got, AtQuit::Committed);
    assert_ne!(head_of(&repo.path), before, "the change was not committed");
    let tracked = crate::testgit::run(&repo.path, &["ls-files", "a.md"]).out;
    assert_eq!(tracked.trim(), "a.md");
}

#[test]
fn quitting_does_nothing_to_a_repo_with_auto_save_on_and_nothing_to_save() {
    let (_dir, plane, repo) = quitting_clone(COMMIT_ON);
    let before = head_of(&repo.path);

    let got = repo_at_quit(&plane, "alpha", &repo, &[], Duration::from_secs(20));

    assert_eq!(got, AtQuit::Nothing);
    assert_eq!(head_of(&repo.path), before);
}

#[test]
fn quitting_with_only_commits_to_push_pushes_them_without_a_commit_attempt_first() {
    let (dir, plane, repo) = quitting_clone("[repos.widget]\nmode = \"push\"\nautosave = true\n");
    // `origin` in the SSH form charter recognises, mapped by the clone's own config onto a
    // local bare repository — the way `reposave`'s tests reach theirs, never the network.
    let bare = dir
        .path()
        .canonicalize()
        .unwrap()
        .join("forge/acme/widget.git");
    std::fs::create_dir_all(&bare).unwrap();
    assert!(crate::testgit::run(&bare, &["init", "-q", "--bare", "-b", "main", "."]).ok());
    let base = format!("file://{}/", bare.parent().unwrap().display());
    for args in [
        vec!["remote", "add", "origin", "git@github.com:acme/widget.git"],
        vec![
            "config",
            &format!("url.{base}.insteadOf"),
            "https://github.com/acme/",
        ],
    ] {
        assert!(crate::testgit::run(&repo.path, &args).ok(), "git {args:?}");
    }
    let head = head_of(&repo.path);

    let got = repo_at_quit(&plane, "alpha", &repo, &[], Duration::from_secs(20));

    assert_eq!(got, AtQuit::Pushed);
    let pushed = crate::testgit::run(&bare, &["rev-parse", "main"]).out;
    assert_eq!(pushed.trim(), head.trim());
    // One save, the push: a clean tree is not first put through a commit that has nothing
    // to commit.
    let lines = crate::planegit::journal(&plane);
    assert_eq!(lines.len(), 1, "{lines:?}");
}

// --------------------------------------------------------------------------------------- //
// when the app looks again at an open pull request (ADR 0051, amended 2026-10-13)           //
// --------------------------------------------------------------------------------------- //

/// The seconds, from `start`, at which `looks` says a look is due, asked every two seconds as
/// the worker asks, for `span` seconds.
fn looked_at(looks: &mut Looks, start: Instant, head: &str, span: u64) -> Vec<u64> {
    (0..=span)
        .step_by(2)
        .filter(|s| looks.due(start + Duration::from_secs(*s), head, None, false))
        .collect()
}

#[test]
fn a_new_request_is_first_looked_at_once_its_checks_could_have_started() {
    let start = Instant::now();
    let mut looks = Looks::default();
    let wait = (crate::forge::pr::SETTLE + LOOK_MARGIN).as_secs();
    let seen = looked_at(&mut looks, start, "abc", wait + 10);
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert!(seen[0] >= wait && seen[0] <= wait + 2, "{seen:?}");

    // A head pushed a while ago (the app was closed) is looked at at once.
    let mut late = Looks::default();
    assert!(late.due(start, "abc", Some(Duration::from_secs(3600)), false));
}

#[test]
fn looks_back_off_to_every_five_minutes_and_stop_after_two_hours() {
    let start = Instant::now();
    let mut looks = Looks::default();
    let seen = looked_at(&mut looks, start, "abc", 4 * 60 * 60);
    let gaps: Vec<u64> = seen.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert_eq!(&gaps[..4], [60, 120, 240, 300], "{seen:?}");
    assert!(gaps[4..].iter().all(|gap| *gap == 300), "{gaps:?}");
    assert!(
        *seen.last().unwrap() <= LOOK_FOR.as_secs(),
        "it kept looking past its bound: {seen:?}"
    );
    // Never a busy poll: about thirty looks in all.
    assert!(seen.len() <= 32, "{}", seen.len());
}

#[test]
fn the_window_coming_back_asks_for_one_more_look_and_never_more_than_one_a_minute() {
    let start = Instant::now();
    let at = |s: u64| start + Duration::from_secs(s);
    let mut looks = Looks::default();
    // Before the checks could have started, focus does not look: it would only wait.
    assert!(!looks.due(at(0), "abc", None, true));
    assert!(!looks.due(at(10), "abc", None, true));
    let all = looked_at(&mut looks, start, "abc", 3 * 60 * 60);
    assert!(!all.is_empty());
    // Long after the two hours, a person coming back is a reason to look again.
    let later = 5 * 60 * 60;
    assert!(!looks.due(at(later), "abc", None, false));
    assert!(looks.due(at(later), "abc", None, true));
    assert!(
        !looks.due(at(later + 30), "abc", None, true),
        "within a minute"
    );
    assert!(looks.due(at(later + 61), "abc", None, true));
}

#[test]
fn the_next_save_pushed_onto_the_request_starts_the_looks_over() {
    let start = Instant::now();
    let mut looks = Looks::default();
    let first = looked_at(&mut looks, start, "abc", 600);
    assert!(first.len() >= 3, "{first:?}");
    // A new head at ten minutes: its own wait, then its own back-off.
    let again = start + Duration::from_secs(600);
    let second = looked_at(&mut looks, again, "def", 200);
    let wait = (crate::forge::pr::SETTLE + LOOK_MARGIN).as_secs();
    assert!(second[0] >= wait, "{second:?}");
    assert_eq!(second[1] - second[0], 60, "{second:?}");
}

// -- a root write in flight at quit (#5824 F9) --------------------------------------------- //

/// A save in flight in the plane at `root`: it holds the plane's claim for `for_`, then commits
/// a file, as a save's last root step does, and lets go. Answers when it let go.
fn a_save_in_flight(root: &std::path::Path, for_: Duration) -> std::thread::JoinHandle<Instant> {
    let root = root.to_path_buf();
    let (held, holding) = std::sync::mpsc::channel();
    let saving = std::thread::spawn(move || {
        let claim = crate::planegit::Claim::of(&root).expect("the claim");
        held.send(()).unwrap();
        std::thread::sleep(for_);
        std::fs::write(root.join("in-flight.md"), "saved").unwrap();
        for args in [&["add", "-A"][..], &["commit", "-q", "-m", "in flight"]] {
            assert!(crate::testgit::run(&root, args).ok(), "git {args:?}");
        }
        drop(claim);
        Instant::now()
    });
    holding.recv().unwrap();
    saving
}

#[test]
fn quit_waits_for_a_save_in_flight_and_never_kills_it() {
    let (_dir, _plane, repo) = quitting_clone(COMMIT_ON);
    let saving = a_save_in_flight(&repo.path, Duration::from_millis(700));
    let ended = std::sync::Mutex::new(None);

    let stopped = end_savers_once_no_root_write_runs(
        std::slice::from_ref(&repo.path),
        Duration::from_secs(20),
        &|| *ended.lock().unwrap() = Some(Instant::now()),
    );

    let let_go = saving.join().expect("the save in flight finished");
    assert!(stopped);
    let ended = ended.lock().unwrap().expect("the savers were ended");
    assert!(
        ended >= let_go,
        "the savers were ended while the save was writing"
    );
    let saved = crate::testgit::run(&repo.path, &["log", "-1", "--format=%s"]).out;
    assert_eq!(
        saved.trim(),
        "in flight",
        "the save in flight finished its commit"
    );
    assert!(!repo.path.join(".git/index.lock").exists());
}

#[test]
fn quit_ends_no_saver_while_a_root_write_outlasts_its_bound() {
    let (_dir, _plane, repo) = quitting_clone(COMMIT_ON);
    let saving = a_save_in_flight(&repo.path, Duration::from_millis(1500));
    let ended = std::sync::atomic::AtomicBool::new(false);
    let started = Instant::now();

    let stopped = end_savers_once_no_root_write_runs(
        std::slice::from_ref(&repo.path),
        Duration::from_millis(300),
        &|| ended.store(true, std::sync::atomic::Ordering::SeqCst),
    );

    assert!(!stopped);
    assert!(
        started.elapsed() < Duration::from_millis(1400),
        "it waited past its bound"
    );
    assert!(
        !ended.load(std::sync::atomic::Ordering::SeqCst),
        "a saver writing was ended"
    );
    saving.join().expect("the save in flight finished");
    let saved = crate::testgit::run(&repo.path, &["log", "-1", "--format=%s"]).out;
    assert_eq!(saved.trim(), "in flight");
}
