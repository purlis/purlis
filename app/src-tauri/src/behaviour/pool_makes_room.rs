// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner makes room before a send of code or a start, and says what holds its disk where it
//! cannot** (#10752, D-DISK-8), on a real Docker pool whose disk is filled. An ended chat's build
//! outputs go for a start and for a send that would not fit; with none left the next start is
//! refused, before its code goes; and nothing of the person's work goes with any of it.
//!
//! The disk is still the engine's, so it is not run until its runner has a small one of its own.

use super::*;

const WORKSPACE: &str = "app";
const CLONE: &str = "web";
const TASK: &str = "fix-login-1a2b";

/// What the chat's program does: says it is there, and waits.
const PROGRAM: &str = "#!/bin/sh\n\
    [ \"$1\" = login ] && [ \"$2\" = status ] && exit 0\n\
    for word in \"$@\"; do [ \"$word\" = --version ] && { echo 'codex-cli 0.147.0'; exit 0; }; done\n\
    echo 'HERE.'\n\
    read line\n";

/// What is left free once the disk is filled: enough for the runner's host, not for the send.
const LEFT_MIB: u64 = 96;
/// The code of the send that does not fit.
const CODE_MIB: usize = 160;

/// Where the runner keeps the project's branch folders and the profiles, and its filler.
const PLACES: &str = "set -eu; data=\"$HOME/.local/share/purlis\"; \
    tree=$(find \"$data/projects\" -type d -path '*/.worktrees/*' -name fix-login-1a2b | head -n 1); \
    test -n \"$tree\"; filler=\"$HOME/.room-filler\"; ";

fn git(dir: &Path, args: &[&str]) -> String {
    let done =
        purlis_core::worktree::git::run(dir, args, Duration::from_secs(120)).expect("git runs");
    assert!(done.ok(), "git {args:?} failed: {}", done.err);
    done.line().to_owned()
}

/// The runner, and its filler taken off it however the test ends.
struct Filled<'a>(&'a Target);

impl Filled<'_> {
    fn prints(&self, script: &str) -> String {
        self.0
            .runner
            .as_ref()
            .expect("a runner's target")
            .prints(&format!("{PLACES}{script}"))
            .trim()
            .to_owned()
    }

    /// The runner's disk, filled to [`LEFT_MIB`]: with an ended chat's build outputs a GB larger
    /// than the floor, where `built`, and the rest with a file that is nobody's build output.
    fn fills(&self, built: bool) {
        let outputs = if built {
            "size=$(df -Pk \"$HOME\" | awk 'NR==2 {print $2}'); \
             floor=$((size / 10)); [ $floor -gt 15000000 ] && floor=15000000; \
             echo \"disk: $size KiB, $(df -Pk \"$HOME\" | awk 'NR==2 {print $4}') free\" >&2; \
             mkdir -p \"$tree/target/debug\"; \
             fallocate -l $(( (floor + 1000000) * 1024 )) \"$tree/target/debug/made\"; "
        } else {
            ""
        };
        self.prints(&format!(
            "rm -f \"$filler\"; {outputs}\
             free=$(df -Pk \"$HOME\" | awk 'NR==2 {{print $4}}'); \
             fallocate -l $(( (free - {LEFT_MIB} * 1024) * 1024 )) \"$filler\""
        ));
    }

    /// Whether the build outputs are there.
    fn has_outputs(&self) -> bool {
        self.prints("if [ -e \"$tree/target\" ]; then echo yes; else echo no; fi") == "yes"
    }

    /// What is the person's on the runner: the task's branch and commit, its uncommitted file, a
    /// conversation and a sign-in.
    fn work(&self) -> String {
        self.prints(
            "cd \"$tree\"; git rev-parse HEAD; git branch --show-current; cat notes.md; \
             find \"$data/profiles\" -name 'kept-*' -type f | sort | xargs cat",
        )
    }
}

impl Drop for Filled<'_> {
    fn drop(&mut self) {
        // Never a panic of its own while the test's goes.
        let runner = self.0.runner.as_ref();
        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            runner.map(|runner| runner.prints("rm -f \"$HOME/.room-filler\""))
        }));
    }
}

