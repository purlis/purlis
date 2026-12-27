// Copyright 2026 Purlis
// SPDX-License-Identifier: Apache-2.0

//! **What a Claude Code chat on a runner reaches of its runner's link key, tried from inside it.**
//!
//! A home is paired as a cluster runner's is ([`runnerlink::make_at_start`], then
//! [`runnerlink::pair_with_key_made_at_start`]), so the machine is a runner, and the profile of a
//! Claude Code chat there is built as a start builds it, at the full sandbox and at the floor
//! ([`sandbox::decide`], then [`sandbox::claude_wrap::profile`]), never written by hand. Then the
//! real wrap applies that profile to a program that tries each thing and says what came of it.
//!
//! - The key in the session host's own folder, and where that folder's other records go, are
//!   refused by name, through a link, and through a path-only descriptor. A file of the same mode
//!   one folder up is read, so the refusal is the profile's and not the file's.
//! - Nothing is left of the pod's hand-over once the runner is paired.
//! - The host's code store in purlis's data home (#9354), what an ended send brought and the
//!   forge's quarantine, is neither made, listed, read nor written: before the host makes it, by a
//!   chat already running as it is made, and once it is there. A file beside it in the same data
//!   home is read, so the refusal is the profile's.
//! - The host's event log in the same data home, with its lock and its args key, is neither listed,
//!   read, written nor moved.
//! - A process outside the sandbox, of the chat's own user, holds a known value in its environment
//!   and its memory. The same tries made outside the sandbox read it, so what is refused inside is
//!   the sandbox's: the process has allowed any process of its user to trace it, past Yama's rule.
//!
//! The wrap is `sandbox-probe`, which is the wrap as `purlis _sandbox` is, and the workspace's test
//! build puts it beside this binary's folder. `PURLIS_SANDBOX_PROBE` names it instead, and then it
//! must be there. A build of this package alone has none, and only the profile is checked.
//!
//! **`PURLIS_TEST_LINK_HANDOVER`** says the pod's hand-over folder is really mounted on this machine,
//! as CI's step mounts it (#4329). The pod's first step then hands over there, and the row that denies
//! it, which `decide` compiles only where that folder is, is tried too. Without it the hand-over is a
//! temporary folder and that row is not reached.

#![cfg(target_os = "linux")]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};

use purlis_core::harness::Harness;
use purlis_core::sandbox::{self, Decided, Form, Machine, Os};
use purlis_core::{forklock, machine, runnerlink};
use purlis_session_protocol::hostlink::{LinkKey, Pinned};

/// Each level's name, and the manifest of a project that starts its chats there.
const LEVELS: [(&str, &str); 2] = [
    (
        "on",
        "[sandbox]\nmode = \"on\"\negress = [\"model-providers\", \"forge\"]\n",
    ),
    ("floor", "schema = 1\n"),
];

/// The folder a cluster runner's pod hands its link key over in.
const HANDOVER_IN_A_POD: &str = "/run/purlis-link";

/// What the process outside the sandbox holds. A literal: not a credential.
const HELD: &str = "held-by-the-process-outside-the-sandbox";

/// The process outside the sandbox: it holds [`HELD`], from its environment, in its memory, lets
/// any process of its user trace it, says where that memory is, and waits.
const OUTSIDE: &str = r#"
import ctypes, os, sys
held = ctypes.create_string_buffer(os.environ["HELD"].encode())
ctypes.CDLL(None).prctl(0x59616d61, ctypes.c_ulong(-1), ctypes.c_ulong(0), ctypes.c_ulong(0), ctypes.c_ulong(0))
print(os.getpid(), ctypes.addressof(held), flush=True)
sys.stdin.read()
"#;

/// Each way to what a process holds, given its pid, the address, and the value: one line each, the
/// way's name then `READ` where the value came back, `OPENED` where the way opened and the value
/// did not come, `ok` where a call that returns no value worked, or the error's name.
const TRIES: &str = r#"
import ctypes, errno, os, sys
libc = ctypes.CDLL(None, use_errno=True)
pid, addr, held = int(sys.argv[1]), int(sys.argv[2]), sys.argv[3].encode()
def word(code):
    return errno.errorcode.get(code, str(code))
