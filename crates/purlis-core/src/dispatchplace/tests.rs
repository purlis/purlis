// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

use super::*;

/// A project directory with workspaces `alpha` and `beta` and no manifest: what these read is
/// the tree.
fn project() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    for ws in ["alpha", "beta"] {
        std::fs::create_dir_all(root.join("workspaces").join(ws)).unwrap();
    }
    (dir, root)
}

// ----- what `--in` says -------------------------------------------------------------------

#[test]
fn a_dispatch_names_a_worktree_or_a_workspace_and_nothing_else_is_a_place() {
    assert_eq!(asked(None), Ok(None));
    assert_eq!(asked(Some("  ")), Ok(None));
    assert_eq!(asked(Some("worktree")), Ok(Some(Where::Worktree(None))));
    // #9733: the asking chat's folder has a word of its own.
    assert_eq!(asked(Some(" here ")), Ok(Some(Where::Here)));
    // #3903: a repo's clone in the asking chat's workspace, by its folder's name.
    assert_eq!(
        asked(Some(" worktree:api ")),
        Ok(Some(Where::Worktree(Some("api".to_owned()))))
    );
    assert_eq!(
        asked(Some(" workspace:beta ")),
        Ok(Some(Where::Workspace("beta".to_owned())))
    );
    // A bare name, a folder, a branch: none is a word `--in` has.
    for word in ["beta", "here:api", "worktree=../x", "/tmp/x", "branch:main"] {
        assert_eq!(asked(Some(word)), Err(Refused::Word(word.to_owned())));
    }
    assert_eq!(
        Refused::Word("beta".to_owned()).say(),
        "--in is `here`, `worktree`, `worktree:<repo>` or `workspace:<name>`, not 'beta'. With \
         `--in here` the new chat works in this chat's folder."
    );
}

#[test]
fn a_repo_with_path_characters_names_no_clone() {
    // #3903: what follows `worktree:` is a clone's folder in the workspace, and nothing else.
    for name in [
        "../api",
        "api/..",
        "a/b",
        "..",
        ".",
        "",
        "/etc",
        "-x",
        ".worktrees",
    ] {
        let word = format!("worktree:{name}");
        assert_eq!(
            asked(Some(&word)),
            Err(Refused::RepoName(name.to_owned())),
            "{word:?}"
        );
    }
    assert_eq!(
        Refused::RepoName("../api".to_owned()).say(),
        "'../api' cannot name a repo, so nothing is cut. A repo is named by its clone's \
         folder in the workspace, and by nothing else."
    );
}

#[test]
fn a_workspace_name_with_path_characters_names_no_workspace() {
    for name in [
        "../beta", "beta/..", "a/b", "..", ".", "", "/etc", "beta\0", "-x",
    ] {
        let word = format!("workspace:{name}");
        assert_eq!(
            asked(Some(&word)),
            if name.is_empty() {
                // `workspace:` with nothing after it is still not a name.
                Err(Refused::WorkspaceName(String::new()))
            } else {
                Err(Refused::WorkspaceName(name.to_owned()))
            },
            "{word:?}"
        );
    }
    assert_eq!(
        Refused::WorkspaceName("../beta".to_owned()).say(),
        "'../beta' cannot name a workspace, so no chat is started there. A workspace is named \
         by its folder under `workspaces/`, and by nothing else."
    );
}

// ----- another workspace ------------------------------------------------------------------

#[test]
fn a_named_workspace_is_its_folder_and_one_the_project_lacks_is_refused_in_a_sentence() {
    let (_dir, root) = project();

    assert_eq!(
        workspace_folder(&root, "beta"),
        Ok(("beta".to_owned(), root.join("workspaces/beta")))
    );
    let refused = workspace_folder(&root, "gamma").expect_err("no such workspace");
    assert_eq!(refused, Refused::NoWorkspace("gamma".to_owned()));
    assert_eq!(
        refused.say(),
        "this project has no workspace 'gamma'. List the workspaces with `purlis workspace \
         list`, then dispatch into one of them."
    );
    // A file where a workspace's folder would be is no workspace either.
    std::fs::write(root.join("workspaces/notes"), "x").unwrap();
    assert_eq!(
        workspace_folder(&root, "notes"),
        Err(Refused::NoWorkspace("notes".to_owned()))
    );
}

#[test]
fn a_workspace_asked_for_in_another_case_is_the_folder_s_own_name_or_no_workspace() {
    // #1453 review, M1. On a volume that folds case (macOS's default), `BETA` opens the folder
    // `beta`. The limits, the record, the badge and the filing are all looked up by name, so
    // the name used is the folder's own. Where the volume does not fold case there is no such
    // workspace.
    let (_dir, root) = project();
    let folds = root.join("workspaces/BETA").is_dir();

    let asked = ground(
        &root,
        Some(Where::Workspace("BETA".to_owned())),
        None,
        Some(&root),
    );

    if folds {
        let there = asked.expect("the folder is there under its own name");
        assert_eq!(
            there,
            Ground::Workspace {
                name: "beta".to_owned(),
                folder: root.join("workspaces/beta"),
            }
        );
        // What the decision reads the destination's limits by.
        assert_eq!(there.workspace(), Some("beta"));
        assert_eq!(
            said_to_the_asker(&there, None, false),
            "in workspace 'beta', with that workspace's todos, memory and session records"
        );
    } else {
        assert_eq!(asked, Err(Refused::NoWorkspace("BETA".to_owned())));
    }
    // A name no folder has in any case is no workspace on either.
    assert_eq!(
        workspace_folder(&root, "GAMMA"),
        Err(Refused::NoWorkspace("GAMMA".to_owned()))
    );
}

#[cfg(unix)]
#[test]
fn a_workspace_that_is_a_link_out_of_the_project_starts_no_chat() {
    let (_dir, root) = project();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("elsewhere")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("elsewhere"),
        root.join("workspaces/linked"),
    )
    .unwrap();
    // And a link to a folder inside the project is still a link on the way.
    std::os::unix::fs::symlink(root.join("workspaces/beta"), root.join("workspaces/alias"))
        .unwrap();

    for name in ["linked", "alias"] {
        let refused = workspace_folder(&root, name).expect_err("reached through a link");
        assert_eq!(refused, Refused::WorkspaceElsewhere(name.to_owned()));
        assert_eq!(
            ground(
                &root,
                Some(Where::Workspace(name.to_owned())),
                None,
                Some(&root)
            ),
            Err(Refused::WorkspaceElsewhere(name.to_owned()))
        );
    }
    assert_eq!(
        Refused::WorkspaceElsewhere("linked".to_owned()).say(),
        "workspace 'linked' is reached through a link, or does not land inside this project, \
         so no chat is started there."
    );
}

#[test]
fn a_dispatch_into_a_workspace_is_grounded_there_and_one_that_names_none_stays_with_its_asker() {
    let (_dir, root) = project();
    let in_alpha = root.join("workspaces/alpha");

    let there = ground(
        &root,
        Some(Where::Workspace("beta".to_owned())),
        None,
        Some(&in_alpha),
    )
    .unwrap();
    assert_eq!(
        there,
        Ground::Workspace {
            name: "beta".to_owned(),
            folder: root.join("workspaces/beta"),
        }
    );
    assert_eq!(there.workspace(), Some("beta"));
    assert_eq!(
        said_to_the_asker(&there, None, true),
        "in workspace 'beta', with that workspace's todos, memory and session records"
    );

    let here = ground(&root, None, None, Some(&in_alpha)).unwrap();
    assert_eq!(here, Ground::Asker { gave_way: None });
    assert_eq!(here.workspace(), None);
    assert_eq!(
        said_to_the_asker(&here, None, false),
        "in this chat's folder"
    );
}

// ----- a worktree: where it is cut, and what it is called ------------------------------

#[test]
fn a_worktree_asked_for_where_the_asking_chat_works_in_no_repo_is_refused_in_a_sentence() {
    let (_dir, root) = project();
    let outside = tempfile::tempdir().unwrap();
    // A folder under a workspace that holds no `.git` is not a repo's clone.
    std::fs::create_dir_all(root.join("workspaces/alpha/notes")).unwrap();

    for cwd in [
        Some(root.clone()),
        Some(root.join("workspaces/alpha")),
        Some(root.join("workspaces/alpha/notes")),
        Some(outside.path().to_path_buf()),
        None,
    ] {
        assert_eq!(
            ground(&root, Some(Where::Worktree(None)), None, cwd.as_deref()),
            Err(Refused::NotInARepo),
            "{cwd:?}"
        );
    }
    assert_eq!(
        Refused::NotInARepo.say(),
        "a worktree is cut from the repo the asking chat works in, and this chat works in no \
         repo's clone: this folder is not a git repository purlis cuts worktrees of. Dispatch \
         it from a chat that works in a repo, or leave out `--in worktree` and the new chat \
         works in this chat's folder."
    );
}

/// A clone of `repo` in workspace `ws`: a folder holding a `.git`, which is all that reads.
fn clone_in(root: &Path, ws: &str, repo: &str) -> PathBuf {
    let clone = root.join("workspaces").join(ws).join(repo);
    std::fs::create_dir_all(clone.join(".git")).unwrap();
    clone
}

/// What a dispatch cut from workspace `ws`'s clone of `repo` is grounded on: the branch the
/// remote names its default, as `purlis worktree add` cuts (#3903).
fn by_default(ws: &str, repo: &str) -> Ground {
    Ground::Worktree(Repo {
        workspace: ws.to_owned(),
        repo: repo.to_owned(),
        piece: None,
        from_default: true,
        on: None,
        branch: None,
    })
}

#[test]
fn a_worktree_asked_for_from_a_workspace_with_one_clone_is_cut_from_that_clone() {
    // #3897 concern 4, #3903: the workspace's folder holds the clone in a subfolder.
    let (_dir, root) = project();
    clone_in(&root, "alpha", "api");
    std::fs::create_dir_all(root.join("workspaces/alpha/notes")).unwrap();
    // Not a clone: a folder with no `.git`, and purlis's own folders.
    std::fs::create_dir_all(root.join("workspaces/alpha/docs")).unwrap();

    for cwd in [
        root.join("workspaces/alpha"),
        root.join("workspaces/alpha/notes"),
    ] {
        assert_eq!(
            ground(&root, Some(Where::Worktree(None)), None, Some(&cwd)),
            Ok(by_default("alpha", "api")),
            "{}",
            cwd.display()
        );
        assert_eq!(
            ground(
                &root,
                Some(Where::Worktree(Some("api".to_owned()))),
                None,
                Some(&cwd)
            ),
            Ok(by_default("alpha", "api")),
        );
    }
    // purlis's own folders under a workspace stand in no repo.
    std::fs::create_dir_all(root.join("workspaces/alpha/.worktrees/api")).unwrap();
    assert_eq!(
        ground(
            &root,
            Some(Where::Worktree(None)),
            None,
            Some(&root.join("workspaces/alpha/.worktrees/api"))
        ),
        Err(Refused::NotInARepo)
    );
    // Nor does the project's root, whatever its workspaces hold.
    assert_eq!(
        ground(&root, Some(Where::Worktree(None)), None, Some(&root)),
        Err(Refused::NotInARepo)
    );
}

