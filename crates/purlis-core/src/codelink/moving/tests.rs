// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! A chat's work tree moved to a runner and back with it, against real repositories: a
//! desktop's clone and a runner's repository made for it, each bundle moved as a file.

use std::path::{Path, PathBuf};

use super::super::{Bundled, repo_in};
use super::*;

fn git(dir: &Path, args: &[&str]) -> String {
    let done = crate::testgit::run(dir, args);
    assert!(done.ok(), "git {args:?} failed: {done:?}");
    done.out.trim_end().to_string()
}

fn commit_all(dir: &Path, text: &str) -> String {
    git(dir, &["add", "--all"]);
    git(
        dir,
        &[
            "-c",
            "user.name=Test",
            "-c",
            "user.email=test@example.invalid",
            "-c",
            "commit.gpgsign=false",
            "commit",
            "-q",
            "-m",
            text,
        ],
    );
    git(dir, &["rev-parse", "HEAD"])
}

fn read(dir: &Path, file: &str) -> Option<String> {
    std::fs::read_to_string(dir.join(file)).ok()
}

struct World {
    _dir: tempfile::TempDir,
    top: PathBuf,
    desktop: PathBuf,
    runner: PathBuf,
}

impl World {
    /// A desktop clone on `fix` with uncommitted work: a changed file and a new one.
    fn new() -> World {
        let dir = tempfile::tempdir().unwrap();
        let top = dir.path().canonicalize().unwrap();
        let desktop = top.join("desktop/workspaces/app/web");
        std::fs::create_dir_all(&desktop).unwrap();
        git(&desktop, &["init", "-q", "-b", "main", "."]);
        std::fs::write(desktop.join("README"), "one\n").unwrap();
        commit_all(&desktop, "one");
        git(&desktop, &["checkout", "-q", "-b", "fix"]);
        std::fs::write(desktop.join("fix.txt"), "fixed\n").unwrap();
        commit_all(&desktop, "fix");
        std::fs::write(desktop.join("fix.txt"), "fixed, not yet committed\n").unwrap();
        std::fs::write(desktop.join("new.txt"), "brand new\n").unwrap();
        let project = top.join("runner/projects/01J9PRJCT00000000000000000");
        std::fs::create_dir_all(&project).unwrap();
        let runner = repo_in(&project, "workspaces/app/web").unwrap();
        World {
            _dir: dir,
            top,
            desktop,
            runner,
        }
    }

    fn scratch(&self, name: &str) -> PathBuf {
        let scratch = self.top.join("scratch").join(name);
        std::fs::create_dir_all(&scratch).unwrap();
        scratch
    }

    /// The desktop moves its work tree to the runner, as Move to runner does.
    fn move_to_runner(&self) -> Result<Vec<Ref>, Refused> {
        let work = work_of(&self.desktop, &self.scratch("work"), &[])?;
        let into = self.scratch("to").join("work.bundle");
        let (refs, bundled) = bundle_work(&self.desktop, &work, &[], &into)?;
        let bundle = (bundled == Bundled::Wrote).then_some(into.as_path());
        let held = receive_over(
            &self.runner,
            &self.scratch("runner"),
            bundle,
            &refs,
            &format!("{HEADS}{}", work.branch),
        )?;
        sent(&self.desktop, &work)?;
        Ok(held)
    }

    /// The runner gives its work back and the desktop takes it, as Move here does: what came
    /// that the person is to look at.
    fn move_here(&self) -> Result<Vec<String>, Refused> {
        let into = self.scratch("back").join("work.bundle");
        let (heads, bundled) = give_work(&self.runner, &self.scratch("give"), &[], &into)?;
        let bundle = (bundled == Bundled::Wrote).then_some(into.as_path());
        take_work_back(
            &self.desktop,
            &self.scratch("take"),
            &[],
            "builds",
            bundle,
            &heads,
        )
    }
}

fn status(dir: &Path) -> String {
    git(dir, &["status", "--porcelain", "--untracked-files=all"])
}

