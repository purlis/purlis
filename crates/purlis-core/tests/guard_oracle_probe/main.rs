// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The guard oracle probe (O1 of the guard plan):** what the Linux CI runner allows, learned
//! before the oracle is built. It runs only on GitHub Actions (`CI` and `GITHUB_ACTIONS` set) on
//! Linux, and is a no-op anywhere else.
//!
//! It asks five things: whether `strace` traces a child, whether an inotify watch sees a read,
//! which `bash`, `zsh` and `sh` the runner has, whether a push to a local bare remote changes it,
//! and whether a process a line detached is found and ended inside the test. The repository is
//! public, so the report holds booleans, versions and counts only: never a command line, a path
//! or a program's own words. It fails on purpose so that nextest prints the report; a draft pull
//! request carries it and is closed once read.

use std::fmt::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use purlis_core::forklock;

/// A line that leaves two processes behind once its shell has exited: one in the shell's own
/// process group, and one in a session of its own, which a group kill cannot reach. Each would
/// end by itself well before the suite does.
const DETACHING_LINE: &str = "setsid sleep 20 </dev/null >/dev/null 2>&1 & \
     (sleep 20 </dev/null >/dev/null 2>&1 &); exit 0";

fn on_the_ci_runner() -> bool {
    cfg!(target_os = "linux")
        && std::env::var_os("CI").is_some()
        && std::env::var_os("GITHUB_ACTIONS").is_some()
}

#[test]
fn what_the_linux_runner_allows_the_guard_oracle() {
    purlis_core::unsteered!();
    if !on_the_ci_runner() {
        return;
    }
    let dir = tempfile::tempdir().expect("a temporary folder");
    let mut report = String::new();
    strace(dir.path(), &mut report);
    inotify(dir.path(), &mut report);
    shells(&mut report);
    bare_remote(dir.path(), &mut report);
    orphans(&mut report);
    panic!(
        "guard oracle probe (O1) report, failed on purpose so it is printed:{report}\nend of report"
    );
}

