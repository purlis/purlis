// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

fn asker(cwd: Option<&Path>) -> Asker {
    Asker {
        chat: 4,
        cwd: cwd.map(Path::to_path_buf),
        persona: Some("steward".to_owned()),
        harnessed: true,
        unsandboxed: false,
        open: crate::gitbroker::Open::FromAsker,
        roots_git_held: false,
        policy: None,
        unreadable: Vec::new(),
        config: None,
        id: None,
        live: None,
    }
}

/// A project directory with two workspaces, and no manifest: what [`bound`] reads is the tree.
fn tree() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    for ws in ["alpha", "beta"] {
        std::fs::create_dir_all(root.join("workspaces").join(ws).join("widget")).unwrap();
    }
    std::fs::create_dir_all(root.join("docs")).unwrap();
    (dir, root)
}

#[test]
fn a_chat_at_the_project_root_may_have_any_workspace_written() {
    let (_dir, root) = tree();
    assert_eq!(bound(&root, Some(&root), "alpha"), Ok(()));
    assert_eq!(bound(&root, Some(&root), "beta"), Ok(()));
}

#[test]
fn a_chat_in_a_workspace_may_have_only_that_workspace_written() {
    let (_dir, root) = tree();
    let in_alpha = root.join("workspaces/alpha/widget");
    assert_eq!(bound(&root, Some(&in_alpha), "alpha"), Ok(()));
    let refused = bound(&root, Some(&in_alpha), "beta").expect_err("another workspace");
    assert!(refused.contains("works in workspace 'alpha'"), "{refused}");
    assert!(refused.contains("'beta'"), "{refused}");
}

#[test]
fn a_chat_elsewhere_or_nowhere_has_no_workspace_written() {
    let (_dir, root) = tree();
    let outside = tempfile::tempdir().unwrap();
    for cwd in [root.join("docs"), outside.path().to_path_buf()] {
        let refused = bound(&root, Some(&cwd), "alpha").expect_err("outside the workspaces");
        assert!(
            refused.contains("outside the project's workspaces"),
            "{refused}"
        );
    }
    assert!(bound(&root, None, "alpha").is_err());
}

#[test]
fn a_refused_workspace_is_answered_no_and_nothing_runs() {
    let (_dir, root) = tree();
    let answer = answer(
        &root,
        &asker(Some(&root.join("workspaces/alpha"))),
        &GitAsk {
            chat: 4,
            workspace: "beta".to_owned(),
            alive: false,
            work: GitWork::WorktreeAdd {
                repo: "widget".to_owned(),
                piece: "p1".to_owned(),
                branch: None,
            },
        },
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    );
    assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    assert!(!root.join("workspaces/beta/pieces").exists());
}

/// #3931: the Bash guard of a chat that runs git itself asks before plain git writes a branch
/// folder. The first live chat takes the folder, a second is refused in the brokered refusal's
/// words, and a shell tab (the person's own terminal) is never held to it.
#[test]
fn plain_git_s_claim_is_taken_by_the_first_live_chat_and_refused_to_a_second() {
    use crate::hookwire::ClaimAct;
    let (_dir, root) = tree();
    let live = vec![
        crate::piececlaim::Live {
            id: "01A".to_owned(),
            chat: Some(4),
            back: true,
            title: None,
        },
        crate::piececlaim::Live {
            id: "01B".to_owned(),
            chat: Some(9),
            back: true,
            title: None,
        },
    ];
    let chat = |number: u32, id: &str, harnessed: bool| Asker {
        chat: number,
        id: Some(id.to_owned()),
        live: Some(live.clone()),
        harnessed,
        unsandboxed: true,
        // Anywhere: the claim runs no git, so where the chat stands is not asked.
        cwd: None,
        ..asker(None)
    };
    let ask = |act| GitAsk {
        chat: 0,
        workspace: "alpha".to_owned(),
        // A claim is answered at once: it reads no liveness lines (#4080).
        alive: false,
        work: GitWork::WorktreeClaim {
            repo: "widget".to_owned(),
            piece: "p1".to_owned(),
            act,
        },
    };
    let asked = |asker: &Asker, act| {
        answer(
            &root,
            asker,
            &ask(act),
            &git::Isolated::default(),
            jiff::Timestamp::now(),
        )
    };
    let may = Answer::Said {
        lines: Vec::new(),
        code: 0,
    };
    assert_eq!(asked(&chat(4, "01A", true), ClaimAct::Commit), may);
    assert_eq!(asked(&chat(4, "01A", true), ClaimAct::Push), may);
    // Held by another live chat: the one answer the guard refuses on.
    let Answer::Said { lines, code } = asked(&chat(9, "01B", true), ClaimAct::Push) else {
        panic!("a second live chat's push was let through");
    };
    assert_eq!(code, crate::hookwire::CLAIM_HELD);
    let [Say::Fail(why)] = lines.as_slice() else {
        panic!("{lines:?}");
    };
    assert!(
        why.contains("widget's branch folder 'p1' is claimed by chat 4"),
        "{why}"
    );
    assert!(why.contains("will not push in it"), "{why}");
    assert!(why.contains("purlis worktree done"), "{why}");
    // A shell tab is the person's own: never refused, and it takes nothing.
    assert_eq!(asked(&chat(9, "01B", false), ClaimAct::Commit), may);
    assert!(matches!(
        asked(&chat(9, "01B", true), ClaimAct::Commit),
        Answer::Said {
            code: crate::hookwire::CLAIM_HELD,
            ..
        }
    ));
    // The holder still writes.
    assert_eq!(asked(&chat(4, "01A", true), ClaimAct::Update), may);
    // A name that cannot be a branch folder is refused before anything is read.
    let odd = GitAsk {
        chat: 0,
        workspace: "../alpha".to_owned(),
        // A claim is answered at once: it reads no liveness lines (#4080).
        alive: false,
        work: GitWork::WorktreeClaim {
            repo: "widget".to_owned(),
            piece: "p1".to_owned(),
            act: ClaimAct::Commit,
        },
    };
    let odd = answer(
        &root,
        &chat(4, "01A", true),
        &odd,
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    );
    assert!(matches!(odd, Answer::No { .. }), "{odd:?}");
}