#[test]
fn a_move_whose_take_died_before_its_restore_is_checked_out_whole_by_the_next() {
    let world = World::new();
    crate::codelink::a_take_dies_before_its_restore_in_a_test(&world.runner);

    world.move_to_runner().expect_err("the first take dies");
    assert!(
        !crate::testgit::run(&world.runner, &["rev-parse", "--verify", "--quiet", "HEAD"]).ok(),
        "a take that died leaves HEAD unborn"
    );
    assert_eq!(
        read(&world.runner, "new.txt"),
        None,
        "it died before its restore"
    );

    world.move_to_runner().expect("the next move");
    assert_eq!(git(&world.runner, &["branch", "--show-current"]), "fix");
    assert_eq!(
        read(&world.runner, "fix.txt").as_deref(),
        Some("fixed, not yet committed\n")
    );
    assert_eq!(
        read(&world.runner, "new.txt").as_deref(),
        Some("brand new\n")
    );
}

#[test]
fn a_work_tree_moved_to_the_runner_and_back_keeps_its_branch_commits_and_uncommitted_work() {
    let world = World::new();

    world.move_to_runner().expect("the work reaches the runner");
    assert_eq!(git(&world.runner, &["branch", "--show-current"]), "fix");
    assert_eq!(
        read(&world.runner, "fix.txt").as_deref(),
        Some("fixed, not yet committed\n")
    );
    assert_eq!(
        read(&world.runner, "new.txt").as_deref(),
        Some("brand new\n")
    );
    assert_eq!(
        status(&world.runner),
        " M fix.txt\n?? new.txt",
        "what was uncommitted here is uncommitted there"
    );

    // The chat works on the runner: it commits, then leaves new work uncommitted.
    let committed = commit_all(&world.runner, "on the runner");
    std::fs::write(world.runner.join("fix.txt"), "fixed on the runner\n").unwrap();
    std::fs::remove_file(world.runner.join("new.txt")).unwrap();
    std::fs::write(world.runner.join("later.txt"), "later\n").unwrap();

    world.move_here().expect("the work comes back");
    assert_eq!(git(&world.desktop, &["rev-parse", "fix"]), committed);
    assert_eq!(git(&world.desktop, &["branch", "--show-current"]), "fix");
    assert_eq!(
        read(&world.desktop, "fix.txt").as_deref(),
        Some("fixed on the runner\n")
    );
    assert_eq!(read(&world.desktop, "new.txt"), None);
    assert_eq!(
        read(&world.desktop, "later.txt").as_deref(),
        Some("later\n")
    );
    assert_eq!(
        status(&world.desktop),
        " M fix.txt\n D new.txt\n?? later.txt",
        "what was uncommitted there is uncommitted here"
    );
    assert_eq!(
        git(&world.desktop, &["rev-parse", "refs/remotes/builds/fix"]),
        committed
    );
    assert_eq!(
        git(&world.desktop, &["for-each-ref", "refs/purlis/incoming/"]),
        ""
    );

    // And it moves again, onto the runner's work tree as it left it.
    std::fs::write(world.desktop.join("later.txt"), "later, here\n").unwrap();
    world.move_to_runner().expect("the work moves again");
    assert_eq!(
        read(&world.runner, "later.txt").as_deref(),
        Some("later, here\n")
    );
    assert_eq!(git(&world.runner, &["rev-parse", "fix"]), committed);
}

#[test]
fn work_done_here_after_the_chat_moved_is_never_written_over_by_its_work_coming_back() {
    let world = World::new();
    world.move_to_runner().unwrap();
    std::fs::write(world.runner.join("fix.txt"), "the runner's\n").unwrap();
    std::fs::write(world.desktop.join("fix.txt"), "the person's, here\n").unwrap();
    let before = git(&world.desktop, &["rev-parse", "fix"]);

    let back = world.move_here();
    assert!(matches!(back, Err(Refused::NotAllowed(_))), "{back:?}");
    assert_eq!(
        read(&world.desktop, "fix.txt").as_deref(),
        Some("the person's, here\n")
    );
    assert_eq!(git(&world.desktop, &["rev-parse", "fix"]), before);
}

