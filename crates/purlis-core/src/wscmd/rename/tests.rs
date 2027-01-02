// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A real plane in a temporary directory — a git repository, LIVE workspace, a clone with a
//! linked worktree and a Claude Code worktree nested inside it, the pointers, the app's record
//! and this machine's pins — renamed, and every one of them checked.

use super::*;
use crate::reopen::{Chat, HandedFrom, Owed, Record, View};

struct Plane {
    _dir: tempfile::TempDir,
    root: PathBuf,
    config: PathBuf,
}

fn git(at: &Path, argv: &[&str]) -> String {
    let run = crate::testgit::run(at, argv);
    assert!(run.ok(), "git {argv:?} in {}: {}", at.display(), run.err);
    run.out
}

fn repo(at: &Path) {
    std::fs::create_dir_all(at).unwrap();
    git(at, &["init", "-q", "-b", "main"]);
    git(at, &["config", "user.email", "t@example.com"]);
    git(at, &["config", "user.name", "T"]);
    std::fs::write(at.join("README.md"), "hi\n").unwrap();
    git(at, &["add", "-A"]);
    git(at, &["commit", "-qm", "first"]);
}

fn chat(cwd: &Path, name: &str) -> Chat {
    Chat {
        program: "claude".into(),
        args: Vec::new(),
        cwd: Some(cwd.to_path_buf()),
        name: name.into(),
        resume: None,
        active: false,
        profile: None,
        persona: Some("steward".into()),
        show_footer: false,
        pinned: false,
        number: None,
        label: None,
        from: None,
        renamed_from: None,
        ..Default::default()
    }
}

fn view(workspace: &str, view: &str, key: &str, title: &str) -> View {
    View {
        from: None,
        view: view.into(),
        key: key.into(),
        title: title.into(),
        workspace: Some(workspace.into()),
        at: 0,
        active: false,
        pinned: false,
        split: None,
    }
}

/// Everything that can name workspace `alpha`, made the way charter makes each.
fn a_plane() -> Plane {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("plane");
    let config = root.parent().unwrap().join("config");
    std::fs::create_dir_all(root.join("workspaces")).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"commit\"\n").unwrap();
    std::fs::write(
        root.join(".gitignore"),
        "/.charter/\n/workspaces/*/*\n!/workspaces/.gitkeep\n",
    )
    .unwrap();
    std::fs::write(root.join("workspaces/.gitkeep"), "").unwrap();
    for name in ["alpha", "other"] {
        let plane = crate::workspaces::Plane::open(&root);
        let ws = plane.workspace(name).unwrap();
        ws.scaffold_charter().unwrap();
        ws.scaffold_memory().unwrap();
        ws.add_todo("finish it", jiff::civil::date(1970, 1, 1).at(0, 0, 0, 0))
            .unwrap();
        ws.scaffold_manifest(jiff::Timestamp::now(), "t").unwrap();
    }
    std::fs::write(root.join("workspaces/.default"), "alpha\n").unwrap();
    crate::wscmd::set_live(&root, "alpha", true).unwrap();

    // A pinned artifact with script (ADR 0122), approved on this machine below.
    let board = root.join("workspaces/alpha/artifacts/board");
    std::fs::create_dir_all(&board).unwrap();
    std::fs::write(
        board.join("index.html"),
        "<h1>Board</h1><script>draw()</script>",
    )
    .unwrap();
    crate::artifact::pin(
        &root,
        &root.join("workspaces/alpha"),
        &crate::artifact::Request {
            folder: "board".into(),
            ..Default::default()
        },
    )
    .unwrap();

    // A clone, a piece cut from it, and a worktree Claude Code keeps inside it.
    let svc = root.join("workspaces/alpha/svc");
    repo(&svc);
    git(
        &svc,
        &["worktree", "add", "-q", "-b", "p1", "../.worktrees/svc/p1"],
    );
    git(
        &svc,
        &["worktree", "add", "-q", "-b", "cc", ".claude/worktrees/cc"],
    );
    // Work nothing else has: an uncommitted edit in the clone and one in the piece.
    std::fs::write(svc.join("README.md"), "mine\n").unwrap();
    std::fs::write(
        root.join("workspaces/alpha/.worktrees/svc/p1/README.md"),
        "piece\n",
    )
    .unwrap();

    // The plane itself, committed with alpha LIVE.
    repo_plane(&root);

    // The pointers.
    let state = root.join(".charter");
    for (rel, text) in [
        ("sessions/7.workspace", "alpha\n"),
        ("sessions/7.lock", "alpha\n"),
        ("sessions/8.workspace", "other\n"),
        ("terminals/ttys001.workspace", "alpha\n"),
        ("workspace-tab-order", "other\nalpha\n"),
        ("workspace-arrivals/alpha", ""),
        ("handbacks/workspace-alpha/1.json", "{}"),
    ] {
        let path = state.join(rel);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    // The app's record: a chat in the clone, one elsewhere handed off from alpha, and view tabs —
    // one on alpha's strip, and an old record's tab of alpha's Settings (no tab since #10011).
    let mut elsewhere = chat(&root.join("workspaces/other"), "2");
    elsewhere.from = Some(HandedFrom {
        id: None,
        chat: 1,
        name: "steward 1".into(),
        workspace: crate::active::Place::Workspace("alpha".into()),
        report: Owed::Due,
        mode: crate::reopen::Mode::Handoff,
        depth: 0,
        root: None,
        above: None,
        by_person: false,
        long: false,
        policy: None,
    });
    crate::reopen::write(
        &root,
        &Record {
            chats: vec![chat(&svc, "1"), elsewhere],
            views: vec![
                view("alpha", "persona", "steward", "steward"),
                view("alpha", "workspace-settings", "alpha", "Settings · alpha"),
                // Keyed by the workspace's name too (#1248): its changes, and a piece's files.
                view("alpha", "changes", "alpha", "Changes · alpha"),
                view("alpha", "piece-files", "alpha/svc/p1", "Files · p1"),
                // A todo, a memory and a session record: held by the record since #1297, and
                // keyed by the workspace's name, so they come back after a rename only rekeyed.
                view("alpha", "todo", "alpha/20260302-091400-review", "review"),
                view("alpha", "memory", "workspace/alpha/deploys", "deploys"),
                view(
                    "alpha",
                    "session",
                    "workspaces/alpha/sessions/20261005-091400-review.md",
                    "2026-10-05 09:14 review",
                ),
            ],
            dealt: 2,
            relaunch_after_update: false,
            clone_seat: None,
            layout: None,
            focus: Some(crate::reopen::Focus {
                workspace: "alpha".into(),
                repo: "svc".into(),
                piece: Some("fix".into()),
            }),
            // R-377 (N1): each workspace's narrowing, keyed by its name.
            focuses: std::collections::BTreeMap::from([
                (
                    "alpha".to_owned(),
                    crate::reopen::Focus::named("alpha", "svc", Some("fix")).unwrap(),
                ),
                (
                    "other".to_owned(),
                    crate::reopen::Focus::named("other", "svc", None).unwrap(),
                ),
            ]),
            // A task waiting for disk (#8208), its folder to be cut in alpha.
            waiting_for_disk: vec![crate::diskwait::tests::waiting(9)],
        },
    )
    .unwrap();

    // This machine remembers the plane and has alpha pinned.
    crate::machine::update(&config, |store| {
        store.remember(&root, 1);
        store.approve(&root, 1, crate::machine::Contribution::of(&root));
        store.pin_workspace(&root, "other", true).unwrap();
        store.pin_workspace(&root, "alpha", true).unwrap();
    })
    .unwrap();
    let shown = crate::artifact::serve::Snapshot::read(&board, "board").unwrap();
    crate::artifact::approval::approve(
        &config,
        &root.join("workspaces/alpha"),
        "board",
        &board_pin(&root, "alpha"),
        shown.fingerprint(),
    )
    .unwrap();

    Plane {
        _dir: dir,
        root,
        config,
    }
}

