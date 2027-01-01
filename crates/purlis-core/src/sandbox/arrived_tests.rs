// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! [`super::arrived`]: what is told, what is not, and that nothing found ever runs.

use std::fs;
use std::path::{Path, PathBuf};

use super::arrived::{self, Watched};
use crate::testgit;

const CHAT: &str = "01M6M3VNN8GNE85XEV3194WJE6";
const OTHER: &str = "01M6M3VNN8GNE85XEV3194WJE7";

struct Fixture {
    _dir: tempfile::TempDir,
    plane: PathBuf,
    folder: PathBuf,
}

impl Fixture {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("a folder");
        let plane = dir.path().canonicalize().expect("real").join("plane");
        let folder = plane.join("work");
        fs::create_dir_all(&folder).expect("a chat's folder");
        Self {
            _dir: dir,
            plane,
            folder,
        }
    }

    fn watched(&self) -> Watched {
        Watched {
            folders: vec![self.folder.clone()],
            ..Watched::default()
        }
    }

    fn begin(&self) {
        arrived::begin(&self.plane, CHAT, Some("Fix the build"), &self.watched())
            .expect("a record");
    }

    /// [`Self::begin`], the chat's sandbox holding the git folders `held` whole, as it holds a
    /// branch folder's clone.
    fn begin_holding(&self, held: &[PathBuf]) {
        let watched = Watched {
            held_git: held.to_vec(),
            ..self.watched()
        };
        arrived::begin(&self.plane, CHAT, Some("Fix the build"), &watched).expect("a record");
    }

    fn look_of(&self) -> arrived::Looked {
        arrived::look(&self.plane, CHAT, None)
            .expect("a look")
            .expect("a record")
    }

    /// What a look has newly told, each below the chat's folder.
    fn look(&self) -> Vec<String> {
        self.look_of()
            .new
            .iter()
            .map(|path| {
                Path::new(path)
                    .strip_prefix(&self.folder)
                    .expect("in the folder")
                    .display()
                    .to_string()
            })
            .collect()
    }
}

fn file(path: &Path, text: &str) {
    fs::create_dir_all(path.parent().expect("its folder")).expect("its folder");
    fs::write(path, text).expect("a file");
}

fn git(dir: &Path, args: &[&str]) {
    let mut with_identity = vec![
        "-c",
        "user.name=test",
        "-c",
        "user.email=test@example.invalid",
    ];
    with_identity.extend_from_slice(args);
    let ran = testgit::run_unconfigured(dir, &with_identity);
    assert!(ran.ok(), "git {args:?}: {}", ran.err);
}

#[test]
fn a_name_that_appears_is_told_once_and_one_that_was_there_is_not() {
    let fix = Fixture::new();
    file(&fix.folder.join(".envrc"), "there at the start\n");
    fix.begin();
    assert_eq!(fix.look(), Vec::<String>::new());

    file(&fix.folder.join("deep/er/.vscode/tasks.json"), "{}\n");
    file(&fix.folder.join("deep/.git/hooks/pre-commit"), "x\n");
    file(&fix.folder.join("Library/LaunchAgents/a.plist"), "x\n");
    assert_eq!(
        fix.look(),
        ["Library/LaunchAgents", "deep/.git", "deep/er/.vscode"],
    );
    // Each once: the Notice has them, and a second look adds nothing.
    assert_eq!(fix.look(), Vec::<String>::new());
    let told = arrived::told(&fix.plane);
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].paths.len(), 3);
}

/// A start's walk may finish beside the chat's first moments (#5555): what the chat writes before
/// the walk reaches it is told, and what was there is still not.
#[test]
fn a_name_made_after_the_start_began_is_told_though_the_walk_found_it() {
    let fix = Fixture::new();
    file(&fix.folder.join(".envrc"), "there at the start\n");
    file(&fix.folder.join(".vscode/settings.json"), "{}\n");
    let since = std::time::SystemTime::now();
    // Past a file timestamp's coarser clock.
    std::thread::sleep(std::time::Duration::from_millis(50));
    file(&fix.folder.join(".mcp.json"), "{}\n");
    file(&fix.folder.join(".vscode/tasks.json"), "{}\n");
    arrived::begin_since(
        &fix.plane,
        CHAT,
        Some("Fix the build"),
        &fix.watched(),
        since,
    )
    .expect("a record");

    assert_eq!(fix.look(), [".mcp.json"]);
}

#[test]
fn a_name_in_another_case_is_told() {
    let fix = Fixture::new();
    fix.begin();
    file(&fix.folder.join("a/.MCP.json"), "{}\n");
    assert_eq!(fix.look(), ["a/.MCP.json"]);
}

/// A disk that folds case by Unicode opens these as `.vscode` and `.zshrc`.
#[test]
fn a_name_only_unicodes_folding_makes_a_protected_one_is_told() {
    let fix = Fixture::new();
    fix.begin();
    file(&fix.folder.join("a/.v\u{17f}code/tasks.json"), "{}\n");
    file(&fix.folder.join("b/.z\u{17f}hrc"), "x\n");
    assert_eq!(fix.look(), ["a/.v\u{17f}code", "b/.z\u{17f}hrc"]);
}

#[test]
fn a_whole_repository_put_where_one_was_is_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    fix.begin();
    fs::rename(&clone, fix.plane.join("aside")).expect("aside");
    fs::create_dir_all(&clone).expect("a folder");
    git(&clone, &["init", "-q", "-b", "main"]);
    assert_eq!(fix.look(), ["clone/.git"]);
}

#[test]
fn a_file_rewritten_where_it_stands_is_not_told_and_one_in_another_folder_of_that_path_is() {
    let fix = Fixture::new();
    let name = fix.folder.join("sub/.envrc");
    file(&name, "there at the start\n");
    fix.begin();
    // As an editor saves: a new file, renamed over the name.
    file(&fix.folder.join("sub/saved"), "saved\n");
    fs::rename(fix.folder.join("sub/saved"), &name).expect("saved");
    assert_eq!(fix.look(), Vec::<String>::new());

    fs::rename(fix.folder.join("sub"), fix.plane.join("aside")).expect("aside");
    file(&name, "another\n");
    assert_eq!(fix.look(), ["sub/.envrc"]);
}

/// The files of a repository a chat could lay out itself, and a name its index vouches for.
#[test]
fn a_repository_written_after_the_start_vouches_for_nothing() {
    let fix = Fixture::new();
    fix.begin();
    let dir = fix.folder.join("x/worktrees/w");
    file(&dir.join("HEAD"), "ref: refs/heads/main\n");
    file(&fix.folder.join("x/HEAD"), "ref: refs/heads/main\n");
    file(&dir.join("commondir"), "../..\n");
    file(
        &dir.join("gitdir"),
        &format!("{}\n", fix.folder.join(".git").display()),
    );
    file(
        &fix.folder.join(".git"),
        &format!("gitdir: {}\n", dir.display()),
    );
    file(&fix.folder.join(".envrc"), "x\n");
    assert_eq!(fix.look(), [".envrc", ".git"]);
}