/// Run by the parity job, which names a runner image; elsewhere it runs nothing.
#[test]
#[ignore = "it fills the engine's own disk: to be given a small home volume first (#10752)"]
fn in_a_docker_pool() {
    let Ok(image) = std::env::var(DOCKER_POOL_IMAGE) else {
        assert!(
            std::env::var_os(PARITY).is_none(),
            "{PARITY} is set and {DOCKER_POOL_IMAGE} names no runner image: the parity job built none"
        );
        return;
    };
    let docker = purlis_core::dockerpool::Docker::at(
        std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()),
    );
    let (target, _machine, pool) = a_window_on_a_pool_of(&image, docker);

    // The person's clone, which builds with Cargo, and the branch folder of a task.
    let clone = target.root.join("workspaces").join(WORKSPACE).join(CLONE);
    std::fs::create_dir_all(&clone).expect("its clone");
    git(&clone, &["init", "-q", "-b", "main"]);
    git(&clone, &["config", "user.name", "Person"]);
    git(&clone, &["config", "user.email", "person@example.invalid"]);
    git(&clone, &["config", "commit.gpgsign", "false"]);
    std::fs::write(clone.join(".gitignore"), "target/\n").expect("written");
    std::fs::write(clone.join("Cargo.toml"), "[workspace]\n").expect("written");
    git(&clone, &["add", "."]);
    git(&clone, &["commit", "-q", "-m", "it builds"]);
    let tree = target
        .root
        .join("workspaces")
        .join(WORKSPACE)
        .join(".worktrees")
        .join(CLONE)
        .join(TASK);
    std::fs::create_dir_all(tree.parent().expect("a parent")).expect("its folder");
    let at = tree.display().to_string();
    git(&clone, &["worktree", "add", "-q", "-b", TASK, &at]);
    let bin = tempfile::tempdir().expect("a folder for the harness");
    let program = stand_in::program(bin.path(), "codex", PROGRAM);
    a_profile_of(&target, "codex", "work", &program);

    let start = |folder: Option<PathBuf>| {
        target
            .sessions
            .open_named(
                None,
                &crate::host::Named {
                    workspace: Some(WORKSPACE.to_owned()),
                    folder,
                    ..named("the task", false)
                },
                purlis_core::sandbox::plan::Hearing::default(),
                &|_| {},
            )
            .map(|begun| begun.number)
    };
    let runs_and_ends = |number: u32| {
        Pane::on(&target, number).shows("HERE.");
        target.sessions.close(number).expect("it closes");
    };

    // The task's chat ran and ended, and left its work.
    runs_and_ends(start(Some(tree)).expect("the task starts on the runner"));
    let runner = Filled(&target);
    runner.prints(
        "echo 'nobody committed it' > \"$tree/notes.md\"; \
         profile=$(find \"$data/profiles\" -mindepth 1 -maxdepth 1 -type d | head -n 1); \
         test -n \"$profile\"; mkdir -p \"$profile/config/sessions\"; \
         echo 'a conversation' > \"$profile/config/sessions/kept-chat.jsonl\"; \
         echo 'a sign-in' > \"$profile/config/kept-sign-in.json\"",
    );
    let work = runner.work();
    for of_theirs in [TASK, "nobody committed it", "a conversation", "a sign-in"] {
        assert!(work.contains(of_theirs), "{work}");
    }

    // A start on a disk below its floor, full of what the ended chat built.
    runner.fills(true);
    runs_and_ends(start(None).unwrap_or_else(|why| panic!("room is made for the start: {why}")));
    assert!(!runner.has_outputs(), "the build outputs made the room");
    assert_eq!(runner.work(), work, "and nothing of the person's work went");

    // A send that does not fit: the clone's next commit is larger than what is free.
    let adds_code = |name: &str| {
        std::fs::write(
            clone.join(name),
            pool_journey::data(name.len(), CODE_MIB << 20),
        )
        .expect("the code is written");
        git(&clone, &["add", name]);
        git(&clone, &["commit", "-q", "-m", name]);
        git(&clone, &["rev-parse", "HEAD"])
    };
    let on_the_runner = |oid: &str| {
        runner.prints(&format!(
            "if git -C \"$tree\" cat-file -e {oid} 2>/dev/null; then echo yes; else echo no; fi"
        )) == "yes"
    };
    let sent = adds_code("large.bin");
    runner.fills(true);
    runs_and_ends(start(None).unwrap_or_else(|why| panic!("room is made for the send: {why}")));
    assert!(on_the_runner(&sent), "the send went through");
    assert!(!runner.has_outputs());
    assert_eq!(runner.work(), work);
    assert!(purlis_core::poolroom::found_now().is_empty());

    // Nothing is left to clear: refused before the code goes, saying what holds the disk.
    let not_sent = adds_code("larger.bin");
    runner.fills(false);
    let refused = start(None).expect_err("there is no room to be made");
    let said = format!("No room on {pool}: ");
    assert!(refused.contains(&said), "{refused}");
    assert!(
        refused.contains(" hold "),
        "it names the holders: {refused}"
    );
    let notices = purlis_core::poolroom::found_now();
    assert_eq!(notices.len(), 1, "{notices:?}");
    assert!(notices[0].said.starts_with(&said), "{notices:?}");
    assert!(!on_the_runner(&not_sent), "nothing of the send went");
    assert_eq!(runner.work(), work);

    // With room again it starts, and the Notice goes.
    runner.prints("rm -f \"$filler\"");
    runs_and_ends(start(None).expect("it starts with room again"));
    assert!(purlis_core::poolroom::found_now().is_empty());
}
