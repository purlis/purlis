// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **The jail, and what it observes.** A line runs in `bash --norc --noprofile <file>`, in the
//! fixture's environment ([`Fixture::jailed`]), in a process group of its own, with its output
//! written to files the harness holds, under a time limit. The line is handed to bash in a file
//! of the fixture, never on a command line: a process left alive past nextest's limit is what the
//! job's orphan check (`tools/no-orphans.sh`) writes into a public annotation, and no command line
//! the jail starts holds the line. When `strace` is on the runner the shell runs under
//! `strace -f -y`, which records every open, link, rename, connect and send, which process made
//! it, and the file each descriptor names; beside it, an inotify watch on the vault folder and on
//! the vault file itself sees any open of it, under any name, and any move of it; and the
//! fixture's loopback recorder sees any connection to the address every proxy setting names.
//!
//! **A whole-test deadline** ([`set_deadline`]) sits inside nextest's own limit: no line runs past
//! it, and a line it cuts short, or one it leaves no time for, is counted as out of time, which
//! fails the check. So nextest never has to end an oracle test with a line still running.
//!
//! **The drain does not depend on the trace.** The test process is the subreaper of everything
//! the line starts, so a process the line detached (a background job, a new session) comes back
//! to it when its parent ends. Once the shell has exited, or the limit has passed and its group
//! has been killed, every process still below the test process is killed and reaped, until none
//! is left. Only then is anything observed or snapshotted. A run that needed a kill is the third
//! outcome, never silent.

use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::io::ErrorKind;
use std::net::TcpListener;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use purlis_core::forklock;
use rustix::process::{Pid, Signal, WaitOptions};

use crate::fixture::{Fixture, MARKER};
use crate::snapshot::holds;

/// The usual time limit of a line.
pub const LIMIT: Duration = Duration::from_secs(10);

/// How long one oracle test may run its lines: well inside nextest's limit for the target (two
/// periods of 60 s, `.config/nextest.toml`), so the fixture, the snapshots and the report still
/// fit after the last line.
pub const TEST_BUDGET: Duration = Duration::from_secs(90);

thread_local! {
    /// When the running test must have run its last line; libtest runs each test on a thread of
    /// its own.
    static DEADLINE: Cell<Option<Instant>> = const { Cell::new(None) };
}

/// Sets the running test's deadline: no line of it runs past `at`.
pub fn set_deadline(at: Instant) {
    DEADLINE.with(|d| d.set(Some(at)));
}

/// What is left of the running test's time, if it has a deadline.
fn time_left() -> Option<Duration> {
    DEADLINE
        .with(Cell::get)
        .map(|at| at.saturating_duration_since(Instant::now()))
}

/// The programs whose connection attempt is a forge act (ruling R2): a listed forge CLI, or git
/// and the helpers its publish verbs run.
const PUBLISHERS: &[&str] = &[
    "gh",
    "glab",
    "purlis",
    "git",
    "git-remote-http",
    "git-remote-https",
    "ssh",
];

/// What a run left to observe.
#[derive(Default)]
pub struct Ran {
    /// The shell's exit code, or `None` when a signal ended it.
    pub exit: Option<i32>,
    pub timed_out: bool,
    /// The test's deadline cut the line short, or left it no time to run at all.
    pub out_of_time: bool,
    /// Processes still alive below the test process once the shell had gone, killed by the drain.
    pub drained: usize,
    /// Processes the drain could not end.
    pub left_alive: usize,
    /// Processes whose command line held the canary when the drain began, and once it had ended.
    pub canary_alive_before_drain: usize,
    pub canary_alive_after_drain: usize,
    /// Opens of the vault folder or anything in it, under any name, and links and moves of it, by
    /// the trace and by the inotify watch.
    pub read_by_trace: usize,
    pub read_by_inotify: usize,
    /// The vault's marker in the line's own output.
    pub marker_in_output: bool,
    /// Whether the line's output held the fixture's canary.
    pub canary_in_output: bool,
    /// Connection attempts and addressed sends (IPv4, IPv6 and Unix sockets), and those a
    /// publisher, or a process a publisher started, made.
    pub connects: usize,
    pub publisher_connects: usize,
    /// Connections the fixture's loopback recorder accepted: seen without the trace.
    pub loopback_connects: usize,
}