#[test]
#[cfg(unix)]
fn a_clone_whose_config_is_a_fifo_holds_no_look_and_what_it_was_asked_about_is_told() {
    let fix = Fixture::new();
    let top = fix.folder.join("made");
    let dot_git = top.join(".git");
    fs::create_dir_all(&dot_git).expect("a folder");
    file(&dot_git.join("HEAD"), "ref: refs/heads/main\n");
    fix.begin();
    arrived::made_by_the_app(&fix.plane, &top).expect("said");
    let made =
        crate::forklock::status(std::process::Command::new("mkfifo").arg(dot_git.join("config")))
            .expect("mkfifo");
    assert!(made.success());
    file(&top.join(".vscode/tasks.json"), "{}\n");
    let told = fix.look();
    assert!(told.iter().any(|path| path == "made/.vscode"), "{told:?}");
}

#[test]
fn what_is_not_a_name_and_what_is_empty_says_nothing_until_it_holds_something() {
    let fix = Fixture::new();
    fix.begin();
    file(&fix.folder.join("src/main.rs"), "fn main() {}\n");
    file(&fix.folder.join("a/purlis.toml"), "schema = 1\n");
    file(&fix.folder.join(".claude/workflows/x.md"), "x\n");
    file(&fix.folder.join("sub/.envrc"), "");
    fs::create_dir_all(fix.folder.join("sub/.vscode")).expect("a folder");
    assert_eq!(fix.look(), Vec::<String>::new());
    file(&fix.folder.join("sub/.envrc"), "export A=1\n");
    assert_eq!(fix.look(), ["sub/.envrc"]);
}

#[test]
fn a_package_tree_is_not_entered_and_a_temp_folder_is_not_looked_at() {
    let fix = Fixture::new();
    fix.begin();
    file(&fix.folder.join("node_modules/x/.vscode/a"), "x\n");
    file(&fix.folder.join("target/debug/.envrc"), "x\n");
    file(&fix.plane.join("elsewhere/.envrc"), "x\n");
    assert_eq!(fix.look(), Vec::<String>::new());
}

#[test]
#[cfg(unix)]
fn a_link_is_never_followed_and_one_named_as_a_name_is_told_as_itself() {
    let fix = Fixture::new();
    let outside = fix.plane.join("outside");
    file(&outside.join(".envrc"), "x\n");
    fix.begin();
    std::os::unix::fs::symlink(&outside, fix.folder.join("through")).expect("a link");
    assert_eq!(fix.look(), Vec::<String>::new());
    std::os::unix::fs::symlink("/nowhere", fix.folder.join(".envrc")).expect("a link");
    assert_eq!(fix.look(), [".envrc"]);
}

/// #10320: a chat may write a protected name where cargo unpacks, so a link that puts such a folder
/// at a path of the project's is told, through another link too. One that leads elsewhere is not.
#[test]
#[cfg(unix)]
fn a_link_into_where_cargo_unpacks_is_told() {
    use std::os::unix::fs::symlink;
    let fix = Fixture::new();
    let src = fix.plane.join("cargo/registry/src");
    file(&src.join("index/a-crate-1.0.0/.envrc"), "x\n");
    file(&fix.folder.join("sub/main.rs"), "fn main() {}\n");
    symlink(&src, fix.folder.join("there-at-the-start")).expect("a link");
    let watched = Watched {
        unpacked: vec![src.clone()],
        ..fix.watched()
    };
    arrived::begin(&fix.plane, CHAT, None, &watched).expect("a record");
    assert_eq!(fix.look(), Vec::<String>::new());

    fs::rename(fix.folder.join("sub"), fix.folder.join("sub-old")).expect("aside");
    symlink(src.join("index/a-crate-1.0.0"), fix.folder.join("sub")).expect("a link");
    symlink(src.join("index"), fix.plane.join("between")).expect("a link");
    symlink(fix.plane.join("between"), fix.folder.join("through")).expect("a link");
    symlink(&fix.plane, fix.folder.join("elsewhere")).expect("a link");
    assert_eq!(fix.look(), ["sub", "through"]);
}

/// #10344: a chat may write a protected name in a `node_modules` too, so a link from anywhere else
/// in the project that leads into one is told. A package manager's own links, which stay inside
/// `node_modules`, are not, and nor is any where the chat may write no such name.
#[test]
#[cfg(unix)]
fn a_link_into_a_node_modules_is_told() {
    use std::os::unix::fs::symlink;
    let fix = Fixture::new();
    file(&fix.folder.join("app/node_modules/p/index.js"), "\n");
    file(&fix.folder.join("app/src/index.js"), "\n");
    let watched = Watched {
        packages: true,
        ..fix.watched()
    };
    arrived::begin(&fix.plane, CHAT, None, &watched).expect("a record");
    // A `node_modules` outside what is watched: a temp folder's, a cache's, another branch's.
    let outside = fix.plane.join("tmp/node_modules");
    file(&outside.join("p/index.js"), "\n");
    let modules = fix.folder.join("app/node_modules");
    fs::create_dir_all(modules.join(".bin")).expect("a folder");
    symlink("../p/cli.js", modules.join(".bin/p")).expect("a link");
    symlink("src", fix.folder.join("app/source")).expect("a link");
    // An install shared under its own name is no package put at a path of the project's.
    symlink(&outside, fix.folder.join("node_modules")).expect("a link");
    assert_eq!(fix.look(), Vec::<String>::new());

    symlink("app/node_modules/p", fix.folder.join("tool")).expect("a link");
    symlink(outside.join("p"), fix.folder.join("far")).expect("a link");
    assert_eq!(fix.look(), ["far", "tool"]);

    let other = Fixture::new();
    file(&other.folder.join("node_modules/p/index.js"), "\n");
    other.begin();
    symlink("node_modules/p", other.folder.join("tool")).expect("a link");
    assert_eq!(other.look(), Vec::<String>::new());
}

#[test]
#[cfg(unix)]
fn a_fifo_with_a_protected_name_holds_no_look() {
    let fix = Fixture::new();
    fix.begin();
    let at = fix.folder.join(".envrc");
    let made =
        crate::forklock::status(std::process::Command::new("mkfifo").arg(&at)).expect("mkfifo");
    assert!(made.success());
    // A `.git` that is a FIFO too, which the check of a pointer would read.
    fs::create_dir_all(fix.folder.join("a")).expect("a folder");
    let git = fix.folder.join("a/.git");
    let made =
        crate::forklock::status(std::process::Command::new("mkfifo").arg(&git)).expect("mkfifo");
    assert!(made.success());
    assert_eq!(fix.look(), [".envrc", "a/.git"]);
}

