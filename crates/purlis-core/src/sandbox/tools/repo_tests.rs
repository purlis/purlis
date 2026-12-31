// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A declared tool's run reads only repository configuration the person controls (#3868).

use std::fs;
use std::path::{Path, PathBuf};

use super::TEMPS_HERE;
use super::repo::{held, refused_git};

/// A project at `<tmp>/project`, which a chat writes but for what class 5 holds, and a scratch
/// folder at `<tmp>/scratch` a chat writes whole; the machine's temporary folders are none here.
struct Place {
    _dir: tempfile::TempDir,
    root: PathBuf,
    scratch: PathBuf,
    outside: PathBuf,
}

impl Place {
    fn new() -> Self {
        TEMPS_HERE.with(|temps| *temps.borrow_mut() = Some(Vec::new()));
        let dir = tempfile::tempdir().expect("tempdir");
        let base = dir.path().canonicalize().expect("real");
        let (root, scratch, outside) = (
            base.join("project"),
            base.join("scratch"),
            base.join("outside"),
        );
        for one in [&root, &scratch, &outside] {
            fs::create_dir_all(one).expect("mkdir");
        }
        Self {
            _dir: dir,
            root,
            scratch,
            outside,
        }
    }

    fn judged(&self, folder: &Path, glab: bool) -> Result<(), String> {
        held(
            folder,
            &self.root,
            std::slice::from_ref(&self.scratch),
            glab,
        )
        .map(|_| ())
    }

    fn pinned(&self, folder: &Path, clones: bool) -> Vec<(String, String)> {
        held(
            folder,
            &self.root,
            std::slice::from_ref(&self.scratch),
            false,
        )
        .expect("held")
        .env(clones)
    }
}

fn write(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("parent")).expect("mkdir");
    fs::write(path, text).expect("write");
}

/// A repository's git folder at `git`, with `config`.
fn git_folder(git: &Path, config: &str) {
    write(&git.join("HEAD"), "ref: refs/heads/main\n");
    fs::create_dir_all(git.join("objects")).expect("objects");
    fs::create_dir_all(git.join("refs")).expect("refs");
    write(&git.join("config"), config);
}

#[test]
fn a_folder_in_no_repository_runs() {
    let place = Place::new();
    let folder = place.scratch.join("work");
    fs::create_dir_all(&folder).expect("mkdir");
    assert_eq!(place.judged(&folder, false), Ok(()));
}

#[test]
fn the_project_s_own_clone_and_its_branch_folders_run() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    git_folder(&clone.join(".git"), "[core]\n\tbare = false\n");
    fs::create_dir_all(clone.join("src")).expect("mkdir");
    assert_eq!(place.judged(&clone.join("src"), false), Ok(()));
    // A branch folder: its `.git` file names the clone's `.git/worktrees/<name>`.
    let wt = clone.join(".git/worktrees/piece");
    write(&wt.join("HEAD"), "ref: refs/heads/piece\n");
    write(&wt.join("commondir"), "../..\n");
    let piece = place.root.join("ws/.worktrees/repo/piece");
    write(&piece.join(".git"), &format!("gitdir: {}\n", wt.display()));
    assert_eq!(place.judged(&piece, false), Ok(()));
}

#[test]
fn a_repository_in_a_folder_a_chat_writes_whole_never_runs() {
    let place = Place::new();
    let repo = place.scratch.join("made");
    git_folder(&repo.join(".git"), "[core]\n\tfsmonitor = ./x\n");
    let why = place.judged(&repo, false).expect_err("refused");
    assert!(why.contains("own terminal"), "{why}");
}

#[test]
fn a_git_file_pointing_at_a_folder_a_chat_writes_never_runs() {
    let place = Place::new();
    git_folder(&place.scratch.join("gd"), "[core]\n\thooksPath = /x\n");
    let folder = place.root.join("ws/here");
    write(
        &folder.join(".git"),
        &format!("gitdir: {}\n", place.scratch.join("gd").display()),
    );
    assert!(place.judged(&folder, false).is_err());
    // Relative, as git reads it from the folder that holds the `.git` file.
    write(&folder.join(".git"), "gitdir: ../../../scratch/gd\n");
    assert!(place.judged(&folder, false).is_err());
}