/// The id of workspace `ws`'s pin on its `board` artifact.
fn board_pin(root: &Path, ws: &str) -> String {
    crate::artifact::read(&root.join("workspaces").join(ws))
        .unwrap()
        .pins
        .into_iter()
        .find(|pin| pin.folder == "board")
        .unwrap()
        .id
}

fn repo_plane(root: &Path) {
    git(root, &["init", "-q", "-b", "main"]);
    git(root, &["config", "user.email", "t@example.com"]);
    git(root, &["config", "user.name", "T"]);
    git(root, &["add", "-A"]);
    git(root, &["commit", "-qm", "plane"]);
}

fn run_with(plane: &Plane, old: &str, new: &str, running: &[String]) -> (u8, Vec<String>) {
    let mut said = Vec::new();
    let code = rename(
        &Request {
            root: &plane.root,
            old,
            new,
            running,
            config_root: Some(&plane.config),
        },
        &mut |line: Say| said.push(line.to_string()),
    );
    (code, said)
}

fn run(plane: &Plane, old: &str, new: &str) -> (u8, Vec<String>) {
    run_with(plane, old, new, &[])
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|why| panic!("{}: {why}", path.display()))
}

/// Every record that named alpha now names beta, and every tree still works. An old record's
/// tab of Settings only moves with its strip: a launch drops it (#9996, #10006).
fn everything_follows(plane: &Plane) {
    let root = &plane.root;
    let ws = root.join("workspaces/beta");
    assert!(ws.is_dir());
    assert!(!root.join("workspaces/alpha").exists());

    // git: every worktree lists under its new path, none prunable, and each one works.
    let listed = git(&ws.join("svc"), &["worktree", "list", "--porcelain"]);
    let rows = crate::worktree::porcelain::parse(&listed);
    assert_eq!(rows.len(), 3, "{listed}");
    for row in &rows {
        assert!(row.path.starts_with(&ws), "{listed}");
        assert_eq!(row.prunable, None, "{listed}");
        git(&row.path, &["status", "--porcelain"]);
    }
    // The work that was not committed anywhere came along.
    assert_eq!(read(&ws.join("svc/README.md")), "mine\n");
    assert_eq!(read(&ws.join(".worktrees/svc/p1/README.md")), "piece\n");
    // git's own check of every link: nothing left to repair or prune.
    let pruned = git(&ws.join("svc"), &["worktree", "prune", "--dry-run", "-v"]);
    assert_eq!(pruned.trim(), "", "{pruned}");
    assert_eq!(
        git(
            &ws.join(".worktrees/svc/p1"),
            &["rev-parse", "--abbrev-ref", "HEAD"]
        )
        .trim(),
        "p1"
    );
    assert_eq!(
        git(
            &ws.join("svc/.claude/worktrees/cc"),
            &["rev-parse", "--abbrev-ref", "HEAD"]
        )
        .trim(),
        "cc"
    );

    // The manifest, still charter's.
    let workspace = crate::workspaces::Plane::open(root)
        .workspace("beta")
        .unwrap();
    let (doc, owner) = workspace.manifest();
    assert_eq!(doc.unwrap()["name"], "beta");
    assert_eq!(owner, crate::manifest::Ownership::Charter);
    // The headings charter wrote.
    assert!(read(&ws.join("workspace.md")).starts_with("# beta\n"));
    assert!(read(&ws.join("memory/MEMORY.md")).starts_with("# beta — task memory\n"));
    assert!(read(&ws.join("todos/MEMORY.md")).starts_with("# Todos — workspace `beta`\n"));
    assert_eq!(workspace.todos().unwrap().len(), 1);

    // LIVE.
    let live = crate::wscmd::live_workspaces(root);
    assert!(live.contains("beta") && !live.contains("alpha"), "{live:?}");

    // The pointers.
    let state = root.join(".charter");
    assert_eq!(read(&root.join("workspaces/.default")), "beta\n");
    assert_eq!(read(&state.join("sessions/7.workspace")), "beta\n");
    assert_eq!(read(&state.join("sessions/7.lock")), "beta\n");
    assert_eq!(read(&state.join("sessions/8.workspace")), "other\n");
    assert_eq!(read(&state.join("terminals/ttys001.workspace")), "beta\n");
    assert_eq!(read(&state.join("workspace-tab-order")), "other\nbeta\n");
    assert!(state.join("workspace-arrivals/beta").exists());
    assert!(!state.join("workspace-arrivals/alpha").exists());
    assert!(state.join("handbacks/workspace-beta/1.json").exists());
    assert!(!state.join("handbacks/workspace-alpha").exists());

    // The app's record.
    let record = crate::reopen::read_or_refusal(root).unwrap();
    assert_eq!(
        record.chats[0].cwd.as_deref(),
        Some(ws.join("svc").as_path())
    );
    assert_eq!(
        record.chats[1].from.as_ref().unwrap().workspace,
        crate::active::Place::Workspace("beta".into())
    );
    assert_eq!(record.views[0].workspace.as_deref(), Some("beta"));
    // An old record's tab of Settings moves with its strip and nothing more: a launch drops it
    // (#9996), so its key and title are left as they were (#10006).
    assert_eq!(record.views[1].workspace.as_deref(), Some("beta"));
    assert_eq!(record.views[1].key, "alpha");
    assert_eq!(record.views[1].title, "Settings · alpha");
    assert_eq!(record.views[2].key, "beta");
    assert_eq!(record.views[2].title, "Changes · beta");
    assert_eq!(record.views[3].key, "beta/svc/p1");
    assert_eq!(record.views[3].title, "Files · p1");
    // Read back through what the next launch reads (#1297): each held, keyed by the new name.
    let held: Vec<(&str, &str)> = record.views[4..]
        .iter()
        .map(|one| (one.view.as_str(), one.key.as_str()))
        .collect();
    assert_eq!(
        held,
        [
            ("todo", "beta/20260302-091400-review"),
            ("memory", "workspace/beta/deploys"),
            (
                "session",
                "workspaces/beta/sessions/20261005-091400-review.md"
            ),
        ]
    );
    assert!(
        record.views[4..]
            .iter()
            .all(|one| one.workspace.as_deref() == Some("beta"))
    );
    // The branch the window focused (FM-5) follows its workspace.
    assert_eq!(
        record.focus.as_ref().map(|focus| focus.workspace.as_str()),
        Some("beta")
    );
    // And so does a task waiting for disk (#8208): it is cut in the workspace's new folder.
    assert_eq!(record.waiting_for_disk.len(), 1);
    assert_eq!(record.waiting_for_disk[0].repo.workspace, "beta");
    // And so does each workspace's narrowing (R-377): alpha's key is beta's now, with its place.
    assert_eq!(
        record.focuses,
        std::collections::BTreeMap::from([
            (
                "beta".to_owned(),
                crate::reopen::Focus::named("beta", "svc", Some("fix")).unwrap(),
            ),
            (
                "other".to_owned(),
                crate::reopen::Focus::named("other", "svc", None).unwrap(),
            ),
        ])
    );

    // This machine's pins, in the order they were pinned.
    let store = crate::machine::read(&plane.config).store;
    assert_eq!(
        store.recent(root).unwrap().pinned_workspaces,
        vec!["other".to_string(), "beta".to_string()]
    );

    // The record charter rewrote is vouched for: the next launch does not ask about it.
    assert!(
        !store
            .consent(root, &crate::machine::Contribution::of(root))
            .must_ask(),
        "the rewritten record was not vouched for"
    );

    // Its artifact: still pinned, and still approved on this machine under its new name.
    let pin = board_pin(root, "beta");
    let shown =
        crate::artifact::serve::Snapshot::read(&ws.join("artifacts/board"), "board").unwrap();
    assert_eq!(
        crate::artifact::approval::standing(Some(&plane.config), &ws, "board", &pin, &shown),
        crate::artifact::approval::Standing::Approved
    );

    // The journal is gone, and the plane was saved once with the move in it.
    assert!(!journal_path(root).exists());
    assert_eq!(
        git(root, &["log", "-1", "--format=%s"]).trim(),
        "charter workspace rename alpha beta"
    );
    let tracked = git(root, &["ls-files", "workspaces"]);
    assert!(
        tracked.contains("workspaces/beta/workspace.json"),
        "{tracked}"
    );
    assert!(!tracked.contains("workspaces/alpha/"), "{tracked}");
    assert_eq!(git(root, &["status", "--porcelain"]).trim(), "");
}