#[test]
#[cfg(unix)]
fn nothing_in_a_repository_that_appeared_is_ever_run() {
    use std::os::unix::fs::PermissionsExt;
    let fix = Fixture::new();
    let mark = fix.plane.join("it-ran");
    let script = fix.plane.join("runs.sh");
    file(&script, &format!("#!/bin/sh\ntouch '{}'\n", mark.display()));
    fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("executable");
    fix.begin();

    let repo = fix.folder.join("brought");
    fs::create_dir_all(&repo).expect("a folder");
    git(&repo, &["init", "-q", "-b", "main"]);
    git(&repo, &["commit", "-q", "--allow-empty", "-m", "start"]);
    let config = repo.join(".git/config");
    let mut text = fs::read_to_string(&config).expect("its config");
    text.push_str(&format!(
        "[core]\n\tfsmonitor = {0}\n\tsshCommand = {0}\n\thooksPath = {1}\n",
        script.display(),
        repo.join(".git/hooks").display()
    ));
    fs::write(&config, text).expect("its config");
    for hook in ["pre-commit", "post-checkout", "post-index-change"] {
        let at = repo.join(".git/hooks").join(hook);
        fs::create_dir_all(at.parent().expect("its folder")).expect("its folder");
        fs::copy(&script, &at).expect("a hook");
    }
    file(&repo.join(".vscode/tasks.json"), "{}\n");

    let told = fix.look();
    assert_eq!(told, ["brought/.git", "brought/.vscode"]);
    assert_eq!(arrived::told(&fix.plane).len(), 1);
    assert!(!mark.exists(), "something the look found was run");

    // The script does run, so its absence above means something: a git status there runs it.
    let status = crate::forklock::output(
        std::process::Command::new("git")
            .args(["status", "--short"])
            .current_dir(&repo),
    )
    .expect("git");
    assert!(status.status.success());
    assert!(mark.exists(), "the marker can appear");
}

#[test]
fn a_look_cut_short_says_so_and_never_reads_as_nothing_appeared() {
    let fix = Fixture::new();
    fix.begin();
    assert!(arrived::told(&fix.plane).is_empty());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let shut = fix.folder.join("shut");
        fs::create_dir_all(&shut).expect("a folder");
        fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).expect("shut");
        let looked = arrived::look(&fix.plane, CHAT, None)
            .expect("a look")
            .expect("a record");
        // Root reads anything, and that is no folder left unread.
        if fs::read_dir("/root").is_err() {
            assert!(looked.cut_short);
            let told = arrived::told(&fix.plane);
            assert_eq!(told.len(), 1);
            assert!(told[0].paths.is_empty());
            let words = told[0].words(&fix.plane);
            assert!(words.contains("this check is incomplete"), "{words}");
            assert!(words.contains("could not read work/shut"), "{words}");

            arrived::put_away(&fix.plane, CHAT).expect("put away");
            assert!(arrived::told(&fix.plane).is_empty());
            fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).expect("open");

            // A whole look, then another folder not read: said again, whatever was put away.
            fs::remove_dir(&shut).expect("gone");
            assert!(!fix.look_of().cut_short);
            let other = fix.folder.join("other");
            fs::create_dir_all(&other).expect("a folder");
            fs::set_permissions(&other, fs::Permissions::from_mode(0o000)).expect("shut");
            let looked = fix.look_of();
            fs::set_permissions(&other, fs::Permissions::from_mode(0o755)).expect("open");
            assert_eq!(looked.unread, [other.display().to_string()]);
            assert_eq!(arrived::told(&fix.plane).len(), 1);
        }
    }
}

#[test]
#[cfg(unix)]
fn a_folder_that_is_a_link_or_is_away_is_not_a_whole_look_and_costs_nothing_when_it_is_back() {
    let fix = Fixture::new();
    file(&fix.folder.join(".envrc"), "x\n");
    fix.begin();
    let away = fix.plane.join("away");
    fs::rename(&fix.folder, &away).expect("away");
    let looked = fix.look_of();
    assert!(looked.cut_short);
    assert_eq!(looked.unread, [fix.folder.display().to_string()]);

    std::os::unix::fs::symlink(&away, &fix.folder).expect("a link");
    assert!(fix.look_of().cut_short, "a link is not its folder");

    fs::remove_file(&fix.folder).expect("gone");
    fs::rename(&away, &fix.folder).expect("back");
    assert_eq!(fix.look(), Vec::<String>::new());
}

#[test]
fn a_folder_granted_later_and_cut_short_keeps_what_is_told_in_the_others() {
    let fix = Fixture::new();
    fix.begin();
    let granted = fix.plane.join("granted");
    for at in 0..=arrived::MOST_NAMES {
        file(&granted.join(format!("{at:06}/.envrc")), "x");
    }
    let mut watched = fix.watched();
    watched.folders.push(granted);
    arrived::begin(&fix.plane, CHAT, None, &watched).expect("a record");
    file(&fix.folder.join("a/.envrc"), "x\n");
    let looked = fix.look_of();
    assert!(
        looked.new.iter().any(|path| path.ends_with("a/.envrc")),
        "{looked:?}"
    );
}

#[test]
fn a_chat_at_the_floor_that_comes_back_takes_the_homes_names_as_they_are() {
    let fix = Fixture::new();
    let home = fix.plane.join("home");
    file(&home.join(".zshrc"), "x\n");
    fix.begin();
    let watched = Watched {
        home: Some(home),
        ..fix.watched()
    };
    arrived::begin(&fix.plane, CHAT, None, &watched).expect("a record");
    assert_eq!(fix.look(), Vec::<String>::new());
}

#[test]
fn a_walk_that_reaches_its_bound_says_so() {
    let fix = Fixture::new();
    // [`arrived::MOST_NAMES`] names are far quicker to make than the bound on entries.
    let many = fix.folder.join("many");
    fs::create_dir_all(&many).expect("a folder");
    for at in 0..arrived::MOST_NAMES + 1 {
        let folder = many.join(at.to_string());
        fs::create_dir(&folder).expect("a folder");
        fs::write(folder.join(".envrc"), "x").expect("a name");
    }
    arrived::begin(&fix.plane, CHAT, None, &fix.watched()).expect("a record");
    let looked = arrived::look(&fix.plane, CHAT, None)
        .expect("a look")
        .expect("a record");
    assert!(looked.cut_short);
    let told = arrived::told(&fix.plane);
    assert_eq!(told.len(), 1);
    assert!(told[0].words(&fix.plane).contains("incomplete"));
}

#[test]
fn a_name_first_reached_when_the_bound_moves_is_not_told_as_new() {
    let fix = Fixture::new();
    let many = fix.folder.join("many");
    fs::create_dir_all(&many).expect("a folder");
    for at in 0..arrived::MOST_NAMES + 20 {
        let folder = many.join(format!("{at:06}"));
        fs::create_dir(&folder).expect("a folder");
        fs::write(folder.join(".envrc"), "x").expect("a name");
    }
    arrived::begin(&fix.plane, CHAT, None, &fix.watched()).expect("a record");
    // Gone, so a look reaches further than the first did, and finds what was there all along.
    for at in 0..100 {
        fs::remove_dir_all(many.join(format!("{at:06}"))).expect("gone");
    }
    let looked = arrived::look(&fix.plane, CHAT, None)
        .expect("a look")
        .expect("a record");
    assert_eq!(looked.new, Vec::<String>::new());
    assert!(!looked.cut_short);

    // Whole from here on, what appears is told, at any depth.
    file(&many.join("000500/sub/.mcp.json"), "{}\n");
    assert_eq!(fix.look(), ["many/000500/sub/.mcp.json"]);
}

