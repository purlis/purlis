// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

#[test]
fn the_inbox_gets_charters_words_for_each_alert() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(
        root.join("charter.toml"),
        "schema = 1\n\n[persona]\ndefault = \"ghost\"\n",
    )
    .unwrap();
    let (alerts, stopped) = rows(&root);
    assert_eq!(stopped, None);
    assert_eq!(alerts.len(), 1, "{alerts:?}");
    assert_eq!(alerts[0].severity, "warn");
    assert_eq!(alerts[0].subject, "front door");
    assert_eq!(alerts[0].detail, "ghost — no such persona");
    assert_eq!(
        alerts[0].way,
        AlertWay::Settings {
            group: "project.general".to_owned(),
            setting: Some("project.general.persona.default".to_owned()),
        }
    );
}

/// #9793: a repository whose work did not come back from a pool is one row, until it can.
#[cfg(unix)]
#[test]
fn the_inbox_says_once_that_work_did_not_come_back_from_a_pool() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    let rel = "workspaces/app/web";
    std::fs::create_dir_all(root.join(rel).join(".git")).unwrap();
    let mine = || -> Vec<AlertRow> {
        let mut all = rows(&root).0;
        all.retain(|row| row.subject == NOT_FETCHED);
        all
    };
    assert!(mine().is_empty());

    crate::runnercode::refused_for_tests(&root, rel, "inbox-pool", "one");

    let said = mine();
    assert_eq!(said.len(), 1, "{said:?}");
    assert_eq!(said[0].severity, "warn");
    assert!(said[0].detail.contains("pool inbox-pool"), "{said:?}");
    assert_eq!(
        said[0].way,
        AlertWay::Settings {
            group: "project.runs".to_owned(),
            setting: None,
        }
    );

    crate::runnercode::pool_gone(&[&root], "inbox-pool");
    assert!(mine().is_empty());
}

fn merge(state: &str) -> crate::saving::SaveMerge {
    crate::saving::SaveMerge {
        state: state.to_owned(),
        why: "1 check failed: lint".to_owned(),
        checks: vec![crate::saving::FailedCheck {
            name: "lint".to_owned(),
            url: None,
        }],
        needs: None,
        number: Some("#12".to_owned()),
        shown: "red - lint".to_owned(),
    }
}

#[test]
fn a_red_request_is_an_inbox_alert_with_its_two_answers_until_it_merges_or_goes_green() {
    const PR: &str = "https://github.com/acme/api/pull/12";
    let red = merge("red");
    let row = request_red(
        (None, None),
        "pull request",
        Some(PR),
        Some("main"),
        true,
        Some(&red),
    )
    .expect("a red request is said");
    assert_eq!(
        (row.severity.as_str(), row.subject.as_str()),
        ("bad", "save-request-red")
    );
    assert_eq!(
        row.detail,
        "the pull request #12 of this project is red, so purlis did not merge it: 1 check \
         failed: lint"
    );
    assert_eq!(
        row.way,
        AlertWay::SaveRequest {
            workspace: None,
            repo: None,
            name: "this project".to_owned(),
            request: "pull request".to_owned(),
            pr: PR.to_owned(),
            target: Some("main".to_owned()),
            autosave: true,
            merge: Box::new(red.clone()),
        }
    );
    // A repo's names the repo, and where its answers go.
    let repos = request_red(
        (Some("alpha"), Some("api")),
        "merge request",
        Some(PR),
        None,
        false,
        Some(&red),
    )
    .expect("said");
    assert!(
        repos
            .detail
            .starts_with("the merge request #12 of api is red"),
        "{}",
        repos.detail
    );
    assert!(matches!(
        &repos.way,
        AlertWay::SaveRequest { workspace: Some(ws), repo: Some(repo), .. }
            if ws == "alpha" && repo == "api"
    ));
    // It goes when the request merges or its checks pass, and waiting is no trouble.
    for state in ["waiting", "queued", "cannot-merge", "merged"] {
        let not_red = merge(state);
        assert!(
            request_red(
                (None, None),
                "pull request",
                Some(PR),
                None,
                true,
                Some(&not_red)
            )
            .is_none(),
            "{state}"
        );
    }
    assert!(request_red((None, None), "pull request", Some(PR), None, true, None).is_none());
    assert!(request_red((None, None), "pull request", None, None, true, Some(&red)).is_none());
}