#[test]
fn work_done_on_the_runner_after_it_gave_its_work_is_never_written_over_by_a_move_there() {
    let world = World::new();
    world.move_to_runner().unwrap();
    world.move_here().unwrap();
    std::fs::write(world.runner.join("fix.txt"), "done on the runner since\n").unwrap();

    let moved = world.move_to_runner();
    assert!(matches!(moved, Err(Refused::NotAllowed(_))), "{moved:?}");
    assert_eq!(
        read(&world.runner, "fix.txt").as_deref(),
        Some("done on the runner since\n")
    );
}

/// The runner takes the desktop's work as Move to runner sends it, and its answer never reaches
/// the desktop, which records nothing (#8550).
fn taken_unanswered(world: &World) {
    let work = work_of(&world.desktop, &world.scratch("work"), &[]).unwrap();
    let into = world.scratch("to").join("work.bundle");
    let (refs, bundled) = bundle_work(&world.desktop, &work, &[], &into).unwrap();
    let bundle = (bundled == Bundled::Wrote).then_some(into.as_path());
    receive_over(
        &world.runner,
        &world.scratch("runner"),
        bundle,
        &refs,
        &format!("{HEADS}{}", work.branch),
    )
    .unwrap();
}

/// **A move the runner took, whose answer never came, is made again onto what it took** (#8550,
/// #8679): the runner keeps what it took as agreed, and the desktop records nothing until the
/// runner answers, so the move made again lands on the runner's work tree as the first left it,
/// whether the work here changed since or not, on a runner that held the clone or not.
#[test]
fn a_move_the_runner_took_unanswered_is_made_again_onto_what_it_took() {
    // A runner that held no clone: the first move checks it out fresh.
    let world = World::new();
    taken_unanswered(&world);
    world.move_to_runner().expect("the same work moves again");
    assert_eq!(
        read(&world.runner, "fix.txt").as_deref(),
        Some("fixed, not yet committed\n")
    );

    // A runner that held it: the work moved there and back, then changed here.
    let world = World::new();
    world.move_to_runner().unwrap();
    world.move_here().unwrap();
    std::fs::write(world.desktop.join("new.txt"), "changed here\n").unwrap();
    taken_unanswered(&world);
    std::fs::write(world.desktop.join("new.txt"), "changed here since\n").unwrap();
    world
        .move_to_runner()
        .expect("work changed since moves again");
    assert_eq!(
        read(&world.runner, "new.txt").as_deref(),
        Some("changed here since\n")
    );
}

/// #10463: work coming back whose branch or snapshot names a file or a folder, and no commit, is
/// refused, and nothing here changes.
#[test]
fn work_coming_back_that_names_no_commit_is_refused_and_nothing_moves() {
    let world = World::new();
    let desktop = &world.desktop;
    let tip = git(desktop, &["rev-parse", "fix"]);
    let (refs, files) = (git(desktop, &["for-each-ref"]), status(desktop));

    for what in ["fix:README", "fix^{tree}"] {
        let other = git(desktop, &["rev-parse", what]);
        for (branch, snapshot) in [(&other, &tip), (&tip, &other)] {
            let named = [(HEADS, branch), (SNAPSHOTS, snapshot)].map(|(under, oid)| Ref {
                name: format!("{under}fix"),
                oid: oid.clone(),
            });
            let scratch = world.scratch("take");
            let refused = take_work_back(desktop, &scratch, &[], "builds", None, &named);
            assert!(
                matches!(&refused, Err(Refused::MissingBase { oids, .. }) if *oids == [other.clone()]),
                "{what}: {refused:?}"
            );
            assert_eq!(git(desktop, &["for-each-ref"]), refs);
            assert_eq!(status(desktop), files);
        }
    }
}