#[test]
fn a_workspace_is_renamed_and_everything_that_names_it_follows() {
    let plane = a_plane();

    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 0, "{said:?}");
    assert!(
        said.iter()
            .any(|l| l == "✓ Renamed workspace 'alpha' to 'beta'."),
        "{said:?}"
    );
    everything_follows(&plane);
}

/// A file held back for a value that is no text any more is known by its name alone, so it is known
/// by its new one after the rename.
#[test]
fn a_file_held_back_stays_held_back_under_the_workspaces_new_name() {
    let plane = a_plane();
    let (old, new) = (
        "workspaces/alpha/work/run.log",
        "workspaces/beta/work/run.log",
    );
    let held = || -> Vec<String> {
        crate::planegit::standing(&plane.root)
            .held
            .into_iter()
            .map(|one| one.path)
            .collect()
    };
    let text = "the deploy\n\npassword: hunter2is\n";
    let file = plane.root.join(old);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, text).unwrap();
    assert_eq!(held(), [old], "the premise");
    std::fs::write(&file, [b"\0\0\x01".as_slice(), text.as_bytes()].concat()).unwrap();

    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 0, "{said:?}");
    assert_eq!(git(&plane.root, &["ls-files", new]), "", "{said:?}");
    assert_eq!(held(), [new]);
}

/// The list follows by itself too, for a workspace the rename does not save.
#[test]
fn what_is_remembered_of_a_held_file_follows_the_rename_of_its_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let list = crate::plane::state_dir(dir.path()).join("held-files.json");
    std::fs::create_dir_all(list.parent().unwrap()).unwrap();
    let naming = |ws: &str| {
        serde_json::json!({
            "version": 1,
            "files": [
                { "path": "workspaces/alphabet/a.log", "reason": "value" },
                { "path": format!("workspaces/{ws}/a.log"), "reason": "unreadable", "later": 1 },
            ],
        })
    };
    std::fs::write(&list, naming("alpha").to_string()).unwrap();

    rename_state(dir.path(), "alpha", "beta");

    let now: serde_json::Value = serde_json::from_slice(&std::fs::read(&list).unwrap()).unwrap();
    assert_eq!(now, naming("beta"));
}

#[test]
fn running_it_again_changes_nothing_and_says_there_is_no_alpha() {
    let plane = a_plane();
    assert_eq!(run(&plane, "alpha", "beta").0, 0);
    let head = git(&plane.root, &["rev-parse", "HEAD"]);

    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 1);
    assert_eq!(said, vec!["✗ no workspace 'alpha'"]);
    assert_eq!(git(&plane.root, &["rev-parse", "HEAD"]), head);
    everything_follows(&plane);
}

/// A crash at every step: before the commit point the old name still works whole, and after
/// it the same command finishes the rename.
#[test]
fn a_rename_killed_at_any_step_leaves_one_name_working_and_the_same_command_finishes_it() {
    for step in [
        Step::Journal,
        Step::Move,
        Step::Repair,
        Step::Manifest,
        Step::Headings,
        Step::Live,
        Step::Pointers,
        Step::State,
        Step::Links,
        Step::Reopen,
        Step::Pins,
        Step::Approvals,
    ] {
        let plane = a_plane();
        CRASH_AFTER.with(|at| at.set(Some(step)));
        let (code, _) = run(&plane, "alpha", "beta");
        CRASH_AFTER.with(|at| at.set(None));
        assert_eq!(code, 1, "{step:?}");
        assert!(journal_path(&plane.root).exists(), "{step:?}");

        if step == Step::Journal {
            // Before the commit point: alpha is whole, its worktrees too.
            assert!(plane.root.join("workspaces/alpha").is_dir());
            assert!(!plane.root.join("workspaces/beta").exists());
            git(
                &plane.root.join("workspaces/alpha/.worktrees/svc/p1"),
                &["status", "--porcelain"],
            );
        } else {
            // After it, no other rename may start until this one is finished.
            let (code, said) = run(&plane, "other", "gamma");
            assert_eq!(code, 1, "{step:?}");
            assert!(
                said[0].contains("purlis workspace rename alpha beta"),
                "{step:?}: {said:?}"
            );
            assert!(plane.root.join("workspaces/other").is_dir());
        }

        let (code, said) = run(&plane, "alpha", "beta");
        assert_eq!(code, 0, "{step:?}: {said:?}");
        everything_follows(&plane);
    }
}

#[test]
fn a_chat_running_in_the_workspace_stops_it_and_is_named() {
    let plane = a_plane();

    let (code, said) = run_with(
        &plane,
        "alpha",
        "beta",
        &["steward 1".to_string(), "claude 4".to_string()],
    );

    assert_eq!(code, 1);
    assert!(
        said[0].contains("chats are running in it: steward 1, claude 4"),
        "{said:?}"
    );
    assert!(plane.root.join("workspaces/alpha").is_dir());
    assert!(!plane.root.join("workspaces/beta").exists());
    assert!(!journal_path(&plane.root).exists());
}

#[test]
fn a_name_that_is_taken_is_refused_before_anything_moves() {
    let plane = a_plane();

    let (code, said) = run(&plane, "alpha", "other");

    assert_eq!(code, 1);
    assert_eq!(
        said,
        vec!["✗ workspace 'other' already exists — pick another name or remove it first."]
    );
    assert!(plane.root.join("workspaces/alpha").is_dir());
    assert!(!journal_path(&plane.root).exists());
}

#[test]
fn a_name_that_cannot_be_a_workspace_is_refused_before_anything_moves() {
    let plane = a_plane();
    for bad in ["../up", ".hidden", "", "a/b", "sp ace"] {
        let (code, said) = run(&plane, "alpha", bad);
        assert_eq!(code, 1, "{bad:?}");
        assert!(
            said[0].contains("invalid workspace name"),
            "{bad:?}: {said:?}"
        );
    }
    let (code, said) = run(&plane, "alpha", "alpha");
    assert_eq!(code, 1);
    assert!(said[0].contains("nothing to rename"), "{said:?}");
    let (code, said) = run(&plane, "nope", "beta");
    assert_eq!(code, 1);
    assert_eq!(said, vec!["✗ no workspace 'nope'"]);
    assert!(plane.root.join("workspaces/alpha").is_dir());
    assert!(!journal_path(&plane.root).exists());
}

/// #10344: a workspace folder named `node_modules` would be read as packages by the sandbox, and one
/// named `nul` is no folder on Windows. purlis makes neither by a rename, as by any other way.
#[test]
fn a_name_purlis_would_not_make_a_workspace_under_is_refused_before_anything_moves() {
    // No repository in it: a sandboxed chat running this test may make none.
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("plane");
    let config = root.parent().unwrap().join("config");
    std::fs::create_dir_all(root.join("workspaces/alpha")).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"commit\"\n").unwrap();
    let plane = Plane {
        _dir: dir,
        root,
        config,
    };
    for name in ["node_modules", "Node_Modules", "nul"] {
        let (code, said) = run(&plane, "alpha", name);
        assert_eq!(code, 1, "{name}: {said:?}");
        assert!(
            said.iter().any(|line| line.contains("was not renamed to")),
            "{said:?}"
        );
        assert!(plane.root.join("workspaces/alpha").is_dir(), "{name}");
        assert!(!plane.root.join("workspaces").join(name).exists(), "{name}");
        assert!(read_journal(&plane.root).is_none(), "{name}");
    }
}

#[test]
fn a_plane_that_relocates_its_worktrees_is_refused() {
    let plane = a_plane();
    std::fs::write(
        plane.root.join("charter.toml"),
        "[plane]\nmode = \"commit\"\nworktrees = \"../wt\"\n",
    )
    .unwrap();

    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 1);
    assert!(said[0].contains("relocates its worktree root"), "{said:?}");
    assert!(plane.root.join("workspaces/alpha").is_dir());
}