#[test]
fn a_project_whose_saves_merge_nothing_is_asked_about_no_request() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("charter.toml"),
        "[plane]\nmode = \"commit\"\n",
    )
    .unwrap();
    assert!(requests_red(dir.path()).is_empty());
}

/// **Each row carries its way out** (NO-6, #1238): where the window mends it, by the core's
/// own kind of alert rather than by its words.
#[test]
fn each_kind_of_alert_has_its_way_out() {
    // On the version lock's own control (#1289).
    let general = AlertWay::Settings {
        group: "project.general".to_owned(),
        setting: Some("project.general.charter.version".to_owned()),
    };
    let way = |alert: alerts::Alert| way_out(&alert);
    assert_eq!(
        way(alerts::Alert::PinBesideDev {
            pinned: "1.0.0".into()
        }),
        general
    );
    assert_eq!(
        way(alerts::Alert::PinDrift {
            running: "2.0.0".into(),
            pinned: "1.0.0".into()
        }),
        general
    );
    // The same fix id `purlis doctor --fix` takes, so the Inbox and the CLI do one thing.
    assert_eq!(
        way(alerts::Alert::Reinit {
            stale: vec!["ide".into()]
        }),
        AlertWay::Fix {
            id: crate::doctor::DoctorFix::WorkspaceReinit
        }
    );
    assert_eq!(
        way(alerts::Alert::NestedPlane {
            inner: "/home/dev/outer/workspaces/inner".into(),
            outer: "/home/dev/outer".into(),
        }),
        AlertWay::OpenProject {
            path: "/home/dev/outer".to_owned()
        }
    );
    assert_eq!(
        way(alerts::Alert::PlaneRoot {
            name: "plane".into(),
            dirty: false,
            detached: true,
            off: None,
            memory: None,
        }),
        AlertWay::Saving
    );
}

#[test]
fn a_reading_that_stopped_says_why_and_keeps_what_it_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n[[[ not toml\n").unwrap();
    let (alerts, stopped) = rows(&root);
    assert!(stopped.is_some(), "{alerts:?}");
    assert!(alerts.is_empty());
}

#[test]
fn the_inbox_leaves_to_the_save_indicator_what_it_already_says_about_the_plane_root() {
    let dirty = alerts::Alert::PlaneRoot {
        name: "plane".into(),
        dirty: true,
        detached: false,
        off: None,
        memory: Some(alerts::Memory::NotPushed),
    };
    assert_eq!(beside_the_indicator(&dirty), None);

    let off = alerts::Alert::PlaneRoot {
        name: "plane".into(),
        dirty: true,
        detached: false,
        off: Some(("work".into(), "main".into())),
        memory: Some(alerts::Memory::NotPushed),
    };
    assert_eq!(
        beside_the_indicator(&off),
        Some(alerts::Alert::PlaneRoot {
            name: "plane".into(),
            dirty: false,
            detached: false,
            off: Some(("work".into(), "main".into())),
            memory: None,
        })
    );
}

fn blocked_plane(detail: &str, at: f64) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"push\"\n").unwrap();
    for args in [
        &["init", "-q"][..],
        &["add", "-A"],
        &["-c", "commit.gpgsign=false", "commit", "-q", "-m", "one"],
    ] {
        let mut command = std::process::Command::new("git");
        command
            .arg("-C")
            .arg(root)
            .args(args)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_AUTHOR_NAME", "t")
            .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
            .env("GIT_COMMITTER_NAME", "t")
            .env("GIT_COMMITTER_EMAIL", "t@example.invalid");
        purlis_core::forklock::output(&mut command).expect("git runs");
    }
    let journal = purlis_core::planegit::journal_path(root);
    std::fs::create_dir_all(journal.parent().unwrap()).unwrap();
    std::fs::write(
        journal,
        format!(
            "{}\n",
            serde_json::json!({"at": at, "outcome": "blocked", "detail": detail})
        ),
    )
    .unwrap();
    dir
}