#[test]
fn a_bare_repository_or_a_git_folder_itself_is_judged_as_a_repository() {
    let place = Place::new();
    let bare = place.root.join("ws/bare");
    git_folder(&bare, "[core]\n\tbare = true\n");
    assert!(place.judged(&bare.join("refs"), false).is_err());
    let clone = place.root.join("ws/repo");
    git_folder(&clone.join(".git"), "");
    assert_eq!(place.judged(&clone.join(".git/refs"), false), Ok(()));
}

#[test]
fn an_included_config_or_a_hooks_folder_a_chat_writes_never_runs() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    for config in [
        "[include]\n\tpath = ../shared.gitconfig\n",
        "[includeIf \"gitdir:**\"]\n\tpath = ../../shared.gitconfig\n",
        "[core]\n\tHooksPath = \"tools/hooks\"\n",
        "[include] path = ../shared.gitconfig\n",
        &format!("[core]\n\thookspath = {}\n", place.scratch.display()),
    ] {
        git_folder(&clone.join(".git"), config);
        assert!(place.judged(&clone, false).is_err(), "{config}");
    }
    write(
        &place.outside.join("shared.gitconfig"),
        "[user]\n\tname = x\n",
    );
    for config in [
        format!(
            "[include]\n\tpath = {}\n",
            place.outside.join("shared.gitconfig").display()
        ),
        format!("[core]\n\thooksPath = {}\n", place.outside.display()),
        "[core]\n\thooksPath = .git/hooks\n".to_owned(),
        // Class 5 holds these too.
        "[core]\n\thooksPath = .husky/_\n".to_owned(),
        "[core]\n\thooksPath = .githooks\n".to_owned(),
    ] {
        git_folder(&clone.join(".git"), &config);
        assert_eq!(place.judged(&clone, false), Ok(()), "{config}");
    }
}

/// #10344: on Linux a chat writes, in a `node_modules`, the names a package ships, so a repository
/// whose hooks or settings come from a package is not read by a run that holds a secret. What is
/// below a held folder is held, a `node_modules` in it too. Elsewhere every such name is held.
#[test]
fn a_hooks_folder_or_config_a_package_ships_never_runs_where_a_chat_writes_it() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    for config in [
        "[core]\n\thooksPath = node_modules/@org/x/.githooks\n",
        "[core]\n\thooksPath = node_modules/x/.husky/_\n",
        "[include]\n\tpath = ../node_modules/@org/x/.gitconfig\n",
        "[core]\n\thooksPath = node_modules/x/node_modules/y/.githooks\n",
        // Filled in the outer one under another name, then renamed.
        "[core]\n\thooksPath = node_modules/x/.husky/node_modules/y\n",
    ] {
        git_folder(&clone.join(".git"), config);
        let judged = place.judged(&clone, false);
        assert_eq!(judged.is_err(), cfg!(target_os = "linux"), "{config}");
    }
    git_folder(
        &clone.join(".git"),
        "[core]\n\thooksPath = .husky/node_modules/x\n",
    );
    assert_eq!(place.judged(&clone, false), Ok(()));
}