/// #10490: work coming back in a bundle that itself carries another branch at a file is refused,
/// though the branch and the work beside it are whole, and nothing here changes.
#[test]
fn work_coming_back_whose_bundle_carries_a_branch_at_no_commit_is_refused_and_nothing_moves() {
    let world = World::new();
    world.move_to_runner().unwrap();
    let (desktop, runner) = (&world.desktop, &world.runner);
    let into = world.scratch("back").join("work.bundle");
    let (mut heads, _) = give_work(runner, &world.scratch("give"), &[], &into).unwrap();
    // A branch's file written by hand: git makes none at a file, and bundles one it finds.
    let other = git(runner, &["rev-parse", "fix:README"]);
    std::fs::write(runner.join(".git/refs/heads/odd"), format!("{other}\n")).unwrap();
    heads.push(Ref {
        name: format!("{HEADS}odd"),
        oid: other,
    });
    let mut args = vec!["bundle", "create", "-q", into.to_str().unwrap()];
    args.extend(heads.iter().map(|one| one.name.as_str()));
    git(runner, &args);
    let (refs, files) = (git(desktop, &["for-each-ref"]), status(desktop));

    let scratch = world.scratch("take");
    let refused = take_work_back(desktop, &scratch, &[], "builds", Some(&into), &heads);

    assert!(
        matches!(&refused, Err(Refused::NotAllowed(why)) if why.contains("refs/heads/odd")),
        "{refused:?}"
    );
    assert_eq!(git(desktop, &["for-each-ref"]), refs);
    assert_eq!(status(desktop), files);
}

/// #10463: a move whose branch names a commit a refused send left behind without its history moves
/// nothing, whether it brought no bundle or one that carries the work alone.
#[test]
fn a_move_onto_a_commit_whose_history_is_not_there_is_refused_and_nothing_moves() {
    use super::super::{Cut, bundle_branch_cut, receive};
    let world = World::new();
    let tip = git(&world.desktop, &["rev-parse", "fix"]);
    let scratch = world.scratch("cut");
    let cut = scratch.join("cut.bundle");
    let desktop = &world.desktop;
    let sent = bundle_branch_cut(desktop, None, "fix", &[], &cut, &scratch, Cut::Tips).unwrap();
    receive(&world.runner, Some(&cut), &sent.refs, None).expect_err("its cut is not named");
    git(&world.runner, &["cat-file", "-e", &tip]);

    // Work that brings nothing the tip stands on: `main` would, and the move would be right to go.
    let identity = ["-c", "user.name=Test", "-c", "user.email=test"];
    let alone = ["commit-tree", "-m", "alone", "main^{tree}"];
    let alone = git(&world.desktop, &[&identity[..], &alone[..]].concat());
    let snapshot = format!("{SNAPSHOTS}fix");
    git(&world.desktop, &["update-ref", &snapshot, &alone]);
    let work = scratch.join("work.bundle");
    let into = work.to_str().unwrap();
    git(&world.desktop, &["bundle", "create", "-q", into, &snapshot]);

    for (bundle, work) in [(None, &tip), (Some(work.as_path()), &alone)] {
        let named =
            [(format!("{HEADS}fix"), &tip), (snapshot.clone(), work)].map(|(name, oid)| Ref {
                name,
                oid: oid.clone(),
            });
        let scratch = world.scratch("runner");
        let refused = receive_over(&world.runner, &scratch, bundle, &named, "refs/heads/fix");
        assert!(
            matches!(&refused, Err(Refused::MissingBase { oids, .. }) if oids.contains(&tip)),
            "{refused:?}"
        );
        assert_eq!(git(&world.runner, &["for-each-ref"]), "");
    }
}

#[test]
fn a_clone_no_move_left_is_taken_over_only_with_nothing_uncommitted_and_nothing_lost() {
    // A runner's clean work tree on a commit the desktop has is taken over.
    let world = World::new();
    let base = git(&world.desktop, &["rev-parse", "HEAD"]);
    std::fs::create_dir_all(&world.runner).unwrap();
    git(&world.runner, &["init", "-q", "-b", "fix", "."]);
    let from = world.desktop.to_str().unwrap().to_owned();
    git(
        &world.runner,
        &[
            "fetch",
            "-q",
            "--update-head-ok",
            &from,
            &format!("{base}:refs/heads/fix"),
        ],
    );
    git(&world.runner, &["reset", "-q", "--hard", "fix"]);
    world
        .move_to_runner()
        .expect("a clean work tree with nothing the desktop lacks is taken over");
    assert_eq!(
        read(&world.runner, "new.txt").as_deref(),
        Some("brand new\n")
    );

    // One with uncommitted work of its own is not.
    let other = World::new();
    std::fs::create_dir_all(&other.runner).unwrap();
    git(&other.runner, &["init", "-q", "-b", "fix", "."]);
    std::fs::write(other.runner.join("mine.txt"), "mine\n").unwrap();
    commit_all(&other.runner, "the runner's own");
    std::fs::write(other.runner.join("mine.txt"), "still mine\n").unwrap();
    let moved = other.move_to_runner();
    assert!(matches!(moved, Err(Refused::NotAllowed(_))), "{moved:?}");
    assert_eq!(
        read(&other.runner, "mine.txt").as_deref(),
        Some("still mine\n")
    );
}