#[test]
fn each_held_file_has_one_row_keys_first_and_red_and_the_block_stays_apart() {
    let dir = blocked_plane("an earlier save's", now());
    let memory = dir.path().join("personas/steward/memory");
    std::fs::create_dir_all(&memory).unwrap();
    std::fs::write(memory.join("a.md"), "password: hunter2is\n").unwrap();
    std::fs::write(
        memory.join("m.md"),
        // Split, so the commit scan reads no whole token in this file; the value is the same.
        concat!("use ghp", "_0123456789abcdefghijklmnopqrstuvwxyz\n"),
    )
    .unwrap();

    assert!(save_blocked(dir.path(), now()).is_none());
    let rows = held_files(dir.path());

    // Asserted without printing a row: its detail is about a file that holds a token.
    assert_eq!(rows.len(), 2);
    let of = |n: usize| (rows[n].severity.as_str(), rows[n].way.clone());
    let way = |name: &str| AlertWay::HeldFile {
        path: format!("personas/steward/memory/{name}"),
        title: format!("{name} held back"),
    };
    assert!(of(0) == ("bad", way("m.md")));
    assert!(of(1) == ("warn", way("a.md")));
    assert!(
        rows[0]
            .detail
            .starts_with("personas/steward/memory/m.md, line 1, holds a")
    );
    assert!(
        rows[1]
            .detail
            .starts_with("personas/steward/memory/a.md, line 1, may hold a credential")
    );
}

#[test]
fn a_held_file_an_incoming_commit_changes_is_the_one_row_and_red() {
    let far = tempfile::tempdir().unwrap();
    let dir = blocked_plane("an earlier save's", now() - 2.0 * BLOCKED_FOR);
    let root = dir.path();
    let memory = root.join("personas/steward/memory");
    std::fs::create_dir_all(&memory).unwrap();
    let note = memory.join("a.md");
    std::fs::write(&note, "calm\n").unwrap();
    git_in(root, &["branch", "-M", "main"]);
    git_in(root, &["add", "personas"]);
    let commit = ["-c", "commit.gpgsign=false", "commit", "-q", "-am"];
    git_in(root, &[&commit[..], &["two"]].concat());
    git_in(far.path(), &["init", "-q", "--bare", "-b", "main"]);
    let origin = far.path().to_str().unwrap();
    git_in(root, &["remote", "add", "origin", origin]);
    // A teammate's commit to the same file, which this project has fetched and not taken.
    std::fs::write(&note, "theirs\n").unwrap();
    git_in(root, &[&commit[..], &["three"]].concat());
    git_in(root, &["push", "-q", "origin", "main"]);
    git_in(root, &["fetch", "-q", "origin"]);
    git_in(root, &["reset", "-q", "--hard", "HEAD~1"]);
    std::fs::write(&note, "password: hunter2is\n").unwrap();
    // The project's remote is a forge's: only then does a save push there.
    let forge = "https://github.com/acme/plane.git";
    git_in(root, &["remote", "set-url", "origin", forge]);
    let standing = purlis_core::planegit::standing(root);
    assert_eq!(
        standing.waits_on,
        ["personas/steward/memory/a.md"],
        "the premise: every push waits on it"
    );

    assert!(
        save_blocked(root, now()).is_none(),
        "one entry, the file's own"
    );
    let rows = held_files(root);
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].severity, "bad");
    let way = AlertWay::HeldFile {
        path: "personas/steward/memory/a.md".to_owned(),
        title: "Saves not reaching the team".to_owned(),
    };
    assert!(rows[0].way == way);
    assert!(rows[0].detail.ends_with(
        "may hold a credential, and an incoming commit changes it too. Saves stay on this \
         machine until you settle it."
    ));
}

#[test]
fn a_held_file_whose_index_an_incoming_commit_changes_is_not_said_to_be_changed() {
    use purlis_core::planegit::{HeldFile, HeldFor};
    let one = HeldFile {
        path: "memory/a.md".to_owned(),
        reason: HeldFor::Value,
        found: Vec::new(),
        was: None,
    };
    assert_eq!(
        stops_said(&one, true),
        "memory/a.md is held back, and an incoming commit changes a file that waits with it. \
         Saves stay on this machine until you settle it."
    );
}