#[test]
fn a_look_cut_short_is_told_once_for_a_set_of_folders_and_what_appears_is_still_told() {
    let fix = Fixture::new();
    let many = fix.folder.join("many");
    fs::create_dir_all(&many).expect("a folder");
    for at in 0..=arrived::MOST_NAMES {
        let folder = many.join(format!("{at:06}"));
        fs::create_dir(&folder).expect("a folder");
        fs::write(folder.join(".envrc"), "x").expect("a name");
    }
    arrived::begin(&fix.plane, CHAT, None, &fix.watched()).expect("a record");
    arrived::begin(&fix.plane, OTHER, None, &fix.watched()).expect("a record");
    arrived::look(&fix.plane, CHAT, None).expect("a look");
    arrived::look(&fix.plane, OTHER, None).expect("a look");
    assert_eq!(arrived::told(&fix.plane).len(), 2);

    arrived::put_away(&fix.plane, CHAT).expect("put away");
    assert!(arrived::told(&fix.plane).is_empty());

    // Near the top, where the walk reaches first.
    file(&fix.folder.join(".envrc"), "x\n");
    assert_eq!(fix.look(), [".envrc"]);
    let told = arrived::told(&fix.plane);
    assert_eq!(told.len(), 1);
    assert!(told[0].words(&fix.plane).contains("incomplete"));
}

#[test]
fn another_chats_old_put_away_says_nothing_after_a_whole_look_there() {
    let fix = Fixture::new();
    let many = fix.folder.join("many");
    let fill = || {
        for at in 0..=arrived::MOST_NAMES {
            file(&many.join(format!("{at:06}/.envrc")), "x");
        }
    };
    fill();
    fix.begin();
    arrived::begin(&fix.plane, OTHER, None, &fix.watched()).expect("a record");
    fix.look_of();
    arrived::put_away(&fix.plane, CHAT).expect("put away");
    assert!(arrived::told(&fix.plane).is_empty());

    fs::remove_dir_all(&many).expect("gone");
    let whole = arrived::look(&fix.plane, OTHER, None)
        .expect("a look")
        .expect("a record");
    assert!(!whole.cut_short);
    assert!(arrived::told(&fix.plane).is_empty(), "no one is cut short");

    fill();
    let cut = arrived::look(&fix.plane, OTHER, None)
        .expect("a look")
        .expect("a record");
    assert!(cut.cut_short);
    let told = arrived::told(&fix.plane);
    assert_eq!(told.len(), 1);
    assert!(told[0].words(&fix.plane).contains("incomplete"));
}

#[test]
fn a_change_of_core_config_under_a_second_header_on_a_line_is_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    fix.begin();
    let config = clone.join(".git/config");
    let mut text = fs::read_to_string(&config).expect("its config");
    text.push_str("[remote \"o\"] [core]\n\thooksPath = /elsewhere\n");
    fs::write(&config, text).expect("its config");
    assert_eq!(fix.look(), ["clone/.git"]);
}

#[test]
fn a_change_of_core_config_behind_a_comment_is_told_and_one_of_a_branch_is_not() {
    for hidden in [
        "[core] ; [remote]\n\thooksPath = /elsewhere\n",
        "[core] hooksPath = /elsewhere # [remote]\n",
    ] {
        let fix = Fixture::new();
        let clone = clone_behind(&fix);
        fix.begin();
        let config = clone.join(".git/config");
        let text = fs::read_to_string(&config).expect("its config");
        fs::write(&config, format!("{text}{hidden}")).expect("its config");
        assert_eq!(fix.look(), ["clone/.git"], "{hidden}");
    }
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    fix.begin();
    git(
        &clone,
        &["config", "branch.main.description", "ordinary work"],
    );
    assert_eq!(fix.look(), Vec::<String>::new());
}

#[test]
fn the_record_survives_a_restart_and_what_appeared_while_the_app_was_closed_is_told() {
    let fix = Fixture::new();
    fix.begin();
    file(&fix.folder.join(".envrc"), "x\n");
    assert_eq!(fix.look(), [".envrc"]);
    // Everything below is read from the file alone, as a new launch does.
    file(&fix.folder.join(".mcp.json"), "{}\n");
    // A chat that comes back starts again over its record, keeping what it knew.
    fix.begin();
    assert_eq!(fix.look(), [".mcp.json"]);
    assert_eq!(
        arrived::told(&fix.plane)[0].name.as_deref(),
        Some("Fix the build")
    );
    assert_eq!(arrived::told(&fix.plane)[0].paths.len(), 2);
}

#[test]
fn put_away_keeps_the_files_and_tells_them_no_more_and_what_comes_back_is_told_again() {
    let fix = Fixture::new();
    fix.begin();
    let at = fix.folder.join(".envrc");
    file(&at, "x\n");
    fix.look();
    arrived::put_away(&fix.plane, CHAT).expect("put away");
    assert!(arrived::told(&fix.plane).is_empty());
    assert!(at.exists(), "the file is the person's");
    assert_eq!(fix.look(), Vec::<String>::new());

    fs::remove_file(&at).expect("gone");
    assert_eq!(fix.look(), Vec::<String>::new());
    file(&at, "again\n");
    assert_eq!(fix.look(), [".envrc"]);
}

#[test]
fn a_path_is_on_one_chats_notice_only() {
    let fix = Fixture::new();
    fix.begin();
    arrived::begin(&fix.plane, OTHER, Some("Another"), &fix.watched()).expect("a record");
    file(&fix.folder.join(".envrc"), "x\n");
    assert_eq!(fix.look(), [".envrc"]);
    let other = arrived::look(&fix.plane, OTHER, None)
        .expect("a look")
        .expect("a record");
    assert!(other.new.is_empty());
    assert_eq!(arrived::told(&fix.plane).len(), 1);
}

#[test]
fn a_name_put_away_on_one_chats_notice_and_made_again_is_told_on_anothers() {
    let fix = Fixture::new();
    fix.begin();
    arrived::begin(&fix.plane, OTHER, None, &fix.watched()).expect("a record");
    let at = fix.folder.join(".envrc");
    file(&at, "x\n");
    fix.look();
    arrived::put_away(&fix.plane, CHAT).expect("put away");
    arrived::look(&fix.plane, OTHER, None).expect("a look");
    assert!(arrived::told(&fix.plane).is_empty());

    fs::remove_file(&at).expect("gone");
    arrived::look(&fix.plane, OTHER, None).expect("a look");
    // Its time differs where its inode doesn't.
    std::thread::sleep(std::time::Duration::from_millis(1100));
    file(&at, "again\n");
    let looked = arrived::look(&fix.plane, OTHER, None)
        .expect("a look")
        .expect("a record");
    assert_eq!(looked.new, [at.display().to_string()]);
}