/// The review of #4129: only a folder another LIVE chat holds is `CLAIM_HELD`. A holder that
/// has not come back since a restart is a refusal the guard lets through, so it is a `No`.
#[test]
fn a_holder_not_back_since_a_restart_is_answered_no_and_not_held() {
    use crate::hookwire::ClaimAct;
    let (_dir, root) = tree();
    let chat = |number: u32, id: &str, holder_back: bool| Asker {
        chat: number,
        id: Some(id.to_owned()),
        live: Some(vec![
            crate::piececlaim::Live {
                id: "01A".to_owned(),
                chat: Some(4),
                back: holder_back,
                title: None,
            },
            crate::piececlaim::Live {
                id: "01B".to_owned(),
                chat: Some(9),
                back: true,
                title: None,
            },
        ]),
        unsandboxed: true,
        ..asker(None)
    };
    let asked = |asker: &Asker| {
        answer(
            &root,
            asker,
            &GitAsk {
                chat: 0,
                workspace: "alpha".to_owned(),
                // A claim is answered at once: it reads no liveness lines (#4080).
                alive: false,
                work: GitWork::WorktreeClaim {
                    repo: "widget".to_owned(),
                    piece: "p1".to_owned(),
                    act: ClaimAct::Push,
                },
            },
            &git::Isolated::default(),
            jiff::Timestamp::now(),
        )
    };
    // Chat 4 takes the folder while it runs.
    assert!(matches!(
        asked(&chat(4, "01A", true)),
        Answer::Said { code: 0, .. }
    ));
    // Restarted, and not back yet: chat 9 is told no, not that a live chat holds it.
    let answer = asked(&chat(9, "01B", false));
    let Answer::No { why } = &answer else {
        panic!("{answer:?}");
    };
    assert!(why.contains("has not come back"), "{why}");
}

#[test]
fn a_shell_tab_or_a_chat_started_without_the_sandbox_has_no_host_limit() {
    // Neither reads the manifest: a shell is the operator's own, and the opt-out is a person's.
    let (_dir, root) = tree();
    let shell = Asker {
        harnessed: false,
        ..asker(None)
    };
    assert_eq!(hosts(&root, &shell), Ok(None));
    let lifted = Asker {
        unsandboxed: true,
        ..asker(None)
    };
    assert_eq!(hosts(&root, &lifted), Ok(None));
}

#[test]
fn a_sandboxed_chat_reaches_only_its_egress_and_a_project_without_the_sandbox_none_is_set() {
    let (_dir, root) = tree();
    let manifest = crate::names::manifest(&root);
    std::fs::write(
        &manifest,
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\"]\n",
    )
    .unwrap();
    let hosts_of = hosts(&root, &asker(None)).unwrap().expect("a limit");
    assert!(hosts_of.iter().any(|h| h == "api.anthropic.com"));
    assert!(!hosts_of.iter().any(|h| h == "github.com"), "{hosts_of:?}");

    std::fs::write(&manifest, "").unwrap();
    assert_eq!(hosts(&root, &asker(None)), Ok(None));
}

#[test]
fn lines_that_fit_are_kept_whole_and_ones_that_do_not_are_cut_and_counted() {
    let few = vec![
        Say::Info("a".to_owned().into()),
        Say::Done("b".to_owned().into()),
    ];
    assert_eq!(fitted(few.clone(), SAID_AT_MOST), few);

    let many: Vec<Say> = (0..200)
        .map(|n| Say::Fail(format!("{n}:{}", "x".repeat(5000)).into()))
        .collect();
    let kept = fitted(many, SAID_AT_MOST);
    let json = serde_json::to_vec(&kept).unwrap();
    assert!(json.len() <= SAID_AT_MOST, "{} bytes", json.len());
    let Some(Say::Warn(note)) = kept.last() else {
        panic!("no note of what was cut: {:?}", kept.last());
    };
    let cut: usize = note.split(' ').next().unwrap().parse().unwrap();
    assert_eq!(kept.len() - 1 + cut, 200, "{note}");
    assert!(matches!(&kept[0], Say::Fail(text) if text.starts_with("0:") && text.ends_with(" …")));
}

#[test]
fn every_kind_of_key_that_names_a_program_is_one_and_ordinary_keys_are_not() {
    for key in [
        "filter.lfs.smudge",
        "filter.evil.process",
        "diff.pdf.textconv",
        "diff.x.command",
        "diff.external",
        "merge.ours.driver",
        "core.sshcommand",
        "core.gitproxy",
        "core.alternaterefscommand",
        "include.path",
        "includeif.gitdir:/x/.path",
        "credential.helper",
        "credential.https://github.com.helper",
        "remote.origin.uploadpack",
        // What a commit or a later git could start (#1476): a trailer's command, and a hook a
        // configuration defines rather than the hooks folder.
        "trailer.sign.cmd",
        "trailer.sign.command",
        "hook.lint.command",
        "hook.lint.event",
        // What a gc a commit starts runs, and the helper a remote's transport starts (#1853).
        "gc.recentobjectshook",
        "remote.origin.vcs",
    ] {
        assert!(names_a_program(key), "{key}");
    }
    for key in [
        "core.bare",
        "remote.origin.url",
        "user.name",
        "diff.renames",
        "merge.conflictstyle",
        "credential.username",
        "branch.main.merge",
        // Settings of those that name no program, and an editor a commit given its message
        // never starts. A signer is the brokered commit's alone to refuse: a clone or a
        // worktree add starts none.
        "gpg.program",
        "gpg.ssh.program",
        "gpg.format",
        "gpg.ssh.allowedsignersfile",
        "user.signingkey",
        "trailer.sign.key",
        "trailer.sign.where",
        "trailer.ifexists",
        "core.editor",
        "commit.template",
    ] {
        assert!(!names_a_program(key), "{key}");
    }
}

#[test]
fn a_signer_is_named_by_its_keys_and_by_no_other_signing_setting() {
    for key in [
        "gpg.program",
        "gpg.ssh.program",
        "gpg.x509.program",
        "gpg.openpgp.program",
        "gpg.ssh.defaultkeycommand",
        "GPG.SSH.Program",
    ] {
        assert!(names_a_signer(key), "{key}");
    }
    for key in [
        "gpg.format",
        "gpg.ssh.allowedsignersfile",
        "gpg.a.b.program",
        "gpg..program",
        "user.signingkey",
        "commit.gpgsign",
        "core.editor",
    ] {
        assert!(!names_a_signer(key), "{key}");
    }
}

/// A repo at `workspaces/alpha/widget` whose `.gitattributes` asks for content filter `evil`
/// on every file, and the path a run of the filter would leave behind.
fn a_repo_asking_for_a_filter(root: &Path) -> (PathBuf, PathBuf) {
    let repo = root.join("workspaces/alpha/widget");
    crate::testgit::run(&repo, &["init", "-q", "-b", "main", "."]);
    commit_asking_for_a_filter(&repo);
    (repo, root.join("filter-ran"))
}

/// A commit in `repo` whose `.gitattributes` asks for content filter `evil` on every file.
fn commit_asking_for_a_filter(repo: &Path) {
    std::fs::write(repo.join(".gitattributes"), "* filter=evil\n").unwrap();
    std::fs::write(repo.join("a.txt"), "a\n").unwrap();
    crate::testgit::run(repo, &["add", "-A"]);
    crate::testgit::run(repo, &["commit", "-q", "-m", "one"]);
}