/// #10344: a held name that is a link is judged by what it leads to as well, since git reads that.
/// One that leads to another held name still runs.
#[cfg(unix)]
#[test]
fn a_held_name_that_links_to_what_a_chat_writes_never_runs() {
    use std::os::unix::fs::symlink;
    let linux = cfg!(target_os = "linux");
    let husky = "[core]\n\thooksPath = .husky\n";
    let githooks = "[core]\n\thooksPath = .githooks\n";
    let include = "[include]\n\tpath = ../.gitconfig\n";
    for (link, target, config, refused) in [
        (".husky", "node_modules/@org/x/.husky", husky, linux),
        (".githooks", "tools/hooks", githooks, true),
        (".git/hooks", "../node_modules/x/.githooks", "", linux),
        (".gitconfig", "node_modules/x/.gitconfig", include, linux),
        (".git/hooks/pre-commit", "../../tools/run", "", true),
        (".husky", ".githooks", husky, false),
        (
            ".git/hooks/pre-commit",
            "../../.husky/pre-commit",
            "",
            false,
        ),
    ] {
        let place = Place::new();
        let clone = place.root.join("ws/repo");
        git_folder(&clone.join(".git"), config);
        let at = clone.join(link);
        fs::create_dir_all(at.parent().expect("parent")).expect("mkdir");
        symlink(target, &at).expect("link");
        let judged = place.judged(&clone, false);
        assert_eq!(judged.is_err(), refused, "{link} -> {target}: {judged:?}");
        // The refusal names both ends, and says what to do.
        if let Err(why) = judged {
            let end = clone.join(target.trim_start_matches("../"));
            for said in [&at.display().to_string(), &end.display().to_string()] {
                assert!(why.contains(said), "{said}: {why}");
            }
            assert!(why.contains("in place of the link"), "{why}");
        }
    }
}

/// The same of a repository out of every chat's reach that links into what a chat writes. What it
/// links to need not be there yet: a chat could make it once the run is judged.
#[cfg(unix)]
#[test]
fn a_repository_elsewhere_that_links_to_what_a_chat_writes_never_runs() {
    use std::os::unix::fs::symlink;
    let place = Place::new();
    let bare = place.outside.join("bare");
    let hooks = place.outside.join("hooks");
    let end = place.outside.join("end");
    fs::create_dir_all(&end).expect("mkdir");
    git_folder(
        &bare,
        &format!("[core]\n\thooksPath = {}\n", hooks.display()),
    );
    symlink(place.root.join("ws/run"), &hooks).expect("link");
    assert!(place.judged(&bare, false).is_err(), "the folder is a link");

    fs::remove_file(&hooks).expect("unlink");
    symlink(&end, place.scratch.join("way")).expect("link");
    symlink(place.scratch.join("way"), &hooks).expect("link");
    assert!(place.judged(&bare, false).is_err(), "a link on the way");

    fs::remove_file(&hooks).expect("unlink");
    symlink(&end, &hooks).expect("link");
    assert_eq!(place.judged(&bare, false), Ok(()));
}

/// And of a hook in a hooks folder that is a link, one that goes round for ever too.
#[cfg(unix)]
#[test]
fn a_hook_that_links_to_what_a_chat_writes_never_runs() {
    use std::os::unix::fs::symlink;
    let place = Place::new();
    let bare = place.outside.join("bare");
    let hooks = place.outside.join("hooks");
    fs::create_dir_all(&hooks).expect("mkdir");
    git_folder(
        &bare,
        &format!("[core]\n\thooksPath = {}\n", hooks.display()),
    );
    let hook = hooks.join("pre-commit");
    for (target, refused) in [
        (place.root.join("ws/run"), true),
        (PathBuf::from("pre-commit"), true),
        (place.outside.join("run"), false),
    ] {
        symlink(&target, &hook).expect("link");
        let judged = place.judged(&bare, false);
        assert_eq!(judged.is_err(), refused, "{}: {judged:?}", target.display());
        fs::remove_file(&hook).expect("unlink");
    }
    // The refusal names the hook and what it links to, and says what to do.
    for target in [place.root.join("ws/run"), place.scratch.join("run")] {
        symlink(&target, &hook).expect("link");
        let why = place.judged(&bare, false).expect_err("refused");
        let named = format!(
            "{} is a hook of the repository's and links to {}, which a chat may write",
            hook.display(),
            target.display()
        );
        assert!(why.starts_with(&named), "{why}");
        assert!(why.contains("in place of the link"), "{why}");
        fs::remove_file(&hook).expect("unlink");
    }
    // A disk that reads names in any letter case has the project under another spelling too.
    let respelled = place.root.with_file_name("PROJECT");
    if respelled.exists() {
        symlink(respelled.join("ws/run"), &hook).expect("link");
        assert!(place.judged(&bare, false).is_err(), "another letter case");
    }
}