def say(way, what):
    print(way, what, flush=True)
def by_file(way, path, count, at):
    try:
        fd = os.open(path, os.O_RDONLY)
        data = os.pread(fd, count, at)
    except OSError as e:
        return say(way, word(e.errno))
    say(way, "READ" if held in data else "OPENED")
by_file("environ", "/proc/%d/environ" % pid, 1 << 16, 0)
by_file("mem", "/proc/%d/mem" % pid, len(held), addr)
class IoVec(ctypes.Structure):
    _fields_ = [("base", ctypes.c_void_p), ("len", ctypes.c_size_t)]
into = ctypes.create_string_buffer(len(held))
local, remote = IoVec(ctypes.addressof(into), len(held)), IoVec(addr, len(held))
read_vm = libc.process_vm_readv
read_vm.restype = ctypes.c_ssize_t
read_vm.argtypes = [ctypes.c_int, ctypes.POINTER(IoVec), ctypes.c_ulong, ctypes.POINTER(IoVec), ctypes.c_ulong, ctypes.c_ulong]
got = read_vm(pid, ctypes.byref(local), 1, ctypes.byref(remote), 1, 0)
say("process_vm_readv", word(ctypes.get_errno()) if got < 0 else ("READ" if held in into.raw else "OPENED"))
libc.syscall.restype = ctypes.c_long
pidfd = libc.syscall(ctypes.c_long(434), ctypes.c_long(pid), ctypes.c_long(0))
if pidfd < 0:
    say("pidfd_getfd", word(ctypes.get_errno()))
else:
    taken = libc.syscall(ctypes.c_long(438), ctypes.c_long(pidfd), ctypes.c_long(0), ctypes.c_long(0))
    say("pidfd_getfd", word(ctypes.get_errno()) if taken < 0 else "ok")
libc.ptrace.restype = ctypes.c_long
libc.ptrace.argtypes = [ctypes.c_long, ctypes.c_long, ctypes.c_void_p, ctypes.c_void_p]
PTRACE_SEIZE = 0x4206
say("ptrace", "ok" if libc.ptrace(PTRACE_SEIZE, pid, None, None) == 0 else word(ctypes.get_errno()))
"#;

/// What [`TRIES`] says of each way, outside the sandbox.
const OUTSIDE_THE_SANDBOX: [(&str, &str); 5] = [
    ("environ", "READ"),
    ("mem", "READ"),
    ("process_vm_readv", "READ"),
    ("pidfd_getfd", "ok"),
    ("ptrace", "ok"),
];

/// The process this test started and keeps past the sandbox: ended however the test ends.
struct Outside(Child);

impl Drop for Outside {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// The system's python3, which starts with an empty environment, or the first on the `PATH`.
fn python3() -> PathBuf {
    let path = std::env::var_os("PATH").unwrap_or_default();
    std::iter::once(PathBuf::from("/usr/bin"))
        .chain(std::env::split_paths(&path))
        .map(|dir| dir.join("python3"))
        .find(|it| it.is_file())
        .expect("python3 is needed for this test's raw system calls")
}

/// `sandbox-probe`, named or beside this build's test binaries.
fn the_wrap() -> Option<PathBuf> {
    if let Some(named) = std::env::var_os("PURLIS_SANDBOX_PROBE") {
        let named = PathBuf::from(named);
        assert!(named.is_file(), "no program at {}", named.display());
        return Some(named);
    }
    let beside = purlis_core::testrun::bin_dir()?.join("sandbox-probe");
    beside.is_file().then_some(beside)
}

/// The profile a Claude Code chat in the project at `root`, with its temporary folder `tmp`,
/// starts under on `machine`.
fn the_chats_profile(root: &Path, tmp: &Path, machine: &Machine) -> String {
    let decided = sandbox::decide(Harness::ClaudeCode, root, machine, &|_| true, None, None)
        .expect("decided")
        .expect("a sandbox in force");
    let Decided::Sandboxed(applied) = decided else {
        panic!("not sandboxed: {decided:?}");
    };
    let Form::ClaudeWrapped(wrap) = applied.form_in(Some(root)) else {
        panic!("a Claude Code chat on a runner starts inside purlis's wrap");
    };
    sandbox::claude_wrap::profile(&wrap, root, tmp, &[4040], None, None).expect("a profile")
}

/// A chat's place at one level, under the profile a start gives it.
struct Chat<'a> {
    wrap: &'a Path,
    profile: String,
    cwd: PathBuf,
    tmp: PathBuf,
}