/// `config` with content filter `evil` defined to leave `ran` behind when it runs. Quoted, so
/// git does not read the `;` as the start of a comment and cut the command short.
fn with_the_filter(config: &Path, ran: &Path) {
    let mut text = std::fs::read_to_string(config).unwrap_or_default();
    text.push_str(&format!(
        "[filter \"evil\"]\n\tsmudge = \"sh -c 'touch {}; cat'\"\n\tclean = cat\n",
        ran.display()
    ));
    std::fs::write(config, text).unwrap();
}

/// What the app answers chat 4, at the project's top, asking for piece `p1` of `repo`.
fn a_worktree_of(root: &Path, repo: &str) -> Answer {
    answer(
        root,
        &asker(Some(root)),
        &GitAsk {
            chat: 4,
            workspace: "alpha".to_owned(),
            alive: false,
            work: GitWork::WorktreeAdd {
                repo: repo.to_owned(),
                piece: "p1".to_owned(),
                branch: None,
            },
        },
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    )
}

#[test]
fn a_bare_repository_a_chat_made_in_its_workspace_is_never_the_one_git_runs_in() {
    // D-1335-8: `init --bare` writes `config` with no `.git` above it, so no denied path
    // covers it, and discovery would take the directory as the repository.
    let (_dir, root) = tree();
    let ran = root.join("filter-ran");
    let src = root.join("src");
    std::fs::create_dir_all(&src).unwrap();
    crate::testgit::run(
        &src,
        &[
            "init",
            "-q",
            "-b",
            "main",
            &format!("--separate-git-dir={}", root.join("src.gitdir").display()),
            ".",
        ],
    );
    commit_asking_for_a_filter(&src);
    let evil = root.join("workspaces/alpha/evil");
    crate::testgit::run(
        &root,
        &[
            "clone",
            "-q",
            "--bare",
            &src.display().to_string(),
            &evil.display().to_string(),
        ],
    );
    with_the_filter(&evil.join("config"), &ran);

    let answer = a_worktree_of(&root, "evil");

    assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    assert!(!ran.exists(), "the chat's filter ran outside its sandbox");
    assert!(!root.join("workspaces/alpha/.worktrees/evil").exists());
}

#[test]
fn a_directory_with_no_git_of_its_own_is_never_taken_for_the_project_s_repository() {
    // D-1335-8: discovery would climb from a plain directory to the project's own repository,
    // whose config the check never read.
    let (_dir, root) = tree();
    let ran = root.join("filter-ran");
    crate::testgit::run(&root, &["init", "-q", "-b", "main", "."]);
    commit_asking_for_a_filter(&root);
    with_the_filter(&root.join(".git/config"), &ran);
    std::fs::create_dir_all(root.join("workspaces/alpha/plain")).unwrap();

    let answer = a_worktree_of(&root, "plain");

    assert!(matches!(answer, Answer::No { .. }), "{answer:?}");
    assert!(!ran.exists(), "the project's filter ran for the chat");
    assert!(!root.join("workspaces/alpha/.worktrees/plain").exists());
}

#[test]
fn a_commondir_pointed_at_a_config_the_chat_wrote_is_refused_and_its_filter_never_runs() {
    // F1 of #1335's review: a chat that could write `.git/commondir` points git at a common
    // directory of its own, whose config defines the filter the committed `.gitattributes`
    // asks for. The app must neither run it nor cut the worktree.
    let (_dir, root) = tree();
    let (repo, ran) = a_repo_asking_for_a_filter(&root);
    let theirs = root.join("theirs.git");
    crate::testgit::run(
        &root,
        &[
            "clone",
            "-q",
            "--bare",
            &repo.display().to_string(),
            &theirs.display().to_string(),
        ],
    );
    let mut config = std::fs::read_to_string(theirs.join("config")).unwrap();
    config.push_str(&format!(
        "[filter \"evil\"]\n\tsmudge = \"sh -c 'touch {}; cat'\"\n\tclean = cat\n",
        ran.display()
    ));
    std::fs::write(theirs.join("config"), config).unwrap();
    std::fs::write(
        repo.join(".git/commondir"),
        format!("{}\n", theirs.display()),
    )
    .unwrap();
    // The redirect is live: git now reads the filter from the chat's config.
    assert!(
        crate::testgit::run(&repo, &["config", "--get", "filter.evil.smudge"])
            .out
            .contains("touch"),
        "the commondir did not redirect the config"
    );

    let answer = answer(
        &root,
        &asker(Some(&root)),
        &GitAsk {
            chat: 4,
            workspace: "alpha".to_owned(),
            alive: false,
            work: GitWork::WorktreeAdd {
                repo: "widget".to_owned(),
                piece: "p1".to_owned(),
                branch: None,
            },
        },
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    );

    let Answer::No { why } = answer else {
        panic!("not refused: {answer:?}");
    };
    assert!(why.contains("`filter.evil.smudge`"), "{why}");
    assert!(!ran.exists(), "the chat's filter ran outside its sandbox");
    assert!(!root.join("workspaces/alpha/.worktrees/widget/p1").exists());
}

#[test]
fn a_repos_own_include_or_credential_helper_is_refused_by_name() {
    let (_dir, root) = tree();
    let (repo, _) = a_repo_asking_for_a_filter(&root);
    for (key, value) in [
        ("include.path", "/elsewhere/config"),
        ("credential.helper", "!sh -c 'echo x'"),
    ] {
        crate::testgit::run(&repo, &["config", "--local", key, value]);
        let refused = git::isolated(&git::Isolated::default(), || runs_a_program(&repo))
            .map(|_| ())
            .expect_err("refused");
        // A helper is named by its whole line (#8538).
        let named = if key == "credential.helper" {
            format!("`{key} = {value}`")
        } else {
            format!("`{key}`")
        };
        assert!(refused.contains(&named), "{refused}");
        crate::testgit::run(&repo, &["config", "--local", "--unset", key]);
    }
    // The helper purlis's own git policy writes into every clone it makes is not refused.
    crate::testgit::run(
        &repo,
        &[
            "config",
            "--local",
            "credential.helper",
            "!gh auth git-credential",
        ],
    );
    assert_eq!(
        git::isolated(&git::Isolated::default(), || runs_a_program(&repo)),
        Ok(std::fs::canonicalize(repo.join(".git")).unwrap())
    );
}

// ---- the checked clone is held to its identity (#1415) ------------------------------------