#[test]
fn a_held_file_says_why_and_whether_continue_waits_on_it() {
    use purlis_core::planegit::{Finding, HeldFile, HeldFor};
    let finding = |line| Finding {
        line,
        kind: "credential assignment",
        certainty: purlis_core::secretshape::Certainty::Guess,
        shown: None,
        mark: String::new(),
        random: false,
    };
    let file = |reason, found| HeldFile {
        path: "notes/a.md".to_owned(),
        reason,
        found,
        was: None,
    };
    let guess = file(HeldFor::Value, vec![finding(Some(12))]);
    assert_eq!(
        held_said(&guess, false, false),
        "notes/a.md, line 12, may hold a credential. The rest of the project saves without it."
    );
    assert_eq!(
        held_said(&guess, true, true),
        "notes/a.md, line 12, may hold a credential, and Continue waits on it."
    );
    assert_eq!(
        held_said(&guess, false, true),
        "notes/a.md, line 12, may hold a credential."
    );
    assert_eq!(
        held_said(&file(HeldFor::Value, vec![finding(None)]), false, false),
        "notes/a.md may hold a credential that purlis cannot point to. The rest of the project \
         saves without it."
    );
    assert_eq!(
        held_said(
            &file(HeldFor::Value, vec![finding(Some(1)), finding(Some(2))]),
            false,
            false
        ),
        "notes/a.md holds 2 values that look like credentials. The rest of the project saves \
         without it."
    );
    assert_eq!(
        held_said(&file(HeldFor::Link, Vec::new()), false, false),
        "notes/a.md is a link, so a save cannot check the text it points at."
    );
    assert_eq!(
        held_said(&file(HeldFor::Large(11 << 20), Vec::new()), false, false),
        "notes/a.md is a new file of 11.0 MB. Ignore it or include it in Saving."
    );
    assert_eq!(
        held_said(&file(HeldFor::Allowlist, Vec::new()), false, false),
        "notes/a.md changed. A save takes a change to it only from your press of Not a secret or \
         Remove the entry."
    );
}

#[test]
fn any_other_block_is_said_after_ten_minutes_and_not_before() {
    let at = now();
    // The plane on another branch than it saves into, recorded by the save that stopped.
    let dir = blocked_plane("this plane is on main, and [plane] branch is trunk", at);
    std::fs::write(
        dir.path().join("charter.toml"),
        "[plane]\nmode = \"push\"\nbranch = \"trunk\"\n",
    )
    .unwrap();
    assert!(save_blocked(dir.path(), at + 60.0).is_none());
    assert!(save_blocked(dir.path(), at + 601.0).is_some());
}

#[test]
fn a_layout_alert_names_the_workspaces_behind_it_and_no_other_alert_names_any() {
    // Each one's chip hangs the notice (#3650): by name, in the core's order.
    assert_eq!(
        about(&alerts::Alert::Reinit {
            stale: vec!["docs".into(), "ide".into()]
        }),
        vec!["docs".to_owned(), "ide".to_owned()]
    );
    assert!(
        about(&alerts::Alert::FrontDoor {
            declared: "ghost".into()
        })
        .is_empty()
    );
}

#[test]
fn what_appeared_in_a_chats_folder_is_one_row_with_its_way_out_until_it_is_put_away() {
    use purlis_core::sandbox::arrived;
    const CHAT: &str = "01M6M3VNN8GNE85XEV3194WJE6";
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    let watched = arrived::Watched {
        folders: vec![root.clone()],
        ..arrived::Watched::default()
    };
    arrived::begin(&root, CHAT, Some("Fix the build"), &watched).unwrap();
    std::fs::write(root.join(".envrc"), "x\n").unwrap();
    arrived::look(&root, CHAT, None).unwrap().unwrap();

    let [row] = arrived_files(&root).try_into().unwrap();
    assert_eq!(row.subject, ARRIVED_FILES);
    assert_eq!(row.severity, "warn");
    assert!(row.detail.starts_with("Fix the build: "), "{}", row.detail);
    assert!(row.detail.contains(".envrc"), "{}", row.detail);
    assert_eq!(
        row.way,
        AlertWay::ArrivedFiles {
            chat: CHAT.to_owned()
        }
    );

    arrived::put_away(&root, CHAT).unwrap();
    assert!(arrived_files(&root).is_empty());
    assert!(root.join(".envrc").exists());
}