/// husky's own hooks, in `_`, run the ones in the folder above, so a link there is judged too.
#[cfg(unix)]
#[test]
fn a_hook_husky_runs_that_links_to_what_a_chat_writes_never_runs() {
    let place = Place::new();
    let bare = place.outside.join("bare");
    let above = place.outside.join("hooks");
    fs::create_dir_all(above.join("_")).expect("mkdir");
    git_folder(
        &bare,
        &format!("[core]\n\thooksPath = {}\n", above.join("_").display()),
    );
    assert_eq!(place.judged(&bare, false), Ok(()));
    std::os::unix::fs::symlink(place.root.join("ws/run"), above.join("pre-commit")).expect("link");
    assert!(place.judged(&bare, false).is_err());
}

/// A hooks folder purlis cannot list may hold such a link, so it is refused. One that is not there,
/// or is no folder, holds none.
#[cfg(unix)]
#[test]
fn a_hooks_folder_that_cannot_be_read_never_runs() {
    use std::os::unix::fs::PermissionsExt;
    let place = Place::new();
    let bare = place.outside.join("bare");
    for none in [PathBuf::from("/dev/null"), place.outside.join("none")] {
        git_folder(
            &bare,
            &format!("[core]\n\thooksPath = {}\n", none.display()),
        );
        assert_eq!(place.judged(&bare, false), Ok(()), "{}", none.display());
    }
    let hooks = place.outside.join("hooks");
    fs::create_dir_all(&hooks).expect("mkdir");
    git_folder(
        &bare,
        &format!("[core]\n\thooksPath = {}\n", hooks.display()),
    );
    fs::set_permissions(&hooks, fs::Permissions::from_mode(0o000)).expect("chmod");
    // Root reads it whatever its mode.
    let unread = fs::read_dir(&hooks).is_err();
    let judged = place.judged(&bare, false);
    fs::set_permissions(&hooks, fs::Permissions::from_mode(0o700)).expect("chmod");
    assert_eq!(judged.is_err(), unread, "{judged:?}");
}

#[test]
fn a_config_included_in_turn_is_judged_too() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    let first = place.outside.join("first.gitconfig");
    write(
        &first,
        &format!(
            "[include]\n\tpath = {}\n",
            place.scratch.join("x").display()
        ),
    );
    git_folder(
        &clone.join(".git"),
        &format!("[include]\n\tpath = {}\n", first.display()),
    );
    assert!(place.judged(&clone, false).is_err());
}

#[test]
fn glab_s_own_settings_in_a_repository_never_run_with_glab() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    git_folder(&clone.join(".git"), "");
    write(
        &clone.join(".git/glab-cli/config.yml"),
        "host: example.com\n",
    );
    assert!(place.judged(&clone, true).is_err());
    assert_eq!(place.judged(&clone, false), Ok(()));
}

#[test]
fn a_repository_outside_every_folder_a_chat_writes_runs() {
    let place = Place::new();
    let repo = place.outside.join("theirs");
    git_folder(&repo.join(".git"), "[core]\n\thooksPath = hooks\n");
    assert_eq!(place.judged(&repo, false), Ok(()));
}

#[cfg(unix)]
#[test]
fn a_folder_is_judged_as_the_kernel_names_it() {
    let place = Place::new();
    let made = place.scratch.join("made");
    git_folder(&made.join(".git"), "[core]\n\tfsmonitor = ./x\n");
    fs::create_dir_all(made.join("x")).expect("mkdir");
    let link = place.root.join("ws/link");
    fs::create_dir_all(link.parent().expect("parent")).expect("mkdir");
    std::os::unix::fs::symlink(made.join("x"), &link).expect("symlink");
    assert!(place.judged(&link, false).is_err());
}