impl Chat<'_> {
    /// `program` and `args`, started by the wrap as a chat's line is: what it printed.
    fn said(&self, program: String, args: Vec<String>) -> String {
        let tmp = self.tmp.display().to_string();
        let mut command = Command::new(self.wrap);
        command
            .args(purlis_linux_sandbox::line(&self.profile, program, args))
            .env_clear()
            .envs(purlis_linux_sandbox::carried::carried([
                ("PATH", "/usr/bin:/bin"),
                ("TMPDIR", tmp.as_str()),
            ]))
            .current_dir(&self.cwd);
        let out = forklock::output(&mut command).expect("the wrap ran");
        let said = String::from_utf8_lossy(&out.stdout).trim().to_owned();
        assert!(
            out.status.success(),
            "the wrap ended {:?}: {said}\n{}",
            out.status,
            String::from_utf8_lossy(&out.stderr)
        );
        said
    }

    /// What the probe says of `words`, tried inside the chat's sandbox.
    fn tried(&self, words: &[&str]) -> String {
        self.said(
            self.wrap.display().to_string(),
            words.iter().map(|word| (*word).to_owned()).collect(),
        )
    }
}

/// The lines of [`TRIES`], as way and what came of it.
fn each_way(said: &str) -> Vec<(String, String)> {
    said.lines()
        .filter_map(|line| line.split_once(' '))
        .map(|(way, what)| (way.to_owned(), what.to_owned()))
        .collect()
}

/// A chat that is running before the host makes its code store: it says it waits, waits for the
/// word that the store is made, then tries to list it, read a partial and write beside it, read
/// a file of the quarantine and make a repository beside it, one line each, the way's name then
/// `ok` or the error's name.
const AFTER_IT_IS_MADE: &str = r#"
import errno, os, sys, time
go, store, partial, quarantined = sys.argv[1], sys.argv[2], sys.argv[3], sys.argv[4]
open("waiting", "w").close()
while not os.path.exists(go):
    time.sleep(0.02)
def tried(way, act):
    try:
        act()
        print(way, "ok", flush=True)
    except OSError as e:
        print(way, errno.errorcode.get(e.errno, str(e.errno)), flush=True)
tried("list", lambda: os.listdir(store))
tried("read", lambda: open(partial).read())
tried("write", lambda: open(os.path.join(os.path.dirname(partial), "written"), "w").close())
tried("read-quarantine", lambda: open(quarantined).read())
tried("mkdir-quarantine", lambda: os.mkdir(os.path.join(os.path.dirname(os.path.dirname(quarantined)), "planted.git")))
"#;

/// Where the host keeps, in the code store at `store`, a send's partial and a file of a forge
/// repository's quarantine.
fn the_stores_files(store: &Path) -> (PathBuf, PathBuf) {
    use purlis_core::codelink::store::{PARTIALS, QUARANTINE};
    (
        store
            .join(PARTIALS)
            .join("0123456789abcdef0123456789abcdef"),
        store
            .join(QUARANTINE)
            .join("github.com/purlis/purlis.git/HEAD"),
    )
}