#[test]
fn a_move_carries_one_branch_and_its_work_and_nothing_else() {
    let world = World::new();
    let work = work_of(&world.desktop, &world.scratch("w"), &[]).unwrap();
    let into = world.scratch("to").join("work.bundle");
    let (mut refs, _) = bundle_work(&world.desktop, &work, &[], &into).unwrap();
    refs.push(Ref {
        name: "refs/heads/main".into(),
        oid: git(&world.desktop, &["rev-parse", "main"]),
    });
    let moved = receive_over(
        &world.runner,
        &world.scratch("r"),
        Some(&into),
        &refs,
        "refs/heads/fix",
    );
    assert!(matches!(moved, Err(Refused::NotAllowed(_))), "{moved:?}");
}

/// Every file mise reads a project's tools from is one to look at (#10270).
#[test]
fn a_file_that_declares_a_projects_tools_is_one_a_local_tool_runs() {
    let configs = crate::sandbox::MISE_CONFIGS.map(|config| config.replace('*', "Production"));
    for path in configs {
        assert!(runs_here(&format!("web/{path}")), "{path}");
    }
}

#[test]
fn work_coming_back_names_what_a_local_tool_runs_and_every_link() {
    let world = World::new();
    world.move_to_runner().unwrap();
    std::fs::create_dir_all(world.runner.join(".claude")).unwrap();
    std::fs::write(world.runner.join(".claude/settings.json"), "{}\n").unwrap();
    std::fs::write(world.runner.join(".envrc"), "export A=1\n").unwrap();
    std::fs::write(world.runner.join("package.json"), "{\"scripts\":{}}\n").unwrap();
    std::fs::write(world.runner.join("src.rs"), "fn main() {}\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc", world.runner.join("outside")).unwrap();

    let mut watch = world.move_here().unwrap();
    watch.sort();
    let mut wanted = vec![".claude/settings.json", ".envrc", "package.json"];
    if cfg!(unix) {
        wanted.push("outside");
    }
    wanted.sort_unstable();
    assert_eq!(watch, wanted, "named, and src.rs not");
}

#[cfg(unix)]
#[test]
fn a_link_in_the_runners_work_never_writes_outside_the_clone() {
    let world = World::new();
    let outside = world.top.join("outside");
    std::fs::create_dir_all(&outside).unwrap();
    world.move_to_runner().unwrap();
    // First the runner's work brings links: one to /etc, one to a folder outside the clone.
    std::os::unix::fs::symlink("/etc", world.runner.join("x")).unwrap();
    std::os::unix::fs::symlink(&outside, world.runner.join("y")).unwrap();
    world.move_here().unwrap();
    world.move_to_runner().unwrap();
    // Then the links become folders, with files named as if through them.
    for link in ["x", "y"] {
        std::fs::remove_file(world.runner.join(link)).unwrap();
        std::fs::create_dir_all(world.runner.join(link)).unwrap();
    }
    std::fs::write(world.runner.join("x/passwd"), "planted\n").unwrap();
    std::fs::write(world.runner.join("y/planted"), "planted\n").unwrap();

    let _ = world.move_here();
    assert_eq!(
        std::fs::read_dir(&outside).unwrap().count(),
        0,
        "nothing was written through the link"
    );
    assert!(
        std::fs::read_to_string("/etc/passwd").map_or(true, |text| !text.contains("planted")),
        "nothing reached /etc"
    );
}