#[test]
fn a_local_workspace_is_renamed_without_a_save() {
    let plane = a_plane();
    crate::wscmd::set_live(&plane.root, "other", false).unwrap();
    let head = git(&plane.root, &["rev-parse", "HEAD"]);

    let (code, said) = run(&plane, "other", "gamma");

    assert_eq!(code, 0, "{said:?}");
    assert_eq!(git(&plane.root, &["rev-parse", "HEAD"]), head, "{said:?}");
    assert_eq!(
        read(&plane.root.join(".charter/sessions/8.workspace")),
        "gamma\n"
    );
}

#[test]
fn a_heading_the_operator_rewrote_and_a_manifest_they_own_are_kept_as_theirs() {
    let plane = a_plane();
    let ws = plane.root.join("workspaces/alpha");
    std::fs::write(ws.join("workspace.md"), "# My own title\n\nbody\n").unwrap();
    std::fs::write(
        ws.join("workspace.json"),
        "{\n  \"name\": \"alpha\",\n  \"repos\": []\n}\n",
    )
    .unwrap();

    assert_eq!(run(&plane, "alpha", "beta").0, 0);

    let ws = plane.root.join("workspaces/beta");
    assert_eq!(read(&ws.join("workspace.md")), "# My own title\n\nbody\n");
    let written = read(&ws.join("workspace.json"));
    assert_eq!(written, "{\n  \"name\": \"beta\",\n  \"repos\": []\n}\n");
}

#[test]
fn a_default_in_the_settings_is_named_not_rewritten() {
    let plane = a_plane();
    std::fs::write(
        plane.root.join("charter.local.toml"),
        "[workspace]\ndefault = \"alpha\"\n",
    )
    .unwrap();

    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 0);
    assert!(
        said.iter()
            .any(|l| l.contains("charter.local.toml still sets [workspace] default = \"alpha\"")),
        "{said:?}"
    );
    assert_eq!(
        read(&plane.root.join("charter.local.toml")),
        "[workspace]\ndefault = \"alpha\"\n"
    );
}

#[test]
fn the_terminal_sees_the_apps_chats_only_while_an_app_is_listening() {
    let plane = a_plane();
    assert_eq!(open_in_app(&plane.root, &["alpha"]), Vec::<String>::new());
    assert_eq!(
        adopting_in_app(&plane.root, "steward"),
        Vec::<String>::new()
    );

    let socket = plane.root.join(".charter/app/hooks.sock");
    let _app = std::os::unix::net::UnixListener::bind(&socket).unwrap();

    // And the task that waits for disk to be cut there (#8208).
    assert_eq!(
        open_in_app(&plane.root, &["alpha"]),
        vec!["steward 1", "task 9"]
    );
    assert_eq!(open_in_app(&plane.root, &["other"]), vec!["steward 2"]);
    assert_eq!(open_in_app(&plane.root, &["nope"]), Vec::<String>::new());
    // The live runs that adopted a persona (V27d), which removing it is refused over.
    assert_eq!(
        adopting_in_app(&plane.root, "steward"),
        vec!["steward 1", "steward 2", "task 9"]
    );
    assert_eq!(adopting_in_app(&plane.root, "devops"), Vec::<String>::new());
}

/// Every view keyed by the workspace's name is keyed by the new one, the rest of its key kept
/// (#1248) — the same keys `app/src/tabs.test.ts` holds the window's `renamedView` to.
#[test]
fn a_move_rekeys_every_view_keyed_by_the_workspaces_name() {
    let moved = Move::in_plane(Path::new("/p"), "alpha", "beta");
    for (kind, before, after) in [
        ("changes", "alpha", "beta"),
        ("repo-instructions", "alpha", "beta"),
        // The Work view (W6, #737).
        ("work", "alpha", "beta"),
        (
            "todo",
            "alpha/20260302-091400-review",
            "beta/20260302-091400-review",
        ),
        (
            "memory",
            "workspace/alpha/deploys",
            "workspace/beta/deploys",
        ),
        // A new memory's tab, keyed by the draft slug (`memories::DRAFT`).
        ("memory", "workspace/alpha/\\", "workspace/beta/\\"),
        ("memory-archive", "workspace/alpha", "workspace/beta"),
        ("piece-files", "alpha/api/fix-login", "beta/api/fix-login"),
        ("piece-files", "alpha/api/", "beta/api/"),
        (
            "piece-file",
            "alpha/api/fix-login/src/main.rs",
            "beta/api/fix-login/src/main.rs",
        ),
        (
            "piece-diff",
            "alpha/api/fix-login/src/main.rs",
            "beta/api/fix-login/src/main.rs",
        ),
        (
            "session",
            "workspaces/alpha/sessions/2026-10-05-review.md",
            "workspaces/beta/sessions/2026-10-05-review.md",
        ),
    ] {
        // On another workspace's strip, so it is the key alone that moves it.
        let mut one = view("other", kind, before, "a title");
        assert!(moved.view(&mut one), "{kind} {before}");
        assert_eq!(one.key, after, "{kind}");
        assert_eq!(one.workspace.as_deref(), Some("other"));
        assert_eq!(one.title, "a title");
    }
    for (kind, key) in [
        ("todo", "alphabet/20260302-091400-review"),
        ("memory", "persona/alpha/deploys"),
        ("memory", "workspace/alphabet/deploys"),
        ("changes", "alphabet"),
        ("persona", "alpha"),
        ("vault", "alpha"),
        ("session", "sessions/alpha.md"),
        // Settings is no tab since #10011 and a launch drops an old record's tab of it (#9996),
        // so a rename no longer rewrites it (#10006).
        ("workspace-settings", "alpha"),
    ] {
        let mut one = view("other", kind, key, "a title");
        assert!(!moved.view(&mut one), "{kind} {key}");
        assert_eq!(one.key, key);
    }
    // An extension's view is the extension's to key: a rename does not read inside it.
    let mut theirs = view("other", "todo", "alpha/one", "a title");
    theirs.from = Some("acme".into());
    assert!(!moved.view(&mut theirs));
    // A title that says the old name says the new one; one the operator chose stays.
    let mut work = view("other", "work", "alpha", "Work · alpha");
    moved.view(&mut work);
    assert_eq!(work.title, "Work · beta");
    let mut changes = view("other", "changes", "alpha", "Changes · alpha");
    moved.view(&mut changes);
    assert_eq!(changes.title, "Changes · beta");
    let mut archive = view(
        "other",
        "memory-archive",
        "workspace/alpha",
        "Archived memory · alpha",
    );
    moved.view(&mut archive);
    assert_eq!(archive.title, "Archived memory · beta");
    // An old record's tab of Settings keeps every title it held, in every form it had (D-1192-1).
    for title in ["Settings · alpha", "Workspace settings · alpha"] {
        let mut settings = view("other", "workspace-settings", "alpha", title);
        assert!(!moved.view(&mut settings), "{title}");
        assert_eq!(settings.title, title);
    }
    let mut named = view("other", "repo-instructions", "alpha", "Mine");
    moved.view(&mut named);
    assert_eq!(named.title, "Mine");
}

#[test]
fn a_move_maps_paths_under_the_workspace_and_nothing_else() {
    let moved = Move::in_plane(Path::new("/p"), "alpha", "beta");
    assert_eq!(
        moved.path(Path::new("/p/workspaces/alpha/svc")),
        Some(PathBuf::from("/p/workspaces/beta/svc"))
    );
    assert_eq!(
        moved.path(Path::new("/p/workspaces/alpha")),
        Some(PathBuf::from("/p/workspaces/beta"))
    );
    assert_eq!(moved.path(Path::new("/p/workspaces/alphabet/svc")), None);
    assert_eq!(moved.path(Path::new("/p/workspaces/other")), None);
}

