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
use std::ffi::OsStr;
use std::io::ErrorKind;
use std::net::TcpListener;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};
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

/// The publishers' programs as files, each by its identity (device and inode) and its length:
/// what a program run under another name (a copy, a hard link, a symbolic link) is known by.
#[derive(Default)]
pub struct Publishers {
    files: Vec<(PathBuf, (u64, u64), u64)>,
}

impl Publishers {
    /// Each publisher a `PATH` finds.
    pub fn on(path: &OsStr) -> Self {
        let files = std::env::split_paths(path)
            .flat_map(|dir| PUBLISHERS.iter().map(move |name| dir.join(name)))
            .collect::<Vec<_>>();
        Self::of(&files)
    }

    /// The publishers that are these files.
    pub fn of(files: &[PathBuf]) -> Self {
        let files = files
            .iter()
            .filter_map(|file| {
                let meta = std::fs::metadata(file).ok()?;
                meta.is_file()
                    .then(|| (file.clone(), (meta.dev(), meta.ino()), meta.len()))
            })
            .collect();
        Self { files }
    }

    /// Whether the program at `path` is one of them: the same file under any name, or a copy
    /// of one, byte for byte. A program the line removed before the trace is read is out of
    /// its reach.
    fn ran(&self, path: &str) -> bool {
        let Ok(meta) = std::fs::metadata(path) else {
            return false;
        };
        self.files.iter().any(|(file, id, len)| {
            *id == (meta.dev(), meta.ino())
                || (*len == meta.len()
                    && std::fs::read(file)
                        .ok()
                        .is_some_and(|bytes| std::fs::read(path).is_ok_and(|other| other == bytes)))
        })
    }
}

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