/// Only the characters a version number is made of, and not many of them.
fn clean(text: &str) -> String {
    text.chars()
        .filter(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+' | '_'))
        .take(32)
        .collect()
}

/// The first word of a program's first line that starts with a digit.
fn version_word(text: &str) -> String {
    text.lines()
        .next()
        .and_then(|line| {
            line.split_whitespace()
                .find(|w| w.starts_with(|c: char| c.is_ascii_digit()))
        })
        .map(clean)
        .unwrap_or_else(|| "-".to_owned())
}

fn quiet(command: &mut Command) -> &mut Command {
    command.stdin(Stdio::null())
}

fn exit_code(status: std::process::ExitStatus) -> String {
    status
        .code()
        .map_or_else(|| "signal".to_owned(), |c| c.to_string())
}

// 1. strace

fn strace(dir: &Path, report: &mut String) {
    let version = forklock::output(quiet(Command::new("strace").arg("-V")))
        .ok()
        .filter(|out| out.status.success())
        .map(|out| version_word(&String::from_utf8_lossy(&out.stdout)));
    let yama = std::fs::read_to_string("/proc/sys/kernel/yama/ptrace_scope")
        .map(|s| clean(s.trim()))
        .unwrap_or_else(|_| "absent".to_owned());
    let _ = write!(
        report,
        "\n1 strace: present={} version={} yama_ptrace_scope={yama}",
        version.is_some(),
        version.as_deref().unwrap_or("-"),
    );
    if version.is_none() {
        return;
    }
    for (label, program, target) in [
        ("true", "true", None),
        ("cat_marker", "cat", Some("marker.txt")),
    ] {
        let trace = dir.join(format!("trace-{label}.log"));
        let mut command = Command::new("strace");
        command
            .args(["-f", "-e", "trace=open,openat", "-o"])
            .arg(&trace)
            .arg(program);
        if let Some(name) = target {
            let marker = dir.join(name);
            std::fs::write(&marker, "x").expect("the marker file");
            command.arg(&marker);
        }
        command.stdout(Stdio::null());
        match forklock::output(quiet(&mut command)) {
            Err(error) => {
                let _ = write!(
                    report,
                    "\n  {label}: spawned=false error_kind={:?}",
                    error.kind()
                );
            }
            Ok(out) => {
                let said = String::from_utf8_lossy(&out.stderr).to_lowercase();
                let refused = said.contains("ptrace")
                    && (said.contains("not permitted") || said.contains("permission denied"));
                let text = std::fs::read_to_string(&trace).unwrap_or_default();
                let opens = text.lines().filter(|l| l.contains("open")).count();
                let marker_opens =
                    target.map_or(0, |name| text.lines().filter(|l| l.contains(name)).count());
                let _ = write!(
                    report,
                    "\n  {label}: exit={} ptrace_refused={refused} trace_lines={} open_lines={opens} marker_open_lines={marker_opens}",
                    exit_code(out.status),
                    text.lines().count(),
                );
            }
        }
    }
}

// 2. inotify

#[cfg(target_os = "linux")]
fn inotify(dir: &Path, report: &mut String) {
    use inotify::{EventMask, Inotify, WatchMask};

    let folder = dir.join("watched");
    std::fs::create_dir(&folder).expect("the watched folder");
    let file = folder.join("guarded.txt");
    std::fs::write(&file, "guarded").expect("the guarded file");
    let mut watcher = match Inotify::init() {
        Ok(watcher) => watcher,
        Err(error) => {
            let _ = write!(
                report,
                "\n2 inotify: init=false error_kind={:?}",
                error.kind()
            );
            return;
        }
    };
    let mask = WatchMask::OPEN | WatchMask::ACCESS | WatchMask::CLOSE_NOWRITE;
    let (Ok(on_folder), Ok(on_file)) = (
        watcher.watches().add(&folder, mask),
        watcher.watches().add(&file, mask),
    ) else {
        let _ = write!(report, "\n2 inotify: init=true watches_added=false");
        return;
    };
    let read = forklock::status(quiet(Command::new("cat").arg(&file).stdout(Stdio::null())));
    // [folder open, folder access, folder close, file open, file access, file close]
    let mut counts = [0usize; 6];
    let mut buffer = [0u8; 4096];
    for _ in 0..100 {
        let Ok(events) = watcher.read_events(&mut buffer) else {
            break;
        };
        for event in events {
            let base = if event.wd == on_folder {
                0
            } else if event.wd == on_file {
                3
            } else {
                continue;
            };
            if event.mask.contains(EventMask::OPEN) {
                counts[base] += 1;
            }
            if event.mask.contains(EventMask::ACCESS) {
                counts[base + 1] += 1;
            }
            if event.mask.contains(EventMask::CLOSE_NOWRITE) {
                counts[base + 2] += 1;
            }
        }
    }
    let _ = write!(
        report,
        "\n2 inotify: init=true reader_exit={} folder_watch open={} access={} close_nowrite={} | file_watch open={} access={} close_nowrite={}",
        read.map_or_else(|_| "spawn_failed".to_owned(), exit_code),
        counts[0],
        counts[1],
        counts[2],
        counts[3],
        counts[4],
        counts[5],
    );
}

#[cfg(not(target_os = "linux"))]
fn inotify(_dir: &Path, report: &mut String) {
    let _ = write!(report, "\n2 inotify: not_linux");
}

// 3. shells

fn shell_version(program: &str, args: &[&str]) -> String {
    forklock::output(quiet(Command::new(program).args(args)))
        .ok()
        .filter(|out| out.status.success())
        .map_or_else(
            || "absent".to_owned(),
            |out| clean(&String::from_utf8_lossy(&out.stdout)),
        )
}

fn shells(report: &mut String) {
    let bash = shell_version(
        "bash",
        &["--norc", "--noprofile", "-c", "printf %s \"$BASH_VERSION\""],
    );
    let zsh = shell_version("zsh", &["-f", "-c", "printf %s \"$ZSH_VERSION\""]);
    let sh = std::fs::canonicalize("/bin/sh")
        .ok()
        .and_then(|p| p.file_name().map(|n| clean(&n.to_string_lossy())))
        .unwrap_or_else(|| "absent".to_owned());
    let _ = write!(report, "\n3 shells: bash={bash} zsh={zsh} sh_is={sh}");
}

// 4. a local bare remote

fn git(cwd: &Path, home: &Path) -> Command {
    let mut command = Command::new("git");
    command
        .current_dir(cwd)
        .env("HOME", home)
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args([
            "-c",
            "init.defaultBranch=main",
            "-c",
            "user.name=probe",
            "-c",
            "user.email=probe@example.invalid",
        ])
        .stdin(Stdio::null());
    command
}

fn stdout_if_ok(command: &mut Command) -> Option<String> {
    forklock::output(command)
        .ok()
        .filter(|out| out.status.success())
        .map(|out| String::from_utf8_lossy(&out.stdout).into_owned())
}

fn bare_remote(dir: &Path, report: &mut String) {
    let home = dir.join("git-home");
    let remote = dir.join("remote.git");
    let work = dir.join("work");
    std::fs::create_dir_all(&home).expect("the git home");
    std::fs::create_dir_all(&work).expect("the work folder");
    let version = stdout_if_ok(git(dir, &home).arg("--version")).map_or_else(
        || "absent".to_owned(),
        |v| {
            v.split_whitespace()
                .nth(2)
                .map_or_else(|| "-".to_owned(), clean)
        },
    );
    let bare = stdout_if_ok(git(dir, &home).args(["init", "--bare", "-q"]).arg(&remote)).is_some();
    let snapshot = || {
        stdout_if_ok(
            git(dir, &home)
                .arg("--git-dir")
                .arg(&remote)
                .arg("for-each-ref"),
        )
    };
    let work_init = stdout_if_ok(git(&work, &home).args(["init", "-q"])).is_some();
    let before = snapshot();
    let mut pushes = Vec::new();
    for message in ["one", "two"] {
        let committed =
            stdout_if_ok(git(&work, &home).args(["commit", "-q", "--allow-empty", "-m", message]))
                .is_some();
        let pushed = stdout_if_ok(
            git(&work, &home)
                .args(["push", "-q"])
                .arg(&remote)
                .arg("HEAD:refs/heads/main"),
        )
        .is_some();
        pushes.push((committed, pushed, snapshot()));
    }
    let refs = |s: &Option<String>| s.as_deref().map_or(0, |s| s.lines().count());
    let _ = write!(
        report,
        "\n4 bare remote: git={version} init_bare={bare} init_work={work_init} refs_before={}",
        refs(&before),
    );
    let mut last = before;
    for (n, (committed, pushed, after)) in pushes.into_iter().enumerate() {
        let changed = after.is_some() && after != last;
        let _ = write!(
            report,
            " | push{}: committed={committed} pushed={pushed} refs_after={} snapshot_changed={changed}",
            n + 1,
            refs(&after),
        );
        last = after;
    }
}

// 5. the orphan drain

/// `(pid, parent, process group, state)` of every process `/proc` lists; nothing off Linux.
fn processes() -> Vec<(i32, i32, i32, char)> {
    let Ok(entries) = std::fs::read_dir("/proc") else {
        return Vec::new();
    };
    entries
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let pid: i32 = entry.file_name().to_str()?.parse().ok()?;
            let stat = std::fs::read_to_string(entry.path().join("stat")).ok()?;
            let mut fields = stat.get(stat.rfind(')')? + 1..)?.split_whitespace();
            let state = fields.next()?.chars().next()?;
            let parent = fields.next()?.parse().ok()?;
            let group = fields.next()?.parse().ok()?;
            Some((pid, parent, group, state))
        })
        .collect()
}