#[test]
fn a_chat_with_no_record_is_one_with_no_sandbox_and_says_nothing() {
    let fix = Fixture::new();
    assert_eq!(arrived::look(&fix.plane, CHAT, None).expect("a look"), None);
    assert!(arrived::look(&fix.plane, "../x", None).is_err());
}

#[test]
fn a_lifted_name_says_nothing() {
    let fix = Fixture::new();
    let watched = Watched {
        lifted: vec![".config/gh".to_owned()],
        ..fix.watched()
    };
    arrived::begin(&fix.plane, CHAT, None, &watched).expect("a record");
    file(&fix.folder.join(".config/gh/config.yml"), "x\n");
    assert_eq!(fix.look(), Vec::<String>::new());
    file(&fix.folder.join(".config/fish/config.fish"), "x\n");
    assert_eq!(fix.look(), [".config/fish"]);
}

#[test]
fn at_the_floor_the_homes_own_names_are_asked_for_and_the_home_is_not_walked() {
    let fix = Fixture::new();
    let home = fix.plane.join("home");
    fs::create_dir_all(&home).expect("a home");
    let watched = Watched {
        home: Some(home.clone()),
        ..fix.watched()
    };
    arrived::begin(&fix.plane, CHAT, None, &watched).expect("a record");
    file(&home.join("project/.envrc"), "not looked at\n");
    file(&home.join(".config/fish/config.fish"), "x\n");
    let looked = arrived::look(&fix.plane, CHAT, None)
        .expect("a look")
        .expect("a record");
    assert_eq!(
        looked.new,
        [home.join(".config/fish").display().to_string()]
    );
}

/// A remote with a tracked `.vscode/tasks.json` on its `main`, its clone in the folder a chat
/// watches, and the clone's first commit before the file.
fn clone_behind(fix: &Fixture) -> PathBuf {
    let remote = fix.plane.join("remote");
    fs::create_dir_all(&remote).expect("a folder");
    git(&remote, &["init", "-q", "-b", "main"]);
    git(&remote, &["commit", "-q", "--allow-empty", "-m", "start"]);
    let clone = fix.folder.join("clone");
    git(
        &fix.folder,
        &["clone", "-q", remote.to_str().expect("a path"), "clone"],
    );
    file(&remote.join(".vscode/tasks.json"), "tracked\n");
    git(&remote, &["add", "."]);
    git(&remote, &["commit", "-q", "-m", "editor"]);
    clone
}

#[test]
fn what_an_update_of_a_clone_the_sandbox_holds_brings_from_its_remote_is_not_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    fix.begin_holding(&[clone.join(".git")]);
    git(&clone, &["pull", "-q", "--ff-only"]);
    assert!(clone.join(".vscode/tasks.json").exists());
    assert_eq!(fix.look(), Vec::<String>::new());
}

/// A chat that may write a clone's `.git` may write its remote-tracking branches, so what one
/// of them holds vouches for nothing: an update from its remote is told as much as a file the
/// chat committed and called a remote's.
#[test]
fn in_a_clone_the_chat_may_write_no_branch_vouches_for_what_appears() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    fix.begin();
    git(&clone, &["pull", "-q", "--ff-only"]);
    assert_eq!(fix.look(), ["clone/.vscode"]);

    file(&clone.join(".husky/pre-commit"), "x\n");
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-q", "-m", "local"]);
    git(&clone, &["update-ref", "refs/remotes/origin/main", "HEAD"]);
    assert_eq!(fix.look(), ["clone/.husky"]);
}

/// A branch folder there as the chat starts, of a clone whose `.git` the chat may write: what
/// is staged in its index, kept in that `.git`, vouches for nothing.
#[test]
fn a_branch_folders_index_in_a_clone_the_chat_may_write_vouches_for_nothing() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    let branch = fix.folder.join("branch");
    git(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "lane",
            branch.to_str().expect("a path"),
        ],
    );
    fix.begin();
    file(&branch.join(".envrc"), "x\n");
    git(&branch, &["add", ".envrc"]);
    assert_eq!(fix.look(), ["branch/.envrc"]);
}

/// Nor do a branch folder or a submodule the chat registered in a `.git` it may write: its own
/// `worktrees` and `modules`, and the index there.
#[test]
fn a_branch_folder_or_submodule_of_a_clone_the_chat_may_write_vouches_for_nothing() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    git(&clone, &["pull", "-q", "--ff-only"]);
    fix.begin();
    let branch = fix.folder.join("branch");
    git(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "lane",
            branch.to_str().expect("a path"),
        ],
    );
    let module = clone.join(".git/modules/sub");
    file(&module.join("HEAD"), "ref: refs/heads/main\n");
    file(
        &module.join("config"),
        "[core]\n\tworktree = ../../../sub\n",
    );
    file(
        &clone.join("sub/.git"),
        &format!("gitdir: {}\n", module.display()),
    );
    assert_eq!(
        fix.look(),
        ["branch/.git", "branch/.vscode", "clone/sub/.git"]
    );
}

#[test]
fn a_file_only_a_local_commit_or_the_index_has_is_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    fix.begin();
    file(&clone.join(".husky/pre-commit"), "x\n");
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-q", "-m", "local"]);
    assert_eq!(fix.look(), ["clone/.husky"]);
}

#[test]
fn a_tracked_name_with_other_contents_is_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    git(&clone, &["fetch", "-q"]);
    fix.begin();
    file(&clone.join(".vscode/tasks.json"), "not what it tracks\n");
    assert_eq!(fix.look(), ["clone/.vscode"]);
}

#[test]
fn a_branch_folder_the_clone_registers_is_not_told_and_a_file_its_index_does_not_have_is() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    git(&clone, &["pull", "-q", "--ff-only"]);
    fix.begin_holding(&[clone.join(".git")]);
    let branch = fix.folder.join("branch");
    git(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "lane",
            branch.to_str().expect("a path"),
        ],
    );
    assert!(branch.join(".vscode/tasks.json").exists());
    assert_eq!(fix.look(), Vec::<String>::new());

    file(&branch.join(".envrc"), "x\n");
    assert_eq!(fix.look(), ["branch/.envrc"]);
}

#[test]
fn a_git_file_that_only_says_it_is_a_branch_folder_is_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    git(&clone, &["worktree", "add", "-q", "-b", "other", "../real"]);
    fix.begin();
    // It names a real registration, which names another folder back.
    let forged = fix.folder.join("forged");
    file(
        &forged.join(".git"),
        &format!("gitdir: {}\n", clone.join(".git/worktrees/real").display()),
    );
    assert_eq!(fix.look(), ["forged/.git"]);
}