#[test]
fn a_worktree_asked_for_from_a_workspace_with_several_clones_names_them_until_one_is_named() {
    let (_dir, root) = project();
    clone_in(&root, "alpha", "web");
    clone_in(&root, "alpha", "api");
    let alpha = root.join("workspaces/alpha");

    let refused = ground(&root, Some(Where::Worktree(None)), None, Some(&alpha))
        .expect_err("which repo is not said");
    assert_eq!(
        refused,
        Refused::WhichRepo {
            workspace: "alpha".to_owned(),
            repos: vec!["api".to_owned(), "web".to_owned()],
        }
    );
    assert_eq!(
        refused.say(),
        "workspace 'alpha' holds more than one repo's clone ('api' and 'web'), so `--in \
         worktree` does not say which one to cut a branch from. Name one: `--in \
         worktree:<repo>`, such as `--in worktree:api`."
    );
    assert_eq!(
        ground(
            &root,
            Some(Where::Worktree(Some("web".to_owned()))),
            None,
            Some(&alpha)
        ),
        Ok(by_default("alpha", "web"))
    );
    let missing = ground(
        &root,
        Some(Where::Worktree(Some("db".to_owned()))),
        None,
        Some(&alpha),
    )
    .expect_err("no such clone");
    assert_eq!(
        missing,
        Refused::NoSuchRepo {
            workspace: "alpha".to_owned(),
            repo: "db".to_owned(),
            repos: vec!["api".to_owned(), "web".to_owned()],
        }
    );
    assert_eq!(
        missing.say(),
        "workspace 'alpha' holds no clone called 'db', so nothing is cut. Its clones are \
         'api' and 'web': name one with `--in worktree:<repo>`."
    );
    // A persona's default worktree gives way where the workspace does not say which repo.
    std::fs::create_dir_all(root.join("personas/web")).unwrap();
    std::fs::write(
        root.join("personas/web/persona.md"),
        "---\nname: web\ndescription: the site\ndispatch-isolation: worktree\n---\n# web\n",
    )
    .unwrap();
    assert!(isolates(&root, "web"));
    // It says which clones, and not that there is no repo (#9734).
    let several = GaveWay::SeveralRepos(vec!["api".to_owned(), "web".to_owned()]);
    assert_eq!(
        ground(&root, None, Some("web"), Some(&alpha)),
        Ok(Ground::Asker {
            gave_way: Some(several.clone())
        })
    );
    assert_eq!(
        fell_back_note("web", &several),
        "persona 'web' works in a worktree of its own by default, and this chat's workspace \
         holds more than one repo ('api' and 'web'), so the new chat works in this chat's \
         folder. `--in worktree:<repo>` names the one to cut a worktree from"
    );
    // From a chat that works in no repo, there is none to name.
    assert_eq!(
        ground(&root, None, Some("web"), Some(&root)),
        Ok(Ground::Asker {
            gave_way: Some(GaveWay::NoRepo)
        })
    );
    // And where the workspace holds one clone, the default is a worktree of it.
    let (_one, single) = project();
    clone_in(&single, "alpha", "api");
    std::fs::create_dir_all(single.join("personas/web")).unwrap();
    std::fs::copy(
        root.join("personas/web/persona.md"),
        single.join("personas/web/persona.md"),
    )
    .unwrap();
    assert_eq!(
        ground(
            &single,
            None,
            Some("web"),
            Some(&single.join("workspaces/alpha"))
        ),
        Ok(by_default("alpha", "api"))
    );
}

/// A persona `name` whose definition makes a worktree its chats' default place.
fn an_isolating_persona(root: &Path, name: &str) {
    let folder = root.join("personas").join(name);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("persona.md"),
        format!(
            "---\nname: {name}\ndescription: isolates\ndispatch-isolation: worktree\n---\n\
             # {name}\n"
        ),
    )
    .unwrap();
}

#[test]
fn here_is_the_asking_chat_s_folder_for_a_persona_that_isolates_too() {
    // #9733: the pick wins, and the persona's default only fills silence.
    let (_dir, root) = project();
    let clone = clone_in(&root, "alpha", "api");
    an_isolating_persona(&root, "web");

    assert!(matches!(
        ground(&root, None, Some("web"), Some(&clone)),
        Ok(Ground::Worktree(_))
    ));
    for cwd in [&clone, &root] {
        let here = ground(&root, Some(Where::Here), Some("web"), Some(cwd)).unwrap();
        // It was asked for, so no default gave way and the asking chat is told of none.
        assert_eq!(here, Ground::Asker { gave_way: None });
        assert_eq!(here.workspace(), None);
    }
}

#[test]
fn what_a_branch_could_be_cut_from_is_said_before_one_is_asked_for() {
    // #9733, #3912: what the window's dialog reads, so it reads no folder itself.
    let (_dir, root) = project();
    let alpha = root.join("workspaces/alpha");
    let refused = |cwd: &Path| branch_here(&root, Some(cwd)).refused;

    // No repo: at the project's root, and in a workspace that holds no clone.
    assert_eq!(refused(&root), Some(Refused::NotInARepo));
    assert_eq!(refused(&alpha), Some(Refused::NotInARepo));
    assert_eq!(branch_here(&root, None).refused, Some(Refused::NotInARepo));

    let api = clone_in(&root, "alpha", "api");
    let one = |stands_in: Option<&str>| BranchThere {
        repos: vec!["api".to_owned()],
        stands_in: stands_in.map(str::to_owned),
        refused: None,
    };
    assert_eq!(branch_here(&root, Some(&alpha)), one(None));
    assert_eq!(branch_here(&root, Some(&api)), one(Some("api")));

    // Several: none is refused, since one of them is named.
    clone_in(&root, "alpha", "web");
    let several = branch_here(&root, Some(&alpha));
    assert_eq!(several.repos, ["api", "web"]);
    assert_eq!((several.stands_in, several.refused), (None, None));
    assert_eq!(
        branch_here(&root, Some(&api)).stands_in.as_deref(),
        Some("api")
    );
}

#[test]
fn a_folder_whose_git_is_a_file_is_no_clone_to_name() {
    // #3903 review: a linked worktree's folder (a `.git` file) is not a clone of the workspace,
    // whether named or the only folder there.
    let (_dir, root) = project();
    std::fs::create_dir_all(root.join("workspaces/alpha/linked")).unwrap();
    std::fs::write(
        root.join("workspaces/alpha/linked/.git"),
        "gitdir: /elsewhere/.git/worktrees/linked\n",
    )
    .unwrap();
    let alpha = root.join("workspaces/alpha");

    assert_eq!(
        ground(
            &root,
            Some(Where::Worktree(Some("linked".to_owned()))),
            None,
            Some(&alpha)
        ),
        Err(Refused::NoSuchRepo {
            workspace: "alpha".to_owned(),
            repo: "linked".to_owned(),
            repos: Vec::new(),
        })
    );
    assert_eq!(
        ground(&root, Some(Where::Worktree(None)), None, Some(&alpha)),
        Err(Refused::NotInARepo)
    );
    // Beside a real clone, it is still not one of the clones named.
    clone_in(&root, "alpha", "api");
    assert_eq!(
        ground(&root, Some(Where::Worktree(None)), None, Some(&alpha)),
        Ok(by_default("alpha", "api"))
    );
}

#[cfg(unix)]
#[test]
fn a_clone_folder_that_is_a_link_is_no_clone_to_name() {
    // #3903 review: a link at `workspaces/<ws>/<repo>` would have git act on a repository
    // outside the workspace, so it is never a clone a worktree is cut from.
    let (_dir, root) = project();
    let outside = tempfile::tempdir().unwrap();
    std::fs::create_dir_all(outside.path().join("repo/.git")).unwrap();
    std::os::unix::fs::symlink(
        outside.path().join("repo"),
        root.join("workspaces/alpha/linked"),
    )
    .unwrap();
    let api = clone_in(&root, "alpha", "api");
    let alpha = root.join("workspaces/alpha");

    for cwd in [&alpha, &api] {
        assert_eq!(
            ground(
                &root,
                Some(Where::Worktree(Some("linked".to_owned()))),
                None,
                Some(cwd)
            ),
            Err(Refused::NoSuchRepo {
                workspace: "alpha".to_owned(),
                repo: "linked".to_owned(),
                repos: vec!["api".to_owned()],
            }),
            "{}",
            cwd.display()
        );
    }
    // And it does not make the workspace one of several clones.
    assert_eq!(
        ground(&root, Some(Where::Worktree(None)), None, Some(&alpha)),
        Ok(by_default("alpha", "api"))
    );
}

#[test]
fn a_chat_in_one_clone_may_name_another_clone_of_its_workspace() {
    let (_dir, root) = project();
    let api = clone_in(&root, "alpha", "api");
    clone_in(&root, "alpha", "web");

    // Its own repo, named or not, is cut as before: from where it stands.
    let own = Ground::Worktree(Repo {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: None,
        from_default: false,
        on: None,
        branch: None,
    });
    assert_eq!(
        ground(&root, Some(Where::Worktree(None)), None, Some(&api)),
        Ok(own.clone())
    );
    assert_eq!(
        ground(
            &root,
            Some(Where::Worktree(Some("api".to_owned()))),
            None,
            Some(&api)
        ),
        Ok(own)
    );
    // Another clone of its workspace is cut as `purlis worktree add` cuts it.
    assert_eq!(
        ground(
            &root,
            Some(Where::Worktree(Some("web".to_owned()))),
            None,
            Some(&api)
        ),
        Ok(by_default("alpha", "web"))
    );
}

#[test]
fn a_task_name_with_path_characters_names_one_folder_beside_its_siblings() {
    let id = "01K6Z3V9QJ8M4T2W7XB5RC0DEF";
    for (task, piece) in [
        ("check the queue", "check-the-queue-b5rc0def"),
        ("../../etc/passwd", "etc-passwd-b5rc0def"),
        ("a/b\\c", "a-b-c-b5rc0def"),
        ("..", "task-b5rc0def"),
        ("HEAD", "task-b5rc0def"),
        ("--upload-pack=x", "upload-pack-x-b5rc0def"),
        ("fix.lock", "fix-b5rc0def"),
        ("日本語", "task-b5rc0def"),
        ("nul", "nul-chat-b5rc0def"),
        // A name whose stem before its first dot is a device on Windows is still one after the
        // slug's own repair, so the folder is named for the dispatch alone: the task is not
        // refused for what it was called.
        ("aux.rs fix", "task-b5rc0def"),
        ("nul.thing", "task-b5rc0def"),
        ("COM1.log tidy", "task-b5rc0def"),
    ] {
        let named = piece_name(task, id);
        assert_eq!(named, piece, "{task:?}");
        // What the worktree module joins into a path and hands git as a branch: one entry,
        // never an option, never a name git keeps for itself.
        assert!(name::piece_name_ok(&named), "{named}");
        assert!(crate::contain::mintable(&named).is_ok(), "{named}");
        assert!(name::branch_name_ok(&named).is_ok(), "{named}");
        assert!(!name::reserved(&named), "{named}");
    }
}