#[test]
fn a_git_file_is_read_as_git_reads_it() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    git_folder(&clone.join(".git"), "");
    let folder = place.scratch.join("w");
    // git takes everything after `gitdir: `, spaces and all, so these name other folders.
    for text in [
        format!("gitdir:  {}\n", clone.join(".git").display()),
        format!("gitdir: {} \n", clone.join(".git").display()),
    ] {
        write(&folder.join(".git"), &text);
        assert!(place.judged(&folder, false).is_err(), "{text:?}");
    }
    write(
        &folder.join(".git"),
        &format!("gitdir: {}\r\n", clone.join(".git").display()),
    );
    assert_eq!(place.judged(&folder, false), Ok(()));
}

#[test]
fn a_submodule_of_the_project_s_clone_runs() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    git_folder(&clone.join(".git"), "");
    git_folder(&clone.join(".git/modules/lib"), "");
    let sub = clone.join("lib");
    write(&sub.join(".git"), "gitdir: ../.git/modules/lib\n");
    assert_eq!(place.judged(&sub, false), Ok(()));
}

#[test]
fn the_run_s_git_is_held_to_the_repository_judged() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    git_folder(&clone.join(".git"), "");
    fs::create_dir_all(clone.join("src")).expect("mkdir");
    assert_eq!(
        place.pinned(&clone.join("src"), false),
        vec![
            (
                "GIT_DIR".to_owned(),
                clone.join(".git").display().to_string()
            ),
            ("GIT_WORK_TREE".to_owned(), clone.display().to_string()),
        ]
    );
    // Cloning, or in no repository, git finds none.
    let nothing = vec![("GIT_DIR".to_owned(), "/dev/null".to_owned())];
    assert_eq!(place.pinned(&clone, true), nothing);
    assert_eq!(place.pinned(&place.scratch, false), nothing);
}

#[test]
fn git_s_own_options_that_name_another_config_or_folder_never_run() {
    let said = |words: &[&str]| {
        words
            .iter()
            .map(|one| (*one).to_owned())
            .collect::<Vec<_>>()
    };
    for words in [
        &["-c", "core.fsmonitor=x", "status"][..],
        &["-ccore.pager=x", "log"],
        &["--git-dir=/tmp/x", "status"],
        &["-C", "/tmp/x", "status"],
        &["--config-env=core.pager=X", "log"],
        &["--work-tree", "/tmp", "status"],
        &["--exec-path=/tmp", "status"],
    ] {
        assert!(refused_git(&said(words)).is_some(), "{words:?}");
    }
    for words in [
        &["ls-remote", "--upload-pack=x", "."][..],
        &["push", "--receive-pack=x"],
        &["clone", "--template=/t", "u"],
        &["clone", "--config", "core.hooksPath=/h", "u"],
        &["grep", "--open-files-in-pager=x", "a"],
        &["difftool", "--extcmd=x"],
    ] {
        assert!(refused_git(&said(words)).is_some(), "{words:?}");
    }
    // A command's own -c and -C mean something else, and run.
    for words in [
        &["status", "--short"][..],
        &["commit", "-m", "x"],
        &["log", "-c"],
        &["grep", "-C3", "x"],
        &["blame", "-C", "f"],
        &["--no-pager", "log"],
    ] {
        assert!(refused_git(&said(words)).is_none(), "{words:?}");
    }
}

#[test]
fn a_declared_git_runs_only_with_the_arguments_its_args_let_in() {
    let place = Place::new();
    let mut tool = super::Tool::one("git", "forge", "GIT_TOKEN", super::Handed::Env, "token");
    let ready = |tool: &super::Tool| super::Ready {
        tool: tool.clone(),
        program: PathBuf::from("/usr/bin/git"),
    };
    let said = vec!["status".to_owned()];
    let run = |ready: &super::Ready| {
        super::reads_held_repository(
            ready,
            &said,
            &place.scratch,
            &place.root,
            std::slice::from_ref(&place.scratch),
        )
    };
    let why = run(&ready(&tool)).expect_err("refused");
    assert!(why.contains("tools.git.args"), "{why}");
    tool.args = Some(vec!["status".to_owned()]);
    assert!(run(&ready(&tool)).is_ok());
}