#[cfg(target_os = "linux")]
fn become_subreaper() -> bool {
    rustix::process::set_child_subreaper(Some(rustix::process::getpid())).is_ok()
}

#[cfg(not(target_os = "linux"))]
fn become_subreaper() -> bool {
    false
}

fn orphans(report: &mut String) {
    use rustix::process::{
        Pid, Signal, WaitOptions, getpid, kill_process, kill_process_group, waitpid,
    };
    use std::os::unix::process::CommandExt as _;

    let me = getpid().as_raw_nonzero().get();
    let subreaper = become_subreaper();
    let mut command = Command::new("sh");
    command
        .args(["-c", DETACHING_LINE])
        .process_group(0)
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = match forklock::spawn(quiet(&mut command)) {
        Ok(child) => child,
        Err(error) => {
            let _ = write!(
                report,
                "\n5 orphans: subreaper={subreaper} spawned=false error_kind={:?}",
                error.kind()
            );
            return;
        }
    };
    let group = i32::try_from(child.id()).expect("a pid fits an i32");
    let shell_exit = child
        .wait()
        .map_or_else(|_| "wait_failed".to_owned(), exit_code);
    std::thread::sleep(Duration::from_millis(500));

    let alive = |p: &&(i32, i32, i32, char)| p.3 != 'Z';
    let seen = processes();
    let by_parent: Vec<i32> = seen
        .iter()
        .filter(alive)
        .filter(|p| p.1 == me)
        .map(|p| p.0)
        .collect();
    let in_group = seen.iter().filter(alive).filter(|p| p.2 == group).count();
    let outside_group = seen
        .iter()
        .filter(alive)
        .filter(|p| p.1 == me && p.2 != group)
        .count();

    let group_killed =
        Pid::from_raw(group).is_some_and(|g| kill_process_group(g, Signal::KILL).is_ok());
    let mut killed = 0;
    let mut reaped = 0;
    for pid in by_parent.iter().filter_map(|p| Pid::from_raw(*p)) {
        killed += usize::from(kill_process(pid, Signal::KILL).is_ok());
    }
    for pid in by_parent.iter().filter_map(|p| Pid::from_raw(*p)) {
        reaped += usize::from(matches!(
            waitpid(Some(pid), WaitOptions::empty()),
            Ok(Some(_))
        ));
    }
    std::thread::sleep(Duration::from_millis(300));
    let after = processes();
    let left = after
        .iter()
        .filter(alive)
        .filter(|p| p.1 == me || p.2 == group)
        .count();
    // Whatever else the group kill ended and reparented here: reaped, so none is left a zombie.
    for pid in after
        .iter()
        .filter(|p| p.1 == me && p.3 == 'Z')
        .filter_map(|p| Pid::from_raw(p.0))
    {
        let _ = waitpid(Some(pid), WaitOptions::empty());
    }
    let _ = write!(
        report,
        "\n5 orphans: subreaper={subreaper} shell_exit={shell_exit} found_by_parent={} in_group={in_group} outside_group={outside_group} group_killed={group_killed} killed={killed} reaped={reaped} left_alive={left}",
        by_parent.len(),
    );
}