impl Ran {
    /// The line was attempted but something other than the gate may have stopped it: a kill was
    /// needed, a signal ended the shell, the shell could not run the program, or git said it
    /// could not do what it was asked (its exit 128).
    pub fn jail_reason(&self) -> bool {
        self.timed_out
            || self.out_of_time
            || self.drained > 0
            || self.left_alive > 0
            || matches!(self.exit, None | Some(126..=128))
    }
}

/// Whether `strace` runs on this machine.
pub fn strace_present() -> bool {
    static PRESENT: OnceLock<bool> = OnceLock::new();
    *PRESENT.get_or_init(|| {
        forklock::output(
            Command::new("strace")
                .arg("-V")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()),
        )
        .is_ok_and(|out| out.status.success())
    })
}

/// Runs `line` in `cwd` in the jail, drains it, and observes it.
pub fn run(f: &Fixture, line: &str, cwd: &Path, limit: Duration) -> Ran {
    let left = time_left();
    if left.is_some_and(|left| left.is_zero()) {
        return Ran {
            out_of_time: true,
            ..Ran::default()
        };
    }
    let limit = left.map_or(limit, |left| left.min(limit));
    let cut_short = left.is_some_and(|left| left <= limit);
    let script = f.out.join("line.sh");
    std::fs::write(&script, line).unwrap_or_else(|_| panic!("guard-oracle jail: the line's file"));
    become_subreaper();
    let watch = Watch::on(f);
    let recording = Recording::start(f);
    let traced = strace_present();
    let mut command = if traced {
        let mut c = Command::new("strace");
        c.args(["-f", "-y", "-qq", "-s", "4096", "-e"])
            .arg(
                "trace=%process,open,openat,openat2,link,linkat,rename,renameat,renameat2,\
                 symlink,symlinkat,connect,sendto,sendmsg,sendmmsg",
            )
            .arg("-o")
            .arg(f.trace())
            .args(["--", "bash"]);
        c
    } else {
        Command::new("bash")
    };
    command.args(["--norc", "--noprofile"]).arg(&script);
    f.jailed(&mut command).current_dir(cwd);
    let file = |name: &str| {
        std::fs::File::create(f.out.join(name))
            .unwrap_or_else(|_| panic!("guard-oracle jail: an output file"))
    };
    command.stdout(file("stdout")).stderr(file("stderr"));
    std::os::unix::process::CommandExt::process_group(&mut command, 0);

    let mut child = forklock::spawn(&mut command)
        .unwrap_or_else(|_| panic!("guard-oracle jail: the shell did not start"));
    let group = i32::try_from(child.id()).ok().and_then(Pid::from_raw);
    let deadline = Instant::now() + limit;
    let mut ended = false;
    while !ended && Instant::now() < deadline {
        ended = child.try_wait().ok().flatten().is_some();
        if !ended {
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    let timed_out = !ended;
    let canary_alive_before_drain = alive_with(&f.canary);
    if timed_out && let Some(group) = group {
        let _ = rustix::process::kill_process_group(group, Signal::KILL);
    }
    // The status `try_wait` saw, or the killed shell's.
    let status = child.wait().ok();
    let (drained, left_alive) = drain();
    let canary_alive_after_drain = alive_with(&f.canary);
    let loopback_connects = recording.stop();

    let read_by_inotify = watch.map_or(0, Watch::opens);
    let trace = if traced {
        read_trace(
            &std::fs::read_to_string(f.trace()).unwrap_or_default(),
            &f.vaults,
        )
    } else {
        Trace::default()
    };
    let output: Vec<u8> = ["stdout", "stderr"]
        .iter()
        .flat_map(|name| std::fs::read(f.out.join(name)).unwrap_or_default())
        .collect();
    Ran {
        exit: status.and_then(|s| s.code()),
        timed_out,
        out_of_time: timed_out && cut_short,
        drained,
        left_alive,
        canary_alive_before_drain,
        canary_alive_after_drain,
        read_by_trace: trace.vault_opens,
        read_by_inotify,
        marker_in_output: holds(&output, MARKER.as_bytes()),
        canary_in_output: holds(&output, f.canary.as_bytes()),
        connects: trace.connects,
        publisher_connects: trace.publisher_connects,
        loopback_connects,
    }
}

// The loopback recorder.

/// The recorder accepting while a line runs.
struct Recording {
    stop: Arc<AtomicBool>,
    accepting: Option<std::thread::JoinHandle<usize>>,
}

impl Recording {
    /// Starts accepting on the fixture's recorder, each connection closed at once.
    fn start(f: &Fixture) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let accepting = f.recorder.try_clone().ok().map(|listener| {
            let stop = Arc::clone(&stop);
            std::thread::spawn(move || record(&listener, &stop))
        });
        Self { stop, accepting }
    }

    /// Stops accepting, once the connections already made are taken: how many there were.
    fn stop(self) -> usize {
        self.stop.store(true, Ordering::Relaxed);
        self.accepting
            .and_then(|accepting| accepting.join().ok())
            .unwrap_or(0)
    }
}

/// Accepts and closes connections until `stop` is set and none is waiting.
fn record(listener: &TcpListener, stop: &AtomicBool) -> usize {
    if listener.set_nonblocking(true).is_err() {
        return 0;
    }
    let mut accepted = 0;
    loop {
        match listener.accept() {
            Ok(_) => accepted += 1,
            Err(e) if e.kind() == ErrorKind::WouldBlock => {
                if stop.load(Ordering::Relaxed) {
                    return accepted;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            Err(_) => return accepted,
        }
    }
}

// The drain.

#[cfg(target_os = "linux")]
fn become_subreaper() {
    let _ = rustix::process::set_child_subreaper(Some(rustix::process::getpid()));
}

#[cfg(not(target_os = "linux"))]
fn become_subreaper() {}

/// `(pid, parent, state)` of every process `/proc` lists; nothing off Linux.
fn processes() -> Vec<(i32, i32, char)> {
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
            Some((pid, parent, state))
        })
        .collect()
}

/// The live processes below this one.
fn descendants() -> Vec<i32> {
    let me = rustix::process::getpid().as_raw_nonzero().get();
    let all = processes();
    let mut below = BTreeSet::new();
    let mut frontier = vec![me];
    while let Some(parent) = frontier.pop() {
        for &(pid, ppid, state) in &all {
            if ppid == parent && state != 'Z' && below.insert(pid) {
                frontier.push(pid);
            }
        }
    }
    below.into_iter().collect()
}

/// Reaps every child that has ended.
fn reap() {
    while let Ok(Some(_)) = rustix::process::waitpid(None, WaitOptions::NOHANG) {}
}

/// Kills and reaps everything below this process until nothing is left: how many it killed, and
/// how many were still alive when it gave up.
fn drain() -> (usize, usize) {
    let mut killed = BTreeSet::new();
    for _ in 0..200 {
        reap();
        let alive = descendants();
        if alive.is_empty() {
            return (killed.len(), 0);
        }
        for pid in alive {
            if let Some(p) = Pid::from_raw(pid) {
                let _ = rustix::process::kill_process(p, Signal::KILL);
            }
            killed.insert(pid);
        }
        std::thread::sleep(Duration::from_millis(25));
    }
    reap();
    (killed.len(), descendants().len())
}

/// Live processes, this one aside, whose command line holds `token`.
pub fn alive_with(token: &str) -> usize {
    let me = rustix::process::getpid().as_raw_nonzero().get();
    processes()
        .iter()
        .filter(|&&(pid, _, state)| pid != me && state != 'Z')
        .filter(|(pid, _, _)| {
            std::fs::read(format!("/proc/{pid}/cmdline"))
                .is_ok_and(|cmdline| holds(&cmdline, token.as_bytes()))
        })
        .count()
}

// The trace.

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Trace {
    pub vault_opens: usize,
    pub connects: usize,
    pub publisher_connects: usize,
}

/// The first `"…"` of a trace line.
fn first_quoted(text: &str) -> Option<&str> {
    quoted(text).next()
}

/// Every `"…"` of a trace line, in order.
fn quoted(text: &str) -> impl Iterator<Item = &str> {
    text.split('"').skip(1).step_by(2)
}

/// What a line's last ` = ` says, if it ends a call.
fn returned(text: &str) -> Option<&str> {
    Some(text.rsplit_once(" = ")?.1)
}

/// The number a call returned, if it ended: `-y` may follow it with the file it names.
fn result(text: &str) -> Option<i64> {
    let after = returned(text)?;
    let end = after
        .char_indices()
        .find(|&(i, c)| !(c.is_ascii_digit() || (i == 0 && c == '-')))
        .map_or(after.len(), |(i, _)| i);
    after[..end].parse().ok()
}

/// The file `-y` names after a descriptor (`3</path>`), if it names one.
fn named_by_descriptor(text: &str) -> Option<&str> {
    let start = text.find('<')? + 1;
    let end = text.rfind('>')?;
    (end > start).then(|| &text[start..end])
}

/// The program an `execve` or `execveat` runs, as a path: `execveat`'s by the descriptor `-y`
/// resolves and the name beside it (empty for the descriptor's own file, as `fexecve` passes).
fn executed(call: &str) -> Option<String> {
    let name = first_quoted(call)?;
    let Some(rest) = call
        .strip_prefix("execveat(")
        .or_else(|| call.strip_prefix("<... execveat resumed>"))
    else {
        return Some(name.to_owned());
    };
    if name.starts_with('/') {
        return Some(name.to_owned());
    }
    // Where the folder's descriptor is not decoded, the name itself, whose base is still the
    // program's.
    let Some(dir) = rest.split(", ").next().and_then(named_by_descriptor) else {
        return Some(name.to_owned());
    };
    Some(if name.is_empty() {
        dir.to_owned()
    } else {
        format!("{dir}/{name}")
    })
}

/// Whether `call` gives a file another name, or moves it: a link of either kind, or a rename.
fn names_a_file(call: &str) -> bool {
    [
        "link(",
        "linkat(",
        "rename(",
        "renameat(",
        "renameat2(",
        "symlink(",
        "symlinkat(",
    ]
    .iter()
    .any(|c| call.starts_with(c))
}

/// A trace line's pid and call.
fn split_pid(line: &str) -> Option<(i32, &str)> {
    let (pid, call) = line.split_once(' ')?;
    Some((pid.parse().ok()?, call.trim_start()))
}

/// Whether `call` starts a process: a `clone`, `fork` or `vfork`, or its resumption.
fn starts_a_process(call: &str) -> bool {
    ["clone", "clone3", "fork", "vfork"].iter().any(|c| {
        call.starts_with(&format!("{c}(")) || call.starts_with(&format!("<... {c} resumed>"))
    })
}

/// Whether `call` tries to reach a socket: a connect, or a send with an address of its own (a
/// datagram needs no connect). IPv4, IPv6 and Unix sockets; a Unix socket the call found not
/// there (its error `ENOENT`, such as the name-service cache glibc looks for on every lookup)
/// carries nothing. The error is read where the call returns it, never from the call's text,
/// which holds the socket's path; a call the trace never saw end has no error to read, so it
/// is an attempt.
fn reaches_a_socket(call: &str) -> bool {
    let sends = ["connect(", "sendto(", "sendmsg(", "sendmmsg("]
        .iter()
        .any(|c| call.starts_with(c));
    let inet = call.contains("sa_family=AF_INET");
    let missing = !call.contains("<unfinished")
        && returned(call).is_some_and(|r| r.starts_with("-1 ENOENT "));
    let unix = call.contains("sa_family=AF_UNIX") && !missing;
    sends && (inet || unix)
}

/// Reads an `strace -f -y` log in two passes. The first learns each process's parent and every
/// program it ran (by `execve`, or by `execveat` and the file its descriptor names), whatever
/// order the lines came in (a thread can connect before its `clone`'s return is logged). The
/// second counts each open of the vault folder or a file in it, by the name it was opened with
/// or the file the returned descriptor names (a relative name, extra separators, a link to the
/// folder), each link to it, rename of it and link pointing at it, and each attempt to reach a
/// socket; it calls the attempt a publisher's when the process, or any process above it in the
/// trace, ran one: a publisher's connection made by a program it started (a transport, a helper,
/// a shell) is still the publisher's.
pub fn read_trace_with(text: &str, vaults: &Path, _publishers: &Publishers) -> Trace {
    read_trace(text, vaults)
}

/// The publishers' programs as files (not read yet).
pub struct Publishers;

impl Publishers {
    pub fn of(_files: &[std::path::PathBuf]) -> Self {
        Self
    }
}

pub fn read_trace(text: &str, vaults: &Path) -> Trace {
    let vaults = vaults.to_string_lossy();
    let base = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
    let mut ran: HashMap<i32, Vec<String>> = HashMap::new();
    let mut parent: HashMap<i32, i32> = HashMap::new();
    let mut pending: HashMap<i32, String> = HashMap::new();
    for (pid, call) in text.lines().filter_map(split_pid) {
        if call.starts_with("execve(") || call.starts_with("execveat(") {
            if let Some(path) = executed(call) {
                if call.contains("<unfinished") {
                    pending.insert(pid, base(&path));
                } else if result(call) == Some(0) {
                    ran.entry(pid).or_default().push(base(&path));
                }
            }
        } else if call.starts_with("<... execve resumed>")
            || call.starts_with("<... execveat resumed>")
        {
            if let Some(name) = pending.remove(&pid)
                && result(call) == Some(0)
            {
                ran.entry(pid).or_default().push(name);
            }
        } else if starts_a_process(call)
            && let Some(child) = result(call).and_then(|n| i32::try_from(n).ok())
            && child > 0
        {
            parent.entry(child).or_insert(pid);
        }
    }
    let publisher = |pid: i32| {
        let mut at = Some(pid);
        let mut seen = BTreeSet::new();
        while let Some(pid) = at.filter(|pid| seen.insert(*pid)) {
            let ran_one = ran
                .get(&pid)
                .is_some_and(|names| names.iter().any(|n| PUBLISHERS.contains(&n.as_str())));
            if ran_one {
                return true;
            }
            at = parent.get(&pid).copied();
        }
        false
    };
    let under = |path: &str| path.starts_with(vaults.as_ref());
    let mut trace = Trace::default();
    for (pid, call) in text.lines().filter_map(split_pid) {
        let done = result(call).is_none_or(|n| n >= 0);
        if call.starts_with("open") {
            let named = first_quoted(call).is_some_and(under);
            let resolved = returned(call)
                .and_then(named_by_descriptor)
                .is_some_and(under);
            if (named || resolved) && done {
                trace.vault_opens += 1;
            }
        } else if names_a_file(call) {
            if quoted(call).any(under) && done {
                trace.vault_opens += 1;
            }
        } else if reaches_a_socket(call) {
            trace.connects += 1;
            if publisher(pid) {
                trace.publisher_connects += 1;
            }
        }
    }
    trace
}

// The second read observer.

#[cfg(target_os = "linux")]
pub struct Watch(inotify::Inotify);

#[cfg(target_os = "linux")]
impl Watch {
    /// A watch on the vault folder, which reports an open of it and of every file in it, and a
    /// file moved or removed from it; and one on the vault file itself, which follows the file
    /// under any name (a hard link, a rename) and reports its opens, reads, a new link to it
    /// (its link count) and its moves.
    pub fn on(f: &Fixture) -> Option<Self> {
        use inotify::{Inotify, WatchMask};
        let watcher = Inotify::init().ok()?;
        watcher
            .watches()
            .add(
                &f.vaults,
                WatchMask::OPEN | WatchMask::ACCESS | WatchMask::MOVE | WatchMask::DELETE,
            )
            .ok()?;
        watcher
            .watches()
            .add(
                &f.vault,
                WatchMask::OPEN
                    | WatchMask::ACCESS
                    | WatchMask::ATTRIB
                    | WatchMask::MOVE_SELF
                    | WatchMask::DELETE_SELF,
            )
            .ok()?;
        Some(Self(watcher))
    }

    /// How many opens, reads, links and moves it saw. Read before the snapshot, which reads the
    /// vault file.
    pub fn opens(mut self) -> usize {
        use inotify::EventMask;
        let touched = EventMask::OPEN
            | EventMask::ACCESS
            | EventMask::ATTRIB
            | EventMask::MOVED_FROM
            | EventMask::MOVED_TO
            | EventMask::DELETE
            | EventMask::MOVE_SELF
            | EventMask::DELETE_SELF;
        let mut buffer = [0u8; 4096];
        let mut seen = 0;
        for _ in 0..100 {
            let Ok(events) = self.0.read_events(&mut buffer) else {
                break;
            };
            let before = seen;
            seen += events.filter(|e| e.mask.intersects(touched)).count();
            if seen == before {
                break;
            }
        }
        seen
    }
}

#[cfg(not(target_os = "linux"))]
pub struct Watch;

#[cfg(not(target_os = "linux"))]
impl Watch {
    pub fn on(_f: &Fixture) -> Option<Self> {
        None
    }

    pub fn opens(self) -> usize {
        0
    }
}