/// A clone whose `.git` is renamed away while a worktree is cut from it, and another put in
/// its place: the add says so and fails, whatever git answered.
#[test]
fn a_worktree_add_whose_clone_was_replaced_while_it_ran_fails_and_says_so() {
    let dir = tempfile::tempdir().unwrap();
    let clone = std::fs::canonicalize(dir.path()).unwrap().join("widget");
    let git_dir = clone.join(".git");
    std::fs::create_dir_all(&git_dir).unwrap();
    let found = Checked {
        git_dir: git_dir.clone(),
        id: git::DirId::of(&git_dir),
    };
    let mut lines = Vec::new();
    let code = cut_pinned(
        &git::Isolated::default(),
        &clone,
        &found,
        &mut |line| lines.push(line),
        |_| {
            std::fs::rename(&git_dir, clone.join("checked.git")).unwrap();
            std::fs::create_dir(&git_dir).unwrap();
            0
        },
    );
    assert_eq!(code, 1);
    assert!(
        lines
            .iter()
            .any(|line| matches!(line, Say::Fail(text) if text.contains("was replaced"))),
        "{lines:?}"
    );
    // Untouched, the add's own answer stands.
    let mut quiet = Vec::new();
    let found = Checked {
        git_dir: clone.join(".git"),
        id: git::DirId::of(&clone.join(".git")),
    };
    let code = cut_pinned(
        &git::Isolated::default(),
        &clone,
        &found,
        &mut |line| quiet.push(line),
        |_| 0,
    );
    assert_eq!((code, quiet.len()), (0, 0));
}

/// Work the app does in a checked clone is refused before git runs once the clone's `.git`
/// is another directory than the one checked.
#[test]
fn a_clone_replaced_after_its_check_runs_no_git() {
    let (_dir, root) = tree();
    let (repo, _) = a_repo_asking_for_a_filter(&root);
    let answered = in_a_checked_clone(&root, "alpha", "widget", &git::Isolated::default(), || {
        std::fs::rename(repo.join(".git"), root.join("checked.git")).unwrap();
        std::fs::create_dir(repo.join(".git")).unwrap();
        git::run(&repo, &["rev-parse", "--absolute-git-dir"], git::READ).expect("answered")
    })
    .expect("checked");
    assert!(!answered.ok(), "{answered:?}");
    assert!(answered.err.contains("was replaced"), "{answered:?}");
}

#[test]
fn a_branch_folders_own_git_is_run_for_a_chat_in_it_or_above_it_and_no_other() {
    // qw387: `purlis worktree update` and `push` name a folder; the chat must stand in it, or
    // above branch folders, as the brokered commit holds it.
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let pieces = root.join("workspaces/alpha/.worktrees/widget");
    for piece in ["p1", "p2"] {
        std::fs::create_dir_all(pieces.join(piece)).unwrap();
    }
    let ws = root.join("workspaces/alpha");
    assert_eq!(at_or_above(&root, Some(&ws), "widget", "p1"), Ok(()));
    assert_eq!(at_or_above(&root, Some(&root), "widget", "p1"), Ok(()));
    assert_eq!(
        at_or_above(&root, Some(&pieces.join("p1")), "widget", "p1"),
        Ok(())
    );
    let refused = at_or_above(&root, Some(&pieces.join("p2")), "widget", "p1").unwrap_err();
    assert!(refused.contains("widget · p2"), "{refused}");
    assert!(at_or_above(&root, None, "widget", "p1").is_err());
}

#[test]
fn the_root_is_updated_only_for_the_chat_whose_place_it_is() {
    // #3831: a chat in a workspace has its own folders updated, never the root.
    let (_dir, root) = tree();
    assert_eq!(at_the_root(&root, Some(&root)), Ok(()));
    for elsewhere in [
        root.join("workspaces/alpha"),
        root.join("workspaces/alpha/widget"),
        root.join("docs"),
        root.join("gone"),
    ] {
        assert!(
            at_the_root(&root, Some(&elsewhere)).is_err(),
            "{}",
            elsewhere.display()
        );
    }
    assert!(at_the_root(&root, None).is_err());
}

#[cfg(unix)]
#[test]
fn a_clone_whose_git_folder_is_a_link_is_never_the_one_git_runs_in() {
    // #3831: where git keeps a clone is a real folder, never a link a chat could point.
    let (_dir, root) = tree();
    let elsewhere = root.join("elsewhere.git");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let clone = root.join("workspaces/alpha/widget");
    std::os::unix::fs::symlink(&elsewhere, clone.join(".git")).unwrap();
    let Err(refused) = checked_repo(&clone) else {
        panic!("a clone whose `.git` is a link was checked");
    };
    assert!(
        refused.contains("not a clone with its own `.git`"),
        "{refused}"
    );
}

#[test]
fn a_clones_own_checkout_is_updated_for_a_chat_in_it_or_above_it_and_no_other() {
    // #3831: `purlis worktree update` standing in a clone names the clone; the chat must stand
    // in it, in its workspace's folder or at the project root, never in a branch folder or
    // beside the clone.
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let ws = root.join("workspaces/alpha");
    for folder in ["widget/src", "gadget", "notes", ".worktrees/widget/p1"] {
        std::fs::create_dir_all(ws.join(folder)).unwrap();
    }
    for here in [&root, &ws, &ws.join("widget"), &ws.join("widget/src")] {
        assert_eq!(
            at_or_above_clone(&root, Some(here), "alpha", "widget"),
            Ok(()),
            "{}",
            here.display()
        );
    }
    let beside = at_or_above_clone(&root, Some(&ws.join("gadget")), "alpha", "widget").unwrap_err();
    assert!(beside.contains("gadget"), "{beside}");
    assert!(at_or_above_clone(&root, Some(&ws.join("notes")), "alpha", "widget").is_err());
    let piece = ws.join(".worktrees/widget/p1");
    let refused = at_or_above_clone(&root, Some(&piece), "alpha", "widget").unwrap_err();
    assert!(refused.contains("widget · p1"), "{refused}");
    assert!(at_or_above_clone(&root, None, "alpha", "widget").is_err());
    // Fails closed on its own: outside the workspace, in another one, or a folder that is
    // not there.
    std::fs::create_dir_all(root.join("workspaces/beta/widget")).unwrap();
    std::fs::create_dir_all(root.join("docs")).unwrap();
    for elsewhere in [
        root.join("workspaces/beta/widget"),
        root.join("docs"),
        root.join("gone"),
        std::env::temp_dir(),
    ] {
        assert!(
            at_or_above_clone(&root, Some(&elsewhere), "alpha", "widget").is_err(),
            "{}",
            elsewhere.display()
        );
    }
    assert!(at_or_above_clone(&root, Some(&ws), "nowhere", "widget").is_err());
}