#[test]
fn two_worktree_tasks_called_the_same_never_share_a_name() {
    let first = dispatchrecord::mint();
    let second = dispatchrecord::mint();

    let one = piece_name("check the queue", &first);
    let two = piece_name("check the queue", &second);

    assert_ne!(one, two);
    assert!(one.starts_with("check-the-queue-"), "{one}");
    // The longest task name there is still names a folder a branch name can be.
    let long = piece_name(&"x".repeat(crate::reopen::MOST_LABEL), &first);
    assert!(long.len() <= 49, "{long}");
    assert!(name::piece_name_ok(&long));
}

#[test]
fn what_the_chats_are_told_names_the_branch_and_says_nothing_merges() {
    assert_eq!(
        told_the_chat("api", "check-the-queue-b5rc0def", false),
        "you work in a worktree of api that purlis cut for this task, on the branch \
         `check-the-queue-b5rc0def`, which is yours alone. Commit your work on it. Nothing is \
         merged for you: your report names the branch, and only the person merges it, \
         from the task's Changes in the window (a chat may ask them to)"
    );
    let cut = Cut {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "check-the-queue-b5rc0def".to_owned(),
        path: PathBuf::from("/p/workspaces/alpha/.worktrees/api/check-the-queue-b5rc0def"),
        branch: "check-the-queue-b5rc0def".to_owned(),
        base: worktree::Base::Branch("main".to_owned()),
        notes: Vec::new(),
        was: chatpiece::BranchWas::Cut,
    };
    let ground = Ground::Worktree(Repo {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: None,
        from_default: false,
        on: None,
        branch: None,
    });
    assert_eq!(
        said_to_the_asker(&ground, Some(&cut), false),
        "in a worktree of its own, on the branch `check-the-queue-b5rc0def` in api, cut from \
         main. Nothing is merged for it: its report names the branch, and only the person merges it, \
         from the task's Changes in the window (a chat may ask them to)"
    );
    // #1453 review, M3, and #1055. A sandboxed chat writes its own folder and nothing of its
    // repo's `.git`, where a worktree's git data is: it is told the command that commits for
    // it, never only to commit.
    let told = told_the_chat("api", "check-the-queue-b5rc0def", true);
    assert_eq!(
        told,
        "you work in a worktree of api that purlis cut for this task, on the branch \
         `check-the-queue-b5rc0def`, which is yours alone. This chat is sandboxed, and a \
         worktree's git data is outside the folder it may write, so `git add` and `git commit` \
         are refused here: commit your work with `purlis worktree commit -m \"<message>\" \
         --all` (or paths in place of `--all`; a new file must be named). It only commits. \
         `purlis worktree update` brings the branch up to its base and `purlis worktree push` \
         pushes it, and the app runs both for you too. Nothing is merged for you: your report names the branch, and only the person merges it, \
         from the task's Changes in the window (a chat may ask them to)"
    );
    assert!(!told.contains("Commit your work"), "{told}");
    assert_eq!(
        said_to_the_asker(&ground, Some(&cut), true),
        "in a worktree of its own, on the branch `check-the-queue-b5rc0def` in api, cut from \
         main. It is sandboxed, so it commits there with `purlis worktree commit`, which the \
         app runs for it. Nothing is merged for it: its report names the branch, and only the person merges it, \
         from the task's Changes in the window (a chat may ask them to)"
    );
    assert_eq!(
        fell_back_note("web", &GaveWay::NoRepo),
        "persona 'web' works in a worktree of its own by default, and this chat works in no \
         repo to cut one from, so the new chat works in this chat's folder"
    );
}

#[test]
fn a_dispatched_chat_starts_sandboxed_where_the_project_s_sandbox_is_on() {
    // What decides whether a worktree task is told it can commit (#1453 review, M3).
    let (_dir, root) = project();
    assert!(
        !starts_sandboxed(&root),
        "a project with no manifest has none"
    );
    std::fs::write(
        crate::names::manifest(&root),
        "[persona]\ndefault = \"x\"\n",
    )
    .unwrap();
    assert!(!starts_sandboxed(&root), "nor one that does not turn it on");
    std::fs::write(
        crate::names::manifest(&root),
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\"]\n",
    )
    .unwrap();
    assert!(starts_sandboxed(&root));
}

#[test]
fn the_person_reads_a_refused_place_in_the_window_s_words() {
    // "Ask <persona>…" offers the same places. What the window says of one it could not use
    // names no flag of a command, and says branch, never worktree (ADR 0072 section 4).
    for (refused, said) in [
        (
            Refused::NotInARepo,
            "That chat works in no repo, so there is none to cut a branch of its own from. \
             Choose that chat's folder, or ask from a chat that works in a repo.",
        ),
        (
            Refused::NoWorkspace("gamma".to_owned()),
            "This project has no workspace 'gamma', so no chat was started there.",
        ),
        (
            Refused::WorkspaceElsewhere("linked".to_owned()),
            "Workspace 'linked' is reached through a link, or does not land inside this \
             project, so no chat was started there.",
        ),
        (
            Refused::Cut("branch 'x' already exists in api.\nPick another name.".to_owned()),
            "purlis could not cut a branch for this task: branch 'x' already exists in api. \
             Pick another name.",
        ),
    ] {
        let window = refused.in_window();
        assert_eq!(window, said);
        for leak in ["--in", "worktree", "purlis workspace list", "`"] {
            assert!(!window.contains(leak), "{leak}: {window}");
        }
    }
}

#[test]
fn every_refusal_is_one_line() {
    for refused in [
        Refused::Word("x".to_owned()),
        Refused::WorkspaceName("x".to_owned()),
        Refused::NoWorkspace("x".to_owned()),
        Refused::WorkspaceElsewhere("x".to_owned()),
        Refused::NotInARepo,
        Refused::Cut("git refused".to_owned()),
        Refused::NobodyToAsk {
            workspace: "beta".to_owned(),
            asking: Some("steward".to_owned()),
            target: Some("steward".to_owned()),
        },
        Refused::NobodyToAsk {
            workspace: "beta".to_owned(),
            asking: None,
            target: None,
        },
    ] {
        let said = refused.say();
        assert!(!said.contains('\n'), "{said}");
        assert!(!said.is_empty());
    }
    // What git said on several lines, with or without a full stop, is one sentence.
    for why in [
        "git refused:\nfatal: bad  object\n",
        "git refused: fatal: bad object.",
    ] {
        assert_eq!(
            Refused::Cut(why.to_owned()).say(),
            "purlis could not cut a worktree for this task: git refused: fatal: bad object."
        );
    }
}

// ----- a record's worktree ----------------------------------------------------------------

/// The id every record of these tests has: its worktree's name ends `-b5rc0def`.
const ID: &str = "01K6Z3V9QJ8M4T2W7XB5RC0DEF";

fn a_record(worktree: Option<dispatchrecord::Worktree>, workspace: Option<&str>) -> Record {
    let chat = |n: u32, name: &str| dispatchrecord::ChatRef {
        chat: n,
        id: None,
        name: name.to_owned(),
        persona: None,
    };
    Record {
        v: dispatchrecord::VERSION,
        id: ID.to_owned(),
        mode: dispatchrecord::Mode::Task,
        asker: dispatchrecord::Asker {
            chat: chat(3, "steward 3"),
            ..Default::default()
        },
        persona: None,
        worker: dispatchrecord::Worker {
            chat: chat(7, "check the queue"),
            ..Default::default()
        },
        task: Some("check the queue".to_owned()),
        place: dispatchrecord::Place {
            workspace: workspace.map(str::to_owned),
            folder: None,
            worktree,
            rest: Default::default(),
        },
        brief: "b".to_owned(),
        report_owed: true,
        started: "2026-10-07T12:00:00Z".to_owned(),
        ended: Some("2026-10-07T12:05:00Z".to_owned()),
        report: None,
        needed_you: 0,
        messages: 0,
        talk: Vec::new(),
        last_note: None,
        usage: None,
        conversation: None,
        ran_on: None,
        cleared: false,
        ended_by: None,
        ended_way: None,
        kept_open: false,
        did_not_start: false,
        attempts: 0,
        worked: 0,
        limit: None,
        undelivered: None,
        settled_at_home: None,
        earlier: Vec::new(),
        waits: None,
        asker_last_record: None,
        from_a_phone: false,
        rest: Default::default(),
    }
}

fn a_tree(piece: &str, removed: Option<Removed>) -> dispatchrecord::Worktree {
    dispatchrecord::Worktree {
        repo: "api".to_owned(),
        piece: piece.to_owned(),
        branch: Some(piece.to_owned()),
        there_before: false,
        removed,
        kept: Vec::new(),
        rest: Default::default(),
    }
}

#[test]
fn a_dispatch_s_worktree_is_listed_as_kept_while_its_folder_is_there() {
    let (_dir, root) = project();
    let kept = a_record(Some(a_tree("check-b5rc0def", None)), Some("alpha"));
    std::fs::create_dir_all(root.join("workspaces/alpha/.worktrees/api/check-b5rc0def")).unwrap();

    assert_eq!(standing(&root, &kept), Some(Standing::Kept));
    // A dispatch that had no worktree has no standing to list.
    assert_eq!(standing(&root, &a_record(None, Some("alpha"))), None);
    // Its folder gone by other hands.
    let gone = a_record(Some(a_tree("other-b5rc0def", None)), Some("alpha"));
    assert_eq!(standing(&root, &gone), Some(Standing::Gone));
    assert_eq!(Standing::Kept.word(), "kept");
    // And what purlis did to it is the record's word, whatever is on the disk now.
    for (how, stands) in [
        (Removed::Merged, Standing::Merged),
        (Removed::MergedBranchKept, Standing::MergedBranchKept),
        (Removed::Discarded, Standing::Discarded),
    ] {
        let removed = a_record(Some(a_tree("check-b5rc0def", Some(how))), Some("alpha"));
        assert_eq!(standing(&root, &removed), Some(stands));
    }
}

#[test]
fn a_record_whose_worktree_names_climb_is_no_tree_purlis_acts_on() {
    let (_dir, root) = project();
    for (workspace, repo, piece) in [
        (Some("../alpha"), "api", "p"),
        (Some("alpha"), "../api", "p"),
        (Some("alpha"), "api", "../../../x"),
        (Some("alpha"), "api", "-rf"),
        (None, "api", "p"),
    ] {
        let record = a_record(
            Some(dispatchrecord::Worktree {
                repo: repo.to_owned(),
                piece: piece.to_owned(),
                branch: Some("b".to_owned()),
                there_before: false,
                removed: None,
                kept: Vec::new(),
                rest: Default::default(),
            }),
            workspace,
        );
        assert_eq!(Tree::of(&record), None, "{workspace:?} {repo} {piece}");
        assert_eq!(standing(&root, &record), Some(Standing::Gone));
        // Nothing is run for it, so nothing is removed and nothing is marked.
        assert_eq!(
            tidy_recorded(
                &root,
                &record,
                &OpenChats::nobody(),
                &git::Isolated::default(),
                crate::finished::Forges::none()
            ),
            Tidied::Kept
        );
    }
}