#[test]
fn a_pin_moves_in_place_and_a_pin_on_both_names_becomes_one() {
    let dir = tempfile::tempdir().unwrap();
    let plane = dir.path().join("p");
    let mut store = crate::machine::Store::default();
    store.remember(&plane, 1);
    for ws in ["a", "old", "z"] {
        store.pin_workspace(&plane, ws, true).unwrap();
    }
    assert!(store.rename_workspace(&plane, "old", "new"));
    assert_eq!(
        store.recent(&plane).unwrap().pinned_workspaces,
        vec!["a", "new", "z"]
    );
    assert!(!store.rename_workspace(&plane, "old", "new"));
    assert!(store.rename_workspace(&plane, "a", "z"));
    assert_eq!(
        store.recent(&plane).unwrap().pinned_workspaces,
        vec!["new", "z"]
    );
}

/// A case-only rename moves everything kept under the name — on a case-insensitive disk, where
/// the old and new names are one directory entry, as on a case-sensitive one.
#[test]
fn a_rename_that_only_changes_case_keeps_everything_under_the_name() {
    let plane = a_plane();
    let state = plane.root.join(".charter");

    let (code, said) = run(&plane, "alpha", "Alpha");

    assert_eq!(code, 0, "{said:?}");
    let names: Vec<String> = std::fs::read_dir(plane.root.join("workspaces"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(names.contains(&"Alpha".to_string()), "{names:?}");
    assert!(!names.contains(&"alpha".to_string()), "{names:?}");
    assert!(state.join("workspace-arrivals/Alpha").exists());
    assert!(state.join("handbacks/workspace-Alpha/1.json").exists());
    assert_eq!(read(&state.join("sessions/7.workspace")), "Alpha\n");
}

/// A journal that cannot record the move puts it back: a rename the journal does not vouch for
/// is one a rerun could not tell from a stale note.
#[test]
fn a_move_the_journal_cannot_record_is_put_back() {
    let plane = a_plane();
    let _hook = crate::rewrite::hook::set(|target, _| {
        let text = std::fs::read_to_string(target).unwrap_or_default();
        if target.ends_with("workspace-rename.json") && text.contains("\"moved\":false") {
            return Err(std::io::Error::other("the disk is full"));
        }
        Ok(())
    });

    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 1);
    assert!(said[0].contains("it was put back"), "{said:?}");
    assert!(plane.root.join("workspaces/alpha/svc").is_dir());
    assert!(!plane.root.join("workspaces/beta").exists());
    assert!(!journal_path(&plane.root).exists());
}

const CONVERSATION: &str = "11111111-2222-4333-8444-555555555555";

/// charter#367, D10: the record `a_plane` makes, with a chat of each kind a rename could
/// touch — so exactly the ones Claude Code will not find again are named.
fn a_plane_with_a_chat_of_each_harness() -> Plane {
    let plane = a_plane();
    let root = &plane.root;
    // A profile whose command is a wrapper: its declared kind decides the harness.
    std::fs::write(
        root.join("charter.local.toml"),
        "[harness.work]\nkind = \"claude\"\ncommand = [\"ccs\", \"work\"]\n",
    )
    .unwrap();
    let alpha = root.join("workspaces/alpha");
    let with = |program: &str, cwd: &Path, name: &str, resume: bool| Chat {
        program: program.into(),
        persona: None,
        resume: resume.then(|| crate::harness::SessionId::new(CONVERSATION).unwrap()),
        ..chat(cwd, name)
    };
    let mut steward = chat(&alpha.join("svc"), "1");
    steward.resume = Some(crate::harness::SessionId::new(CONVERSATION).unwrap());
    let mut on_profile = with("ccs", &alpha, "6", true);
    on_profile.profile = Some("work".into());
    on_profile.label = Some("billing bug".into());
    let record = Record {
        chats: vec![
            steward,                                                   // named
            with("claude", &alpha, "2", false),                        // nothing to resume
            with("codex", &alpha, "3", true),                          // resumes by id
            with("opencode", &alpha, "4", true),                       // resumes by id
            with("claude", &root.join("workspaces/other"), "5", true), // not in alpha
            on_profile,                                                // named
        ],
        ..crate::reopen::read_or_refusal(root).unwrap()
    };
    crate::reopen::write(root, &record).unwrap();
    plane
}

#[test]
fn the_rename_names_first_exactly_the_chats_that_will_start_a_fresh_conversation() {
    let plane = a_plane_with_a_chat_of_each_harness();

    assert_eq!(
        starts_fresh_on_disk(&plane.root, "alpha"),
        vec!["steward 1".to_string(), "billing bug".to_string()]
    );
    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 0, "{said:?}");
    assert_eq!(
        said[0],
        "! These chats will start a fresh conversation after the rename: steward 1, billing \
         bug. Claude Code keeps their conversations under the folder it ran in, and purlis \
         does not move that folder.",
        "{said:?}"
    );
    assert!(
        !said
            .iter()
            .any(|l| l.contains("codex") || l.contains("opencode")),
        "{said:?}"
    );
}

#[test]
fn a_chat_claude_code_will_not_find_again_comes_back_fresh_and_the_others_resume() {
    let plane = a_plane_with_a_chat_of_each_harness();

    assert_eq!(run(&plane, "alpha", "beta").0, 0);

    let record = crate::reopen::read_or_refusal(&plane.root).unwrap();
    let by_name = |name: &str| {
        record
            .chats
            .iter()
            .find(|chat| chat.name == name)
            .unwrap()
            .clone()
    };
    for renamed in ["1", "6"] {
        let chat = by_name(renamed);
        assert_eq!(chat.resume, None, "chat {renamed}");
        assert_eq!(
            chat.renamed_from.as_deref(),
            Some("alpha"),
            "chat {renamed}"
        );
    }
    let fresh = by_name("1").launch();
    assert_eq!(
        fresh.how,
        crate::reopen::Reopened::Fresh(crate::reopen::Fresh::WorkspaceRenamed)
    );
    assert!(
        !fresh.args.iter().any(|arg| arg == "--resume"),
        "{:?}",
        fresh.args
    );
    for kept in ["3", "4", "5"] {
        let chat = by_name(kept);
        assert_eq!(
            chat.resume.as_ref().map(|id| id.as_str()),
            Some(CONVERSATION),
            "chat {kept}"
        );
        assert_eq!(chat.renamed_from, None, "chat {kept}");
    }
    assert_eq!(by_name("2").renamed_from, None);
}

#[test]
fn a_rename_with_no_chat_to_lose_warns_about_none() {
    let plane = a_plane();

    let (code, said) = run(&plane, "alpha", "beta");

    assert_eq!(code, 0);
    assert!(
        !said.iter().any(|l| l.contains("fresh conversation")),
        "{said:?}"
    );
}

// ----- the reports kept for a workspace follow a rename a sandboxed chat left (D-T59-19) -----

/// A project where a rename of `old` to `new` moved the workspace and left its journal, with
/// one report kept for `old`.
fn a_rename_left_by_a_sandboxed_chat(old: &str, new: &str, moved: bool) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    std::fs::create_dir_all(root.join("workspaces").join(new)).unwrap();
    let kept = crate::handback::dir(root).join(format!("workspace-{old}"));
    std::fs::create_dir_all(&kept).unwrap();
    std::fs::write(kept.join("000000000000000000000001-a.json"), "{}").unwrap();
    std::fs::write(
        journal_path(root),
        format!(r#"{{"from":"{old}","to":"{new}","moved":{moved}}}"#),
    )
    .unwrap();
    dir
}