#[test]
fn an_open_resolve_is_said_at_once_with_when_it_was_opened() {
    let opened = 1_800_000_000;
    #[allow(clippy::cast_precision_loss)]
    let since = opened as f64;

    let row = resolve_open(2, opened);

    assert_eq!(row.severity, "bad");
    assert_eq!(row.subject, OPEN_RESOLVE);
    assert_eq!(row.since, Some(since));
    assert_eq!(row.way, AlertWay::OpenResolve { files: 2 });
}

fn git_in(folder: &Path, args: &[&str]) -> String {
    let mut command = std::process::Command::new("git");
    command
        .arg("-C")
        .arg(folder)
        .args(args)
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_AUTHOR_NAME", "t")
        .env("GIT_AUTHOR_EMAIL", "t@example.invalid")
        .env("GIT_COMMITTER_NAME", "t")
        .env("GIT_COMMITTER_EMAIL", "t@example.invalid");
    let ran = purlis_core::forklock::output(&mut command).expect("git runs");
    assert!(ran.status.success(), "{args:?}");
    String::from_utf8_lossy(&ran.stdout).trim().to_owned()
}

/// A project that merges its own save requests, and `repos` in its workspace `alpha` that do too,
/// each with an open request that stands `state` with merging and `branches` of its remote's.
fn a_project_whose_requests_stand(
    state: &str,
    repos: &[String],
    branches: usize,
) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let mut manifest = "[plane]\nmode = \"pr-merge\"\n".to_owned();
    let mut journal = String::new();
    let committed = |folder: &Path, name: &str| {
        git_in(folder, &["init", "-q", "-b", "main"]);
        let origin = format!("https://github.com/acme/{name}.git");
        git_in(folder, &["remote", "add", "origin", &origin]);
        git_in(
            folder,
            &[
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-q",
                "--allow-empty",
                "-m",
                "one",
            ],
        );
        git_in(folder, &["rev-parse", "HEAD"])
    };
    for name in repos {
        manifest.push_str(&format!(
            "[repos.{name}]\nmode = \"pr-merge\"\nbranch = \"main\"\n"
        ));
        let clone = root.join("workspaces/alpha").join(name);
        std::fs::create_dir_all(&clone).unwrap();
        let head = committed(&clone, name);
        let packed: String = (0..branches)
            .map(|n| format!("{head} refs/remotes/origin/work-{n:04}\n"))
            .collect();
        std::fs::write(clone.join(".git/packed-refs"), packed).unwrap();
        let line = serde_json::json!({
            "at": now(), "target": format!("repo:alpha/{name}"), "outcome": "pr-open",
            "commit": head, "pr": format!("https://github.com/acme/{name}/pull/12"),
            "merge": {"state": state, "why": "1 check failed: lint"},
        });
        journal.push_str(&format!("{line}\n"));
    }
    std::fs::write(root.join("charter.toml"), manifest).unwrap();
    committed(root, "plane");
    let at = purlis_core::planegit::journal_path(root);
    std::fs::create_dir_all(at.parent().unwrap()).unwrap();
    std::fs::write(at, journal).unwrap();
    dir
}

/// #11020: a workspace repo's red request is still said, with where its answers go.
#[test]
fn a_repos_red_request_is_said_from_its_kept_standing() {
    let dir = a_project_whose_requests_stand("red", &["api".to_owned()], 0);
    let rows = requests_red(dir.path());
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(
        rows[0].detail,
        "the pull request #12 of api is red, so purlis did not merge it: 1 check failed: lint"
    );
    assert!(
        matches!(
            &rows[0].way,
            AlertWay::SaveRequest { workspace: Some(ws), repo: Some(repo), target: Some(target), .. }
                if ws == "alpha" && repo == "api" && target == "main"
        ),
        "{:?}",
        rows[0].way
    );
}