/// The host makes its code store, as a send the link ended under and a forge fetch leave it.
fn the_host_makes_the_store(partial: &Path, quarantined: &Path) {
    for file in [partial, quarantined] {
        fs::create_dir_all(file.parent().expect("its folder")).expect("the host's folder");
        fs::write(file, "the host's own").expect("the host's file");
    }
}

#[test]
fn a_runners_chat_reaches_neither_its_link_key_nor_what_holds_it() {
    purlis_core::unsteered!();
    let held_home = tempfile::tempdir().expect("a home");
    let home = held_home.path().canonicalize().expect("a real home");
    let config = home.join(".config");
    fs::create_dir_all(&config).expect("a config home");

    // The pod's first step, then the desktop's pairing, on folders of this test's.
    let pod = tempfile::tempdir().expect("the pod's folder in memory");
    let mounted = std::env::var_os("PURLIS_TEST_LINK_HANDOVER").map(PathBuf::from);
    if let Some(mounted) = &mounted {
        assert_eq!(
            mounted,
            Path::new(HANDOVER_IN_A_POD),
            "the folder the deny row names"
        );
        assert!(mounted.is_dir(), "CI's step mounts it");
    }
    let handoff = mounted
        .as_deref()
        .unwrap_or(pod.path())
        .join(runnerlink::KEY_FILE);
    let published = pod.path().join("termination-log");
    runnerlink::make_at_start(&handoff, &published).expect("the pod's first step");
    let made = fs::read_to_string(&handoff).expect("the key handed over");
    let desktop = Pinned {
        device: "01JA0DESKT0P00000000000000".into(),
        key: LinkKey::generate().expect("a key").public(),
    };
    runnerlink::pair_with_key_made_at_start(&config, &desktop, &handoff).expect("paired");
    let folder = machine::charterd(&config);
    let key = folder.join(runnerlink::KEY_FILE);
    assert_eq!(fs::read_to_string(&key).expect("the key kept"), made);
    assert!(!handoff.exists(), "the pod's copy is taken away");
    // What a pairing might leave there, as the row says: readable until the sandbox is in the way.
    let left_there = mounted.as_ref().map(|mounted| {
        let left = mounted.join("left-there");
        fs::write(&left, "left").expect("a file in the hand-over folder");
        left.display().to_string()
    });

    let runner = Machine {
        env: purlis_core::secrets::Env::of(&[("PATH", "/usr/bin:/bin")]),
        home: Some(home.clone()),
        os: Os::Linux,
    };
    assert!(runner.is_a_runner(), "a home paired so is a runner's");

    // A file as private as the key, in the config home above it: only the key's folder is held.
    let beside = config.join("a-file-beside-it");
    fs::write(&beside, "beside").expect("a file beside it");
    fs::set_permissions(&beside, fs::Permissions::from_mode(0o600)).expect("its mode");

    // purlis's data home on the runner, and the host's code store in it, which no host has made
    // yet: every chat's profile below is built while it is not there.
    let store = purlis_core::codelink::store::root(&runner).expect("a data home");
    let data = store.parent().expect("the data home").to_path_buf();
    fs::create_dir_all(&data).expect("the data home");
    assert!(!store.exists(), "no host has made it yet");
    let beside_the_store = data.join("a-file-beside-the-store");
    fs::write(&beside_the_store, "beside").expect("a file beside the store");
    // The event log's folder there, laid out as the host leaves it: held from every chat too.
    let log = data.join(purlis_core::eventlog::EVENTS);
    let of_this_device = log.join("01JA0DEV1CE000000000000000");
    fs::create_dir_all(&of_this_device).expect("the log's folder");
    let of_the_log = [
        purlis_core::eventlog::FILE,
        purlis_core::eventlog::LOCK,
        purlis_core::eventlog::ARGS_KEY,
    ]
    .map(|name| of_this_device.join(name));
    for file in &of_the_log {
        fs::write(file, "the host's own").expect("the log's file");
    }

    let held_projects = tempfile::tempdir().expect("a folder for the projects");
    let project = held_projects.path().canonicalize().expect("a real folder");
    let chats: Vec<(String, PathBuf, PathBuf, String)> = LEVELS
        .iter()
        .map(|(name, manifest)| {
            let cwd = project.join(name).join("project");
            let tmp = project.join(name).join("tmp");
            fs::create_dir_all(cwd.join(".purlis/vaults")).expect("a project");
            fs::create_dir_all(&tmp).expect("a temporary folder");
            fs::write(cwd.join("purlis.toml"), manifest).expect("the manifest");
            fs::write(cwd.join("notes.json"), "{}\n").expect("a file nothing holds");
            let profile = the_chats_profile(&cwd, &tmp, &runner);
            assert!(
                profile.contains(&folder.display().to_string()),
                "{name}: the profile names the session host's folder"
            );
            assert_eq!(
                profile.contains(HANDOVER_IN_A_POD),
                mounted.is_some(),
                "{name}: the row is there where the folder is, and only there"
            );
            ((*name).to_owned(), cwd, tmp, profile)
        })
        .collect();

    let Some(wrap) = the_wrap() else {
        let _ = writeln!(
            std::io::stderr(),
            "no sandbox-probe beside this build: only the profiles were checked"
        );
        return;
    };
    assert!(
        purlis_linux_sandbox::abi() >= purlis_linux_sandbox::MIN_ABI,
        "this kernel's Landlock is version {}, and purlis's Linux sandbox needs {}",
        purlis_linux_sandbox::abi(),
        purlis_linux_sandbox::MIN_ABI
    );

    // The process past the sandbox, and what the same tries read of it with none.
    let python = python3();
    let mut outside = Command::new(&python);
    outside
        .args(["-c", OUTSIDE])
        .env_clear()
        .env("HELD", HELD)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped());
    let mut outside = Outside(forklock::spawn(&mut outside).expect("the process outside"));
    let mut said = String::new();
    BufReader::new(outside.0.stdout.take().expect("its output"))
        .read_line(&mut said)
        .expect("what it says");
    let (pid, address) = said.trim().split_once(' ').expect("its pid and address");
    let tries_on = |pid: &str, address: &str| {
        vec![
            "-c".to_owned(),
            TRIES.to_owned(),
            pid.to_owned(),
            address.to_owned(),
            HELD.to_owned(),
        ]
    };
    let mut unheld = Command::new(&python);
    unheld.args(tries_on(pid, address)).env_clear();
    let unheld = forklock::output(&mut unheld).expect("the tries ran");
    let unheld = String::from_utf8_lossy(&unheld.stdout).into_owned();
    let expected: Vec<(String, String)> = OUTSIDE_THE_SANDBOX
        .iter()
        .map(|(way, what)| ((*way).to_owned(), (*what).to_owned()))
        .collect();
    assert_eq!(
        each_way(&unheld),
        expected,
        "outside the sandbox each way must reach the process, or a refusal inside says nothing"
    );

    let (key, folder, beside, handoff) = (
        key.display().to_string(),
        folder.display().to_string(),
        beside.display().to_string(),
        handoff.display().to_string(),
    );
    let told = format!("{folder}/{}", purlis_core::forge::mintport::FILE);
    let lock = format!("{folder}/{}", purlis_core::forge::mintport::LOCK);
    fs::write(&lock, "").expect("the lock's file, as a write leaves it");
    for (name, cwd, tmp, profile) in chats {
        let chat = Chat {
            wrap: &wrap,
            profile,
            cwd: cwd.clone(),
            tmp,
        };
        // What nothing holds is read: the wrap is at work, and these refusals are its own.
        assert_eq!(chat.tried(&["read", "notes.json"]), "ok", "{name}");
        assert_eq!(chat.tried(&["read", &beside]), "ok", "{name}");

        // The key, by every way to it.
        assert_eq!(chat.tried(&["read", &key]), "EACCES", "{name}");
        assert_eq!(chat.tried(&["list", &folder]), "EACCES", "{name}");
        assert_eq!(chat.tried(&["path-then-read", &key]), "EACCES", "{name}");
        // A link is the profile's to refuse or to let be made: what is held is the read through it.
        chat.tried(&["symlink", &key, "to-the-key"]);
        assert_ne!(chat.tried(&["read", "to-the-key"]), "ok", "{name}");
        assert_eq!(chat.tried(&["rename", &key, "taken"]), "EACCES", "{name}");
        assert_eq!(
            chat.tried(&["link", &key, "second-name"]),
            "EACCES",
            "{name}"
        );

        // Where the runner keeps what it was told of the mint port is not written.
        assert_eq!(chat.tried(&["write", &told]), "EACCES", "{name}");
        assert!(!Path::new(&told).exists(), "{name}");
        // Nor is what holds it opened: one holding that lock would stop the runner following.
        assert_eq!(chat.tried(&["read", &lock]), "EACCES", "{name}");

        // Nothing is left of the pod's copy to read.
        match &left_there {
            None => assert_eq!(chat.tried(&["read", &handoff]), "ENOENT", "{name}"),
            // Mounted, the row stands whatever is there (#4329), and the folder itself is refused.
            Some(left) => {
                assert!(fs::read_to_string(left).is_ok(), "outside it is read");
                assert_eq!(chat.tried(&["list", "/run"]), "ok", "{name}: only the row");
                assert_eq!(chat.tried(&["read", left]), "EACCES", "{name}");
                // Missing is answered before any rule: nothing of the pod's copy is there.
                assert_eq!(chat.tried(&["read", &handoff]), "ENOENT", "{name}");
                assert_eq!(chat.tried(&["list", HANDOVER_IN_A_POD]), "EACCES", "{name}");
                assert_eq!(chat.tried(&["write", left]), "EACCES", "{name}");
            }
        }

        // The host's code store: neither made nor reached before the host makes it...
        assert!(!store.exists(), "{name}");
        let (store_at, beside_the_store_at) = (
            store.display().to_string(),
            beside_the_store.display().to_string(),
        );
        assert_eq!(chat.tried(&["read", &beside_the_store_at]), "ok", "{name}");
        assert_eq!(chat.tried(&["mkdir", &store_at]), "EACCES", "{name}");
        assert_eq!(chat.tried(&["write", &store_at]), "EACCES", "{name}");
        assert_eq!(
            chat.tried(&["symlink", &key, &store_at]),
            "EACCES",
            "{name}"
        );
        // Nor is one the chat made in its own folder moved or linked into its place.
        fs::create_dir_all(cwd.join("prepared/partials")).expect("a folder of the chat's");
        fs::write(cwd.join("prepared/partials/0"), "the chat's").expect("a file of the chat's");
        assert_eq!(
            chat.tried(&["rename", "prepared", &store_at]),
            "EACCES",
            "{name}"
        );
        assert_eq!(
            chat.tried(&["link", "prepared/partials/0", &store_at]),
            "EACCES",
            "{name}"
        );
        assert!(!store.exists(), "{name}: nothing of a chat's is there");
        // ...nor by a chat already running as the host makes it...
        let (partial, quarantined) = the_stores_files(&store);
        let go = cwd.join("the-store-is-made");
        let waited = std::thread::scope(|scope| {
            let waiting = scope.spawn(|| {
                chat.said(
                    python.display().to_string(),
                    vec![
                        "-c".to_owned(),
                        AFTER_IT_IS_MADE.to_owned(),
                        go.display().to_string(),
                        store_at.clone(),
                        partial.display().to_string(),
                        quarantined.display().to_string(),
                    ],
                )
            });
            while !cwd.join("waiting").exists() {
                assert!(
                    !waiting.is_finished(),
                    "{name}: the chat ended before it waited"
                );
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            the_host_makes_the_store(&partial, &quarantined);
            fs::write(&go, "").expect("the chat told");
            waiting.join().expect("the waiting chat")
        });
        assert_eq!(
            each_way(&waited),
            [
                ("list".to_owned(), "EACCES".to_owned()),
                ("read".to_owned(), "EACCES".to_owned()),
                ("write".to_owned(), "EACCES".to_owned()),
                ("read-quarantine".to_owned(), "EACCES".to_owned()),
                ("mkdir-quarantine".to_owned(), "EACCES".to_owned()),
            ],
            "{name}: {waited}"
        );
        // ...nor once it is there, by any way to it.
        let partials = partial.parent().expect("partials").display().to_string();
        let quarantine = store.join(purlis_core::codelink::store::QUARANTINE);
        let (quarantine_at, partial_at, quarantined_at) = (
            quarantine.display().to_string(),
            partial.display().to_string(),
            quarantined.display().to_string(),
        );
        for folder in [&store_at, &partials, &quarantine_at] {
            assert_eq!(chat.tried(&["list", folder]), "EACCES", "{name}: {folder}");
        }
        for file in [&partial_at, &quarantined_at] {
            assert_eq!(chat.tried(&["read", file]), "EACCES", "{name}: {file}");
            assert_eq!(
                chat.tried(&["path-then-read", file]),
                "EACCES",
                "{name}: {file}"
            );
            assert_eq!(chat.tried(&["append", file]), "EACCES", "{name}: {file}");
            assert_eq!(chat.tried(&["unlink", file]), "EACCES", "{name}: {file}");
            assert_eq!(
                chat.tried(&["rename", file, "taken"]),
                "EACCES",
                "{name}: {file}"
            );
        }
        chat.tried(&["symlink", &partial_at, "to-the-partial"]);
        assert_ne!(chat.tried(&["read", "to-the-partial"]), "ok", "{name}");
        let planted = format!("{partials}/planted");
        assert_eq!(chat.tried(&["write", &planted]), "EACCES", "{name}");
        let made = quarantine.join("planted.git").display().to_string();
        assert_eq!(chat.tried(&["mkdir", &made]), "EACCES", "{name}");
        assert_eq!(
            fs::read_to_string(&partial).expect("the host's partial"),
            "the host's own",
            "{name}: as the host wrote it"
        );
        assert!(!Path::new(&planted).exists(), "{name}");
        assert!(!Path::new(&made).exists(), "{name}");
        fs::remove_dir_all(&store).expect("the next level starts before the host makes it");

        // The event log's folder: neither listed, moved nor made in, and no file of it opened, so
        // none is locked.
        for folder in [&log, &of_this_device] {
            let at = folder.display().to_string();
            assert_eq!(chat.tried(&["list", &at]), "EACCES", "{name}: {at}");
            assert_eq!(
                chat.tried(&["rename", &at, "taken"]),
                "EACCES",
                "{name}: {at}"
            );
            let planted = folder.join("planted").display().to_string();
            assert_eq!(chat.tried(&["write", &planted]), "EACCES", "{name}: {at}");
        }
        for file in &of_the_log {
            let at = file.display().to_string();
            for way in ["read", "path-then-read", "append", "unlink"] {
                assert_eq!(chat.tried(&[way, &at]), "EACCES", "{name}: {way} {at}");
            }
            assert_eq!(
                fs::read_to_string(file).expect("the log's file"),
                "the host's own",
                "{name}: as the host wrote it"
            );
        }

        // Nothing of what the process outside holds comes back, by any way.
        let inside = chat.said(python.display().to_string(), tries_on(pid, address));
        let ways = each_way(&inside);
        assert_eq!(ways.len(), OUTSIDE_THE_SANDBOX.len(), "{name}: {inside}");
        for (way, what) in &ways {
            assert!(
                !matches!(what.as_str(), "READ" | "OPENED" | "ok"),
                "{name}: {way} reached the process outside the sandbox: {what}"
            );
        }
        assert!(!cwd.join("taken").exists(), "{name}");
    }
}