/// #10619: a sandbox may deny even whether a folder is there, which is not that it is not.
#[cfg(unix)]
#[test]
fn a_rename_that_cannot_look_at_the_kept_reports_says_so_and_leaves_them_to_the_app() {
    use std::os::unix::fs::PermissionsExt as _;
    let plane = a_plane();
    let kept = |ws: &str| crate::handback::dir(&plane.root).join(format!("workspace-{ws}"));
    std::fs::create_dir_all(kept("alpha")).unwrap();
    let report = "000000000000000000000001-a.json";
    std::fs::write(kept("alpha").join(report), "{}").unwrap();
    let may = |mode| {
        let mode = std::fs::Permissions::from_mode(mode);
        std::fs::set_permissions(crate::handback::dir(&plane.root), mode).unwrap();
    };
    may(0o000);
    if std::fs::symlink_metadata(kept("alpha")).is_ok() {
        // Root looks where it likes.
        may(0o700);
        return;
    }

    let (code, said) = run(&plane, "alpha", "beta");
    let asked_now = kept_reports_follow(&plane.root).is_err();
    may(0o700);

    assert_eq!(code, 1, "{said:?}");
    assert!(
        said.iter()
            .any(|line| line.contains("the app moves them when the project is next opened")),
        "{said:?}"
    );
    assert!(read_journal(&plane.root).is_some(), "the app goes by it");
    assert!(asked_now, "nor does the app take it as absent");
    assert_eq!(kept_reports_follow(&plane.root).ok(), Some(true));
    assert!(kept("beta").join(report).is_file() && !kept("alpha").exists());
}

/// #10619: the app ends such a rename where nothing else is left, whether or not a report was kept, and
/// no other.
#[cfg(unix)]
#[test]
fn the_app_ends_a_rename_that_only_could_not_look_at_the_kept_reports() {
    use std::os::unix::fs::PermissionsExt as _;
    for (is_any_kept, is_more_left) in [(false, false), (true, false), (false, true), (true, true)]
    {
        let plane = a_plane();
        let handbacks = crate::handback::dir(&plane.root);
        let kept = |ws: &str| handbacks.join(format!("workspace-{ws}/1.json"));
        assert!(kept("alpha").is_file(), "the project is made with one");
        if !is_any_kept {
            std::fs::remove_dir_all(handbacks.join("workspace-alpha")).unwrap();
        }
        let autosave = crate::names::state(&plane.root).join("ws-autosave");
        for dir in [&handbacks, &autosave] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let may = |dir: &Path, mode| {
            std::fs::set_permissions(dir, std::fs::Permissions::from_mode(mode)).unwrap();
        };
        may(&handbacks, 0o000);
        if is_more_left {
            may(&autosave, 0o000);
        }
        let may_look = std::fs::read_dir(&handbacks).is_ok();
        let (code, said) = run(&plane, "alpha", "beta");
        may(&handbacks, 0o700);
        may(&autosave, 0o700);
        if may_look {
            // Root looks where it likes.
            return;
        }
        assert_eq!(code, 1, "{said:?}");
        assert!(read_journal(&plane.root).is_some());

        assert_eq!(kept_reports_follow(&plane.root).ok(), Some(is_any_kept));

        assert!(!kept("alpha").exists());
        assert_eq!(kept("beta").is_file(), is_any_kept);
        assert_eq!(
            read_journal(&plane.root).is_some(),
            is_more_left,
            "{said:?}"
        );
        if is_more_left {
            assert_eq!(
                run(&plane, "alpha", "beta").0,
                0,
                "the same command ends it"
            );
        }
    }
}

/// #10344: a rename to a name purlis no longer makes, begun before it was refused, is still
/// finished: its folder has the name already.
#[test]
fn a_rename_to_node_modules_that_already_moved_is_finished() {
    let dir = a_rename_left_by_a_sandboxed_chat("alpha", "node_modules", true);
    let root = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"commit\"\n").unwrap();
    let config = root.join("config");
    std::fs::create_dir_all(&config).unwrap();
    let plane = Plane {
        _dir: dir,
        root,
        config,
    };
    let (code, said) = run(&plane, "alpha", "node_modules");
    assert_eq!(code, 0, "{said:?}");
    assert!(plane.root.join("workspaces/node_modules").is_dir());
    assert!(read_journal(&plane.root).is_none());
}

#[test]
fn the_app_moves_the_reports_kept_for_a_workspace_a_sandboxed_chat_renamed() {
    let plane = a_rename_left_by_a_sandboxed_chat("alpha", "beta", true);
    let root = plane.path();
    let kept = |ws: &str| crate::handback::dir(root).join(format!("workspace-{ws}"));

    assert_eq!(kept_reports_follow(root).ok(), Some(true));

    assert!(
        !kept("alpha").exists(),
        "nothing is left under the old name"
    );
    assert!(
        kept("beta")
            .join("000000000000000000000001-a.json")
            .is_file(),
        "the report waits for the next chat to start in the renamed workspace"
    );
    // The rest of the rename is the command's to finish: its journal is still there.
    assert!(journal_path(root).is_file());
    // And asked again there is nothing to move.
    assert_eq!(kept_reports_follow(root).ok(), Some(false));
}

#[test]
fn kept_reports_are_moved_only_for_a_rename_whose_workspace_really_moved() {
    // The journal is a file a chat can write. It moves nothing unless the old workspace is
    // gone and the new one is there, and it names two workspaces.
    let not_moved = a_rename_left_by_a_sandboxed_chat("alpha", "beta", false);
    assert_eq!(kept_reports_follow(not_moved.path()).ok(), Some(false));

    let old_still_there = a_rename_left_by_a_sandboxed_chat("alpha", "beta", true);
    std::fs::create_dir_all(old_still_there.path().join("workspaces/alpha")).unwrap();
    assert_eq!(
        kept_reports_follow(old_still_there.path()).ok(),
        Some(false)
    );

    let no_new = a_rename_left_by_a_sandboxed_chat("alpha", "beta", true);
    std::fs::remove_dir_all(no_new.path().join("workspaces/beta")).unwrap();
    assert_eq!(kept_reports_follow(no_new.path()).ok(), Some(false));

    let no_journal = a_rename_left_by_a_sandboxed_chat("alpha", "beta", true);
    std::fs::remove_file(journal_path(no_journal.path())).unwrap();
    assert_eq!(kept_reports_follow(no_journal.path()).ok(), Some(false));

    for plane in [&not_moved, &old_still_there, &no_new, &no_journal] {
        assert!(
            crate::handback::dir(plane.path())
                .join("workspace-alpha")
                .is_dir(),
            "left where it was"
        );
    }
}

/// A plane with no git in it, workspace `alpha` holding one open todo, and a chat in it linked
/// to that todo: the todo's key, and the chat's id.
fn a_plane_with_a_chat_on_a_todo() -> (Plane, crate::work::TrackerKey, &'static str) {
    const CHAT: &str = "01K6H10000AAAAAAAAAAAAAAAA";
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("plane");
    let config = root.parent().unwrap().join("config");
    std::fs::create_dir_all(root.join("workspaces/alpha")).unwrap();
    std::fs::create_dir_all(&config).unwrap();
    let written = crate::workspaces::Plane::open(&root)
        .workspace("alpha")
        .unwrap()
        .add_todo("finish it", jiff::civil::date(1970, 1, 1).at(0, 0, 0, 0))
        .unwrap();
    let stem = written.file_stem().unwrap().to_str().unwrap();
    let todo = crate::work::TrackerKey::todo("alpha", stem).unwrap();
    let device = crate::machine::device_id(&config).unwrap();
    crate::work::log::link_chat(
        &root,
        crate::work::log::Place::Workspace("alpha"),
        &device,
        jiff::Timestamp::now(),
        todo.clone(),
        CHAT,
    )
    .unwrap();
    (
        Plane {
            _dir: dir,
            root,
            config,
        },
        todo,
        CHAT,
    )
}

/// The `renamed` alias lines in every log of workspace `ws`.
fn renamed_aliases(root: &Path, ws: &str) -> Vec<serde_json::Value> {
    let dir = crate::work::log::dir_for(root, ws);
    let mut out = Vec::new();
    for file in std::fs::read_dir(dir).unwrap().flatten() {
        for line in read(&file.path()).lines() {
            let line: serde_json::Value = serde_json::from_str(line).unwrap();
            if line["cause"] == "renamed" {
                out.push(line);
            }
        }
    }
    out
}