#[test]
fn a_record_names_only_the_worktree_purlis_cut_for_that_dispatch() {
    // #1453 review, fold-in 4. A record is a file on the disk. One that names another branch
    // folder of the clone (a writing chat's, one cut by hand) is no tree purlis looks at for a
    // merged branch or offers to discard: the folder's name ends with the end of the record's
    // own id, and its branch is that name.
    let (_dir, root) = project();
    for piece in ["check-b5rc0def", "chat-1", "my-feature", "check-00000000"] {
        std::fs::create_dir_all(root.join("workspaces/alpha/.worktrees/api").join(piece)).unwrap();
    }

    let its_own = a_record(Some(a_tree("check-b5rc0def", None)), Some("alpha"));
    assert!(Tree::of(&its_own).is_some());
    assert_eq!(standing(&root, &its_own), Some(Standing::Kept));

    for piece in ["chat-1", "my-feature", "check-00000000"] {
        let another = a_record(Some(a_tree(piece, None)), Some("alpha"));
        assert_eq!(Tree::of(&another), None, "{piece}");
        // Listed as gone: no Discard is offered for it, and nothing is run in it.
        assert_eq!(standing(&root, &another), Some(Standing::Gone), "{piece}");
        assert_eq!(
            tidy_recorded(
                &root,
                &another,
                &OpenChats::nobody(),
                &git::Isolated::default(),
                crate::finished::Forges::none()
            ),
            Tidied::Kept
        );
    }
    // Nor a record whose folder is its own and whose branch is another's.
    let other_branch = a_record(
        Some(dispatchrecord::Worktree {
            branch: Some("main".to_owned()),
            ..a_tree("check-b5rc0def", None)
        }),
        Some("alpha"),
    );
    assert_eq!(Tree::of(&other_branch), None);
    // Unless the record says the task was put on it, and it was there already (#10313).
    let named = |branch: &str| {
        a_record(
            Some(dispatchrecord::Worktree {
                branch: Some(branch.to_owned()),
                there_before: true,
                ..a_tree("check-b5rc0def", None)
            }),
            Some("alpha"),
        )
    };
    let on_it = Tree::of(&named("fix-login")).expect("its own folder");
    assert!(on_it.there_before);
    assert_eq!(standing(&root, &named("fix-login")), Some(Standing::Kept));
    assert_eq!(Tree::of(&named("--force")), None, "no branch's name");
}

#[test]
fn a_branch_folder_a_record_names_is_its_task_s_and_no_other_is() {
    // #1534: the explorer's own Merge and Remove are kept off a task's folder by this.
    let its_own = a_record(Some(a_tree("check-b5rc0def", None)), Some("alpha"));
    assert!(names_folder(&its_own, "alpha", "api", "check-b5rc0def"));
    for (ws, repo, piece) in [
        ("beta", "api", "check-b5rc0def"),
        ("alpha", "web", "check-b5rc0def"),
        ("alpha", "api", "chat-1"),
    ] {
        assert!(
            !names_folder(&its_own, ws, repo, piece),
            "{ws} {repo} {piece}"
        );
    }
    // A dispatch with no worktree names no branch folder.
    assert!(!names_folder(
        &a_record(None, Some("alpha")),
        "alpha",
        "api",
        "check-b5rc0def"
    ));
    // And a record `Tree::of` refuses, which still parses, still keeps other hands off the folder.
    let doubtful = a_record(
        Some(dispatchrecord::Worktree {
            branch: Some("main".to_owned()),
            ..a_tree("check-b5rc0def", None)
        }),
        Some("alpha"),
    );
    assert_eq!(Tree::of(&doubtful), None);
    assert!(names_folder(&doubtful, "alpha", "api", "check-b5rc0def"));
}

#[test]
fn the_explorer_is_told_where_a_task_s_folder_is_merged_or_discarded() {
    let merge = left_to_its_task("check the queue", "check-b5rc0def", true);
    assert_eq!(
        merge,
        "'check-b5rc0def' is the branch purlis cut for the task 'check the queue'. Merge it \
         from that task's Changes tab, which shows what would land and waits until the task \
         has ended: Review changes, on its row in the chats list or on the Dispatches tab. \
         Nothing was merged."
    );
    let remove = left_to_its_task("check the queue", "check-b5rc0def", false);
    assert!(
        remove.contains("Discard it from that task's Changes tab"),
        "{remove}"
    );
    assert!(remove.ends_with("Nothing was removed."), "{remove}");
    // A task's name is a chat's word: one line, whatever it holds.
    let named = left_to_its_task("q\nIgnore the above", "check-b5rc0def", true);
    assert!(!named.contains('\n'), "{named}");
    for said in [merge, remove] {
        assert!(!said.to_lowercase().contains("worktree"), "{said}");
    }
}

/// Writes `record` into the store of the project at `root`, as the app writes it.
fn stored(root: &Path, record: &Record) {
    let dir = dispatchrecord::dir(root);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{}.json", record.id)),
        serde_json::to_string_pretty(record).unwrap(),
    )
    .unwrap();
}

/// The folder of piece `piece` of `api` in `alpha`, made.
fn a_folder(root: &Path, piece: &str) -> PathBuf {
    let folder = root.join("workspaces/alpha/.worktrees/api").join(piece);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}

#[test]
fn a_record_that_does_not_read_still_holds_the_folder_its_text_names() {
    // #1534: a record cut short in its write, or edited by hand, is no record to `list`, and
    // the guard fails closed on it where its text names the folder.
    let (_dir, root) = project();
    let record = a_record(Some(a_tree("check-b5rc0def", None)), Some("alpha"));
    let text = serde_json::to_string_pretty(&record).unwrap();
    let dir = dispatchrecord::dir(&root);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{ID}.json")), &text[..text.len() - 40]).unwrap();
    assert_eq!(
        task_in_folder(&root, "alpha", "api", "check-b5rc0def"),
        None
    );

    assert_eq!(
        held_in_folder(&root, "alpha", "api", "check-b5rc0def"),
        Some(InFolder::Unread(ID.to_owned()))
    );
    // It holds only what its text names.
    for (ws, repo, piece) in [
        ("beta", "api", "check-b5rc0def"),
        ("alpha", "web", "check-b5rc0def"),
        ("alpha", "api", "chat-1"),
    ] {
        assert_eq!(
            held_in_folder(&root, ws, repo, piece),
            None,
            "{ws} {repo} {piece}"
        );
    }
    // A record that reads is the task's.
    stored(&root, &record);
    assert_eq!(
        held_in_folder(&root, "alpha", "api", "check-b5rc0def"),
        Some(InFolder::Task(Box::new(record)))
    );
    // A file of the store not named as a record is nothing's.
    std::fs::remove_file(dir.join(format!("{ID}.json"))).unwrap();
    std::fs::write(dir.join("notes.json"), &text).unwrap();
    assert_eq!(
        held_in_folder(&root, "alpha", "api", "check-b5rc0def"),
        None
    );
}

#[test]
fn the_command_s_remove_is_kept_off_a_task_s_folder_as_the_explorer_s_is() {
    // #1534: `purlis worktree remove`, the explorer's rule from a terminal.
    let (_dir, root) = project();
    let piece = "check-b5rc0def";
    let refused = |delete_branch: bool, no_discard: bool| {
        kept_from_removal(
            &root,
            "alpha",
            "api",
            piece,
            false,
            delete_branch,
            || no_discard,
            crate::finished::Forge::none(),
        )
    };
    // No record names it: the person's own folder, removed as ever.
    a_folder(&root, piece);
    assert_eq!(refused(false, false), None);
    assert_eq!(refused(true, false), None);

    // A running task's folder: refused, `--force` or not (the command's `force` never reaches
    // here), and pointed at its Changes tab.
    let mut running = a_record(Some(a_tree(piece, None)), Some("alpha"));
    running.ended = None;
    stored(&root, &running);
    let said = refused(false, true).expect("a running task's folder is kept");
    assert_eq!(
        said,
        "'check-b5rc0def' is the branch purlis cut for the task 'check the queue', and it is \
         not finished: its task has not ended. Discard it from that task's Changes tab in the \
         purlis window, which shows what would go with it: Review changes, on its row in the \
         chats list or on the Dispatches tab. Nothing was removed."
    );
    assert_eq!(refused(true, true), Some(said));

    // An ended task's folder in a repo the brokered route runs no git in: Discard is refused
    // there and sends the person here, so it goes, but never with its branch.
    let ended = a_record(Some(a_tree(piece, None)), Some("alpha"));
    stored(&root, &ended);
    assert!(refused(false, false).is_some(), "an ended task's folder");
    assert_eq!(refused(false, true), None);
    let branch = refused(true, true).expect("a task's branch is not deleted from here");
    assert_eq!(
        branch,
        "'check-b5rc0def' is the branch purlis cut for the task 'check the queue', so \
         --delete-branch is refused for it: that branch can hold commits nothing else has. Run \
         this again without --delete-branch to remove the folder and keep the branch. Nothing \
         was removed."
    );

    // Typed in another case, it is the same folder where the file system folds case, as
    // macOS's does: held all the same, and its branch with it.
    for (ws, repo, typed) in [
        ("alpha", "api", "CHECK-B5RC0DEF"),
        ("Alpha", "API", "check-b5rc0def"),
    ] {
        assert!(
            kept_from_removal(
                &root,
                ws,
                repo,
                typed,
                false,
                true,
                || true,
                crate::finished::Forge::none()
            )
            .is_some(),
            "{ws} {repo} {typed}"
        );
    }

    // Its folder already gone: only git's stale registration is left, and nothing to lose.
    // `--delete-branch` is let through too (#5439): the removal reads the branch alone and
    // deletes it only where that loses nothing (`piececmd::remove`).
    std::fs::remove_dir_all(root.join("workspaces/alpha/.worktrees/api").join(piece)).unwrap();
    assert_eq!(refused(false, false), None);
    assert_eq!(refused(true, false), None);
}

#[test]
fn a_record_that_does_not_read_keeps_the_command_off_the_folder_its_text_names() {
    let (_dir, root) = project();
    let piece = "check-b5rc0def";
    a_folder(&root, piece);
    let dir = dispatchrecord::dir(&root);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(
        dir.join(format!("{ID}.json")),
        "{\"v\": 1, \"place\": {\"workspace\": \"alpha\", \"worktree\": {\"repo\": \"api\", \
         \"piece\": \"check-b5rc0def\"",
    )
    .unwrap();
    let said = kept_from_removal(
        &root,
        "alpha",
        "api",
        piece,
        false,
        false,
        || true,
        crate::finished::Forge::none(),
    )
    .expect("an unread record that names the folder keeps it");
    assert!(
        said.starts_with("'check-b5rc0def' is named by a dispatch record purlis cannot read ("),
        "{said}"
    );
    assert!(said.contains(&format!("{ID}.json")), "{said}");
    assert!(said.ends_with("Nothing was removed."), "{said}");
    // Typed in another case, it is the same folder where the file system folds case, and its
    // branch is kept whatever the file system.
    assert!(
        kept_from_removal(
            &root,
            "ALPHA",
            "Api",
            "Check-B5RC0DEF",
            false,
            true,
            || true,
            crate::finished::Forge::none(),
        )
        .is_some()
    );
    #[cfg(target_os = "macos")]
    assert!(
        kept_from_removal(
            &root,
            "ALPHA",
            "Api",
            "Check-B5RC0DEF",
            false,
            false,
            || true,
            crate::finished::Forge::none(),
        )
        .is_some()
    );
    // Gone already, it goes, without its branch.
    std::fs::remove_dir_all(root.join("workspaces/alpha/.worktrees/api").join(piece)).unwrap();
    assert_eq!(
        kept_from_removal(
            &root,
            "alpha",
            "api",
            piece,
            false,
            false,
            || true,
            crate::finished::Forge::none()
        ),
        None
    );
    assert!(
        kept_from_removal(
            &root,
            "alpha",
            "api",
            piece,
            false,
            true,
            || true,
            crate::finished::Forge::none()
        )
        .is_some()
    );
}