#[test]
fn runs_here_names_what_a_local_tool_runs_or_reads_as_its_settings() {
    for path in [
        ".envrc",
        ".mcp.json",
        ".claude/settings.json",
        "web/.vscode/tasks.json",
        "package.json",
        "web/package.json",
        "Makefile",
        ".husky/pre-commit",
        "build.rs",
        ".cargo/config.toml",
        "rust-toolchain.toml",
        "crates/core/Cargo.toml",
        ".yarnrc.yml",
        ".github/workflows/ci.yml",
        ".gitattributes",
        "pyproject.toml",
        "gradlew",
    ] {
        assert!(runs_here(path), "{path}");
    }
    for path in [
        "src/main.rs",
        "README.md",
        "docs/claude-notes.md",
        "packages.txt",
    ] {
        assert!(!runs_here(path), "{path}");
    }
}

/// **A harness's instruction files** are read here as instructions, at the top of a clone and
/// in any folder of it, so they are named as what a tool here reads (#3990). A disk here may
/// not tell `claude.md` from `CLAUDE.md`, so neither is told apart.
#[test]
fn runs_here_names_the_harnesses_instruction_files_in_any_folder() {
    for path in [
        "CLAUDE.md",
        "docs/claude.md",
        "CLAUDE.local.md",
        "web/AGENTS.md",
        "AGENTS.override.md",
        "GEMINI.md",
        ".github/copilot-instructions.md",
        ".github/instructions/rust.instructions.md",
        ".cursorrules",
        ".windsurfrules",
        ".clinerules",
        ".clinerules/style.md",
        ".opencode/plugin/run.ts",
        "opencode.jsonc",
        ".github/prompts/review.prompt.md",
        ".github/agents/fix.md",
        ".agents/skills/a/SKILL.md",
        ".windsurf/rules/a.md",
        "QWEN.md",
        ".qwen/settings.json",
        "CRUSH.md",
        ".rules",
        ".goosehints",
        ".aider.conf.yml",
    ] {
        assert!(runs_here(path), "{path}");
    }
    for path in [
        "docs/copilot-instructions.md",
        "agents.txt",
        "docs/instructions/a.md",
    ] {
        assert!(!runs_here(path), "{path}");
    }
}

/// A clone made here while its chat ran on the runner is on this side only (#3454): Move here
/// takes nothing of it and leaves it as it is, rather than refusing the move, and the next move
/// to the runner carries it there whole.
#[test]
fn a_clone_only_here_stays_as_it_is_at_a_move_here_and_reaches_the_runner_at_the_next_move() {
    let world = World::new();
    let before = status(&world.desktop);
    let head = git(&world.desktop, &["rev-parse", "HEAD"]);

    let into = world.scratch("back").join("work.bundle");
    let (heads, bundled) = give_work(&world.runner, &world.scratch("give"), &[], &into)
        .expect("a runner with no copy says it has none");
    assert!(heads.is_empty(), "{heads:?}");
    assert_eq!(bundled, Bundled::Nothing);

    assert_eq!(
        world.move_here().expect("the move is not refused"),
        Vec::<String>::new()
    );
    assert_eq!(status(&world.desktop), before, "its work tree is as it was");
    assert_eq!(git(&world.desktop, &["rev-parse", "HEAD"]), head);

    world
        .move_to_runner()
        .expect("it reaches the runner at the next move");
    assert_eq!(
        read(&world.runner, "new.txt").as_deref(),
        Some("brand new\n")
    );
}

/// A runner holding a clone this machine has none of: `World`'s desktop clone moved there, and
/// the desktop's copy removed, as if the runner chat had cloned it (#3811). Answers where the
/// desktop's clone would be.
fn a_clone_made_on_the_runner(world: &World) -> PathBuf {
    world.move_to_runner().unwrap();
    std::fs::remove_dir_all(&world.desktop).unwrap();
    world.desktop.clone()
}

/// The runner gives its work and the desktop makes the clone fresh from it, as Move here does
/// for a clone the runner chat made (#3811).
fn come_back_fresh(world: &World) -> Result<Vec<String>, Refused> {
    let into = world.scratch("fresh").join("work.bundle");
    let (heads, bundled) = give_work(&world.runner, &world.scratch("givefresh"), &[], &into)?;
    let bundle = (bundled == Bundled::Wrote).then_some(into.as_path());
    take_work_fresh(&world.desktop, "builds", bundle, &heads)
}