#[test]
fn a_chat_linked_to_a_todo_still_reaches_it_after_the_workspace_is_renamed() {
    let (plane, todo, chat) = a_plane_with_a_chat_on_a_todo();
    let (code, said) = run(&plane, "alpha", "beta");
    assert_eq!(code, 0, "{said:?}");

    let (_, stem) = todo.todo_parts().unwrap();
    let renamed = crate::work::TrackerKey::todo("beta", stem).unwrap();
    let folded = crate::work::log::fold(&plane.root);
    assert_eq!(folded.chat_link(chat), Some(renamed.clone()));
    assert_eq!(folded.chats_on(&todo), [chat]);
    let aliases = renamed_aliases(&plane.root, "beta");
    assert_eq!(aliases.len(), 1, "{aliases:?}");
    assert_eq!(aliases[0]["from"], todo.as_str());
    assert_eq!(aliases[0]["to"], renamed.as_str());
}

#[test]
fn a_rename_interrupted_around_its_links_and_finished_writes_each_alias_once() {
    for step in [Step::Move, Step::State, Step::Links, Step::Pins] {
        let (plane, _, _) = a_plane_with_a_chat_on_a_todo();
        CRASH_AFTER.with(|at| at.set(Some(step)));
        let (code, _) = run(&plane, "alpha", "beta");
        CRASH_AFTER.with(|at| at.set(None));
        assert_eq!(code, 1, "{step:?}");

        let (code, said) = run(&plane, "alpha", "beta");
        assert_eq!(code, 0, "{step:?}: {said:?}");
        assert_eq!(renamed_aliases(&plane.root, "beta").len(), 1, "{step:?}");
    }
}

#[test]
fn a_workspace_renamed_back_says_its_todo_links_stay_under_the_name_it_left() {
    let (plane, todo, chat) = a_plane_with_a_chat_on_a_todo();
    assert_eq!(run(&plane, "alpha", "beta").0, 0);
    let (code, said) = run(&plane, "beta", "alpha");
    assert_eq!(code, 0, "{said:?}");
    assert!(
        said.iter()
            .any(|line| line.contains("1 todo of 'alpha'") && line.contains("under 'beta'")),
        "{said:?}"
    );
    let folded = crate::work::log::fold(&plane.root);
    assert!(folded.cycles().is_empty());
    assert_eq!(folded.chats_on(&todo), [chat]);
}

/// #3965: the `-w <name>` purlis wrote into `memory/MEMORY.md`'s header and `workspace.md`'s
/// Log line names the new workspace, so a chat that follows it reaches one. A line a person
/// wrote that spells the old name is theirs and is kept, word for word.
#[test]
fn the_name_purlis_wrote_into_the_memory_header_and_log_line_follows_and_a_persons_line_is_kept() {
    let plane = a_plane();
    let ws = plane.root.join("workspaces/alpha");
    let theirs = "- I used to run `charter workspace remember -w alpha \"…\"` by hand.\n";
    for rel in ["workspace.md", "memory/MEMORY.md"] {
        let path = ws.join(rel);
        let mut text = read(&path);
        text.push_str(theirs);
        std::fs::write(&path, text).unwrap();
    }

    assert_eq!(run(&plane, "alpha", "beta").0, 0);

    let ws = plane.root.join("workspaces/beta");
    let memory = read(&ws.join("memory/MEMORY.md"));
    assert!(
        memory.contains("or `charter workspace remember -w beta \"…\"`, search with"),
        "{memory}"
    );
    let charter = read(&ws.join("workspace.md"));
    assert!(
        charter.contains("\n(append with `charter workspace note -w beta \"…\"`).\n"),
        "{charter}"
    );
    for text in [&memory, &charter] {
        assert!(text.ends_with(theirs), "{text}");
        assert_eq!(text.matches("-w alpha").count(), 1, "{text}");
    }
}

/// #3965: a workspace made before its plane was migrated has `charter workspace note -w alpha`
/// in its Log line. Once the plane is purlis's, that line is still the one purlis wrote, so the
/// rename rewrites it, in the spelling the plane writes now.
#[test]
fn a_line_purlis_wrote_before_the_plane_was_migrated_follows_in_the_spelling_it_writes_now() {
    let plane = a_plane();
    let ws = plane.root.join("workspaces/alpha");
    assert!(read(&ws.join("workspace.md")).contains("`charter workspace note -w alpha"));
    std::fs::rename(
        plane.root.join("charter.toml"),
        plane.root.join("purlis.toml"),
    )
    .unwrap();
    assert!(crate::names::plane_migrated(&plane.root));

    assert_eq!(run(&plane, "alpha", "beta").0, 0);

    let ws = plane.root.join("workspaces/beta");
    let charter = read(&ws.join("workspace.md"));
    assert!(
        charter.contains("\n(append with `purlis workspace note -w beta \"…\"`).\n"),
        "{charter}"
    );
    let memory = read(&ws.join("memory/MEMORY.md"));
    assert!(
        memory.contains("or `purlis workspace remember -w beta \"…\"`, search with"),
        "{memory}"
    );
    for text in [&charter, &memory] {
        assert!(!text.contains("-w alpha"), "{text}");
    }
}

/// #3965: a person who retitled `workspace.md` owns the title, but the Log line below it is
/// still the one purlis wrote, so that line follows the rename and the title stays theirs.
#[test]
fn a_retitled_workspace_md_keeps_its_title_and_its_log_line_follows() {
    let plane = a_plane();
    let path = plane.root.join("workspaces/alpha/workspace.md");
    let text = read(&path).replacen("# alpha\n", "# My own title\n", 1);
    std::fs::write(&path, text).unwrap();

    assert_eq!(run(&plane, "alpha", "beta").0, 0);

    let charter = read(&plane.root.join("workspaces/beta/workspace.md"));
    assert!(charter.starts_with("# My own title\n"), "{charter}");
    assert!(
        charter.contains("\n(append with `charter workspace note -w beta \"…\"`).\n"),
        "{charter}"
    );
    assert!(!charter.contains("-w alpha"), "{charter}");
}

/// #3965: the lines purlis wrote are rewritten once. Running the rename again, which finds no
/// `alpha`, leaves every file it rewrote byte for byte as the first run left it.
#[test]
fn running_the_rename_again_leaves_the_lines_purlis_wrote_as_they_are() {
    let plane = a_plane();
    assert_eq!(run(&plane, "alpha", "beta").0, 0);
    let ws = plane.root.join("workspaces/beta");
    let files = ["workspace.md", "memory/MEMORY.md", "todos/MEMORY.md"];
    let first: Vec<String> = files.iter().map(|rel| read(&ws.join(rel))).collect();

    assert_eq!(run(&plane, "alpha", "beta").0, 1);

    let again: Vec<String> = files.iter().map(|rel| read(&ws.join(rel))).collect();
    assert_eq!(again, first);
    assert!(first[0].contains("note -w beta"), "{}", first[0]);
}

/// A tab records its strip (#4751), so a rename moves every tab on the old strip, the strip the
/// window drew, and each view in a pane keyed by the old name, as it moves a view tab.
#[test]
fn a_move_follows_every_tab_on_the_strip_and_every_view_in_a_pane() {
    use crate::reopen::layout::{Direction, EVEN, Layout, Node, Pane, PaneView, Tab};
    let moved = Move::in_plane(Path::new("/p"), "alpha", "beta");
    let pane = |key: &str| {
        Node::Pane(Pane::View(PaneView {
            from: None,
            view: "changes".into(),
            key: key.into(),
            title: "Changes".into(),
            split: None,
        }))
    };
    let mut on_alpha = Tab::of_chat(Some("alpha"), 3);
    on_alpha.tree = Node::split(Direction::Row, EVEN, Node::chat(3), pane("alpha"));
    let mut record = Record {
        layout: Some(Layout {
            strip: Some("alpha".into()),
            tabs: vec![on_alpha, Tab::of_chat(Some("other"), 4)],
        }),
        ..Record::default()
    };

    assert!(moved.record(&mut record));

    let layout = record.layout.expect("still laid out");
    assert_eq!(layout.strip.as_deref(), Some("beta"));
    assert_eq!(layout.tabs[0].workspace.as_deref(), Some("beta"));
    assert_eq!(
        layout.tabs[0].tree,
        Node::split(Direction::Row, EVEN, Node::chat(3), pane("beta"))
    );
    assert_eq!(
        layout.tabs[1].workspace.as_deref(),
        Some("other"),
        "another strip stays"
    );
}