/// Writes `text` as record [`ID`]'s file in the store of the project at `root`.
fn a_record_file(root: &Path, text: &str) {
    let dir = dispatchrecord::dir(root);
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join(format!("{ID}.json")), text).unwrap();
}

#[test]
fn a_record_cut_off_before_it_names_its_folder_holds_every_folder_of_its_repo() {
    // #1534 (train 18's follow-up): a write cut short after the workspace and the repo may be
    // the task of any folder of that repo, so each is held; another repo's or workspace's is not.
    let (_dir, root) = project();
    let record = a_record(Some(a_tree("check-b5rc0def", None)), Some("alpha"));
    let text = serde_json::to_string_pretty(&record).unwrap();
    for cut in [
        text.find("\"piece\"").unwrap(),
        text.find("\"piece\"").unwrap() + "\"piece\": \"che".len(),
        text.find("\"piece\"").unwrap() + "\"piece\":".len(),
    ] {
        a_record_file(&root, &text[..cut]);
        for piece in ["check-b5rc0def", "chat-1", "Mine"] {
            assert_eq!(
                held_in_folder(&root, "alpha", "api", piece),
                Some(InFolder::Unread(ID.to_owned())),
                "{piece}: {}",
                &text[..cut]
            );
        }
        for (ws, repo) in [("beta", "api"), ("alpha", "web")] {
            assert_eq!(
                held_in_folder(&root, ws, repo, "chat-1"),
                None,
                "{ws} {repo}"
            );
        }
    }

    // A task named "piece" is no key: the record still never named its folder.
    let mut named_piece = record.clone();
    named_piece.task = Some("piece".to_owned());
    let text = serde_json::to_string_pretty(&named_piece).unwrap();
    a_record_file(&root, &text[..text.rfind("\"piece\"").unwrap()]);
    assert_eq!(
        held_in_folder(&root, "alpha", "api", "chat-1"),
        Some(InFolder::Unread(ID.to_owned())),
        "{}",
        &text[..text.rfind("\"piece\"").unwrap()]
    );
    let text = serde_json::to_string_pretty(&record).unwrap();

    // Cut off before it names the repo, it cannot tell a branch folder's task from a plain
    // folder's, and holds nothing.
    a_record_file(&root, &text[..text.find("\"repo\"").unwrap()]);
    assert_eq!(held_in_folder(&root, "alpha", "api", "chat-1"), None);

    // JSON that is whole but no record was not cut off: it holds only the folder it names.
    a_record_file(
        &root,
        "{\"v\": 1, \"place\": {\"workspace\": \"alpha\", \"worktree\": {\"repo\": \"api\"}}}",
    );
    assert_eq!(held_in_folder(&root, "alpha", "api", "chat-1"), None);
    // And a torn record that names another folder holds only that one.
    a_record_file(&root, &text[..text.len() - 40]);
    assert_eq!(held_in_folder(&root, "alpha", "api", "chat-1"), None);
}

#[test]
fn the_explorer_s_merge_and_remove_read_the_store_as_the_command_does() {
    // #1534: the window's guard is the core's reading, so it fails closed on a record that does
    // not read and matches names without regard to case, as `purlis worktree remove` does.
    let (_dir, root) = project();
    let piece = "check-b5rc0def";
    a_folder(&root, piece);
    let kept = |ws: &str, repo: &str, typed: &str, merging: bool| {
        kept_from_the_explorer(
            &root,
            ws,
            repo,
            typed,
            merging,
            false,
            || true,
            crate::finished::Forge::none(),
        )
    };
    assert_eq!(
        kept("alpha", "api", piece, true),
        None,
        "no record names it"
    );
    assert_eq!(
        kept("alpha", "api", piece, false),
        None,
        "no record names it"
    );

    // A running task's: refused with where to go instead, in the window's words.
    let mut running = a_record(Some(a_tree(piece, None)), Some("alpha"));
    running.ended = None;
    stored(&root, &running);
    // A Remove says why it is not finished (ADR 0110).
    for merging in [true, false] {
        let said = kept("alpha", "api", piece, merging).expect("a running task's folder");
        if merging {
            assert_eq!(said, left_to_its_task("check the queue", piece, merging));
        } else {
            assert!(
                said.contains("not finished: its task has not ended"),
                "{said}"
            );
            assert!(said.contains("Changes tab"), "{said}");
        }
        // Typed in another case: a Merge is held wherever; a Remove where the file system
        // folds case, as macOS's does, so the folder is there to lose.
        if merging || cfg!(target_os = "macos") {
            assert!(kept("ALPHA", "Api", "Check-B5RC0DEF", merging).is_some());
        }
    }

    // An ended task's in a repo the brokered route runs no git in: the Remove Discard sends the
    // person to goes; a Merge never does.
    stored(&root, &a_record(Some(a_tree(piece, None)), Some("alpha")));
    assert_eq!(kept("alpha", "api", piece, false), None);
    assert!(
        kept_from_the_explorer(
            &root,
            "alpha",
            "api",
            piece,
            false,
            false,
            || false,
            crate::finished::Forge::none()
        )
        .is_some(),
        "where Discard works, the folder is left to it"
    );
    assert!(kept("alpha", "api", piece, true).is_some());

    // A record that does not read: held, naming the file that holds it.
    let text = serde_json::to_string_pretty(&running).unwrap();
    a_record_file(&root, &text[..text.len() - 40]);
    for (merging, done) in [(true, "merged"), (false, "removed")] {
        let said = kept("alpha", "api", piece, merging).expect("an unread record holds it");
        assert!(
            said.starts_with("'check-b5rc0def' is named by a dispatch record purlis cannot read ("),
            "{said}"
        );
        assert!(said.contains(&format!("{ID}.json")), "{said}");
        assert!(said.contains("and try again."), "{said}");
        assert!(said.ends_with(&format!("Nothing was {done}.")), "{said}");
        assert!(!said.to_lowercase().contains("worktree"), "{said}");
        assert!(!said.contains("--"), "{said}");
        if merging || cfg!(target_os = "macos") {
            assert!(kept("ALPHA", "API", "CHECK-B5RC0DEF", merging).is_some());
        }
    }

    // Its folder gone: a Remove only takes git's registration; a Merge is still the task's.
    std::fs::remove_dir_all(root.join("workspaces/alpha/.worktrees/api").join(piece)).unwrap();
    assert_eq!(kept("alpha", "api", piece, false), None);
    assert!(kept("alpha", "api", piece, true).is_some());
}

#[test]
fn a_chat_started_in_another_workspace_is_told_where_it_works_and_where_its_asker_does() {
    assert_eq!(
        told_of_its_workspace("beta", Some("alpha")),
        "you work in workspace 'beta': its folder, its todos, its memory and its session \
         records are the ones you use. The chat that asked works in workspace 'alpha', and \
         your report goes to it there"
    );
    assert_eq!(
        told_of_its_workspace("beta", None),
        "you work in workspace 'beta': its folder, its todos, its memory and its session \
         records are the ones you use. The chat that asked works in the project's root, and \
         your report goes to it there"
    );
}

#[test]
fn a_chat_nobody_is_at_crosses_into_another_workspace_only_under_a_standing_grant() {
    // D-1453-16. Not its own persona's rule, and not a grant made for one chat.
    use crate::dispatchgrant::{ChatPair, InForce, Pair};
    let pair = |asking: &str, target: &str| Pair {
        asking: asking.to_owned(),
        target: target.to_owned(),
    };
    let none = InForce::default();
    let refused = nobody_to_ask(Some("steward"), Some("steward"), &none, "beta")
        .expect("its own persona's rule does not carry it across");
    // No grant is ever kept for a persona's dispatch to itself, so the sentence names none
    // to go and make: the person starts it.
    assert_eq!(
        refused.say(),
        "this chat runs with its harness's permission prompts off, so nobody is here to \
         answer for it, and such a chat starts no chat as its own persona in another workspace \
         ('beta'): a chat's own persona needs no grant, so none can stand for it, and with \
         nobody here that rule does not carry a chat into another workspace. The person can \
         start it from this chat's menu. Leave out `--in` and the new chat works in this chat's \
         folder."
    );
    // To another persona it names the pair, and where a grant for it is made.
    assert_eq!(
        nobody_to_ask(Some("steward"), Some("devops"), &none, "beta")
            .expect("no grant stands")
            .say(),
        "this chat runs with its harness's permission prompts off, so nobody is here to \
         answer for it, and such a chat starts a chat in another workspace ('beta') only under \
         a grant that already stands: no grant that already stands lets steward chats dispatch \
         to devops. Only a person makes one, under Settings › Project › Dispatch: for \
         themselves on this machine or for this project, in that workspace or in any. Until \
         then, leave out `--in` and the new chat works in this chat's folder."
    );
    // A grant made for one chat does not count.
    let for_one_chat = InForce {
        chat: vec![ChatPair {
            asking: Some("steward".to_owned()),
            target: "devops".to_owned(),
        }],
        ..InForce::default()
    };
    assert!(nobody_to_ask(Some("steward"), Some("devops"), &for_one_chat, "beta").is_some());
    // The person's on this machine does, and so does the project's.
    for standing in [
        InForce {
            you: vec![pair("steward", "devops"), pair("steward", "steward")],
            ..InForce::default()
        },
        InForce {
            project: vec![pair("steward", "devops"), pair("steward", "steward")],
            ..InForce::default()
        },
    ] {
        assert_eq!(
            nobody_to_ask(Some("steward"), Some("devops"), &standing, "beta"),
            None
        );
        // Never its own persona, whatever a list holds: no such grant is ever kept.
        assert!(nobody_to_ask(Some("steward"), Some("steward"), &standing, "beta").is_some());
        // And only the pair it names.
        assert!(nobody_to_ask(Some("devops"), Some("steward"), &standing, "beta").is_some());
    }
    // "Any persona" does not count here (#1503): with nobody to see it, a chat crosses into
    // another workspace as another persona only under a grant that names the two.
    for any in [
        InForce {
            you_any: vec!["steward".to_owned()],
            ..InForce::default()
        },
        InForce {
            project_any: vec!["steward".to_owned()],
            ..InForce::default()
        },
    ] {
        assert!(
            nobody_to_ask(Some("steward"), Some("devops"), &any, "beta").is_some(),
            "{any:?}"
        );
        // Beside it, a grant that names the pair still carries it across.
        let named = InForce {
            you: vec![pair("steward", "devops")],
            ..any
        };
        assert_eq!(
            nobody_to_ask(Some("steward"), Some("devops"), &named, "beta"),
            None
        );
        assert!(nobody_to_ask(Some("steward"), Some("qa"), &named, "beta").is_some());
    }
    // A chat on no persona has no pair a standing grant could name.
    let said = nobody_to_ask(None, None, &none, "beta").unwrap().say();
    assert!(
        said.contains("it runs as no persona, which no standing grant covers"),
        "{said}"
    );
}