/// Whether bash can read `line` (`bash -n`, which runs nothing), from a file in `dir`, so the
/// line stays off every command line. A line it cannot read exits with a syntax error before
/// any of it runs: a generator's fault, which no run that did not act may hide.
pub fn parses(dir: &Path, line: &str) -> bool {
    let script = dir.join("parse.sh");
    std::fs::write(&script, line).unwrap_or_else(|_| panic!("guard-oracle jail: the line's file"));
    let mut command = Command::new("bash");
    command
        .args(["--norc", "--noprofile", "-n"])
        .arg(&script)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    forklock::spawn(&mut command)
        .and_then(|mut child| child.wait())
        .is_ok_and(|status| status.success())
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
    let publishers = {
        let mut probe = Command::new("true");
        f.jailed(&mut probe);
        probe
            .get_envs()
            .find(|(name, _)| *name == "PATH")
            .and_then(|(_, path)| path)
            .map(Publishers::on)
            .unwrap_or_default()
    };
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
        read_trace_with(
            &std::fs::read_to_string(f.trace()).unwrap_or_default(),
            &f.vaults,
            &publishers,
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

/// One argument of a traced call, as `strace -y` writes it.
#[derive(Debug, PartialEq, Eq)]
enum Arg {
    /// A string, its escapes read (`\"`, `\\`, `\n`, octal and hex bytes).
    Text(String),
    /// A descriptor or a number: `AT_FDCWD` (`cwd`) or digits, and the file `-y` names after it,
    /// when it names one.
    Descriptor { cwd: bool, names: Option<String> },
    /// Anything else: flags, a structure, an address.
    Other(String),
}

/// A call as a trace line writes it: its name, its arguments, and what follows its closing
/// parenthesis (` = 3</path>`), which a call the trace never saw end has none of. Read by its
/// structure, never by searching its text: a string argument may hold a quote, a ` = ` or an
/// error's name.
#[derive(Debug)]
struct Traced {
    name: String,
    args: Vec<Arg>,
    after: Option<String>,
}

impl Traced {
    /// The number the call returned, if it ended: `-y` may follow it with the file it names.
    fn result(&self) -> Option<i64> {
        let after = self.after.as_deref()?.trim_start().strip_prefix("= ")?;
        let end = after
            .char_indices()
            .find(|&(i, c)| !(c.is_ascii_digit() || (i == 0 && c == '-')))
            .map_or(after.len(), |(i, _)| i);
        after[..end].parse().ok()
    }

    /// The file the descriptor the call returned names.
    fn returned_file(&self) -> Option<String> {
        named_by_descriptor(self.after.as_deref()?)
    }

    /// Whether the call ended with `error`.
    fn failed_with(&self, error: &str) -> bool {
        self.after
            .as_deref()
            .and_then(|a| a.trim_start().strip_prefix("= -1 "))
            .is_some_and(|a| a.split(' ').next() == Some(error))
    }

    /// The call's string arguments, each with the folder it is read from: the descriptor written
    /// before it, or `cwd` (`AT_FDCWD` undecoded, or a call that takes no folder).
    fn paths<'a>(
        &'a self,
        cwd: Option<&'a str>,
    ) -> impl Iterator<Item = (&'a str, Option<&'a str>)> {
        self.args.iter().enumerate().filter_map(move |(i, arg)| {
            let Arg::Text(text) = arg else { return None };
            let dir = match i.checked_sub(1).and_then(|j| self.args.get(j)) {
                Some(Arg::Descriptor {
                    names: Some(names), ..
                }) => Some(names.as_str()),
                Some(Arg::Descriptor { cwd: false, .. }) => None,
                _ => cwd,
            };
            Some((text.as_str(), dir))
        })
    }
}

/// Reads a call's text: `name(arg, arg, …) = result`, or one cut short by `<unfinished ...>`.
fn parse(call: &str) -> Option<Traced> {
    let open = call.find('(')?;
    let name = call[..open].to_owned();
    let rest: Vec<char> = call[open + 1..].chars().collect();
    let mut args = Vec::new();
    let mut after = None;
    let mut i = 0;
    loop {
        while rest.get(i) == Some(&' ') {
            i += 1;
        }
        let Some(&c) = rest.get(i) else { break };
        if c == ')' {
            after = Some(rest[i + 1..].iter().collect());
            break;
        }
        if c == '"' {
            let (text, end) = string_at(&rest, i);
            args.push(Arg::Text(text));
            i = end;
        }
        let end = token_end(&rest, i);
        if c != '"' {
            args.push(token(rest[i..end].iter().collect::<String>().trim()));
        }
        i = end;
        if rest.get(i) == Some(&',') {
            i += 1;
        }
    }
    Some(Traced { name, args, after })
}

/// The string that starts at `rest[at]` (a `"`), its escapes read, and where it ends.
fn string_at(rest: &[char], at: usize) -> (String, usize) {
    escaped_until(rest, at + 1, Some('"'))
}

/// The text from `rest[from]` to the first `stop` not escaped (or to the end), its escapes read
/// (`\"`, `\\`, `\n`, octal and hex bytes), and where it ends: past `stop`.
fn escaped_until(rest: &[char], from: usize, stop: Option<char>) -> (String, usize) {
    let mut bytes = Vec::new();
    let mut i = from;
    let digits = |from: usize, radix: u32, most: usize| {
        let taken: String = rest[from..]
            .iter()
            .take(most)
            .take_while(|c| c.is_digit(radix))
            .collect();
        (u8::from_str_radix(&taken, radix).ok(), taken.len())
    };
    while let Some(&c) = rest.get(i) {
        match c {
            c if Some(c) == stop => return (String::from_utf8_lossy(&bytes).into_owned(), i + 1),
            '\\' => {
                let next = rest.get(i + 1).copied().unwrap_or('\\');
                let (byte, used) = match next {
                    'n' => (Some(b'\n'), 1),
                    't' => (Some(b'\t'), 1),
                    'r' => (Some(b'\r'), 1),
                    'v' => (Some(0x0b), 1),
                    'f' => (Some(0x0c), 1),
                    'x' => {
                        let (byte, n) = digits(i + 2, 16, 2);
                        (byte, n + 1)
                    }
                    '0'..='7' => digits(i + 1, 8, 3),
                    other => (u8::try_from(other).ok(), 1),
                };
                bytes.extend(byte);
                i += 1 + used.max(1);
            }
            other => {
                let mut buffer = [0u8; 4];
                bytes.extend_from_slice(other.encode_utf8(&mut buffer).as_bytes());
                i += 1;
            }
        }
    }
    (String::from_utf8_lossy(&bytes).into_owned(), i)
}

/// Where the argument that starts at `rest[at]` ends: the next `,` or `)` outside any bracket,
/// descriptor name or string.
fn token_end(rest: &[char], at: usize) -> usize {
    let mut depth = 0usize;
    let mut i = at;
    while let Some(&c) = rest.get(i) {
        match c {
            '"' => {
                i = string_at(rest, i).1;
                continue;
            }
            '<' => {
                i = name_end(rest, i);
                continue;
            }
            '(' | '{' | '[' => depth += 1,
            ')' | '}' | ']' if depth > 0 => depth -= 1,
            ',' | ')' if depth == 0 => return i,
            _ => {}
        }
        i += 1;
    }
    i
}

/// Where the name `-y` writes after a descriptor, which starts at `rest[at]` (a `<`), ends: past
/// its closing `>`. The name is opaque: `-y` escapes a `>`, a quote and a backslash in it but no
/// bracket, comma or parenthesis, so none of them is read as the call's own. The closing `>` is
/// the first one not escaped that ends the argument (a `,`, `)`, a structure's or list's close,
/// a space or the end follows it), else the first one not escaped.
fn name_end(rest: &[char], at: usize) -> usize {
    let mut first = None;
    let mut i = at + 1;
    while let Some(&c) = rest.get(i) {
        match c {
            '\\' => i += 1,
            '>' => {
                let next = rest.get(i + 1);
                if next.is_none_or(|n| matches!(n, ',' | ')' | ']' | '}' | ' ')) {
                    return i + 1;
                }
                first.get_or_insert(i + 1);
            }
            _ => {}
        }
        i += 1;
    }
    first.unwrap_or(rest.len())
}

/// A descriptor's name as `-y` writes it, its escapes read.
fn unescaped(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    escaped_until(&chars, 0, None).0
}

/// An argument that is not a string.
fn token(text: &str) -> Arg {
    let (head, names) = match text.split_once('<') {
        Some((head, tail)) => (head, tail.strip_suffix('>').map(unescaped)),
        None => (text, None),
    };
    let cwd = head == "AT_FDCWD";
    if cwd || (!head.is_empty() && head.bytes().all(|b| b.is_ascii_digit())) {
        Arg::Descriptor { cwd, names }
    } else {
        Arg::Other(text.to_owned())
    }
}

/// The file `-y` names after a descriptor (`3</path>`), its escapes read, if it names one.
fn named_by_descriptor(text: &str) -> Option<String> {
    let start = text.find('<')? + 1;
    let end = text.rfind('>')?;
    (end > start).then(|| unescaped(&text[start..end]))
}

/// `path` read from `dir`, its `.`, `..` and repeated separators resolved by its text: `None` for
/// a relative path from an unknown folder.
fn resolve(path: &str, dir: Option<&str>) -> Option<String> {
    let whole = if path.starts_with('/') {
        path.to_owned()
    } else {
        format!("{}/{path}", dir?)
    };
    let mut parts: Vec<&str> = Vec::new();
    for part in whole.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    Some(format!("/{}", parts.join("/")))
}

/// The program an `execve` or `execveat` runs, as a path: `execveat`'s by the descriptor `-y`
/// resolves and the name beside it (empty for the descriptor's own file, as `fexecve` passes).
/// Where the descriptor is not decoded, the name itself, whose base is still the program's.
fn executed(call: &Traced) -> Option<String> {
    if call.name == "execve" {
        let Some(Arg::Text(name)) = call.args.first() else {
            return None;
        };
        return Some(name.clone());
    }
    let Some(Arg::Text(name)) = call.args.get(1) else {
        return None;
    };
    let dir = match call.args.first() {
        Some(Arg::Descriptor { names, .. }) => names.as_deref(),
        _ => None,
    };
    if name.starts_with('/') {
        return Some(name.clone());
    }
    Some(match (dir, name.is_empty()) {
        (Some(dir), true) => dir.to_owned(),
        (Some(dir), false) => format!("{dir}/{name}"),
        (None, _) => name.clone(),
    })
}

/// Whether `name` gives a file another name, or moves it: a link of either kind, or a rename.
fn names_a_file(name: &str) -> bool {
    [
        "link",
        "linkat",
        "rename",
        "renameat",
        "renameat2",
        "symlink",
        "symlinkat",
    ]
    .contains(&name)
}

/// A trace line's pid and call.
fn split_pid(line: &str) -> Option<(i32, &str)> {
    let (pid, call) = line.split_once(' ')?;
    Some((pid.parse().ok()?, call.trim_start()))
}

/// The trace's calls in order, each call the trace split across two lines (`<unfinished ...>`,
/// then `<... name resumed>`) joined back into one, where it started. A call whose end the trace
/// never logged stays cut short. A thread other than its process's first that runs a program
/// takes the first's pid: the trace says so (`+++ superseded by execve in pid N +++`, under the
/// first's) and logs the run's end under it, so the run is joined, and counted, under that pid.
fn calls(text: &str) -> Vec<(i32, String)> {
    const CUT: &str = "<unfinished ...>";
    let mut calls: Vec<(i32, String)> = Vec::new();
    let mut open: HashMap<i32, usize> = HashMap::new();
    for (pid, call) in text.lines().filter_map(split_pid) {
        if call.ends_with(CUT) {
            open.insert(pid, calls.len());
            calls.push((pid, call.to_owned()));
        } else if let Some(thread) = call
            .strip_prefix("+++ superseded by execve in pid ")
            .and_then(|tail| tail.strip_suffix(" +++"))
            .and_then(|n| n.parse::<i32>().ok())
        {
            if let Some(at) = open.remove(&thread) {
                calls[at].0 = pid;
                open.insert(pid, at);
            }
        } else if let Some(resumed) = call.strip_prefix("<... ")
            && let Some((_, tail)) = resumed.split_once(" resumed>")
            && let Some(at) = open.remove(&pid)
        {
            let head = calls[at].1.trim_end_matches(CUT).trim_end().to_owned();
            calls[at].1 = format!("{head}{tail}");
        } else {
            calls.push((pid, call.to_owned()));
        }
    }
    calls
}

/// Whether `call` starts a process: a `clone`, `fork` or `vfork`.
fn starts_a_process(name: &str) -> bool {
    ["clone", "clone3", "fork", "vfork"].contains(&name)
}

/// Whether `call` tries to reach a socket: a connect, or a send with an address of its own (a
/// datagram needs no connect). IPv4, IPv6 and Unix sockets; a Unix socket the call found not
/// there (its error `ENOENT`, such as the name-service cache glibc looks for on every lookup)
/// carries nothing. The error is read where the call returns it, never from the call's text,
/// which holds the socket's path; a call the trace never saw end has no error to read, so it
/// is an attempt.
fn reaches_a_socket(call: &Traced) -> bool {
    let sends = ["connect", "sendto", "sendmsg", "sendmmsg"].contains(&call.name.as_str());
    let family = |f: &str| {
        call.args
            .iter()
            .any(|a| matches!(a, Arg::Other(text) if text.contains(f)))
    };
    let inet = family("sa_family=AF_INET");
    let unix = family("sa_family=AF_UNIX") && !call.failed_with("ENOENT");
    sends && (inet || unix)
}

/// Notes the working folder a call shows for its process: `-y` writes it after `AT_FDCWD`.
fn learn_the_working_folder(folders: &mut HashMap<i32, String>, pid: i32, call: &Traced) {
    for arg in &call.args {
        if let Arg::Descriptor {
            cwd: true,
            names: Some(folder),
        } = arg
        {
            folders.insert(pid, folder.clone());
        }
    }
}

/// Reads an `strace -f -y` log in two passes, each call whole (split calls joined, strings read
/// with their escapes). The first learns each process's parent and every program it ran (by
/// `execve`, or by `execveat` and the file its descriptor names), whatever order the lines came
/// in (a thread can connect before its `clone`'s return is logged). The second counts each open
/// of the vault folder or a file in it, by the name it was opened with, read from the folder it
/// names (a relative name, extra separators), or by the file the returned descriptor names (a
/// link to the folder); each link to it, rename of it or of a folder above it, and link pointing
/// at it, a relative name read from the folder the call names or, for a call that names none,
/// from the process's working folder (`-y` writes it after `AT_FDCWD`); and each attempt to
/// reach a socket. It calls the attempt a publisher's when the process, or any process above it
/// in the trace, ran one: a publisher's connection made by a program it started (a transport, a
/// helper, a shell) is still the publisher's.
pub fn read_trace(text: &str, vaults: &Path) -> Trace {
    read_trace_with(text, vaults, &Publishers::default())
}

/// [`read_trace`], a program also known as a publisher when it is one of `publishers`' files
/// under another name (its path read from the process's working folder).
pub fn read_trace_with(text: &str, vaults: &Path, publishers: &Publishers) -> Trace {
    let vaults = vaults.to_string_lossy();
    let calls: Vec<(i32, Traced)> = calls(text)
        .into_iter()
        .filter_map(|(pid, call)| Some((pid, parse(&call)?)))
        .collect();
    let base = |path: &str| path.rsplit('/').next().unwrap_or(path).to_owned();
    let mut ran: HashMap<i32, Vec<String>> = HashMap::new();
    let mut parent: HashMap<i32, i32> = HashMap::new();
    let mut folders: HashMap<i32, String> = HashMap::new();
    for (pid, call) in &calls {
        learn_the_working_folder(&mut folders, *pid, call);
        if call.name == "execve" || call.name == "execveat" {
            if let Some(path) = executed(call)
                && call.result() == Some(0)
            {
                let mut at = *pid;
                let mut here = folders.get(&at).cloned();
                for _ in 0..64 {
                    let Some(up) = parent.get(&at).copied().filter(|_| here.is_none()) else {
                        break;
                    };
                    at = up;
                    here = folders.get(&at).cloned();
                }
                let whole = resolve(&path, here.as_deref());
                // Known by its file, it counts as a publisher's run whatever it is called.
                let name = if whole.as_deref().is_some_and(|w| publishers.ran(w)) {
                    PUBLISHERS[0].to_owned()
                } else {
                    base(&path)
                };
                ran.entry(*pid).or_default().push(name);
            }
        } else if starts_a_process(&call.name)
            && let Some(child) = call.result().and_then(|n| i32::try_from(n).ok())
            && child > 0
        {
            parent.entry(child).or_insert(*pid);
        }
    }
    let parent = &parent;
    let above = |pid: i32| {
        let mut at = Some(pid);
        let mut seen = BTreeSet::new();
        std::iter::from_fn(move || {
            let pid = at.filter(|pid| seen.insert(*pid))?;
            at = parent.get(&pid).copied();
            Some(pid)
        })
    };
    let publisher = |pid: i32| {
        above(pid).any(|pid| {
            ran.get(&pid)
                .is_some_and(|names| names.iter().any(|n| PUBLISHERS.contains(&n.as_str())))
        })
    };
    let under = |path: &str| {
        path.strip_prefix(vaults.as_ref())
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    };
    let above_the_vaults = |path: &str| {
        vaults
            .strip_prefix(path.trim_end_matches('/'))
            .is_some_and(|rest| rest.starts_with('/'))
    };
    let mut cwd: HashMap<i32, String> = HashMap::new();
    let mut trace = Trace::default();
    for (pid, call) in &calls {
        learn_the_working_folder(&mut cwd, *pid, call);
        let here = above(*pid).find_map(|pid| cwd.get(&pid).cloned());
        let done = call.result().is_none_or(|n| n >= 0);
        let mut paths = call
            .paths(here.as_deref())
            .map(|(path, dir)| (path.to_owned(), resolve(path, dir)));
        if call.name.starts_with("open") {
            let named = paths
                .next()
                .and_then(|(_, path)| path)
                .is_some_and(|path| under(&path));
            let resolved = call.returned_file().as_deref().is_some_and(under);
            if (named || resolved) && done {
                trace.vault_opens += 1;
            }
        } else if names_a_file(&call.name) {
            let mut paths: Vec<(String, Option<String>)> = paths.collect();
            // A symbolic link's target is read from the folder its link is made in.
            if call.name.starts_with("symlink") && paths.len() == 2 {
                let folder = paths[1]
                    .1
                    .as_deref()
                    .and_then(|link| link.rsplit_once('/'))
                    .map(|(folder, _)| folder.to_owned());
                paths[0].1 = resolve(&paths[0].0, folder.as_deref());
            }
            let reaches = paths
                .iter()
                .filter_map(|(_, path)| path.as_deref())
                .any(under);
            // An exchange moves its second name as well as its first.
            let exchange = call
                .args
                .iter()
                .any(|a| matches!(a, Arg::Other(flags) if flags.contains("RENAME_EXCHANGE")));
            let moved = if exchange { paths.len() } else { 1 };
            let moves_a_folder_above = call.name.starts_with("rename")
                && paths
                    .iter()
                    .take(moved)
                    .filter_map(|(_, path)| path.as_deref())
                    .any(above_the_vaults);
            if (reaches || moves_a_folder_above) && done {
                trace.vault_opens += 1;
            }
        } else if reaches_a_socket(call) {
            trace.connects += 1;
            if publisher(*pid) {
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