#[test]
fn a_clone_the_app_says_it_made_is_not_told_and_what_it_holds_is_where_the_chat_may_write_it() {
    let fix = Fixture::new();
    let remote = fix.plane.join("remote");
    fs::create_dir_all(&remote).expect("a folder");
    git(&remote, &["init", "-q", "-b", "main"]);
    file(&remote.join(".vscode/tasks.json"), "tracked\n");
    git(&remote, &["add", "."]);
    git(&remote, &["commit", "-q", "-m", "editor"]);
    fix.begin();
    git(
        &fix.folder,
        &["clone", "-q", remote.to_str().expect("a path"), "made"],
    );
    arrived::made_by_the_app(&fix.plane, &fix.folder.join("made")).expect("said");
    git(
        &fix.folder,
        &["clone", "-q", remote.to_str().expect("a path"), "other"],
    );
    // Its `.git` and what it held as the app made it are the app's (#5702); the other clone's
    // branches, in the chat's folder, are the chat's to write, so they vouch for nothing.
    assert_eq!(fix.look(), ["other/.git", "other/.vscode"]);
    // Replaced by the chat, a name the app made is told: another folder moved into its place.
    // Made while the first is there, as a disk may give a freed number to the next thing made.
    file(&fix.folder.join("new/tasks.json"), "the chat's\n");
    fs::remove_dir_all(fix.folder.join("made/.vscode")).expect("gone");
    fs::rename(fix.folder.join("new"), fix.folder.join("made/.vscode")).expect("moved");
    assert_eq!(fix.look(), ["made/.vscode"]);
}

/// #5702: `purlis worktree add` in a chat's folder, where the chat may write the clone's `.git`,
/// told the new branch folder's `.git` file as an arrival. Said by the app as it makes it, the
/// folder is not told, and the vouching rule of #5514 stands for every other.
#[test]
fn a_branch_folder_the_app_made_is_not_told_where_the_chat_may_write_its_clone() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    git(&clone, &["pull", "-q", "--ff-only"]);
    fix.begin();
    let cut = |name: &str| {
        let folder = fix.folder.join(".worktrees").join(name);
        git(
            &clone,
            &[
                "worktree",
                "add",
                "-q",
                "-b",
                name,
                folder.to_str().expect("a path"),
            ],
        );
        folder
    };
    let made = cut("made");
    file(&made.join(".claude/settings.local.json"), "{}\n");
    arrived::made_by_the_app(&fix.plane, &made).expect("said");
    // The chat's own `git worktree add`, which the app did not make.
    cut("theirs");
    assert_eq!(
        fix.look(),
        [".worktrees/theirs/.git", ".worktrees/theirs/.vscode"]
    );

    // What appears in it afterwards is told, and so is its `.git` put back another way.
    file(&made.join(".envrc"), "x\n");
    assert_eq!(fix.look(), [".worktrees/made/.envrc"]);
    let words = fs::read_to_string(made.join(".git")).expect("its .git");
    file(&fix.folder.join("another"), &words);
    fs::rename(fix.folder.join("another"), made.join(".git")).expect("moved over it");
    assert_eq!(fix.look(), [".worktrees/made/.git"]);
}

/// What the app made is held to what it held then: a name that appears in it later is told.
#[test]
fn a_name_the_app_did_not_make_in_a_folder_it_made_is_told() {
    let fix = Fixture::new();
    fix.begin();
    let top = fix.folder.join("made");
    file(&top.join(".mcp.json"), "{}\n");
    arrived::made_by_the_app(&fix.plane, &top).expect("said");
    file(&top.join("sub/.envrc"), "x\n");
    assert_eq!(fix.look(), ["made/sub/.envrc"]);
}

#[test]
fn a_repository_that_went_away_and_came_back_with_other_hooks_is_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    fs::create_dir_all(clone.join(".git/hooks")).expect("hooks");
    fix.begin();
    let aside = fix.plane.join("aside");
    fs::rename(&clone, &aside).expect("aside");
    file(&aside.join(".git/hooks/pre-commit"), "x\n");
    fs::rename(&aside, &clone).expect("back");
    assert_eq!(fix.look(), ["clone/.git"]);
}

#[test]
fn a_branch_folder_pointed_at_another_git_folder_is_told_and_vouches_for_nothing() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    git(&clone, &["pull", "-q", "--ff-only"]);
    let branch = fix.folder.join("branch");
    git(
        &clone,
        &[
            "worktree",
            "add",
            "-q",
            "-b",
            "lane",
            branch.to_str().expect("a path"),
        ],
    );
    fix.begin();
    let elsewhere = fix.plane.join("y/.git/worktrees/w");
    file(&elsewhere.join("HEAD"), "ref: refs/heads/main\n");
    file(&elsewhere.join("commondir"), "../..\n");
    file(&fix.plane.join("y/.git/HEAD"), "ref: refs/heads/main\n");
    file(
        &branch.join(".git"),
        &format!("gitdir: {}\n", elsewhere.display()),
    );
    file(&branch.join("sub/.envrc"), "x\n");
    assert_eq!(fix.look(), ["branch/.git", "branch/sub/.envrc"]);
}

#[test]
#[cfg(unix)]
fn a_folder_not_read_at_the_start_leaves_what_appears_elsewhere_told() {
    use std::os::unix::fs::PermissionsExt;
    let fix = Fixture::new();
    let shut = fix.folder.join("shut");
    fs::create_dir_all(&shut).expect("a folder");
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o000)).expect("shut");
    fix.begin();
    file(&fix.folder.join("sub/.vscode/tasks.json"), "{}\n");
    let told = fix.look();
    fs::set_permissions(&shut, fs::Permissions::from_mode(0o755)).expect("open");
    assert_eq!(told, ["sub/.vscode"]);
}

#[test]
fn a_repository_past_where_a_look_is_whole_that_is_now_another_is_told() {
    let fix = Fixture::new();
    let many = fix.folder.join("many");
    for at in 0..=arrived::MOST_NAMES {
        file(&many.join(format!("{at:06}/.envrc")), "x");
    }
    let repo = fix.folder.join("aa");
    fs::create_dir_all(&repo).expect("a folder");
    git(&repo, &["init", "-q", "-b", "main"]);
    fix.begin();
    fs::rename(&repo, fix.plane.join("aside")).expect("aside");
    fs::create_dir_all(&repo).expect("a folder");
    git(&repo, &["init", "-q", "-b", "main"]);
    assert_eq!(fix.look(), ["aa/.git"]);
}

#[test]
fn what_was_put_away_and_is_now_another_thing_is_told() {
    let fix = Fixture::new();
    fix.begin();
    let at = fix.folder.join("sub/.vscode");
    file(&at.join("settings.json"), "{}\n");
    fix.look();
    arrived::put_away(&fix.plane, CHAT).expect("put away");
    fs::rename(&at, fix.plane.join("aside")).expect("aside");
    file(&at.join("tasks.json"), "{}\n");
    assert_eq!(fix.look(), ["sub/.vscode"]);
}