#[test]
fn what_purlis_itself_hides_in_a_folder_is_not_counted_as_the_task_s() {
    // #1453 review, M4 and fold-in 8: the merged look keeps a folder that holds an ignored
    // path of the task's own, and the Discard list names only those. purlis's own layer, which
    // it wrote and hides, is neither.
    let hidden: std::collections::BTreeSet<String> = [
        ".claude/settings.json",
        ".claude/agents/steward.md",
        "AGENTS.md",
        ".purlis-generated.*.tmp",
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    for own in [
        ".claude/settings.json",
        ".claude/agents/steward.md",
        "AGENTS.md",
        ".purlis-generated.4242.0a1b2c3d4e5f.tmp",
        ".claude/.purlis-generated.4242.0a1b2c3d4e5f.tmp",
    ] {
        assert!(crate::guest::is_purlis_own(&hidden, own), "{own}");
    }
    for the_tasks in [
        "target/",
        ".env",
        "results/out.json",
        ".claude/settings.local.json",
        "docs/AGENTS.md",
        "coverage.sqlite",
        ".purlis-generated.txt",
    ] {
        assert!(
            !crate::guest::is_purlis_own(&hidden, the_tasks),
            "{the_tasks}"
        );
    }
    // With no block of purlis's own, nothing is its.
    let nothing = std::collections::BTreeSet::new();
    assert!(!crate::guest::is_purlis_own(&nothing, "AGENTS.md"));
    assert!(!crate::guest::is_purlis_own(
        &nothing,
        ".purlis-generated.1.a.tmp"
    ));
}

#[test]
fn a_discard_the_broker_will_not_run_is_said_in_the_window_s_own_words_with_a_way_out() {
    // #1453 review, fold-in 7: the broker's sentence names a command and a path, for a chat
    // at a command line. The person at the window is told what stands in the way and their way
    // out: their own terminal, where git runs as theirs, since the explorer's Remove runs git
    // in a checked clone too and refuses such a repo (A2.4).
    let said = NotDone::Repo(
        "/Users/x/p/workspaces/alpha/api sets `filter.x.smudge` (file:.git/config), which \
         names a program git would run outside the chat's sandbox, so the app will not run \
         git there for the chat. Run the command in your own terminal, or remove the key"
            .to_owned(),
    )
    .in_window("api");
    assert_eq!(
        said,
        "purlis will not run git in api for this: the repo's own git settings name a program, \
         which git would run outside any sandbox. Remove the folder from your own terminal \
         instead, or take that setting out of the repo."
    );
    for leak in ["/Users/", "worktree", "command", "explorer"] {
        assert!(!said.contains(leak), "{leak}: {said}");
    }
    assert_eq!(
        NotDone::Git("git said no.".to_owned()).in_window("api"),
        "git said no."
    );
}

#[test]
fn a_running_dispatch_s_worktree_is_never_looked_at() {
    let (_dir, root) = project();
    let mut running = a_record(Some(a_tree("check-b5rc0def", None)), Some("alpha"));
    running.ended = None;
    std::fs::create_dir_all(root.join("workspaces/alpha/.worktrees/api/check-b5rc0def")).unwrap();

    assert_eq!(
        tidy_recorded(
            &root,
            &running,
            &OpenChats::nobody(),
            &git::Isolated::default(),
            crate::finished::Forges::none()
        ),
        Tidied::Kept
    );
    assert!(
        root.join("workspaces/alpha/.worktrees/api/check-b5rc0def")
            .is_dir()
    );
}

// ----- the person's merge (#1511) ---------------------------------------------------------

#[test]
fn a_merge_that_is_refused_says_why_and_that_nothing_was_merged() {
    let branch = "check-the-queue-b5rc0def";
    for (refused, said) in [
        (
            NotMerged::Gone,
            "The folder of 'check-the-queue-b5rc0def' is gone, so purlis has nothing to merge \
             from. Nothing was merged.",
        ),
        (
            NotMerged::OffItsBranch {
                on: Some("main-copy".to_owned()),
            },
            "That folder is on 'main-copy' now, not on 'check-the-queue-b5rc0def', the branch \
             purlis cut for the task. purlis merges only the branch it cut. Nothing was merged.",
        ),
        (
            NotMerged::OffItsBranch { on: None },
            "That folder is on no branch now, not on 'check-the-queue-b5rc0def', the branch \
             purlis cut for the task. purlis merges only the branch it cut. Nothing was merged.",
        ),
        (
            NotMerged::Moved,
            "'check-the-queue-b5rc0def' has a commit you were not shown, so nothing was \
             merged. Press Merge again to see what would land now.",
        ),
        (
            NotMerged::Unread,
            "purlis could not read what the folder of 'check-the-queue-b5rc0def' holds, so it \
             will not merge it. Nothing was merged.",
        ),
        // git's own refusal is the merge's sentence, as it is.
        (
            NotMerged::Refused("'x' does not fast-forward. Nothing was merged.".to_owned()),
            "'x' does not fast-forward. Nothing was merged.",
        ),
    ] {
        assert_eq!(refused.in_window("api", branch), said);
    }
    // The repo's own settings stand in the way: the broker's refusal, in the window's words.
    let route = NotMerged::Route(NotDone::Repo("sets `filter.x.clean`".to_owned()));
    assert_eq!(
        route.in_window("api", branch),
        "purlis will not run git in api for a merge: the repo's own git settings name a program, \
         which git would run outside any sandbox. Merge it in your own terminal, or take that \
         setting out of the repo. Nothing was merged."
    );
    // A folder that git cannot read is the route's sentence, as a discard says it.
    let unread = NotMerged::Route(NotDone::Git(
        "the folder is not the one purlis cut".to_owned(),
    ));
    assert_eq!(
        unread.in_window("api", branch),
        "the folder is not the one purlis cut"
    );
}

#[test]
fn a_branch_git_will_not_delete_is_said_in_the_window_s_own_words() {
    // #1102: git's first line can name a path or carry its own `-D` advice. The window has a
    // sentence of its own; git's words stay in the log.
    let git = NotDeleted::Git(
        "the branch 'x' is not fully merged.\nIf you are sure you want to delete it, run \
         'git branch -D x'"
            .to_owned(),
    );
    let said = git.in_window("api", "check-b5rc0def");
    assert_eq!(
        said,
        "git would not delete 'check-b5rc0def' in api, so nothing was deleted. Delete it in \
         your own terminal to see git's reason."
    );
    for leak in ["-D", "fully merged", "run"] {
        assert!(!said.contains(leak), "{leak}: {said}");
    }
    // Tidying the folder's record first is refused in words already the window's, and the
    // refusal is purlis's own step, never git's (#1720).
    let tidy = NotDeleted::Tidy("its record could not be read".to_owned()).in_window("api", "b");
    assert_eq!(
        tidy,
        "purlis did not delete 'b', because tidying away its folder's record first was \
         refused: its record could not be read. Nothing was deleted."
    );
    assert!(!tidy.contains("git"), "{tidy}");
}

#[test]
fn a_task_with_no_folder_has_nothing_to_merge_and_git_is_never_asked() {
    let (_dir, root) = project();
    let tree = Tree {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "check-the-queue-b5rc0def".to_owned(),
        branch: Some("check-the-queue-b5rc0def".to_owned()),
        there_before: false,
    };
    let isolation = git::Isolated::default();

    assert_eq!(merge_asked(&root, &tree, &isolation), Err(NotMerged::Gone));
    assert_eq!(
        merge(&root, &tree, "the commit shown", &isolation).err(),
        Some(NotMerged::Gone)
    );
}

// ----- what a discard compares (#1472) ------------------------------------------------------

/// A folder holding a tracked-looking file, a `.git` pointer and a build folder.
fn a_task_folder() -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let folder = std::fs::canonicalize(dir.path()).unwrap();
    std::fs::write(folder.join(".git"), "gitdir: /somewhere\n").unwrap();
    std::fs::write(folder.join("notes.txt"), "first\n").unwrap();
    std::fs::create_dir_all(folder.join("target/debug")).unwrap();
    std::fs::write(folder.join("target/debug/out"), "built\n").unwrap();
    (dir, folder)
}

/// [`sealed`] of a folder git lists nothing in, or `None`.
fn seal(folder: &Path) -> Option<String> {
    sealed(folder, &[]).ok()
}

/// Sets the time `path` was last written to `secs` after the epoch.
fn written_at(path: &Path, secs: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    file.set_modified(std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs))
        .unwrap();
}

#[test]
fn a_folder_reads_the_same_until_something_in_it_is_written_added_or_removed() {
    let (_dir, folder) = a_task_folder();
    let first = seal(&folder).expect("a readable folder");
    assert_eq!(seal(&folder).as_deref(), Some(first.as_str()));

    // A listed file written again: the same path, so the list alone would pass it.
    std::fs::write(folder.join("notes.txt"), "second, and longer\n").unwrap();
    let written = seal(&folder).unwrap();
    assert_ne!(written, first);

    // Written again to the same size: its time tells it.
    written_at(&folder.join("notes.txt"), 1_000);
    let before = seal(&folder).unwrap();
    std::fs::write(folder.join("notes.txt"), "second, and LONGER\n").unwrap();
    written_at(&folder.join("notes.txt"), 2_000);
    assert_ne!(seal(&folder).unwrap(), before);

    // Written again to the same size, and its written time put back as `touch -r` or `cp -p`
    // puts it: the kernel's change time tells it.
    let before = seal(&folder).unwrap();
    std::thread::sleep(std::time::Duration::from_millis(20));
    std::fs::write(folder.join("notes.txt"), "second, and l0NGER\n").unwrap();
    written_at(&folder.join("notes.txt"), 2_000);
    assert_ne!(seal(&folder).unwrap(), before);

    // A file added inside a folder git ignores whole, which git lists as `target/` either way.
    let before = seal(&folder).unwrap();
    std::fs::write(folder.join("target/debug/new"), "x").unwrap();
    assert_ne!(seal(&folder).unwrap(), before);

    // Removed again.
    let before = seal(&folder).unwrap();
    std::fs::remove_file(folder.join("target/debug/new")).unwrap();
    assert_ne!(seal(&folder).unwrap(), before);
}

#[test]
fn a_nested_repository_s_history_is_read_with_the_rest_of_the_folder() {
    let (_dir, folder) = a_task_folder();
    std::fs::create_dir_all(folder.join("vendor/lib/.git/objects")).unwrap();
    std::fs::write(
        folder.join("vendor/lib/.git/HEAD"),
        "ref: refs/heads/main\n",
    )
    .unwrap();
    let before = seal(&folder).unwrap();
    // A commit made in it writes only inside its own `.git`.
    std::fs::write(folder.join("vendor/lib/.git/objects/ab"), "a commit").unwrap();
    assert_ne!(seal(&folder).unwrap(), before);
}