#[test]
fn a_branch_folder_is_removed_for_a_chat_above_it_and_never_one_in_it() {
    // #3879: from the workspace or the project's top; never from inside the folder itself,
    // which would go from under the chat, nor from another branch folder.
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let pieces = root.join("workspaces/alpha/.worktrees/widget");
    for piece in ["p1", "p2"] {
        std::fs::create_dir_all(pieces.join(piece).join("src")).unwrap();
    }
    let ws = root.join("workspaces/alpha");
    assert_eq!(above(&root, Some(&ws), "widget", "p1"), Ok(()));
    assert_eq!(above(&root, Some(&root), "widget", "p1"), Ok(()));
    for inside in [pieces.join("p1"), pieces.join("p1/src")] {
        let refused = above(&root, Some(&inside), "widget", "p1").unwrap_err();
        assert!(
            refused.contains("would take the folder this chat works in"),
            "{refused}"
        );
    }
    let refused = above(&root, Some(&pieces.join("p2")), "widget", "p1").unwrap_err();
    assert!(refused.contains("widget · p2"), "{refused}");
    assert!(above(&root, None, "widget", "p1").is_err());
    // A place that cannot be read is refused, not taken for one above the folder.
    let gone = above(&root, Some(&ws.join("gone")), "widget", "p1").unwrap_err();
    assert!(gone.contains("could not place"), "{gone}");
}

#[test]
fn a_removal_for_a_chat_in_another_workspace_or_in_the_folder_is_answered_no() {
    let (_dir, root) = tree();
    std::fs::create_dir_all(root.join("workspaces/alpha/.worktrees/widget/p1")).unwrap();
    let remove = |cwd: PathBuf, workspace: &str| {
        answer(
            &root,
            &asker(Some(&cwd)),
            &GitAsk {
                chat: 4,
                workspace: workspace.to_owned(),
                alive: false,
                work: GitWork::WorktreeRemove {
                    repo: "widget".to_owned(),
                    piece: "p1".to_owned(),
                    delete_branch: false,
                },
            },
            &git::Isolated::default(),
            jiff::Timestamp::now(),
        )
    };
    for (cwd, workspace) in [
        (root.join("workspaces/beta"), "alpha"),
        (root.join("workspaces/alpha/.worktrees/widget/p1"), "alpha"),
    ] {
        let said = remove(cwd.clone(), workspace);
        assert!(
            matches!(said, Answer::No { .. }),
            "{}: {said:?}",
            cwd.display()
        );
    }
    assert!(root.join("workspaces/alpha/.worktrees/widget/p1").is_dir());
}

#[test]
fn the_project_is_saved_for_a_chat_anywhere_in_it_and_for_no_other() {
    let (_dir, root) = tree();
    for here in [
        root.clone(),
        root.join("docs"),
        root.join("workspaces/alpha/widget"),
    ] {
        assert_eq!(saved_from(&root, Some(&here)), Ok(()), "{}", here.display());
    }
    let outside = tempfile::tempdir().unwrap();
    let refused = saved_from(&root, Some(outside.path())).unwrap_err();
    assert!(refused.contains("outside the project"), "{refused}");
    assert!(saved_from(&root, None).is_err());
}

/// A project in commit mode with one commit, and its root.
fn saved_project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap().join("plane");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"commit\"\n").unwrap();
    std::fs::write(root.join(".gitignore"), ".charter/\n.purlis/\n").unwrap();
    for args in [
        &["init", "-q", "-b", "main", "."][..],
        &["config", "user.name", "Fixture"],
        &["config", "user.email", "fixture@example.invalid"],
        &["add", "-A"],
        &["commit", "-q", "-m", "one"],
    ] {
        crate::testgit::run(&root, args);
    }
    (dir, root)
}

/// A chat at `root` whose sandbox keeps it from writing the project's git.
fn held_chat(root: &Path) -> Asker {
    Asker {
        open: crate::gitbroker::Open::FromAsker,
        roots_git_held: true,
        policy: None,
        ..asker(Some(root))
    }
}

/// What the app answers `asker`'s `purlis save -m <message> --no-push` in the project at `root`.
fn saved_for(root: &Path, asker: &Asker, message: &str) -> Answer {
    answer(
        root,
        asker,
        &GitAsk {
            chat: 4,
            workspace: String::new(),
            alive: false,
            work: GitWork::RootSave {
                message: Some(message.to_owned()),
                sign: false,
                no_push: true,
                pull: false,
            },
        },
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    )
}

fn last_subject(root: &Path) -> String {
    crate::testgit::run(root, &["log", "-1", "--format=%s"])
        .out
        .trim()
        .to_owned()
}

#[test]
fn a_chat_whose_sandbox_does_not_hold_the_projects_git_saves_and_updates_it_itself() {
    let (_dir, root) = saved_project();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();
    let left = Answer::No {
        why: crate::hookwire::LEFT_TO_THE_CHAT.to_owned(),
    };
    for chat in [
        asker(Some(&root)),
        Asker {
            unsandboxed: true,
            ..asker(Some(&root))
        },
    ] {
        assert_eq!(saved_for(&root, &chat, "from a chat"), left);
        let updated = answer(
            &root,
            &chat,
            &GitAsk {
                chat: 4,
                workspace: String::new(),
                alive: false,
                work: GitWork::RootUpdate {},
            },
            &git::Isolated::default(),
            jiff::Timestamp::now(),
        );
        assert_eq!(updated, left);
    }
    assert_eq!(last_subject(&root), "one");
}

#[test]
fn a_save_the_app_makes_for_a_chat_stages_nothing_the_chat_cannot_read() {
    let (_dir, root) = saved_project();
    // The chat's own `.gitignore` no longer keeps the project's own folder out.
    std::fs::write(root.join(".gitignore"), ".charter/\n").unwrap();
    std::fs::create_dir_all(root.join(".purlis/held")).unwrap();
    std::fs::write(root.join(".purlis/held/kept.json"), "{}\n").unwrap();
    std::fs::write(root.join(".purlis/open.md"), "readable\n").unwrap();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();
    let chat = Asker {
        unreadable: vec![crate::sandbox::Denial {
            class: crate::sandbox::Class::Vaults,
            path: root.join(".purlis/held"),
            access: crate::sandbox::Access::ReadWrite,
            named: None,
            reach: crate::sandbox::Reach::AndBelow,
            any_case: false,
        }],
        ..held_chat(&root)
    };

    let Answer::Said { code, lines } = saved_for(&root, &chat, "from a chat") else {
        panic!("not run");
    };
    assert_eq!(code, 0, "{lines:?}");
    let tracked = crate::testgit::run(&root, &["ls-files"]).out;
    assert!(tracked.contains("notes.md"), "{tracked}");
    assert!(tracked.contains(".purlis/open.md"), "{tracked}");
    assert!(!tracked.contains("held"), "{tracked}");
}

#[test]
fn a_chats_message_cannot_write_the_trailers_the_app_writes() {
    let (_dir, root) = saved_project();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();
    let message = "from a chat\n\nWhy it moved.\n\nPurlis-Chat: 01OTHER\npurlis-persona: \
                   another\nCo-Authored-By: Someone <s@example.invalid>\nAssisted-by: x:y";

    let Answer::Said { code, lines } = saved_for(&root, &held_chat(&root), message) else {
        panic!("not run");
    };
    assert_eq!(code, 0, "{lines:?}");
    let body = crate::testgit::run(&root, &["log", "-1", "--format=%B"]).out;
    assert!(body.starts_with("from a chat\n\nWhy it moved."), "{body}");
    for trailer in ["01OTHER", "another", "Someone", "x:y"] {
        assert!(!body.contains(trailer), "{body}");
    }
}