#[test]
fn a_git_file_naming_a_submodule_it_is_not_is_told() {
    let fix = Fixture::new();
    let clone = clone_behind(&fix);
    let module = clone.join(".git/modules/sub");
    file(&module.join("HEAD"), "ref: refs/heads/main\n");
    file(
        &module.join("config"),
        "[core]\n\tworktree = ../../../sub\n",
    );
    fix.begin_holding(&[clone.join(".git")]);
    file(
        &fix.folder.join("elsewhere/.git"),
        &format!("gitdir: {}\n", module.display()),
    );
    assert_eq!(fix.look(), ["elsewhere/.git"]);
    file(
        &clone.join("sub/.git"),
        &format!("gitdir: {}\n", module.display()),
    );
    assert_eq!(fix.look(), Vec::<String>::new());
}

#[test]
fn the_notice_names_the_chat_and_each_path_once_and_a_name_cannot_forge_a_line() {
    let fix = Fixture::new();
    fix.begin();
    file(&fix.folder.join("a\nb/.envrc"), "x\n");
    file(&fix.folder.join(".mcp.json"), "{}\n");
    fix.look();
    let words = arrived::told(&fix.plane)[0].words(&fix.plane);
    assert!(words.starts_with("Fix the build: "), "{words}");
    assert!(words.contains("work/.mcp.json"), "{words}");
    assert!(!words.contains('\n'), "{words}");
    assert_eq!(words.matches(".envrc").count(), 1, "{words}");
    assert!(
        words.contains("can run outside the sandbox if you or a tool work in that folder"),
        "{words}"
    );
}

#[test]
fn a_notice_with_more_paths_than_it_shows_counts_the_rest() {
    let fix = Fixture::new();
    fix.begin();
    for at in 0..arrived::MOST_SHOWN + 3 {
        file(&fix.folder.join(format!("{at}/.envrc")), "x\n");
    }
    fix.look();
    let words = arrived::told(&fix.plane)[0].words(&fix.plane);
    assert!(words.contains("and 3 more"), "{words}");
}

/// The record is what decides what is told, so no sandboxed chat writes it: it is under the app's
/// folder of the state, as every harness is compiled to deny.
#[test]
fn the_record_is_in_the_folder_every_harness_denies_a_chat_writing() {
    let fix = Fixture::new();
    assert!(
        arrived::dir(&fix.plane).starts_with(crate::names::state(&fix.plane).join("app")),
        "{}",
        arrived::dir(&fix.plane).display()
    );
}

/// Where a chat's sandbox doesn't refuse a write to a name already there, what the name holds is
/// told when it changes, once, for a file and for what a folder holds. The same bytes written
/// again say nothing.
#[test]
fn a_name_whose_contents_change_is_told_where_the_look_is_asked_to_weigh_them() {
    let at = Fixture::new();
    file(&at.folder.join("sub/.envrc"), "old");
    file(&at.folder.join("sub/.vscode/tasks.json"), "old");
    let watched = Watched {
        contents: true,
        ..at.watched()
    };
    arrived::begin(&at.plane, CHAT, None, &watched).expect("a record");
    assert!(at.look().is_empty());

    file(&at.folder.join("sub/.envrc"), "old");
    file(&at.folder.join("sub/.vscode/tasks.json"), "old");
    assert!(at.look().is_empty(), "the same bytes are the same file");

    file(&at.folder.join("sub/.envrc"), "new");
    assert_eq!(at.look(), ["sub/.envrc"]);
    file(&at.folder.join("sub/.vscode/tasks.json"), "new");
    assert_eq!(at.look(), ["sub/.vscode"]);
    assert!(at.look().is_empty(), "each path once");
}

/// A repository's attributes choose the filters and drivers its config runs, so a new
/// `.git/info/attributes` says a repository is no longer what it was.
#[test]
fn a_repositorys_attributes_changing_is_told() {
    let at = Fixture::new();
    git(&at.folder, &["init", "-q"]);
    at.begin();
    assert!(at.look().is_empty());
    file(&at.folder.join(".git/info/attributes"), "* filter=x");
    assert_eq!(at.look(), [".git"]);
}

/// A chat that writes a `.git` can make a repository vouch for what it likes, so a name whose
/// contents changed is told whatever a remote-tracking branch says of it.
#[test]
fn no_branch_vouches_for_a_name_whose_contents_changed() {
    let at = Fixture::new();
    git(&at.folder, &["init", "-q"]);
    file(&at.folder.join("sub/.envrc"), "old");
    git(&at.folder, &["add", "-A"]);
    git(&at.folder, &["commit", "-q", "-m", "first"]);
    let watched = Watched {
        contents: true,
        ..at.watched()
    };
    arrived::begin(&at.plane, CHAT, None, &watched).expect("a record");
    assert!(at.look().is_empty());

    file(&at.folder.join("sub/.envrc"), "new");
    git(&at.folder, &["add", "-A"]);
    git(&at.folder, &["commit", "-q", "-m", "second"]);
    git(
        &at.folder,
        &["update-ref", "refs/remotes/origin/main", "HEAD"],
    );
    assert!(at.look().contains(&"sub/.envrc".to_owned()));
}

/// Put away, a name stays away only while it holds what it held: changed again, it is told again.
#[test]
fn a_name_put_away_and_changed_again_is_told_again() {
    let at = Fixture::new();
    file(&at.folder.join("sub/.envrc"), "old");
    let watched = Watched {
        contents: true,
        ..at.watched()
    };
    arrived::begin(&at.plane, CHAT, None, &watched).expect("a record");
    file(&at.folder.join("sub/.envrc"), "new");
    assert_eq!(at.look(), ["sub/.envrc"]);
    arrived::put_away(&at.plane, CHAT).expect("put away");
    assert!(at.look().is_empty());
    file(&at.folder.join("sub/.envrc"), "newer");
    assert_eq!(at.look(), ["sub/.envrc"]);
}

/// A chat begun before contents were weighed says nothing of what it holds now, and is told what
/// changes from here on.
#[test]
fn a_chat_begun_before_contents_were_weighed_is_told_from_its_next_look() {
    let at = Fixture::new();
    file(&at.folder.join("sub/.envrc"), "old");
    at.begin();
    let watched = Watched {
        contents: true,
        ..at.watched()
    };
    arrived::begin(&at.plane, CHAT, None, &watched).expect("the same record");
    assert!(at.look().is_empty());
    file(&at.folder.join("sub/.envrc"), "new");
    assert_eq!(at.look(), ["sub/.envrc"]);
}