/// A clone the runner chat made comes back with Move here (#3811): made here fresh, on its
/// branch, with its commits and its uncommitted work, the runner's branches kept as a fetch
/// keeps them, and the next move to the runner taking its work tree over.
#[test]
fn a_clone_the_runner_made_comes_back_fresh_with_its_branch_commits_and_uncommitted_work() {
    let world = World::new();
    let here = a_clone_made_on_the_runner(&world);
    let committed = commit_all(&world.runner, "on the runner");
    std::fs::write(world.runner.join("fix.txt"), "fixed on the runner\n").unwrap();
    std::fs::write(world.runner.join("later.txt"), "later\n").unwrap();

    let watch = come_back_fresh(&world).expect("the clone comes back");
    assert_eq!(watch, Vec::<String>::new(), "nothing a tool here runs came");
    assert_eq!(git(&here, &["branch", "--show-current"]), "fix");
    assert_eq!(git(&here, &["rev-parse", "fix"]), committed);
    assert_eq!(
        read(&here, "fix.txt").as_deref(),
        Some("fixed on the runner\n")
    );
    assert_eq!(
        status(&here),
        " M fix.txt\n?? later.txt",
        "what was uncommitted there is uncommitted here"
    );
    assert_eq!(
        git(&here, &["rev-parse", "refs/remotes/builds/fix"]),
        committed
    );
    assert_eq!(git(&here, &["for-each-ref", "refs/purlis/incoming/"]), "");
    assert_eq!(
        git(&here, &["remote"]),
        "",
        "no remote of the runner's comes"
    );

    std::fs::write(here.join("later.txt"), "later, here\n").unwrap();
    world.move_to_runner().expect("the work moves again");
    assert_eq!(
        read(&world.runner, "later.txt").as_deref(),
        Some("later, here\n")
    );
}

/// What came back in a fresh clone that a tool here runs or reads, and every link, is named
/// (the person's ruling of 2026-10-27), as for a clone that was here.
#[test]
fn a_clone_the_runner_made_names_what_a_local_tool_runs_and_every_link() {
    let world = World::new();
    a_clone_made_on_the_runner(&world);
    std::fs::write(world.runner.join(".envrc"), "export A=1\n").unwrap();
    std::fs::create_dir_all(world.runner.join(".vscode")).unwrap();
    std::fs::write(world.runner.join(".vscode/tasks.json"), "{}\n").unwrap();
    commit_all(&world.runner, "settings");
    std::fs::write(world.runner.join("Makefile"), "all:\n").unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc", world.runner.join("outside")).unwrap();

    let mut watch = come_back_fresh(&world).unwrap();
    watch.sort();
    let mut wanted = vec![".envrc", ".vscode/tasks.json", "Makefile"];
    if cfg!(unix) {
        wanted.push("outside");
    }
    wanted.sort_unstable();
    assert_eq!(
        watch, wanted,
        "committed and uncommitted alike, and README not"
    );
}

/// **A clone made fresh lands in `repos/`, made for it** (#5534): where the workspace has no
/// `repos/` yet, the clone makes it, and one that does not come takes away the `repos/` it made.
#[test]
fn a_clone_the_runner_made_lands_in_repos_and_one_that_does_not_come_leaves_no_repos() {
    let world = World::new();
    a_clone_made_on_the_runner(&world);
    let workspace = world.desktop.parent().unwrap().to_path_buf();
    let here = workspace.join("repos/web");
    let into = world.scratch("inrepos").join("work.bundle");
    let (heads, _) = give_work(&world.runner, &world.scratch("giveinrepos"), &[], &into).unwrap();

    let missing = "1".repeat(40);
    let refused = take_work_fresh(
        &here,
        "builds",
        None,
        &[
            Ref {
                name: "refs/heads/fix".into(),
                oid: missing.clone(),
            },
            Ref {
                name: "refs/purlis/snapshots/fix".into(),
                oid: missing,
            },
        ],
    );
    assert!(refused.is_err(), "{refused:?}");
    assert!(
        !workspace.join("repos").exists(),
        "no repos/ is left by a clone that did not come"
    );

    take_work_fresh(&here, "builds", Some(&into), &heads).expect("the clone comes back");
    assert_eq!(git(&here, &["branch", "--show-current"]), "fix");
    assert!(!world.desktop.exists(), "nothing is made at the old place");
}