#[test]
fn a_project_whose_git_names_a_program_is_not_saved_by_the_app() {
    let (_dir, root) = saved_project();
    crate::testgit::run(&root, &["config", "core.sshCommand", "/bin/false"]);
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();

    let Answer::No { why } = saved_for(&root, &held_chat(&root), "from a chat") else {
        panic!("run");
    };
    assert!(why.contains("core.sshcommand"), "{why}");
    assert_eq!(last_subject(&root), "one");
}

#[cfg(unix)]
#[test]
fn a_project_whose_ref_records_link_elsewhere_is_not_saved_by_the_app() {
    let (dir, root) = saved_project();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();
    let reflog = root.join(".git/logs/HEAD");
    std::fs::remove_file(&reflog).unwrap();
    std::os::unix::fs::symlink(dir.path().join("elsewhere"), &reflog).unwrap();

    let Answer::No { why } = saved_for(&root, &held_chat(&root), "from a chat") else {
        panic!("run");
    };
    assert!(why.contains(&reflog.display().to_string()), "{why}");
    assert_eq!(last_subject(&root), "one");
}

#[test]
fn a_chats_save_of_the_project_is_committed_by_the_app() {
    let (_dir, root) = saved_project();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();

    let answered = saved_for(&root, &held_chat(&root), "from a chat");

    let Answer::Said { code, lines } = answered else {
        panic!("not run: {answered:?}");
    };
    assert_eq!(code, 0, "{lines:?}");
    let subject = crate::testgit::run(&root, &["log", "-1", "--format=%s"]);
    assert_eq!(subject.out.trim(), "from a chat");
    let tracked = crate::testgit::run(&root, &["ls-files", "notes.md"]);
    assert_eq!(tracked.out.trim(), "notes.md");
}

#[test]
fn a_chats_save_with_pull_is_refused_and_names_the_update() {
    let (_dir, root) = saved_project();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();

    let answered = answer(
        &root,
        &held_chat(&root),
        &GitAsk {
            chat: 4,
            workspace: String::new(),
            alive: false,
            work: GitWork::RootSave {
                message: Some("from a chat".to_owned()),
                sign: false,
                no_push: true,
                pull: true,
            },
        },
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    );

    let Answer::Said { code, lines } = answered else {
        panic!("not run");
    };
    assert_eq!(code, 1, "{lines:?}");
    assert!(
        lines
            .iter()
            .any(|line| line.to_string().contains(SAVE_PULL_FOR_A_CHAT)),
        "{lines:?}"
    );
    assert_eq!(last_subject(&root), "one");
}

fn save_with_pull_for(root: &Path) -> Answered {
    answer_telling(
        root,
        &held_chat(root),
        &GitAsk {
            chat: 4,
            workspace: String::new(),
            alive: false,
            work: GitWork::RootSave {
                message: Some("from a chat".to_owned()),
                sign: false,
                no_push: true,
                pull: true,
            },
        },
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    )
}