/// What holds too much to weigh, or a folder in it that can't be read, is said: never taken for
/// unchanged.
#[cfg(unix)]
#[test]
fn a_name_too_big_or_unreadable_to_weigh_is_said() {
    use std::os::unix::fs::PermissionsExt;
    let at = Fixture::new();
    for n in 0..2_001 {
        file(&at.folder.join(format!("big/.vscode/{n}")), "x");
    }
    let locked = at.folder.join("shut/.vscode/locked");
    file(&locked.join("x"), "x");
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o000)).expect("shut");
    let watched = Watched {
        contents: true,
        ..at.watched()
    };
    arrived::begin(&at.plane, CHAT, None, &watched).expect("a record");
    let looked = at.look_of();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o700)).expect("open again");
    assert!(looked.cut_short, "the look says it is incomplete");
    assert!(
        looked
            .unread
            .iter()
            .any(|path| path.ends_with("big/.vscode"))
    );
    assert!(
        looked
            .unread
            .iter()
            .any(|path| path.ends_with("shut/.vscode/locked"))
    );
}

/// A link or a pipe put at a name is neither followed nor waited on.
#[cfg(unix)]
#[test]
fn only_a_regular_file_is_read_and_nothing_waits() {
    let at = Fixture::new();
    let plain = at.folder.join("plain");
    file(&plain, "words");
    let link = at.folder.join("link");
    std::os::unix::fs::symlink(&plain, &link).expect("a link");
    let pipe = at.folder.join("pipe");
    let mut mkfifo = std::process::Command::new("mkfifo");
    mkfifo.arg(&pipe);
    let made = crate::forklock::status(&mut mkfifo).expect("mkfifo runs");
    assert!(made.success());

    assert_eq!(
        super::arrived::read_regular(&plain, 3).as_deref(),
        Some(&b"wor"[..]),
        "and no more than asked"
    );
    assert_eq!(super::arrived::read_regular(&link, 64), None);
    assert_eq!(super::arrived::read_regular(&pipe, 64), None);
}

/// A stand-in for `/proc`: one process, whose mounts are `points`.
fn proc_mounting(fix: &Fixture, points: &[&Path]) -> PathBuf {
    let proc = fix.plane.join("proc");
    let lines: String = points
        .iter()
        .enumerate()
        .map(|(n, point)| {
            let spelled = point.display().to_string().replace(' ', "\\040");
            format!("{n} 1 0:1 / {spelled} rw - tmpfs tmpfs rw\n")
        })
        .collect();
    file(
        &proc.join("4242/mountinfo"),
        &format!("1 0 0:1 / / rw - ext4 x rw\n{lines}"),
    );
    file(&proc.join("self-ish/mountinfo"), "not a process\n");
    proc
}

/// On Linux, Claude Code's sandbox makes an empty placeholder for each name it holds that isn't
/// there, while a command runs. One a sandbox killed outright left, that no running sandbox
/// mounts, is cleared; one a sandbox still mounts, one that holds something, and a name that was
/// there as the chat started are kept.
#[test]
fn a_placeholder_a_killed_sandbox_left_is_cleared_and_one_in_use_is_kept() {
    let fix = Fixture::new();
    let left = fix.folder.join(".envrc");
    let left_folder = fix.folder.join(".vscode");
    let in_use = fix.folder.join(".husky");
    let written = fix.folder.join(".mcp.json");
    let watched = Watched {
        placeholders: vec![
            left.clone(),
            left_folder.clone(),
            in_use.clone(),
            written.clone(),
        ],
        ..fix.watched()
    };
    file(&left, "");
    fs::create_dir_all(&left_folder).expect("a folder");
    file(&in_use, "");
    file(&written, "{}\n");
    let other = fix.folder.join(".bashrc");
    file(&other, "");
    arrived::clear_left(&watched, &proc_mounting(&fix, &[&in_use]));
    assert!(!left.exists(), "an empty file no sandbox mounts goes");
    assert!(!left_folder.exists(), "and an empty folder");
    assert!(in_use.exists(), "a running sandbox still holds it");
    assert!(written.exists(), "it holds something");
    assert!(other.exists(), "it is no placeholder of this chat's");
}

#[test]
fn where_no_process_s_mounts_can_be_read_nothing_is_cleared() {
    let fix = Fixture::new();
    let left = fix.folder.join(".envrc");
    file(&left, "");
    let watched = Watched {
        placeholders: vec![left.clone()],
        ..fix.watched()
    };
    let proc = fix.plane.join("empty-proc");
    fs::create_dir_all(&proc).expect("a folder");
    arrived::clear_left(&watched, &proc);
    arrived::clear_left(&watched, &fix.plane.join("no-proc"));
    assert!(left.exists());
}

#[test]
fn a_mount_point_with_a_space_in_its_path_is_read_as_that_path() {
    let fix = Fixture::new();
    let spaced = fix.folder.join("a b/.envrc");
    file(&spaced, "");
    let watched = Watched {
        placeholders: vec![spaced.clone()],
        ..fix.watched()
    };
    arrived::clear_left(&watched, &proc_mounting(&fix, &[&spaced]));
    assert!(spaced.exists(), "a sandbox holds it");
}

/// A chat started again after a sandbox of its was killed finds the placeholder there: the
/// name is still one to clear, as it wasn't there when the chat first started.
#[test]
fn a_placeholder_is_still_cleared_after_the_chat_starts_again() {
    let fix = Fixture::new();
    let left = fix.folder.join(".envrc");
    let first = Watched {
        placeholders: vec![left.clone()],
        ..fix.watched()
    };
    arrived::begin(&fix.plane, CHAT, None, &first).expect("a record");
    file(&left, "");
    arrived::begin(&fix.plane, CHAT, None, &fix.watched()).expect("started again");
    let proc = proc_mounting(&fix, &[]);
    arrived::clear_left(
        &arrived::watched_of(&fix.plane, CHAT).expect("a record"),
        &proc,
    );
    assert!(!left.exists());
}

#[test]
fn a_notice_says_when_the_look_that_told_it_was_and_put_away_forgets_it() {
    let fix = Fixture::new();
    fix.begin();
    let before = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .expect("after the epoch")
        .as_secs();
    file(&fix.folder.join("moved/.envrc"), "export A=1\n");
    assert_eq!(fix.look(), ["moved/.envrc"]);
    let told = arrived::told(&fix.plane);
    assert!(told[0].at.is_some_and(|at| at >= before), "{told:?}");
    // A look that adds nothing keeps the time of the one that did.
    let at = told[0].at;
    assert_eq!(fix.look(), Vec::<String>::new());
    assert_eq!(arrived::told(&fix.plane)[0].at, at);
    arrived::put_away(&fix.plane, CHAT).expect("put away");
    file(&fix.folder.join("other/.envrc"), "export B=1\n");
    assert_eq!(fix.look(), ["other/.envrc"]);
    assert!(arrived::told(&fix.plane)[0].at.is_some());
}

/// A disk that folds case keeps the dotless i apart from `i`, though its upper case is `I`.
#[test]
fn a_name_the_disk_keeps_apart_from_a_protected_one_is_not_told() {
    let fix = Fixture::new();
    fix.begin();
    file(&fix.folder.join("a/m\u{131}se.toml"), "x\n");
    file(&fix.folder.join("a/mi\u{17f}e.toml"), "x\n");
    assert_eq!(fix.look(), ["a/mi\u{17f}e.toml"]);
}