#[test]
fn a_workspace_rename_re_keys_focuses() {
    // R-377 (N1, #8178), over `Move::record` alone: alpha's entry becomes beta's, with its place.
    let dir = tempfile::tempdir().unwrap();
    let moved = Move::in_plane(dir.path(), "alpha", "beta");
    let at = |ws: &str, piece: Option<&str>| crate::reopen::Focus::named(ws, "svc", piece).unwrap();
    let mut record = Record {
        focuses: std::collections::BTreeMap::from([
            ("alpha".to_owned(), at("alpha", Some("fix"))),
            ("other".to_owned(), at("other", None)),
        ]),
        ..Default::default()
    };

    assert!(moved.record(&mut record));

    assert_eq!(
        record.focuses,
        std::collections::BTreeMap::from([
            ("beta".to_owned(), at("beta", Some("fix"))),
            ("other".to_owned(), at("other", None)),
        ])
    );
    assert!(!moved.record(&mut record), "a second follow moves nothing");
}

// ----- the chats the project's home started (#10618) -----

/// A project with the workspaces `alpha` and `other`, and `chats` in its home's file.
fn a_project_whose_home_keeps(chats: &serde_json::Value) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().canonicalize().unwrap();
    std::fs::write(root.join("charter.toml"), "schema = 1\n").unwrap();
    for ws in ["alpha", "other"] {
        std::fs::create_dir_all(root.join("workspaces").join(ws)).unwrap();
    }
    let file = crate::homechats::path(&root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let kept = serde_json::json!({"v": 1, "chats": chats});
    std::fs::write(&file, kept.to_string()).unwrap();
    (dir, root)
}

/// This very process, which runs.
fn this_process() -> serde_json::Value {
    serde_json::to_value(crate::homechats::Process::running(std::process::id())).unwrap()
}

/// #10618: no window may have recorded it, and no app listens here.
#[test]
fn a_chat_the_projects_home_runs_is_named_by_its_workspace_and_its_persona() {
    let dir = tempfile::tempdir().unwrap();
    let elsewhere = dir.path().canonicalize().unwrap();
    let (_dir, root) = a_project_whose_home_keeps(&serde_json::json!([]));
    let kept = serde_json::json!({"v": 1, "chats": [
        {"id": "01K6W0RKER000000000000000A", "number": 7, "began": true, "persona": "steward",
         "process": this_process(), "cwd": root.join("workspaces/alpha")},
        {"id": "01K6W0RKER000000000000000B", "number": 8, "began": true, "workspace": "alpha",
         "process": this_process()},
        {"id": "01K6W0RKER000000000000000C", "number": 9, "began": true, "process": this_process()},
        {"id": "01K6W0RKER000000000000000D", "number": 10, "began": true,
         "process": this_process(), "cwd": elsewhere},
    ]});
    std::fs::write(crate::homechats::path(&root), kept.to_string()).unwrap();

    let named = |ws: &str| open_in_app(&root, &[ws]);
    assert_eq!(named("alpha"), ["steward chat 7", "chat 8", "chat 9"]);
    assert_eq!(named("other"), ["chat 9"], "it could be in any workspace");
    assert_eq!(adopting_in_app(&root, "steward"), ["steward chat 7"]);
    assert!(adopting_in_app(&root, "devops").is_empty());

    let held = ["01K6W0RKER000000000000000A".to_owned()];
    assert_eq!(
        at_home(&root, &["alpha"], &held),
        ["chat 8", "chat 9"],
        "the window names chat 7 itself"
    );
}

#[test]
fn a_chat_of_the_home_whose_program_is_over_is_not_named_and_one_that_may_run_is() {
    let its = |number: u32, more: serde_json::Value| {
        let mut chat = serde_json::json!({
            "id": format!("01K6W0RKER00000000000000{number:02}"), "number": number,
            "began": true, "workspace": "alpha",
        });
        for (key, value) in more.as_object().unwrap() {
            chat[key] = value.clone();
        }
        chat
    };
    // Another process has its number now.
    let mut given_again = this_process();
    given_again["started"] = "1".into();
    let mut of_another_boot = this_process();
    of_another_boot["boot"] = "another".into();
    // No process has a number this high, and what became of this one is not known otherwise.
    let gone = serde_json::json!({"pid": 2_147_483_646_u32});
    let (_dir, root) = a_project_whose_home_keeps(&serde_json::json!([
        its(11, serde_json::json!({"process": given_again})),
        its(12, serde_json::json!({"process": gone})),
        its(13, serde_json::json!({"home": of_another_boot})),
        its(14, serde_json::json!({"home": this_process()})),
        its(15, serde_json::json!({})),
    ]));

    let named = open_in_app(&root, &["alpha"]);

    if crate::process::this_boot().is_some() {
        assert_eq!(named, ["chat 14", "chat 15"]);
    } else {
        assert!(!named.contains(&"chat 12".to_owned()), "{named:?}");
    }
}

#[test]
fn where_the_homes_chats_cannot_be_read_a_rename_and_a_removal_are_refused_and_say_so() {
    let (_dir, root) = a_project_whose_home_keeps(&serde_json::json!([]));
    assert!(open_in_app(&root, &["alpha"]).is_empty());
    std::fs::write(crate::homechats::path(&root), "not json").unwrap();

    for named in [
        open_in_app(&root, &["alpha"]),
        adopting_in_app(&root, "steward"),
        at_home(&root, &["alpha"], &[]),
    ] {
        assert_eq!(named.len(), 1, "{named:?}");
        assert!(named[0].contains("home.json"), "{named:?}");
    }
    let mut said = Vec::new();
    let removed = crate::wscmd::remove::remove(&root, "alpha", true, &mut |line| {
        said.push(line.to_string());
    });
    assert_eq!(removed.code, 1);
    assert!(root.join("workspaces/alpha").is_dir());
    assert!(said[0].contains("home.json"), "{said:?}");
}

/// The app is what listens, so its record is what it has open: one it cannot read hides them.
#[test]
fn where_an_apps_record_cannot_be_read_while_it_listens_a_rename_is_refused_and_says_so() {
    let (_dir, root) = a_project_whose_home_keeps(&serde_json::json!([]));
    std::fs::write(crate::reopen::path(&root), "not json").unwrap();
    assert!(open_in_app(&root, &["alpha"]).is_empty(), "nothing listens");
    let socket = crate::names::state(&root).join("app/hooks.sock");
    let _app = std::os::unix::net::UnixListener::bind(&socket).unwrap();

    let named = open_in_app(&root, &["alpha"]);

    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].contains("reopen.json"), "{named:?}");
}

/// The app's record has it in another workspace, and the home runs it in this one.
#[test]
fn a_chat_the_record_has_elsewhere_is_named_where_the_home_runs_it() {
    const ITS_ID: &str = "01K6W0RKER000000000000000A";
    let (_dir, root) = a_project_whose_home_keeps(&serde_json::json!([]));
    let chats = serde_json::json!({"v": 1, "chats": [{
        "id": ITS_ID, "number": 7, "began": true,
        "cwd": root.join("workspaces/alpha"), "process": this_process(),
    }]});
    std::fs::write(crate::homechats::path(&root), chats.to_string()).unwrap();
    let mut elsewhere = crate::reopen::Chat {
        name: "chat 7".into(),
        number: Some(7),
        cwd: Some(root.join("workspaces/other")),
        ..Default::default()
    };
    elsewhere.identity.id = Some(ITS_ID.into());
    let record = crate::reopen::Record {
        chats: vec![elsewhere],
        ..Default::default()
    };
    crate::reopen::write(&root, &record).unwrap();
    let socket = crate::names::state(&root).join("app/hooks.sock");
    let _app = std::os::unix::net::UnixListener::bind(&socket).unwrap();

    let named = open_in_app(&root, &["alpha"]);

    assert_eq!(named.len(), 1, "{named:?}");
    assert!(named[0].contains("chat 7"), "{named:?}");
}