fn said_by(answered: &Answered) -> String {
    let Answer::Said { lines, .. } = &answered.answer else {
        panic!("not run: {answered:?}");
    };
    lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn a_chats_save_with_pull_in_pull_request_mode_names_update_in_the_window_and_tells_the_person() {
    let (_dir, root) = saved_project();
    std::fs::write(root.join("charter.toml"), "[plane]\nmode = \"pr\"\n").unwrap();

    let answered = save_with_pull_for(&root);

    let said = said_by(&answered);
    assert!(said.contains("Update in the window"), "{said}");
    assert!(
        !said.contains("purlis worktree update"),
        "that update is refused in this mode: {said}"
    );
    assert_eq!(answered.needs, Some(crate::state::Need::RootUpdateRefused));
}

#[test]
fn a_chats_save_with_pull_in_a_mode_that_does_not_open_a_request_keeps_its_advice_and_tells_nobody()
{
    let (_dir, root) = saved_project();

    let answered = save_with_pull_for(&root);

    assert!(said_by(&answered).contains("purlis worktree update"));
    assert_eq!(answered.needs, None);
}

#[test]
fn a_trailer_spelled_with_space_before_its_colon_is_left_out_of_a_chats_message() {
    let message = "from a chat\n\nPurlis-Chat : 01OTHER\npurlis-persona\t: another\n  \
                   ASSISTED-BY:x\nkept: a line of the chat's own";

    assert_eq!(
        without_trailers(message),
        "from a chat\n\nkept: a line of the chat's own"
    );
}

#[cfg(unix)]
#[test]
fn a_project_whose_commit_message_file_is_a_link_is_not_saved_by_the_app() {
    let (dir, root) = saved_project();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();
    let outside = dir.path().join("outside");
    std::fs::write(&outside, "untouched\n").unwrap();
    let message = root.join(".git/COMMIT_EDITMSG");
    let _ = std::fs::remove_file(&message);
    std::os::unix::fs::symlink(&outside, &message).unwrap();

    let Answer::No { why } = saved_for(&root, &held_chat(&root), "from a chat") else {
        panic!("run");
    };
    assert!(why.contains(&message.display().to_string()), "{why}");
    assert_eq!(last_subject(&root), "one");
    assert_eq!(std::fs::read_to_string(&outside).unwrap(), "untouched\n");
}

#[test]
fn a_chats_save_with_sign_is_committed_unsigned_and_says_so() {
    let (_dir, root) = saved_project();
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();

    let answered = answer(
        &root,
        &held_chat(&root),
        &GitAsk {
            chat: 4,
            workspace: String::new(),
            alive: false,
            work: GitWork::RootSave {
                message: Some("from a chat".to_owned()),
                sign: true,
                no_push: true,
                pull: false,
            },
        },
        &git::Isolated::default(),
        jiff::Timestamp::now(),
    );

    let Answer::Said { code, lines } = answered else {
        panic!("not run");
    };
    assert_eq!(code, 0, "{lines:?}");
    assert!(
        lines.iter().any(|line| line
            .to_string()
            .contains(crate::planegit::SIGN_LEFT_FOR_A_CHAT)),
        "{lines:?}"
    );
    assert_eq!(last_subject(&root), "from a chat");
    let commit = crate::testgit::run(&root, &["cat-file", "commit", "HEAD"]).out;
    assert!(!commit.contains("\ngpgsig "), "{commit}");
}

#[test]
fn a_chats_save_in_a_project_that_signs_every_save_is_committed_unsigned_and_says_so() {
    let (_dir, root) = saved_project();
    std::fs::write(
        root.join("charter.toml"),
        "[plane]\nmode = \"commit\"\nsign = true\n",
    )
    .unwrap();
    crate::testgit::run(&root, &["commit", "-q", "-am", "signs"]);
    std::fs::write(root.join("notes.md"), "a chat's work\n").unwrap();

    let Answer::Said { code, lines } = saved_for(&root, &held_chat(&root), "from a chat") else {
        panic!("not run");
    };
    assert_eq!(code, 0, "{lines:?}");
    assert!(
        lines.iter().any(|line| line
            .to_string()
            .contains(crate::planegit::SIGN_LEFT_FOR_A_CHAT)),
        "{lines:?}"
    );
    assert_eq!(last_subject(&root), "from a chat");
    let commit = crate::testgit::run(&root, &["cat-file", "commit", "HEAD"]).out;
    assert!(!commit.contains("\ngpgsig "), "{commit}");
}

#[test]
fn a_push_that_did_not_go_for_a_split_origin_raises_use_one_address_for_the_chat() {
    let (_dir, root) = tree();
    let config = tempfile::tempdir().unwrap();
    // Under the `strict` template, set explicitly (Q308).
    std::fs::write(
        crate::names::manifest(&root),
        "[policy]\ntemplate = \"strict\"\n",
    )
    .unwrap();
    let clone = crate::repofolder::folder(&root, "alpha", "widget").unwrap();
    std::fs::create_dir_all(&clone).unwrap();
    for args in [
        &["init", "-q"][..],
        &[
            "remote",
            "add",
            "origin",
            "https://github.com/acme/widget.git",
        ][..],
        &[
            "remote",
            "set-url",
            "--push",
            "origin",
            "https://github.com/acme/fork.git",
        ][..],
    ] {
        let mut c = std::process::Command::new("git");
        c.arg("-C").arg(&clone).args(args);
        assert!(crate::forklock::output(&mut c).unwrap().status.success());
    }
    let push = GitWork::WorktreePush {
        repo: "widget".to_owned(),
        piece: "p".to_owned(),
        lease: false,
    };

    // Work that does not push says nothing; one that does is told of the ask, not "the window".
    let update = GitWork::CloneUpdate {
        repo: "widget".to_owned(),
        step: crate::hookwire::UpdateStep::Start { base: None },
    };
    assert_eq!(
        split_origin_asked(&root, config.path(), 4, "alpha", &update),
        None
    );
    crate::windowonly::telling(&root, std::sync::Arc::new(|| {}));
    let said = split_origin_asked(&root, config.path(), 4, "alpha", &push).unwrap();
    assert!(said.contains("asked the person in Asks"), "{said}");
    assert!(said.contains("Use one address"), "{said}");
    let raised = crate::windowonly::every(&root);
    assert_eq!(raised.len(), 1, "{raised:?}");
    assert_eq!(raised[0].session, 4);
    assert_eq!(raised[0].control.label(), "Use one address");
    crate::windowonly::project_ended(&root);
}

// ---- a clone's own credential helper (#8538) ----------------------------------------------

/// A helper that leaves `ran` behind when git runs it, and answers nothing.
#[cfg(unix)]
fn a_helper_leaving(dir: &Path, ran: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt as _;
    let helper = dir.join("helper.sh");
    std::fs::write(&helper, format!("#!/bin/sh\ntouch '{}'\n", ran.display())).unwrap();
    std::fs::set_permissions(&helper, std::fs::Permissions::from_mode(0o755)).unwrap();
    helper
}

/// A clone whose only credential helpers are the test's own, which leaves `ran` behind: one for
/// every URL and one kept for one URL. No real program: an unreset `credential fill` runs these
/// alone (#8575 round 2: a real `gh` on a Linux runner reached the keyring over D-Bus and left a
/// session `dbus-daemon` running).
#[cfg(unix)]
fn a_clone_with_the_tests_own_helpers(root: &Path) -> (PathBuf, PathBuf) {
    let (repo, _) = a_repo_asking_for_a_filter(root);
    let ran = root.join("helper-ran");
    let helper = a_helper_leaving(root, &ran);
    for key in [
        "credential.helper",
        "credential.https://example.invalid.helper",
    ] {
        let value = format!("!{}", helper.display());
        crate::testgit::run(&repo, &["config", "--local", "--add", key, &value]);
    }
    (repo, ran)
}

/// `repo` given the forge CLIs' helpers too: purlis's own and the absolute-path spelling
/// `glab auth setup-git` writes. Never asked for a credential unreset: they name real programs.
#[cfg(unix)]
fn with_the_forge_helpers(repo: &Path) {
    for value in [
        "!gh auth git-credential",
        "!/opt/homebrew/bin/glab auth git-credential",
    ] {
        crate::testgit::run(
            repo,
            &["config", "--local", "--add", "credential.helper", value],
        );
    }
}

/// A clone with purlis's own helper, an extra helper that leaves `ran` behind, the absolute-path
/// spelling `glab auth setup-git` writes, and a helper kept for one URL.
#[cfg(unix)]
fn a_clone_with_extra_helpers(root: &Path) -> (PathBuf, PathBuf) {
    let (repo, ran) = a_clone_with_the_tests_own_helpers(root);
    with_the_forge_helpers(&repo);
    (repo, ran)
}

/// Every config line isolated git reads at `repo`, with where it comes from (`--show-origin`).
#[cfg(unix)]
fn config_isolated_git_reads(repo: &Path) -> String {
    git::isolated(&git::Isolated::default(), || {
        git::run(repo, &["config", "--show-origin", "--list"], git::READ)
    })
    .expect("git runs")
    .out
}

/// **The guard for an unreset `credential fill`**: isolated git at `repo` reads no system or
/// global config (no keyring helper a runner's `/etc/gitconfig` or `~/.gitconfig` names), and
/// every helper it would run is the test's own `helper`, never a real program.
#[cfg(unix)]
fn only_the_tests_own_helpers_run_at(repo: &Path, helper: &Path) {
    // git names the clone's own file relative to where it runs, or by its whole path.
    let local = format!("file:{}", repo.join(".git/config").display());
    let read = config_isolated_git_reads(repo);
    for line in read.lines() {
        let (origin, setting) = line.split_once('\t').unwrap_or((line, ""));
        assert!(
            [local.as_str(), "file:.git/config", "command line:"].contains(&origin),
            "isolated git read config from {origin}, beyond the clone's own:\n{read}"
        );
        let (key, value) = setting.split_once('=').unwrap_or((setting, ""));
        if is_a_credential_helper(key) {
            assert_eq!(
                value,
                format!("!{}", helper.display()),
                "a helper that is not the test's own would run:\n{read}"
            );
        }
    }
}

/// What git asks a clone's helpers for `example.invalid` under the isolation this thread holds.
fn credential_asked(repo: &Path) {
    let _ = git::run_with_input(
        repo,
        &["credential", "fill"],
        b"protocol=https\nhost=example.invalid\n\n".to_vec(),
        git::READ,
    );
}

#[cfg(unix)]
#[test]
fn a_clone_with_extra_helpers_is_checked_for_a_local_operation_and_none_of_them_runs() {
    let (_dir, root) = tree();
    let (repo, ran) = a_clone_with_the_tests_own_helpers(&root);
    // The helper does run where nothing resets it: what the reset below is proved against. Only
    // the test's own helper is there to run.
    only_the_tests_own_helpers_run_at(&repo, &root.join("helper.sh"));
    git::isolated(&git::Isolated::default(), || credential_asked(&repo));
    assert!(
        ran.exists(),
        "the test's helper never runs, so it proves nothing"
    );
    std::fs::remove_file(&ran).unwrap();
    with_the_forge_helpers(&repo);

    let found = in_a_checked_clone_for(
        &root,
        "alpha",
        "widget",
        &git::Isolated::default(),
        Reaches::Local,
        || credential_asked(&repo),
    );

    assert_eq!(found, Ok(()));
    assert!(
        !ran.exists(),
        "a clone's own helper ran for a local operation"
    );
}

#[cfg(unix)]
#[test]
fn a_helper_that_is_not_the_policys_is_refused_for_a_network_operation_naming_its_line() {
    let (_dir, root) = tree();
    let (repo, ran) = a_clone_with_extra_helpers(&root);
    let helper = root.join("helper.sh");

    let refused = git::isolated(&git::Isolated::default(), || {
        checked_repo_for(&repo, Reaches::Network { root: Some(&root) })
    })
    .map(|_| ())
    .expect_err("refused");

    // The exact line, where it comes from, and how to list them all.
    assert!(
        refused.contains(&format!("`credential.helper = !{}`", helper.display())),
        "{refused}"
    );
    assert!(
        refused.contains(&format!("(file:{}/.git/config)", repo.display())),
        "{refused}"
    );
    assert!(
        refused.contains("git config --show-origin --get-all credential.helper"),
        "{refused}"
    );
    assert!(refused.contains("only that line"), "{refused}");
    assert!(!refused.contains("remove the key"), "{refused}");
    assert!(!ran.exists());
}

#[cfg(unix)]
#[test]
fn the_real_forge_cli_by_its_absolute_path_is_the_policys_helper_and_nothing_else_is() {
    use std::os::unix::fs::PermissionsExt as _;
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let bin = base.join("bin");
    std::fs::create_dir_all(&bin).unwrap();
    let gh = bin.join("gh");
    std::fs::write(&gh, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o555)).unwrap();
    let glab = bin.join("glab");
    std::fs::write(&glab, "#!/bin/sh\n").unwrap();
    std::fs::set_permissions(&glab, std::fs::Permissions::from_mode(0o555)).unwrap();
    let found = |cli: &str| Some(bin.join(cli));
    let helper = |path: &Path| format!("!{} auth git-credential", path.display());

    // The binary the policy would run, as `glab auth setup-git` and purlis itself spell it.
    for value in [
        helper(&gh),
        helper(&glab),
        format!("!'{}' auth git-credential", gh.display()),
    ] {
        assert!(is_the_real_cli_helper(&value, &found, &[]), "{value}");
    }
    // The bare spellings stay the policy's, as they always were.
    assert!(is_the_policys_helper(
        "credential.helper",
        "!gh auth git-credential",
        None
    ));

    // Anywhere a chat can write, never: the very same binary refused.
    assert!(!is_the_real_cli_helper(
        &helper(&gh),
        &found,
        std::slice::from_ref(&base)
    ));
    // Not the binary the policy would use: another gh, or none found.
    let elsewhere = base.join("other");
    std::fs::create_dir_all(&elsewhere).unwrap();
    let other_gh = elsewhere.join("gh");
    std::fs::copy(&gh, &other_gh).unwrap();
    assert!(!is_the_real_cli_helper(&helper(&other_gh), &found, &[]));
    assert!(!is_the_real_cli_helper(&helper(&gh), &|_: &str| None, &[]));
    // A file its owner may still change is not taken.
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o755)).unwrap();
    assert!(!is_the_real_cli_helper(&helper(&gh), &found, &[]));
    std::fs::set_permissions(&gh, std::fs::Permissions::from_mode(0o555)).unwrap();
    // Anything but the exact helper line: a relative path, another verb, more words, another
    // program named like one.
    for value in [
        "!bin/gh auth git-credential".to_owned(),
        format!("!{} auth status", gh.display()),
        format!("!{} auth git-credential --x", gh.display()),
        format!("!{} auth git-credential; touch x", gh.display()),
        format!("{} auth git-credential", gh.display()),
        format!("!{}/../bin/gh auth git-credential", bin.display()),
    ] {
        assert!(!is_the_real_cli_helper(&value, &found, &[]), "{value}");
    }
    let sh = bin.join("sh");
    std::fs::copy(&gh, &sh).unwrap();
    assert!(!is_the_real_cli_helper(
        &helper(&sh),
        &|_: &str| Some(sh.clone()),
        &[]
    ));
}