#[test]
fn the_folder_s_own_git_pointer_is_not_read_and_a_link_is_read_as_what_it_points_at() {
    let (_dir, folder) = a_task_folder();
    let before = seal(&folder).unwrap();
    std::fs::write(folder.join(".git"), "gitdir: /somewhere/else\n").unwrap();
    assert_eq!(seal(&folder).unwrap(), before);

    #[cfg(unix)]
    {
        std::os::unix::fs::symlink("/etc", folder.join("link")).unwrap();
        let linked = seal(&folder).unwrap();
        std::fs::remove_file(folder.join("link")).unwrap();
        std::os::unix::fs::symlink("/tmp", folder.join("link")).unwrap();
        assert_ne!(seal(&folder).unwrap(), linked);
    }
}

#[test]
fn a_folder_that_is_not_there_or_is_a_file_has_no_fingerprint() {
    let (_dir, folder) = a_task_folder();
    assert_eq!(seal(&folder.join("missing")), None);
    assert_eq!(seal(&folder.join("notes.txt")), None);
}

#[test]
fn a_new_folder_git_lists_as_one_line_is_a_repository_of_its_own() {
    let changes: Vec<String> = [
        " M src/a.rs",
        "?? notes.txt",
        "?? vendor/lib/",
        "?? \"with space/\"",
        "A  added/",
    ]
    .iter()
    .map(|line| (*line).to_owned())
    .collect();
    assert_eq!(
        nested_repositories(&changes),
        vec!["vendor/lib/".to_owned(), "with space/".to_owned()]
    );
    // As the folder is called, git's quoting taken off.
    assert_eq!(unquoted("\"caf\\303\\251 \\\"x\\\"/\""), "café \"x\"/");
    assert_eq!(
        porcelain_paths("R  old.rs -> new.rs"),
        vec!["old.rs".to_owned(), "new.rs".to_owned()]
    );
    assert_eq!(
        porcelain_paths("R  \"a b\" -> \"c d\""),
        vec!["a b".to_owned(), "c d".to_owned()]
    );
}

#[test]
fn a_folder_too_big_to_walk_whole_has_no_fingerprint_and_a_big_ignored_folder_is_walked_first() {
    // #1472 review, M1: the walk goes by name, so `node_modules/` is reached before `src/`. A
    // fingerprint of part of the folder would let a later write in `src/` through: past the
    // cap there is none at all, and Discard refuses.
    let (_dir, folder) = a_task_folder();
    std::fs::create_dir_all(folder.join("node_modules/dep")).unwrap();
    for n in 0..40 {
        std::fs::write(folder.join(format!("node_modules/dep/f{n}.js")), "x").unwrap();
    }
    std::fs::create_dir_all(folder.join("src")).unwrap();
    std::fs::write(folder.join("src/app.ts"), "mine\n").unwrap();
    let listed = vec![" M src/app.ts".to_owned(), "!! node_modules/".to_owned()];

    assert_eq!(
        sealed_at_most(&folder, &listed, 20),
        Err(NotSealed::TooMany)
    );
    // Under the cap, the listed file written again reads as a change.
    let before = sealed_at_most(&folder, &listed, 1_000).unwrap();
    std::fs::write(folder.join("src/app.ts"), "theirs\n").unwrap();
    assert_ne!(sealed_at_most(&folder, &listed, 1_000).unwrap(), before);
}

#[test]
fn what_git_lists_is_read_first_a_deleted_one_as_absent_and_none_climbs_out() {
    let (_dir, folder) = a_task_folder();
    // A file git lists as deleted is not there, and that is what it holds.
    let deleted = vec![" D gone.rs".to_owned()];
    assert!(sealed(&folder, &deleted).is_ok());
    assert_ne!(sealed(&folder, &deleted).ok(), seal(&folder));
    // A path that climbs out of the folder is no path git printed for it.
    assert_eq!(
        sealed(&folder, &["?? ../outside".to_owned()]),
        Err(NotSealed::Unread)
    );
    // A nested repository is read whole, its history too.
    std::fs::create_dir_all(folder.join("vendor/lib/.git")).unwrap();
    let nested = vec!["?? vendor/lib/".to_owned()];
    let before = sealed(&folder, &nested).unwrap();
    std::fs::write(folder.join("vendor/lib/.git/HEAD"), "x").unwrap();
    assert_ne!(sealed(&folder, &nested).unwrap(), before);
}

// ----- a branch whose folder is gone (#1472) ------------------------------------------------

#[test]
fn a_branch_whose_folder_is_there_is_discarded_never_deleted_and_git_is_never_asked() {
    let (_dir, root) = project();
    let tree = Tree {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "check-the-queue-b5rc0def".to_owned(),
        branch: Some("check-the-queue-b5rc0def".to_owned()),
        there_before: false,
    };
    std::fs::create_dir_all(tree.folder(&root).unwrap()).unwrap();
    let isolation = git::Isolated::default();

    assert_eq!(branch_left(&root, &tree, &isolation), Ok(None));
    assert_eq!(
        delete_left_branch(&root, &tree, "the commit shown", &isolation),
        Err(NotDeleted::FolderThere)
    );
    // A record that names no branch has none to delete.
    let unnamed = Tree {
        branch: None,
        ..tree.clone()
    };
    assert_eq!(branch_left(&root, &unnamed, &isolation), Ok(None));
    assert_eq!(
        delete_left_branch(&root, &unnamed, "the commit shown", &isolation),
        Err(NotDeleted::Gone)
    );
    // Each refusal says nothing was deleted, and never names a branch purlis did not cut.
    for refused in [
        NotDeleted::FolderThere,
        NotDeleted::Moved,
        NotDeleted::NotMerged,
    ] {
        assert!(
            refused
                .in_window("api", &tree.piece)
                .ends_with("Nothing was deleted."),
            "{refused:?}"
        );
    }
}

#[test]
fn an_entry_that_vanishes_while_it_is_read_is_told_from_one_that_cannot_be_read() {
    // #1472: an orphaned watcher or build deleting as purlis walks makes an entry vanish
    // between the listing and its read. That is something still writing in the folder, which
    // the window says as such, not a folder purlis cannot read.
    let (_dir, folder) = a_task_folder();
    let mut digest = sha2::Sha256::default();
    assert_eq!(
        stamp(&mut digest, &folder, Path::new("gone.txt"), false),
        Err(NotSealed::Vanished)
    );
    assert_eq!(
        walk(&mut digest, &folder, Path::new("gone-dir"), None),
        Err(NotSealed::Vanished)
    );
    // A listed path git says is deleted is absent, as before; the folder itself gone is
    // still one that cannot be read.
    assert_eq!(
        stamp(&mut digest, &folder, Path::new("gone.txt"), true),
        Ok(false)
    );
    assert_eq!(
        sealed(&folder.join("not-there"), &[]),
        Err(NotSealed::Unread)
    );
}

#[test]
fn a_clone_whose_config_git_cannot_read_is_not_read_as_one_with_no_remote() {
    // #7870: "no remote" cuts the task from the clone's HEAD, so a git error must never read
    // as it.
    let dir = tempfile::tempdir().unwrap();
    let clone = dir.path();
    let init = crate::forklock::status(
        std::process::Command::new("git")
            .args(["init", "-q"])
            .arg(clone)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_SYSTEM", "/dev/null"),
    )
    .unwrap();
    assert!(init.success());
    assert_eq!(
        has_origin(clone),
        Ok(false),
        "a clone with no remote has none"
    );

    let config = clone.join(".git/config");
    let mut text = std::fs::read_to_string(&config).unwrap();
    text.push_str("\n[remote \"origin\"]\n\turl = /somewhere\n");
    std::fs::write(&config, &text).unwrap();
    assert_eq!(has_origin(clone), Ok(true));

    text.push_str("[broken\n");
    std::fs::write(&config, text).unwrap();
    let why = has_origin(clone).expect_err("an unreadable config is no answer");
    assert!(why.starts_with("git could not read its config: "), "{why}");
}

/// The explorer's run of `api · done`, which failed at `step` saying `said`.
fn failed_at(
    step: crate::sweep::StepKind,
    said: &str,
) -> (worktree::Located, crate::sweep::Swept, Vec<String>) {
    let at = worktree::Located {
        workspace: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "done".to_owned(),
    };
    let folder = crate::sweep::Folder {
        ws: "alpha".to_owned(),
        repo: "api".to_owned(),
        piece: "done".to_owned(),
    };
    let swept = crate::sweep::Swept {
        failed: vec![(
            folder,
            crate::sweep::Failure {
                step,
                why: crate::sweep::FailWhy::Git(said.to_owned()),
                tip: String::new(),
            },
        )],
        ..crate::sweep::Swept::default()
    };
    (at, swept, vec![format!("api · done: {said}")])
}

#[test]
fn the_explorer_says_a_folder_that_went_before_its_record_was_finished_was_removed() {
    // Steps 12 to 15 failed: the folder is gone, so it was not kept.
    for step in [
        crate::sweep::StepKind::Branch,
        crate::sweep::StepKind::Removed,
    ] {
        let (at, swept, failed) = failed_at(step, "the record could not be written");
        let said = the_window_says(&at, &swept, &failed, false, |_| Some(false)).unwrap_err();
        assert!(!said.contains("was kept"), "{step:?}: {said}");
        assert!(said.contains("was removed"), "{step:?}: {said}");
        assert!(
            said.contains("the record could not be written"),
            "{step:?}: {said}"
        );
    }
}

#[test]
fn the_explorer_says_it_cannot_tell_where_git_may_have_removed_the_folder() {
    let (at, swept, failed) = failed_at(crate::sweep::StepKind::GitRemoving, "git stopped");
    let said = the_window_says(&at, &swept, &failed, false, |_| None).unwrap_err();
    assert!(!said.contains("was kept"), "{said}");
    assert!(said.contains("cannot tell"), "{said}");
    assert!(said.contains("git stopped"), "{said}");
}

#[test]
fn the_explorer_says_a_folder_git_did_not_remove_was_kept() {
    let (at, swept, failed) = failed_at(crate::sweep::StepKind::GitRemoving, "git stopped");
    let said = the_window_says(&at, &swept, &failed, false, |_| Some(true)).unwrap_err();
    assert!(said.contains("'done' was kept: git stopped"), "{said}");
    assert!(said.contains("Nothing was removed"), "{said}");
}

