// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **A runner makes room before a send of code or a start, and says what holds its disk where it
//! cannot** (#10752, D-DISK-8), on a real Docker pool whose small disk is filled. An ended chat's
//! build outputs go for a start and for a send that would not fit; with none left the next start is
//! refused, before its code goes; and nothing of the person's work goes with any of it.
//!
//! **No engine's own disk is ever filled.** The pool is on the other machine the remote parity job
//! serves, a `docker:dind` container the job throws away, and the runner's home is a disk of
//! [`DISK_MIB`] there: purlis makes its home volume as it always does, with no options, and
//! [`THROUGH`] mounts a `tmpfs` of that size over the volume's folder before the container starts.
//! Nothing is written to fill it before the runner itself says that its home is that small.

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

/// The runner's disk, whose floor is a tenth of it.
const DISK_MIB: u64 = 2048;
/// What is left free once the disk is filled: enough for the runner's host, not for the send.
const LEFT_MIB: u64 = 12;
/// The code of the send that does not fit: small, as the link to that machine is slow and lossy.
const CODE_MIB: usize = 20;

/// The variable naming the other machine's container, on this machine's own Docker.
const DIND: &str = "REMOTE_DOCKER_TEST_DIND";
/// Where that machine's engine keeps volume `$1`.
const VOLUME_AT: &str = "at=/var/lib/docker/volumes/$1/_data";

/// **`docker`, with a small disk mounted for a runner's home before its container is made**: every
/// command and every answer passes through unchanged. The volume is made by name first, as
/// `docker run` would. Where its folder is not in [`DIND`], the pool's engine is another one, and
/// the run fails with nothing mounted.
const THROUGH: &str = r#"#!/bin/sh
set -eu
if [ "${1-}" = run ]; then
  for word in "$@"; do
    case $word in
      type=volume,source=*-home,target=*)
        volume=${word#type=volume,source=}
        volume=${volume%%,*}
        '@docker@' volume create "$volume" >/dev/null
        /usr/bin/env -u DOCKER_HOST -u CONTAINER_HOST -u DOCKER_CONTEXT -u DOCKER_CONFIG \
          '@docker@' exec '@dind@' sh -c '@at@
            test -d "$at" || { echo "volume $1 is not on this machine" >&2; exit 1; }
            grep -q " $at tmpfs " /proc/mounts || mount -t tmpfs -o size=@size@m,mode=0755 tmpfs "$at"' \
          sh "$volume" >/dev/null
        ;;
    esac
  done
fi
exec '@docker@' "$@"
"#;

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

/// This machine's `docker`, by its path: the wrapper is run with a `PATH` of its own.
fn docker_here() -> PathBuf {
    let named =
        PathBuf::from(std::env::var_os("DOCKER_POOL_TEST_DOCKER").unwrap_or("docker".into()));
    if named.is_absolute() {
        return named;
    }
    std::env::split_paths(&std::env::var_os("PATH").expect("a PATH"))
        .map(|folder| folder.join(&named))
        .find(|at| at.is_file())
        .expect("docker is on the PATH")
}

/// The small disk, taken off the other machine as the test ends, before its volume is removed.
struct Mounted {
    docker: PathBuf,
    dind: String,
    volume: String,
}

impl Drop for Mounted {
    fn drop(&mut self) {
        let script = format!("{VOLUME_AT}; umount \"$at\"");
        let ran = purlis_core::forklock::output(
            std::process::Command::new(&self.docker)
                .args(["exec", &self.dind, "sh", "-c", &script, "sh"])
                .arg(&self.volume),
        );
        if !ran.as_ref().is_ok_and(|out| out.status.success()) {
            tracing::warn!("the runner's small disk was not unmounted: {ran:?}");
        }
    }
}

/// The runner, on its small disk.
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

    /// The size of the disk its home is on, in KiB, as the runner reads it.
    fn disk_kib(&self) -> u64 {
        let said = self
            .0
            .runner
            .as_ref()
            .expect("a runner's target")
            .prints("df -Pk \"$HOME\" | awk 'NR==2 {print $2}'");
        said.trim().parse().expect("a size")
    }

    /// The runner's disk, filled to [`LEFT_MIB`]: with an ended chat's build outputs 300 MB larger
    /// than the floor, where `built`, and the rest with a file that is nobody's build output.
    fn fills(&self, built: bool) {
        let outputs = if built {
            "size=$(df -Pk \"$HOME\" | awk 'NR==2 {print $2}'); \
             floor=$((size / 10)); \
             mkdir -p \"$tree/target/debug\"; \
             fallocate -l $(( (floor + 300000) * 1024 )) \"$tree/target/debug/made\"; "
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

/// Run by the remote parity job, which serves the other machine; elsewhere it runs nothing.
#[test]
fn in_a_remote_docker_pool() {
    let Ok(dind) = std::env::var(DIND) else {
        assert!(
            std::env::var_os(PARITY).is_none(),
            "{PARITY} is set and {DIND} names no other machine"
        );
        return;
    };
    let docker = docker_here();
    let through = tempfile::tempdir().expect("a folder for the wrapper");
    let wrapper = THROUGH
        .replace("@docker@", docker.to_str().expect("a path in UTF-8"))
        .replace("@dind@", &dind)
        .replace("@at@", VOLUME_AT)
        .replace("@size@", &DISK_MIB.to_string());
    let wrapper = stand_in::program(through.path(), "docker", &wrapper);
    let (target, _machine, pool, again) =
        super::a_remote_docker_pool_through(purlis_core::dockerpool::Docker::at(wrapper))
            .expect("the job that serves the other machine names its route and image");
    let made = purlis_core::runners::runner_for(&again.config, &pool)
        .expect("its runner is kept")
        .made;
    let _mounted = Mounted {
        docker,
        dind,
        volume: made.runner.volume(),
    };
    // Before anything fills it.
    let disk = Filled(&target).disk_kib();
    assert!(
        (DISK_MIB * 1024 * 9 / 10..=DISK_MIB * 1024).contains(&disk),
        "the runner's home is on a disk of {disk} KiB, not the small one: nothing is filled"
    );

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

    // A send that does not fit: the clone's next commit is larger than what is free. It is on a
    // branch of its own: the runner has `main` checked out, and takes nothing onto such a branch.
    let adds_code = |name: &str| {
        git(&clone, &["switch", "-q", "-c", &format!("adds-{name}")]);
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
        refused.contains(" MB free"),
        "what is free is read from its home's disk: {refused}"
    );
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