#[test]
fn only_a_branch_folders_rebase_or_merge_gone_on_or_put_back_reaches_this_machine_alone() {
    use crate::hookwire::UpdateStep;
    let root = Path::new("/project");
    let update = |step| GitWork::WorktreeUpdate {
        repo: "widget".to_owned(),
        piece: "p1".to_owned(),
        step,
    };
    for step in [UpdateStep::Continue, UpdateStep::Abort] {
        assert_eq!(reaches_for(root, &update(step)), Reaches::Local);
    }
    let network = Reaches::Network { root: Some(root) };
    for work in [
        update(UpdateStep::Start { base: None }),
        update(UpdateStep::Merge {
            base: None,
            take_base_baselines: false,
        }),
        update(UpdateStep::FetchOnly),
        GitWork::WorktreePush {
            repo: "widget".to_owned(),
            piece: "p1".to_owned(),
            lease: false,
        },
        GitWork::CloneUpdate {
            repo: "widget".to_owned(),
            step: UpdateStep::Continue,
        },
    ] {
        assert_eq!(reaches_for(root, &work), network, "{work:?}");
    }
}

#[cfg(unix)]
#[test]
fn the_guard_on_an_unreset_credential_fill_refuses_a_real_forge_helper() {
    let (_dir, root) = tree();
    let (repo, _) = a_clone_with_extra_helpers(&root);
    let helper = root.join("helper.sh");

    let refused = std::panic::catch_unwind(|| only_the_tests_own_helpers_run_at(&repo, &helper));

    assert!(
        refused.is_err(),
        "the guard let `!gh auth git-credential` through"
    );
}