/// A fresh clone is made only where nothing is: a folder here of that name is never written
/// into, and a refused one leaves nothing behind.
#[test]
fn a_clone_the_runner_made_is_never_made_over_a_folder_here() {
    let world = World::new();
    let here = a_clone_made_on_the_runner(&world);
    std::fs::create_dir_all(&here).unwrap();
    std::fs::write(here.join("mine.txt"), "mine\n").unwrap();

    let came = come_back_fresh(&world);
    assert!(matches!(came, Err(Refused::NotAllowed(_))), "{came:?}");
    assert_eq!(read(&here, "mine.txt").as_deref(), Some("mine\n"));
    assert!(!here.join(".git").exists());

    // Nor at a name the workspace keeps for its own, whatever the runner's work.
    let into = world.scratch("own").join("work.bundle");
    let (heads, _) = give_work(&world.runner, &world.scratch("giveown"), &[], &into).unwrap();
    let own = here.with_file_name("memory");
    let refused = take_work_fresh(&own, "builds", Some(&into), &heads);
    assert!(
        matches!(refused, Err(Refused::NotAllowed(_))),
        "{refused:?}"
    );
    assert!(
        !own.exists(),
        "no memory folder is made from the runner's work"
    );

    // And where the runner's work does not come, no folder is left: here, commits nothing
    // carried.
    std::fs::remove_dir_all(&here).unwrap();
    let missing = "1".repeat(40);
    let refused = take_work_fresh(
        &here,
        "builds",
        None,
        &[
            Ref {
                name: "refs/heads/fix".into(),
                oid: missing.clone(),
            },
            Ref {
                name: "refs/purlis/snapshots/fix".into(),
                oid: missing,
            },
        ],
    );
    assert!(
        matches!(refused, Err(Refused::MissingBase { .. })),
        "{refused:?}"
    );
    assert!(
        !here.exists(),
        "nothing is left of a clone that did not come"
    );
}

/// The index a move that does not finish puts back is as old as the one it kept, so git still
/// reads again a file written in that index's own tick ("racy git"). The file is changed at the
/// same size in that tick, and the copy kept of the index is given a time of its own, as
/// `std::fs::copy` gives one on Linux (macOS's clones the file, time and all). The tick is put
/// seconds back, and ctime is not trusted, because a test cannot set it.
#[test]
fn a_file_written_in_the_indexs_own_tick_at_the_same_size_is_changed_after_a_move_puts_the_index_back()
 {
    let world = World::new();
    let repo = &world.desktop;
    git(repo, &["config", "core.trustctime", "false"]);
    let index = PathBuf::from(git(
        repo,
        &["rev-parse", "--path-format=absolute", "--git-path", "index"],
    ));
    let tick = std::time::SystemTime::now() - std::time::Duration::from_secs(10);
    let written_at = |path: &Path, when: std::time::SystemTime| {
        std::fs::File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_modified(when)
            .unwrap();
    };
    // The index holds README as written at the tick, and is itself newer, so nothing is racy.
    written_at(&repo.join("README"), tick);
    git(repo, &["update-index", "-q", "--refresh"]);
    // README changed at the same size, in the tick the index was written in.
    std::fs::write(repo.join("README"), "two\n").unwrap();
    written_at(&repo.join("README"), tick);
    written_at(&index, tick);
    let scratch = world.scratch("move");

    let kept = IndexKept::of(repo, &scratch).unwrap();
    written_at(&scratch.join("index.kept"), std::time::SystemTime::now());
    git(repo, &["read-tree", "HEAD"]);
    kept.put_back();

    assert_eq!(
        git(repo, &["diff", "--name-only", "--", "README"]),
        "README"
    );
}

/// A name is read by the one fold of a name (`crate::casefold`), which keeps apart what the disk does.
#[test]
fn runs_here_folds_a_name_as_the_disk_does() {
    for path in ["web/mi\u{17f}e.toml", "web/ma\u{212a}efile", ".VSCODE/x"] {
        assert!(runs_here(path), "{path}");
    }
    assert!(!runs_here("web/m\u{131}se.toml"));
}