/// #11020: the window asks for the alerts at every focus, every minute and as git moves. Once each
/// standing is kept, an ask starts no git where no request is red, however many repos there are.
#[test]
fn alerts_asked_again_start_no_program_where_no_request_is_red() {
    use purlis_core::forklock::counting::counted;
    let repos = ["api".to_owned(), "web".to_owned()];
    let dir = a_project_whose_requests_stand("waiting", &repos, 0);
    // A save whose request is still open: what the title bar says, and the alerts read git for.
    let head = git_in(dir.path(), &["rev-parse", "HEAD"]);
    std::fs::write(
        purlis_core::planegit::push_record_path(dir.path()),
        serde_json::json!({"at": now(), "head": head, "outcome": "pr-open", "branch": "main"})
            .to_string(),
    )
    .unwrap();
    let ask = || counted(|| rows(dir.path()));

    let (_, first) = ask();
    assert!(
        first.started > 0,
        "the standings are read once: the control"
    );
    let (_, again) = ask();
    assert_eq!(again.started, 0, "{:?}", again.programs);
}

/// **The measurement behind #11020**, by hand: `cargo test --lib alerts::tests::measure -- \
/// --ignored --nocapture`. A project with 12 repos that merge their own requests, each with 1,800
/// branches of its remote's, asked for its alerts as the window asks: what every ask cost before,
/// and what it costs now.
#[test]
#[ignore = "a measurement, printed: run by hand"]
// The numbers are the measurement's whole point, read with `--nocapture`.
#[allow(clippy::disallowed_macros)]
fn measure_the_alerts() {
    let repos: Vec<String> = (0..12).map(|n| format!("repo-{n:02}")).collect();
    let dir = a_project_whose_requests_stand("waiting", &repos, 1_800);
    let root = dir.path();
    let _ = rows(root);
    for _ in 0..3 {
        let began = std::time::Instant::now();
        let _ = crate::saving::saving_kept(root);
        let _ = crate::saving::repos_saving(root, "alpha");
        let before = began.elapsed().as_millis();
        let began = std::time::Instant::now();
        let _ = rows(root);
        println!(
            "before: the Saving view's rows alone, {before} ms; now: every alert, {} ms",
            began.elapsed().as_millis()
        );
    }
}

/// The entry is committed before the file is. While the file is held for another value, nobody
/// else can read the marked one, and nothing says to revoke it.
#[test]
fn a_marked_value_whose_file_is_still_held_is_not_said_to_be_shared() {
    let dir = blocked_plane("an earlier save's", now());
    let root = dir.path();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"commit\"\n").unwrap();
    for args in [
        &["config", "user.name", "t"][..],
        &["config", "user.email", "t@example.invalid"],
        &["config", "commit.gpgsign", "false"],
        &["commit", "-q", "-m", "how it saves", "--", "charter.toml"],
    ] {
        git_in(root, args);
    }
    std::fs::write(
        root.join("a.md"),
        "password: hunter2is\npassword: correcthorse9\n",
    )
    .unwrap();
    let mark = purlis_core::planegit::standing(root).held[0].found[0]
        .mark
        .clone();
    let pressed = purlis_core::planegit::heldacts::not_a_secret(root, "a.md", &mark, &mut |_| {});
    assert!(pressed.is_some(), "the entry was added");

    let rows = marked_not_a_secret(root);

    assert_eq!(rows.len(), 1);
    assert!(matches!(
        &rows[0].way,
        AlertWay::NotASecret { title, .. } if title == "a.md marked as not a secret"
    ));
    assert!(rows[0].detail.contains("the file is not"));
    assert!(!rows[0].detail.contains("revoke"));
    assert!(matches!(
        &rows[0].way,
        AlertWay::NotASecret { saved: false, .. }
    ));

    // The value leaves the file before any commit held it: nothing is left to wait for.
    std::fs::write(root.join("a.md"), "nothing now\n").unwrap();
    let rows = marked_not_a_secret(root);
    assert!(rows[0].detail.contains("no longer holds the value"));
    assert!(!rows[0].detail.contains("unsaved"));
}