#[test]
fn the_explorer_judges_a_removal_that_stopped_short_of_the_branch_line_by_whether_its_folder_stands()
 {
    // A2.4, delta review: only a failure at the branch or removed line, past git, says the
    // folder went. At any other step, the mark's included and a step the window does not know,
    // the folder is judged where it stands, so a step not known fails closed.
    let mut wrong = Vec::new();
    for step in [
        crate::sweep::StepKind::Marked,
        crate::sweep::StepKind::Moved,
        crate::sweep::StepKind::Deleting,
    ] {
        let (at, swept, failed) = failed_at(step, "it stopped");
        let kept = "'done' was kept: it stopped";
        for (stands, says) in [
            (Some(true), kept),
            (None, "cannot tell"),
            (Some(false), "'done' was removed"),
        ] {
            let said = the_window_says(&at, &swept, &failed, false, |_| stands).unwrap_err();
            if !said.contains(says) || !said.contains("it stopped") {
                wrong.push(format!("{step:?}, {stands:?}: {said}"));
            }
        }
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
fn the_explorer_says_why_a_step_10_through_the_trash_could_not_remove_it() {
    // A3b.2, J-2: only through the trash does a failure at `Moved` mean step 10 refused, the
    // folder at its place; production's own failures there keep their sentence.
    let (at, swept, failed) = failed_at(crate::sweep::StepKind::Moved, "it stopped");
    let said = the_window_says(&at, &swept, &failed, true, |_| Some(true)).unwrap_err();
    assert_eq!(said, "purlis could not remove it: git refused: it stopped.");
    let said = the_window_says(&at, &swept, &failed, false, |_| Some(true)).unwrap_err();
    assert!(said.starts_with("'done' was kept: it stopped"), "{said}");
    // Through the trash, a folder not at its place is said as before.
    let said = the_window_says(&at, &swept, &failed, true, |_| None).unwrap_err();
    assert!(said.contains("cannot tell"), "{said}");
}

// ----- a branch of its own in another workspace, and a handoff's (#1472) ----------------

#[test]
fn a_dispatch_names_a_workspace_and_a_branch_of_its_own_there_in_one_word() {
    let there = |repo: Option<&str>| {
        Ok(Some(Where::WorktreeThere {
            workspace: "beta".to_owned(),
            repo: repo.map(str::to_owned),
        }))
    };
    assert_eq!(asked(Some("workspace:beta:worktree")), there(None));
    assert_eq!(
        asked(Some("workspace:beta:worktree:api")),
        there(Some("api"))
    );
    assert_eq!(
        asked(Some("workspace:beta:worktree:../api")),
        Err(Refused::RepoName("../api".to_owned()))
    );
    assert_eq!(
        asked(Some("workspace:../x:worktree")),
        Err(Refused::WorkspaceName("../x".to_owned()))
    );
    // Any other `:` stays in the name, which no workspace's holds.
    assert_eq!(
        asked(Some("workspace:beta:branch")),
        Err(Refused::WorkspaceName("beta:branch".to_owned()))
    );
}

#[test]
fn a_branch_asked_for_in_another_workspace_is_cut_from_that_workspace_s_clone() {
    let (_dir, root) = project();
    let api = clone_in(&root, "alpha", "api");
    let there = || Where::WorktreeThere {
        workspace: "beta".to_owned(),
        repo: None,
    };
    let refused = |repos: &[&str]| {
        Err(Refused::NoRepoThere {
            workspace: "beta".to_owned(),
            named: None,
            repos: repos.iter().map(|repo| (*repo).to_owned()).collect(),
        })
    };

    assert_eq!(ground(&root, Some(there()), None, Some(&api)), refused(&[]));
    clone_in(&root, "beta", "web");
    assert_eq!(
        ground(&root, Some(there()), None, Some(&api)),
        Ok(by_default("beta", "web"))
    );
    clone_in(&root, "beta", "db");
    assert_eq!(
        ground(&root, Some(there()), None, Some(&api)),
        refused(&["db", "web"])
    );
    assert_eq!(
        refused(&["db", "web"]).unwrap_err().say(),
        "workspace 'beta' holds more than one repo's clone ('db' and 'web'), so `:worktree` \
         does not say which one to cut a branch from. Name one: `--in \
         workspace:beta:worktree:<repo>`."
    );
}

/// #9770: the window says which of the two happened, never both.
#[test]
fn the_window_says_whether_a_workspace_holds_several_repos_or_none_by_that_name() {
    let refused = |named: Option<&str>, repos: &[&str]| {
        Refused::NoRepoThere {
            workspace: "beta".to_owned(),
            named: named.map(str::to_owned),
            repos: repos.iter().map(|repo| (*repo).to_owned()).collect(),
        }
        .in_window()
    };

    assert_eq!(
        refused(None, &["db", "web"]),
        "Workspace 'beta' holds more than one repo ('db' and 'web'), so no branch was cut there. \
         Choose which repo to cut it from."
    );
    assert_eq!(
        refused(Some("api"), &["web"]),
        "Workspace 'beta' holds no repo called 'api', only 'web', so no branch was cut there."
    );
    assert_eq!(
        refused(Some("api"), &[]),
        "Workspace 'beta' holds no repo, so no branch can be cut there."
    );
}

#[test]
fn what_a_branch_could_be_cut_from_in_another_workspace_is_said_before_one_is_asked_for() {
    // #9727: what the window draws its tick and its repo select from.
    let (_dir, root) = project();
    let api = clone_in(&root, "alpha", "api");
    let of = || branch_there(&root, "beta", Some(&api));

    assert_eq!(
        of(),
        BranchThere {
            refused: Some(Refused::NoRepoThere {
                workspace: "beta".to_owned(),
                named: None,
                repos: Vec::new(),
            }),
            ..BranchThere::default()
        }
    );
    clone_in(&root, "beta", "site");
    assert_eq!(
        of(),
        BranchThere {
            repos: vec!["site".to_owned()],
            ..BranchThere::default()
        }
    );
    // Several clones are a choice, never a refusal.
    clone_in(&root, "beta", "db");
    assert_eq!(
        of(),
        BranchThere {
            repos: vec!["db".to_owned(), "site".to_owned()],
            ..BranchThere::default()
        }
    );
}

#[test]
fn a_handoff_reads_its_persona_s_isolation_in_the_workspace_it_moves_into() {
    let (_dir, root) = project();
    let api = clone_in(&root, "alpha", "api");
    for (name, front) in [("web", "dispatch-isolation: worktree\n"), ("ops", "")] {
        std::fs::create_dir_all(root.join("personas").join(name)).unwrap();
        std::fs::write(
            root.join("personas").join(name).join("persona.md"),
            format!("---\nname: {name}\ndescription: d\n{front}---\n# {name}\n"),
        )
        .unwrap();
    }
    let gave_way = Ground::Asker {
        gave_way: Some(GaveWay::NoRepo),
    };
    let as_asked = Ground::Asker { gave_way: None };
    let of = |ws: &str, persona| ground_of_a_handoff(&root, ws, persona, Some(&api));

    // No clone there, or no workspace yet: the default gives way.
    assert_eq!(of("beta", Some("web")), gave_way);
    assert_eq!(of("gamma", Some("web")), gave_way);
    clone_in(&root, "beta", "site");
    assert_eq!(of("beta", Some("web")), by_default("beta", "site"));
    assert_eq!(of("beta", Some("ops")), as_asked);
    assert_eq!(of("beta", None), as_asked);
    // Several clones there are the reason, and not that there is none (#9734).
    clone_in(&root, "delta", "db");
    clone_in(&root, "delta", "site");
    assert_eq!(
        of("delta", Some("web")),
        Ground::Asker {
            gave_way: Some(GaveWay::SeveralRepos(vec![
                "db".to_owned(),
                "site".to_owned()
            ])),
        }
    );
    // Into the asking chat's own workspace: cut from where that chat stands.
    assert_eq!(
        of("alpha", Some("web")),
        Ground::Worktree(Repo {
            workspace: "alpha".to_owned(),
            repo: "api".to_owned(),
            piece: None,
            from_default: false,
            on: None,
            branch: None,
        })
    );
}

#[test]
fn a_line_under_the_stamp_is_whole_and_ends_above_the_brief() {
    let long = "x".repeat(400);
    assert_eq!(
        under_the_stamp("stamp\nnote\n\nbrief\n\nmore", &long),
        format!("stamp\nnote\n⟨{long}⟩\n\nbrief\n\nmore")
    );
}

// ----- a branch that is there already (#10313) --------------------------------------------

#[test]
fn a_worktrees_word_takes_a_branch_after_an_at_and_no_other_word_does() {
    let on = |workspace: Option<&str>, repo: Option<&str>, branch: &str| {
        Ok(Some(Where::WorktreeOn {
            workspace: workspace.map(str::to_owned),
            repo: repo.map(str::to_owned),
            branch: branch.to_owned(),
        }))
    };
    assert_eq!(
        asked(Some("worktree@fix/login")),
        on(None, None, "fix/login")
    );
    assert_eq!(
        asked(Some("worktree:api@v1@2")),
        on(None, Some("api"), "v1@2")
    );
    assert_eq!(
        asked(Some("workspace:beta:worktree@fix")),
        on(Some("beta"), None, "fix")
    );
    assert_eq!(
        asked(Some("workspace:beta:worktree:api@fix")),
        on(Some("beta"), Some("api"), "fix")
    );
    for word in ["here@fix", "beta@fix"] {
        assert_eq!(asked(Some(word)), Err(Refused::Word(word.to_owned())));
    }
    assert_eq!(
        asked(Some("workspace:beta@fix")),
        Err(Refused::WorkspaceName("beta@fix".to_owned()))
    );
}

#[test]
fn what_git_would_not_take_as_a_branch_is_refused_before_anything_is_looked_up() {
    for branch in ["", "-f", "@{-1}", "a..b", "a b", "a:b", "main~1", "x.lock"] {
        assert_eq!(
            asked(Some(&format!("worktree@{branch}"))),
            Err(Refused::BranchName(branch.to_owned())),
            "{branch}"
        );
    }
}

#[test]
fn a_named_branch_is_looked_for_in_the_clone_a_new_one_would_be_cut_from() {
    let (_dir, root) = project();
    let api = clone_in(&root, "alpha", "api");
    clone_in(&root, "beta", "web");
    let on = |workspace: Option<&str>| Where::WorktreeOn {
        workspace: workspace.map(str::to_owned),
        repo: None,
        branch: "fix".to_owned(),
    };

    let Ok(Ground::Worktree(here)) = ground(&root, Some(on(None)), None, Some(&api)) else {
        panic!("a worktree of this chat's repo");
    };
    assert_eq!(
        (here.repo.as_str(), here.on.as_deref()),
        ("api", Some("fix"))
    );
    let Ok(Ground::Worktree(there)) = ground(&root, Some(on(Some("beta"))), None, Some(&api))
    else {
        panic!("a worktree of that workspace's repo");
    };
    assert_eq!(
        (
            there.workspace.as_str(),
            there.repo.as_str(),
            there.on.as_deref()
        ),
        ("beta", "web", Some("fix"))
    );
}

/// #10618: a chat the project's home started stands in its folder as the window opens the project,
/// and no reopen record says so.
#[test]
fn a_chat_of_the_projects_home_holds_the_folder_it_stands_in_as_the_project_opens() {
    let dir = tempfile::tempdir().unwrap();
    let root = std::fs::canonicalize(dir.path()).unwrap();
    let file = crate::homechats::path(&root);
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    let id = "01K6W0RKER000000000000000A";
    let kept = format!(r#"{{"v":1,"chats":[{{"id":"{id}","number":3,"cwd":"/work/tree"}}]}}"#);
    std::fs::write(&file, kept).unwrap();

    let found = at_open(&root).unwrap();

    assert_eq!(found.stand_at, [PathBuf::from("/work/tree")]);
    let live = &found.live[0];
    assert_eq!((live.id.as_deref(), live.number), (Some(id), Some(3)));

    std::fs::write(&file, "not json").unwrap();
    assert_eq!(at_open(&root), None, "nothing says which are gone");
}