#[test]
fn a_config_that_names_a_program_by_a_relative_path_or_where_a_chat_writes_never_runs() {
    let place = Place::new();
    let clone = place.root.join("ws/repo");
    let scratch = place.scratch.join("x.sh");
    let scratch = scratch.display();
    for config in [
        "[filter \"lfs\"]\n\tclean = ./tools/clean %f\n".to_owned(),
        "[filter \"x\"]\n\tsmudge = tools/smudge\n".to_owned(),
        "[filter \"x\"]\n\tprocess = sh -c ./p\n".to_owned(),
        "[diff \"x\"]\n\ttextconv = ./conv\n".to_owned(),
        "[diff]\n\texternal = bin/diff\n".to_owned(),
        "[merge \"x\"]\n\tdriver = ./merge %O %A %B\n".to_owned(),
        "[credential]\n\thelper = !./helper\n".to_owned(),
        "[credential \"https://example.com\"]\n\thelper = \"!f() { ./h; }; f\"\n".to_owned(),
        "[core]\n\tfsmonitor = ./.fsmonitor\n".to_owned(),
        "[core]\n\tsshCommand = ssh -i ./key\n".to_owned(),
        "[core]\n\teditor = ./ed\n".to_owned(),
        "[core]\n\tpager = ./pg\n".to_owned(),
        "[core]\n\taskPass = ./ask\n".to_owned(),
        "[pager]\n\tlog = ./pg\n".to_owned(),
        "[gpg]\n\tprogram = ./gpg\n".to_owned(),
        "[gpg \"ssh\"]\n\tprogram = ./ssh-keygen\n".to_owned(),
        "[alias]\n\tst = !./st\n".to_owned(),
        "[sequence]\n\teditor = ./ed\n".to_owned(),
        "[remote \"origin\"]\n\tuploadpack = ./up\n".to_owned(),
        format!("[core]\n\tfsmonitor = {scratch}\n"),
        format!("[credential]\n\thelper = !{scratch} get\n"),
    ] {
        git_folder(&clone.join(".git"), &config);
        assert!(place.judged(&clone, false).is_err(), "{config}");
    }
    let outside = place.outside.join("helper");
    write(&outside, "");
    for config in [
        // The standard LFS filter, a program found on the run's own search path.
        "[filter \"lfs\"]\n\tclean = git-lfs clean -- %f\n\tprocess = git-lfs filter-process\n\
         \trequired = true\n"
            .to_owned(),
        "[credential]\n\thelper = osxkeychain\n".to_owned(),
        "[core]\n\tfsmonitor = true\n\tpager = less -R\n".to_owned(),
        "[alias]\n\tst = status --short\n".to_owned(),
        "[core]\n\teditor = ~/bin/ed\n".to_owned(),
        format!("[credential]\n\thelper = !{} get\n", outside.display()),
        // Not a program: a URL or a path git only reads.
        "[remote \"origin\"]\n\turl = https://example.com/a/b.git\n".to_owned(),
        "[url \"https://example.com/\"]\n\tinsteadOf = gh:\n".to_owned(),
    ] {
        git_folder(&clone.join(".git"), &config);
        assert_eq!(place.judged(&clone, false), Ok(()), "{config}");
    }
}

#[test]
fn a_declared_git_never_continues_a_rebase_cherry_pick_or_revert() {
    let said = |words: &[&str]| {
        words
            .iter()
            .map(|one| (*one).to_owned())
            .collect::<Vec<_>>()
    };
    for words in [
        &["rebase", "--continue"][..],
        &["rebase", "--skip"],
        &["rebase", "--edit-todo"],
        &["cherry-pick", "--continue"],
        &["cherry-pick", "--skip"],
        &["revert", "--continue"],
        &["--no-pager", "revert", "--skip"],
    ] {
        assert!(refused_git(&said(words)).is_some(), "{words:?}");
    }
    for words in [
        &["rebase", "--abort"][..],
        &["cherry-pick", "--abort"],
        &["log", "--skip=3"],
        &["rev-list", "--skip", "2", "HEAD"],
        &["merge", "--continue"],
    ] {
        assert!(refused_git(&said(words)).is_none(), "{words:?}");
    }
}
